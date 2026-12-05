//! Error model, ported from the Kotlin `ExtractError` /
//! `ExtractionException` in `ExtractorFramework.kt` (original:
//! `models/ExtractError` and `common/ExtractException`, EXTRACTOR-RE.md
//! §1.1). Names and integer codes are verbatim.

use std::fmt;

/// Original: `models/ExtractError` (§1.1), names verbatim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExtractError {
    Ok,
    ExtrasRequired,
    IoException,
    NoVideo,
    NotSupported,
    UnhandledException,
    Other,
}

impl ExtractError {
    /// The Kotlin enum name in SCREAMING_SNAKE form (e.g. `"NO_VIDEO"`).
    pub fn name(&self) -> &'static str {
        match self {
            ExtractError::Ok => "OK",
            ExtractError::ExtrasRequired => "EXTRAS_REQUIRED",
            ExtractError::IoException => "IO_EXCEPTION",
            ExtractError::NoVideo => "NO_VIDEO",
            ExtractError::NotSupported => "NOT_SUPPORTED",
            ExtractError::UnhandledException => "UNHANDLED_EXCEPTION",
            ExtractError::Other => "OTHER",
        }
    }
}

/// Integer error codes from the Kotlin `ExtractionException` companion
/// object (EXTRACTOR-RE.md §1.1, `common/ExtractException`), verbatim.
pub mod codes {
    pub const ERR_UNKNOWN: i32 = 0;
    pub const ERR_INVALID_URL: i32 = 1;
    pub const ERR_UNSUPPORTED_ENCODING: i32 = 2;
    pub const ERR_NETWORK: i32 = 3;
    pub const ERR_DOWNLOAD_HTML: i32 = 4;
    pub const ERR_INVALID_HTML: i32 = 5;
    pub const ERR_PARSE: i32 = 6;
    pub const ERR_DECIPHER: i32 = 7;
    pub const ERR_SERVER: i32 = 8;
    pub const ERR_JSON_EXCEPTION: i32 = 9;
    pub const ERR_NOT_PLAYABLE: i32 = 10;
    pub const ERR_VIDEO_STRICT: i32 = 11;
    pub const ERR_MEDIA_UNAVAILABLE: i32 = 12;
    pub const ERR_EXTRACTOR_STRATEGY: i32 = 13;
    pub const ERR_NETWORK_IO_EXCEPTION: i32 = 14;
    pub const ERR_YOUTUBE_DOWNLOAD_HOST_PAGE: i32 = 15;
    pub const ERR_DISABLE_RETRY: i32 = 16;
    pub const ERR_HLS_LIVE_STREAM: i32 = 17;
    pub const ERR_HTTP_ERROR: i32 = 18;
    pub const ERR_ADDON_EXTRACT: i32 = 19;
    pub const ERR_REGEX: i32 = 20;
    pub const ERR_HOST_COMPAT: i32 = 21;
    pub const ERR_PLAYER_JS: i32 = 22;
    pub const ERR_POTOKEN_EXPERIMENTS_BROKEN_FORMAT: i32 = 23;
    pub const ERR_POTOKEN_EXTRACT_FAIL: i32 = 24;
    pub const ERR_ONESIE_REQUEST: i32 = 25;
    pub const ERR_OTHER_IO_EXCEPTION: i32 = 26;
    // Note: ERR_PIRATE_APK is also 27 in the source (duplicate code); the
    // Kotlin companion declares only ERR_CONTENT_INCOMPLETE for 27.
    pub const ERR_CONTENT_INCOMPLETE: i32 = 27;
    pub const ERR_ILLEGAL_ARGUMENT: i32 = 28;
    pub const ERR_UNSUPPORTED_OPERATION: i32 = 29;

    // Login band.
    pub const ERR_LOGIN_STATUS: i32 = 100;
    pub const ERR_LOGIN_REQUIRED_BOT: i32 = 101;
    pub const ERR_LOGIN_REQUIRED_AGE_GATED: i32 = 102;
    pub const ERR_LOGIN_REQUIRED_OTHER: i32 = 103;
    pub const ERR_LOGIN_REQUIRED_UPPER: i32 = 199;
}

/// Extraction failure carrying an [`ExtractError`] plus the original's
/// integer code (original: `common/ExtractException`, whose message format
/// is `"[<code>] <msg>"`, §1.1).
///
/// The Kotlin class also carries an optional `cause: Throwable?`; Rust
/// error chaining is left to callers wrapping this type, so there is no
/// cause field here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractionException {
    pub error: ExtractError,
    pub code: i32,
    pub message: String,
}

impl ExtractionException {
    pub fn new(error: ExtractError, code: i32, message: impl Into<String>) -> Self {
        ExtractionException {
            error,
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for ExtractionException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for ExtractionException {}

/// Result alias for extraction operations.
pub type ExtractResult<T> = Result<T, ExtractionException>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_format_is_bracketed_code_then_message() {
        let e = ExtractionException::new(ExtractError::Other, 7, "msg");
        assert_eq!("[7] msg", e.to_string());
    }

    #[test]
    fn error_names_are_kotlin_screaming_snake() {
        assert_eq!("OK", ExtractError::Ok.name());
        assert_eq!("EXTRAS_REQUIRED", ExtractError::ExtrasRequired.name());
        assert_eq!("IO_EXCEPTION", ExtractError::IoException.name());
        assert_eq!("NO_VIDEO", ExtractError::NoVideo.name());
        assert_eq!("NOT_SUPPORTED", ExtractError::NotSupported.name());
        assert_eq!(
            "UNHANDLED_EXCEPTION",
            ExtractError::UnhandledException.name()
        );
        assert_eq!("OTHER", ExtractError::Other.name());
    }

    #[test]
    fn code_constants_spot_check() {
        assert_eq!(0, codes::ERR_UNKNOWN);
        assert_eq!(1, codes::ERR_INVALID_URL);
        assert_eq!(7, codes::ERR_DECIPHER);
        assert_eq!(24, codes::ERR_POTOKEN_EXTRACT_FAIL);
        assert_eq!(27, codes::ERR_CONTENT_INCOMPLETE);
        assert_eq!(29, codes::ERR_UNSUPPORTED_OPERATION);
        assert_eq!(100, codes::ERR_LOGIN_STATUS);
        assert_eq!(101, codes::ERR_LOGIN_REQUIRED_BOT);
        assert_eq!(102, codes::ERR_LOGIN_REQUIRED_AGE_GATED);
        assert_eq!(103, codes::ERR_LOGIN_REQUIRED_OTHER);
        assert_eq!(199, codes::ERR_LOGIN_REQUIRED_UPPER);
    }
}
