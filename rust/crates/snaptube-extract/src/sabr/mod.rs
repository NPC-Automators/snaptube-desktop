//! SABR (Server-side Adaptive BitRate) support, ported from the Kotlin
//! `com.snaptube.desktop.extractor.sabr` package (Wave K4a/K4b).
//!
//! Wave R6: the hand-written protobuf wire codecs (`wire`) and the UMP
//! stream reader (`ump`). Wave R7: the session state and part
//! dispatcher (`state`), the UMP request helper (`request`), the
//! playback descriptor (`descriptor`), the format-selection strategy
//! (`strategy`), paired-audio resolution (`paired_audio`) and the
//! playback data source (`playback`).

// The wire decode loops deliberately mirror the Kotlin `when`/`if`
// structure (one match arm per field, the wire-type check inside the
// arm) so every codec can be audited field-by-field against the
// reference implementation; collapsing them into match guards would
// obscure that correspondence across all 59 message codecs.
#![allow(clippy::collapsible_match)]

/// Playback descriptor: the formats/URLs a SABR session plays from
/// (Kotlin `SabrDescriptor.kt`).
pub mod descriptor;
/// Paired-audio resolution for muxed playback (Kotlin
/// `SabrPairedAudio.kt`).
pub mod paired_audio;
/// The SABR playback data source (Kotlin `SabrPlaybackDataSource.kt`).
pub mod playback;
/// The UMP request helper: the session request/response loop (Kotlin
/// `UmpRequestHelper.kt`).
pub mod request;
/// UMP session state and the part dispatcher (Kotlin `SabrState.kt`).
pub mod state;
/// Format-selection strategy (Kotlin `SabrFormatStrategy.kt`).
pub mod strategy;
pub mod ump;
pub mod wire;

pub use state::{
    deliver_events, media_header_duration_ms, media_header_start_ms, ConsumedRange, FormatState,
    MediaBlock, MediaBlockReader, SessionEvent, UmpException, UmpResponseSummary,
    UmpSessionCallback, UmpSessionState,
};
pub use ump::{UmpPart, UmpStreamReader};
