//! The AI against the original's functions: single calls on random situations of six cars, and the calls of whole races. Made by
//! `scripts/reference/probes/sim-ai_vectors.py`; more files of the same kind can be named in `SIM_AI_FILES`, separated by colons.

use fr3_base::mem::{Id, Image, Loader, differences};
use fr3_base::{Mat, Real, Vec3, r};
use fr3_sim::World;
use fr3_sim::ai;
use fr3_sim::world::CarId;
use fr3_sim::world::car::control;
use std::collections::BTreeMap;

/// Arguments and result of the corner speed, in memory that the game does not have.
const ARGS: u32 = 0x7ff1_0000;

/// Random situations on four tracks, calls during three races, and a car that comes back to the road with the handbrake.
const DATA: [&[u8]; 10] = [
    include_bytes!("data/sim-ai_japbf.bin"),
    include_bytes!("data/sim-ai_florb.bin"),
    include_bytes!("data/sim-ai_pacaf.bin"),
    include_bytes!("data/sim-ai_alasbf.bin"),
    include_bytes!("data/sim-ai_overtake.bin"),
    include_bytes!("data/sim-ai_relay.bin"),
    include_bytes!("data/sim-ai_boost.bin"),
    include_bytes!("data/sim-ai_recover.bin"),
    // with what the files of the game never have, no human or two, all modes and speeds to 130 m/s
    include_bytes!("data/sim-ai_wide.bin"),
    include_bytes!("data/sim-ai_wide2.bin"),
];

/// Number of calls and the differences, by function.
type Tally = BTreeMap<String, (usize, Vec<String>)>;

/// Runs the calls of a file. States are named "ROUND before" and "ROUND FUNCTION [CAR]" (of one car, or of all); each function starts from the "before" ahead of it.
fn run(file: &[u8]) -> (Tally, BTreeMap<i32, usize>) {
    let (mut tally, mut behaviours) = (Tally::new(), BTreeMap::new());
    let mut before: Option<World> = None;
    for (name, image) in Image::parse(file).unwrap() {
        let world = World::load(&image).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut words = name.split(' ').skip(1);
        let function = words.next().unwrap();
        let one = words.next().and_then(|n| n.parse().ok()).map(CarId::new);
        if function == "before" {
            before = Some(world);
            continue;
        }
        let mut w = before.clone().unwrap();
        let mut found = Vec::new();
        match function {
            "skill" => {
                for car in w.car_ids() {
                    ai::init_skill(&mut w, car);
                }
            }
            "limits" => {
                for car in w.car_ids().filter(|&c| one.is_none_or(|o| o == c)) {
                    if matches!(w.cars[car.i()].control, control::AI_ACTIVE | control::AI_INACTIVE) {
                        ai::car_limits(&mut w, car);
                    }
                }
            }
            "drivers" => {
                if let Some(one) = one {
                    w.driver_order = vec![one];
                }
                ai::update_drivers(&mut w);
                for c in w.driver_order.iter().map(|d| &w.cars[d.i()]) {
                    if c.control == control::AI_ACTIVE {
                        *behaviours.entry(c.behaviour).or_default() += 1;
                    }
                }
            }
            "handover" => {
                ai::hand_over_all(&mut w);
                for (i, (got, want)) in w.recording.inputs.iter().zip(&world.recording.inputs).enumerate() {
                    if got.input != want.input {
                        found.push(format!("input of car {i}: {} {}", got.input, want.input));
                    }
                }
            }
            "catchup" => ai::catch_up(&mut w),
            "corner" => {
                let [car, node, radius, want]: [f32; 4] = Loader::new(&image).get(ARGS).unwrap();
                let car = CarId::new(car as usize);
                let g = w.cars[car.i()].cornering_limit;
                let got = ai::corner_speed(&w, car, node as usize, radius, g).s();
                if got.to_bits() != want.to_bits() {
                    found.push(format!("{got} {want}"));
                }
            }
            _ => panic!("{name}"),
        }
        found.extend(differences(&w, &world));
        let entry = tally.entry(function.to_string()).or_default();
        entry.0 += 1;
        entry.1.extend(found.into_iter().map(|d| format!("{name}: {d}")));
    }
    (tally, behaviours)
}

