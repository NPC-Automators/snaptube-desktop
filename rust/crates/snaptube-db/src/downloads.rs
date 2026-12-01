//! Download job persistence: CRUD for [`DownloadJob`] rows in the
//! `downloads` table.
//!
//! Port of the task bookkeeping in the Kotlin `DownloadManager`
//! (`saveTask` / `updateTask` / the in-memory task list), moved from
//! ad-hoc files to SQLite. The engine's download manager calls these
//! functions on every state change so the queue survives restarts.
//!
//! Enum columns (`platform`, `preset`, `status`) are stored as the
//! plain serde string values of the core types (`"youtube"`,
//! `"high720"`, `"queued"`, …), matching how they cross the Tauri
//! boundary, so the database stays readable and forward-compatible.

use rusqlite::{params, Connection, Row};

use snaptube_core::{DownloadJob, DownloadStatus};

use crate::error::{DbError, DbResult};

/// All `downloads` columns, in table order, for explicit SELECT lists.
const COLUMNS: &str = "id, url, title, platform, format_id, preset, \
    output_path, status, progress, speed_bps, eta_secs, filesize, \
    downloaded, error, created_at, updated_at";

/// Encode a serde string enum as its bare string value (`"youtube"`).
fn enum_to_str<T: serde::Serialize>(value: &T) -> DbResult<String> {
    let json = serde_json::to_string(value).map_err(snaptube_core::CoreError::from)?;
    Ok(json.trim_matches('"').to_string())
}

/// Decode a bare string value back into a serde string enum.
fn enum_from_str<T: serde::de::DeserializeOwned>(raw: &str) -> DbResult<T> {
    let quoted = format!("\"{raw}\"");
    serde_json::from_str(&quoted)
        .map_err(snaptube_core::CoreError::from)
        .map_err(DbError::from)
}

/// Map one `downloads` row onto a [`DownloadJob`].
fn job_from_row(row: &Row<'_>) -> rusqlite::Result<DbResult<DownloadJob>> {
    let platform_raw: String = row.get("platform")?;
    let preset_raw: String = row.get("preset")?;
    let status_raw: String = row.get("status")?;
    Ok((|| {
        Ok(DownloadJob {
            id: row.get("id")?,
            url: row.get("url")?,
            title: row.get("title")?,
            platform: enum_from_str(&platform_raw)?,
            format_id: row.get("format_id")?,
            preset: enum_from_str(&preset_raw)?,
            output_path: row.get("output_path")?,
            status: enum_from_str(&status_raw)?,
            progress: row.get("progress")?,
            speed_bps: row.get("speed_bps")?,
            eta_secs: row.get("eta_secs")?,
            filesize: row.get("filesize")?,
            downloaded: row.get("downloaded")?,
            error: row.get("error")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    })())
}

/// Flatten a row-mapping result, surfacing data errors as [`DbError`].
fn collect_job(row: &Row<'_>) -> rusqlite::Result<DownloadJob> {
    match job_from_row(row) {
        Ok(Ok(job)) => Ok(job),
        Ok(Err(err)) => Err(rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                err.to_string(),
            )),
        )),
        Err(err) => Err(err),
    }
}

/// Insert a new download job. Fails with [`DbError::Sql`] if a job with
/// the same id already exists; use [`update_job`] for existing jobs.
pub fn insert_job(conn: &Connection, job: &DownloadJob) -> DbResult<()> {
    conn.execute(
        &format!(
            "INSERT INTO downloads ({COLUMNS}) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)"
        ),
        params![
            job.id,
            job.url,
            job.title,
            enum_to_str(&job.platform)?,
            job.format_id,
            enum_to_str(&job.preset)?,
            job.output_path,
            enum_to_str(&job.status)?,
            job.progress,
            job.speed_bps,
            job.eta_secs,
            job.filesize,
            job.downloaded,
            job.error,
            job.created_at,
            job.updated_at,
        ],
    )?;
    Ok(())
}

