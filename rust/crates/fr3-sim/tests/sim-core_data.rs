//! The vehicle databases read from the game's files against the running game's memory, and what is made from them. The data comes from
//! `scripts/reference/probes/sim-core_cases.py`.

use fr3_base::mem::{Field, Image, Kind, Loader, Original, assert_same, differences};
use fr3_sim::core::{self, Shape};
use fr3_sim::data::{CarModel, records};
use fr3_sim::world::body::node_addresses;
use fr3_sim::world::records::*;
use fr3_sim::world::{BodyId, CarId, Prop, PropId, World};

/// A file of the game by its path in capital letters.
fn file(path: &str) -> Option<Vec<u8>> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game/");
    std::fs::read(format!("{root}{path}")).ok()
}

fn database() -> Records {
    records(&file).unwrap()
}

/// Registers the records of a list in the order of the file and gives their addresses.
fn list<K: Kind>(m: &mut Loader, root: u32, newest_first: bool) -> Vec<u32> {
    let mut found = node_addresses(m, m.ptr(root).unwrap()).unwrap();
    if newest_first {
        found.reverse();
    }
    for (i, &a) in found.iter().enumerate() {
        m.register::<K>(a, fr3_base::mem::Id::new(i));
    }
    found
}

fn check<T: Original>(m: &Loader, addresses: &[u32], got: &[T], count: usize, name: impl Fn(&T) -> &str) {
    assert_eq!((addresses.len(), got.len()), (count, count));
    let want: Vec<T> = addresses.iter().map(|&a| m.get(a).unwrap()).collect();
    let mut bad = Vec::new();
    for (a, b) in got.iter().zip(&want) {
        for d in differences(a, b) {
            bad.push(format!("{}: {d}", name(b)));
        }
    }
    assert!(
        bad.is_empty(),
        "{} differences\n{}",
        bad.len(),
        bad[..bad.len().min(40)].join("\n")
    );
}

/// Every field of every record of the nine databases and of the surfaces.
#[test]
fn the_databases_are_those_of_the_running_game() {
    let image = Image::state(include_bytes!("data/sim-core_db.bin"), "db").unwrap();
    let m = &mut Loader::new(&image);
    let bodies = list::<BodyKind>(m, 0x59_4c78, true);
    let brakes = list::<BrakeKind>(m, 0x59_4c8c, true);
    let controls = list::<ControlKind>(m, 0x59_4cbc, true);
    let engines = list::<EngineKind>(m, 0x59_4ce0, true);
    let gearboxes = list::<GearboxKind>(m, 0x59_4d3c, true);
    let materials = list::<MaterialKind>(m, 0x59_4d40, true);
    let tyres = list::<TyreKind>(m, 0x59_4d44, true);
    let setups = list::<SetupKind>(m, 0x59_5114, true);
    let cars = list::<CarKind>(m, 0x59_4c90, false);

    let mut db = database();
    // the models of the six cars of this race are loaded: they give the sizes of their bodies
    let race = Image::state(include_bytes!("data/sim-core_create.bin"), "after").unwrap();
    let race = World::load(&race).unwrap();
    for (car, body) in race.cars.iter().zip(&race.bodies) {
        let name = &race.db.cars[car.record.unwrap().i()].name;
        let record = db.cars.iter().find(|c| c.name == *name).unwrap().body.unwrap();
        let body = body.as_ref().unwrap();
        let model = CarModel {
            box_min: body.box_min,
            box_max: body.box_max,
            ..CarModel::default()
        };
        model.measure(&mut db.bodies[record.i()]);
    }
    check(m, &brakes, &db.brakes, 55, |r| &r.name);
    check(m, &controls, &db.controls, 5, |r| &r.name);
    check(m, &engines, &db.engines, 156, |r| &r.name);
    check(m, &gearboxes, &db.gearboxes, 56, |r| &r.name);
    check(m, &materials, &db.materials, 5, |r| &r.name);
    check(m, &tyres, &db.tyres, 212, |r| &r.name);
    check(m, &setups, &db.setups, 140, |r| &r.name);
    check(m, &bodies, &db.bodies, 177, |r| &r.name);
    check(m, &cars, &db.cars, 148, |r| &r.name);
    assert_same(&db.surfaces, &m.array(0x8f_9574, 45).unwrap());
}

