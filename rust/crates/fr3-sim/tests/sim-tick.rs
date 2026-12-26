//! Whole races of the port alone, from race file and game files over grid, countdown and driving to the finish, against recordings of the original: no state of the
//! original goes in but the clock and the random generator, which go on from race to race.
//!
//! - [`live`]: 23 recordings of the running game, some ticks each;
//! - [`recorded`]: races of `scripts/reference/probes/sim-tick_races.py` in all modes, driven well and badly, every tick from the loaded race on. With `FR3_RACES`, the
//!   folder of the probe's full recordings, the whole world is compared with its images too.

use fr3_api::sound::SoundEvent;
use fr3_base::mem::Image;
use fr3_base::{r, vec3};
use fr3_sim::ai;
use fr3_sim::create::{self, create_race};
use fr3_sim::modes;
use fr3_sim::session;
use fr3_sim::tick::game_tick;
use fr3_sim::world::CarId;
use fr3_sim::world::car::control;
use fr3_sim::world::model::input;
use fr3_sim::world::modes::{BoostKeys, BoostRules, mode};
use fr3_sim::world::race::race_state;
use fr3_sim::{World, drivetrain};
use serde_json::Value;

#[path = "race/files.rs"]
mod files;
mod race;
mod track;
use race::{DRAWN, EFFECT_GENERATORS, compare};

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

    /// Drives the car of the first human.
    fn drive(&mut self, w: &mut World, tick: i64) {
        let c = self.at(tick);
        let human = (0..w.cars.len()).find(|&i| w.cars[i].control == control::PLAYER_ACTIVE);
        if let Some(car) = human {
            c.apply(w, CarId::new(car), &mut self.held);
        }
    }
}

