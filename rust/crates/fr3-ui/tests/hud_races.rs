//! Whole races with their HUD against the original (`scripts/reference/probes/hud_dump.py race`): the port makes the race from the files and runs it with the
//! controls of the probe, and draws after every tick. The whole draw list of every tick is compared, by its digest, and so are the sounds of rules and HUD.

mod common;
mod hud_lists;
#[path = "../../fr3-sim/tests/race/mod.rs"]
mod race;
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;

use common::{content, files};
use fr3_api::ui2d::DrawList;
use fr3_base::mem::Image;
use fr3_sim::World;
use fr3_sim::create::create_race;
use fr3_sim::tick::game_tick;
use fr3_sim::world::model::input;
use fr3_ui::hud::{Hud, HudSettings};
use hud_lists::{call, digest, int, list, original_sounds, rows, same};

/// Throttle, brake, handbrake, steering, boost.
#[derive(Clone, Copy, Default)]
struct Controls([f32; 5]);

/// The control script of `scripts/reference/trace.py`: a value holds until it is changed.
fn script(text: &str) -> impl FnMut(i64) -> Controls {
    let entry = |e: &str| {
        let (tick, keys) = e.split_once(':').unwrap();
        let key = |k: &str| {
            let (name, value) = k.split_once('=').unwrap();
            ("tbhsn".find(name).unwrap(), value.parse::<f32>().unwrap())
        };
        (
            tick.parse::<i64>().unwrap(),
            keys.split(';').map(key).collect::<Vec<_>>(),
        )
    };
    let entries: Vec<_> = text.split(',').filter(|e| !e.is_empty()).map(entry).collect();
    let mut now = Controls::default();
    move |tick| {
        for (key, value) in entries.iter().filter(|e| e.0 == tick).flat_map(|e| &e.1) {
            now.0[*key] = *value;
        }
        now
    }
}

/// What the input handlers leave in the car model of the first human who still drives (`numeric-oracle.md` 3).
fn drive(w: &mut World, Controls([throttle, brake, handbrake, steer, boost]): Controls) {
    use fr3_sim::world::car::control::PLAYER_ACTIVE;
    let Some(car) = (0..w.cars.len()).find(|&i| w.cars[i].control == PLAYER_ACTIVE) else {
        return;
    };
    let m = &mut w.models[car];
    for (value, bit, target, ramp) in [
        (
            throttle,
            input::ACCELERATE,
            &mut m.accelerate_target,
            &mut m.accelerate_ramp,
        ),
        (brake, input::BRAKE, &mut m.brake_target, &mut m.brake_ramp),
    ] {
        if value > 0.0 {
            m.input |= bit;
            *target = value;
        } else if m.input & bit != 0 {
            m.input &= !bit;
            *ramp = 0.0;
        }
    }
    let clutch = if m.hold == 0 { input::CLUTCH } else { 0 };
    if handbrake != 0.0 {
        m.input |= input::HANDBRAKE | clutch;
    } else if m.input & input::HANDBRAKE != 0 && m.hold == 0 {
        m.input &= !(input::HANDBRAKE | clutch);
    }
    let sides = input::LEFT | input::RIGHT;
    if steer != 0.0 || m.input & sides != 0 {
        let side = if steer < 0.0 {
            input::LEFT
        } else if steer > 0.0 {
            input::RIGHT
        } else {
            0
        };
        m.input = m.input & !sides | side;
        m.steer = steer;
    }
    let held = m.input & (input::BOOST | input::BOOST_HELD) != 0;
    m.input &= !(input::BOOST | input::BOOST_HELD);
    if boost != 0.0 {
        m.input |= if held { input::BOOST_HELD } else { input::BOOST };
    }
}

fn compare(name: &str, bin: &[u8], txt: &[u8]) {
    let rows = rows(txt);
    let (head, rows) = rows.split_first().unwrap();
    let start = World::load(&Image::state(bin, "loaded").unwrap()).unwrap();
    let mut w = create_race(race::setup(&start));
    w.clock.rate_index = 13;
    let before = (start.directors[0].subject_time / start.frame_rates[13].tick_dt).round() as i32;
    for _ in 0..before {
        game_tick(&mut w);
    }
    (w.clock.game_time, w.rng) = (start.clock.game_time, start.rng.clone());
    w.output = Default::default();
    let content = content();
    let mut hud = Hud::new(&files(), &content, &w);
    let settings = HudSettings {
        units: int(&head["units"]) as i32,
        track_map: int(&head["map"]) != 0,
    };
    let mut controls = script(head["script"].as_str().unwrap());
    for row in rows {
        let tick = int(&row["tick"]);
        drive(&mut w, controls(tick - 1));
        w.clock.rate_index = 13;
        game_tick(&mut w);
        let mut out = DrawList::default();
        let step = w.clock.tick_dt;
        hud.draw(&mut w, settings, step, &mut out);
        let what = format!("{name}, tick {tick}");
        if let Some(lines) = row.get("lines") {
            same(&what, &out.prims, list(lines), |_, _| false);
        }
        assert_eq!(digest(&out.prims), row["digest"].as_str().unwrap(), "{what}");
        let sounds: Vec<_> = w.output.sounds.iter().filter_map(call).collect();
        assert_eq!(sounds, original_sounds(&row["calls"]), "{what}");
        w.output = Default::default();
    }
}

/// Pairs of files of the probe for a look: names without their ending in `HUD_RACES`, separated by colons.
#[test]
fn other_races() {
    let names = std::env::var("HUD_RACES").unwrap_or_default();
    for name in names.split(':').filter(|n| !n.is_empty()) {
        let [bin, txt] = ["bin", "txt"].map(|end| std::fs::read(format!("{name}.{end}")).unwrap());
        compare(name, &bin, &txt);
        println!("{name}: equal");
    }
}
