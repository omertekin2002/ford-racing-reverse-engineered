//! Contacts against the original: single calls of the wall and pair tests, and runs of the physics alone (no car model, AI or modes) on arranged
//! scenes (`scripts/reference/probes/sim-collision_data.py`). Every bit of the world is compared, with the sounds, the vibration, the events
//! and the state of the random generator.

mod track;

use fr3_api::input::Rumble;
use fr3_api::sound::SoundEvent;
use fr3_base::mem::{Field, Image, differences};
use fr3_base::{Mat, r, vec3};
use fr3_sim::world::{BodyId, BodyRecordId, Fader, World};
use fr3_sim::{collision, core, drivetrain, faders};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::OnceLock;

struct Scenes {
    data: Value,
    states: HashMap<String, Image>,
    geometry: std::sync::Arc<fr3_sim::track::ground::Geometry>,
}

impl Scenes {
    fn new(json: &str, bin: &[u8]) -> Self {
        let data: Value = serde_json::from_str(json).unwrap();
        let geometry = track::geometry(data["track"].as_str().unwrap(), data["default"].as_u64().unwrap() as u8);
        Self {
            data,
            states: Image::parse(bin).unwrap().into_iter().collect(),
            geometry,
        }
    }

    fn world(&self, state: &str) -> World {
        let mut w = World::load(&self.states[state]).unwrap();
        track::attach(&mut w, &self.geometry);
        w
    }

