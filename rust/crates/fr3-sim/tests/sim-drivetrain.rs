//! Drivetrain, brakes, launch and boost against the original's car model (0x50c910), function by function and as a whole. The files are made by
//! `scripts/reference/probes/sim-drivetrain_vectors.py`. Larger ones of the same kind can be given in `SIM_DRIVETRAIN_CALLS`
//! (paths, separated by commas).

use fr3_api::input::Rumble;
use fr3_api::sound::SoundEvent;
use fr3_base::mem::{Field, Image, Loader, differences};
use fr3_base::vec3;
use fr3_sim::World;
use fr3_sim::drivetrain as d;
use fr3_sim::world::CarId;
use std::collections::BTreeMap;

/// What the functions said to the outside: u32 count, then (kind, a, b, value).
const ARGS: u32 = 0x7ff1_0000;
/// Kinds of these entries.
const MESSAGE: u32 = 1;
const SOUND: u32 = 2;
const START: u32 = 3;
const STOP: u32 = 4;
const SCALE: u32 = 5;

type Said = [u32; 4];

/// Number of compared calls and the differences, by function.
#[derive(Default)]
struct Tally(BTreeMap<String, (usize, Vec<String>)>);

impl Tally {
    fn check<T: Field>(&mut self, name: &str, kind: &str, part: &str, got: &T, want: &T) {
        let e = self.0.entry(kind.into()).or_default();
        e.1.extend(
            differences(got, want)
                .into_iter()
                .map(|x| format!("{name}: {part} {x}")),
        );
    }

    fn finish(&self, least: usize) {
        let mut bad = Vec::new();
        for (kind, (n, d)) in &self.0 {
            println!("{kind:12} {n:6} calls, {} values differ", d.len());
            bad.extend(d.iter().take(8).cloned());
        }
        assert!(bad.is_empty(), "\n{}", bad.join("\n"));
        assert!(self.0.len() >= least, "{} functions", self.0.len());
    }
}

/// The world of an image, with the vibrations that run, which the original keeps per player.
fn load(name: &str, image: &Image) -> (World, Vec<Said>) {
    let m = Loader::new(image);
    let mut w = World::load(image).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    for i in 0..w.cars.len() {
        if w.drivers[i].player == 0 {
            w.models[i].limiter_rumble = m.get::<u32>(0x8d_8c60).unwrap() != 0;
            w.models[i].skid_rumble = m.get::<[u32; 4]>(0x8d_8c28).unwrap().map(|x| x != 0);
        }
    }
    let n = m.get::<u32>(ARGS).unwrap() as usize;
    (w, m.array(ARGS + 4, n).unwrap())
}

/// What the port said, in the form of the images.
fn said(w: &World) -> Vec<Said> {
    let mut out = Vec::new();
    for (player, text) in w.overlay.start_message.iter().enumerate() {
        out.extend(text.map(|t| [MESSAGE, player as u32, t.into(), 0]));
    }
    for s in &w.output.sounds {
        match *s {
            SoundEvent::Place { id, volume, .. } => out.push([SOUND, 0, id.into(), volume.to_bits()]),
            _ => panic!("{s:?}"),
        }
    }
    for r in &w.output.rumble {
        out.push(match *r {
            Rumble::Start { player, id, .. } => [START, player.into(), id.into(), 0],
            Rumble::Stop { player, id } => [STOP, player.into(), id.into(), 0],
            Rumble::Scale { player, id, scale } => [SCALE, player.into(), id.into(), scale.to_bits()],
        });
    }
    out
}

fn call(w: &mut World, kind: &str, argument: Option<&str>, car: CarId, arguments: &[Said]) {
    let m = &mut w.models[car.i()];
    match kind {
        "pedals" => d::pedals(w, car),
        "launch" => {
            fr3_sim::tyres::slide_flags(w, car);
            d::super_start_and_boost(w, car);
        }
        "mean" => d::mean_speed(m),
        "stall" => d::stall(m),
        "air" => d::air(w, car),
        "fuel" => d::fuel(w, car),
        "torque" => d::torque(w, car),
        "clutch" => d::clutch(w, car),
        "gearbox" => d::gearbox(w, car),
        "differential" => d::differential(w, car),
        "brakes" => d::brakes(w, car),
        "spin" => d::wheel_spin(w, car),
        "traction" => d::traction_control(w, car),
        "publish" => d::publish(w, car),
        "rumble" => d::engine_rumble(w, car),
        "sounds" => d::exhaust_sounds(w, car),
        "super_start" => d::set_super_start(w, car, argument.unwrap().parse().unwrap()),
        "reset" => d::reset(w, car),
        "match_speed" => {
            let [_, x, y, z] = arguments[0];
            let [x, y, z] = [x, y, z].map(f32::from_bits);
            d::match_speed(w, car, vec3(x, y, z));
        }
        "hold" => d::hold_grid(w),
        "release" => d::release_grid(w),
        "assign" => d::assign_super_starts(w),
        _ => panic!("{kind}"),
    }
}

