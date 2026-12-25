//! Whole races of the original with their pictures against races that the port runs alone: effects, moving parts of the cars, light, which cars are in the picture, and
//! everything else in the world, bit for bit. The files are made by `scripts/reference/probes/sim-effects_whole.py`; others can be given in `SIM_EFFECTS_WHOLE` (a folder).

use fr3_base::mem::{Field, Image, differences};
use fr3_sim::World;
use fr3_sim::ai;
use fr3_sim::create::create_race;
use fr3_sim::effects;
use fr3_sim::tick::game_tick;
use fr3_sim::world::Fader;
use fr3_sim::world::car::control;
use fr3_sim::world::model::input;
use fr3_sim::world::modes::mode;
use fr3_sim::{modes, overlay};

mod race;
mod track;

/// Controls of the first player's car: the script of the probe.
#[derive(Clone, Copy, Default)]
struct Controls {
    throttle: f32,
    brake: f32,
    handbrake: bool,
    steer: f32,
    boost: bool,
}

/// Values that hold from a tick on.
type Script = &'static [(i32, Controls)];

const fn c(throttle: f32, brake: f32, handbrake: bool, steer: f32) -> Controls {
    Controls {
        throttle,
        brake,
        handbrake,
        steer,
        boost: false,
    }
}

const WILD: Script = &[
    (0, c(1.0, 0.0, false, 0.0)),
    (440, c(1.0, 0.0, false, 0.5)),
    (500, c(1.0, 0.0, false, -0.6)),
    (560, c(1.0, 0.0, false, 0.0)),
    (620, c(1.0, 0.0, false, 1.0)),
    (720, c(1.0, 0.0, true, -1.0)),
    (760, c(1.0, 0.0, false, -1.0)),
    (840, c(1.0, 0.0, false, 0.3)),
    (900, c(0.0, 1.0, false, 0.0)),
    (1080, c(1.0, 0.0, false, -0.4)),
    (1200, c(1.0, 0.0, false, 0.0)),
];

const BURN: Script = &[
    (0, c(1.0, 0.0, false, 0.0)),
    (760, c(1.0, 0.0, false, 0.4)),
    (800, c(1.0, 0.0, false, 0.0)),
];

const WALL: Script = &[
    (0, c(1.0, 0.0, false, 0.0)),
    (900, c(1.0, 0.0, false, 0.5)),
    (960, c(1.0, 0.0, false, 0.0)),
    (1020, c(1.0, 0.0, false, 0.3)),
    (1060, c(1.0, 0.0, false, 0.0)),
];
const POSTS: Script = &[
    (0, c(1.0, 0.0, false, 0.0)),
    (520, c(1.0, 0.0, false, 0.12)),
    (560, c(1.0, 0.0, false, 0.0)),
    (700, c(1.0, 0.0, false, -0.12)),
    (760, c(1.0, 0.0, false, 0.12)),
    (820, c(1.0, 0.0, false, 0.0)),
];

fn script(name: &str, tick: i32) -> Controls {
    let (script, boost) = match name {
        "burn" => (BURN, 700..1000),
        "smoke" => (WILD, 1300..i32::MAX),
        "wall" => (WALL, 0..0),
        "posts" => (POSTS, 0..0),
        "film" | "shade" => return Controls::default(),
        _ => (WILD, 0..0),
    };
    let held = script.iter().rev().find(|(from, _)| *from <= tick);
    let held = held.map(|h| h.1).unwrap_or_default();
    Controls {
        boost: boost.contains(&tick),
        ..held
    }
}

