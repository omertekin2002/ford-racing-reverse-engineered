//! Whole races of the port alone, from race file and game files over grid, countdown and driving to the finish, against recordings of the original: no state of the
//! original goes in but the clock and the random generator, which go on from race to race.

use fr3_sim::ai;
use fr3_sim::create::create_race;
use fr3_sim::session;
use fr3_sim::tick::game_tick;
use fr3_sim::world::CarId;
use fr3_sim::world::model::input;
use fr3_sim::world::race::race_state;
use fr3_sim::{World, drivetrain};
use serde_json::Value;

#[path = "race/files.rs"]
mod files;
mod race;
mod track;

/// The recordings of the running game of `numeric-oracle.md` 7.
const LIVE: &str = include_str!("../../../../docs/original/numeric-oracle-traces.json");

/// Controls of a script of `trace.py`: `TICK:key=value;key=value,...`.
#[derive(Clone, Copy, Default)]
struct Controls {
    throttle: f32,
    brake: f32,
    handbrake: bool,
    steer: f32,
    boost: bool,
    gears: [bool; 2],
}

struct Script {
    steps: Vec<(i64, String)>,
    next: usize,
    now: Controls,
    /// Gear keys of the tick before.
    held: [bool; 2],
}

impl Script {
    fn new(text: &str) -> Self {
        let step = |s: &str| {
            let (tick, keys) = s.split_once(':').unwrap();
            (tick.parse().unwrap(), keys.to_owned())
        };
        Self {
            steps: text.split(',').filter(|s| !s.is_empty()).map(step).collect(),
            next: 0,
            now: Controls::default(),
            held: [false; 2],
        }
    }

    fn at(&mut self, tick: i64) -> Controls {
        self.now.gears = [false; 2];
        while let Some((_, keys)) = self.steps.get(self.next).filter(|s| s.0 == tick) {
            for (key, value) in keys.split(';').map(|k| k.split_once('=').unwrap()) {
                let v: f32 = value.parse().unwrap();
                match key {
                    "t" => self.now.throttle = v,
                    "b" => self.now.brake = v,
                    "h" => self.now.handbrake = v != 0.0,
                    "s" => self.now.steer = v,
                    "n" => self.now.boost = v != 0.0,
                    "u" => self.now.gears[0] = v != 0.0,
                    "d" => self.now.gears[1] = v != 0.0,
                    _ => panic!("{key}"),
                }
            }
            self.next += 1;
        }
        self.now
    }

    /// What the input handlers leave in the car model of the first human (`numeric-oracle.md` 3).
    fn drive(&mut self, w: &mut World, tick: i64) {
        let c = self.at(tick);
        let human = (0..w.cars.len()).find(|&i| w.cars[i].control == 5);
        let Some(car) = human.map(CarId::new) else { return };
        let automatic = drivetrain::is_automatic(w, car);
        let m = &mut w.models[car.i()];
        let pedals = [
            (
                c.throttle,
                input::ACCELERATE,
                &mut m.accelerate_target,
                &mut m.accelerate_ramp,
            ),
            (c.brake, input::BRAKE, &mut m.brake_target, &mut m.brake_ramp),
        ];
        for (value, bit, target, ramp) in pedals {
            if value > 0.0 {
                m.input |= bit;
                *target = value;
            } else if m.input & bit != 0 {
                m.input &= !bit;
                *ramp = 0.0;
            }
        }
        let free = m.hold == 0;
        let clutch = if free { input::CLUTCH } else { 0 };
        if c.handbrake {
            m.input |= input::HANDBRAKE | clutch;
        } else if m.input & input::HANDBRAKE != 0 && free {
            m.input &= !(input::HANDBRAKE | clutch);
        }
        let was = std::mem::replace(&mut self.held, c.gears);
        if !automatic {
            for (i, bit) in [input::GEAR_UP, input::GEAR_DOWN].into_iter().enumerate() {
                if c.gears[i] {
                    if !was[i] {
                        m.input |= bit | clutch;
                        m.gear_time = 0.0;
                    }
                } else if m.input & bit != 0 && free {
                    m.input &= !(bit | clutch);
                }
            }
        }
        let sides = input::LEFT | input::RIGHT;
        if c.steer != 0.0 || m.input & sides != 0 {
            let side = match c.steer {
                s if s < 0.0 => input::LEFT,
                s if s > 0.0 => input::RIGHT,
                _ => 0,
            };
            m.input = m.input & !sides | side;
            m.steer = c.steer;
        }
        let keys = input::BOOST | input::BOOST_HELD;
        let held = m.input & keys != 0;
        m.input &= !keys;
        if c.boost {
            m.input |= if held { input::BOOST_HELD } else { input::BOOST };
        }
    }
}

