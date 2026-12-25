//! The screens by group. Each file names its modules, files and addresses.

pub mod career;
pub mod front;
pub mod network;
pub mod setup;

use crate::Module;
use crate::engine::Screen;

/// The screen of a module. Two modules can share a screen object, as in the original.
pub fn screen(module: Module) -> Box<dyn Screen> {
    front::screen(module)
        .or_else(|| setup::screen(module))
        .or_else(|| career::screen(module))
        .or_else(|| network::screen(module))
        .unwrap_or_else(|| panic!("Unknown UI MODULE type {}", module as u8))
}
