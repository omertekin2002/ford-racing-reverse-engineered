//! Whole runs of one car on a plane, tick after tick, against the original's own substep
//! (`scripts/reference/probes/sim-tyres_vectors.py runs`, `car-tyres-suspension.md` 16): latches, ground, wheels, tyres,
//! integration, and the tyre side of the car model. Nothing is put right between the ticks but what belongs to the
//! drivetrain: pedals, wheel speeds and the drag of the ground come from the recording.

use fr3_base::mem::{Image, Loader, differences};
use fr3_base::{Vec3, r, vec3};
use fr3_sim::track::ground::Geometry;
use fr3_sim::world::car::control;
use fr3_sim::world::{CarId, Wheel, World};
use fr3_sim::{core, tyres};
use std::sync::Arc;

const TABLE: u32 = 0x7fe0_0000;
const COLUMNS: usize = 42;

/// What 0x512ad0 publishes for the next substep: the speed in the floor plane of the car.
fn publish_speed(w: &mut World, car: CarId) {
    let state = &w.body(car).state;
    let (v, up) = (*state.velocity[0], state.attitude[0].up);
    let k = v.dot(up).s();
    let speed = v.plus_scaled(up, r(-k)).length().s();
    w.slots[car.i()].speed = speed;
    w.cars[car.i()].speed = speed;
}

/// The model step of 0x50c910 for k = 0 without the drivetrain.
fn model_step(w: &mut World, car: CarId, row: &[f32; COLUMNS]) {
    let i = car.i();
    w.models[i].steer = row[0];
    w.models[i].throttle = row[1];
    tyres::slide_flags(w, car);
    if w.cars[i].control == control::PLAYER_ACTIVE {
        tyres::grip_factors(w, car);
    }
    tyres::camber(w, car);
    tyres::anti_roll(w, car);
    tyres::steer(w, car);
    tyres::wheel_offsets(w, car);
    let body = w.body_mut(car);
    for (n, p) in body.points.iter_mut().take(4).enumerate() {
        let wheel = p.wheel.as_mut().unwrap();
        (wheel.rpm, wheel.angle_step, wheel.angle) = (row[2 + n], row[6 + n], row[10 + n]);
    }
    body.state.force[0].0 = vec3(row[14], row[15], row[16]);
    body.state.torque[0].0 = vec3(row[17], row[18], row[19]);
    tyres::skid_state(w, car);
    tyres::slipstream_and_aero(w, car);
    publish_speed(w, car);
}

/// The results in the order of the recording.
fn results(w: &World, car: CarId) -> Vec<f32> {
    let (body, i) = (w.body(car), car.i());
    let wheels: Vec<&Wheel> = body.points[..4].iter().map(|p| p.wheel.as_deref().unwrap()).collect();
    let triple = |v: Vec3| [v.x, v.y, v.z];
    let s = &body.state;
    let mut out = Vec::new();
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
            core::prologue(&mut w, 0);
            core::step(&mut w, 0);
            model_step(&mut w, car, &table[n]);
            let got = results(&w, car);
            let d: Vec<String> = (got.iter().zip(&table[n][20..]).enumerate())
                .filter(|(_, (a, b))| a.to_bits() != b.to_bits())
                .map(|(c, (a, b))| format!("column {}: {a} {b}", c + 20))
                .collect();
            (!d.is_empty()).then(|| format!("{name}, tick {n}: {}", d.join(", ")))
        });
        if first.is_none() {
            let (a, b) = (w.body(car), end.body(car));
            let mut d = differences(&a.state, &b.state);
            for (p, q) in a.points[..4].iter().zip(&b.points[..4]) {
                d.extend(differences(p.wheel.as_deref().unwrap(), q.wheel.as_deref().unwrap()));
            }
            bad.extend(d.into_iter().map(|d| format!("{name}, end: {d}")));
        }
        bad.extend(first);
        println!("{name}: {ticks} ticks, speed {}", w.slots[car.i()].speed);
    }
    assert_eq!(states.len(), 20);
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
