//! The plain data that crosses the borders between the parts of the port. No logic lives here.
//!
//! | module | from | to |
//! |---|---|---|
//! | [`input`] | `fr3-input` (devices, bindings) | `fr3-sim` (driving), `fr3-ui` (menus) |
//! | [`sound`] | `fr3-sim`, `fr3-ui` | `fr3-audio` |
//! | [`draw`] | `fr3-sim` | `fr3-render` |
//! | [`ui2d`] | `fr3-ui` (menus, HUD) | `fr3-render` |
//!
//! `fr3-play` moves the data; the producing and consuming crates do not depend on each other. How to change a type here:
//! `docs/original/PORT.md`, "Shared types".
#![deny(missing_docs)]

pub mod draw;
pub mod input;
pub mod sound;
pub mod ui2d;
