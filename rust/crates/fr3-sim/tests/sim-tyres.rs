//! Tyres, suspension, steering, aerodynamics and feedback against single calls of the original on random states, made
//! by `scripts/reference/probes/sim-tyres_vectors.py`. A larger file of the same kind can be given in
//! `SIM_TYRES_CALLS`.

use fr3_api::input::Rumble;
use fr3_base::mem::{Field, Image, Loader, assert_same, differences};
use fr3_sim::World;
use fr3_sim::tyres;
use fr3_sim::world::{Body, CarId};
use serde_json::Value;
use std::collections::BTreeMap;

const ARGS: u32 = 0x7ff1_0000;

/// Number of compared structs and the differences, by function.
struct Tally {
    values: BTreeMap<String, (usize, Vec<String>)>,
}

impl Tally {
    fn check<T: Field>(&mut self, call: &str, got: &T, want: &T) {
        let kind = call.split(' ').nth(1).unwrap().to_string();
        let e = self.values.entry(kind).or_default();
        e.0 += 1;
        e.1.extend(differences(got, want).into_iter().map(|d| format!("{call}: {d}")));
    }
}

/// Runs the calls of a file. A state is named "ROUND FUNCTION ARGUMENT"; "before" and "limits_before" are the states
/// that the calls after them start from.
fn run(file: &[u8]) -> Tally {
    let mut t = Tally {
        values: BTreeMap::new(),
    };
    let mut before = None;
    let mut limits = None;
    for (name, image) in Image::parse(file).unwrap() {
        let m = Loader::new(&image);
        let result: [f32; 4] = m.get(ARGS).unwrap();
        let world = World::load(&image).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut words = name.split(' ').skip(1);
        let kind = words.next().unwrap();
        let arg = words.next().map_or(0, |a| a.parse::<usize>().unwrap());
        match kind {
            "before" => {
                before = Some((world, CarId::new(arg)));
                continue;
            }
            "limits_before" => {
                limits = Some(world);
                continue;
            }
            _ => {}
        }
        let (start, car) = before.as_ref().unwrap();
        let car = *car;
        let mut w = if kind == "limits" {
            limits.take().unwrap()
        } else {
            start.clone()
        };
        let h = if result[1] > 0.0 { result[1] } else { w.clock.substep };
        let i = car.i();
        match kind {
            "contact" => {
                // the single calls run without the body points, which come first in the original function
                let body = w.body_mut(car);
                body.touching = 0;
                for (p, after) in body.points.iter_mut().zip(&world.body(car).points) {
                    p.in_use = after.in_use;
                }
                tyres::wheels_on_ground(&mut w, car);
            }
            "bump" => {
                // the emulator reads -0 on the x87 stack as 0
                let bump = tyres::surface_bump(&mut w, car, arg).s() + 0.0;
                t.check(&name, &bump, &result[0]);
            }
            "spring" => tyres::spring_stage(&mut w, car, arg, h),
            "wheel" => tyres::wheel_stage(&mut w, car, arg, arg + 1, h),
            "limits" => {
                tyres::travel_limits(&mut w, car);
                let started = w.slots[i].impact_timer != start.slots[i].impact_timer;
                let allowed = w.settings[0].vibration && w.clock.replay_mode != fr3_sim::replay::mode::PLAYING;
                assert_eq!(!w.output.rumble.is_empty(), started && allowed, "{name}");
            }
            "damping" => {
                tyres::angular_damping(&mut w, car);
                let damping = |w: &World| w.body(car).angular_damping;
                t.check(&name, &damping(&w), &damping(&world));
                continue;
            }
            "grip" => tyres::grip_factors(&mut w, car),
            "ai_grip" => tyres::ai_grip(&mut w, car),
            "flags" => {
                tyres::slide_flags(&mut w, car);
                t.check(&name, &w.models[i].flags, &world.models[i].flags);
                continue;
            }
            "camber" => tyres::camber(&mut w, car),
            "antiroll" => tyres::anti_roll(&mut w, car),
            "angle" => tyres::front_angle(&mut w, car),
            "ackermann" => tyres::ackermann(&mut w, car),
            "offsets" => tyres::wheel_offsets(&mut w, car),
            "skid" => tyres::skid_state(&mut w, car),
            "aero" => {
                tyres::slipstream_and_aero(&mut w, car);
                assert_eq!(w.events, world.events, "{name}");
            }
            "force" => {
                tyres::wheel_force(&mut w, car);
                let sent = w.output.wheel_forces.last().map_or(0.0, |f| f.1);
                t.check(&name, &sent, &result[0]);
            }
            _ => panic!("{name}"),
        }
        t.check(&name, w.body(car), world.body(car));
        t.check(&name, &w.slots[i], &world.slots[i]);
        t.check(&name, &w.models[i], &world.models[i]);
        t.check(&name, &w.cars[i], &world.cars[i]);
    }
    t
}

