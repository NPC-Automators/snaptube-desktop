//! Integration tests for download-job persistence (`downloads.rs`).
//!
//! Unlike the unit tests inside `src/downloads.rs`, these exercise the
//! public crate API end to end exactly as the engine and the Tauri app
//! use it: open an in-memory database through `conn::open_in_memory`,
//! run `schema::migrate`, then drive full job CRUD and the complete
//! `DownloadStatus` lifecycle (queued → running → paused → running →
//! completed / failed / cancelled, plus the retry path back to queued)
//! through `insert_job` / `update_job` / `get_job` / `list_jobs` /
//! `delete_job` / `clear_finished`.
//!
//! Every test gets its own fresh in-memory database, so tests are
//! independent and order-free.

use rusqlite::Connection;

use snaptube_core::{DownloadJob, DownloadStatus, Platform, PresetKind};
use snaptube_db::conn::open_in_memory;
use snaptube_db::downloads::{
    clear_finished, delete_job, get_job, insert_job, list_jobs, update_job,
};
use snaptube_db::schema::{migrate, SCHEMA_VERSION};
use snaptube_db::DbError;

/// A fresh, migrated in-memory database.
///
/// `open_in_memory` already migrates; calling `migrate` again here is
/// deliberate — it proves migration is idempotent on the public path
/// the app uses on every open.
fn test_db() -> Connection {
    let conn = open_in_memory().expect("open in-memory db");
    migrate(&conn).expect("re-running migrate must be idempotent");
    conn
}

