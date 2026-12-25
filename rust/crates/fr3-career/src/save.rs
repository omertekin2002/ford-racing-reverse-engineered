//! The AUTOSAVE file (`save-profile.md` 2): a header and 223 chunks, each found by an id that is made from its name in
//! the exe, its size and an index.

use crate::Career;
use crate::cup::CupProgress;
use crate::profile::{Profile, Wide};
use crate::records::{Record, RecordTable};
use crate::unlock::Unlocks;

/// Why a save file was refused. The game shows "UNABLE TO LOAD GAME" for each and goes on with empty slots. A file that
/// does not exist is no error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// The layout hash is another one: a save of another car or track set.
    WrongLayout,
    /// The file is empty, or no chunk was found.
    Unreadable,
}

/// Size of the header.
const HEADER: usize = 28;
/// What the original's heap puts into memory that nothing writes; it is in the unused bytes of the file.
const UNWRITTEN: u8 = 0xdd;
/// Name of a profile's fields in the exe.
const PROFILE: &str = "driver_profiles [profile_index].";

/// Everything that is saved.
#[derive(Clone)]
struct Saved {
    current: i32,
    screen: [i32; 3],
    profiles: [Profile; 3],
    records: [RecordTable; 3],
    cups: [CupProgress; 3],
    unlocks: Unlocks,
}

/// Values that a chunk can hold.
trait Stored {
    fn write(&self, out: &mut Vec<u8>);
    fn read(&mut self, bytes: &[u8]);
}

macro_rules! numbers {
    ($($t:ty),*) => {$(
        impl Stored for $t {
            fn write(&self, out: &mut Vec<u8>) {
                out.extend(self.to_le_bytes());
            }
            fn read(&mut self, bytes: &[u8]) {
                if let Ok(b) = bytes.try_into() {
                    *self = Self::from_le_bytes(b);
                }
            }
        }
    )*};
}
numbers!(u8, u16, i32, u32, f32);

/// One byte.
impl Stored for bool {
    fn write(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }
    fn read(&mut self, bytes: &[u8]) {
        *self = bytes[0] != 0;
    }
}

/// A flag in four bytes.
struct Flag<'a>(&'a mut bool);

impl Stored for Flag<'_> {
    fn write(&self, out: &mut Vec<u8>) {
        i32::from(*self.0).write(out);
    }
    fn read(&mut self, bytes: &[u8]) {
        *self.0 = bytes.iter().any(|&b| b != 0);
    }
}

impl<T: Stored> Stored for [T] {
    fn write(&self, out: &mut Vec<u8>) {
        self.iter().for_each(|v| v.write(out));
    }
    fn read(&mut self, bytes: &[u8]) {
        if !self.is_empty() {
            let size = bytes.len() / self.len();
            for (v, b) in self.iter_mut().zip(bytes.chunks_exact(size)) {
                v.read(b);
            }
        }
    }
}

impl<T: Stored, const N: usize> Stored for [T; N] {
    fn write(&self, out: &mut Vec<u8>) {
        self.as_slice().write(out);
    }
    fn read(&mut self, bytes: &[u8]) {
        self.as_mut_slice().read(bytes);
    }
}

impl<const N: usize> Stored for Wide<N> {
    fn write(&self, out: &mut Vec<u8>) {
        self.0.write(out);
    }
    fn read(&mut self, bytes: &[u8]) {
        self.0.read(bytes);
    }
}

/// Fields that lie behind each other, with their sizes.
macro_rules! fields {
    ($t:ty { $($field:ident: $size:literal),* $(,)? }) => {
        impl Stored for $t {
            fn write(&self, out: &mut Vec<u8>) {
                $(self.$field.write(out);)*
            }
            fn read(&mut self, bytes: &[u8]) {
                let mut rest = bytes;
                $(
                    let (field, more) = rest.split_at($size);
                    self.$field.read(field);
                    rest = more;
                )*
                let _ = rest;
            }
        }
    };
}
fields!(crate::profile::Binding {
    device: 4,
    control: 4,
    key: 4,
    angle: 4,
    action: 4,
    next: 4
});
fields!(crate::profile::UserSet {
    controller: 4,
    device: 16,
    bindings: 480
});