/// What the input handlers leave in the car model (`numeric-oracle.md` 3).
fn drive(w: &mut World, c: Controls) {
    // the probe takes the first human in the list of cars, which is the second player
    let player = usize::from(w.flow.race.humans == 2);
    let Some(car) = w.session.players[player].filter(|c| w.cars[c.i()].control == control::PLAYER_ACTIVE) else {
        return;
    };
    let m = &mut w.models[car.i()];
    for (value, bit, target, ramp) in [
        (
            c.throttle,
            input::ACCELERATE,
            &mut m.accelerate_target,
            &mut m.accelerate_ramp,
        ),
        (c.brake, input::BRAKE, &mut m.brake_target, &mut m.brake_ramp),
    ] {
        if value > 0.0 {
            m.input |= bit;
            *target = value;
        } else if m.input & bit != 0 {
            m.input &= !bit;
            *ramp = 0.0;
        }
    }
    let clutch = if m.hold == 0 { input::CLUTCH } else { 0 };
    if c.handbrake {
        m.input |= input::HANDBRAKE | clutch;
    } else if m.input & input::HANDBRAKE != 0 && m.hold == 0 {
        m.input &= !(input::HANDBRAKE | clutch);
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
    let held = m.input & (input::BOOST | input::BOOST_HELD) != 0;
    m.input &= !(input::BOOST | input::BOOST_HELD);
    if c.boost {
        m.input |= if held { input::BOOST_HELD } else { input::BOOST };
    }
}

/// Differences of two worlds, without what is not state.
fn compare(w: &World, want: &World) -> Vec<String> {
    let mut w = w.clone();
    // an image does not tell what is left in a free fader
    w.faders
        .iter_mut()
        .filter(|f| f.active == 0)
        .for_each(|f| *f = Fader::zero());
    // nor what a prop has left in its slot (`race::renumber` clears it in the image)
    for s in w.slots.iter_mut().filter(|s| s.in_use == 0) {
        (s.radius, s.flag_1f8, s.control_type, s.gear) = (0.0, 0, 0, 0);
        (s.rpm, s.value_230, s.value_238, s.value_23c) = (0.0, 0.0, 0.0, 0.0);
    }
    let mut d = differences(&w, want);
    // length of a frame of the machine; the stage of the demo (deviations.md); clocks of the HUD's stunt lines, which are not of the simulation
    const OTHERS: [&str; 5] = ["clock.frame_dt", "flow.stage", ".drift[", ".wheelspin[", ".air_time["];
    d.retain(|d| {
        !d.contains("area_light: present absent") && !OTHERS.iter().any(|b| d.contains(b)) && !is_tiny_sine(d)
    });
    d
}

/// Sine and cosine of a tiny angle are the next numbers below the angle and 1 on a real x87 that rounds toward zero (checked on the hardware); the emulator gives the
/// angle itself, and 1.
fn is_tiny_sine(line: &str) -> bool {
    let Some((path, values)) = line.split_once(": ") else {
        return false;
    };
    let mut values = values.split(' ').filter_map(|v| v.parse::<f32>().ok());
    let (Some(got), Some(want)) = (values.next(), values.next()) else {
        return false;
    };
    let one_less = got.to_bits() + 1 == want.to_bits();
    let tiny = path.ends_with("wheel.direction[0]") && want.abs() < 1e-4;
    one_less && (tiny || path.ends_with("wheel.direction[2]") && want == 1.0)
}

/// What goes on from race to race in the original, or was never set there: clock, generators, pools of the effects. The image was taken before a picture, the port has
/// the state of the picture at the end of its ticks.
fn adopt(w: &mut World, want: &World) {
    (w.clock.game_time, w.rng) = (want.clock.game_time, want.rng.clone());
    let own = std::mem::replace(&mut w.effects, want.effects.clone());
    w.effects.sun = own.sun;
    w.effects.light_areas = own.light_areas;
    w.effects.texture_colours = own.texture_colours;
    for (light, own) in [
        (&mut w.effects.car_lights, own.car_lights),
        (&mut w.effects.ghost_lights, own.ghost_lights),
    ] {
        assert_eq!(light.len(), own.len(), "lights of the image and of the port");
        let image = std::mem::replace(light, own);
        for (own, image) in light.iter_mut().zip(image) {
            // a car that starts outside of the areas keeps numbers of the race before that nobody reads
            own.from = image.from;
            if own.area.is_none() {
                (own.to, own.mix) = (image.to, image.mix);
            }
        }
    }
    let seen: Vec<_> = w.cars.iter().map(|c| c.visible).collect();
    for (own, want) in w.cars.iter_mut().zip(&want.cars) {
        (own.hubs, own.wheel_spin) = (want.hubs, want.wheel_spin);
        (own.spoiler, own.brake_flare, own.visible) = (want.spoiler, want.brake_flare, want.visible);
        for (own, want) in own.wheel_effects.iter_mut().zip(&want.wheel_effects) {
            for (own, want) in own.iter_mut().zip(want.iter()) {
                let ground = own.ground;
                *own = want.clone();
                own.ground = ground;
            }
        }
    }
    effects::after_tick(w);
    if w.ticks == 0 {
        // the image is older than the first picture, which looks for the cars after that
        let cars = w.cars.iter_mut().zip(seen);
        cars.for_each(|(car, seen)| car.visible = seen);
    }
}

/// Runs the race of a file and returns what is different at the first state that is.
fn run(name: &str, file: &[u8]) -> Vec<String> {
    let row = match name {
        "slow" => 23,
        "fast" => 1,
        _ => 13,
    };
    let states = Image::parse(file).unwrap();
    let start = World::load(&states[0].1).unwrap();
    let mut setup = race::setup(&start);
    if start.mode() == mode::TIMEATTACK {
        // the time of this car on this track
        setup.targets[0] = start.modes.time_attack.start_target;
    }
    let db = setup.db.clone();
    let mut want = start;
    race::renumber(&mut want, &db);
    let mut w = create_race(setup);
    // the live game had already run a few ticks when it was stopped
    let before = (want.directors[0].subject_time / want.frame_rates[13].tick_dt).round() as i32;
    for _ in 0..before {
        w.clock.rate_index = 13;
        game_tick(&mut w);
    }
    adopt(&mut w, &want);
    let mut tick = 0;
    for (state, image) in &states[1..] {
        while tick < state.parse().unwrap() {
            if name == "shade" && tick == 380 {
                ai::hand_over_all(&mut w);
            }
            if name == "gone" && tick == 450 {
                w.cars[1].hidden = true;
            }
            drive(&mut w, script(name, tick));
            w.clock.rate_index = row;
            // the picture with its HUD comes before the tick
            let dt = w.frame_rates[row as usize].tick_dt;
            modes::hud_drawn(&mut w, dt);
            overlay::drawn(&mut w);
            game_tick(&mut w);
            tick += 1;
        }
        // the original has the controls of the next tick already
        let mut now = w.clone();
        drive(&mut now, script(name, tick));
        now.clock.rate_index = row;
        let mut want = World::load(image).unwrap();
        race::renumber(&mut want, &db);
        let d = compare(&now, &want);
        println!("{name}, tick {state}: {} differ", d.len());
        if !d.is_empty() {
            d.iter().take(60).for_each(|l| println!("   {l}"));
            return d;
        }
    }
    vec![]
}

macro_rules! races {
    ($($name:ident)*) => {$(
        #[test]
        fn $name() {
            let name = stringify!($name);
            let file = include_bytes!(concat!("data/sim-effects_whole_", stringify!($name), ".bin"));
            assert_eq!(run(name, file), [""; 0]);
        }
    )*};
}
races! { leaves falls flakes chimneys mist streaks partners burn town wall gone shade }

#[test]
fn files_given_by_hand() {
    let Some(folder) = std::env::var_os("SIM_EFFECTS_WHOLE") else {
        return;
    };
    let mut bad = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        if !run(&name, &std::fs::read(&path).unwrap()).is_empty() {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
