#![forbid(unsafe_code)]
//! Engine for Snaptube Desktop: yt-dlp/ffmpeg process orchestration,
//! the download manager, and the localhost bridge server used by the
//! browser extension. External tools are always spawned as argv arrays —
//! never through a shell.

pub mod bridge;
pub mod bridge_model;
pub mod cleaner;
pub mod clipboard;
pub mod comments;
pub mod deeplink;
pub mod download;
pub mod error;
pub mod events;
pub mod extinstall;
pub mod extract;
pub mod extract_http;
pub mod extract_js;
pub mod feed;
pub mod ffmpeg;
pub mod manager;
pub mod net;
pub mod probe;
pub mod ratelimit;
pub mod sabr_transport;
pub mod subscribe_update;
pub mod suggest;
pub mod thumbnail;
pub mod toolchain;
pub mod ytdlp_args;
pub mod ytdlp_parse;

pub use error::{EngineError, EngineResult};
