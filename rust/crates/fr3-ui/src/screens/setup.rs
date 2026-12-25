//! Mode, car, track, race options, loading (`ui-race-setup.md`). Task: ui-race-setup.

use crate::Module;
use crate::engine::Screen;

/// The screen of a module of this group.
pub fn screen(module: Module) -> Option<Box<dyn Screen>> {
    let _ = module;
    None
}
