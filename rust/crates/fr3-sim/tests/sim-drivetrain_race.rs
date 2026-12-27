//! Races of the **running** original that use the whole drivetrain, tick by tick (`scripts/reference/probes/sim-drivetrain_live.py`): starts judged after a
//! countdown with the engine at a chosen speed, manual gears, boost, handbrake, reverse, rev limiter, split screen, the change of cars in RELAY. The port runs
//! its own [`game_tick`] from the same world with the same controls.
//!
//! `SIM_DRIVETRAIN_RACES` names other recordings, separated by commas.

use fr3_base::mem::{Image, Loader, differences};
use fr3_sim::tick::game_tick;
use fr3_sim::world::{Model, World};
use fr3_sim::{ai, camera, collision, core, drivetrain, faders, modes, overlay, track as road};

mod track;

const TABLE: u32 = 0x7fe0_0000;
/// Control words of a player, words of a car, words of a player after the tick.
const CONTROLS: usize = 9;
const CAR: usize = 26;
const PLAYER: usize = 2;

fn set_controls(m: &mut Model, words: &[u32]) {
    m.input = words[0];
    let rest = [
        &mut m.accelerate_target,
        &mut m.brake_target,
        &mut m.axis,
        &mut m.accelerate_ramp,
        &mut m.brake_ramp,
        &mut m.steer,
        &mut m.gear_time,
    ];
    for (to, x) in rest.into_iter().zip(&words[1..]) {
        *to = f32::from_bits(*x);
    }
}

