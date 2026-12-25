//! The race's input handlers 0x496b90 .. 0x4978a0: from an action event to the car model, the camera or the race
//! (`input-controls.md` 3). Owner: input.

use crate::world::World;
use fr3_api::input::InputEvent;

/// Applies one event of a pass. PAUSE and DEBUG_BORDER are the caller's. Handlers act only on a car with control
/// type 5 (0x496c80 .. 0x497400).
pub fn apply(w: &mut World, event: &InputEvent) {
    let _ = (w, event);
    todo!("input: 0x496c80")
}