/// Overwrite every mutable field of an existing job (matched by id).
/// Returns [`DbError::NotFound`] when no job has that id.
pub fn update_job(conn: &Connection, job: &DownloadJob) -> DbResult<()> {
    let affected = conn.execute(
        "UPDATE downloads SET url = ?2, title = ?3, platform = ?4, \
         format_id = ?5, preset = ?6, output_path = ?7, status = ?8, \
         progress = ?9, speed_bps = ?10, eta_secs = ?11, filesize = ?12, \
         downloaded = ?13, error = ?14, created_at = ?15, updated_at = ?16 \
         WHERE id = ?1",
        params![
            job.id,
            job.url,
            job.title,
            enum_to_str(&job.platform)?,
            job.format_id,
            enum_to_str(&job.preset)?,
            job.output_path,
            enum_to_str(&job.status)?,
            job.progress,
            job.speed_bps,
            job.eta_secs,
            job.filesize,
            job.downloaded,
            job.error,
            job.created_at,
            job.updated_at,
        ],
    )?;
    if affected == 0 {
        return Err(DbError::NotFound(job.id.clone()));
    }
    Ok(())
}

/// Fetch one job by id. Returns [`DbError::NotFound`] when absent.
pub fn get_job(conn: &Connection, id: &str) -> DbResult<DownloadJob> {
    let mut stmt =
        conn.prepare(&format!("SELECT {COLUMNS} FROM downloads WHERE id = ?1"))?;
    let job = stmt
        .query_row(params![id], collect_job)
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound(id.to_string())
            }
            other => DbError::Sql(other),
        })?;
    Ok(job)
}

/// List jobs, newest first, optionally filtered to one status.
pub fn list_jobs(
    conn: &Connection,
    status: Option<DownloadStatus>,
) -> DbResult<Vec<DownloadJob>> {
    match status {
        Some(status) => {
            let mut stmt = conn.prepare(&format!(
                "SELECT {COLUMNS} FROM downloads WHERE status = ?1 \
                 ORDER BY created_at DESC, id ASC"
            ))?;
            let rows = stmt.query_map(params![enum_to_str(&status)?], collect_job)?;
            collect_rows(rows)
        }
        None => {
            let mut stmt = conn.prepare(&format!(
                "SELECT {COLUMNS} FROM downloads \
                 ORDER BY created_at DESC, id ASC"
            ))?;
            let rows = stmt.query_map([], collect_job)?;
            collect_rows(rows)
        }
    }
}

fn collect_rows(
    rows: rusqlite::MappedRows<'_, impl FnMut(&Row<'_>) -> rusqlite::Result<DownloadJob>>,
) -> DbResult<Vec<DownloadJob>> {
    let mut jobs = Vec::new();
    for row in rows {
        jobs.push(row?);
    }
    Ok(jobs)
}

/// Delete one job by id. Returns [`DbError::NotFound`] when absent.
pub fn delete_job(conn: &Connection, id: &str) -> DbResult<()> {
    let affected = conn.execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(DbError::NotFound(id.to_string()));
    }
    Ok(())
}

