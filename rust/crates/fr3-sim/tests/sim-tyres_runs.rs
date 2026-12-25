//! Whole runs of one car on a plane, tick after tick, against the original's own substep
//! (`scripts/reference/probes/sim-tyres_vectors.py runs`, `car-tyres-suspension.md` 16): latches, ground, wheels, tyres,
//! integration and the car model with its drivetrain. Only the controls go in; nothing is put right between the ticks.

use fr3_base::mem::{Image, Loader, differences};
use fr3_base::{Vec3, r};
use fr3_sim::track::ground::Geometry;
use fr3_sim::world::car::control;
use fr3_sim::world::model::input;
use fr3_sim::world::{CarId, Wheel, World};
use fr3_sim::{core, drivetrain};
use std::sync::Arc;

const TABLE: u32 = 0x7fe0_0000;
const COLUMNS: usize = 42;

/// Throttle, brake, handbrake and steering of a scenario of `car-tyres-suspension_sim.py` in tick `n`.
fn driver(name: &str, n: usize, dt: f32) -> [f32; 4] {
    let t = n as f64 * f64::from(dt);
    let slalom = if (t * 3.0).sin() < 0.0 { -1.0 } else { 1.0 };
    match name {
        "launch" => [1.0, 0.0, 0.0, 0.0],
        "corner" | "corner_ai" | "gravel" => [1.0, 0.0, 0.0, if t > 1.0 { 0.3 } else { 0.0 }],
        "slalom" | "grass" | "half_steps" => [1.0, 0.0, 0.0, slalom],
        "brake" => [0.0, 1.0, 0.0, 0.0],
        "handbrake" => [0.0, 0.0, 1.0, 1.0],
        "prewarm" => [0.0; 4],
        _ => panic!("{name}"),
    }
}

/// Puts the controls where the input handlers and the AI put them.
fn set_controls(w: &mut World, car: CarId, [throttle, brake, handbrake, steer]: [f32; 4]) {
    let m = &mut w.models[car.i()];
    m.input &= !(input::ACCELERATE | input::BRAKE | input::HANDBRAKE);
    for (value, bit) in [
        (throttle, input::ACCELERATE),
        (brake, input::BRAKE),
        (handbrake, input::HANDBRAKE),
    ] {
        if value > 0.0 {
            m.input |= bit;
        }
    }
    (m.accelerate_target, m.brake_target, m.steer) = (throttle, brake, r(steer).s());
    if throttle == 0.0 {
        m.accelerate_ramp = 0.0;
    }
    if brake == 0.0 {
        m.brake_ramp = 0.0;
    }
    if w.cars[car.i()].control == control::AI_ACTIVE {
        (m.ai_throttle, m.ai_brake) = (throttle, brake);
    }
}

/// The results in the order of the recording.
fn results(w: &World, car: CarId) -> Vec<f32> {
    let (body, i) = (w.body(car), car.i());
    let wheels: Vec<&Wheel> = body.points[..4].iter().map(|p| p.wheel.as_deref().unwrap()).collect();
    let triple = |v: Vec3| [v.x, v.y, v.z];
    let s = &body.state;
    let mut out = vec![w.models[i].steer, w.models[i].throttle];
    out.extend(wheels.iter().map(|w| w.rpm));
    out.extend(wheels.iter().map(|w| w.angle_step));
    out.extend(wheels.iter().map(|w| w.angle));
    out.extend(
        [s.position[0], s.velocity[0], s.angular_velocity[0]]
            .map(|v| triple(*v))
            .concat(),
    );
    out.extend(body.points[..4].iter().map(|p| p.position[0].y));
    out.extend(wheels.iter().map(|w| w.spring[0]));
    out.extend([
        w.models[i].steer_angle,
        w.slots[i].speed,
        wheels[2].grip,
        wheels[0].grip,
    ]);
    let skid = w.slots[i].skid;
    out.push(f32::from_bits((0..4).map(|k| (skid[k] as u32) << (8 * k)).sum()));
    out
}

#[test]
fn whole_runs_on_a_plane_have_the_bits_of_the_original() {
    let states = Image::parse(include_bytes!("data/sim-tyres_runs.bin")).unwrap();
    let ground = Arc::new(Geometry::level(4096.0));
    let load = |image: &Image| {
        let mut w = World::load(image).unwrap();
        w.geometry = ground.clone();
        w
    };
    let mut bad = Vec::new();
    for pair in states.chunks(2) {
        let words: Vec<&str> = pair[0].0.split(' ').collect();
        let (name, car) = (words[0], CarId::new(words[2].parse().unwrap()));
        let ticks: usize = words[3].parse().unwrap();
        let mut w = load(&pair[0].1);
        let end = load(&pair[1].1);
        let table: Vec<[f32; COLUMNS]> = Loader::new(&pair[1].1).array(TABLE, ticks).unwrap();
        let first = (0..ticks).find_map(|n| {
            let dt = w.clock.tick_dt;
            set_controls(&mut w, car, driver(name, n, dt));
            core::prologue(&mut w, 0);
            core::step(&mut w, 0);
            drivetrain::model_step(&mut w, 0);
            let got = results(&w, car);
            // columns 14..20 are the force accumulators before the slipstream call
            let want = table[n][..14].iter().chain(&table[n][20..]);
            let d: Vec<String> = (got.iter().zip(want).enumerate())
                .filter(|(_, (a, b))| a.to_bits() != b.to_bits())
                .map(|(c, (a, b))| format!("value {c}: {a} {b}"))
                .collect();
            (!d.is_empty()).then(|| format!("{name}, tick {n}: {}", d.join(", ")))
        });
        if first.is_none() {
            let (a, b) = (w.body(car), end.body(car));
            let mut d = differences(&a.state, &b.state);
            for (p, q) in a.points[..4].iter().zip(&b.points[..4]) {
                d.extend(differences(p.wheel.as_deref().unwrap(), q.wheel.as_deref().unwrap()));
            }
            d.extend(differences(&w.models[car.i()], &end.models[car.i()]));
            d.extend(differences(&w.slots[car.i()], &end.slots[car.i()]));
            bad.extend(d.into_iter().map(|d| format!("{name}, end: {d}")));
        }
        bad.extend(first);
        println!("{name}: {ticks} ticks, speed {}", w.slots[car.i()].speed);
    }
    assert_eq!(states.len(), 20);
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
