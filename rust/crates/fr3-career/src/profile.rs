//! A driver profile (0x8d9960 + slot * 0x1dc, `save-profile.md` 1) and what the game does with the three of them.

use crate::Career;
use crate::content::Content;
use crate::cup::CupProgress;
use crate::records::{Record, RecordTable};
use fr3_base::num::r;
use std::fmt;

/// A text in a field of N UTF-16 units. A new text overwrites only its own length and one zero, so the field keeps the
/// end of an older, longer text (0x532cf0). It is not shown, but it is in the save file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Wide<const N: usize>(pub [u16; N]);

impl<const N: usize> Default for Wide<N> {
    fn default() -> Self {
        Self([0; N])
    }
}

impl<const N: usize> Wide<N> {
    /// Stores a text; at most N - 1 units.
    pub fn set(&mut self, text: &str) {
        let mut n = 0;
        for unit in text.encode_utf16().take(N - 1).take_while(|&u| u != 0) {
            self.0[n] = unit;
            n += 1;
        }
        self.0[n] = 0;
    }

    /// Whether there is no text.
    pub fn is_empty(&self) -> bool {
        self.0[0] == 0
    }
}

impl<const N: usize> fmt::Display for Wide<N> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let end = self.0.iter().position(|&u| u == 0).unwrap_or(N);
        f.write_str(&String::from_utf16_lossy(&self.0[..end]))
    }
}

impl<const N: usize> fmt::Debug for Wide<N> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?}", self.to_string())
    }
}

/// Settings and results of a driver. Offsets are those of the original's record.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// +000. An option of all three slots at once ([`Career::set_autosave`]).
    pub autosave: i32,
    /// +004. Never set.
    pub cheat: u8,
    /// +005. Two-player catch-up, the CATCH UP row of split screen.
    pub catch_up: u8,
    /// +006. Empty = the slot is free.
    pub name: Wide<32>,
    /// +046. Name in the record tables.
    pub high_score_name: Wide<32>,
    /// +088. 1 easy, 2 medium, 3 hard.
    pub level: i32,
    /// +08c. Index 1 challenge, 2 collection, 3 cup, 4 quick race or split screen: results were seen, so its help box
    /// does not come any more.
    pub help_seen: [i32; 5],
    /// +0a0. Best drift, m.
    pub best_drift: f32,
    /// +0a4. Best wheel spin, s.
    pub best_wheelspin: f32,
    /// +0a8. Best jump, m.
    pub best_air: f32,
    /// +0ac. By cup id (0 unused): 0 none, else the best place 1..=6.
    pub cup_results: Vec<i32>,
    /// +0b0. By car index: the hardest level won.
    pub challenge_results: Vec<i32>,
    /// +0b4. How many challenges and cups count, 148 and 15; only a damaged save file has others.
    pub counts: [i32; 2],
    /// +0bc.
    pub rating_points: i32,
    /// +0c0.
    pub rating: i32,
    /// +0c4.
    pub online_points: i32,
    /// +0c8. Network races ended first, second, third.
    pub online_places: [i32; 3],
    /// +0d4.
    pub driving_model: i32,
    /// +0d8.
    pub traction_control: i32,
    /// +0dc.
    pub abs: i32,
    /// +0e0.
    pub automatic: i32,
    /// +0e4.
    pub mirror: i32,
    /// +0e8.
    pub track_map: i32,
    /// +0ec. Per player: 1 bonnet, 2 high, 3 low.
    pub camera: [i32; 2],
    /// +0f4. 1 km/h, 2 mph.
    pub units: i32,
    /// +0f8. Per player: livery letter last chosen by car index. Not saved.
    pub liveries: [Vec<u8>; 2],
    /// +100.
    pub audio_output: i32,
    /// +104. 2 race music, 3 menu music, 4 engine and effects, 5 speech.
    pub volumes: [f32; 6],
    /// +11c.
    pub music_group: i32,
    /// +120.
    pub soundtrack: Wide<32>,
    /// +160.
    pub combine_pedals: [i32; 2],
    /// +168.
    pub vibration: [i32; 2],
    /// +170.
    pub force_feedback: [i32; 2],
    /// +178.
    pub pressure_buttons: [i32; 2],
    /// +180.
    pub stick_dead_zone: [f32; 2],
    /// +188.
    pub stick_linearity: [f32; 2],
    /// +190.
    pub wheel_dead_zone: [f32; 2],
    /// +198.
    pub feedback_strength: [f32; 2],
    /// +1a0.
    pub wheel_linearity: [f32; 2],
    /// +1ac. 1 keyboard, 2 pad, 3 wheel.
    pub controller: [i32; 2],
    /// +1b4. 1, 2 keyboard presets, 4 other controllers, 6 user defined.
    pub mapping: [i32; 2],
    /// +1bc. DirectInput GUID.
    pub device: [[u8; 16]; 2],
    /// User defined bindings of each player (0x8d8bd8 + slot * 8, 0x8d14f0 + slot * 10000).
    pub bindings: [UserSets; 2],
}