impl Controls {
    /// What the input handlers leave in the car model (`numeric-oracle.md` 3); `held`: gear keys of the tick before.
    fn apply(self, w: &mut World, car: CarId, held: &mut [bool; 2]) {
        let c = self;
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
        let was = std::mem::replace(held, c.gears);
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
    fn word(self) -> u32 {
        match self {
            Self::Float(f) => f.to_bits(),
            Self::Int(i) => i as u32,
        }
    }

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

/// CRC-32 as zlib computes it.
struct Crc {
    table: [u32; 256],
    value: u32,
}

impl Crc {
    fn new() -> Self {
        let entry = |i: usize| (0..8).fold(i as u32, |v, _| if v & 1 != 0 { v >> 1 ^ 0xedb8_8320 } else { v >> 1 });
        Self {
            table: std::array::from_fn(entry),
            value: 0,
        }
    }

    fn add(&mut self, words: &[u32]) {
        let mut v = !self.value;
        for byte in words.iter().flat_map(|w| w.to_le_bytes()) {
            v = v >> 8 ^ self.table[(v as u8 ^ byte) as usize];
        }
        self.value = !v;
    }
}

/// All numbers of a tick in the order of the probe: race state, generator, clock; cars; props, the newest first.
fn words(w: &World) -> Vec<u32> {
    let mut out = vec![w.flow.race_state as u32, w.rng.game.0, w.clock.game_time.to_bits()];
    for car in 0..w.cars.len() {
        out.extend(state(w, car).iter().flat_map(|(_, v)| v).map(|n| n.word()));
    }
    for p in w.props.iter().rev() {
        let m = &p.matrix;
        out.extend(
            [m.right, m.up, m.forward, m.pos]
                .iter()
                .flat_map(|v| [v.x, v.y, v.z])
                .map(f32::to_bits),
        );
        out.push(p.flags.into());
    }
    out
}

/// Where a word of [`words`] comes from.
fn name(w: &World, mut at: usize) -> String {
    if at < 3 {
        return ["race_state", "rng", "game_time"][at].to_owned();
    }
    at -= 3;
    for car in 0..w.cars.len() {
        for (field, v) in state(w, car) {
            if at < v.len() {
                return format!("car {car} {field}[{at}]");
            }
            at -= v.len();
        }
    }
    format!("prop {} [{}]", w.props.len() - 1 - at / 13, at % 13)
}

/// What the race has said and played since the last call, as `listen` of the probe writes it down.
fn heard(w: &mut World) -> Vec<[i64; 3]> {
    let word = |v: f32| v.to_bits();
    let sound = |s: SoundEvent| match s {
        SoundEvent::Speech { line, force, .. } => Some([0, line.0.into(), force.into()]),
        SoundEvent::UiInRace(sound) => Some([1, sound as i64, 0]),
        SoundEvent::Place {
            id,
            position: p,
            velocity: v,
            volume,
        } => {
            let mut crc = Crc::new();
            crc.add(&[p.x, p.y, p.z, v.x, v.y, v.z, volume].map(word));
            Some([2, id.into(), crc.value.into()])
        }
        _ => None,
    };
    let sounds = std::mem::take(&mut w.output.sounds);
    sounds.into_iter().filter_map(sound).collect()
}

/// `happen` of the probe: something that no player can do, before a tick.
fn happen(w: &mut World, event: &Value, row: &mut i32) {
    let v = |i: usize| event[i].as_f64().unwrap() as f32;
    let car = || CarId::new(event[2].as_u64().unwrap() as usize);
    match event[1].as_str().unwrap() {
        "row" => *row = event[2].as_i64().unwrap() as i32,
        "end" => modes::end(w),
        "throw" => {
            let state = &mut w.body_mut(car()).state;
            *state.velocity[0] = vec3(v(3), v(4), v(8) / 1000.0);
            *state.angular_momentum[0] = vec3(v(5), v(6), v(7));
        }
        "place" => {
            let laps = (r(w.cars[car().i()].progress) + v(3)).s();
            create::place_car(w, car(), laps, v(4), v(5));
        }
        other => panic!("{other}"),
    }
}

/// A race of `sim-tick_races.py` in all its ticks.
fn recorded(name: &str, file: &str) {
    let folder = std::env::var_os("FR3_RACES").map(std::path::PathBuf::from);
    let full = |kind: &str| std::fs::read(folder.as_ref()?.join(format!("{name}.{kind}"))).ok();
    let raw = full("raw");
    let images = full("bin").map(|f| Image::parse(&f).unwrap()).unwrap_or_default();
    let spec: Value = serde_json::from_str(file).unwrap();
    let number = |key: &str| spec[key].as_i64().unwrap();
    let mut setup = files::setup(&spec["race"], spec["race"]["difficulty"].as_i64().unwrap() as i32);
    if let Some(ends) = spec["segments"].as_array() {
        // a track with few props has the segments of the race before
        let ends: Vec<_> = ends
            .iter()
            .map(|v| f32::from_bits(v.as_u64().unwrap() as u32))
            .collect();
        setup.segment_limits = ends.try_into().unwrap();
    }
    let db = setup.db.clone();
    let mut w = create_race(setup);
    for _ in 0..number("age") {
        w.clock.rate_index = 13;
        game_tick(&mut w);
    }
    if let Some(kept) = spec["boost"].as_array() {
        // the boost buttons of the race before
        let mut old = w.clone();
        let word = |i: usize| kept[i].as_u64().unwrap() as u32;
        let rules = |i: usize| match word(i) {
            0 => BoostRules::None,
            0x4f_4050 => BoostRules::Racing,
            0x4f_3b40 | 0x4f_3b80 | 0x4f_3bf0 => BoostRules::Raceline,
            other => panic!("{other:x}"),
        };
        old.boost_keys = BoostKeys {
            pressed: rules(0),
            held: rules(1),
            released: rules(2),
        };
        let line = &mut old.modes.raceline;
        (line.charging, line.charge, line.bar_state) = (word(3) as i32, f32::from_bits(word(4)), word(5) as i32);
        modes::carry_on(&mut w, &old);
    }
    w.rng.game.0 = number("rng") as u32;
    w.clock.game_time = f32::from_bits(number("game_time") as u32);

    let mut crc = Crc::new();
    let mut compared = 0;
    let mut check = |w: &World, tick: usize| {
        let got = words(w);
        crc.add(&got);
        let want = u32::from_str_radix(&spec["hashes"].as_str().unwrap()[4 * tick..][..4], 16).unwrap();
        if crc.value & 0xffff != want {
            let size = 4 * got.len();
            let row = raw.as_ref().map(|r| &r[tick * size..][..size]);
            let want = row
                .into_iter()
                .flat_map(|r| r.chunks(4))
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()));
            for (i, (g, o)) in got
                .iter()
                .zip(want)
                .enumerate()
                .filter(|(_, (g, o))| **g != *o)
                .take(40)
            {
                let [g, o] = [*g, o].map(|v| format!("{} ({v:x})", f32::from_bits(v)));
                println!("   {}: {g}, original {o}", self::name(w, i));
            }
            panic!(
                "{name}, tick {tick}, {} after GO: other numbers",
                tick as i64 - number("go")
            );
        }
        if let Some((_, image)) = images.iter().find(|i| i.0 == tick.to_string()) {
            let mut original = World::load(image).unwrap();
            race::renumber(&mut original, &db);
            let mut but: Vec<_> = DRAWN.into_iter().chain(EFFECT_GENERATORS).collect();
            // programs and menus before the race drew from these, and chose liveries
            but.extend(["rng.app", "rng.blur", ".livery"]);
            if tick == 0 {
                but.push("clock.rate_index");
            }
            if w.flow.race_state == race_state::OVER {
                // the running game has gone on to the results
                but.extend(["clock.replay_mode", "session.overlay_ready"]);
            }
            let d = compare(w, &original, &but);
            assert!(
                d.is_empty(),
                "{name}, tick {tick}: {} differ\n{}",
                d.len(),
                d[..d.len().min(40)].join("\n")
            );
            compared += 1;
        }
    };
    check(&w, 0);
    session::skip_intro(&mut w);
    let script = spec["script"].as_str();
    let mut script = script.map(Script::new);
    let mut drives = spec["drives"].as_array().unwrap().iter().peekable();
    let mut held = vec![None; w.cars.len()];
    let mut keys = vec![[false; 2]; w.cars.len()];
    let mut events = spec["events"].as_array().into_iter().flatten().peekable();
    let mut noise = spec["heard"].as_array().into_iter().flatten().peekable();
    w.output.sounds.clear();
    let mut row = number("row") as i32;
    let go = number("go");
    for tick in 0..number("ticks") {
        if tick == go && spec["hand"] == true {
            ai::hand_over(&mut w, CarId::new(0));
        }
        if tick >= go {
            while let Some(e) = events.next_if(|e| e[0].as_i64().unwrap() == tick - go) {
                happen(&mut w, e, &mut row);
            }
            if let Some(script) = &mut script {
                script.drive(&mut w, tick - go);
            }
            while let Some(d) = drives.next_if(|d| d[0].as_i64().unwrap() == tick - go) {
                let v = |i: usize| d[i].as_f64().unwrap() as f32;
                held[d[1].as_u64().unwrap() as usize] = Some(Controls {
                    throttle: v(2),
                    brake: v(3),
                    steer: v(4),
                    boost: v(5) != 0.0,
                    handbrake: v(6) != 0.0,
                    gears: [7, 8].map(|i| d[i].as_i64().is_some_and(|v| v != 0)),
                });
            }
            for (car, controls) in held.iter().enumerate() {
                if let (Some(c), control::PLAYER_ACTIVE) = (controls, w.cars[car].control) {
                    c.apply(&mut w, CarId::new(car), &mut keys[car]);
                }
            }
        }
        w.clock.rate_index = row;
        game_tick(&mut w);
        assert_eq!(w.flow.race_state != race_state::PRE_RACE, tick + 1 >= go, "{name}: GO");
        check(&w, tick as usize + 1);
        let sounds = heard(&mut w);
        let original: Vec<_> = std::iter::from_fn(|| noise.next_if(|n| n[0] == tick + 1))
            .map(|n| {
                let kind = ["say", "play", "place"].iter().position(|k| n[1] == *k).unwrap();
                [kind as i64, n[2].as_i64().unwrap(), n[3].as_i64().unwrap()]
            })
            .collect();
        // older recordings are silent
        assert!(
            spec["heard"].is_null() || sounds == original,
            "{name}, tick {}: {sounds:?}, original {original:?}",
            tick + 1
        );
    }
    if w.session.rules_gone && [mode::RACING, mode::RACING_BOOST, mode::RACELINE].contains(&w.mode()) {
        assert_eq!(
            w.boost_keys.pressed,
            BoostRules::None,
            "{name}: the button of the last race"
        );
    }
    let r = &w.flow.results;
    let results = [
        (0, r.won),
        (1, r.finished[0]),
        (2, r.finished[1]),
        (10, r.position[0]),
        (11, r.position[1]),
    ];
    let results = results.into_iter().chain([
        (12, r.time_left.to_bits() as i32),
        (15, r.best_lap[0].to_bits() as i32),
        (16, r.best_lap[1].to_bits() as i32),
        (18, r.winner),
    ]);
    for (i, v) in results {
        assert_eq!(spec["results"][i], v, "{name}, result {i}");
    }
    assert_eq!(u64::from(crc.value), spec["crc"].as_u64().unwrap());
    println!(
        "{name}: {} ticks, {} numbers in each, {compared} images",
        number("ticks"),
        words(&w).len()
    );
}

