//! The reset of a car that lies on its side or roof (`collision.md` 11).

use crate::create;
use crate::faders;
use crate::world::race::FadeDone;
use crate::world::{CarId, World};
use fr3_base::r;

/// The callback of the blinking, [`put_back`].
const PUT_BACK: FadeDone = FadeDone::PutBack;
/// Types of faders.
const PULSE: i32 = 1;
const FADE_IN: i32 = 2;
/// A car that moves faster than this is left alone, m/s (0x57d554).
const SLOW: f32 = 5.0;
/// Roll from which a car counts as overturned, degrees (0x57d55c).
const ROLL: f32 = 20.0;
const DEGREES: f32 = 57.295_78;

/// 0x50cd90: a car that lies still with at most two wheels on the ground blinks and is then put back on the line. Once per tick, first
/// call of the model step of substep 0.
pub fn overturned(w: &mut World, car: CarId) {
    let i = car.i();
    let body = w.body(car);
    let grounded = body.points[..4].iter().filter(|p| p.grounded != 0).count();
    let m = &body.state.attitude[0];
    let lies = grounded <= 2 && w.slots[i].speed.abs() < SLOW && ((-r(m.right.y)).atan2(m.up.y) * DEGREES).abs() > ROLL;
    let fader = w.models[i].reset_fader;
    if lies && fader == 0 {
        let free = w.faders.iter().position(|f| f.active == 0);
        faders::create(w, car, PULSE, 5.0, 5, [0.2, 1.0], PUT_BACK);
        w.models[i].reset_fader = free.map_or(0, |n| n as i32 + 1);
    } else if fader != 0 {
        let f = &mut w.faders[fader as usize - 1];
        if lies {
            // 0x4f7390: a stopped fader starts again
            if f.running == 0 {
                f.value = f.to;
                f.done = Default::default();
                f.running = 1;
                w.cars[i].opacity = 1.0;
            }
        } else {
            // 0x4f7470, 0x4f7370: shown in full, fader free
            f.value = 1.0;
            f.active = 0;
            w.cars[i].opacity = 1.0;
            w.models[i].reset_fader = 0;
        }
    }
    let model = &mut w.models[i];
    if model.accelerate_ramp > 0.0 {
        model.axis = 0.0;
    }
}

/// 0x5127b0: puts a car back on the racing line where it is, standing, and fades it in. The end of the blinking calls it.
pub fn put_back(w: &mut World, car: CarId) {
    let progress = w.slots[car.i()].lap_fraction;
    create::place_car(w, car, progress, 0.0, 0.0);
    faders::create(w, car, FADE_IN, 0.75, 1, [0.0, 1.0], FadeDone::None);
}
