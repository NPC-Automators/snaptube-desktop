#![forbid(unsafe_code)]
//! SQLite persistence for Snaptube Desktop (rusqlite, bundled engine, WAL mode).

pub mod bookmarks;
pub mod conn;
pub mod downloads;
pub mod error;
pub mod history;
pub mod library;
pub mod playlists;
pub mod schema;
pub mod settings;
pub mod stats;
pub mod subscriptions;
pub mod trash;
pub mod vault;

pub use error::{DbError, DbResult};
