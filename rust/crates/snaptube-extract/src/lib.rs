#![forbid(unsafe_code)]
//! Port of the recovered native extractor (Kotlin `main`,
//! `com.snaptube.desktop.extractor`), per the "Extractor Port Program"
//! addendum in `rust/CONTRACT.md`.
//!
//! Wave R1: framework + error model, the 32-entry YouTube client table,
//! and the model types extraction returns. Later waves add the transport
//! traits, cookie handling and the Innertube client (`transport`,
//! `cookies`, `innertube`).

pub mod audio_tracks;
pub mod clients;
pub mod codec_table;
pub mod cookies;
pub mod decipher_stages;
pub mod error;
pub mod framework;
pub mod gvs;
pub mod innertube;
pub mod js_engine;
pub mod model;
pub mod movie_config;
pub mod mux_pairing;
pub mod nsig_chain;
pub mod player_pot;
pub mod po_token;
pub mod sabr;
pub mod signature;
pub mod streaming_parser;
pub mod transport;
pub mod xf5;

pub use clients::{ClientSpec, YouTubeClientConfig};
pub use error::{ExtractError, ExtractResult, ExtractionException};
pub use framework::{
    fix_url, ExtractorRegistry, PageContext, PartialResultListener, SiteExtractor,
};
pub use model::{ExtractedMediaInfo, FormatOption, MediaItem, MediaKind, SubtitleOption};
