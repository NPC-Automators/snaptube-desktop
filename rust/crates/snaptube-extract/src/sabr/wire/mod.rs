//! Hand-written Square Wire-compatible protobuf codecs for the SABR
//! schema (Kotlin `com.snaptube.desktop.extractor.sabr.wire`, Wave K4a).
//!
//! The Kotlin package is flat; this module mirrors that by re-exporting
//! every message and enum type at the `wire` level. Rules that apply to
//! every message here (proto2 semantics, unknown-field preservation,
//! unknown-enum preservation per K7-A2, unpacked repeated encoding with
//! dual-form decode) are documented in `messages_common`.

pub mod codec;
pub mod enums;
pub mod messages_common;
pub mod messages_data;
pub mod messages_onesie;
pub mod messages_request;
pub mod messages_response;
pub mod ump_varint;

pub use codec::{WireError, WireReader, WireResult, WireWriter};
pub use enums::*;
pub use messages_common::*;
pub use messages_data::*;
pub use messages_onesie::*;
pub use messages_request::*;
pub use messages_response::*;
