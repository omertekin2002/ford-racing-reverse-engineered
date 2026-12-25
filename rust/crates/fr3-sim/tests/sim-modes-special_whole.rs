//! Whole races of OVERTAKE, DRAFTING, RACELINE, RELAY, DRIVING_SKILLS and SECONDS_OUT that the port makes from the files of the game and runs alone, from the
//! loaded race to a second after the end, against the same races of the original (`scripts/reference/probes/sim-modes-special_whole.py`). A pilot drove the
//! humans there; his controls are repeated. Every bit of the world is compared at the start, in some ticks in which the rules counted something, at the end and
//! a second later; every line, sound and banner of the rules in between. Other races can be named in `SPECIAL_RACES`, separated by colons.

use fr3_api::sound::SoundEvent;
use fr3_base::mem::{Field, Image, differences};
use fr3_sim::create::create_race;
use fr3_sim::world::car::control;
use fr3_sim::world::model::input;
use fr3_sim::world::overlay::{Message, StepDone, Word, Words};
use fr3_sim::world::race::race_state;
use fr3_sim::{
    World, ai, camera, collision, core, drivetrain, effects, faders, modes, multiplayer, overlay, replay, session,
    track as road,
};
use serde_json::Value;

mod race;
mod track;

/// What the renderer of the original writes, and what only it draws from (`sim-core_race.rs`). Its ticks ran in an emulator, which draws nothing.
const DRAWN: [&str; 16] = [
    ".visible",
    "clock.frame_dt",
    "flow.stage",
    ".hubs[",
    ".wheel_spin[",
    ".spoiler",
    ".brake_flare",
    ".drift[",
    ".wheelspin[",
    ".air_time[",
    "view_opacity",
    "wheel_effects",
    "effects.",
    "rng.engine",
    "rng.particles",
    ".marker_phase",
];

/// [`fr3_sim::tick::game_tick`] with a look at the messages of the rules before the HUD makes its items of them, and without the pictures.
fn tick(w: &mut World, look: impl FnOnce(&mut World)) {
    replay::select_rate(w);
    if w.clock.frozen == 0 {
        for k in 0..w.frame_rates[w.clock.rate_index as usize].passes {
            core::prologue(w, k);
            core::step(w, k);
            drivetrain::model_step(w, k);
            road::progress::update_cars(w);
            ai::update_drivers(w);
        }
    }
    w.clock.game_time = (fr3_base::r(w.clock.game_time) + w.clock.tick_dt).s();
    road::ghost::update(w);
    session::update_timer(w);
    modes::update(w);
    look(w);
    if w.clock.frozen == 0 {
        collision::props::update(w);
        collision::props::first_contacts(w);
        modes::tokens::update(w);
        modes::tokens::contacts(w);
    }
    faders::update(w);
    overlay::update(w);
    effects::update(w);
    if w.flow.race_state != race_state::FRONT_END {
        road::positions::update(w);
        ai::catch_up(w);
        multiplayer::catch_up(w);
    }
    effects::after_tick(w);
    camera::update_directors(w);
    camera::fade_near_cars(w);
    w.ticks += 1;
}

fn text(words: &Words) -> String {
    let word = |w: &Word| match w {
        Word::Id(id) => format!("<{id:x}>"),
        Word::Raw(s) => s.clone(),
        Word::CarName(c) => c.i().to_string(),
    };
    words.iter().map(word).collect()
}

/// What the rules said to HUD and sound, as the probe writes it. The order between the two is not kept.
fn said(w: &mut World) -> Vec<String> {
    let mut out = Vec::new();
    for m in std::mem::take(&mut w.overlay.messages) {
        out.push(match m {
            Message::Banner { player, text: t } => format!("banner {player} {}", text(&t)),
            Message::Banner2 { player, a, b } => format!("banner2 {player} {} {}", text(&a), text(&b)),
            Message::Bonus { word, follow } => {
                let overtake = matches!(follow, StepDone::OvertakeBonus);
                let follow = if overtake { 0x53_1d30 } else { 0x53_1dd0 };
                format!("bonus {} {follow:x}", text(&word))
            }
            other => panic!("not in these modes: {other:?}"),
        });
    }
    for s in std::mem::take(&mut w.output.sounds) {
        match s {
            SoundEvent::Speech { line, force, .. } => out.push(format!("say {:x} {}", line.0, u8::from(force))),
            SoundEvent::UiInRace(s) => out.push(format!("play {}", s as u8)),
            _ => {}
        }
    }
    out.sort();
    out
}

