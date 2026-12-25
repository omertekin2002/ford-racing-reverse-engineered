//! `docs/original/physics-core-vectors.json`: mass, latches and one whole substep of a car, as the original computed them. And the numbers of the
//! frame table.

use fr3_base::mem::Image;
use fr3_base::{Vec3, vec3};
use fr3_sim::core;
use fr3_sim::tick::rate_index;
use fr3_sim::world::records::{MassElement, TyreId};
use fr3_sim::world::{BodyId, World};
use serde_json::Value;

fn num(v: &Value) -> f32 {
    f32::from_bits(u32::from_str_radix(v.as_str().unwrap(), 16).unwrap())
}

fn vector(v: &Value) -> Vec3 {
    vec3(num(&v[0]), num(&v[1]), num(&v[2]))
}

/// Compares groups of numbers bit by bit; the two zeros count as equal.
#[derive(Default)]
struct Check {
    groups: usize,
    bad: Vec<String>,
}

impl Check {
    fn number(&mut self, what: &str, got: f32, want: &Value) {
        self.groups += 1;
        let want = num(want);
        if got.to_bits() != want.to_bits() && !(got == 0.0 && want == 0.0) {
            self.bad.push(format!("{what}: {got} {want}"));
        }
    }
    fn vector(&mut self, what: &str, got: Vec3, want: &Value) {
        for (i, v) in [got.x, got.y, got.z].into_iter().enumerate() {
            self.number(&format!("{what}[{i}]"), v, &want[i]);
        }
    }
}

fn race() -> World {
    let file = include_bytes!("data/japbf_racing.bin");
    World::load(&Image::state(file, "start").unwrap()).unwrap()
}

