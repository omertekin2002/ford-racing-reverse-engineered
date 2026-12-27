//! The screens by group. Each file names its modules, files and addresses.

pub mod career;
pub mod front;
pub mod network;
pub mod setup;

use crate::Module;
use crate::engine::Screen;

/// Whether a module has a screen.
pub fn exists(module: Module) -> bool {
    find(module).is_some()
}

/// The screen of a module. Modules whose screens name the same file share one screen object, as in the original: the
/// first one stays, with its state.
pub fn screen(module: Module) -> Box<dyn Screen> {
    find(module).unwrap_or_else(|| panic!("Unknown UI MODULE type {}", module as u8))
}

fn find(module: Module) -> Option<Box<dyn Screen>> {
    file(module)
        .or_else(|| front::screen(module))
        .or_else(|| setup::screen(module))
        .or_else(|| career::screen(module))
        .or_else(|| network::screen(module))
}

/// FILE.UI belongs to the engine.
fn file(module: Module) -> Option<Box<dyn Screen>> {
    match module {
        Module::FileAutosave | Module::FileLoad | Module::FileLoadAtBootup | Module::FileSave => {
            Some(Box::new(crate::engine::file::FileScreen))
        }
        _ => None,
    }
}