/// What the input handlers leave in the model of a human's car (`numeric-oracle.md` 3): throttle, brake, wheel, boost.
fn drive(w: &mut World, car: usize, [throttle, brake, steer, boost]: [f32; 4]) {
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

fn run(name: &str, file: &[u8], steps: &str) {
    let steps: Value = serde_json::from_str(steps).unwrap();
    let states = Image::parse(file).unwrap();
    let start = World::load(&states[0].1).unwrap();
    let mut setup = race::setup(&start);
    let bits = steps["targets"].as_array().unwrap().iter();
    setup.targets = bits.map(|b| f32::from_bits(b.as_u64().unwrap() as u32)).collect();
    let db = setup.db.clone();
    let mut w = create_race(setup);
    // the live game had already run a few ticks when it was stopped
    let before = (start.directors[0].subject_time / start.frame_rates[13].tick_dt).round() as i32;
    for _ in 0..before {
        w.clock.rate_index = 13;
        tick(&mut w, |_| ());
    }
    // clocks that go on from race to race, generators that the menus used
    (w.clock.game_time, w.rng) = (start.clock.game_time, start.rng.clone());
    said(&mut w);

    let list = |v: &Value| v.as_array().unwrap().clone();
    let mut drives = list(&steps["drives"]).into_iter().peekable();
    let mut heard = list(&steps["said"]).into_iter().peekable();
    let mut held = [None; 6];
    let mut next = 1;
    let row = steps["row"].as_i64().unwrap_or(13) as i32;
    let ticks = steps["ticks"].as_i64().unwrap();
    for n in 0..=ticks {
        // the state after `n` ticks
        while states.get(next).is_some_and(|s| s.0 == n.to_string()) {
            check(name, n, &w, &states[next].1, &db);
            next += 1;
        }
        if n == ticks {
            break;
        }
        while let Some(d) = drives.next_if(|d| d[0] == n) {
            held[d[1].as_u64().unwrap() as usize] = Some([2, 3, 4, 5].map(|i| d[i].as_f64().unwrap() as f32));
        }
        for (car, controls) in held.iter().enumerate() {
            if let Some(c) = controls
                && w.cars[car].control == control::PLAYER_ACTIVE
            {
                drive(&mut w, car, *c);
            }
        }
        w.clock.rate_index = row;
        let mut now = Vec::new();
        tick(&mut w, |w| now.extend(said(w)));
        now.extend(said(&mut w));
        now.sort();
        let mut want = Vec::new();
        while let Some(line) = heard.next_if(|l| l[0] == n + 1) {
            want.push(line[1].as_str().unwrap().to_owned());
        }
        want.sort();
        assert_eq!(now, want, "{name}, tick {}", n + 1);
    }
    assert_eq!((next, heard.count()), (states.len(), 0), "{name}");
}

fn check(name: &str, tick: i64, w: &World, image: &Image, db: &fr3_sim::world::Records) {
    let mut want = World::load(image).unwrap();
    race::renumber(&mut want, db);
    let mut w = w.clone();
    // of a fader that has ended an image keeps nothing
    w.faders
        .iter_mut()
        .filter(|f| f.active == 0)
        .for_each(|f| *f = Field::zero());
    // nor of the slot of a prop that has come to rest
    for s in w.slots.iter_mut().filter(|s| s.in_use == 0) {
        s.radius = 0.0;
    }
    let mut d = differences(&w, &want);
    d.retain(|d| !DRAWN.iter().any(|b| d.contains(b)) && !is_tiny_sine(d));
    let shown = d[..d.len().min(20)].join("\n");
    assert!(d.is_empty(), "{name}, tick {tick}: {} differences\n{shown}", d.len());
}

/// Sine and cosine of a tiny angle are the next numbers below the angle and 1 on a real x87 that rounds toward zero; the emulator gives the angle itself, and 1.
fn is_tiny_sine(line: &str) -> bool {
    let Some((path, values)) = line.split_once(": ") else {
        return false;
    };
    let mut values = values.split(' ').filter_map(|v| v.parse::<f32>().ok());
    let (Some(got), Some(want)) = (values.next(), values.next()) else {
        return false;
    };
    let near = want.to_bits().abs_diff(got.to_bits()) <= 1;
    let tiny = path.ends_with("wheel.direction[0]") && want.abs() < 1e-4;
    near && (tiny || path.ends_with("wheel.direction[2]") && want == 1.0)
}

macro_rules! races {
    ($($name:ident)*) => {$(
        #[test]
        fn $name() {
            let file = include_bytes!(concat!("data/sim-modes-special_whole_", stringify!($name), ".bin"));
            run(stringify!($name), file, include_str!(concat!("data/sim-modes-special_whole_", stringify!($name), ".json")));
        }
    )*};
}
// `_slow`: three substeps in a tick; `_split`: two humans. In `overtake_split` they touch before GO: the original ran without the banner that crashes it
races!(overtake_win overtake_split drafting_win raceline_slow relay_split skills_win seconds_win);

#[test]
fn named_races() {
    for path in std::env::var("SPECIAL_RACES").iter().flat_map(|p| p.split(':')) {
        let read = |end: &str| std::fs::read(format!("{path}{end}")).unwrap();
        run(path, &read(".bin"), std::str::from_utf8(&read(".json")).unwrap());
        println!("{path}: equal");
    }
}
