//! Download manager: the queue that drives yt-dlp downloads.
//!
//! Port of `engine/DownloadManager.kt`. The Kotlin manager kept an
//! in-memory task list backed by the SQLite database, bounded parallel
//! downloads with a semaphore sized by `maxConcurrentDownloads`
//! (coerced to `1..=5`), killed the child process and cancelled the
//! coroutine to pause, and re-queued paused/failed tasks to resume.
//!
//! The Rust version mirrors that behaviour with tokio primitives:
//!
//! - an `Arc<tokio::sync::Semaphore>` bounds how many downloads run at
//!   once (`AppSettings::concurrent_limit`, clamped to `1..=5`);
//! - every state change is persisted to the `downloads` table through
//!   `snaptube-db` and mirrored in an in-memory map, so the queue
//!   survives restarts (jobs left `Running` by a crash are normalised
//!   to `Paused` on startup, like the Kotlin
//!   `normalizeInterruptedTasksOnStartup`);
//! - pausing / cancelling aborts the runner task, which drops the
//!   yt-dlp child future (the Rust equivalent of destroying the
//!   process), while yt-dlp's `--continue` flag lets a later resume
//!   pick the partial file back up;
//! - progress events produced by [`crate::download::run_download`] on a
//!   per-job mpsc channel are persisted, then re-emitted on a
//!   `tokio::sync::broadcast` channel as [`EngineEvent`]s for the
//!   Tauri layer / bridge to consume.
//!
//! All sqlite access goes through a single `Mutex<Connection>` and is
//! never held across an `.await`, so the manager never blocks the
//! async runtime on anything but a short prepared-statement call.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use snaptube_core::{DownloadJob, DownloadStatus};
use snaptube_db::settings::AppSettings;
use tokio::sync::{broadcast, mpsc, Semaphore};
use tokio::task::AbortHandle;

use crate::download::{run_download, EngineSettings};
use crate::error::{EngineError, EngineResult};
use crate::events::EngineEvent;
use crate::toolchain::ToolPaths;

/// Capacity of the broadcast channel carrying [`EngineEvent`]s.
/// Slow receivers that lag by more than this get a lag error instead
/// of blocking the manager (same trade-off as the Kotlin `StateFlow`
/// conflation, but lossless for healthy consumers).
const EVENT_CHANNEL_CAPACITY: usize = 128;

/// Capacity of the per-job mpsc channel between `run_download` and
/// the manager's forwarding task.
const PROGRESS_CHANNEL_CAPACITY: usize = 100;

/// Current unix time in seconds, for `updated_at` stamps.
fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Clamp a configured concurrency limit to the Kotlin range `1..=5`.
/// A limit of 0 would deadlock the semaphore, so it is never allowed.
fn clamp_concurrency(limit: u32) -> usize {
    limit.clamp(1, 5) as usize
}

/// Reset a job for a fresh attempt (Kotlin `resumeTask` on a failed
/// task, plus clearing partial progress for an explicit retry):
/// back to `Queued`, no error, no speed/ETA, zeroed progress.
fn prepare_retry(job: &mut DownloadJob) {
    job.status = DownloadStatus::Queued;
    job.progress = 0.0;
    job.downloaded = 0;
    job.speed_bps = None;
    job.eta_secs = None;
    job.error = None;
    job.updated_at = now_unix();
}

/// Shared manager state, held behind an `Arc` so runner tasks spawned
/// from `&self` methods can own a reference to it.
struct Inner {
    /// Single sqlite connection; every job state change is written
    /// through [`persist`]. Never locked across an `.await`.
    db: Mutex<Connection>,
    /// Locations of yt-dlp / ffmpeg / uv, resolved once at startup.
    tools: ToolPaths,
    /// Settings snapshot source for new downloads.
    settings: RwLock<AppSettings>,
    /// Bounds simultaneous downloads to the configured limit.
    semaphore: Arc<Semaphore>,
    /// Broadcast side of the public event stream.
    events: broadcast::Sender<EngineEvent>,
    /// In-memory mirror of the `downloads` table, keyed by job id.
    jobs: RwLock<HashMap<String, DownloadJob>>,
    /// Abort handles of live runner tasks, keyed by job id. Aborting
    /// a runner drops its yt-dlp child process future.
    handles: Mutex<HashMap<String, AbortHandle>>,
}

