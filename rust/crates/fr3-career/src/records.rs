//! Lap records (`save-profile.md` 4).

use crate::content::Content;
use crate::profile::Wide;
use fr3_base::num::r;
use fr3_base::rng::Lcg;

/// One place of a table, 20 bytes in the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    /// +0. The row holds a time.
    pub used: bool,
    /// +1. Set by a player.
    pub player: bool,
    /// +2. Set in the last race.
    pub new: bool,
    /// +3. Nothing writes it: what the original's heap puts into fresh memory, or what a save file had there.
    pub unwritten: u8,
    /// +4. Milliseconds.
    pub time: i32,
    /// +8. Text id of the car's name ([`Content::car_by_text`]).
    pub car: i32,
    /// +c. Three letters.
    pub name: Wide<4>,
}

/// The byte with which the original's heap fills fresh memory.
pub(crate) const UNWRITTEN: u8 = 0xdd;

impl Default for Record {
    fn default() -> Self {
        Self {
            used: false,
            player: false,
            new: false,
            unwritten: UNWRITTEN,
            time: 0,
            car: 0,
            name: Wide::default(),
        }
    }
}

/// Five places for 8 classes on every track.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordTable {
    /// Index `track * 8 + class`; class 0 is unused.
    pub places: Vec<[Record; 5]>,
}

impl RecordTable {
    /// Empty tables.
    pub fn new(tracks: usize) -> Self {
        Self {
            places: vec![Default::default(); tracks * 8],
        }
    }

    /// The five places of a class on a track.
    pub fn table(&self, track: usize, class: usize) -> &[Record; 5] {
        &self.places[track * 8 + class]
    }

    /// 0x5324e0, 0x532590: the default records. Draws a car for every row: 3115 numbers with the shipped data.
    pub fn defaults(content: &Content, rng: &mut Lcg) -> Self {
        let mut t = Self::new(content.tracks.len());
        let cars: Vec<Vec<i32>> = (0..8)
            .map(|class| {
                let cars = content.cars.iter().filter(|c| c.class == class);
                cars.map(|c| c.text).collect()
            })
            .collect();
        for (i, track) in content.tracks.iter().enumerate() {
            for class in 1..=7 {
                if matches!(track.location, 1 | 6) && class != 3 {
                    continue;
                }
                let time = (r(track.target(class as i32, 3)) * 1000.0).to_i32();
                let step = (r(time as f32) * 0.01f32).to_i32();
                let cars = &cars[class];
                for (place, row) in t.places[i * 8 + class].iter_mut().enumerate() {
                    row.used = true;
                    row.time = time + step * 2 * place as i32;
                    if !cars.is_empty() {
                        row.car = cars[rng.draw() as usize % cars.len()];
                    }
                    row.name.set("FR3");
                }
            }
        }
        t
    }

    /// Takes over the bytes of an older table that nothing writes.
    pub(crate) fn keep_unwritten(&mut self, old: &Self) {
        for (row, old) in (self.places.as_flattened_mut().iter_mut()).zip(old.places.as_flattened()) {
            row.unwritten = old.unwritten;
        }
    }

    /// Offers a time (0x5327d0). Returns whether it entered the table. A tie goes below the older time.
    pub fn insert(&mut self, track: usize, class: usize, time_ms: i32, car: i32, name: &str) -> bool {
        let rows = &mut self.places[track * 8 + class];
        let place = rows.iter().take_while(|r| r.used && r.time <= time_ms).count();
        if time_ms <= 0 || place == rows.len() {
            return false;
        }
        // 0x532870: the rows below move down and the last one is lost. The new name overwrites the letters of the old row.
        rows.copy_within(place..4, place + 1);
        let row = &mut rows[place];
        row.used = true;
        row.player = true;
        row.new = true;
        row.time = time_ms;
        row.car = car;
        row.name.set(name);
        true
    }

    /// 0x532460: takes the marks of the last race away; when a race session is made and when it ends.
    pub fn clear_new(&mut self) {
        for row in self.places.as_flattened_mut() {
            row.new = false;
        }
    }

    /// 0x4f6790: the best time in s for TIMEATTACK's record mode, if a player holds the first place.
    pub fn own_time(&self, track: usize, class: usize) -> Option<f32> {
        let best = &self.table(track, class)[0];
        let time = (r(best.time as f32) * 0.001f32).s();
        (best.player && time > 0.0).then_some(time)
    }
}