/// A queued job with deterministic timestamps; override fields per test.
fn sample_job(id: &str) -> DownloadJob {
    DownloadJob {
        id: id.to_string(),
        url: "https://www.youtube.com/watch?v=abc123".to_string(),
        title: "Sample Video".to_string(),
        platform: Platform::YouTube,
        format_id: Some("22".to_string()),
        preset: PresetKind::High720,
        output_path: "/downloads/Sample Video.mp4".to_string(),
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

/// Move `job` to `status` (bumping `updated_at`) and persist the change,
/// mirroring how the download manager saves every state transition.
fn transition(conn: &Connection, job: &mut DownloadJob, status: DownloadStatus) {
    job.status = status;
    job.updated_at += 60;
    update_job(conn, job).expect("status transition must persist");
    let loaded = get_job(conn, &job.id).expect("job must still exist");
    assert_eq!(loaded.status, status, "transition to {status:?} not stored");
    assert_eq!(loaded.updated_at, job.updated_at);
}

// ---------------------------------------------------------------------------
// Schema / migration
// ---------------------------------------------------------------------------

#[test]
fn migrate_on_raw_connection_creates_downloads_table_and_stamps_version() {
    let conn = Connection::open_in_memory().expect("raw in-memory connection");
    migrate(&conn).expect("migrate");

    let version: i32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("read user_version");
    assert_eq!(version, SCHEMA_VERSION);

    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master \
             WHERE type = 'table' AND name = 'downloads'",
            [],
            |row| row.get(0),
        )
        .expect("count downloads table");
    assert_eq!(tables, 1);

    // A job inserted after a from-scratch migration round-trips.
    let job = sample_job("after-migrate");
    insert_job(&conn, &job).expect("insert after migrate");
    assert_eq!(get_job(&conn, "after-migrate").unwrap(), job);
}

#[test]
fn migrate_twice_preserves_existing_jobs() {
    let conn = test_db();
    insert_job(&conn, &sample_job("survivor")).unwrap();

    migrate(&conn).expect("second migrate");
    migrate(&conn).expect("third migrate");

    assert_eq!(get_job(&conn, "survivor").unwrap(), sample_job("survivor"));
    assert_eq!(list_jobs(&conn, None).unwrap().len(), 1);
}

#[test]
fn fresh_db_has_no_jobs() {
    let conn = test_db();
    assert!(list_jobs(&conn, None).unwrap().is_empty());
    for status in [
        DownloadStatus::Queued,
        DownloadStatus::Running,
        DownloadStatus::Paused,
        DownloadStatus::Completed,
        DownloadStatus::Failed,
        DownloadStatus::Cancelled,
    ] {
        assert!(list_jobs(&conn, Some(status)).unwrap().is_empty());
    }
    assert_eq!(clear_finished(&conn).unwrap(), 0);
}

// ---------------------------------------------------------------------------
// CRUD
// ---------------------------------------------------------------------------

#[test]
fn insert_and_get_round_trips_every_field() {
    let conn = test_db();
    let mut job = sample_job("full");
    job.platform = Platform::Vimeo;
    job.preset = PresetKind::Best;
    job.status = DownloadStatus::Running;
    job.progress = 42.5;
    job.speed_bps = Some(1_048_576);
    job.eta_secs = Some(30);
    job.filesize = Some(10_485_760);
    job.downloaded = 4_456_448;

    insert_job(&conn, &job).unwrap();
    assert_eq!(get_job(&conn, "full").unwrap(), job);
}

#[test]
fn insert_and_get_with_all_optionals_none() {
    let conn = test_db();
    let mut job = sample_job("nulls");
    job.format_id = None;
    job.platform = Platform::SoundCloud;
    job.preset = PresetKind::ClassicMp3;
    job.output_path = "/music/track.mp3".to_string();

    insert_job(&conn, &job).unwrap();
    let loaded = get_job(&conn, "nulls").unwrap();
    assert_eq!(loaded, job);
    assert_eq!(loaded.format_id, None);
    assert_eq!(loaded.speed_bps, None);
    assert_eq!(loaded.eta_secs, None);
    assert_eq!(loaded.filesize, None);
    assert_eq!(loaded.error, None);
}

#[test]
fn every_platform_and_preset_round_trips() {
    let conn = test_db();
    let platforms = [
        Platform::YouTube,
        Platform::Instagram,
        Platform::Facebook,
        Platform::Twitter,
        Platform::TikTok,
        Platform::Vimeo,
        Platform::Dailymotion,
        Platform::SoundCloud,
        Platform::Twitch,
        Platform::Reddit,
        Platform::Bilibili,
        Platform::Pinterest,
        Platform::Snapchat,
        Platform::LinkedIn,
        Platform::Tumblr,
        Platform::Mixcloud,
        Platform::Bandcamp,
        Platform::Generic,
    ];
    let presets = [
        PresetKind::FastAudio,
        PresetKind::ClassicMp3,
        PresetKind::Fast360,
        PresetKind::High720,
        PresetKind::Best,
    ];

    for (i, platform) in platforms.iter().enumerate() {
        let mut job = sample_job(&format!("platform-{i}"));
        job.platform = *platform;
        job.preset = presets[i % presets.len()];
        job.created_at += i as i64;
        insert_job(&conn, &job).unwrap();
        assert_eq!(get_job(&conn, &job.id).unwrap(), job);
    }
    assert_eq!(list_jobs(&conn, None).unwrap().len(), platforms.len());
}

#[test]
fn duplicate_insert_is_rejected_and_original_kept() {
    let conn = test_db();
    let job = sample_job("dup");
    insert_job(&conn, &job).unwrap();

    let mut impostor = job.clone();
    impostor.title = "Changed Title".to_string();
    assert!(insert_job(&conn, &impostor).is_err());

    assert_eq!(get_job(&conn, "dup").unwrap(), job);
}

#[test]
fn get_missing_job_reports_not_found_with_id() {
    let conn = test_db();
    match get_job(&conn, "missing-id") {
        Err(DbError::NotFound(id)) => assert_eq!(id, "missing-id"),
        other => panic!("expected NotFound, got {other:?}"),
    }
}

#[test]
fn update_overwrites_mutable_fields() {
    let conn = test_db();
    let mut job = sample_job("upd");
    insert_job(&conn, &job).unwrap();

    job.title = "Renamed".to_string();
    job.format_id = Some("137+140".to_string());
    job.preset = PresetKind::Best;
    job.output_path = "/downloads/Renamed.mp4".to_string();
    job.progress = 87.25;
    job.speed_bps = Some(2_097_152);
    job.eta_secs = Some(12);
    job.filesize = Some(20_000_000);
    job.downloaded = 17_450_000;
    job.updated_at += 600;
    update_job(&conn, &job).unwrap();

    assert_eq!(get_job(&conn, "upd").unwrap(), job);
}

#[test]
fn update_missing_job_reports_not_found() {
    let conn = test_db();
    let job = sample_job("ghost");
    match update_job(&conn, &job) {
        Err(DbError::NotFound(id)) => assert_eq!(id, "ghost"),
        other => panic!("expected NotFound, got {other:?}"),
    }
}

#[test]
fn delete_removes_only_that_job() {
    let conn = test_db();
    insert_job(&conn, &sample_job("keep")).unwrap();
    let mut drop_me = sample_job("drop");
    drop_me.created_at += 1;
    insert_job(&conn, &drop_me).unwrap();

    delete_job(&conn, "drop").unwrap();

    assert!(matches!(get_job(&conn, "drop"), Err(DbError::NotFound(_))));
    assert_eq!(get_job(&conn, "keep").unwrap(), sample_job("keep"));
    // Deleting twice is a NotFound, not a silent success.
    assert!(matches!(
        delete_job(&conn, "drop"),
        Err(DbError::NotFound(_))
    ));
}

#[test]
fn list_jobs_is_newest_first() {
    let conn = test_db();
    for (id, created_at) in [("oldest", 100), ("middle", 200), ("newest", 300)] {
        let mut job = sample_job(id);
        job.created_at = created_at;
        job.updated_at = created_at;
        insert_job(&conn, &job).unwrap();
    }

    let ids: Vec<String> = list_jobs(&conn, None)
        .unwrap()
        .into_iter()
        .map(|j| j.id)
        .collect();
    assert_eq!(ids, vec!["newest", "middle", "oldest"]);
}

// ---------------------------------------------------------------------------
// Status transitions
// ---------------------------------------------------------------------------

#[test]
fn happy_path_lifecycle_queued_running_paused_running_completed() {
    let conn = test_db();
    let mut job = sample_job("lifecycle");
    job.filesize = Some(10_000_000);
    insert_job(&conn, &job).unwrap();
    assert_eq!(
        get_job(&conn, "lifecycle").unwrap().status,
        DownloadStatus::Queued
    );

    // Start: progress begins flowing.
    job.progress = 10.0;
    job.downloaded = 1_000_000;
    job.speed_bps = Some(500_000);
    job.eta_secs = Some(18);
    transition(&conn, &mut job, DownloadStatus::Running);

    // Pause: progress is frozen, speed/eta clear.
    job.speed_bps = None;
    job.eta_secs = None;
    transition(&conn, &mut job, DownloadStatus::Paused);
    let paused = get_job(&conn, "lifecycle").unwrap();
    assert_eq!(paused.progress, 10.0);
    assert_eq!(paused.downloaded, 1_000_000);

    // Resume, then finish at 100%.
    transition(&conn, &mut job, DownloadStatus::Running);
    job.progress = 100.0;
    job.downloaded = 10_000_000;
    job.speed_bps = None;
    job.eta_secs = Some(0);
    transition(&conn, &mut job, DownloadStatus::Completed);

    let done = get_job(&conn, "lifecycle").unwrap();
    assert_eq!(done, job);
    assert_eq!(done.progress, 100.0);
    assert_eq!(done.error, None);

    // Status filters follow the job through its lifecycle.
    assert_eq!(
        list_jobs(&conn, Some(DownloadStatus::Completed))
            .unwrap()
            .len(),
        1
    );
    assert!(list_jobs(&conn, Some(DownloadStatus::Running))
        .unwrap()
        .is_empty());
    assert!(list_jobs(&conn, Some(DownloadStatus::Queued))
        .unwrap()
        .is_empty());
}

#[test]
fn failure_transition_records_error_and_retry_requeues() {
    let conn = test_db();
    let mut job = sample_job("flaky");
    insert_job(&conn, &job).unwrap();

    transition(&conn, &mut job, DownloadStatus::Running);
    job.progress = 55.0;
    job.downloaded = 550;
    job.filesize = Some(1_000);
    job.error = Some("HTTP 403 Forbidden".to_string());
    job.speed_bps = None;
    job.eta_secs = None;
    transition(&conn, &mut job, DownloadStatus::Failed);

    let failed = get_job(&conn, "flaky").unwrap();
    assert_eq!(failed.error.as_deref(), Some("HTTP 403 Forbidden"));
    assert_eq!(
        list_jobs(&conn, Some(DownloadStatus::Failed))
            .unwrap()
            .len(),
        1
    );

    // Retry: back to queued with the error and progress cleared, as the
    // manager does before re-enqueueing.
    job.progress = 0.0;
    job.downloaded = 0;
    job.error = None;
    transition(&conn, &mut job, DownloadStatus::Queued);

    let requeued = get_job(&conn, "flaky").unwrap();
    assert_eq!(requeued.status, DownloadStatus::Queued);
    assert_eq!(requeued.error, None);
    assert_eq!(requeued.progress, 0.0);
    assert!(list_jobs(&conn, Some(DownloadStatus::Failed))
        .unwrap()
        .is_empty());
}

#[test]
fn cancel_from_queued_and_from_running() {
    let conn = test_db();

    let mut queued = sample_job("cancel-queued");
    insert_job(&conn, &queued).unwrap();
    transition(&conn, &mut queued, DownloadStatus::Cancelled);

    let mut running = sample_job("cancel-running");
    running.created_at += 1;
    insert_job(&conn, &running).unwrap();
    transition(&conn, &mut running, DownloadStatus::Running);
    running.progress = 25.0;
    transition(&conn, &mut running, DownloadStatus::Cancelled);

    let cancelled = list_jobs(&conn, Some(DownloadStatus::Cancelled)).unwrap();
    assert_eq!(cancelled.len(), 2);
    assert!(list_jobs(&conn, Some(DownloadStatus::Queued))
        .unwrap()
        .is_empty());
    assert!(list_jobs(&conn, Some(DownloadStatus::Running))
        .unwrap()
        .is_empty());
}

#[test]
fn list_filter_matches_each_status_exactly() {
    let conn = test_db();
    let statuses = [
        DownloadStatus::Queued,
        DownloadStatus::Running,
        DownloadStatus::Paused,
        DownloadStatus::Completed,
        DownloadStatus::Failed,
        DownloadStatus::Cancelled,
    ];
    for (i, status) in statuses.iter().enumerate() {
        let mut job = sample_job(&format!("status-{i}"));
        job.status = *status;
        job.created_at += i as i64;
        if *status == DownloadStatus::Failed {
            job.error = Some("boom".to_string());
        }
        insert_job(&conn, &job).unwrap();
    }

    assert_eq!(list_jobs(&conn, None).unwrap().len(), statuses.len());
    for (i, status) in statuses.iter().enumerate() {
        let filtered = list_jobs(&conn, Some(*status)).unwrap();
        assert_eq!(filtered.len(), 1, "filter {status:?}");
        assert_eq!(filtered[0].id, format!("status-{i}"));
        assert_eq!(filtered[0].status, *status);
    }
}

#[test]
fn transitions_of_one_job_do_not_touch_others() {
    let conn = test_db();
    let mut moving = sample_job("moving");
    let still = sample_job("still");
    insert_job(&conn, &moving).unwrap();
    let mut still_later = still.clone();
    still_later.id = "still".to_string();
    still_later.created_at += 1;
    insert_job(&conn, &still_later).unwrap();

    transition(&conn, &mut moving, DownloadStatus::Running);
    transition(&conn, &mut moving, DownloadStatus::Completed);

    let untouched = get_job(&conn, "still").unwrap();
    assert_eq!(untouched, still_later);
    assert_eq!(untouched.status, DownloadStatus::Queued);
}

// ---------------------------------------------------------------------------
// clear_finished
// ---------------------------------------------------------------------------

#[test]
fn clear_finished_removes_terminal_states_and_keeps_active_ones() {
    let conn = test_db();
    let cases = [
        ("done", DownloadStatus::Completed, true),
        ("bad", DownloadStatus::Failed, true),
        ("stopped", DownloadStatus::Cancelled, true),
        ("waiting", DownloadStatus::Queued, false),
        ("going", DownloadStatus::Running, false),
        ("held", DownloadStatus::Paused, false),
    ];
    for (i, (id, status, _)) in cases.iter().enumerate() {
        let mut job = sample_job(id);
        job.status = *status;
        job.created_at += i as i64;
        insert_job(&conn, &job).unwrap();
    }

    let removed = clear_finished(&conn).unwrap();
    assert_eq!(removed, 3);

    let remaining = list_jobs(&conn, None).unwrap();
    assert_eq!(remaining.len(), 3);
    assert!(remaining.iter().all(|j| matches!(
        j.status,
        DownloadStatus::Queued | DownloadStatus::Running | DownloadStatus::Paused
    )));
    for (id, _, was_finished) in &cases {
        assert_eq!(
            get_job(&conn, id).is_err(),
            *was_finished,
            "job {id} presence after clear_finished"
        );
    }

    // Idempotent: nothing left in a terminal state.
    assert_eq!(clear_finished(&conn).unwrap(), 0);
}

#[test]
fn completed_job_survives_until_cleared_then_is_gone() {
    let conn = test_db();
    let mut job = sample_job("finish-line");
    insert_job(&conn, &job).unwrap();
    transition(&conn, &mut job, DownloadStatus::Running);
    job.progress = 100.0;
    transition(&conn, &mut job, DownloadStatus::Completed);

    // Still listed as finished history until explicitly cleared.
    assert_eq!(
        list_jobs(&conn, Some(DownloadStatus::Completed))
            .unwrap()
            .len(),
        1
    );

    assert_eq!(clear_finished(&conn).unwrap(), 1);
    assert!(matches!(
        get_job(&conn, "finish-line"),
        Err(DbError::NotFound(_))
    ));
    assert!(list_jobs(&conn, None).unwrap().is_empty());
}
