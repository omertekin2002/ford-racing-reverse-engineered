//! The cameras of the running original, with its own keys and pictures (`scripts/reference/probes/sim-camera_live.py`): from each tick to the next one the port makes the
//! whole tick, and every bit of the directors, cameras and mountings is compared.

mod race;
mod track;

use fr3_base::mem::{Image, differences};
use fr3_sim::camera;
use fr3_sim::replay;
use fr3_sim::tick::game_tick;
use fr3_sim::world::{CarId, World};

fn run(file: &[u8]) {
    let states = Image::parse(file).unwrap();
    let start = World::load(&states[0].1).unwrap();
    let geometry = track::geometry(&start.flow.race.track, start.flow.default_surface);
    let set = race::setup(&start).cameras;
    let mut bad = Vec::new();
    let mut count = 0;
    for pair in states.windows(2) {
        let [(name, before), (then, after)] = pair else {
            unreachable!()
        };
        if then.ends_with(" 0") {
            continue;
        }
        let mut w = World::load(before).unwrap();
        track::attach(&mut w, &geometry);
        geometry.recall(&mut w.camera_ground);
        camera::attach(&mut w, &set);
        let want = World::load(after).unwrap();
        let replayed = w.clock.replay_mode == replay::mode::PLAYING;
        if replayed {
            // an image does not hold the recording: the cars come from the tick after, and only the cameras move
            let was = std::mem::replace(&mut w, want.clone());
            (w.directors, w.cameras, w.mountings) = (was.directors, was.cameras, was.mountings);
            (w.camera_ground, w.settings, w.rng) = (was.camera_ground, was.settings, was.rng);
            w.geometry = geometry.clone();
            w.cars.iter_mut().for_each(|c| c.camera_opacity = [1.0; 2]);
            // the car of a player sets the angle of the view before (0x50cef0)
            for d in w.directors.iter().filter(|d| d.enabled == 1) {
                w.cameras[d.active.unwrap().i()].fov = 70.0;
            }
            camera::update_directors(&mut w);
        } else {
            game_tick(&mut w);
        }
        // a key that was read after the tick waits already
        for (d, want) in w.directors.iter_mut().zip(&want.directors) {
            d.pending = want.pending;
        }
        // F1 acts at once
        if w.directors
            .iter()
            .zip(&want.directors)
            .any(|(d, w)| d.enabled != w.enabled)
        {
            camera::show_other_player(&mut w);
        }
        let mut d = differences(&w.directors, &want.directors);
        d.extend(differences(&w.cameras, &want.cameras));
        d.extend(differences(&w.mountings, &want.mountings));
        if !replayed {
            d.extend(differences(&w.rng.game, &want.rng.game));
        }
        for (car, want) in w.cars.iter().zip(&want.cars) {
            d.extend(differences(&car.camera_opacity, &want.camera_opacity));
        }
        for (s, want) in w.settings.iter().zip(&want.settings) {
            d.extend(differences(&s.camera, &want.camera));
        }
        count += 1;
        if !d.is_empty() {
            bad.push(format!(
                "{name}: {}\n   {}",
                d.len(),
                d[..d.len().min(12)].join("\n   ")
            ));
        }
    }
    assert!(bad.is_empty(), "{} of {count}\n{}", bad.len(), bad.join("\n"));
    let mut shown = Vec::new();
    for (_, state) in &states {
        let w = World::load(state).unwrap();
        let d = w.directors.iter().find(|d| d.enabled == 1).unwrap();
        let now = (d.subject.map(CarId::i), w.cameras[d.active.unwrap().i()].group);
        if shown.last() != Some(&now) {
            shown.push(now);
        }
    }
    println!("{count} ticks equal; cars and groups of cameras shown: {shown:?}");
}

/// A race on a split screen: the intro and its end, Enter, 1, Backspace and Tab, the end of the race.
#[test]
fn split() {
    run(include_bytes!("data/sim-camera_live_split.bin"));
}

/// A replay on a split screen with F2 and F1.
#[test]
fn replay_keys() {
    run(include_bytes!("data/sim-camera_live_replay.bin"));
}

/// Files of the probe that are too large to keep.
#[test]
fn many() {
    for path in std::env::var("FR3_LIVE_CAMERAS").iter().flat_map(|l| l.split(',')) {
        println!("{path}");
        run(&std::fs::read(path).unwrap());
    }
}