/// Cones and tokens on the tracks where some of them stand over a hole of the road or beside the mesh: there the original goes on with the ground under the one that
/// was made before. Poses of the running game (`stand` of the probe).
#[test]
fn cones_and_tokens_without_ground() {
    let all: Value = serde_json::from_str(include_str!("data/sim-tick_stand.json")).unwrap();
    let mut bad = Vec::new();
    for (name, want) in all.as_object().unwrap() {
        let (mode, track) = name.split_once(' ').unwrap();
        let args = serde_json::json!({"track": track, "car": "COBRA", "mode": mode, "laps": 1, "ai": 0});
        let w = create_race(files::setup(&args, 1));
        // before the first picture nothing has moved
        let cones = w.props.iter().filter(|p| p.flags & 8 != 0).map(|p| p.start);
        let tokens = w.bonuses.iter().map(|b| b.matrix);
        let got: Vec<String> = cones
            .chain(tokens)
            .map(|m| {
                let mut crc = Crc::new();
                let words = [m.right, m.up, m.forward, m.pos].map(|v| [v.x, v.y, v.z]).concat();
                crc.add(&words.into_iter().map(f32::to_bits).collect::<Vec<_>>());
                format!("{:08x}", crc.value)
            })
            .collect();
        let want = want.as_str().unwrap();
        assert_eq!(want.len(), 8 * got.len(), "{name}");
        let other = |i: &usize| got[*i] != want[8 * i..][..8];
        let differ: Vec<usize> = (0..got.len()).filter(other).collect();
        if !differ.is_empty() {
            bad.push(format!("{name}: {differ:?} of {}", got.len()));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// All races in the folder that `FR3_RACES` names.
#[test]
fn by_hand() {
    let Some(folder) = std::env::var_os("FR3_RACES") else {
        return;
    };
    let only = std::env::var("FR3_RACE").unwrap_or_default();
    let mut bad = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        if path.extension().is_some_and(|e| e == "json") && (only.is_empty() || only.split(',').any(|n| n == name)) {
            let file = std::fs::read_to_string(&path).unwrap();
            if std::panic::catch_unwind(|| recorded(&name, &file)).is_err() {
                bad.push(name);
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

macro_rules! recorded {
    ($($name:ident)*) => {
        // the names are those of the probe
        #[allow(non_snake_case)]
        mod races {
            $(
                #[test]
                fn $name() {
                    super::recorded(stringify!($name), include_str!(concat!("data/sim-tick_", stringify!($name), ".json")));
                }
            )*
        }
    };
}
recorded! { out duel slow_machine draft_ram snow props_florida pile_up boost_wall line_wild overtake_wild rammer_split split_out split_relay split_draft split_skills split_tokens_two slow_walls big_field after_line after_line_elimination line_ended r4 r5 r10 r12 r19 r20 ch_HATCH_2 cup_8_2 }

/// Two players in TIMEATTACK: each has a ghost, that of the car at index 0 first in the list (images of `split_attack`).
#[test]
fn ghosts_of_two_players() {
    let args = serde_json::json!({"track": "OVAL1F", "car": "FORD_GT", "p2": "GT90", "ai": [], "mode": "TIMEATTACK", "laps": 3, "flow": 3});
    let w = create_race(files::setup(&args, 1));
    let cars: Vec<_> = w.ghosts.iter().map(|g| g.car).collect();
    assert_eq!(cars, [Some(CarId::new(0)), Some(CarId::new(1))]);
}

/// Six cars on a track with props. The time counts of the fastest 4 ticks of a race, so that other work of the machine does not matter.
#[test]
fn a_tick_takes_far_less_than_two_milliseconds() {
    const PART: u32 = 4;
    const PARTS: usize = 750;
    let args = serde_json::json!({"track": "FLORA", "car": "SUPERCHIEF", "laps": 3});
    let mut w = create_race(files::setup(&args, 2));
    session::skip_intro(&mut w);
    ai::hand_over_all(&mut w);
    let mut parts = Vec::new();
    for _ in 0..PARTS {
        let start = std::time::Instant::now();
        for _ in 0..PART {
            w.clock.rate_index = 13;
            game_tick(&mut w);
            w.output = fr3_sim::world::Output::default();
        }
        parts.push(start.elapsed() / PART);
    }
    parts.sort();
    println!(
        "a tick: {:?}, median {:?}, slowest part {:?}",
        parts[0],
        parts[PARTS / 2],
        parts[PARTS - 1]
    );
    if !cfg!(debug_assertions) {
        assert!(parts[0].as_micros() < 2000);
    }
}
