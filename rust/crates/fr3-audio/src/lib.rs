//! The game's sound: [`original`] is the port of the original's sound system, checked against its code call by call.
//!
//! The core does no I/O and builds for `wasm32-unknown-unknown`. With the feature `output`, on by default, [`original::output`] plays it on a
//! device of the computer.

pub mod original;