impl Stored for Record {
    fn write(&self, out: &mut Vec<u8>) {
        [self.used, self.player, self.new].write(out);
        out.push(UNWRITTEN);
        self.time.write(out);
        self.car.write(out);
        self.name.write(out);
    }
    fn read(&mut self, b: &[u8]) {
        (self.used, self.player, self.new) = (b[0] != 0, b[1] != 0, b[2] != 0);
        self.time.read(&b[4..8]);
        self.car.read(&b[8..12]);
        self.name.read(&b[12..20]);
    }
}

/// Goes over the chunks: for each its name, index and value.
type Visit<'a> = dyn FnMut(&str, i32, &mut dyn Object) + 'a;

/// [`Stored`] behind a pointer.
trait Object {
    fn bytes(&self) -> Vec<u8>;
    fn load(&mut self, bytes: &[u8]);
}

impl<T: Stored + ?Sized> Object for &mut T {
    fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }
    fn load(&mut self, bytes: &[u8]) {
        self.read(bytes);
    }
}

impl Saved {
    /// 0x4a03a0: registers the chunks in their order.
    fn chunks(&mut self, visit: &mut Visit) {
        visit("&game_settings.current_driver_profile", 0, &mut &mut self.current);
        let [mode, x, y] = &mut self.screen;
        visit("&game_settings.screen_mode_type", 0, &mut &mut *mode);
        visit("&game_settings.screen_position_offset_x", 0, &mut &mut *x);
        visit("&game_settings.screen_position_offset_y", 0, &mut &mut *y);
        for slot in 0..3 {
            let table = &mut self.records[slot].places;
            profile_chunks(&mut self.profiles[slot], table, slot as i32, visit);
            let cup = &mut self.cups[slot];
            let mut add = |name: &str, value: &mut dyn Object| {
                visit(
                    &format!("&competition [driver_profile_index].{name}"),
                    slot as i32,
                    value,
                );
            };
            add("setup_valid", &mut &mut Flag(&mut cup.active));
            add("current_stage", &mut &mut cup.rounds_raced);
            add("player_car_id", &mut &mut cup.car);
            add("player_car_livery", &mut &mut cup.livery);
            add("current_comp_id", &mut &mut cup.cup);
            visit(
                "competition [driver_profile_index].positions",
                slot as i32,
                &mut &mut cup.places,
            );
        }
        for (i, list) in self.unlocks.lists.iter_mut().enumerate().skip(1) {
            visit(
                "unlocking_item->unlocking_array",
                i as i32,
                &mut &mut list.as_mut_slice(),
            );
        }
    }

    /// The layout hash (0x4f8940) and the size of the file.
    fn layout(&mut self) -> (u32, usize) {
        let (mut hash, mut size, mut odd) = (0u32, HEADER, false);
        self.chunks(&mut |name, _, value| {
            let n = value.bytes().len();
            let letters = name.bytes().map(u32::from).sum::<u32>();
            hash = hash.wrapping_add((n * name.len()) as u32);
            hash = if odd {
                hash.wrapping_add(letters)
            } else {
                hash.wrapping_sub(letters)
            };
            odd = !odd;
            size += 8 + n;
        });
        (hash, size)
    }
}

impl<T: Stored> Stored for &mut [T] {
    fn write(&self, out: &mut Vec<u8>) {
        (**self).write(out);
    }
    fn read(&mut self, bytes: &[u8]) {
        (**self).read(bytes);
    }
}