fn compare(t: &mut Tally, name: &str, kind: &str, got: &World, want: &World) {
    t.check(name, kind, "clock", &got.clock, &want.clock);
    t.check(name, kind, "rng", &got.rng, &want.rng);
    t.check(name, kind, "race state", &got.flow.race_state, &want.flow.race_state);
    t.check(name, kind, "models", &got.models, &want.models);
    t.check(name, kind, "cars", &got.cars, &want.cars);
    t.check(name, kind, "slots", &got.slots, &want.slots);
    t.check(name, kind, "bodies", &got.bodies, &want.bodies);
    t.check(name, kind, "directors", &got.directors, &want.directors);
    t.check(name, kind, "cameras", &got.cameras, &want.cameras);
    t.check(name, kind, "faders", &got.faders, &want.faders);
}

/// The emulator that made the files rounds the sine and cosine of angles below 1e-6 to nearest, a real x87 (and the port) towards zero: takes the
/// direction of such a wheel from the image when it is the same but for that.
fn forgive_tiny_angles(got: &mut World, want: &World) {
    for car in want.car_ids() {
        let points = got.body_mut(car).points.iter_mut();
        for (g, w) in points.zip(&want.body(car).points) {
            let (Some(g), Some(w)) = (&mut g.wheel, &w.wheel) else {
                continue;
            };
            let same = |a: f32, b: f32| (a - b).abs() <= b.abs() * 1.3e-7;
            let (a, b) = (g.direction, w.direction);
            if b.x.abs() < 1e-6 && same(a.x, b.x) && same(a.y, b.y) && same(a.z, b.z) {
                g.direction = b;
            }
        }
    }
}

/// Runs the calls of a file: "N CAR before", "N CAR FUNCTION", and "N K start", "N K end" around the whole step.
fn run(t: &mut Tally, file: &[u8]) {
    let mut before: Option<World> = None;
    let mut start = None;
    let mut arguments = Vec::new();
    Image::each(file, |name, image| {
        let words: Vec<&str> = name.split(' ').collect();
        let (number, kind) = (words[1].parse::<usize>().unwrap(), words[2]);
        let (world, want) = load(name, &image);
        match kind {
            "start" => {
                start = Some(world);
                return;
            }
            "before" => {
                arguments = want;
                before = Some(world);
                return;
            }
            _ => {}
        }
        let mut w = if kind == "end" {
            start.take().unwrap()
        } else {
            before.replace(world.clone()).unwrap()
        };
        w.output = Default::default();
        t.0.entry(kind.into()).or_default().0 += 1;
        if kind == "end" {
            d::model_step(&mut w, number as i32);
            forgive_tiny_angles(&mut w, &world);
            t.check(name, kind, "events", &(w.events == world.events), &true);
        } else {
            call(&mut w, kind, words.get(3).copied(), CarId::new(number), &arguments);
            let got = said(&w);
            if kind == "rumble" {
                // the images have several cars of the same player, who share the vibrations
                let run = |w: &World| (w.models[number].limiter_rumble, w.models[number].skid_rumble);
                t.check(name, kind, "vibration", &(run(&w) == run(&world)), &true);
            }
            if kind != "match_speed" && got != want {
                t.check(name, kind, &format!("{got:x?}, original {want:x?}"), &false, &true);
            }
        }
        compare(t, name, kind, &w, &world);
    })
    .unwrap();
}

fn files(variable: &str, own: &[u8]) -> Vec<Vec<u8>> {
    match std::env::var(variable) {
        Ok(list) => list.split(',').map(|p| std::fs::read(p).unwrap()).collect(),
        Err(_) => vec![own.to_vec()],
    }
}

#[test]
fn single_calls_have_the_bits_of_the_original() {
    let mut t = Tally::default();
    for file in files("SIM_DRIVETRAIN_CALLS", include_bytes!("data/sim-drivetrain_calls.bin")) {
        run(&mut t, &file);
    }
    t.finish(22);
}

/// Whole model steps inside a race: the end of the countdown, GO with a super start, gears, boost, handbrake and braking in a bend. Front drive with
/// turbo and QUAIFE differential for the player, five AI cars of other kinds.
#[test]
fn model_steps_of_a_race_have_the_bits_of_the_original() {
    let mut t = Tally::default();
    for file in files("SIM_DRIVETRAIN_RACE", include_bytes!("data/sim-drivetrain_race.bin")) {
        run(&mut t, &file);
    }
    t.finish(1);
}