/// The user defined bindings of a player, one set per controller (`input-controls.md` 5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserSets {
    /// Number of sets made so far; the oldest place is used again after ten.
    pub count: i32,
    /// Ten places of 500 bytes.
    pub sets: [UserSet; 10],
}

/// Bindings for one controller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserSet {
    /// +00. 1 keyboard, 2 pad, 3 wheel; 0 = free.
    pub controller: i32,
    /// +04.
    pub device: [u8; 16],
    /// +14.
    pub bindings: [Binding; 20],
}

/// One user defined binding, 0x18 bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Binding {
    /// +00. 0 keyboard, 2 pad.
    pub device: i32,
    /// +04. Control id: axis 0..=7, 8 POV, 9 button.
    pub control: i32,
    /// +08. Key or button number.
    pub key: i32,
    /// +0c. POV angle: the bits of an f32.
    pub angle: u32,
    /// +10. Action number, `fr3_api::input::Action`; 0 = the entry is free.
    pub action: i32,
    /// +14. Always 0 in the file.
    pub next: u32,
}

impl Profile {
    /// 0x4a0a70: a slot after a reset, still without a name. The language chooses the speed unit.
    pub fn new(content: &Content) -> Self {
        let liveries: Vec<u8> = content.cars.iter().map(|c| c.first_livery()).collect();
        let volume = f32::from_bits(0x3f33_3333);
        let mut soundtrack = Wide::default();
        soundtrack.set("DEFAULT");
        Self {
            autosave: 1,
            cheat: 0,
            catch_up: 1,
            name: Wide::default(),
            high_score_name: Wide::default(),
            level: 1,
            help_seen: [0; 5],
            best_drift: 0.0,
            best_wheelspin: 0.0,
            best_air: 0.0,
            cup_results: vec![0; content.cups.len() + 1],
            challenge_results: vec![0; content.cars.len()],
            counts: [content.cars.len() as i32, content.cups.len() as i32 + 1],
            rating_points: 0,
            rating: 0,
            online_points: 0,
            online_places: [0; 3],
            driving_model: 2,
            traction_control: 0,
            abs: 0,
            automatic: 1,
            mirror: 1,
            track_map: 1,
            camera: [3; 2],
            units: if matches!(content.language, 0 | 1) { 2 } else { 1 },
            liveries: [liveries.clone(), liveries],
            audio_output: 0,
            // The first is never written and stays 0 from the program start.
            volumes: [0.0, volume, volume, volume, volume, volume],
            music_group: 2,
            soundtrack,
            combine_pedals: [1; 2],
            vibration: [1; 2],
            force_feedback: [1; 2],
            pressure_buttons: [1; 2],
            stick_dead_zone: [f32::from_bits(0x3f2a_aa3b); 2],
            stick_linearity: [0.5; 2],
            wheel_dead_zone: [f32::from_bits(0x3e4c_cccd); 2],
            feedback_strength: [f32::from_bits(0x3f2a_aa9f); 2],
            wheel_linearity: [f32::from_bits(0x3f4c_cccd); 2],
            controller: [1; 2],
            mapping: [1, 2],
            device: [[0; 16]; 2],
            bindings: Default::default(),
        }
    }

    /// 0x4a0e60: a slot is in use when it has a name.
    pub fn is_used(&self) -> bool {
        !self.name.is_empty()
    }

    /// 0x4a18a0: a stored controller that is not there becomes the keyboard. `present` tells for a player and a device
    /// whether it is. Returns whether all were there; otherwise the main menu shows a message.
    pub fn check_controllers(&mut self, present: &dyn Fn(usize, &[u8; 16]) -> bool) -> bool {
        let mut all = true;
        for p in 0..2 {
            if self.controller[p] == 1 || present(p, &self.device[p]) {
                continue;
            }
            all = false;
            self.controller[p] = 1;
            let own = self.bindings[p].sets.iter().any(|s| s.controller == 1);
            self.mapping[p] = if own { 6 } else { p as i32 + 1 };
            self.device[p] = [0; 16];
        }
        all
    }
}

