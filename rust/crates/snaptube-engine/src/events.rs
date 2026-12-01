//! Download lifecycle events emitted by the engine.
//!
//! Port of the state-flow updates the Kotlin `DownloadManager`
//! (`engine/DownloadManager.kt`) published to the UI whenever a task
//! changed state, a download finished or failed, or the queue itself
//! changed shape. The Rust [`crate::manager::DownloadManager`] fans
//! these out on a `tokio::sync::broadcast` channel, [`crate::download`]
//! sends them over an mpsc channel while a job runs, and the Tauri app
//! forwards every event to the frontend under the single Tauri event
//! name [`EngineEvent::event_name`] returns: `"download-event"`.
//!
//! Wire format: serde internally tagged on `"type"` with camelCase
//! variant names, so the frontend can switch on `event.type` and read
//! the remaining fields directly:
//!
//! - `{"type":"jobUpdated", ...DownloadJob fields (camelCase)...}`
//! - `{"type":"jobCompleted","id":"…","path":"…"}`
//! - `{"type":"jobFailed","id":"…","error":"…"}`
//! - `{"type":"queueChanged"}`

use serde::{Deserialize, Serialize};

use snaptube_core::DownloadJob;

/// A state change in the download engine, broadcast to subscribers
/// (the Tauri app layer, which forwards it as the `"download-event"`
/// Tauri event).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EngineEvent {
    /// A job was created or any of its persisted fields changed
    /// (progress, speed, ETA, status, …). Carries the full job so
    /// listeners can replace their copy wholesale.
    JobUpdated(DownloadJob),
    /// A job finished successfully; `path` is the final file location
    /// on disk (after any post-processing / rename).
    JobCompleted {
        /// Id of the completed [`DownloadJob`].
        id: String,
        /// Final output path of the downloaded file.
        path: String,
    },
    /// A job terminated with an error.
    JobFailed {
        /// Id of the failed [`DownloadJob`].
        id: String,
        /// Human-readable error description.
        error: String,
    },
    /// The queue membership changed (jobs enqueued, removed, or
    /// cleared) without a single job payload to report.
    QueueChanged,
}

impl EngineEvent {
    /// The Tauri event name every [`EngineEvent`] is forwarded under.
    ///
    /// All variants share the one name; listeners distinguish them via
    /// the serde `"type"` tag in the payload.
    pub fn event_name(&self) -> &'static str {
        "download-event"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaptube_core::presets::PresetKind;
    use snaptube_core::{DownloadStatus, Platform};

    fn sample_job() -> DownloadJob {
        DownloadJob {
            id: "job-1".to_string(),
            url: "https://www.youtube.com/watch?v=abc123".to_string(),
            title: "Sample Video".to_string(),
            platform: Platform::YouTube,
            format_id: Some("22".to_string()),
            preset: PresetKind::High720,
            output_path: "/downloads/Sample Video.mp4".to_string(),
            status: DownloadStatus::Running,
            progress: 42.5,
            speed_bps: Some(1_048_576),
            eta_secs: Some(30),
            filesize: Some(10_485_760),
            downloaded: 4_456_448,
            error: None,
            created_at: 1_700_000_000,
            updated_at: 1_700_000_060,
        }
    }

    #[test]
    fn event_name_is_download_event_for_every_variant() {
        let events = [
            EngineEvent::JobUpdated(sample_job()),
            EngineEvent::JobCompleted {
                id: "job-1".to_string(),
                path: "/downloads/Sample Video.mp4".to_string(),
            },
            EngineEvent::JobFailed {
                id: "job-1".to_string(),
                error: "network unreachable".to_string(),
            },
            EngineEvent::QueueChanged,
        ];
        for event in &events {
            assert_eq!(event.event_name(), "download-event");
        }
    }

    #[test]
    fn job_updated_serializes_tagged_with_camel_case_job_fields() {
        let event = EngineEvent::JobUpdated(sample_job());
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["type"], "jobUpdated");
        assert_eq!(value["id"], "job-1");
        assert_eq!(value["title"], "Sample Video");
        assert_eq!(value["formatId"], "22");
        assert_eq!(value["outputPath"], "/downloads/Sample Video.mp4");
        assert_eq!(value["status"], "running");
        assert_eq!(value["speedBps"], 1_048_576);
        assert_eq!(value["etaSecs"], 30);
        assert_eq!(value["createdAt"], 1_700_000_000_i64);
        assert_eq!(value["updatedAt"], 1_700_000_060_i64);
    }

    #[test]
    fn job_updated_round_trips() {
        let event = EngineEvent::JobUpdated(sample_job());
        let json = serde_json::to_string(&event).unwrap();
        let back: EngineEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, event);
    }

    #[test]
    fn job_completed_serializes_and_round_trips() {
        let event = EngineEvent::JobCompleted {
            id: "job-1".to_string(),
            path: "/downloads/Sample Video.mp4".to_string(),
        };
        let json = serde_json::to_string(&event).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["type"], "jobCompleted");
        assert_eq!(value["id"], "job-1");
        assert_eq!(value["path"], "/downloads/Sample Video.mp4");
        let back: EngineEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, event);
    }

    #[test]
    fn job_failed_serializes_and_round_trips() {
        let event = EngineEvent::JobFailed {
            id: "job-9".to_string(),
            error: "yt-dlp exited with an error".to_string(),
        };
        let json = serde_json::to_string(&event).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["type"], "jobFailed");
        assert_eq!(value["id"], "job-9");
        assert_eq!(value["error"], "yt-dlp exited with an error");
        let back: EngineEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, event);
    }

    #[test]
    fn queue_changed_serializes_as_bare_tag_and_round_trips() {
        let event = EngineEvent::QueueChanged;
        let json = serde_json::to_string(&event).unwrap();
        assert_eq!(json, r#"{"type":"queueChanged"}"#);
        let back: EngineEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, event);
    }

    #[test]
    fn unknown_type_tag_is_rejected() {
        let result = serde_json::from_str::<EngineEvent>(r#"{"type":"jobExploded"}"#);
        assert!(result.is_err());
    }
}