fn compare(file: &[u8]) {
    let t = run(file);
    let mut bad = Vec::new();
    for (kind, (n, d)) in &t.values {
        println!("{kind:10} {n:6} structs, {} values differ", d.len());
        bad.extend(d.iter().take(12).cloned());
    }
    assert!(t.values.len() >= 15, "{} functions", t.values.len());
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn single_calls_have_the_bits_of_the_original() {
    match std::env::var("SIM_TYRES_CALLS") {
        Ok(path) => compare(&std::fs::read(path).unwrap()),
        Err(_) => compare(include_bytes!("data/sim-tyres_calls.bin")),
    }
}

/// States that a race hardly has: every type of control, standing cars, any attitude and slope, speeds beyond the tables, tyres without grip, the
/// recorded controller of a replay.
#[test]
fn calls_on_extreme_states_have_the_bits_of_the_original() {
    compare(include_bytes!("data/sim-tyres_wild.bin"));
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn number(v: &Value) -> f32 {
    f32::from_bits(v.as_u64().unwrap() as u32)
}

#[test]
fn surface_vibration_starts_stops_and_scales_like_the_original() {
    let data = json(include_str!("data/sim-tyres_rumble.json"));
    let file = include_bytes!("data/japbf_racing.bin");
    let mut w = World::load(&Image::state(file, "start").unwrap()).unwrap();
    let car = CarId::new(0);
    let node = w.cars[0].node as usize;
    w.line.width[node] = number(&data["width"]);
    let mut events = 0;
    for (n, step) in data["steps"].as_array().unwrap().iter().enumerate() {
        w.settings[0].vibration = step["vibration"] == 1;
        for i in 0..2 {
            w.body_mut(car).points[i].grounded = step["ground"][i].as_u64().unwrap() as u8;
        }
        let numbers = [0, 1, 2].map(|i| number(&step["numbers"][i]));
        w.models[0].axle_speed = numbers[0];
        w.cars[0].line_distance = numbers[1];
        w.cars[0].line_offset = numbers[2];
        let surfaces = [0, 1].map(|i| step["surface"][i].as_u64().map(|s| s as u8));
        tyres::surface_rumble_on(&mut w, 0, car, surfaces);
        let want: Vec<Rumble> = step["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let (player, id) = (0, e[1].as_u64().unwrap() as u8);
                match e[0].as_str().unwrap() {
                    "start" => Rumble::Start {
                        player,
                        id,
                        looped: true,
                    },
                    "stop" => Rumble::Stop { player, id },
                    _ => Rumble::Scale {
                        player,
                        id,
                        scale: number(&e[2]),
                    },
                }
            })
            .collect();
        events += want.len();
        assert_eq!(std::mem::take(&mut w.output.rumble), want, "step {n}: {step}");
    }
    assert!(events > 300);
}

/// A body never shares its wheels with another one: a call changes one car only.
#[test]
fn a_call_changes_one_car() {
    let file = include_bytes!("data/japbf_racing.bin");
    let start = World::load(&Image::state(file, "60").unwrap()).unwrap();
    let mut w = start.clone();
    tyres::wheels_on_ground(&mut w, CarId::new(2));
    for i in [0usize, 1, 3, 4, 5] {
        let body = |w: &World| -> Body { w.body(CarId::new(i)).clone() };
        assert_same(&body(&w), &body(&start));
    }
}
