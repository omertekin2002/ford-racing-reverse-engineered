//! What a player and a probe do to a race before a tick.

use fr3_base::{Real, r, vec3};
use fr3_sim::world::CarId;
use fr3_sim::world::car::control;
use fr3_sim::world::model::input;
use fr3_sim::{World, camera, create, drivetrain, modes};
use serde_json::Value;

/// Controls of a script of `trace.py`: `TICK:key=value;key=value,...`.
#[derive(Clone, Copy, Default)]
pub struct Controls {
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: bool,
    pub steer: f32,
    pub boost: bool,
    pub gears: [bool; 2],
}

impl Controls {
    /// What the input handlers leave in the car model (`numeric-oracle.md` 3); `held`: gear keys of the tick before.
    pub fn apply(self, w: &mut World, car: CarId, held: &mut [bool; 2]) {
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

/// `happen` of the probe: something that no player can do, before a tick.
pub fn happen(w: &mut World, event: &Value, row: &mut i32) {
    let v = |i: usize| event[i].as_f64().unwrap() as f32;
    let car = || CarId::new(event[2].as_u64().unwrap() as usize);
    match event[1].as_str().unwrap() {
        "row" => *row = event[2].as_i64().unwrap() as i32,
        "end" => modes::end(w),
        "view" => camera::request_next_view(w, event[2].as_u64().unwrap() as usize),
        "behind" => camera::request_look_behind(w, event[2].as_u64().unwrap() as usize, event[3] == 1),
        "other" => camera::show_other_player(w),
        "throw" => {
            let state = &mut w.body_mut(car()).state;
            *state.velocity[0] = vec3(v(3), v(4), v(8) / 1000.0);
            *state.angular_momentum[0] = vec3(v(5), v(6), v(7));
        }
        kind @ ("place" | "at") => {
            let driven = || w.cars.iter().position(|c| c.control == control::PLAYER_ACTIVE);
            let car = if event[2] == -1 {
                driven().map(CarId::new)
            } else {
                Some(car())
            };
            if let Some(car) = car {
                // Python adds the number of the file as it is; a number that is an f32 already must be read as one, as serde_json is not exact to the last bit
                let laps = if kind == "at" {
                    v(3)
                } else {
                    (r(w.cars[car.i()].progress) + Real::new(event[3].as_f64().unwrap())).s()
                };
                create::place_car(w, car, laps, v(4), v(5));
            }
        }
        other => panic!("{other}"),
    }
}
