//! The world loader against images of the original (`scripts/reference/world_dump.py`).

use fr3_base::mem::{Image, differences};
use fr3_sim::World;
use fr3_sim::world::{CarId, car::control, modes::mode};

fn world(file: &[u8], state: &str) -> World {
    World::load(&Image::state(file, state).unwrap()).unwrap()
}

macro_rules! image {
    ($name:literal) => {
        include_bytes!(concat!("data/", $name, ".bin"))
    };
}

#[test]
fn a_race_is_read_with_every_link() {
    let file = image!("japbf_racing");
    let w = world(file, "start");
    assert_eq!(
        (w.mode(), w.cars.len(), w.flow.race.track.as_str()),
        (mode::RACING, 6, "JAPBF")
    );
    assert_eq!(w.line.n, 327);
    assert_eq!(w.line.points.len(), 327);
    assert_eq!(w.line.length.to_bits(), 4407.4043f32.to_bits());
    assert_eq!(w.cars[0].control, control::PLAYER_ACTIVE);
    for i in w.car_ids() {
        let car = &w.cars[i.i()];
        assert_eq!(car.body.unwrap().i(), i.i());
        assert_eq!(w.drivers[i.i()].grid_index as usize, i.i());
        assert_eq!(w.slots[i.i()].body.unwrap().i(), i.i());
        let body = w.body(i);
        assert_eq!((body.kind, body.points.len()), (5, 14));
        assert!(
            body.points
                .iter()
                .enumerate()
                .all(|(k, p)| p.wheel.is_some() == (k < 4))
        );
        // the published pose is the body's
        assert_eq!(car.matrix.pos, body.state.position[0].0);
    }
    let cobra = &w.db.cars[w.cars[0].record.unwrap().i()];
    assert_eq!(cobra.name, "COBRA");
    let setup = &w.db.setups[cobra.setup.unwrap().i()];
    assert_eq!((setup.name.as_str(), setup.gear_rows), ("COBRA", 8));
    assert_eq!(w.db.engines[cobra.engine.unwrap().i()].peak_rpm, 5500.0);
    let tyre = w.slots[0].tyres[0].unwrap();
    assert!(w.db.tyres[tyre.i()].parent.is_some());
    // masses in memory order, METAL factor 1.75
    let mass: f32 = w.body(CarId::new(0)).mass;
    assert_eq!(mass.to_bits(), 3089.4973f32.to_bits());
    assert_eq!(w.db.surfaces[18].friction, fr3_base::text::parse_f32(b"0.95")); // TARMAC_JAPAN
    assert_eq!(w.triggers.len(), 1);
    assert_eq!((w.triggers[0].kind, w.triggers[0].u), (4, 1.0));
    assert_eq!(w.cameras.len(), 88);
    let active = &w.cameras[w.directors[0].active.unwrap().i()];
    assert_eq!((active.group, active.fov), (3, 70.0));
    assert_eq!(w.effects.particles.pool.len(), 1500);
    let live: usize = w.effects.particles.groups.iter().map(|g| g.particles.len()).sum();
    assert_eq!(live + w.effects.particles.free.len(), 1500);
}

#[test]
fn a_tick_moves_what_it_should() {
    let file = image!("japbf_racing");
    let (a, b) = (world(file, "start"), world(file, "1"));
    assert!(differences(&a, &a).is_empty());
    let d = differences(&a, &b);
    let has = |p: &str| d.iter().any(|l| l.starts_with(p));
    assert!(has("clock.game_time:"));
    assert!(has("models[0].rpm:"));
    assert!(has("bodies[0].state.position[0][1]:"));
    assert!(!has("session"), "{d:?}");
}

#[test]
fn the_state_of_every_kind_of_mode_is_read() {
    let w = world(image!("jap_skills"), "start");
    assert_eq!(
        (w.mode(), w.props.len(), w.triggers.len()),
        (mode::DRIVING_SKILLS, 90, 46)
    );
    let cones = w.triggers[0].cones.map(|c| w.props[c.unwrap().i()].lateral);
    assert_eq!(cones.map(|x| x < w.triggers[0].offset), [true, false]);
    assert_eq!(w.modes.skills.gates, 45);
    assert!(w.segments.iter().map(|s| s.props.len()).sum::<usize>() == 90);

    let w = world(image!("jap_seconds_out"), "start");
    assert_eq!(
        (w.mode(), w.bonuses.len(), w.modes.seconds.needed),
        (mode::SECONDS_OUT, 139, 46)
    );

    let w = world(image!("florb_boost"), "start");
    assert_eq!((w.mode(), w.props.len(), w.cars[0].boosts), (mode::RACING_BOOST, 64, 2));
    assert!(w.props.iter().all(|p| p.linked && p.drawn));

    let w = world(image!("jap_relay"), "start");
    assert_eq!(w.modes.relay.runner.map(|c| c.is_some()), [true, true]);
    let w = world(image!("oval_drafting"), "start");
    assert!(w.modes.drafting.target.is_some() && w.cars.iter().any(|c| c.hidden));
    let w = world(image!("jap_timeattack"), "start");
    assert_eq!((w.ghosts.len(), w.modes.time_attack.target), (1, 96.0));

    let w = world(image!("alas_elimination"), "start");
    assert_eq!((w.modes.elimination.laps, w.modes.elimination.cars), (3, 6));
    let w = world(image!("jap_raceline"), "start");
    assert_eq!(w.modes.raceline.player.unwrap().i(), 0);
    let w = world(image!("oval_overtake"), "start");
    assert_eq!((w.modes.overtake.needed, w.modes.overtake.start_spacing), (20, 25.0));
    let w = world(image!("oval_duel"), "start");
    assert_eq!(
        (w.modes.duel.stage, w.modes.duel.ids[..5].to_vec()),
        (1, vec![1, 2, 3, 4, 5])
    );
}