/// The chunks of a profile, its records and its bindings.
fn profile_chunks(p: &mut Profile, records: &mut [[Record; 5]], slot: i32, visit: &mut Visit) {
    // The names of all but a few begin with the address operator, as somebody wrote it in the source.
    let mut add = |name: &str, value: &mut dyn Object| {
        let and = !matches!(name, "name" | "high_score_name" | "high_score_database");
        visit(&format!("{}{PROFILE}{name}", if and { "&" } else { "" }), slot, value);
    };
    add("item_used_before", &mut &mut p.help_seen);
    add("cheat_flag", &mut &mut p.cheat);
    add("multiplayer_catchup_flag", &mut &mut p.catch_up);
    add("mirror_enabled", &mut &mut p.mirror);
    add("autosave_enabled", &mut &mut Flag(&mut p.autosave));
    add("track_map_enabled", &mut &mut p.track_map);
    add("name", &mut &mut p.name);
    add("high_score_name", &mut &mut p.high_score_name);
    add("music_group_type", &mut &mut p.music_group);
    add("soundtrack_name", &mut &mut p.soundtrack);
    add("skill_level", &mut &mut p.level);
    add("best_drifting_distance", &mut &mut p.best_drift);
    add("best_wheel_spin_time", &mut &mut p.best_wheelspin);
    add("best_air_distance", &mut &mut p.best_air);
    let mut counts = [p.challenge_results.len() as i32, p.cup_results.len() as i32];
    let rating = |name: &str| format!("{PROFILE}driver_rating_data.{name}");
    visit(
        &rating("competition_results"),
        slot,
        &mut &mut p.cup_results.as_mut_slice(),
    );
    visit(
        &rating("challenge_results"),
        slot,
        &mut &mut p.challenge_results.as_mut_slice(),
    );
    let mut add = |name: &str, value: &mut dyn Object| visit(&format!("&{}", rating(name)), slot, value);
    // The numbers of results. A save with others has another hash.
    let [challenges, cups] = &mut counts;
    add("num_challenges", &mut &mut *challenges);
    add("num_competitions", &mut &mut *cups);
    add("points", &mut &mut p.rating_points);
    add("driver_rating", &mut &mut p.rating);
    add("online_position_wins", &mut &mut p.online_places);
    add("online_ranking_points", &mut &mut p.online_points);
    let mut add = |name: &str, index: i32, value: &mut dyn Object| visit(&format!("&{PROFILE}{name}"), index, value);
    add("speed_units", slot, &mut &mut p.units);
    add("audio_output_type", slot, &mut &mut p.audio_output);
    add("driving_model", slot, &mut &mut p.driving_model);
    add("model_traction_control_enabled", slot, &mut &mut p.traction_control);
    add("model_anti_lock_brakes_enabled", slot, &mut &mut p.abs);
    add("model_automatic_gearbox_enabled", slot, &mut &mut p.automatic);
    visit(&format!("{PROFILE}high_score_database"), slot, &mut &mut { records });
    for i in 0..2 {
        let mut add = |name: &str, value: &mut dyn Object| {
            let index = 3 * slot + 4 + i as i32;
            visit(&format!("&{PROFILE}{name} [player_index]"), index, value);
        };
        add("default_camera", &mut &mut p.camera[i]);
        add("combine_pedal_axis", &mut &mut p.combine_pedals[i]);
        add("controller_vibration", &mut &mut p.vibration[i]);
        add("force_feedback_enabled", &mut &mut p.force_feedback[i]);
        add("joystick_deadzone", &mut &mut p.stick_dead_zone[i]);
        add("joystick_linearity", &mut &mut p.stick_linearity[i]);
        add("steering_wheel_deadzone", &mut &mut p.wheel_dead_zone[i]);
        add("steering_wheel_linearity", &mut &mut p.wheel_linearity[i]);
        add("force_feedback_strength", &mut &mut p.feedback_strength[i]);
        add(
            "model_pressure_sensitive_button_enabled",
            &mut &mut p.pressure_buttons[i],
        );
        add("controller_mapping_type", &mut &mut p.mapping[i]);
        add("controller_type", &mut &mut p.controller[i]);
        add("device_guid", &mut &mut p.device[i]);
    }
    for (i, volume) in p.volumes.iter_mut().enumerate() {
        let index = 6 * slot + 7 + i as i32;
        visit(
            &format!("&{PROFILE}volumes [volume_type_index]"),
            index,
            &mut &mut *volume,
        );
    }
    let [one, two] = &mut p.bindings;
    let mut counts = [one.count, two.count];
    visit(
        "user_defined_mapping_count [driver_profile_index]",
        slot,
        &mut &mut counts,
    );
    let mut sets = [one.sets, two.sets];
    visit(
        "user_defined_controls_array [driver_profile_index]",
        slot,
        &mut &mut sets,
    );
    [one.count, two.count] = counts;
    [one.sets, two.sets] = sets;
}

