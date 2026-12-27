//! `docs/original/collision-vectors.json`: 24 wall passes, 24 pairs of cars and 8 body-point passes of the original with complete inputs, and
//! 5 places on the ground of JAPBF.

mod track;

use fr3_base::mem::Image;
use fr3_base::{Mat, Vec3, Vec4, vec3};
use fr3_sim::collision;
use fr3_sim::track::ground::{Geometry, Ground, Wall};
use fr3_sim::world::{BodyId, World};
use serde_json::Value;
use std::sync::Arc;

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../../../docs/original/collision-vectors.json")).unwrap()
}

fn number(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}

fn vector(v: &Value) -> Vec3 {
    vec3(number(&v[0]), number(&v[1]), number(&v[2]))
}

/// A race whose cars are overwritten by the vectors.
fn world(dt: &Value) -> World {
    let image = Image::state(include_bytes!("data/japbf_racing.bin"), "start").unwrap();
    let mut w = World::load(&image).unwrap();
    w.clock.substep = number(dt);
    w.clock.inverse_substep = (1.0 / fr3_base::r(number(dt))).s();
    w
}

fn put(w: &mut World, id: usize, v: &Value) {
    let rows = |v: &Value| Mat {
        right: vector(&v[0]),
        up: vector(&v[1]),
        forward: vector(&v[2]),
        pos: Vec3::ZERO,
    };
    w.cars[id].control = v["ctrl"].as_i64().unwrap() as i32;
    let slot = &mut w.slots[id];
    slot.radius = number(&v["radius"]);
    slot.spheres = v["spheres"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| Vec4 {
            x: number(&s[0]),
            y: number(&s[1]),
            z: number(&s[2]),
            w: number(&s[3]),
        })
        .collect();
    slot.spheres_placed = 0;
    slot.wall_hit = v["wall_hit"].as_i64().unwrap() as i32;
    let b = w.bodies[id].as_mut().unwrap();
    b.mass = number(&v["mass"]);
    b.inverse_mass = number(&v["inv_mass"]);
    b.cg = vector(&v["cg_local"]);
    b.cg_world = vector(&v["cg_world"]);
    b.w_world = vector(&v["w_latched"]);
    b.box_min = vector(&v["box_min"]);
    b.box_max = vector(&v["box_max"]);
    for (p, touch) in b.points.iter_mut().zip(v["wheel_touch"].as_array().unwrap()) {
        p.grounded = touch.as_u64().unwrap() as u8;
    }
    let s = &mut b.state;
    s.attitude[0] = rows(&v["rows"]);
    s.inverse_world_inertia[0] = rows(&v["inv_inertia_world"]);
    *s.position[0] = vector(&v["pos"]);
    *s.velocity[0] = vector(&v["vel"]);
    *s.angular_momentum[0] = vector(&v["ang_mom"]);
    *s.force[0] = vector(&v["force"]);
    *s.torque[0] = vector(&v["torque"]);
    *s.angular_velocity[0] = UNTOUCHED;
    if !v["accel"].is_null() {
        *s.acceleration[0] = vector(&v["accel"]);
    }
}

/// Marks an angular velocity that the call does not write. The file has a value of an earlier case there: it does not say what the input was.
const UNTOUCHED: Vec3 = vec3(1e30, 1e30, 1e30);

fn check(w: &World, id: usize, input: &Value, out: &Value, case: &str) {
    let s = &w.bodies[id].as_ref().unwrap().state;
    let spin = *s.angular_velocity[0];
    let written = spin != UNTOUCHED;
    assert!(
        written || input["ang_mom"] == out["ang_mom"],
        "{case}: the spin has to be written"
    );
    for (name, got) in [
        ("pos", *s.position[0]),
        ("vel", *s.velocity[0]),
        ("ang_mom", *s.angular_momentum[0]),
        ("force", *s.force[0]),
        ("torque", *s.torque[0]),
        ("ang_vel", if written { spin } else { vector(&out["ang_vel"]) }),
    ] {
        let want = vector(&out[name]);
        let bits = |v: Vec3| [v.x, v.y, v.z].map(f32::to_bits);
        assert_eq!(bits(got), bits(want), "{case} {name}: {got:?} {want:?}");
    }
}

#[test]
fn walls() {
    let v = vectors();
    for (i, case) in v["wall"].as_array().unwrap().iter().enumerate() {
        let mut w = world(&v["dt"]);
        put(&mut w, 0, &case["body"]);
        let walls: Vec<Wall> = case["segments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| Wall {
                x: number(&s[0]),
                z: number(&s[1]),
                dx: number(&s[2]),
                dz: number(&s[3]),
                length: number(&s[4]),
                ..Wall::default()
            })
            .collect();
        w.geometry = Arc::new(Geometry::level(10_000.0).with_walls(&walls));
        collision::walls(&mut w, BodyId::new(0));
        check(&w, 0, &case["body"], &case["out"], &format!("wall {i}"));
        assert_eq!(
            i64::from(w.slots[0].wall_hit),
            case["out"]["wall_hit"].as_i64().unwrap()
        );
    }
}

#[test]
fn pairs() {
    let v = vectors();
    for (i, case) in v["pair"].as_array().unwrap().iter().enumerate() {
        let mut w = world(&v["dt"]);
        put(&mut w, 0, &case["a"]);
        put(&mut w, 1, &case["b"]);
        collision::pairs(&mut w, BodyId::new(0), &[BodyId::new(1)]);
        check(&w, 0, &case["a"], &case["out_a"], &format!("pair {i} a"));
        check(&w, 1, &case["b"], &case["out_b"], &format!("pair {i} b"));
    }
}

#[test]
fn body_points() {
    let v = vectors();
    for (i, case) in v["points"].as_array().unwrap().iter().enumerate() {
        let mut w = world(&v["dt"]);
        put(&mut w, 0, &case["body"]);
        let points = &mut w.bodies[0].as_mut().unwrap().points[4..];
        for (p, want) in points.iter_mut().zip(case["points"].as_array().unwrap()) {
            p.in_use = 1;
            p.world = vector(&want["offset"]);
            p.ground = vector(&want["ground"]);
            p.normal = vector(&want["normal"]);
            p.friction = number(&want["mu"]);
        }
        collision::ground_response(&mut w, BodyId::new(0));
        check(&w, 0, &case["body"], &case["out"], &format!("points {i}"));
    }
}

#[test]
fn ground() {
    let geometry = track::geometry("JAPBF", 0);
    for case in vectors()["ground"].as_array().unwrap() {
        let got = geometry.query(number(&case["x"]), number(&case["z"]), &Ground::default());
        assert!(got.triangle.is_some());
        assert_eq!(got.height.to_bits(), number(&case["y"]).to_bits(), "{case}");
        assert_eq!(got.normal, vector(&case["normal"]), "{case}");
    }
}
