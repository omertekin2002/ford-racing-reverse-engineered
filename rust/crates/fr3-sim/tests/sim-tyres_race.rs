//! Whole races of the **running** original, recorded tick by tick (`scripts/reference/probes/sim-tyres_live.py`): from the
//! world at GO, with the same controls, the port must put every car where the game had it. Everything that moves a car
//! takes part: ground, tyres, suspension, drivetrain, contacts, track line, AI and its catch-up.
//!
//! `SIM_TYRES_RACES` names other recordings, separated by commas.

use fr3_api::input::Rumble;
use fr3_base::mem::{Image, Loader, differences};
use fr3_sim::world::car::{CarTick, control};
use fr3_sim::world::{CarId, World};
use fr3_sim::{ai, collision, core, drivetrain, faders, modes, track as road, tyres};

mod track;

const TABLE: u32 = 0x7fe0_0000;
/// Control words of a player in a row, and words of a car.
const CONTROLS: usize = 7;
const CAR: usize = 23;
/// Words of the vibrations of a player: effects under the two front wheels, their scales.
const VIBRATION: usize = 4;

/// The car update (0x4dfe50) without its particles, which move nothing.
fn update_cars(w: &mut World) {
    use road::progress as p;
    for car in w.car_updates.clone() {
        if !p::begin(w, car) {
            continue;
        }
        if w.cars[car.i()].tick != CarTick::None {
            modes::rules(w.flow.race.mode).car_tick(w, car);
        }
        p::boost_flame(w, car);
        if matches!(w.cars[car.i()].control, control::AI_ACTIVE | control::AI_INACTIVE) {
            ai::car_limits(w, car);
            p::burn_ai_boost(w, car);
        }
        p::move_along(w, car);
        drivetrain::exhaust_sounds(w, car);
    }
}

/// The parts of a tick (0x49a6a0) that act on cars.
fn tick(w: &mut World) {
    for k in 0..w.frame_rates[w.clock.rate_index as usize].passes {
        core::prologue(w, k);
        core::step(w, k);
        drivetrain::model_step(w, k);
        update_cars(w);
        ai::update_drivers(w);
    }
    w.clock.game_time = (fr3_base::r(w.clock.game_time) + w.clock.tick_dt).s();
    modes::update(w);
    collision::props::update(w);
    faders::update(w);
    road::positions::update(w);
    ai::catch_up(w);
}

fn set_controls(w: &mut World, car: usize, words: &[u32]) {
    let m = &mut w.models[car];
    m.input = words[0];
    let rest = [
        &mut m.accelerate_target,
        &mut m.brake_target,
        &mut m.accelerate_ramp,
        &mut m.brake_ramp,
        &mut m.steer,
    ];
    for (to, x) in rest.into_iter().zip(&words[1..]) {
        *to = f32::from_bits(*x);
    }
}

fn row(w: &World, i: usize) -> Vec<u32> {
    let body = w.body(CarId::new(i));
    let s = &body.state;
    let wheel = |k: usize| body.points[k].wheel.as_ref().unwrap();
    let mut out: Vec<f32> = Vec::new();
    for v in [s.position[0], s.velocity[0], s.angular_velocity[0]] {
        out.extend([v.x, v.y, v.z]);
    }
    out.extend((0..4).map(|k| body.points[k].position[0].y));
    out.extend((0..4).map(|k| wheel(k).rpm));
    out.extend([w.models[i].steer_angle, w.models[i].rpm, wheel(2).grip, wheel(0).grip]);
    let skid = w.slots[i].skid;
    out.push(f32::from_bits((0..4).map(|k| (skid[k] as u32) << (8 * k)).sum()));
    out.push(w.cars[i].progress);
    out.iter().map(|x| x.to_bits()).collect()
}

/// Scales of the vibrations of both players, by effect.
type Scales = [[f32; 256]; 2];

/// Hands the events of a pass to the players' vibrations.
fn play(w: &mut World, scales: &mut Scales) {
    for event in w.output.rumble.drain(..) {
        match event {
            Rumble::Start { player, id, .. } => scales[usize::from(player)][usize::from(id)] = 1.0,
            Rumble::Scale { player, id, scale } => scales[usize::from(player)][usize::from(id)] = scale,
            Rumble::Stop { .. } => {}
        }
    }
}

/// Effects under the front wheels of a car and their scales, 0 when none runs.
fn vibration(w: &World, car: usize, scales: &[f32; 256]) -> [u32; VIBRATION] {
    let ids = w.models[car].surface_rumble;
    let scale = |id: u8| if id == 0 { 0 } else { scales[usize::from(id)].to_bits() };
    [ids[0].into(), ids[1].into(), scale(ids[0]), scale(ids[1])]
}