/// The words of a car as the probe reads them, and their names.
fn row(m: &Model) -> [(&'static str, u32); CAR] {
    let bytes = |a: [u8; 4]| u32::from_le_bytes(a);
    let f = f32::to_bits;
    [
        ("input", m.input),
        ("gear", bytes([0, m.gear as u8, m.hold, m.quantised_steer as u8])),
        ("throttle", f(m.throttle)),
        ("brake", f(m.brake)),
        ("handbrake", f(m.handbrake)),
        ("clutch", f(m.clutch)),
        ("super_start", m.super_start as u32),
        ("pressure", f(m.pressure)),
        ("boost", f(m.boost)),
        ("super_start_time", f(m.super_start_time)),
        ("torque", f(m.torque)),
        ("rpm", f(m.rpm)),
        ("sound_load", f(m.sound_load)),
        ("load", f(m.load)),
        ("gearbox_rpm", f(m.gearbox_rpm)),
        ("drive_torque", f(m.drive_torque)),
        ("axle_rpm", f(m.axle_rpm)),
        ("ratio", f(m.ratio)),
        ("gear_time", f(m.gear_time)),
        ("brake_force 0", f(m.brake_force[0])),
        ("brake_force 2", f(m.brake_force[2])),
        ("roll", f(m.roll)),
        ("drive 0", f(m.drive[0])),
        ("drive 2", f(m.drive[2])),
        ("axle_speed", f(m.axle_speed)),
        ("flags", bytes([m.running, m.flags, 0, 0])),
    ]
}

/// The running vibrations of a player and the field of view of his camera.
fn player(w: &World, p: usize) -> [u32; PLAYER] {
    let v = &w.session.vibration[p];
    let skid = (0..4).map(|i| u32::from(v.skid[i]) << (i + 1));
    let director = w.directors.iter().find(|d| d.player == p as i32).unwrap();
    let camera = &w.cameras[director.active.unwrap().i()];
    [u32::from(v.limiter) + skid.sum::<u32>(), camera.fov.to_bits()]
}

/// The parts of [`game_tick`] that a RELAY race after GO needs, without the banners of the change of cars: they are the HUD's.
fn tick_without_banners(w: &mut World) {
    for k in 0..w.frame_rates[w.clock.rate_index as usize].passes {
        core::prologue(w, k);
        core::step(w, k);
        drivetrain::model_step(w, k);
        road::progress::update_cars(w);
        ai::update_drivers(w);
    }
    w.clock.game_time = (fr3_base::r(w.clock.game_time) + w.clock.tick_dt).s();
    modes::update(w);
    w.overlay.messages.clear();
    collision::props::update(w);
    faders::update(w);
    road::positions::update(w);
    ai::catch_up(w);
    camera::update_directors(w);
}

/// Runs a recording; the differences of the first tick that has any.
fn run(name: &str, file: &[u8]) -> Vec<String> {
    let states = Image::parse(file).unwrap();
    let place = states[0].0.split(' ').next().unwrap();
    let mut w = World::load(&states[0].1).unwrap();
    let geometry = track::geometry(place, w.flow.default_surface);
    track::attach(&mut w, &geometry);
    let m = Loader::new(&states[1].1);
    let [ticks, humans, cars, countdown]: [u32; 4] = m.get(TABLE).unwrap();
    let (humans, cars) = (humans as usize, cars as usize);
    let width = CONTROLS * humans + CAR * cars + PLAYER * humans;
    let table: Vec<u32> = m.array(TABLE + 16, width * ticks as usize).unwrap();
    if countdown != 0 {
        // it began in the tick before, whose last part ran the queue; an image has no queue
        overlay::countdown(&mut w);
        overlay::update(&mut w);
    }
    for (n, want) in table.chunks(width).enumerate() {
        let (controls, want) = want.split_at(CONTROLS * humans);
        let (want, players) = want.split_at(CAR * cars);
        let mut bad = Vec::new();
        for (p, words) in controls.chunks(CONTROLS).enumerate() {
            let car = w.session.players[p].unwrap();
            if car.i() != words[0] as usize {
                bad.push(format!(
                    "{name}, tick {n}, player {p}: car {car:?}, original {}",
                    words[0]
                ));
            }
            set_controls(&mut w.models[words[0] as usize], &words[1..]);
        }
        if countdown != 0 {
            game_tick(&mut w);
        } else {
            tick_without_banners(&mut w);
        }
        w.output = Default::default();
        for (i, want) in want.chunks(CAR).enumerate() {
            for ((word, got), &want) in row(&w.models[i]).into_iter().zip(want) {
                // byte 0x10 and the two after `flags` are not of the port
                let mask = match word {
                    "gear" => 0xffff_ff00,
                    "flags" => 0xffff,
                    _ => u32::MAX,
                };
                if got != want & mask {
                    let (a, b) = (f32::from_bits(got), f32::from_bits(want));
                    bad.push(format!("{name}, tick {n}, car {i}, {word}: {got:x} {a} {want:x} {b}"));
                }
            }
        }
        for (p, want) in players.chunks(PLAYER).enumerate() {
            let got = player(&w, p);
            if got != want {
                bad.push(format!(
                    "{name}, tick {n}, player {p}: vibration and view {got:x?} {want:x?}"
                ));
            }
        }
        if !bad.is_empty() {
            return bad;
        }
    }
    println!("{name}: {ticks} ticks of {cars} cars");
    let end = World::load(&states[1].1).unwrap();
    let mut bad = differences(&w.models, &end.models);
    bad.extend(differences(&w.clock, &end.clock));
    // the measured time between two pictures
    bad.retain(|d| !d.contains("frame_dt"));
    bad.extend(differences(&w.rng.game, &end.rng.game));
    bad.into_iter().map(|d| format!("{name}, end: {d}")).collect()
}

#[test]
fn races_with_every_control_have_the_bits_of_the_running_original() {
    let own: [(&str, &[u8]); 3] = [
        ("manual", include_bytes!("data/sim-drivetrain_race_manual.bin")),
        ("split", include_bytes!("data/sim-drivetrain_race_split.bin")),
        ("relay", include_bytes!("data/sim-drivetrain_race_relay.bin")),
    ];
    let mut bad = Vec::new();
    match std::env::var("SIM_DRIVETRAIN_RACES") {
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
