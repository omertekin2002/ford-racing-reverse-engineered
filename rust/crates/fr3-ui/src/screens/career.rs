//! Competition, challenge, pause, results, records, rewards, details (`ui-career.md`). Task: ui-career.

use crate::Module;
use crate::engine::Screen;

/// The screen of a module of this group.
pub fn screen(module: Module) -> Option<Box<dyn Screen>> {
    let _ = module;
    None
}
