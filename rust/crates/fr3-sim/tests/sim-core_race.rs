//! Races made from the files of the game, and whole ticks of them (0x49a6a0), against the original (`scripts/reference/probes/sim-core_races.py`): fifteen races,
//! every mode, the demo, three rows of the frame table, from the loaded race over intro, countdown and GO to 700 ticks, and one in the live game. Every bit of the world
//! is compared.

use fr3_base::mem::{Field, Image, differences};
use fr3_sim::World;
use fr3_sim::create::{Setup, create_race};
use fr3_sim::replay;
use fr3_sim::tick::game_tick;
use fr3_sim::world::Fader;
use fr3_sim::world::model::input;
use fr3_sim::world::race::race_state;

mod race;
mod track;

/// What the renderer of the original writes. Its ticks ran in an emulator, which draws nothing; in the live game the parts of the cars are one or two ticks behind, as it
/// happens to draw. Tested in `sim-effects.rs`. The first one is compared with the live game.
const DRAWN: [&str; 13] = [
    ".visible",
    "clock.frame_dt",
    "flow.stage",
    ".hubs[",
    ".wheel_spin[",
    ".spoiler",
    ".brake_flare",
    // clocks of the HUD's drift line
    ".drift[",
    ".wheelspin[",
    ".air_time[",
    "view_opacity",
    "wheel_effects",
    "effects.",
];
/// Generators that only effects draw from.
const EFFECT_GENERATORS: [&str; 2] = ["rng.engine", "rng.particles"];

fn compare(w: &World, want: &World, but: &[&str]) -> Vec<String> {
    let mut w = w.clone();
    // an image does not tell what is left in a free fader
    w.faders
        .iter_mut()
        .filter(|f| f.active == 0)
        .for_each(|f| *f = Fader::zero());
    let mut d = differences(&w, want);
    d.retain(|d| !but.iter().any(|b| d.contains(b)) && !is_tiny_sine(d));
    d
}

/// Sine and cosine of a tiny angle are the next numbers below the angle and 1 on a real x87 that rounds toward zero (checked on the hardware); the emulator gives the
/// angle itself, and 1.
fn is_tiny_sine(line: &str) -> bool {
    let Some((path, values)) = line.split_once(": ") else {
        return false;
    };
    let mut values = values.split(' ').filter_map(|v| v.parse::<f32>().ok());
    let (Some(got), Some(want)) = (values.next(), values.next()) else {
        return false;
    };
    let one_less = got.to_bits() + 1 == want.to_bits();
    let tiny = path.ends_with("wheel.direction[0]") && want.abs() < 1e-4;
    one_less && (tiny || path.ends_with("wheel.direction[2]") && want == 1.0)
}

/// Controls from a tick on: the scripts of the probe.
#[derive(Clone, Copy, Default)]
struct Controls {
    throttle: f32,
    brake: f32,
    handbrake: bool,
    steer: f32,
    boost: bool,
}

const fn hold() -> Controls {
    Controls {
        throttle: 1.0,
        brake: 0.0,
        handbrake: false,
        steer: 0.0,
        boost: false,
    }
}

fn throttle(_: i32) -> Controls {
    hold()
}

fn late_boost(tick: i32) -> Controls {
    Controls {
        boost: tick >= 500,
        ..hold()
    }
}

fn late_right(tick: i32) -> Controls {
    Controls {
        steer: if (900..960).contains(&tick) { 0.4 } else { 0.0 },
        ..hold()
    }
}

fn nobody(_: i32) -> Controls {
    Controls {
        throttle: 0.0,
        ..hold()
    }
}

fn weave(tick: i32) -> Controls {
    let steer = match tick {
        430..470 => 0.35,
        470..510 => -0.35,
        630..660 => 0.6,
        680..720 => -0.5,
        _ => 0.0,
    };
    let braking = (590..630).contains(&tick);
    Controls {
        throttle: if braking { 0.0 } else { 1.0 },
        brake: if braking { 1.0 } else { 0.0 },
        handbrake: (660..680).contains(&tick),
        steer,
        boost: false,
    }
}

