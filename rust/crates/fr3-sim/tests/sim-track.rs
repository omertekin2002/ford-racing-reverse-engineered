//! Positions, distances, triggers, wrong way and the car update around the line against single calls of the original on random states
//! (`scripts/reference/probes/sim-track_vectors.py calls`).

mod track;

use fr3_base::mem::{Image, assert_same};
use fr3_base::vec3;
use fr3_formats::{scene, xbx};
use fr3_sim::collision::props::{Cones, PropShape};
use fr3_sim::track::progress::{self, distance_ahead, distance_between, touched, wrong_way};
use fr3_sim::track::{positions, triggers};
use fr3_sim::world::{CarId, Subject, Trigger, TriggerId, World};

/// A race with six cars at GO.
fn race() -> World {
    let mut w = World::load(&Image::state(include_bytes!("data/japbf_racing.bin"), "start").unwrap()).unwrap();
    w.triggers.clear();
    w.events.clear();
    w
}

fn float(x: u32) -> f32 {
    f32::from_bits(x)
}

/// Runs `call` on every line that begins with `name` and compares the words behind the "=".
fn compare(name: &str, mut call: impl FnMut(&[u32]) -> Vec<u32>) {
    let words = |s: &str| -> Vec<u32> {
        s.split_whitespace()
            .map(|x| u32::from_str_radix(x, 16).unwrap())
            .collect()
    };
    let (mut all, mut bad) = (0, Vec::new());
    for l in include_str!("data/sim-track_calls.txt").lines() {
        let Some(l) = l.strip_prefix(name).and_then(|l| l.strip_prefix(' ')) else {
            continue;
        };
        let (before, after) = l.split_once('=').unwrap();
        let (got, want) = (call(&words(before)), words(after));
        all += 1;
        if got != want {
            bad.push(format!("{before}\n   port     {got:x?}\n   original {want:x?}"));
        }
    }
    assert!(all > 0);
    assert!(
        bad.is_empty(),
        "{name}: {} of {all} differ\n{}",
        bad.len(),
        bad[..bad.len().min(5)].join("\n")
    );
}

/// The queued events as the probe writes them, and an empty queue.
fn events(w: &mut World) -> Vec<u32> {
    let id = |s: Subject| match s {
        Subject::Car(c) => c.i() as u32,
        Subject::Trigger(t) => t.i() as u32,
        _ => 0,
    };
    w.events
        .drain(..)
        .flat_map(|e| [e.kind as u32, id(e.a), id(e.b)])
        .collect()
}

#[test]
fn race_positions() {
    let mut w = race();
    compare("positions", |v| {
        w.car_order = v[..6].iter().map(|&i| CarId::new(i as usize)).collect();
        for (c, v) in w.cars.iter_mut().zip(v[6..].chunks(4)) {
            (c.progress, c.u, c.finish, c.place) = (float(v[0]), float(v[1]), v[2] as i32, v[3] as u8);
        }
        positions::update(&mut w);
        let order = w.car_order.iter().map(|c| c.i() as u32);
        order.chain(w.cars.iter().map(|c| c.place.into())).collect()
    });
}

#[test]
fn distances_between_cars() {
    let mut w = race();
    let (a, b) = (CarId::new(0), CarId::new(1));
    compare("distances", |v| {
        w.cars[0].progress = float(v[0]);
        w.cars[1].progress = float(v[1]);
        vec![distance_between(&w, a, b).to_bits(), distance_ahead(&w, a, b).to_bits()]
    });
}

/// 0x4e8b10 and 0x4e8a70 with a whole number of laps between the cars, and a hair more or less (`sim-track_distances.py`). A car that is a hair more than a
/// lap ahead is 0 m away, and in the slipstream.
#[test]
fn distances_of_whole_laps() {
    let data: serde_json::Value = serde_json::from_str(include_str!("data/sim-track_distances.json")).unwrap();
    let mut w = race();
    w.line.length = float(data["length"].as_u64().unwrap() as u32);
    let (a, b) = (CarId::new(0), CarId::new(1));
    let rows: Vec<[u32; 4]> = serde_json::from_value(data["rows"].clone()).unwrap();
    for row in &rows {
        w.cars[0].progress = float(row[0]);
        w.cars[1].progress = float(row[1]);
        let got = [distance_ahead(&w, a, b), distance_between(&w, a, b)];
        assert_eq!(
            got.map(f32::to_bits),
            row[2..],
            "{} {}",
            w.cars[0].progress,
            w.cars[1].progress
        );
    }
    assert_eq!(rows.len(), 204);

    (w.cars[0].progress, w.cars[1].progress) = (-(2.0f32.powi(-30)), 1.0);
    w.car_order = vec![b, a];
    for c in &mut w.cars[..2] {
        (c.line_offset, c.line_distance) = (0.0, 0.0);
    }
    fr3_sim::tyres::slipstream_and_aero(&mut w, a);
    assert_eq!(w.models[0].slipstream, 1.0);
}