/// A number of a trace.
#[derive(Clone, Copy, Debug)]
enum Number {
    Float(f32),
    Int(i64),
}

impl Number {
    fn is(self, want: &Value) -> bool {
        match self {
            Self::Float(f) => match want.as_f64() {
                Some(v) => (v as f32).to_bits() == f.to_bits(),
                None => want
                    .as_str()
                    .is_some_and(|s| s.parse::<f32>().unwrap().to_bits() == f.to_bits()),
            },
            Self::Int(i) => want.as_i64() == Some(i),
        }
    }
}

/// The fields of a car in a trace (`numeric-oracle.md` 2), in the order of `navigate.py`'s `state`.
fn state(w: &World, car: usize) -> Vec<(&'static str, Vec<Number>)> {
    use Number::{Float, Int};
    let (c, m) = (&w.cars[car], &w.models[car]);
    let b = w.bodies[c.body.unwrap().i()].as_ref().unwrap();
    let s = &b.state;
    let v = |v: fr3_base::Vec3| vec![Float(v.x), Float(v.y), Float(v.z)];
    let f = |x: f32| vec![Float(x)];
    let i = |x: i64| vec![Int(x)];
    let wheels = |f: &dyn Fn(&fr3_sim::world::ContactPoint) -> Number| b.points[..4].iter().map(f).collect::<Vec<_>>();
    let wheel = |p: &fr3_sim::world::ContactPoint| p.wheel.as_ref().unwrap().clone();
    let a = &s.attitude[0];
    vec![
        ("pos", v(*s.position[0])),
        ("vel", v(*s.velocity[0])),
        ("omega", v(*s.angular_velocity[0])),
        ("right", v(a.right)),
        ("up", v(a.up)),
        ("fwd", v(a.forward)),
        ("thr", f(m.throttle)),
        ("brk", f(m.brake)),
        ("hb", f(m.handbrake)),
        ("clutch", f(m.clutch)),
        ("steer_in", f(m.steer)),
        ("angle", f(m.steer_angle)),
        ("gear", i(m.gear.into())),
        ("rpm", f(m.rpm)),
        ("torque", f(m.torque)),
        ("drive", f(m.drive_torque)),
        ("axle", f(m.axle_rpm)),
        ("boost", f(m.boost)),
        ("ss", i(m.super_start.into())),
        ("pow", f(m.power)),
        ("control", i(c.control.into())),
        ("progress", f(c.progress)),
        ("speed", f(c.speed)),
        ("place", i(c.place.into())),
        ("lap", i(c.lap.into())),
        ("nboost", i(c.boosts.into())),
        ("finish", i(c.finish.into())),
        ("race_time", f(c.race_time)),
        ("lap_time", f(c.lap_time)),
        ("off_line", f(c.line_distance)),
        ("line", f(c.line_offset)),
        ("catchup", f(c.catchup)),
        ("behaviour", i(c.behaviour.into())),
        ("wheel_rpm", wheels(&|p| Float(wheel(p).rpm))),
        ("slip", wheels(&|p| Float(wheel(p).slip))),
        ("susp", wheels(&|p| Float(p.position[0].y))),
        ("ground", wheels(&|p| Int(p.grounded.into()))),
        ("surface", wheels(&|p| Int(p.surface.into()))),
    ]
}