/// Delete every job in a terminal state (completed, failed or
/// cancelled) and return how many rows were removed. Queued, running
/// and paused jobs are kept.
pub fn clear_finished(conn: &Connection) -> DbResult<usize> {
    let removed = conn.execute(
        "DELETE FROM downloads WHERE status IN ('completed', 'failed', 'cancelled')",
        [],
    )?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaptube_core::{Platform, PresetKind};

    use crate::conn::open_in_memory;
    use crate::schema::migrate;

    fn test_conn() -> Connection {
        let conn = open_in_memory().expect("open in-memory db");
        migrate(&conn).expect("migrate schema");
        conn
    }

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

    #[test]
    fn insert_and_get_round_trips_all_fields() {
        let conn = test_conn();
        let mut job = sample_job("job-1");
        job.status = DownloadStatus::Running;
        job.progress = 42.5;
        job.speed_bps = Some(1_048_576);
        job.eta_secs = Some(30);
        job.filesize = Some(10_485_760);
        job.downloaded = 4_456_448;

        insert_job(&conn, &job).unwrap();
        let loaded = get_job(&conn, "job-1").unwrap();
        assert_eq!(loaded, job);
    }

    #[test]
    fn insert_and_get_with_null_optionals() {
        let conn = test_conn();
        let mut job = sample_job("job-nulls");
        job.format_id = None;
        job.platform = Platform::SoundCloud;
        job.preset = PresetKind::ClassicMp3;

        insert_job(&conn, &job).unwrap();
        let loaded = get_job(&conn, "job-nulls").unwrap();
        assert_eq!(loaded, job);
        assert_eq!(loaded.format_id, None);
        assert_eq!(loaded.speed_bps, None);
        assert_eq!(loaded.error, None);
    }

    #[test]
    fn get_missing_job_is_not_found() {
        let conn = test_conn();
        let err = get_job(&conn, "nope").unwrap_err();
        assert!(matches!(err, DbError::NotFound(ref id) if id == "nope"));
    }

    #[test]
    fn duplicate_insert_fails() {
        let conn = test_conn();
        let job = sample_job("dup");
        insert_job(&conn, &job).unwrap();
        assert!(insert_job(&conn, &job).is_err());
    }

    #[test]
    fn update_job_changes_fields() {
        let conn = test_conn();
        let mut job = sample_job("job-upd");
        insert_job(&conn, &job).unwrap();

        job.status = DownloadStatus::Failed;
        job.progress = 87.25;
        job.downloaded = 9_000_000;
        job.error = Some("network error".to_string());
        job.updated_at = 1_700_000_600;
        update_job(&conn, &job).unwrap();

        let loaded = get_job(&conn, "job-upd").unwrap();
        assert_eq!(loaded, job);
        assert_eq!(loaded.status, DownloadStatus::Failed);
        assert_eq!(loaded.error.as_deref(), Some("network error"));
    }

    #[test]
    fn update_missing_job_is_not_found() {
        let conn = test_conn();
        let job = sample_job("ghost");
        let err = update_job(&conn, &job).unwrap_err();
        assert!(matches!(err, DbError::NotFound(_)));
    }

    #[test]
    fn list_jobs_newest_first_and_filter_by_status() {
        let conn = test_conn();
        let mut older = sample_job("older");
        older.created_at = 100;
        older.updated_at = 100;
        let mut newer = sample_job("newer");
        newer.created_at = 200;
        newer.updated_at = 200;
        newer.status = DownloadStatus::Completed;
        insert_job(&conn, &older).unwrap();
        insert_job(&conn, &newer).unwrap();

        let all = list_jobs(&conn, None).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, "newer");
        assert_eq!(all[1].id, "older");

        let queued = list_jobs(&conn, Some(DownloadStatus::Queued)).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].id, "older");

        let running = list_jobs(&conn, Some(DownloadStatus::Running)).unwrap();
        assert!(running.is_empty());
    }

    #[test]
    fn delete_job_removes_row() {
        let conn = test_conn();
        insert_job(&conn, &sample_job("job-del")).unwrap();
        delete_job(&conn, "job-del").unwrap();
        assert!(matches!(
            get_job(&conn, "job-del"),
            Err(DbError::NotFound(_))
        ));
        assert!(matches!(
            delete_job(&conn, "job-del"),
            Err(DbError::NotFound(_))
        ));
    }

    #[test]
    fn clear_finished_keeps_active_jobs() {
        let conn = test_conn();
        let mut completed = sample_job("done");
        completed.status = DownloadStatus::Completed;
        let mut failed = sample_job("bad");
        failed.status = DownloadStatus::Failed;
        failed.created_at += 1;
        let mut cancelled = sample_job("stop");
        cancelled.status = DownloadStatus::Cancelled;
        cancelled.created_at += 2;
        let mut paused = sample_job("hold");
        paused.status = DownloadStatus::Paused;
        paused.created_at += 3;

        for job in [&completed, &failed, &cancelled, &paused] {
            insert_job(&conn, job).unwrap();
        }
        insert_job(&conn, &sample_job("queued")).unwrap();

        let removed = clear_finished(&conn).unwrap();
        assert_eq!(removed, 3);

        let remaining = list_jobs(&conn, None).unwrap();
        assert_eq!(remaining.len(), 2);
        assert!(remaining.iter().all(|j| matches!(
            j.status,
            DownloadStatus::Queued | DownloadStatus::Paused
        )));

        // Clearing again is a no-op.
        assert_eq!(clear_finished(&conn).unwrap(), 0);
    }
}