/// Persist one job: update its row, inserting it when it is new.
/// Mirrors the Kotlin `saveTask` / `updateTask` upsert behaviour.
fn persist(inner: &Inner, job: &DownloadJob) -> EngineResult<()> {
    let conn = inner
        .db
        .lock()
        .map_err(|_| EngineError::Invalid("database lock poisoned".to_string()))?;
    match snaptube_db::downloads::update_job(&conn, job) {
        Ok(()) => Ok(()),
        Err(snaptube_db::DbError::NotFound(_)) => {
            snaptube_db::downloads::insert_job(&conn, job)?;
            Ok(())
        }
        Err(err) => Err(err.into()),
    }
}

/// Record a job's latest state in memory + db and tell listeners.
/// This is the single funnel for state changes, so persistence and
/// events can never drift apart.
fn apply_update(inner: &Inner, job: &DownloadJob) {
    if let Ok(mut jobs) = inner.jobs.write() {
        jobs.insert(job.id.clone(), job.clone());
    }
    // Persistence failures are not fatal to the in-memory queue; the
    // next state change retries the write with the newest snapshot.
    let _ = persist(inner, job);
    let _ = inner.events.send(EngineEvent::JobUpdated(job.clone()));
}

/// Look up a job in the in-memory mirror, falling back to the db.
fn find_job(inner: &Inner, id: &str) -> Option<DownloadJob> {
    if let Ok(jobs) = inner.jobs.read() {
        if let Some(job) = jobs.get(id) {
            return Some(job.clone());
        }
    }
    let conn = inner.db.lock().ok()?;
    snaptube_db::downloads::get_job(&conn, id).ok()
}

/// The download queue. Wrap in an `Arc` to share between the Tauri
/// state and the bridge server, as the contract's `BridgeState` and
/// `AppState` do.
pub struct DownloadManager {
    inner: Arc<Inner>,
}

impl DownloadManager {
    /// Open the manager on the database at `db_path` (created and
    /// migrated by `snaptube-db`), with the resolved `tools` and the
    /// current `settings`.
    ///
    /// Jobs persisted by a previous run are loaded into memory; any
    /// job left in `Running` state (the process died mid-download) is
    /// normalised to `Paused` and persisted, matching the Kotlin
    /// startup behaviour — it can be resumed explicitly.
    pub fn new(
        db_path: &Path,
        tools: ToolPaths,
        settings: AppSettings,
    ) -> EngineResult<Self> {
        let conn = snaptube_db::conn::open_db(db_path)?;

        let mut jobs: HashMap<String, DownloadJob> = HashMap::new();
        for mut job in snaptube_db::downloads::list_jobs(&conn, None)? {
            if job.status == DownloadStatus::Running {
                job.status = DownloadStatus::Paused;
                job.speed_bps = None;
                job.eta_secs = None;
                job.updated_at = now_unix();
                snaptube_db::downloads::update_job(&conn, &job)?;
            }
            jobs.insert(job.id.clone(), job);
        }

        let semaphore = Arc::new(Semaphore::new(clamp_concurrency(
            settings.concurrent_limit,
        )));
        let (events, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);

        Ok(Self {
            inner: Arc::new(Inner {
                db: Mutex::new(conn),
                tools,
                settings: RwLock::new(settings),
                semaphore,
                events,
                jobs: RwLock::new(jobs),
                handles: Mutex::new(HashMap::new()),
            }),
        })
    }

    /// Subscribe to the manager's event stream. Each call returns an
    /// independent receiver; events emitted before subscribing are
    /// not replayed (read [`DownloadManager::list`] for the snapshot).
    pub fn events(&self) -> broadcast::Receiver<EngineEvent> {
        self.inner.events.subscribe()
    }

    /// Add a job to the queue and start it as soon as a concurrency
    /// slot is free. The job is forced to `Queued`, persisted, and
    /// announced with `JobUpdated` + `QueueChanged` events.
    pub fn enqueue(&self, job: DownloadJob) -> EngineResult<()> {
        let mut job = job;
        job.status = DownloadStatus::Queued;
        job.error = None;
        job.speed_bps = None;
        job.eta_secs = None;
        job.updated_at = now_unix();

        apply_update(&self.inner, &job);
        let _ = self.inner.events.send(EngineEvent::QueueChanged);
        spawn_runner(&self.inner, &job.id);
        Ok(())
    }

