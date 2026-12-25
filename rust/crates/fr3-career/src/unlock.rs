//! Unlock lists (`progression.md` 1). Task: career-progression.

use crate::content::Content;

/// Kind of item; the original's numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Item {
    Car = 1,
    Challenge = 2,
    Competition = 3,
    Cup = 4,
    GameMode = 5,
    Liveries = 6,
    Movie = 7,
    PicturePack = 8,
    Shield = 9,
    Token = 10,
    Track = 11,
    Trophy = 12,
}

impl Item {
    /// The kind with an original number.
    pub fn from_number(number: i32) -> Option<Self> {
        use Item::*;
        const ALL: [Item; 12] = [
            Car,
            Challenge,
            Competition,
            Cup,
            GameMode,
            Liveries,
            Movie,
            PicturePack,
            Shield,
            Token,
            Track,
            Trophy,
        ];
        ALL.into_iter().find(|&k| k as i32 == number)
    }

    /// The first index in use: lists of competitions, cups, modes and trophies are numbered from 1. SHIELD is too, but the
    /// original counts its index 0, which no item has.
    pub fn first_index(self) -> usize {
        usize::from(matches!(
            self,
            Self::Competition | Self::Cup | Self::GameMode | Self::Trophy
        ))
    }
}

/// A byte per item, bit s = profile s; lists by [`Item`] number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unlocks {
    /// Index 0 is unused.
    pub lists: [Vec<u8>; 13],
}

impl Unlocks {
    /// 0x498590: the lists with their sizes, everything locked.
    pub fn new(content: &Content) -> Self {
        let (cars, cups) = (content.cars.len(), content.cups.len() + 1);
        let modes = content.modes.len() + 1;
        let sizes = [
            0,
            cars,
            cars,
            cups,
            cups,
            modes,
            cars,
            12,
            11,
            8,
            cars,
            content.tracks.len(),
            5,
        ];
        Self {
            lists: sizes.map(|n| vec![0; n]),
        }
    }

    /// 0x498c00 and 0x4994e0(slot, 7): locks everything of a slot, then gives what a new profile has.
    pub fn reset(&mut self, slot: usize, content: &Content) {
        for byte in self.lists.iter_mut().flatten() {
            *byte &= !(1 << slot);
        }
        for objective in &content.objectives {
            for goal in objective.goals.iter().filter(|g| g.kind == 7) {
                // Of alternatives the first.
                for &reward in goal.blocks.first().into_iter().flatten() {
                    if let (kind, Some(index)) = objective.rewards[reward] {
                        self.set(slot, kind, index, true);
                    }
                }
            }
        }
    }

    /// 0x4988f0 for a given profile.
    pub fn has(&self, slot: usize, item: Item, index: usize) -> bool {
        self.lists[item as usize].get(index).is_some_and(|b| b >> slot & 1 == 1)
    }

    /// 0x498870.
    pub fn set(&mut self, slot: usize, item: Item, index: usize, on: bool) {
        if let Some(b) = self.lists[item as usize].get_mut(index) {
            *b = *b & !(1 << slot) | u8::from(on) << slot;
        }
    }

    /// 0x498940: number of open items; lists 3, 4, 5 and 12 start at index 1.
    pub fn count(&self, slot: usize, item: Item) -> usize {
        self.lists[item as usize]
            .iter()
            .skip(item.first_index())
            .filter(|&b| b >> slot & 1 == 1)
            .count()
    }

    /// 0x4989c0.
    pub fn size(&self, item: Item) -> usize {
        self.lists[item as usize].len()
    }
}
