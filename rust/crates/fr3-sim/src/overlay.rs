//! The clock of the HUD queue and what is put into it (`hud.md` 9). Owner: hud.

use crate::world::World;
use crate::world::overlay::{StepDone, Words};

/// 0x52d1d0, once per tick: steps that end run their `StepDone`; GO releases the cars through
/// [`crate::session::race_go`].
pub fn update(w: &mut World) {
    let _ = w;
    todo!("hud: 0x52d1d0")
}

/// 0x531670: 3, 2, 1, GO.
pub fn countdown(w: &mut World) {
    let _ = w;
    todo!("hud: 0x531670")
}

/// 0x531e70: banner of one line.
pub fn banner(w: &mut World, player: usize, text: Words) {
    let _ = (w, player, text);
    todo!("hud: 0x531e70")
}

/// 0x532090: banner of two lines.
pub fn banner2(w: &mut World, player: usize, a: Words, b: Words) {
    let _ = (w, player, a, b);
    todo!("hud: 0x532090")
}

/// 0x531b70: bonus word, then the two lines that `follow` stands for.
pub fn bonus(w: &mut World, word: Words, follow: StepDone) {
    let _ = (w, word, follow);
    todo!("hud: 0x531b70")
}

/// 0x530cf0: cars that are out, worst last.
pub fn eliminated(w: &mut World, player: usize, names: &[Words], leaving: usize) {
    let _ = (w, player, names, leaving);
    todo!("hud: 0x530cf0")
}

/// 0x5311b0: DUEL, beaten opponents under the player's name.
pub fn beaten(w: &mut World, names: &[Words]) {
    let _ = (w, names);
    todo!("hud: 0x5311b0")
}

/// 0x5314b0: DUEL, new opponents.
pub fn new_opponents(w: &mut World, names: &[Words]) {
    let _ = (w, names);
    todo!("hud: 0x5314b0")
}