/// 0x500b60 with the body and the setup of each of the 148 cars.
#[test]
fn mass_and_inertia_of_every_car() {
    let want: Vec<u32> = include_bytes!("data/sim-core_mass.bin")
        .chunks(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let image = Image::state(include_bytes!("data/japbf_racing.bin"), "start").unwrap();
    let mut w = World::load(&image).unwrap();
    w.db = database();
    let id = BodyId::new(0);
    let metal =
        w.db.materials
            .iter()
            .position(|m| m.name == "METAL")
            .map(MaterialId::new);
    assert_eq!(want.len(), 23 * w.db.cars.len());
    for (car, want) in w.db.cars.clone().iter().zip(want.chunks(23)) {
        let slot = &mut w.slots[0];
        slot.setup = car.setup;
        slot.body_record = car.body;
        slot.material = metal;
        slot.masses = w.db.masses(car.body.unwrap()).to_vec();
        core::mass_properties(&mut w, id);
        let body = w.body(CarId::new(0));
        let mut got = vec![body.mass, body.inverse_mass];
        let s = &body.state;
        let (i, v) = (&s.inertia, &s.inverse_inertia);
        for r in [body.cg, i.right, i.up, i.forward, v.right, v.up, v.forward] {
            got.extend([r.x, r.y, r.z]);
        }
        let got: Vec<u32> = got.into_iter().map(f32::to_bits).collect();
        assert_eq!(got, want, "{}", car.name);
    }
}

/// 0x4fd860 and 0x4f9fe0: the slots and bodies of six cars, made in a place without ground.
#[test]
fn a_car_gets_its_slot_and_body() {
    let file = include_bytes!("data/sim-core_create.bin");
    let load = |state| World::load(&Image::state(file, state).unwrap()).unwrap();
    let (mut w, want) = (load("before"), load("after"));
    for i in 0..6 {
        let car = CarId::new(i);
        let want_body = want.body(car);
        let hub = |wheel: usize| want_body.points[wheel].wheel.as_ref().unwrap().anchor;
        let model = CarModel {
            box_min: want_body.box_min,
            box_max: want_body.box_max,
            hubs: [0, 1, 2, 3].map(hub),
            radius: want.slots[i].radius,
            ..CarModel::default()
        };
        core::init_slot(&mut w, car, 0, want.slots[i].model_id);
        core::create_body(&mut w, BodyId::new(i), Some(&model));
    }
    assert_same(&w.slots, &want.slots);
    assert_same(&w.bodies, &want.bodies);
    assert_same(&w.physics, &want.physics);
    assert_same(&w.cars, &want.cars);
}

/// 0x4fb3d0 for a prop: pose, scale, box, mass and points are new, velocity, momentum and forces stay as the last prop left them.
#[test]
fn a_body_of_the_pool_is_used_again() {
    let states = Image::parse(include_bytes!("data/sim-core_reuse.bin")).unwrap();
    let mut cases = 0;
    for pair in states[1..].chunks(2) {
        let [(name, before), (_, after)] = pair else { panic!() };
        let mut fields = name.split(' ').skip(1);
        let id = BodyId::new(fields.next().unwrap().parse().unwrap());
        let (mut w, want) = (World::load(before).unwrap(), World::load(after).unwrap());
        let mut prop: Prop = Prop::zero();
        let m = Loader::new(before);
        const DATA: u32 = 0xe000_0020;
        prop.matrix = m.get(DATA + 0x14).unwrap();
        prop.matrix.pos = m.get(DATA + 0x44).unwrap();
        prop.node = m.get(DATA + 0x12).unwrap();
        prop.progress = m.get(DATA + 0x64).unwrap();
        prop.u = m.get(DATA + 0x68).unwrap();
        prop.scale = m.get(DATA + 0xbc).unwrap();
        prop.record = w.slots[id.i()].body_record;
        w.props.push(prop);
        let want_body = want.bodies[id.i()].as_ref().unwrap();
        let shape = Shape {
            prop: Some(PropId::new(0)),
            bounds: [want_body.box_min, want_body.box_max],
        };
        core::init_body(&mut w, id, shape, 2);
        assert_eq!(w.props[0].body, Some(id));
        w.bodies[id.i()].as_mut().unwrap().prop = None;
        println!("{name}");
        assert_same(&w.bodies, &want.bodies);
        assert_same(&w.slots, &want.slots);
        cases += 1;
    }
    assert_eq!(cases, 8);
}