    fn check(&self, w: &mut World, case: &Value, state: &str) -> Vec<String> {
        let mut want = self.world(state);
        // an image gives nothing of a fader that is not in use
        w.faders
            .iter_mut()
            .filter(|f| f.active == 0)
            .for_each(|f| *f = Fader::zero());
        // both worlds number the records in the order in which they met them
        let same = |id: Option<BodyRecordId>| {
            let name = &want.db.bodies[id?.i()].name;
            w.db.bodies.iter().position(|b| b.name == *name).map(BodyRecordId::new)
        };
        let slots: Vec<_> = want.slots.iter().map(|s| same(s.body_record)).collect();
        let props: Vec<_> = want.props.iter().map(|p| same(p.record)).collect();
        want.slots.iter_mut().zip(slots).for_each(|(s, id)| s.body_record = id);
        want.props.iter_mut().zip(props).for_each(|(p, id)| p.record = id);
        let mut d = differences(w, &want);
        let bits = |v: fr3_base::Vec3| [v.x, v.y, v.z].map(f32::to_bits);
        // the car model has sounds and vibration of its own that are no hits
        let sounds = w.output.sounds.drain(..).filter_map(|s| match s {
            SoundEvent::Place {
                id,
                position,
                velocity,
                volume,
            } => Some(json!(["sound", id, bits(position), bits(velocity), volume.to_bits()])),
            _ => None,
        });
        let rumble = w.output.rumble.drain(..).filter_map(|r| match r {
            Rumble::Start { player, id, .. } => Some(json!(["rumble", player, id])),
            _ => None,
        });
        let of = |kind: &str| {
            let all = case["log"].as_array().unwrap().iter();
            all.filter(|l| l[0] == kind).cloned().collect::<Vec<_>>()
        };
        for (got, kind) in [(sounds.collect::<Vec<_>>(), "sound"), (rumble.collect(), "rumble")] {
            if got != of(kind) {
                d.push(format!("{kind}: {got:?} {:?}", of(kind)));
            }
        }
        let events: Vec<Value> = w
            .events
            .iter()
            .map(|e| json!([e.kind, if e.kind == 11 { e.value.to_bits() } else { 0 }]))
            .collect();
        let want: Vec<Value> = case["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| json!([e[0], if e[0] == 11 { e[1].clone() } else { json!(0) }]))
            .collect();
        if events != want {
            d.push(format!("events: {events:?} {want:?}"));
        }
        if json!(w.rng.game.0) != case["rng"] {
            d.push("random generator".into());
        }
        d
    }

    /// The cases whose name begins with `scene`.
    fn cases(&self, scene: &str) -> Vec<(&Value, &str)> {
        let all = self.data["cases"].as_array().unwrap().iter();
        all.map(|c| (c, c["name"].as_str().unwrap()))
            .filter(|(_, n)| n.split(" ").next() == Some(scene))
            .collect()
    }
}

fn report(what: &str, bad: Vec<(String, Vec<String>)>, all: usize) {
    if let Some((name, d)) = bad.first() {
        panic!(
            "{what}: {} of {all} differ; {name}: {} fields (port, original)\n{}",
            bad.len(),
            d.len(),
            d[..d.len().min(25)].join("\n")
        );
    }
}

fn single_calls(s: &Scenes, scene: &str, call: impl Fn(&mut World, &Value)) {
    let cases = s.cases(scene);
    assert!(!cases.is_empty());
    let mut bad = Vec::new();
    for (case, name) in &cases {
        let mut w = s.world(&format!("{name} a"));
        call(&mut w, case);
        let d = s.check(&mut w, case, &format!("{name} b"));
        if !d.is_empty() {
            bad.push(((*name).to_owned(), d));
        }
    }
    report(scene, bad, cases.len());
}

fn body(v: &Value) -> BodyId {
    BodyId::new(v.as_u64().unwrap() as usize)
}

fn run(s: &Scenes, scene: &str) {
    let cases = s.cases(scene);
    assert!(!cases.is_empty());
    let mut w = s.world(&format!("{scene} 0"));
    let mut done = 0;
    for (case, name) in &cases {
        let until: usize = name.rsplit(' ').next().unwrap().parse().unwrap();
        while done < until {
            core::prologue(&mut w, 0);
            core::step(&mut w, 0);
            collision::props::update(&mut w);
            collision::props::first_contacts(&mut w);
            if scene == "roof" {
                drivetrain::model_step(&mut w, 0);
                faders::update(&mut w);
            }
            let tick = w.clock.tick_dt;
            w.clock.game_time = (r(w.clock.game_time) + tick).s();
            for slot in &mut w.slots {
                slot.impact_timer = (r(slot.impact_timer) - tick).s().max(0.0);
            }
            done += 1;
        }
        let d = s.check(&mut w, case, name);
        report(
            scene,
            if d.is_empty() {
                vec![]
            } else {
                vec![((*name).to_owned(), d)]
            },
            cases.len(),
        );
    }
}

/// The poses in which remote cars are drawn, and whether cars touch each other: a network game, which no image holds.
fn groups(w: &mut World, case: &Value) {
    w.session.collisions = case["collisions"].as_bool().unwrap();
    for (car, pose) in case["drawn"].as_object().unwrap() {
        let v: Vec<u32> = serde_json::from_value(pose.clone()).unwrap();
        let row = |i: usize| vec3(f32::from_bits(v[i]), f32::from_bits(v[i + 1]), f32::from_bits(v[i + 2]));
        w.cars[car.parse::<usize>().unwrap()].shown = Mat {
            right: row(0),
            up: row(3),
            forward: row(6),
            pos: row(9),
        };
    }
    let others: Vec<BodyId> = case["others"].as_array().unwrap().iter().map(body).collect();
    collision::pairs(w, body(&case["a"]), &others);
}

fn play(s: &Scenes, scene: &str) {
    match scene {
        "walls" => single_calls(s, scene, |w, c| collision::walls(w, body(&c["body"]))),
        "pairs" => single_calls(s, scene, |w, c| collision::pairs(w, body(&c["a"]), &[body(&c["b"])])),
        "groups" => single_calls(s, scene, groups),
        "hits" => single_calls(s, scene, |w, _| collision::props::first_contacts(w)),
        "looks" => single_calls(s, scene, |w, _| collision::props::update(w)),
        "sort" => single_calls(s, scene, |w, _| {
            collision::props::build_segments(w);
        }),
        _ => run(s, scene),
    }
}

/// Every scene of new data that need not be kept: `COLLISION_DATA=PREFIX... cargo test --release --test sim-collision -- --ignored --nocapture` with the
/// output names of `sim-collision_data.py`, separated by commas.
#[test]
#[ignore = "compares data that is made for the occasion"]
fn data_of_the_day() {
    let mut bad = 0;
    for prefix in std::env::var("COLLISION_DATA").expect("COLLISION_DATA").split(',') {
        let json = std::fs::read_to_string(format!("{prefix}.json")).unwrap();
        let s = Scenes::new(&json, &std::fs::read(format!("{prefix}.bin")).unwrap());
        let mut scenes: Vec<&str> = Vec::new();
        for case in s.data["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap().split(' ').next().unwrap();
            // the unit tests of collision/impact.rs replay the sparks
            if !scenes.contains(&name) && !name.starts_with("spark_") {
                scenes.push(name);
            }
        }
        for scene in scenes {
            let same = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| play(&s, scene))).is_ok();
            println!("{prefix} {scene}: {} cases {}", s.cases(scene).len(), if same { "same" } else { "DIFFER" });
            bad += usize::from(!same);
        }
    }
    assert_eq!(bad, 0);
}

