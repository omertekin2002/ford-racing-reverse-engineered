//! The cheat of the main menu (ga_cheat.c, `progression.md` 7): hold C and press ten arrow keys.

use crate::Career;
use crate::rating::THRESHOLDS;
use crate::unlock::Item;

/// An arrow key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

/// The keys in their order (0x591808).
pub const SEQUENCE: [Arrow; 10] = {
    use Arrow::*;
    [Up, Down, Left, Right, Left, Down, Up, Right, Down, Up]
};
/// Menu sound when it works.
pub const SOUND: i32 = 0xb;
/// Announcer sample when it works, `UI_MAIN_CHEAT_ACTIVATED`.
pub const SPEECH: i32 = 0xaf;

/// Reads the keys (0x591834..0x59183c).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cheat {
    listening: bool,
    keys: usize,
}

impl Cheat {
    /// 0x49ff10: C goes down. `main_menu`: the open module is MAIN_MENU (0x13) and is not about to close.
    pub fn begin(&mut self, main_menu: bool) {
        if main_menu {
            *self = Self {
                listening: true,
                keys: 0,
            };
        }
    }

    /// 0x49ff80: C goes up.
    pub fn end(&mut self) {
        *self = Self::default();
    }

    /// 0x4a0100: an arrow goes down (repeats of a held key do not count); true with the last one: then
    /// [`Career::unlock_everything`]. A wrong one starts again and is not taken as the first. While C is held the menu gets no keys at all: the input has only the arrows and the
    /// release of C bound (0x49ffe0, `Context::CheatCode` of `fr3-input`).
    pub fn key(&mut self, arrow: Arrow) -> bool {
        if !self.listening {
            return false;
        }
        self.keys = if arrow == SEQUENCE[self.keys] { self.keys + 1 } else { 0 };
        let done = self.keys == SEQUENCE.len();
        if done {
            self.keys = 0;
        }
        done
    }
}

impl Career {
    /// 0x4a0250, 0x498b10: everything open, every car with the challenge result HARD, every cup won. The points are set to
    /// 280 and not counted, so the next won challenge or cup makes 880 of them.
    pub fn unlock_everything(&mut self) {
        use Item::*;
        let Some(slot) = self.current else { return };
        let kinds = [
            Car,
            Challenge,
            Competition,
            Cup,
            GameMode,
            Liveries,
            Shield,
            Token,
            Track,
            Trophy,
        ];
        for kind in kinds {
            for index in kind.first_index()..self.unlocks.size(kind) {
                if (kind, index) != (Trophy, 2) {
                    self.unlocks.set(slot, kind, index, true);
                }
            }
        }
        for car in 0..self.unlocks.size(Challenge) {
            self.store_challenge_result(car, 3);
        }
        for cup in 1..self.unlocks.size(Competition) {
            self.keep_cup_result(cup as i32, 1);
        }
        let p = &mut self.profiles[slot];
        (p.rating, p.rating_points) = (6, THRESHOLDS[5]);
        self.changed = true;
    }
}
