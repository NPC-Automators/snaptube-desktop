//! SABR (Server-side Adaptive BitRate) support, ported from the Kotlin
//! `com.snaptube.desktop.extractor.sabr` package (Wave K4a/K4b).
//!
//! Wave R6: the hand-written protobuf wire codecs (`wire`) and the UMP
//! stream reader (`ump`). The playback data source, session state and
//! the UMP request helper land in R7 — `UmpRequestHelper` is inseparable
//! from `UmpSessionState`/`FormatState` (Kotlin `SabrState.kt`), so it
//! ports together with them rather than against stubs here.

pub mod ump;
pub mod wire;

pub use ump::{UmpPart, UmpStreamReader};