#[test]
fn whole_steps_of_a_car() {
    let cases: Value =
        serde_json::from_str(include_str!("../../../../docs/original/physics-core-vectors.json")).unwrap();
    let mut check = Check::default();
    let id = BodyId::new(0);
    for case in cases.as_array().unwrap() {
        let mut w = race();
        w.flow.race_state = case["state"].as_i64().unwrap() as i32;
        w.clock.attract_demo = 0;
        w.clock.set_substep(num(&case["dt"]));
        let slot = &mut w.slots[0];
        slot.masses = case["mass_list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| MassElement {
                kind: e[0].as_i64().unwrap() as i32,
                position: vector(&e[1]),
                mass: num(&e[2]),
            })
            .collect();
        w.db.bodies[slot.body_record.unwrap().i()].mass_factor = num(&case["body_mass_scale"]);
        w.db.materials[slot.material.unwrap().i()].mass_scaling_factor = num(&case["material_factor"]);
        let setup = &mut w.db.setups[slot.setup.unwrap().i()];
        setup.ballast_position = vector(&case["setup_mass"][0]);
        setup.ballast_mass = num(&case["setup_mass"][1]);

        let body = w.bodies[0].as_mut().unwrap();
        let s = &mut body.state;
        let m = &mut s.attitude[0];
        (m.right, m.up, m.forward) = (
            vector(&case["matrix"][0]),
            vector(&case["matrix"][1]),
            vector(&case["matrix"][2]),
        );
        *s.position[0] = vector(&case["position"]);
        *s.velocity[0] = vector(&case["velocity"]);
        *s.angular_momentum[0] = vector(&case["ang_momentum"]);
        *s.force[0] = vector(&case["force"]);
        *s.torque[0] = vector(&case["torque"]);
        body.linear_damping = num(&case["linear_damping"]);
        body.angular_damping = vector(&case["angular_damping"]);
        for (i, v) in case["wheels"].as_array().unwrap().iter().enumerate() {
            let p = &mut body.points[i];
            *p.position[0] = vector(&v["local"]);
            p.normal = vector(&v["normal"]);
            p.grounded = v["grounded"].as_u64().unwrap() as u8;
            let wheel = p.wheel.as_mut().unwrap();
            wheel.anchor = vector(&v["anchor"]);
            wheel.velocity[0] = num(&v["v"]);
            wheel.deflection[0] = num(&v["x"]);
            wheel.spring[0] = num(&v["spring"]);
            wheel.damper[0] = num(&v["damper"]);
            let a = i / 2;
            setup.spring_moe[a] = num(&v["K"]);
            setup.damping[a] = num(&v["D"]);
            setup.natural_length[a] = num(&v["L0"]);
            setup.inverse_natural_length[a] = num(&v["inv_L0"]);
            setup.min_extension[a] = num(&v["min_ext"]);
            setup.max_extension[a] = num(&v["max_ext"]);
            let mut tyre = w.db.tyres[slot.tyres[i].unwrap().i()].clone();
            tyre.radius = num(&v["radius"]);
            tyre.mass = num(&v["tyre_mass"]);
            tyre.inverse_mass = num(&v["tyre_inv_mass"]);
            slot.tyres[i] = Some(TyreId::new(w.db.tyres.len()));
            w.db.tyres.push(tyre);
        }

        core::mass_properties(&mut w, id);
        let (body, want) = (w.bodies[0].as_ref().unwrap(), &case["out_mass"]);
        check.number("mass", body.mass, &want["mass"]);
        check.number("inverse mass", body.inverse_mass, &want["inv_mass"]);
        check.vector("cg", body.cg, &want["cg"]);
        for i in 0..3 {
            check.vector("inertia", body.state.inertia.row(i), &want["inertia"][i]);
            check.vector("inverse", body.state.inverse_inertia.row(i), &want["inv_inertia"][i]);
        }

        core::latch(&mut w, id);
        let (body, want) = (w.bodies[0].as_ref().unwrap(), &case["out_prologue"]);
        check.vector("cg_world", body.cg_world, &want["cg_world"]);
        check.number("heading", body.heading, &want["heading"]);
        check.vector("w_world", body.w_world, &case["w_latched"]);
        check.vector("w before", *body.state.angular_velocity[0], &want["w"]);

        core::integrate(&mut w, id);
        let (body, want) = (w.bodies[0].as_ref().unwrap(), &case["out"]);
        let s = &body.state;
        check.vector("position", *s.position[0], &want["position"]);
        check.vector("velocity", *s.velocity[0], &want["velocity"]);
        check.vector("momentum", *s.angular_momentum[0], &want["ang_momentum"]);
        check.vector("w", *s.angular_velocity[0], &want["w"]);
        for i in 0..3 {
            check.vector("attitude", s.attitude[0].row(i), &want["matrix"][i]);
            let world = s.inverse_world_inertia[0].row(i);
            check.vector("world inertia", world, &want["inv_world_inertia"][i]);
        }
        for (p, want) in body.points.iter().zip(want["wheels"].as_array().unwrap()) {
            let wheel = p.wheel.as_ref().unwrap();
            check.number("y", p.position[0].y, &want["y"]);
            check.number("v", wheel.velocity[0], &want["v"]);
            for (stage, want) in want["x"].as_array().unwrap().iter().enumerate() {
                check.number("deflection", wheel.deflection[stage], want);
            }
            check.number("spring", wheel.spring[0], &want["spring0"]);
            check.number("damper", wheel.damper[0], &want["damper0"]);
        }
    }
    assert!(check.bad.is_empty(), "{:#?}", check.bad);
    assert_eq!(check.groups, 12 * 95);
}

/// 0x4f8f90, with what the original answers (`race-flow.md` 5.3).
#[test]
fn the_row_of_the_frame_table() {
    let w = race();
    let refresh = [0, -1, 59, 60, 75, 85, 100, 120, 144, 165, 240];
    let mut rows = 0;
    for line in include_str!("data/sim-core_rates.txt").lines() {
        let mut fields = line.split_whitespace();
        let dt = f32::from_bits(u32::from_str_radix(fields.next().unwrap(), 16).unwrap());
        let got: Vec<usize> = refresh.iter().map(|&r| rate_index(&w, dt, r)).collect();
        let want: Vec<usize> = fields.map(|f| f.parse().unwrap()).collect();
        assert_eq!(got, want, "dt {dt}");
        rows += 1;
    }
    assert!(rows > 200);
}