#[test]
fn crossing_a_lap_fraction() {
    let mut w = race();
    compare("crossings", |v| {
        let c = &mut w.cars[0];
        (c.progress, c.u, c.previous_progress, c.previous_u) = (float(v[0]), float(v[1]), float(v[2]), float(v[3]));
        vec![triggers::passed(c, float(v[4])).into(), touched(c, float(v[4])).into()]
    });
}

#[test]
fn wrong_way_sign() {
    let mut w = race();
    compare("wrong_way", |v| {
        let c = &mut w.cars[0];
        (c.u, c.previous_u, c.node) = (float(v[0]), float(v[1]), v[2] as i16);
        (c.line_distance, c.line_offset) = (float(v[3]), float(v[4]));
        c.matrix.forward = vec3(float(v[5]), float(v[6]), float(v[7]));
        vec![wrong_way(&w, CarId::new(0)).into()]
    });
}

#[test]
fn trigger_lists_and_their_events() {
    let mut w = race();
    let made = include_str!("data/sim-track_calls.txt")
        .lines()
        .filter(|l| l.starts_with("triggers "));
    // the checks behind each list belong to it
    let mut lists = Vec::new();
    compare("triggers", |v| {
        w.triggers.clear();
        for t in v.chunks(4) {
            triggers::create(&mut w, t[0] as i32, float(t[1]), float(t[2]), float(t[3]), None);
        }
        lists.push(w.triggers.clone());
        let row = |t: &fr3_sim::world::Trigger| {
            let p = t.position;
            let numbers = [t.offset, t.radius, t.radius_squared, t.u, p.x, p.y, p.z];
            numbers
                .map(f32::to_bits)
                .into_iter()
                .chain([t.kind as u32])
                .collect::<Vec<_>>()
        };
        w.triggers.iter().flat_map(row).collect()
    });
    assert_eq!(lists.len(), made.count());
    let mut n = 0;
    compare("check", |v| {
        w.triggers = lists[n / 25].clone();
        n += 1;
        let (car, trigger) = (CarId::new(v[0] as usize), TriggerId::new(v[1] as usize));
        for c in &mut w.cars {
            c.next_trigger = Some(trigger);
        }
        let c = &mut w.cars[car.i()];
        (c.progress, c.u, c.previous_progress, c.previous_u) = (float(v[3]), float(v[4]), float(v[5]), float(v[6]));
        c.last_lap_progress = float(v[7]);
        c.matrix.pos = vec3(float(v[8]), float(v[9]), float(v[10]));
        triggers::check(&mut w, car, v[2] != 0);
        let mut got = vec![w.cars[car.i()].last_lap_progress.to_bits()];
        got.extend(w.cars.iter().map(|c| c.next_trigger.unwrap().i() as u32));
        got.extend(events(&mut w));
        got
    });
}

