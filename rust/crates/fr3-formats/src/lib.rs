//! File format parsers and decoders for the Rust rewrite of the Ford Racing 3 engine.
//!
//! Every parser takes bytes already read and unpacked (by `fr3-vfs`), does no I/O and builds for
//! `wasm32-unknown-unknown`. Malformed input returns an error instead of panicking.
//!
//! [`data`] reads the text files as the original's own loaders do and is what the port uses. [`databases`], [`ui_script`] and
//! [`tlate`] are reimplementations of the TypeScript code in `engine/src/formats/` for the older crates; they go with them.
//! The binary formats ([`dxt`], [`xbx`], [`scene`], [`pcg`], [`spc`], [`fonts`]) serve both.
#![forbid(unsafe_code)]

pub mod data;
pub mod databases;
pub mod dxt;
pub mod fonts;
pub mod js_map;
pub mod le;
pub mod pcg;
pub mod scene;
pub mod spc;
pub mod text;
pub mod tlate;
pub mod ui_script;
pub mod xbx;
