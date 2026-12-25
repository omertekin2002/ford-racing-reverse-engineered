//! Title, profiles, main menu, options, controls, message texts (`ui-front.md`). Task: ui-front.

use crate::Module;
use crate::engine::Screen;

/// The screen of a module of this group.
pub fn screen(module: Module) -> Option<Box<dyn Screen>> {
    let _ = module;
    None
}
