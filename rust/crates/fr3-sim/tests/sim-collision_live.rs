//! Contacts in the **running** original (`scripts/reference/probes/sim-collision_live.py`): cars on their roofs, thrown into each other, into walls, into props and over the
//! border of the ground, then up to seven seconds of whole ticks. Every bit of the world is compared.
//!
//! `COLLISION_LIVE` names other recordings, separated by commas.

mod track;

use fr3_base::mem::{Field, Image, differences};
use fr3_sim::tick::game_tick;
use fr3_sim::world::{BodyRecordId, Fader, World};

/// What the renderer writes, or what is there only for a car in the picture. The game ran without drawing.
const DRAWN: [&str; 12] = [
    "clock.frame_dt",
    ".visible",
    ".hubs[",
    ".wheel_spin[",
    ".spoiler",
    ".brake_flare",
    ".view_opacity",
    ".wheel_effects",
    "effects.",
    "rng.engine",
    "rng.particles",
    "flow.stage",
];

/// What differs between the port and the state `want`.
fn compare(w: &World, mut want: World) -> Vec<String> {
    let mut w = w.clone();
    // an image does not tell what is left in a free fader
    w.faders
        .iter_mut()
        .filter(|f| f.active == 0)
        .for_each(|f| *f = Fader::zero());
    // both worlds number the records in the order in which they met them
    let names: Vec<_> = want.db.bodies.iter().map(|b| b.name.clone()).collect();
    let same = |id: &mut Option<BodyRecordId>| {
        *id = id.and_then(|id| {
            w.db.bodies
                .iter()
                .position(|b| b.name == names[id.i()])
                .map(BodyRecordId::new)
        });
    };
    want.slots.iter_mut().for_each(|s| same(&mut s.body_record));
    want.props.iter_mut().for_each(|p| same(&mut p.record));
    // the handle of the track's textures (low byte) counts the tracks that the game had loaded before
    for w in [&mut w, &mut want] {
        let points = w.bodies.iter_mut().flatten().flat_map(|b| &mut b.points);
        points.filter(|p| p.texture != -1).for_each(|p| p.texture |= 0xff);
    }
    let mut d = differences(&w, &want);
    d.retain(|d| !DRAWN.iter().any(|drawn| d.contains(drawn)));
    d
}

fn run(name: &str, file: &[u8]) -> Vec<String> {
    let states = Image::parse(file).unwrap();
    let mut bad = Vec::new();
    let place = states[0].0.split(' ').next().unwrap();
    let geometry = track::geometry(place, World::load(&states[0].1).unwrap().flow.default_surface);
    let mut w = World::load(&states[0].1).unwrap();
    let (mut done, mut lost) = (0, false);
    for (state, image) in &states {
        let ticks: u32 = state.rsplit(' ').next().unwrap().parse().unwrap();
        if ticks == 0 {
            w = World::load(image).unwrap();
            track::attach(&mut w, &geometry);
            (done, lost) = (0, false);
            continue;
        }
        if lost {
            continue;
        }
        while done < ticks {
            game_tick(&mut w);
            done += 1;
        }
        let d = compare(&w, World::load(image).unwrap());
        if !d.is_empty() {
            lost = true;
            bad.push(format!(
                "{name}: {state}: {} differences (port, original)\n   {}",
                d.len(),
                d[..d.len().min(25)].join("\n   ")
            ));
        }
    }
    bad
}

#[test]
fn cars_on_roofs_against_walls_and_into_props() {
    let bad = run("kept", include_bytes!("data/sim-collision_live.bin"));
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "compares recordings that are made for the occasion"]
fn recordings_of_the_day() {
    let mut bad = Vec::new();
    for name in std::env::var("COLLISION_LIVE").expect("COLLISION_LIVE").split(',') {
        bad.extend(run(name, &std::fs::read(name).unwrap()));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
