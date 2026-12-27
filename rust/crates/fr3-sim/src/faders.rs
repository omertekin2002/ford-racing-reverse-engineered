//! The 15 faders: opacity of cars over time (`race-flow.md` 12). Owner: sim-modes.

use crate::collision;
use crate::world::race::FadeDone;
use crate::world::{CarId, Fader, World};
use fr3_base::mem::Field;
use fr3_base::num::clamp;
use fr3_base::r;

/// Values of [`Fader::kind`].
pub mod kind {
    /// Goes to and fro between the limits.
    pub const PULSE: i32 = 1;
    /// From the lower limit to the upper one.
    pub const IN: i32 = 2;
    /// Stays at the upper limit until it is ended.
    pub const HOLD: i32 = 3;
    /// From the upper limit to the lower one.
    pub const OUT: i32 = 4;
}

const PI: f32 = std::f32::consts::PI;

/// 0x4f7520, once per tick.
pub fn update(w: &mut World) {
    for i in 0..w.faders.len() {
        if w.faders[i].active != 0 && w.faders[i].running != 0 {
            step(w, i);
        }
    }
}

fn step(w: &mut World, slot: usize) {
    let dt = r(w.clock.tick_dt);
    let f = &mut w.faders[slot];
    let finished = match f.kind {
        kind::PULSE => {
            let value = r(f.count) / f.duration * dt * f.direction + f.value;
            f.value = value.s();
            let turn = if value >= f.to {
                Some(f.to)
            } else if f.value <= f.from {
                Some(f.from)
            } else {
                None
            };
            if let Some(limit) = turn {
                f.value = limit;
                f.done = (r(f.done) + 1.0).s();
                f.direction = -f.direction;
            }
            f.done >= f.count
        }
        kind::IN => {
            let value = dt / f.duration + f.value;
            f.value = value.s();
            value >= f.to
        }
        kind::OUT => {
            let value = r(f.value) - (dt / f.duration);
            f.value = value.s();
            value <= f.from
        }
        _ => false,
    };
    f.value = clamp(f.value, 0.0, 1.0);
    show(w, slot);
    if finished {
        // the slot is freed afterwards: a fader that the callback starts gets another one
        if let Some(car) = w.faders[slot].car {
            finish(w, car, w.faders[slot].callback);
        }
        // the slot keeps its last values: the blinking of an overturned car looks at them (0x50cd90)
        w.faders[slot].active = 0;
    }
}

/// 0x4f7470: the opacity of the car.
fn show(w: &mut World, slot: usize) {
    let f = &w.faders[slot];
    let opacity = if f.kind == kind::PULSE {
        ((r(f.value) - 1.0) * PI).cos_plus_one() * 0.5f32
    } else {
        r(f.value)
    };
    if let Some(car) = f.car {
        w.cars[car.i()].opacity = opacity.s();
    }
}

fn finish(w: &mut World, car: CarId, done: FadeDone) {
    match done {
        FadeDone::None => {}
        FadeDone::Hide => w.cars[car.i()].hidden = true,
        FadeDone::PutBack => collision::put_back(w, car),
        FadeDone::OvertakeRecycle => crate::modes::overtake::recycle(w, car),
        FadeDone::OvertakeOut => crate::modes::overtake::out(w, car),
        FadeDone::NetworkBack => w.cars[car.i()].opacity = 1.0,
    }
}

/// 0x4f7310: starts a fader of a [`kind`] in the first free slot. `range` = from, to. Without a free slot nothing fades (the original writes to
/// address 0 then; six cars never need 15).
pub fn create(w: &mut World, car: CarId, kind: i32, duration: f32, count: i32, range: [f32; 2], done: FadeDone) {
    let Some(slot) = w.faders.iter().position(|f| f.active == 0) else {
        return;
    };
    let [from, to] = range;
    w.faders[slot] = Fader {
        car: Some(car),
        kind,
        active: 1,
        running: 1,
        // 0x4f7390
        value: if kind == kind::IN { from } else { to },
        duration,
        count: count as f32,
        done: 0.0,
        direction: 1.0,
        from,
        to,
        callback: done,
        ..Fader::zero()
    };
    show(w, slot);
}

/// 0x4f7370: ends the fader of a car. The opacity stays as it is.
pub fn cancel(w: &mut World, car: CarId) {
    if let Some(f) = w.faders.iter_mut().find(|f| f.active != 0 && f.car == Some(car)) {
        f.active = 0;
    }
}