/// Runs a recording; the differences of the first tick that has any.
fn run(name: &str, file: &[u8]) -> Vec<String> {
    let states = Image::parse(file).unwrap();
    let place = states[0].0.split(' ').next().unwrap();
    let mut w = World::load(&states[0].1).unwrap();
    let geometry = track::geometry(place, w.flow.default_surface);
    track::attach(&mut w, &geometry);
    let m = Loader::new(&states[1].1);
    let [ticks, humans, cars]: [u32; 3] = m.get(TABLE).unwrap();
    let (humans, cars) = (humans as usize, cars as usize);
    let players: Vec<u32> = m.array(TABLE + 12, humans).unwrap();
    let width = CONTROLS * humans + CAR * cars + VIBRATION * humans;
    let at = TABLE + 12 + 4 * humans as u32;
    let running: Vec<[u32; VIBRATION]> = m.array(at, humans).unwrap();
    let at = at + 4 * (VIBRATION * humans) as u32;
    let table: Vec<u32> = m.array(at, width * ticks as usize).unwrap();
    let (mut scales, mut felt) = ([[0.0; 256]; 2], 0);
    for (&car, [first, second, ..]) in players.iter().zip(&running) {
        w.models[car as usize].surface_rumble = [*first as u8, *second as u8];
    }
    for (n, want) in table.chunks(width).enumerate() {
        let (controls, want) = want.split_at(CONTROLS * humans);
        let (want, vibrations) = want.split_at(CAR * cars);
        for (&car, words) in players.iter().zip(controls.chunks(CONTROLS)) {
            set_controls(&mut w, car as usize, words);
        }
        tick(&mut w);
        let mut bad = Vec::new();
        for (i, want) in want.chunks(CAR).enumerate() {
            let got = row(&w, i);
            for (k, (a, b)) in got.iter().zip(want).enumerate().filter(|(_, (a, b))| a != b) {
                let (a, b) = (f32::from_bits(*a), f32::from_bits(*b));
                bad.push(format!("{name}, tick {n}, car {i}, word {k}: {a} {b}"));
            }
        }
        // once per pass of the main loop, before the next tick
        tyres::surface_rumble(&mut w);
        play(&mut w, &mut scales);
        for (p, want) in vibrations.chunks(VIBRATION).enumerate() {
            let got = vibration(&w, players[p] as usize, &scales[p]);
            felt += usize::from(want[0] != 0) + usize::from(want[1] != 0);
            if got != want {
                bad.push(format!("{name}, tick {n}, player {p}: vibration {got:x?} {want:x?}"));
            }
        }
        if !bad.is_empty() {
            return bad;
        }
    }
    let mut end = World::load(&states[1].1).unwrap();
    // the lower half is the number that the texture file got when it was loaded, another one in every race of a session
    for (a, b) in w.bodies.iter().flatten().zip(end.bodies.iter_mut().flatten()) {
        for (p, q) in a.points.iter().zip(&mut b.points) {
            q.texture = q.texture & !0xffff | p.texture & 0xffff;
        }
    }
    println!("{name}: {ticks} ticks of {cars} cars, {felt} ticks of a wheel with vibration");
    let mut bad = differences(&w.bodies, &end.bodies);
    bad.extend(differences(&w.models, &end.models));
    bad.extend(differences(&w.slots, &end.slots));
    bad.extend(differences(&w.cars, &end.cars));
    // the particles of the wheels are left out here
    bad.retain(|d| !d.contains("wheel_effects"));
    bad.into_iter().map(|d| format!("{name}, end: {d}")).collect()
}

/// Snow, a two-substep tick in the jungle, a steering wheel on grass and tarmac, sand.
#[test]
fn whole_races_have_the_bits_of_the_running_original() {
    let own: [(&str, &[u8]); 4] = [
        ("snow", include_bytes!("data/sim-tyres_race_snow.bin")),
        ("jungle", include_bytes!("data/sim-tyres_race_jungle.bin")),
        ("wheel", include_bytes!("data/sim-tyres_race_wheel.bin")),
        ("sand", include_bytes!("data/sim-tyres_race_sand.bin")),
    ];
    let mut bad = Vec::new();
    match std::env::var("SIM_TYRES_RACES") {
        Ok(list) => {
            for path in list.split(',') {
                bad.extend(run(path, &std::fs::read(path).unwrap()).into_iter().take(40));
            }
        }
        Err(_) => {
            for (name, file) in own {
                bad.extend(run(name, file).into_iter().take(40));
            }
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