    /// Pause a queued or running job: abort its runner (killing the
    /// yt-dlp child) and mark it `Paused`. Terminal jobs
    /// (completed / failed / cancelled) are left untouched.
    pub fn pause(&self, id: &str) -> EngineResult<()> {
        let mut job = self.require_job(id)?;
        self.abort_runner(id);
        match job.status {
            DownloadStatus::Completed
            | DownloadStatus::Failed
            | DownloadStatus::Cancelled => Ok(()),
            _ => {
                job.status = DownloadStatus::Paused;
                job.speed_bps = None;
                job.eta_secs = None;
                job.updated_at = now_unix();
                apply_update(&self.inner, &job);
                let _ = self.inner.events.send(EngineEvent::QueueChanged);
                Ok(())
            }
        }
    }

    /// Resume a paused (or queued-but-not-started) job. Progress is
    /// kept, so yt-dlp's `--continue` resumes the partial file, as in
    /// the Kotlin `resumeTask`.
    pub fn resume(&self, id: &str) -> EngineResult<()> {
        let mut job = self.require_job(id)?;
        match job.status {
            DownloadStatus::Running | DownloadStatus::Completed => Ok(()),
            DownloadStatus::Cancelled => {
                // A cancelled job is restarted through `retry`, which
                // resets it; resume alone does not revive it.
                Ok(())
            }
            _ => {
                if self.is_runner_active(id) && job.status == DownloadStatus::Queued {
                    return Ok(());
                }
                job.status = DownloadStatus::Queued;
                job.error = None;
                job.speed_bps = None;
                job.eta_secs = None;
                job.updated_at = now_unix();
                apply_update(&self.inner, &job);
                let _ = self.inner.events.send(EngineEvent::QueueChanged);
                spawn_runner(&self.inner, id);
                Ok(())
            }
        }
    }

    /// Cancel a job: abort its runner and mark it `Cancelled`.
    /// The partial file is left on disk (yt-dlp cleans it up on a
    /// fresh retry only when the output template is reused).
    pub fn cancel(&self, id: &str) -> EngineResult<()> {
        let mut job = self.require_job(id)?;
        self.abort_runner(id);
        if job.status == DownloadStatus::Completed
            || job.status == DownloadStatus::Cancelled
        {
            return Ok(());
        }
        job.status = DownloadStatus::Cancelled;
        job.speed_bps = None;
        job.eta_secs = None;
        job.updated_at = now_unix();
        apply_update(&self.inner, &job);
        let _ = self.inner.events.send(EngineEvent::QueueChanged);
        Ok(())
    }

    /// Retry a failed / cancelled / paused job from scratch: progress
    /// is reset and the job is queued again.
    pub fn retry(&self, id: &str) -> EngineResult<()> {
        let mut job = self.require_job(id)?;
        if job.status == DownloadStatus::Running {
            return Ok(());
        }
        self.abort_runner(id);
        prepare_retry(&mut job);
        apply_update(&self.inner, &job);
        let _ = self.inner.events.send(EngineEvent::QueueChanged);
        spawn_runner(&self.inner, id);
        Ok(())
    }

    /// Snapshot of every known job, newest first. Reads the database
    /// (the source of truth) and falls back to the in-memory mirror
    /// if the query fails.
    pub fn list(&self) -> Vec<DownloadJob> {
        if let Ok(conn) = self.inner.db.lock() {
            if let Ok(jobs) = snaptube_db::downloads::list_jobs(&conn, None) {
                return jobs;
            }
        }
        let mut jobs: Vec<DownloadJob> = match self.inner.jobs.read() {
            Ok(jobs) => jobs.values().cloned().collect(),
            Err(_) => Vec::new(),
        };
        jobs.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
        jobs
    }

    /// Fetch a job by id or fail with [`EngineError::NotFound`].
    fn require_job(&self, id: &str) -> EngineResult<DownloadJob> {
        find_job(&self.inner, id)
            .ok_or_else(|| EngineError::NotFound(id.to_string()))
    }

    /// Abort the live runner for `id`, if any.
    fn abort_runner(&self, id: &str) {
        if let Ok(mut handles) = self.inner.handles.lock() {
            if let Some(handle) = handles.remove(id) {
                handle.abort();
            }
        }
    }

    /// Whether a runner task is currently registered for `id`.
    fn is_runner_active(&self, id: &str) -> bool {
        match self.inner.handles.lock() {
            Ok(handles) => handles.contains_key(id),
            Err(_) => false,
        }
    }
}

