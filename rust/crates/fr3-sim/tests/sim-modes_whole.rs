//! Whole races from GO to a second after the end, against the original's own ticks (`scripts/reference/probes/sim-modes_whole.py`): nothing is forced, the AI
//! drives all cars. `boost_slow` has three substeps in a tick, `split` two players. Every bit of the world is compared at the starts, the cars that finish or go out, the end and a second later; every lap, sound, line and
//! banner in between.

use fr3_api::sound::SoundEvent;
use fr3_base::mem::{Image, differences};
use fr3_formats::data::cameras as file;
use fr3_sim::data::{CameraRecord, CameraSet};
use fr3_sim::track::ground::TrackFiles;
use fr3_sim::world::overlay::{Message, Word, Words};
use fr3_sim::{
    World, ai, camera, collision, core, drivetrain, effects, faders, modes, multiplayer, overlay, replay, session,
    track as road,
};
use serde_json::{Value, json};

mod track;

/// What the renderer of the original writes, and what only it draws from. Its ticks ran in an emulator, which draws nothing.
const DRAWN: [&str; 10] = [
    ".hubs[",
    ".wheel_spin[",
    ".spoiler",
    ".brake_flare",
    ".visible",
    "view_opacity",
    "wheel_effects",
    "effects.",
    "rng.engine",
    "rng.particles",
];

/// [`fr3_sim::tick::game_tick`] of a race without what belongs to the picture, with a look at the messages of the rules before the HUD makes its items of them.
fn tick(w: &mut World, look: impl FnOnce(&mut World)) {
    replay::select_rate(w);
    for k in 0..w.frame_rates[w.clock.rate_index as usize].passes {
        core::prologue(w, k);
        core::step(w, k);
        drivetrain::model_step(w, k);
        road::progress::update_cars(w);
        ai::update_drivers(w);
    }
    w.clock.game_time = (fr3_base::r(w.clock.game_time) + w.clock.tick_dt).s();
    road::ghost::update(w);
    session::update_timer(w);
    modes::update(w);
    look(w);
    collision::props::update(w);
    collision::props::first_contacts(w);
    faders::update(w);
    overlay::update(w);
    effects::update(w);
    road::positions::update(w);
    ai::catch_up(w);
    multiplayer::catch_up(w);
    effects::after_tick(w);
    camera::update_directors(w);
    camera::fade_near_cars(w);
    w.ticks += 1;
}

/// The cameras of a track from the files of the game; an image does not hold them.
fn cameras(track: &str) -> CameraSet {
    let records = |f: &TrackFiles, shape: &str| {
        let list = f.scene.stored_cameras(f.info, shape).into_iter();
        let record = list.map(|c| CameraRecord {
            role: c.role.to_owned(),
            words: c.words,
            curves: c.curves,
            volume: c.volume,
        });
        record.collect()
    };
    let (car, generic_box) = track::with_files("MISC", |f| {
        let shape = collision::props::cone(f, "GENERIC_CAR").expect("the shape");
        (records(f, "GENERIC_CAR"), shape.bounds)
    });
    CameraSet {
        database: file::cameras(&track::file).unwrap(),
        viewports: file::viewports(&track::file).unwrap(),
        track: track::with_files(track, |f| records(f, &format!("{track}_OBJECTS"))),
        car,
        generic_box,
    }
}

fn text(words: &Words) -> String {
    let word = |w: &Word| match w {
        Word::Raw(s) => s.clone(),
        other => panic!("{other:?}"),
    };
    words.iter().map(word).collect()
}

/// What the tick said and showed, as the probe writes it.
fn said(w: &mut World, tick: i64) -> Vec<Value> {
    let mut out = Vec::new();
    for m in std::mem::take(&mut w.overlay.messages) {
        match m {
            Message::Banner { text, .. } => {
                let [Word::Id(id)] = text[..] else { panic!("{text:?}") };
                out.push(json!([tick, "banner", id]));
            }
            Message::Banner2 { b, .. } => out.push(json!([tick, "banner2", text(&b)])),
            _ => {}
        }
    }
    for s in std::mem::take(&mut w.output.sounds) {
        match s {
            SoundEvent::Speech { line, .. } => out.push(json!([tick, "say", line.0])),
            SoundEvent::UiInRace(s) => out.push(json!([tick, "play", s as u8])),
            _ => {}
        }
    }
    out
}

fn run(name: &str, file: &[u8], steps: &str) {
    let steps: Value = serde_json::from_str(steps).unwrap();
    let states = Image::parse(file).unwrap();
    let world = |i: usize| World::load(&states[i].1).unwrap();
    let mut w = world(0);
    let track = w.flow.race.track.clone();
    let ground = track::geometry(&track, w.flow.default_surface);
    track::attach(&mut w, &ground);
    ground.recall(&mut w.camera_ground);
    camera::attach(&mut w, &cameras(&track));
    let state = |w: &World| {
        json!([
            w.cars.iter().map(|c| c.lap).collect::<Vec<_>>(),
            w.cars.iter().map(|c| c.finish as u32).collect::<Vec<_>>(),
            w.flow.race_state
        ])
    };
    let mut laps = steps["laps"].as_array().unwrap().iter();
    let mut heard = Vec::new();
    let mut was = state(&w);
    let mut next = 1;
    for n in 1..=steps["ticks"].as_i64().unwrap() {
        tick(&mut w, |w| heard.extend(said(w, n)));
        heard.extend(said(&mut w, n));
        let now = state(&w);
        if now != was {
            let want = laps
                .next()
                .unwrap_or_else(|| panic!("{name}, tick {n}: {now}, nothing in the original"));
            let [a, b, c] = [&now[0], &now[1], &now[2]];
            assert_eq!(&json!([n, a, b, c]), want, "{name}");
            was = now;
        }
        if states.get(next).is_some_and(|s| s.0 == n.to_string()) {
            let mut d = differences(&w, &world(next));
            d.retain(|d| !DRAWN.iter().any(|b| d.contains(b)));
            assert!(
                d.is_empty(),
                "{name}, tick {n}: {} differences\n{}",
                d.len(),
                d[..d.len().min(20)].join("\n")
            );
            next += 1;
        }
    }
    assert_eq!((next, laps.count()), (states.len(), 0));
    assert_eq!(&Value::from(heard), &steps["said"], "{name}");
}

macro_rules! races {
    ($($name:ident)*) => {$(
        #[test]
        fn $name() {
            let file = include_bytes!(concat!("data/sim-modes_whole_", stringify!($name), ".bin"));
            run(stringify!($name), file, include_str!(concat!("data/sim-modes_whole_", stringify!($name), ".json")));
        }
    )*};
}
races!(racing boost_slow elimination split duel timeattack);
