//! Rigid bodies against the original's functions, bit for bit. The data comes from `scripts/reference/probes/sim-core_cases.py`.

use fr3_base::mem::{Image, assert_same};
use fr3_sim::core::{self, Contact};
use fr3_sim::world::{BodyId, World};
use std::fmt::Write;

fn states(file: &[u8]) -> Vec<(String, World)> {
    Image::parse(file)
        .unwrap()
        .into_iter()
        .map(|(name, image)| (name, World::load(&image).unwrap()))
        .collect()
}

/// Random attitude, velocity, spin, momentum, forces and wheels; four race states, three substeps. 24 cars and 12 props.
#[test]
fn a_substep_of_one_body() {
    let states = states(include_bytes!("data/sim-core_bodies.bin"));
    let mut cases = 0;
    for pair in states[1..].chunks(2) {
        let [(name, before), (_, after)] = pair else { panic!() };
        let id = BodyId::new(name.split(' ').nth(1).unwrap().parse().unwrap());
        let mut w = before.clone();
        core::latch(&mut w, id);
        core::integrate(&mut w, id);
        println!("{name}");
        assert_same(&w.bodies[id.i()], &after.bodies[id.i()]);
        cases += 1;
    }
    assert_eq!(cases, 36);
}

/// 40 substeps in a row: bodies change their lists, bad numbers take them out of play, and the order of walls and pairs follows.
#[test]
fn list_upkeep_and_the_order_of_contacts() {
    let states = states(include_bytes!("data/sim-core_lists.bin"));
    let orders: Vec<&str> = include_str!("data/sim-core_order.txt").lines().collect();
    let mut dead = 0;
    for (pair, order) in states[1..].chunks(2).zip(orders) {
        let [(name, before), (_, after)] = pair else { panic!() };
        let mut w = before.clone();
        let mut got = String::new();
        for contact in core::contacts(&w) {
            match contact {
                Contact::Walls(a) => write!(got, " {}w", a.i()),
                Contact::Pairs(a, others) => others.iter().try_for_each(|b| write!(got, " {}-{}", a.i(), b.i())),
            }
            .unwrap();
        }
        assert_eq!(got.trim_start(), order, "{name}");
        core::refile(&mut w);
        core::guard(&mut w);
        assert_same(&w.physics, &after.physics);
        for i in 0..12 {
            assert_eq!(w.slots[i].list, after.slots[i].list, "{name}: list of {i}");
            let (a, b) = (w.bodies[i].as_ref().unwrap(), after.bodies[i].as_ref().unwrap());
            assert_eq!(a.active, b.active, "{name}: {i}");
            assert_same(&a.state.position, &b.state.position);
            assert_same(&a.state.velocity, &b.state.velocity);
            assert_same(&a.state.angular_velocity, &b.state.angular_velocity);
        }
        dead = after.physics.dead.len();
    }
    assert!(dead > 14 + 3, "the guard had work: {dead}");
}
