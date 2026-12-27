//! What the renderer and the sound get of a race: against the numbers that the original's code reads (`scripts/reference/probes/sim-core_races.py sound`).

use fr3_api::draw::PropModel;
use fr3_api::sound::CarSound;
use fr3_base::Vec3;
use fr3_base::mem::Image;
use fr3_sim::World;
use fr3_sim::create::create_race;
use fr3_sim::draw::race_draw;
use fr3_sim::sound::race_sound;
use serde_json::Value;

mod race;
mod track;

fn world(file: &[u8], state: &str) -> World {
    World::load(&Image::state(file, state).unwrap()).unwrap()
}

/// The words in the order of `audio-effects_passes.py`.
fn words(c: &CarSound) -> Vec<u32> {
    let mut out = vec![c.control as u32, c.visible.into()];
    let mut floats = |v: &[f32]| out.extend(v.iter().map(|x| x.to_bits()));
    let three = |v: Vec3| [v.x, v.y, v.z];
    floats(&three(c.position));
    floats(&three(c.velocity));
    floats(&[c.rpm, c.speed, c.top_speed]);
    out.push(i32::from(c.gear) as u32);
    let mut floats = |v: &[f32]| out.extend(v.iter().map(|x| x.to_bits()));
    floats(&[c.load, c.throttle, c.brake, c.handbrake, c.axle_rpm, c.axle_speed]);
    floats(&[c.turbo[0], c.turbo[1], c.slipstream]);
    for w in &c.wheels {
        out.extend([
            w.grounded.into(),
            w.surface.into(),
            w.slip.to_bits(),
            w.slip_angle.to_bits(),
        ]);
        out.extend(three(w.offset).map(f32::to_bits));
    }
    out.push(c.u.to_bits());
    out
}

#[test]
fn the_sound_hears_what_the_original_hears() {
    let file = include_bytes!("data/sim-core_race_slow.bin");
    let mut w = world(file, "700");
    // an image does not tell the authored places of the last hubs
    for (c, model) in w.cars.iter_mut().zip(race::setup(&world(file, "loaded")).models) {
        c.far_hubs = model.far_hubs;
    }
    let want: Value = serde_json::from_str(include_str!("data/sim-core_race_sound.json")).unwrap();
    let row = |v: &Value| -> Vec<u32> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_u64().unwrap() as u32)
            .collect()
    };
    let got = race_sound(&w);
    let cars = want["cars"].as_array().unwrap();
    assert_eq!((got.cars.len(), cars.len()), (6, 6));
    for (got, want) in got.cars.iter().zip(cars) {
        assert_eq!(words(got), row(want), "car {}", got.car);
    }
    let ears = row(&want["ears"]);
    let [l] = &got.listeners[..] else {
        panic!("one listener")
    };
    for (i, v) in [l.camera.right, l.camera.up, l.camera.forward, l.camera.pos, l.velocity]
        .into_iter()
        .enumerate()
    {
        assert_eq!([v.x, v.y, v.z].map(f32::to_bits), ears[4 * i..4 * i + 3]);
    }
    assert_eq!((l.car, l.trackside), (0, false));
}

#[test]
fn the_picture_has_cars_props_markers_and_tokens() {
    let made = |file: &[u8]| create_race(race::setup(&world(file, "loaded")));
    // the target of DRAFTING has the marker in the only view; the cars that wait are not drawn
    let w = made(include_bytes!("data/sim-core_race_drafting.bin"));
    let d = race_draw(&w);
    let target = w.modes.drafting.target.unwrap().i();
    let marked: Vec<_> = d
        .cars
        .iter()
        .filter_map(|c| Some((usize::from(c.car), c.marker?)))
        .collect();
    assert_eq!((d.views.len(), marked.len(), marked[0].0), (1, 1, target));
    assert!(!marked[0].1.player_icon);
    assert_eq!(d.cars.len(), w.cars.iter().filter(|c| !c.hidden).count());
    let own = d.cars.iter().find(|c| c.car == 0).unwrap();
    assert!(own.height.abs() < 0.1, "{}", own.height);

    // two players point at each other
    let d = race_draw(&made(include_bytes!("data/sim-core_race_split.bin")));
    let icons: Vec<_> = d
        .cars
        .iter()
        .filter_map(|c| c.marker.map(|m| (m.view, m.player_icon)))
        .collect();
    assert_eq!(d.views.len(), 2);
    assert!(icons.len() == 2 && icons[0].0 != icons[1].0 && icons.iter().all(|i| i.1));

    let d = race_draw(&made(include_bytes!("data/sim-core_race_skills.bin")));
    let cones = d
        .props
        .iter()
        .filter(|p| p.model == PropModel::Cone("MARKER_CONE".into()) && p.visible);
    assert_eq!(cones.count(), 90);
    let d = race_draw(&made(include_bytes!("data/sim-core_race_seconds.bin")));
    let good = d.props.iter().filter(|p| p.model == PropModel::Token).count();
    let bad = d.props.iter().filter(|p| p.model == PropModel::BadToken).count();
    assert_eq!((good + bad, d.props.len()), (139, 139));
    assert!(good > 0 && bad > 0);
    let d = race_draw(&made(include_bytes!("data/sim-core_race_boost.bin")));
    assert_eq!(d.props.len(), 64);
    assert!(d.props.iter().any(|p| matches!(p.model, PropModel::Track(n) if n > 0)));

    let d = race_draw(&made(include_bytes!("data/sim-core_race_raceline.bin")));
    assert!(!d.racing_line[0].is_empty() && d.racing_line[1].is_empty());
}
