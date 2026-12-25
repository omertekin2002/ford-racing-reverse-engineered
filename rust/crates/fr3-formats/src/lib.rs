//! File format parsers and decoders for the Rust rewrite of the Ford Racing 3 engine.
//!
//! Every parser takes bytes already read and unpacked (by `fr3-vfs`), does no I/O and builds for
//! `wasm32-unknown-unknown`. Each module names the TypeScript code in `engine/src/formats/` it reimplements, and
//! matches it exactly, bugs included: malformed input returns an error instead of panicking.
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