impl Career {
    /// 0x4a0a70: resets a slot: options, results, cup, unlocks with the rewards of a new profile, goals that
    /// may give their reward again, default records. The
    /// records draw from the game generator. The name fields keep the end of the old name.
    pub fn reset_profile(&mut self, slot: usize) {
        let old = &self.profiles[slot];
        let (mut name, mut high_score_name) = (old.name, old.high_score_name);
        name.set("");
        high_score_name.set("");
        // 0x4a21c0: the counts stay, and only so many results are cleared.
        let counts = old.counts;
        let left = |old: &[i32], count: i32| -> Vec<i32> {
            let gone = usize::try_from(count).unwrap_or(0);
            old.iter()
                .enumerate()
                .map(|(i, &r)| if i < gone { 0 } else { r })
                .collect()
        };
        self.profiles[slot] = Profile {
            name,
            high_score_name,
            volumes: [old.volumes[0], 0.7, 0.7, 0.7, 0.7, 0.7],
            counts,
            challenge_results: left(&old.challenge_results, counts[0]),
            cup_results: left(&old.cup_results, counts[1]),
            ..Profile::new(&self.content)
        };
        self.cups[slot] = CupProgress {
            car: -1,
            ..CupProgress::default()
        };
        self.unlocks.reset(slot, &self.content);
        self.goals_done.reset(slot, &self.content);
        let mut records = RecordTable::defaults(&self.content, &mut self.rng);
        records.keep_unwritten(&self.records[slot]);
        self.records[slot] = records;
    }

    /// 0x49db40: the name screen is confirmed: the slot in use is reset **once more**, then gets the name.
    pub fn name_profile(&mut self, name: &str) {
        let Some(slot) = self.current else { return };
        self.reset_profile(slot);
        self.profiles[slot].name.set(name);
        self.profiles[slot].high_score_name.set(name);
    }

    /// 0x4a0ed0: AUTOSAVE is one option for all slots.
    pub fn set_autosave(&mut self, on: bool) {
        for p in &mut self.profiles {
            p.autosave = i32::from(on);
        }
    }

    /// 0x4a1670: a volume (2 race music, 3 menu music, 4 effects, 5 speech) of the profile in use. Without one it is 1,
    /// but the game sets effects and menu music to 0.5 itself then (0x51cec0, 0x51cf00).
    pub fn volume(&self, kind: usize) -> f32 {
        self.profile().map_or(1.0, |p| p.volumes[kind])
    }

    /// Driver and car of a record as the tables show them: a profile whose name is longer than three letters and begins
    /// with those of the record appears in full, whoever drove (0x1000d670 of the plugin); the car has its short name, or
    /// `UNKNOWN CAR` when it is not in the database (0x51fac0).
    pub fn record_texts(&self, record: &Record) -> (String, &str) {
        let letters = record.name.to_string();
        let own = self.profile().map_or(String::new(), |p| p.high_score_name.to_string());
        let lower = |s: &str| s.chars().take(3).map(|c| c.to_ascii_lowercase()).collect::<Vec<_>>();
        let mine = own.chars().count() > 3 && lower(&own) == lower(&letters);
        let texts = &self.content.texts;
        let car = self.content.car_by_text(record.car);
        let car = car.map(|i| self.content.cars[i].short_text);
        let car = car.or_else(|| texts.find("TXT_ADDON_MISSING_CAR"));
        (if mine { own } else { letters }, texts.get(car.unwrap_or(0)))
    }

    /// 0x4a22c0, when RACE_RESULTS of a network game closes: counts a place 1 to 3; -1 is no place. The ranking points that
    /// the original computes here are never read or stored (`multiplayer.md` 8.4).
    pub fn network_result(&mut self, place: i32) {
        if let (Some(p), 1..=3) = (self.profile_mut(), place) {
            p.online_places[place as usize - 1] += 1;
        }
    }

    /// 0x4ec810: offers a player's best lap in s to the records of the profile in use; 0 = no lap. When the race is over,
    /// and also on END RACE and RESTART, but not from a replay. Returns whether it entered the table.
    pub fn offer_lap(&mut self, track: usize, car: usize, best_lap: f32) -> bool {
        let Some(slot) = self.current else { return false };
        let car = &self.content.cars[car];
        let name = self.profiles[slot].high_score_name.to_string();
        let time = (r(best_lap) * 1000.0).to_i32();
        self.records[slot].insert(track, car.class as usize, time, car.text, &name)
    }
}
