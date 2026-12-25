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
use fr3_sim::world::car::control;
use fr3_sim::world::model::input;
use fr3_sim::world::modes::mode::TIMEATTACK;
use fr3_ui::hud::{Hud, HudSettings};
use hud_lists::{call, digest, float, int, list, original_sounds, rows, same};

/// Throttle, brake, wheel, boost.
type Controls = [f32; 4];

/// What the input handlers leave in the model of a human's car (`numeric-oracle.md` 3).
fn drive(w: &mut World, car: usize, [throttle, brake, steer, boost]: Controls) {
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
    let sides = input::LEFT | input::RIGHT;
    if steer != 0.0 || m.input & sides != 0 {
        let side = match steer {
            s if s < 0.0 => input::LEFT,
            s if s > 0.0 => input::RIGHT,
            _ => 0,
        };
        m.input = m.input & !sides | side;
        m.steer = steer;
    }
    let held = m.input & (input::BOOST | input::BOOST_HELD) != 0;
    m.input &= !(input::BOOST | input::BOOST_HELD);
    if boost > 0.0 {
        m.input |= if held { input::BOOST_HELD } else { input::BOOST };
    }
}

fn compare(name: &str, bin: &[u8], txt: &[u8]) {
    let rows = rows(txt);
    let (head, rows) = rows.split_first().unwrap();
    let start = World::load(&Image::state(bin, "loaded").unwrap()).unwrap();
    let mut setup = race::setup(&start);
    setup.targets = list(&head["targets"]).iter().map(float).collect();
    if start.mode() == TIMEATTACK {
        setup.targets.push(start.modes.time_attack.start_target);
    }
    let mut w = create_race(setup);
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
    let mut held: [Option<Controls>; 6] = [None; 6];
    for row in rows {
        let tick = int(&row["tick"]);
        for d in list(&row["drives"]) {
            held[int(&d[0]) as usize] = Some([1, 2, 3, 4].map(|i| float(&d[i])));
        }
        for (car, controls) in held.iter().enumerate() {
            if let Some(c) = controls
                && w.cars[car].control == control::PLAYER_ACTIVE
            {
                drive(&mut w, car, *c);
            }
        }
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

macro_rules! races {
    ($($name:ident)*) => {$(
        #[test]
        fn $name() {
            let file = include_bytes!(concat!("data/hud_race_", stringify!($name), ".bin"));
            compare(stringify!($name), file, include_bytes!(concat!("data/hud_race_", stringify!($name), ".txt")));
        }
    )*};
}
// all of them on ovals, to a second and a half after the end; two of them with two humans
races!(boost_split drafting duel relay_split);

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