#[test]
fn every_call_has_the_bits_of_the_original() {
    let files: Vec<Vec<u8>> = match std::env::var("SIM_AI_FILES") {
        Ok(paths) => paths.split(':').map(|p| std::fs::read(p).unwrap()).collect(),
        Err(_) => DATA.iter().map(|d| d.to_vec()).collect(),
    };
    // two at a time: a file of 100 rounds needs some 200 MB
    let results: Vec<_> = files
        .chunks(2)
        .flat_map(|pair| {
            std::thread::scope(|s| {
                let threads: Vec<_> = pair.iter().map(|f| s.spawn(|| run(f))).collect();
                threads.into_iter().map(|t| t.join().unwrap()).collect::<Vec<_>>()
            })
        })
        .collect();
    let (mut tally, mut behaviours) = (Tally::new(), BTreeMap::<i32, usize>::new());
    for (t, b) in results {
        for (function, (calls, found)) in t {
            let entry = tally.entry(function).or_default();
            entry.0 += calls;
            entry.1.extend(found);
        }
        for (behaviour, n) in b {
            *behaviours.entry(behaviour).or_default() += n;
        }
    }
    let mut wrong = 0;
    for (function, (calls, found)) in &tally {
        println!("{function}: {calls} calls, {} differences", found.len());
        for d in found.iter().take(25) {
            println!("    {d}");
        }
        wrong += found.len();
    }
    println!("behaviours: {behaviours:?}");
    assert_eq!(wrong, 0);
    if std::env::var("SIM_AI_FILES").is_err() {
        // every behaviour of the original occurs
        assert!(behaviours.keys().eq([0, 1, 4, 7, 8, 9, 10, 11, 13, 14].iter()));
    }
}

/// The skills in ten races, among them one of each mode with a tuning value, follow from what else is in memory.
#[test]
fn skills_of_whole_races() {
    let races: [(&str, &[u8]); 11] = [
        ("racing", include_bytes!("data/japbf_racing.bin")),
        ("boost", include_bytes!("data/florb_boost.bin")),
        ("elimination", include_bytes!("data/alas_elimination.bin")),
        ("overtake", include_bytes!("data/oval_overtake.bin")),
        ("duel", include_bytes!("data/oval_duel.bin")),
        ("drafting", include_bytes!("data/oval_drafting.bin")),
        ("raceline", include_bytes!("data/jap_raceline.bin")),
        ("relay", include_bytes!("data/jap_relay.bin")),
        ("skills", include_bytes!("data/jap_skills.bin")),
        ("seconds out", include_bytes!("data/jap_seconds_out.bin")),
        ("time attack", include_bytes!("data/jap_timeattack.bin")),
    ];
    for (name, file) in races {
        let world = World::load(&Image::parse(file).unwrap()[0].1).unwrap();
        let mut w = world.clone();
        for car in w.car_ids() {
            ai::init_skill(&mut w, car);
        }
        assert_eq!(differences(&w, &world), Vec::<String>::new(), "{name}");
        for car in w.car_ids() {
            let d = &w.drivers[car.i()];
            let new = ai::new_driver(car, d.player, d.grid_index);
            assert_eq!((new.car, d.grid_index), (d.car, car.i() as i32), "{name}");
        }
    }
}

