//! Makes and changes AUTOSAVE files for the exchange with the original game (`scripts/reference/probes/career-profile_live.py`).
//!
//! ```text
//! career_save GAMEDIR rich OUT                        three slots with other values than a new game in every field
//! career_save GAMEDIR resave IN OUT                   reads and writes
//! career_save GAMEDIR lap IN TRACK CAR SECONDS OUT    a best lap of the profile in use, seen results of a quick race
//! career_save GAMEDIR overwrite IN SLOT SEED NAME OUT the slot is overwritten with a new profile
//! career_save GAMEDIR show IN
//! ```

use fr3_base::rng::Lcg;
use fr3_career::Career;
use fr3_career::cup::CupProgress;
use fr3_career::profile::{Binding, UserSet};
use fr3_career::save::{load, save};
use fr3_career::unlock::Item;
use std::path::PathBuf;

/// Values that the game accepts and that differ from the defaults and between the slots.
fn rich(c: &mut Career) {
    for slot in 0..3 {
        c.current = Some(slot);
        c.name_profile(["RUSTY-PILOT", "Second_1.2", "third man"][slot]);
        let k = slot as i32 + 1;
        let f = |v: f32| v + k as f32 / 16.0;
        let content = &c.content;
        let p = &mut c.profiles[slot];
        p.high_score_name.set(["RST", "2nd", "3"][slot]);
        p.catch_up = u8::from(slot == 1);
        p.level = k;
        p.help_seen = [0, 1, i32::from(slot > 0), 1, 0];
        (p.best_drift, p.best_wheelspin, p.best_air) = (f(123.0), f(7.0), f(45.0));
        for (i, r) in p.cup_results.iter_mut().enumerate().skip(1) {
            *r = (i as i32 + k) % 7;
        }
        for (n, car) in content.challenges().into_iter().enumerate() {
            p.challenge_results[car] = (n as i32 + k) % 4;
        }
        (p.rating_points, p.rating) = (100 + k, 4);
        (p.online_points, p.online_places) = (1000 * k, [k, k + 1, k + 2]);
        (p.driving_model, p.traction_control, p.abs, p.automatic) = (1, 1, 1, 0);
        (p.mirror, p.track_map, p.units, p.audio_output) = (0, i32::from(slot == 2), 1, 1);
        p.camera = [k, 3 - slot as i32];
        for (i, v) in p.volumes.iter_mut().enumerate() {
            *v = f(0.1 * i as f32);
        }
        p.music_group = 1;
        p.soundtrack.set("RUST TRACKS");
        (p.combine_pedals, p.vibration) = ([0, 1], [0, 1]);
        (p.force_feedback, p.pressure_buttons) = ([1, 0], [0, 0]);
        (p.stick_dead_zone, p.stick_linearity) = ([f(0.1), f(0.2)], [f(0.3), f(0.4)]);
        (p.wheel_dead_zone, p.feedback_strength) = ([f(0.15), f(0.25)], [f(0.35), f(0.45)]);
        p.wheel_linearity = [f(0.55), f(0.65)];
        p.mapping = [6, 2];
        p.device[1] = std::array::from_fn(|i| i as u8 * 3 + slot as u8);
        let mut set = UserSet {
            controller: 1,
            ..UserSet::default()
        };
        // The keys of preset 1 with other gears.
        let keys = [200, 208, 0x1c, 0x1e, 0x1f, 57, 14, 203, 205, 157];
        for (i, key) in keys.into_iter().enumerate() {
            set.bindings[i] = Binding {
                action: i as i32 + 1,
                key,
                ..Binding::default()
            };
        }
        p.bindings[0].count = 1;
        p.bindings[0].sets[0] = set;
        for (track, class, time) in [(0, 1, 50_000 + k), (25, 6, 70_123), (124, 7, 1_234 * k)] {
            let car = content.cars[content.cars_of_class(class)[slot]].text;
            let name = p.high_score_name.to_string();
            c.records[slot].insert(track, class as usize, time, car, &name);
        }
        let cup = 4 + slot;
        c.cups[slot] = CupProgress {
            active: 1,
            car: content.cups[cup].car as i32,
            cup: cup as i32 + 1,
            rounds_raced: 2,
            livery: 4,
            places: std::array::from_fn(|e| std::array::from_fn(|r| if r < 2 { (e + r) as i32 % 6 + 1 } else { 0 })),
        };
        for (n, car) in content.challenges().into_iter().enumerate().filter(|c| c.0 % 3 == slot) {
            c.unlocks.set(slot, Item::Token, car, true);
            c.unlocks.set(slot, Item::Cup, n % 14 + 1, true);
        }
        c.unlocks.set(slot, Item::Shield, slot + 2, true);
        c.unlocks.set(slot, Item::Trophy, slot + 1, true);
        c.unlocks.set(slot, Item::Movie, slot + 3, true);
        c.unlocks.set(slot, Item::PicturePack, slot + 4, true);
    }
    c.set_autosave(true);
    c.current = Some(1);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let [dir, rest @ ..] = args.as_slice() else {
        panic!("GAMEDIR COMMAND ..")
    };
    let dir = PathBuf::from(dir);
    let mut c = Career::new(&|p| std::fs::read(dir.join(p)).ok(), 0).expect("databases");
    let read = |c: &mut Career, path: &str| {
        let file = std::fs::read(path).expect("save file");
        load(c, &file).expect("a save of this content");
    };
    let write = |c: &Career, path: &str| std::fs::write(path, save(c)).expect("writable");
    match rest {
        ["rich", out] => {
            rich(&mut c);
            write(&c, out);
        }
        ["resave", from, to] => {
            read(&mut c, from);
            write(&c, to);
        }
        ["lap", from, track, car, seconds, to] => {
            read(&mut c, from);
            let track = c.content.track_by_name(track).expect("track");
            let car = c.content.car_by_name(car).expect("car");
            c.records[c.current.expect("a profile")].clear_new();
            let entered = c.offer_lap(track, car, seconds.parse().expect("seconds"));
            println!("entered {entered}");
            c.profile_mut().expect("a profile").help_seen[4] = 1;
            write(&c, to);
        }
        ["overwrite", from, slot, seed, name, to] => {
            read(&mut c, from);
            c.current = Some(slot.parse().expect("slot"));
            c.rng = Lcg(seed.parse().expect("seed"));
            c.reset_profile(c.current.expect("slot"));
            c.name_profile(name);
            println!("seed {}", c.rng.0);
            write(&c, to);
        }
        ["show", from] => {
            read(&mut c, from);
            println!("current {:?}", c.current);
            for p in &c.profiles {
                println!("{} level {} volumes {:?}", p.name, p.level, p.volumes);
            }
        }
        _ => panic!("rich | resave | lap | overwrite | show"),
    }
}