/// The differences of the cars from a row of a trace; and the number of fields compared.
fn against(w: &World, row: &Value) -> (Vec<String>, usize) {
    let (mut bad, mut fields) = (Vec::new(), 0);
    let cars = row["cars"].as_array().unwrap();
    assert_eq!(cars.len(), w.cars.len());
    for (i, want) in cars.iter().enumerate() {
        let mut known = 0;
        for (name, got) in state(w, i) {
            let Some(want) = want.get(name) else { continue };
            known += 1;
            let one = std::slice::from_ref(want);
            let want = want.as_array().map_or(one, |l| l);
            fields += got.len();
            assert_eq!(got.len(), want.len());
            if !got.iter().zip(want).all(|(g, w)| g.is(w)) {
                bad.push(format!("car {i} {name}: {got:?}, original {want:?}"));
            }
        }
        assert_eq!(known, want.as_object().unwrap().len(), "a field that is not read");
    }
    for (name, got) in [
        ("rng", i64::from(w.rng.game.0)),
        ("race_state", i64::from(w.flow.race_state)),
    ] {
        if row[name] != got {
            bad.push(format!("{name}: {got}, original {}", row[name]));
        }
    }
    if !Number::Float(w.clock.game_time).is(&row["game_time"]) {
        bad.push(format!(
            "game_time: {}, original {}",
            w.clock.game_time, row["game_time"]
        ));
    }
    (bad, fields)
}

/// The recordings of the running game: the same races made from the files, skipped intro, 3, 2, 1, GO, script.
fn live(name: &str, level: i32) {
    let all: Value = serde_json::from_str(LIVE).unwrap();
    let (meta, rows) = (&all[name]["meta"], all[name]["ticks"].as_array().unwrap());
    let level = meta["race"]["difficulty"].as_i64().map_or(level, |l| l as i32);
    let mut w = create_race(files::setup(&meta["race"], level));
    let row = meta["index"].as_i64().unwrap() as i32;
    let tick = |w: &mut World| {
        w.clock.rate_index = row;
        game_tick(w);
    };
    // the race is on the screen for at least one tick before anyone can skip its intro
    tick(&mut w);
    session::skip_intro(&mut w);
    if meta["start"] == "go" {
        while w.flow.race_state != race_state::RACING {
            tick(&mut w);
        }
    }
    // both go on from race to race
    w.rng.game.0 = rows[0]["rng"].as_u64().unwrap() as u32;
    w.clock.game_time = rows[0]["game_time"].as_f64().unwrap() as f32;
    if meta["handover"] == true {
        ai::hand_over(&mut w, CarId::new(0));
    }
    let mut script = Script::new(meta["script"].as_str().unwrap());
    let (mut done, mut fields) = (0, 0);
    for row in rows {
        let at = row["tick"].as_i64().unwrap();
        while done < at {
            script.drive(&mut w, done);
            tick(&mut w);
            done += 1;
        }
        let (bad, n) = against(&w, row);
        assert!(
            bad.is_empty(),
            "{name}, tick {at}: {} differ\n{}",
            bad.len(),
            bad.join("\n")
        );
        fields += n;
    }
    println!("{name}: {} rows to tick {done}, {fields} numbers", rows.len());
}

macro_rules! live {
    ($($name:ident: $level:literal;)*) => {$(
        #[test]
        fn $name() {
            live(stringify!($name), $level);
        }
    )*};
}
live! {
    japbf_racing: 1;
    japbf_racing_i1: 1;
    japbf_i23: 1;
    japbf_intro: 1;
    pacaf_offroad: 3;
    oval_elimination: 1;
    drafting: 1;
    duel: 1;
    overtake: 1;
    raceline: 1;
    relay: 1;
    boost: 1;
    skills: 1;
    seconds_out: 1;
    timeattack: 1;
    split: 1;
    manual: 1;
    finish: 3;
    ice: 1;
    town: 1;
    beach: 1;
    bayou: 1;
    all_ai: 3;
}