/// The 70 cases of `ai-driver_vectors.json` (JAPBF, all three levels): each names all inputs of one decision and what the original made of them.
#[test]
fn cases_of_the_specification() {
    let cases: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../scripts/reference/probes/ai-driver_vectors.json"
    ))
    .unwrap();
    let start = World::load(&Image::parse(include_bytes!("data/japbf_racing.bin")).unwrap()[0].1).unwrap();
    let f = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
    let i = |v: &serde_json::Value| v.as_i64().unwrap() as i32;
    let vec = |v: &serde_json::Value| Vec3::new(f(&v[0]), f(&v[1]), f(&v[2]));
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 70);
    for (n, case) in cases.iter().enumerate() {
        let mut w = start.clone();
        w.flow.race.mode = i(&case["mode"]);
        w.flow.race_state = i(&case["race_state"]);
        w.session.level = i(&case["difficulty"]);
        w.session.tuning = f(&case["tuning"]);
        w.clock.set_substep(f(&case["dt"]));
        let cars = case["cars"].as_array().unwrap();
        let id = |k: usize| CarId::new(i(&cars[k]["idx"]) as usize);
        w.car_order = (0..cars.len()).map(id).collect();
        for (k, c) in cars.iter().enumerate() {
            let car = id(k);
            // a record of his own for the size, the grip and the greatest wheel angle
            let mut record = w.db.cars[w.cars[car.i()].record.unwrap().i()].clone();
            let mut body = w.db.bodies[record.body.unwrap().i()].clone();
            let mut control = w.db.controls[record.control.unwrap().i()].clone();
            (body.dimensions.x, body.dimensions.z) = (f(&c["W"]), f(&c["L"]));
            // the file has the value of the x87 stack, which the original stores
            let lock = Real::new(c["steermax"].as_f64().unwrap()).s();
            control.angle_factor = 1.0;
            let near = lock / 0.017_453_292;
            control.steering_angle[0] = (0..16)
                .map(|d| f32::from_bits(near.to_bits() - 8 + d))
                .find(|&a| (r(a) * 0.017_453_292f32).s() == lock)
                .unwrap();
            record.ai_lateral_grip = f(&c["fast"]);
            record.body = Some(Id::new(w.db.bodies.len()));
            record.control = Some(Id::new(w.db.controls.len()));
            w.db.bodies.push(body);
            w.db.controls.push(control);
            w.db.cars.push(record);
            let own = &mut w.cars[car.i()];
            own.record = Some(Id::new(w.db.cars.len() - 1));
            (own.matrix.right, own.matrix.forward) = (vec(&c["right"]), vec(&c["fwd"]));
            (own.matrix.pos, own.velocity) = (vec(&c["pos"]), vec(&c["vel"]));
            (own.progress, own.u, own.node) = (f(&c["prog"]), f(&c["u"]), i(&c["node"]) as i16);
            (own.speed, own.braking_limit, own.cornering_limit) = (f(&c["v"]), f(&c["acc"]), f(&c["grip"]));
            (own.line_distance, own.line_offset) = (f(&c["off"]), f(&c["rl"]));
            (own.control, own.behaviour) = (i(&c["ctl"]), i(&c["beh"]));
            let model = &mut w.models[car.i()];
            (model.handbrake, model.crank) = (f(&c["hb"]), f(&c["crank"]));
            let driver = &mut w.drivers[car.i()];
            driver.reverse_timer = f(&c["t_rev"]);
            (driver.turn, driver.gap, driver.committed_gap) = (i(&c["turn"]), i(&c["gap"]), i(&c["gap2"]));
            let body = w.body_mut(car);
            (body.contact_flags, body.contact_dot) = (i(&c["flags"]), f(&c["ndot"]));
            body.state.attitude[0] = Mat::IDENTITY;
            body.state.angular_velocity[0] = Vec3::new(0.0, f(&c["yaw"]), 0.0).into();
            for (k, point) in body.points[..4].iter_mut().enumerate() {
                let wheel = point.wheel.as_mut().unwrap();
                (wheel.slip_angle, wheel.slip) = (f(&c["slipa"][k]), f(&c["slip"][k]));
                // only the sum of the two front wheels matters
                wheel.basis.forward = if k == 0 { vec(&c["wdir"]) } else { Vec3::ZERO };
            }
        }
        if let Some(relay) = case["relay"].as_array() {
            w.modes.relay.runner = [Some(id(i(&relay[0]) as usize)), None];
            w.modes.relay.partner = [Some(id(i(&relay[1]) as usize)), None];
        }
        let me = id(i(&case["me"]) as usize);
        if case["relay"].is_array() {
            w.cars[me.i()].team = 2;
        }
        w.driver_order = vec![me];
        ai::update_drivers(&mut w);
        let (out, c, d) = (&case["out"], &w.cars[me.i()], &w.drivers[me.i()]);
        let got = [c.throttle, c.brake, c.steer, d.reverse_timer, c.braking_limit];
        let want = ["throttle", "brake", "steer", "t_rev", "acc"].map(|k| f(&out[k]));
        assert_eq!(got.map(f32::to_bits), want.map(f32::to_bits), "{n}: {got:?} {want:?}");
        assert_eq!(
            [c.behaviour, d.turn, d.gap, d.committed_gap],
            ["beh", "turn", "gap", "gap2"].map(|k| i(&out[k])),
            "{n}"
        );
    }
}
