//! Vehicle physics for the Rust rewrite of the Ford Racing 3 engine.
//!
//! This crate is ported bottom-up from `engine/src/physics/`. It starts with the vehicle model's pure, stateless
//! functions in `vehiclePhysics.ts` ([`vehicle`]), which take only `fr3-formats` records and scalars, and the
//! JavaScript number semantics they are written in ([`js`]), then the car setup `VehiclePhysics`'s constructor derives
//! ([`setup`]). Every function returns the same `f64` as its TypeScript counterpart, bit for bit, edge cases included
//! (`-0`, NaN, infinities and missing table entries); the oracle tests (`tests/oracle.rs`, `tests/setup_oracle.rs`)
//! check that against the TypeScript engine on every installed car and on fuzzed records.
//!
//! The crate does no I/O and builds for `wasm32-unknown-unknown`.
#![forbid(unsafe_code)]

pub mod js;
pub mod jsmath;
pub mod setup;
pub mod sim;
pub mod track;
pub mod track_spatial;
pub mod vehicle;

pub use js::{clamp, lerp};
pub use setup::*;
pub use vehicle::*;
