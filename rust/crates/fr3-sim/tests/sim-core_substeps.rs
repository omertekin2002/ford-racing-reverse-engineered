//! Whole substeps of all bodies on the real track (`scripts/reference/probes/sim-core_cases.py substeps`): latches, ground, tyres, walls, pairs,
//! integration, lists.

use fr3_base::mem::{Image, Loader, differences};
use fr3_base::num::wrap01;
use fr3_base::vec3;
use fr3_sim::core;
use fr3_sim::track::ground::Geometry;
use fr3_sim::track::line;
use fr3_sim::world::{BodyId, Slot, World};
use std::sync::Arc;

mod track;

/// DEFAULT_TRACK_SURFACE of JAPBF.
const SURFACE: u8 = 18;

fn compare(name: &str, got: &World, want: &World, bad: &mut Vec<String>) {
    let mut all = differences(&got.bodies, &want.bodies);
    all.extend(differences(&got.slots, &want.slots));
    all.extend(differences(&got.physics, &want.physics));
    bad.extend(all.into_iter().map(|d| format!("{name}: {d}")));
}

/// Loads a state with its track. A point without a texture remembers no triangle.
fn load(image: &Image, geometry: &Arc<Geometry>) -> World {
    let mut w = World::load(image).unwrap();
    track::attach(&mut w, geometry);
    for p in w.bodies.iter_mut().flatten().flat_map(|b| &mut b.points) {
        if p.texture == -1 {
            p.cache.ground.triangle = None;
        }
    }
    w
}

#[test]
fn substeps_of_a_race_and_settling() {
    let geometry = track::geometry("JAPBF", SURFACE);
    let states: Vec<(String, World)> = Image::parse(include_bytes!("data/sim-core_substeps.bin"))
        .unwrap()
        .into_iter()
        .map(|(name, image)| (name, load(&image, &geometry)))
        .collect();
    let mut bad = Vec::new();
    let find = |name: &str| &states.iter().find(|s| s.0 == name).unwrap().1;
    let mut cases = 0;
    for (name, before) in states.iter().filter(|s| s.0.ends_with("before")) {
        let k: i32 = name.split(' ').nth(1).unwrap().parse().unwrap();
        let mut w = before.clone();
        core::prologue(&mut w, k);
        core::step(&mut w, k);
        compare(name, &w, find(&name.replace("before", "after")), &mut bad);
        cases += 1;
    }
    assert_eq!(cases, 11);
    let after = |hit: fn(&Slot) -> i32| {
        states
            .iter()
            .filter(|s| s.0.ends_with("after") && s.1.slots.iter().any(|s| hit(s) != 0))
            .count()
    };
    assert!(after(|s| s.car_hit) > 3 && after(|s| s.wall_hit) > 0, "nothing was hit");
    let mut w = find("settle 0").clone();
    for n in 1..=150 {
        core::prologue(&mut w, 0);
        core::step(&mut w, 0);
        if matches!(n, 10 | 150) {
            compare(&format!("settle {n}"), &w, find(&format!("settle {n}")), &mut bad);
        }
    }
    assert!(
        bad.is_empty(),
        "{} differences\n{}",
        bad.len(),
        bad[..bad.len().min(60)].join("\n")
    );
}

/// 0x50b1f0 without the car model: line, pose on the ground, probes of all points.
#[test]
fn a_car_is_put_on_the_track() {
    let geometry = track::geometry("JAPBF", SURFACE);
    let states = Image::parse(include_bytes!("data/sim-core_place.bin")).unwrap();
    let (mut bad, mut cases) = (Vec::new(), 0);
    for pair in states[1..].chunks(2) {
        let [(name, before), (_, after)] = pair else { panic!() };
        let [laps, lateral, x, y, z, given]: [f32; 6] = Loader::new(before).get(0xe000_0020).unwrap();
        let id = BodyId::new(name.split(' ').nth(1).unwrap().parse().unwrap());
        let (mut w, want) = (load(before, &geometry), load(after, &geometry));
        // what 0x50b8d0 does to the body
        let s = &mut w.bodies[id.i()].as_mut().unwrap().state;
        for cells in [
            &mut s.acceleration,
            &mut s.force,
            &mut s.angular_velocity,
            &mut s.angular_momentum,
            &mut s.torque,
        ] {
            cells[0] = Default::default();
        }
        let at = line::at_offset(&w.line, wrap01(laps), lateral);
        core::set_position(&mut w, id, at, 0.0, true);
        let direction = if given != 0.0 {
            vec3(x, y, z)
        } else {
            vec3(0.0, 0.0, 1.0)
        };
        core::align_to_ground(&mut w, id, direction);
        core::reset_points(&mut w, id);
        let all = differences(&w.bodies, &want.bodies);
        bad.extend(all.into_iter().map(|d| format!("{name}: {d}")));
        cases += 1;
    }
    assert_eq!(cases, 10);
    assert!(
        bad.is_empty(),
        "{} differences\n{}",
        bad.len(),
        bad[..bad.len().min(60)].join("\n")
    );
}

/// 0x4f9eb0 with everything in it: six cars that were put on the grid come to rest.
#[test]
fn the_cars_settle_before_a_race() {
    let geometry = track::geometry("JAPBF", SURFACE);
    let file = include_bytes!("data/sim-core_settle.bin");
    let state = |name| load(&Image::state(file, name).unwrap(), &geometry);
    let (mut w, want) = (state("before"), state("after"));
    core::settle(&mut w);
    let mut bad = Vec::new();
    compare("after", &w, &want, &mut bad);
    bad.extend(differences(&w.models, &want.models));
    bad.extend(differences(&w.cars, &want.cars));
    bad.extend(differences(&w.clock, &want.clock));
    assert!(
        bad.is_empty(),
        "{} differences\n{}",
        bad.len(),
        bad[..bad.len().min(60)].join("\n")
    );
}
