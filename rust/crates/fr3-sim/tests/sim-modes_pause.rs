//! What a race that stops does to wheels and steering wheels, against the original's code on the same race (`scripts/reference/probes/sim-modes_pause.py`).

use fr3_api::input::Rumble;
use fr3_base::mem::Image;
use fr3_sim::effects::parts;
use fr3_sim::world::CarId;
use fr3_sim::{World, drivetrain, session};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/sim-modes_pause.json");

fn race() -> World {
    World::load(&Image::state(include_bytes!("data/japbf_racing.bin"), "start").unwrap()).unwrap()
}

fn bits(v: &Value) -> f32 {
    f32::from_bits(v.as_u64().unwrap() as u32)
}

#[test]
fn a_stopped_race_shows_sharp_wheels_and_counts_no_force() {
    let data: Value = serde_json::from_str(DATA).unwrap();
    let steps = data["steps"].as_array().unwrap();
    let mut w = race();
    for step in steps {
        let name = format!("{} {}", step["step"], step["humans"]);
        w.flow.race.humans = step["humans"].as_i64().unwrap() as i32;
        w.output.wheel_forces.clear();
        match step["step"].as_str().unwrap() {
            "drive" => {}
            "pause" => assert!(session::stop(&mut w)),
            "resume" => session::resume(&mut w),
            "freeze" => session::set_time_scale(&mut w, 0.0),
            "thaw" => session::set_time_scale(&mut w, 1.0),
            other => panic!("{other}"),
        }
        let (rpm, shown) = (step["rpm"].as_array().unwrap(), step["shown"].as_array().unwrap());
        assert_eq!((rpm.len(), shown.len()), (24, 24));
        for (i, (rpm, shown)) in rpm.iter().zip(shown).enumerate() {
            let body = w.bodies[i / 4].as_mut().unwrap();
            body.points[i % 4].wheel.as_mut().unwrap().rpm = bits(rpm);
            let moving = parts::wheel(&w, CarId::new(i / 4), i % 4).moving;
            // WHEEL_MOVING and WHEEL_STATIC
            assert_eq!(json!([moving, !moving].map(i32::from)), *shown, "{name}, wheel {i}");
        }
        let forces = w.output.wheel_forces.iter().map(|f| json!([f.0, f.1.to_bits()]));
        assert_eq!(json!(forces.collect::<Vec<_>>()), step["forces"], "{name}");
    }
    assert_eq!(steps.len(), 10);
}

/// 0x5134d0: a wheel that spins shakes the pad only while the car moves, at 5 m/s too, or the driver does something.
#[test]
fn a_skid_is_felt_from_five_metres_per_second_on() {
    let data: Value = serde_json::from_str(DATA).unwrap();
    let car = CarId::new(0);
    for row in data["skid"].as_array().unwrap() {
        let mut w = race();
        w.cars[0].speed = bits(&row[0]);
        let m = &mut w.models[0];
        (m.throttle, m.brake, m.gear, m.rpm) = (bits(&row[1]), bits(&row[2]), 1, 0.0);
        w.bodies[0].as_mut().unwrap().points[0].spin_state = 1;
        w.session.vibration = Default::default();
        w.settings[0].vibration = true;
        w.settings[0].controller = 2;
        w.output.rumble.clear();
        drivetrain::engine_rumble(&mut w, car);
        let starts = |e: &Rumble| matches!(e, Rumble::Start { id: 9, .. });
        assert_eq!(json!(i32::from(w.output.rumble.iter().any(starts))), row[3], "{row}");
    }
}

/// 0x49f1c0 does not touch the flag 0x5921d8: the race goes on behind the menu.
#[test]
fn the_pause_of_a_network_race_leaves_the_wheels() {
    let mut w = race();
    let wheel = |w: &mut World| w.bodies[0].as_mut().unwrap().points[0].wheel.as_mut().unwrap().rpm = 900.0;
    wheel(&mut w);
    (w.session.paused, w.network.paused) = (1, true);
    assert!(parts::wheel(&w, CarId::new(0), 0).moving);
    w.network.paused = false;
    assert!(!parts::wheel(&w, CarId::new(0), 0).moving);
}