/// What the input handlers leave in the car model (`numeric-oracle.md` 3).
fn drive(w: &mut World, c: Controls) {
    let Some(car) = w.session.players[0] else { return };
    let m = &mut w.models[car.i()];
    for (value, bit, target, ramp) in [
        (
            c.throttle,
            input::ACCELERATE,
            &mut m.accelerate_target,
            &mut m.accelerate_ramp,
        ),
        (c.brake, input::BRAKE, &mut m.brake_target, &mut m.brake_ramp),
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
    if c.handbrake {
        m.input |= input::HANDBRAKE | clutch;
    } else if m.input & input::HANDBRAKE != 0 && m.hold == 0 {
        m.input &= !(input::HANDBRAKE | clutch);
    }
    let sides = input::LEFT | input::RIGHT;
    if c.steer != 0.0 || m.input & sides != 0 {
        let side = match c.steer {
            s if s < 0.0 => input::LEFT,
            s if s > 0.0 => input::RIGHT,
            _ => 0,
        };
        m.input = m.input & !sides | side;
        m.steer = c.steer;
    }
    let held = m.input & (input::BOOST | input::BOOST_HELD) != 0;
    m.input &= !(input::BOOST | input::BOOST_HELD);
    if c.boost {
        m.input |= if held { input::BOOST_HELD } else { input::BOOST };
    }
}

/// 0x49f610, 0x4f9eb0, 0x49edd0 and then 0x49a6a0 700 times.
fn run(name: &str, file: &[u8], script: fn(i32) -> Controls, row: i32) {
    let states = Image::parse(file).unwrap();
    let world = |i: usize| World::load(&states[i].1).unwrap();
    let start = world(0);
    let setup = race::setup(&start);
    let db = setup.db.clone();
    let mut want = start;
    race::renumber(&mut want, &db);

    // the live game had already run a few ticks when it was stopped
    let before = (want.directors[0].subject_time / want.frame_rates[13].tick_dt).round() as i32;
    let mut w = create_race(setup);
    w.clock.rate_index = 13;
    let mut bad = Vec::new();
    for _ in 0..before {
        game_tick(&mut w);
    }
    // clocks that go on from race to race, flakes and sparks that fly on, generators that the menus used
    (w.clock.game_time, w.rng) = (want.clock.game_time, want.rng.clone());
    // in its first picture the original finds only the player's car in the view; from the second on it is as here
    let but: Vec<_> = [
        "effects.",
        ".visible",
        "clock.frame_dt",
        "clock.rate_index",
        "flow.stage",
        ".hubs[",
        ".wheel_spin[",
    ]
    .into_iter()
    .chain(EFFECT_GENERATORS)
    .collect();
    let check = |state: &str, d: Vec<String>, bad: &mut Vec<String>| {
        if !d.is_empty() {
            println!("{name}, {state}: {} differences", d.len());
            for l in d.iter().take(100000) {
                println!("   {l}");
            }
        }
        bad.extend(d);
    };
    check(&format!("made and {before} ticks"), compare(&w, &want, &but), &mut bad);

    let but: Vec<_> = DRAWN.into_iter().chain(EFFECT_GENERATORS).collect();
    // the live game drew
    let but = &but[usize::from(name == "drawn")..];
    let mut tick = 0;
    for (i, (state, _)) in states.iter().enumerate().skip(1) {
        while tick < state.parse().unwrap() {
            drive(&mut w, script(tick));
            // the rig of the original sets the row before every tick
            w.clock.rate_index = row;
            game_tick(&mut w);
            tick += 1;
        }
        let mut want = world(i);
        race::renumber(&mut want, &db);
        let mut d = compare(&w, &want, but);
        d.retain(|d| before + tick > 1 || !d.contains(".visible"));
        check(&format!("tick {state}"), d, &mut bad);
        if !bad.is_empty() {
            break;
        }
    }
    assert!(bad.is_empty(), "{} differences", bad.len());
}

/// Ticks of the live game with its pictures: which cars are in the view is compared too.
#[test]
fn drawn() {
    run("drawn", include_bytes!("data/sim-core_race_drawn.bin"), nobody, 13);
}

/// A race that the port records, and the race that it makes from the recording: the cars go the same way to the end, as they do in the original (`race-flow.md` 9), and
/// the replay ends the race.
#[test]
fn a_replay_is_the_race_again() {
    let start = World::load(&Image::state(include_bytes!("data/sim-core_race_racing.bin"), "loaded").unwrap()).unwrap();
    let setup = race::setup(&start);
    let started = |w: &World| w.session.flags & 1 != 0;
    let mut w = create_race(setup.clone());
    let mut path = Vec::new();
    for tick in 0..900 {
        // the display's row is chosen again before each tick
        w.clock.rate_index = 13;
        drive(&mut w, weave(tick));
        game_tick(&mut w);
        if started(&w) {
            path.push(w.cars.clone());
        }
    }
    replay::stop_recording(&mut w);
    let mut again = create_race(Setup {
        replay: Some(w.recording),
        ..setup
    });
    let mut i = 0;
    for _ in 0..path.len() + 10 {
        again.clock.rate_index = 13;
        game_tick(&mut again);
        if started(&again) && again.clock.replay_mode == replay::mode::PLAYING {
            for (car, want) in again.cars.iter().zip(&path[i]) {
                let mut d = differences(car, want);
                // the cameras are others
                d.retain(|d| {
                    !["visible", "camera_opacity", "view_opacity", "emitters", "wheel_effects"]
                        .iter()
                        .any(|s| d.contains(s))
                });
                assert!(d.is_empty(), "tick {i}: {d:?}");
            }
            i += 1;
        }
    }
    assert!(i + 1 >= path.len(), "{i} of {}", path.len());
    assert_eq!(again.clock.replay_request, replay::request::WATCHED);
    assert_eq!(again.flow.race_state, race_state::OVER);
}

/// Races of `sim-core_races.py sweep`, in the folder that FR3_SWEEP names: all cars on many tracks. Too much data to keep.
#[test]
fn sweep() {
    let Some(folder) = std::env::var_os("FR3_SWEEP") else {
        return;
    };
    let mut bad = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let file = std::fs::read(&path).unwrap();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        if std::panic::catch_unwind(|| run(&name, &file, throttle, 13)).is_err() {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

macro_rules! races {
    ($($name:ident: $script:ident, $row:literal;)*) => {$(
        #[test]
        fn $name() {
            run(stringify!($name), include_bytes!(concat!("data/sim-core_race_", stringify!($name), ".bin")), $script, $row);
        }
    )*};
}
races! {
    racing: weave, 13;
    boost: late_boost, 13;
    elimination: weave, 13;
    overtake: throttle, 13;
    duel: throttle, 13;
    drafting: throttle, 13;
    raceline: weave, 13;
    relay: throttle, 13;
    timeattack: weave, 13;
    split: throttle, 13;
    skills: weave, 13;
    seconds: weave, 13;
    demo: nobody, 13;
    fast: late_right, 1;
    slow: weave, 23;
}
