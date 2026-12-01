//! Error type shared by all pure-logic code in `snaptube-core`.
//!
//! Ported in spirit from the Kotlin side, where invalid input, unsupported
//! sites and parse failures were surfaced as plain exception messages: here
//! they are distinct variants so callers (db, engine, Tauri commands) can
//! match on the failure class instead of string-matching messages.

use thiserror::Error;

/// Errors produced by the core crate.
#[derive(Debug, Error)]
pub enum CoreError {
    /// The supplied string is not a usable URL (after normalisation).
    #[error("invalid URL: {0}")]
    InvalidUrl(String),

    /// The URL is well-formed but belongs to a platform we do not support.
    #[error("unsupported platform: {0}")]
    UnsupportedPlatform(String),

    /// Input data (subtitle text, yt-dlp output fragments, templates, …)
    /// could not be parsed.
    #[error("parse error: {0}")]
    Parse(String),

    /// Underlying I/O failure (e.g. byte transforms over in-memory readers
    /// in id3/subtitle helpers, or callers mapping their I/O errors in).
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON (de)serialisation failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Convenience alias used throughout the core crate.
pub type CoreResult<T> = Result<T, CoreError>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[test]
    fn invalid_url_display_includes_value() {
        let err = CoreError::InvalidUrl("not a url".to_string());
        assert_eq!(err.to_string(), "invalid URL: not a url");
    }

    #[test]
    fn unsupported_platform_display_includes_value() {
        let err = CoreError::UnsupportedPlatform("example.org".to_string());
        assert_eq!(err.to_string(), "unsupported platform: example.org");
    }

    #[test]
    fn parse_display_includes_value() {
        let err = CoreError::Parse("bad cue timestamp".to_string());
        assert_eq!(err.to_string(), "parse error: bad cue timestamp");
    }

    #[test]
    fn io_error_converts_via_from() {
        let err: CoreError = io::Error::new(io::ErrorKind::NotFound, "missing").into();
        match &err {
            CoreError::Io(inner) => assert_eq!(inner.kind(), io::ErrorKind::NotFound),
            other => panic!("expected Io variant, got {other:?}"),
        }
        assert!(err.to_string().contains("missing"));
    }

    #[test]
    fn json_error_converts_via_from() {
        let json_err = serde_json::from_str::<serde_json::Value>("{invalid").unwrap_err();
        let err: CoreError = json_err.into();
        assert!(matches!(err, CoreError::Json(_)));
        assert!(err.to_string().starts_with("JSON error: "));
    }

    #[test]
    fn core_result_ok_and_err() {
        let ok: CoreResult<u32> = Ok(42);
        assert!(matches!(ok, Ok(42)));

        let err: CoreResult<u32> = Err(CoreError::Parse("nope".to_string()));
        assert!(matches!(err, Err(CoreError::Parse(_))));
    }

    #[test]
    fn question_mark_propagates_io_and_json() {
        fn io_fail() -> CoreResult<()> {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "denied"))?;
            Ok(())
        }
        assert!(matches!(io_fail(), Err(CoreError::Io(_))));

        fn json_fail() -> CoreResult<()> {
            let _: serde_json::Value = serde_json::from_str("{")?;
            Ok(())
        }
        assert!(matches!(json_fail(), Err(CoreError::Json(_))));
    }

    #[test]
    fn error_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<CoreError>();
    }
}
