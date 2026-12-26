//! Ford Racing 3: the game itself (`race-flow.md`), natively and in the browser.
//!
//! | module | what |
//! |---|---|
//! | [`gameflow`] | the game from its start to its end |
//! | [`host`] | its border to the program around it |
//! | [`files`] | game directory and packs |
//! | `settings` | command line and registry of the original |
//! | [`window`], [`keyboard`], [`pads`] | window, keys, pads, display |
//! | `web` | the browser's side |
//! | `capture` | plays a script without a window and writes pictures, states and sound |

#[cfg(not(target_arch = "wasm32"))]
pub mod capture;
pub mod files;
pub mod gameflow;
pub mod host;
pub mod keyboard;
pub mod pads;
#[cfg(not(target_arch = "wasm32"))]
pub mod settings;
#[cfg(target_arch = "wasm32")]
pub mod web;
pub mod window;
