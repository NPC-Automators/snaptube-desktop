#![forbid(unsafe_code)]
//! Pure logic for Snaptube Desktop: models, site catalog, URL detection,
//! format/filename utilities, presets, ID3 and subtitle transforms.
//! No I/O, no processes — everything here is unit-testable in isolation.

pub mod detect;
pub mod error;
pub mod feed_model;
pub mod filename;
pub mod format_utils;
pub mod id3;
pub mod ids;
pub mod lang;
pub mod model;
pub mod playlist;
pub mod presets;
pub mod quality;
pub mod site;
pub mod sites;
pub mod subtitle;
pub mod text;
pub mod ui_model;

pub use error::{CoreError, CoreResult};
pub use model::*;
pub use presets::{Preset, PresetKind};
pub use site::{Platform, SiteDefinition};