#[test]
fn car_update() {
    let mut w = race();
    triggers::create(&mut w, triggers::kind::START_FINISH_LINE, 1.0, 0.0, 0.0, None);
    triggers::create(&mut w, triggers::kind::RELAY_PARTNER_START, 0.4, 0.0, 0.0, None);
    compare("update", |v| {
        let car = CarId::new(v[0] as usize);
        let i = car.i();
        w.flow.race_state = v[1] as i32;
        w.clock.substep = float(v[7]);
        let c = &mut w.cars[i];
        (c.finish, c.control, c.hidden) = (v[2] as i32, v[3] as i32, v[4] != 0);
        c.next_trigger = Some(TriggerId::new(v[5] as usize));
        c.node = v[6] as i16;
        (c.progress, c.u, c.previous_progress, c.previous_u) = (float(v[8]), float(v[9]), 9.0, 9.0);
        c.matrix.pos = vec3(float(v[10]), float(v[11]), float(v[12]));
        (c.race_time, c.lap_time, c.speed) = (float(v[13]), float(v[14]), float(v[15]));
        (c.flame, c.boost_time, c.last_lap_progress) = (float(v[16]), float(v[17]), float(v[18]));
        (c.line_distance, c.line_offset, c.camera_opacity) = (3.0, 4.0, [0.5; 2]);
        // +0x10c is not an input of the probe
        w.models[i].boost = 2.0;

        // the order of 0x4dfe50; the functions of other areas are counted as the probe counts them
        let called = if progress::begin(&mut w, car) {
            progress::boost_flame(&mut w, car);
            let ai = matches!(w.cars[i].control, 1 | 2);
            if ai {
                progress::burn_ai_boost(&mut w, car);
            }
            progress::move_along(&mut w, car);
            0b11010 | u32::from(ai) << 2
        } else {
            1
        };
        let (c, slot) = (&w.cars[i], &w.slots[i]);
        let mut got = [c.progress, c.u, c.previous_progress, c.previous_u]
            .map(f32::to_bits)
            .to_vec();
        got.push(c.node as u32);
        let numbers = [
            c.line_distance,
            c.line_offset,
            c.previous_line_distance,
            c.last_lap_progress,
            c.race_time,
            c.lap_time,
        ];
        got.extend(numbers.map(f32::to_bits));
        got.push(c.finish as u32);
        got.extend(
            [
                c.boost_time,
                c.flame,
                w.models[i].boost,
                c.camera_opacity[0],
                c.camera_opacity[1],
            ]
            .map(f32::to_bits),
        );
        got.extend([c.next_trigger.unwrap().i() as u32, slot.node as u32]);
        got.extend([slot.lap_fraction, slot.list_lap_fraction].map(f32::to_bits));
        got.push(called);
        got.extend(events(&mut w));
        got
    });
}

/// Measures of the cone that marks the gates.
fn marker_cone() -> PropShape {
    let read = |name: &str| {
        let bytes = std::fs::read(format!(
            "{}/../../../game/3DDATA/MISC/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        fr3_vfs::unpack_fr3_resource(&bytes).unwrap().to_vec()
    };
    let (info, database) = (read("bininfo.BIN"), read("3dobjdb.BIN"));
    let info = scene::parse_bininfo(&info).unwrap();
    let database = scene::parse_3dobjdb(&database, Some(&info)).unwrap();
    let options = xbx::XbxVertexOptions {
        apply_slot_offsets: false,
    };
    let (meshes, vertices) = (read("3dobjs.XBX"), read("3dobjsp.XBX"));
    let meshes = xbx::parse_xbx(&meshes, &vertices, options).unwrap();
    let shape = info.shapes.iter().position(|s| *s == "MARKER_CONE").unwrap();
    // the shape has levels of detail; the box is that of the nearest mesh (0x43e360)
    let near = match &database.roots[shape].children {
        scene::SceneChildren::Indirect(levels) => levels.get(0).unwrap() as usize,
        other => panic!("{other:?}"),
    };
    let mesh = &meshes[near];
    let [min_x, max_x, min_y, max_y, min_z, max_z] = mesh.bounds;
    PropShape {
        handle: 0,
        bounds: [vec3(min_x, min_y, min_z), vec3(max_x, max_y, max_z)],
        radius: mesh.radius,
    }
}

/// The gates of DRIVING_SKILLS as the running game had made them, made again.
#[test]
fn gates_with_cones() {
    let want = World::load(&Image::state(include_bytes!("data/jap_skills.bin"), "start").unwrap()).unwrap();
    let mut w = want.clone();
    w.geometry = track::geometry("JAPBF", 0);
    w.triggers.clear();
    let mut cones = Cones {
        shape: marker_cone(),
        ..Cones::default()
    };
    let mut gates = 0;
    for t in &want.triggers {
        let made = triggers::create(&mut w, t.kind, t.u, t.offset, t.radius, Some(&mut cones));
        let got = w.triggers[made.i()].clone();
        let cones = got.cones;
        assert_same(&Trigger { cones: t.cones, ..got }, t);
        for (new, old) in cones.iter().zip(&t.cones) {
            let (Some(new), Some(old)) = (new, old) else {
                assert_eq!(new.is_some(), old.is_some());
                continue;
            };
            let (new, old) = (&w.props[new.i()], &want.props[old.i()]);
            assert_same(&new.start, &old.start);
            assert_eq!((new.start_u, new.lateral), (old.start_u, old.lateral));
            gates += 1;
        }
    }
    println!("{gates} cones, {} triggers", want.triggers.len());
    assert!(gates > 0);
}