/// 0x4f8ba0.
fn chunk_id(name: &str, size: usize, index: i32) -> i32 {
    let letters = name.bytes().zip(1i32..).map(|(b, i)| i32::from(b) * i).sum::<i32>();
    letters.wrapping_sub((index + 1).wrapping_mul((size * name.len()) as i32))
}

impl Saved {
    fn of(c: &Career) -> Self {
        Self {
            current: c.current.map_or(-1, |i| i as i32),
            screen: c.screen,
            profiles: c.profiles.clone(),
            records: c.records.clone(),
            cups: c.cups.clone(),
            unlocks: c.unlocks.clone(),
        }
    }
}

/// Reads the bytes of `savedata\autosave\autosave` into the career (0x4f84a0). On an error nothing is changed.
///
/// The search for a chunk goes on where the last one ended and starts again once from the first, so files with missing or
/// additional chunks give what the original makes of them.
pub fn load(career: &mut Career, file: &[u8]) -> Result<(), LoadError> {
    if file.is_empty() {
        return Err(LoadError::Unreadable);
    }
    let mut saved = Saved::of(career);
    let (hash, size) = saved.layout();
    // The buffer has the size of a file of our own and zeros behind a shorter one.
    let mut buffer = file[..file.len().min(size)].to_vec();
    buffer.resize(size, 0);
    let word = |at: usize| {
        let mut b = [0; 4];
        let end = buffer.len().min(at + 4);
        b[..end - at.min(end)].copy_from_slice(&buffer[at.min(end)..end]);
        u32::from_le_bytes(b)
    };
    if word(24) != hash {
        return Err(LoadError::WrongLayout);
    }
    let mut at = HEADER;
    let mut found = 0;
    saved.chunks(&mut |name, index, value| {
        let own = value.bytes().len();
        let id = chunk_id(name, own, index);
        let mut searched = false;
        while at < size {
            let (chunk, length) = (word(at) as i32, word(at + 4) as usize);
            at += 8;
            if chunk == id {
                let mut bytes = buffer[at.min(size)..(at + own).min(size)].to_vec();
                bytes.resize(own, 0);
                value.load(&bytes);
                at += own;
                found += 1;
                return;
            }
            if !searched {
                searched = true;
                at = HEADER;
            } else if chunk == 0 && length == 0 {
                return;
            } else {
                at = at.saturating_add(length);
            }
        }
    });
    if found == 0 {
        return Err(LoadError::Unreadable);
    }
    career.current = usize::try_from(saved.current).ok().filter(|&i| i < 3);
    career.screen = saved.screen;
    career.profiles = saved.profiles;
    career.records = saved.records;
    career.cups = saved.cups;
    career.unlocks = saved.unlocks;
    Ok(())
}

/// The bytes of the save file, 336457 with the shipped data (0x40c500). Equal to the original's but for the four bytes at
/// offset 20: there the original has the address of its buffer, which differs from run to run and is ignored; here 0.
pub fn save(career: &Career) -> Vec<u8> {
    let mut saved = Saved::of(career);
    let (hash, size) = saved.layout();
    let mut out = Vec::with_capacity(size);
    for word in [size as u32, 0x2_0000, 8, 0] {
        word.write(&mut out);
    }
    out.extend([0, UNWRITTEN, UNWRITTEN, UNWRITTEN]);
    0u32.write(&mut out);
    hash.write(&mut out);
    saved.chunks(&mut |name, index, value| {
        let bytes = value.bytes();
        chunk_id(name, bytes.len(), index).write(&mut out);
        (bytes.len() as u32).write(&mut out);
        out.extend(bytes);
    });
    out
}