macro_rules! scenes {
    ($($track:ident $file:literal: $($test:ident $scene:literal),*;)*) => {$(
        mod $track {
            use super::*;
            fn scenes() -> &'static Scenes {
                static SCENES: OnceLock<Scenes> = OnceLock::new();
                SCENES.get_or_init(|| {
                    Scenes::new(
                        include_str!(concat!("data/sim-collision_", $file, ".json")),
                        include_bytes!(concat!("data/sim-collision_", $file, ".bin")),
                    )
                })
            }
            $(#[test]
            fn $test() {
                play(scenes(), $scene);
            })*
        }
    )*};
}
scenes! {
    florb "florb": sort "sort", walls "walls", pairs "pairs", crash "crash", crash_ai "crash_ai", wall "wall", cones "cones", cones_ai "cones_ai", idle "idle";
    hits_florb "hits_florb": hits "hits", looks "looks";
    hits_pacaf "hits_pacaf": hits "hits", looks "looks";
    pacaf "pacaf": walls "walls", pairs "pairs", crash "crash_ai", wall "wall_ai", cones "cones", cones_ai "cones_ai", idle "idle";
    alasbf "alasbf": walls "walls", pairs "pairs", crash "crash", crash_ai "crash_ai", wall "wall_ai", idle "idle";
    roof "roof": roof "roof";
    japbf "japbf": walls "walls", pairs "pairs", crash "crash", wall "wall", wall_ai "wall_ai", idle "idle";
}

/// The recorded hits do contain the case in which a prop that is awake loses its body to the one that is hit (0x50afe0 has no case of its own for a
/// full pool: it always takes the body of the least worth).
#[test]
fn recorded_hits_take_bodies_from_other_props() {
    for (json, bin) in [
        (
            include_str!("data/sim-collision_hits_florb.json"),
            &include_bytes!("data/sim-collision_hits_florb.bin")[..],
        ),
        (
            include_str!("data/sim-collision_hits_pacaf.json"),
            include_bytes!("data/sim-collision_hits_pacaf.bin"),
        ),
    ] {
        let s = Scenes::new(json, bin);
        let awake = |state: String| {
            let w = s.world(&state);
            w.props.iter().map(|p| p.body.is_some()).collect::<Vec<_>>()
        };
        let mut lost = 0;
        for (_, name) in s.cases("hits") {
            let (before, after) = (awake(format!("{name} a")), awake(format!("{name} b")));
            lost += before.iter().zip(&after).filter(|&(b, a)| *b && !a).count();
        }
        println!("{lost} props lost their body");
        assert!(lost > 0);
    }
}