/// Spawn the runner task for a queued job, replacing any previous
/// runner for the same id (the Kotlin `launchDownloadJob` cancelled
/// the previous coroutine the same way).
fn spawn_runner(inner: &Arc<Inner>, id: &str) {
    if let Ok(mut handles) = inner.handles.lock() {
        if let Some(old) = handles.remove(id) {
            old.abort();
        }
    }

    let task_inner = Arc::clone(inner);
    let task_id = id.to_string();
    let join = tokio::spawn(async move {
        let runner_inner = Arc::clone(&task_inner);
        let runner_id = task_id.clone();
        run_job(runner_inner, runner_id).await;
        if let Ok(mut handles) = task_inner.handles.lock() {
            handles.remove(&task_id);
        }
    });

    if let Ok(mut handles) = inner.handles.lock() {
        handles.insert(id.to_string(), join.abort_handle());
    }
}

/// One download attempt: wait for a semaphore slot, mark the job
/// running, drive `run_download`, and settle it as completed or
/// failed. If the task is aborted (pause / cancel), this future is
/// dropped mid-flight and the state written by `pause` / `cancel`
/// stands.
async fn run_job(inner: Arc<Inner>, id: String) {
    // Bound concurrency; a closed semaphore simply ends the attempt.
    let _permit = match inner.semaphore.clone().acquire_owned().await {
        Ok(permit) => permit,
        Err(_) => return,
    };

    let Some(mut job) = find_job(&inner, &id) else {
        return;
    };
    if job.status != DownloadStatus::Queued {
        return;
    }

    job.status = DownloadStatus::Running;
    job.error = None;
    job.updated_at = now_unix();
    apply_update(&inner, &job);

    // Forward progress events from run_download: persist + broadcast
    // JobUpdated snapshots, pass terminal events straight through.
    let (tx, mut rx) = mpsc::channel::<EngineEvent>(PROGRESS_CHANNEL_CAPACITY);
    let forward_inner = Arc::clone(&inner);
    let forwarder = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            match event {
                EngineEvent::JobUpdated(updated) => {
                    apply_update(&forward_inner, &updated);
                }
                other => {
                    let _ = forward_inner.events.send(other);
                }
            }
        }
    });

    let settings = match inner.settings.read() {
        Ok(settings) => settings.clone(),
        Err(_) => AppSettings::default(),
    };

    let engine_settings = EngineSettings::from(&settings);
    let result = run_download(&inner.tools, &job, &engine_settings, tx).await;
    // run_download consumed the sender, so the forwarder ends once
    // any clones it made are gone; wait for it to drain.
    let _ = forwarder.await;

    // If pause/cancel landed while yt-dlp was finishing (and somehow
    // did not abort us), their state wins.
    let Some(mut latest) = find_job(&inner, &id) else {
        return;
    };
    if latest.status == DownloadStatus::Paused
        || latest.status == DownloadStatus::Cancelled
    {
        return;
    }

    match result {
        Ok(path) => {
            let path_string = path.to_string_lossy().into_owned();
            if let Ok(metadata) = std::fs::metadata(&path) {
                latest.filesize = Some(metadata.len());
                latest.downloaded = metadata.len();
            }
            latest.status = DownloadStatus::Completed;
            latest.progress = 100.0;
            latest.speed_bps = None;
            latest.eta_secs = None;
            latest.error = None;
            latest.output_path = path_string.clone();
            latest.updated_at = now_unix();
            apply_update(&inner, &latest);
            let _ = inner.events.send(EngineEvent::JobCompleted {
                id: id.clone(),
                path: path_string,
            });
            let _ = inner.events.send(EngineEvent::QueueChanged);
        }
        Err(err) => {
            let message = err.to_string();
            latest.status = DownloadStatus::Failed;
            latest.speed_bps = None;
            latest.eta_secs = None;
            latest.error = Some(message.clone());
            latest.updated_at = now_unix();
            apply_update(&inner, &latest);
            let _ = inner.events.send(EngineEvent::JobFailed {
                id: id.clone(),
                error: message,
            });
            let _ = inner.events.send(EngineEvent::QueueChanged);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaptube_core::{Platform, PresetKind};

    fn sample_job(id: &str) -> DownloadJob {
        DownloadJob {
            id: id.to_string(),
            url: "https://www.youtube.com/watch?v=abc123".to_string(),
            title: "Sample Video".to_string(),
            platform: Platform::YouTube,
            format_id: Some("22".to_string()),
            preset: PresetKind::High720,
            output_path: "/tmp/Sample Video.mp4".to_string(),
            status: DownloadStatus::Queued,
            progress: 0.0,
            speed_bps: None,
            eta_secs: None,
            filesize: None,
            downloaded: 0,
            error: None,
            created_at: 1_700_000_000,
            updated_at: 1_700_000_000,
        }
    }

    fn no_tools() -> ToolPaths {
        ToolPaths {
            ytdlp: None,
            ffmpeg: None,
            uv: None,
        }
    }

    fn unique_db_path(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "snaptube-manager-{tag}-{}-{nanos}.db",
            std::process::id()
        ))
    }

    fn test_manager(tag: &str) -> (DownloadManager, std::path::PathBuf) {
        let path = unique_db_path(tag);
        let manager = DownloadManager::new(&path, no_tools(), AppSettings::default())
            .expect("manager should open its database");
        (manager, path)
    }

    #[test]
    fn concurrency_is_clamped_to_kotlin_range() {
        assert_eq!(clamp_concurrency(0), 1);
        assert_eq!(clamp_concurrency(1), 1);
        assert_eq!(clamp_concurrency(3), 3);
        assert_eq!(clamp_concurrency(5), 5);
        assert_eq!(clamp_concurrency(99), 5);
    }

    #[test]
    fn prepare_retry_resets_progress_and_error() {
        let mut job = sample_job("retry-me");
        job.status = DownloadStatus::Failed;
        job.progress = 87.5;
        job.downloaded = 9_000_000;
        job.speed_bps = Some(1_024);
        job.eta_secs = Some(12);
        job.error = Some("network error".to_string());

        prepare_retry(&mut job);

        assert_eq!(job.status, DownloadStatus::Queued);
        assert_eq!(job.progress, 0.0);
        assert_eq!(job.downloaded, 0);
        assert_eq!(job.speed_bps, None);
        assert_eq!(job.eta_secs, None);
        assert_eq!(job.error, None);
        assert!(job.updated_at >= 1_700_000_000);
    }

    #[test]
    fn new_manager_starts_with_empty_queue() {
        let (manager, path) = test_manager("empty");
        assert!(manager.list().is_empty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn unknown_ids_are_not_found() {
        let (manager, path) = test_manager("missing");
        for result in [
            manager.pause("nope"),
            manager.resume("nope"),
            manager.cancel("nope"),
            manager.retry("nope"),
        ] {
            assert!(
                matches!(result, Err(EngineError::NotFound(ref id)) if id == "nope"),
                "expected NotFound, got {result:?}"
            );
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn running_jobs_are_normalised_to_paused_on_startup() {
        let path = unique_db_path("normalize");
        {
            let conn = snaptube_db::conn::open_db(&path).expect("open db");
            let mut job = sample_job("interrupted");
            job.status = DownloadStatus::Running;
            job.speed_bps = Some(2_048);
            snaptube_db::downloads::insert_job(&conn, &job).expect("insert job");
        }
        let manager = DownloadManager::new(&path, no_tools(), AppSettings::default())
            .expect("manager should open its database");
        let jobs = manager.list();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, "interrupted");
        assert_eq!(jobs[0].status, DownloadStatus::Paused);
        assert_eq!(jobs[0].speed_bps, None);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn enqueue_persists_the_job_and_events_subscribe() {
        let (manager, path) = test_manager("enqueue");
        let mut receiver = manager.events();

        manager
            .enqueue(sample_job("queued-1"))
            .expect("enqueue should succeed");

        // The job is in the persisted queue immediately, whatever
        // state the (tool-less) runner settles it into afterwards.
        let jobs = manager.list();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, "queued-1");

        // Subscribers observe at least the initial queue activity.
        let first = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            receiver.recv(),
        )
        .await
        .expect("an event should arrive promptly")
        .expect("the broadcast channel should be open");
        assert!(matches!(
            first,
            EngineEvent::JobUpdated(_) | EngineEvent::QueueChanged
        ));

        manager.cancel("queued-1").ok();
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn pause_and_cancel_settle_a_queued_job() {
        let (manager, path) = test_manager("pause-cancel");
        manager
            .enqueue(sample_job("settle-1"))
            .expect("enqueue should succeed");

        // Cancelling a known job always succeeds and is idempotent.
        manager.cancel("settle-1").expect("cancel should succeed");
        manager.cancel("settle-1").expect("second cancel is a no-op");

        let jobs = manager.list();
        assert_eq!(jobs.len(), 1);
        // The runner may have raced us to Failed (no yt-dlp in the
        // test environment); both are terminal, neither is active.
        assert!(matches!(
            jobs[0].status,
            DownloadStatus::Cancelled | DownloadStatus::Failed
        ));
        let _ = std::fs::remove_file(&path);
    }
}
