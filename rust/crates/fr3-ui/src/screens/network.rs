//! Network menus and lobby (`multiplayer.md` 8.1). Task: multiplayer.

use crate::Module;
use crate::engine::Screen;

/// The screen of a module of this group.
pub fn screen(module: Module) -> Option<Box<dyn Screen>> {
    let _ = module;
    None
}
