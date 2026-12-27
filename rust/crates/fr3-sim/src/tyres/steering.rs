//! From the steering input to the angles of the front wheels.

use super::{RADIANS, parts, table_lerp};
use crate::replay;
use crate::world::car::control;
use crate::world::{CarId, World};
use fr3_base::num::sgn;
use fr3_base::{Real, Vec3, r};

/// Bits of [`crate::world::Model::flags`] that the steering uses.
mod flag {
    /// The driver steers into the slide.
    pub const COUNTER_STEER: u8 = 1;
    /// The car slides.
    pub const SLIDING: u8 = 2;
}

/// Controller types (0x4a17c0).
pub(super) const STEERING_WHEEL: i32 = 3;

/// Slip angle at which the counter-steer help is in full, 70 degrees in rad (0x594a74).
const FULL_SLIDE: f32 = 1.221_730_5;

/// 0x50cef0, first part: counter-steer and slide flags, once per tick. Above 20 mph the car slides when the direction
/// of its velocity and its axis differ by about 10 degrees.
pub fn slide_flags(w: &mut World, car: CarId) {
    let p = &mut parts(w, car);
    let mut flags = p.model.flags & !(flag::COUNTER_STEER | flag::SLIDING);
    if r(p.slot.speed) > Real::new(8.938_888_888_888_888) {
        const TEN_DEGREES: Real = Real::new(0.174_532_925_199_444_4);
        let velocity = p.body.state.velocity[0];
        let sideways = velocity.unit().dot(p.body.state.attitude[0].right).s();
        if r(sideways).abs() > TEN_DEGREES {
            flags |= flag::SLIDING;
            let steer = p.model.steer;
            if r(sideways) * sgn(steer) > TEN_DEGREES && r(steer) * sideways > 0.0 {
                flags |= flag::COUNTER_STEER;
            }
        }
    }
    p.model.flags = flags;
}

/// 0x50f320: front wheel angle, then 0x50f870: Ackermann. Once per tick.
pub fn steer(w: &mut World, car: CarId) {
    front_angle(w, car);
    ackermann(w, car);
}

/// 0x511920: the car is steered with a steering wheel. A replay uses the type of the recording, which the original looks up
/// with the number of the player although it is stored by car.
fn by_wheel(w: &World, car: CarId) -> bool {
    if w.cars[car.i()].control != control::PLAYER_ACTIVE {
        return false;
    }
    let player = w.drivers[car.i()].player.max(0) as usize;
    let replayed = w.clock.replay_mode == replay::mode::PLAYING || w.clock.replay_request == replay::request::WATCH;
    let controller = if replayed {
        w.recording.inputs[player].controller
    } else {
        w.settings[player].controller
    };
    controller == STEERING_WHEEL
}

/// 0x50f320: moves the angle of the front wheels towards the input. Keyboard, pad and AI turn with a limited rate, a
/// steering wheel sets the angle.
pub fn front_angle(w: &mut World, car: CarId) {
    if by_wheel(w, car) {
        wheel_angle(w, car);
        return;
    }
    let p = &mut parts(w, car);
    let ai = p.car.control == control::AI_ACTIVE;
    let table = &p.db.controls[p.slot.control.expect("a car has a control record").i()];
    let (input, now, speed) = (p.model.steer, p.model.steer_angle, p.slot.speed);
    let entry = |speed: f32, full: f32| (r(speed).abs() * 10.0f32 / full).s();

    // the AI has the lock of a standing car at every speed
    let lock_speed = if ai { 0.0 } else { speed };
    let lock = table_lerp(&table.steering_angle, entry(lock_speed, table.steering_angle_max_speed));
    let lock = (lock * RADIANS * table.angle_factor).s();
    let mut target = (r(lock) * input).s();
    let rate = table_lerp(&table.steering_speed, entry(speed, table.steering_speed_max_speed));
    let mut rate = (rate * table.rate_factor * RADIANS).s();

    let fast = if p.model.flags & flag::COUNTER_STEER != 0 {
        // aims the wheels along the slide, the more the further and faster the car turns
        const LEAST: f32 = 0.6;
        const MOST: f32 = 1.3;
        let state = &p.body.state;
        let d = state.attitude[0].unrotate(*state.velocity[0]).unit();
        let slide = r(d.x).atan2(d.z).s();
        let turn = r(state.angular_velocity[0].y).abs();
        let q = r(slide).abs() / FULL_SLIDE;
        let amount = (q * q + (turn / 2.0f32).s()) * 0.5f32;
        let along = (r(input).abs() * ((r(MOST) - LEAST) * amount + LEAST) * slide).s();
        let own = ((Real::ONE - turn.clamp(0.0, 1.0)) * target).s();
        target = if input > 0.0 { own.max(along) } else { own.min(along) };
        r(now) * along <= 0.0 || along.abs() >= now.abs()
    } else if p.model.flags & flag::SLIDING != 0 {
        true
    } else {
        // back to the middle
        r(target) * now < 0.0 || target.abs() < now.abs()
    };
    if fast {
        rate = (r(rate) * table.steering_return_speed).s();
    }
    if ai {
        rate = (r(rate) * 10.0f32).s();
    }
    // 0x511830
    let step = (r(rate) * p.clock.model_dt).s();
    let change = r((r(target) - now).s()).clamp(-step, step);
    let angle = (change + now).s();
    p.model.steer_angle = limit(angle, lock);
}

/// Never more than twice the lock.
fn limit(angle: f32, lock: f32) -> f32 {
    r(angle).clamp((r(lock) * -2.0f32).s(), (r(lock) * 2.0f32).s()).s()
}

/// 0x50f5b0 .. 0x50f700: the angle of a steering wheel: the WHEEL_INPUT curve, bent by the linearity of the profile.
fn wheel_angle(w: &mut World, car: CarId) {
    let player = w.drivers[car.i()].player.max(0) as usize;
    let linearity = w.settings[player].wheel_linearity;
    let p = &mut parts(w, car);
    let table = &p.db.controls[p.slot.control.expect("a car has a control record").i()];
    let input = p.model.steer;
    let entry = (r(p.slot.speed).abs() * 10.0f32 / table.steering_angle_max_speed).s();
    let lock = (table_lerp(&table.wheel_angle, entry) * RADIANS).s();
    let exponent = (r(linearity) + 0.5f32).s();
    let x = r(input).abs() * 10.0f32;
    let (whole, x) = (x.to_i32().clamp(0, 9), x.s());
    let next = (Real::ONE + x).to_i32().clamp(1, 10);
    let part = r((r(x) - Real::int(whole)).s()).clamp(0.0, 1.0).s();
    let curve = |i: i32| r(table.wheel_input[i as usize]).powf(exponent);
    let low = curve(whole.min(8)).s();
    let value = ((curve(next.min(9)) - low) * part + low).s();
    let value = (r(value) * sgn(input)).s();
    p.model.steer_angle = limit((r(lock) * value).s(), lock);
}

/// 0x50f870: angles of the two front wheels about a common centre, and their directions. The wheelbase and the track
/// are those of the contact points in the last tick. Toe acts only while the wheels are turned.
pub fn ackermann(w: &mut World, car: CarId) {
    let p = &mut parts(w, car);
    for i in 0..4 {
        p.wheel_mut(i).steer_angle = 0.0;
    }
    if p.model.steer_angle == 0.0 {
        return;
    }
    const QUARTER: f32 = std::f32::consts::FRAC_PI_2;
    const LIMIT: Real = Real::new(std::f64::consts::FRAC_PI_2);
    let angle = r(p.model.steer_angle);
    let angle = if angle < -LIMIT {
        -QUARTER
    } else if angle > LIMIT {
        QUARTER
    } else {
        angle.s()
    };
    p.model.steer_angle = angle;
    let contact = |i: usize| p.body.points[i].position[0];
    let half_base = ((r(contact(0).z) - contact(2).z) * 0.5f32).s();
    let base = r(half_base) * 2.0f32;
    let half_track = (0.5 * (r(contact(1).x) - contact(0).x)).s();
    let radius = base / r(angle).tan();
    let toe = (r(p.setup.toe_in[0]) * RADIANS).s();
    let mut angles = [
        (base.atan2(radius + half_track) - toe).s(),
        (base.atan2(radius - half_track) + toe).s(),
    ];
    if radius < 0.0 {
        angles = angles.map(|a| (r(a) - std::f32::consts::PI).s());
    }
    for (i, a) in angles.into_iter().enumerate() {
        let wheel = p.wheel_mut(i);
        wheel.steer_angle = a;
        wheel.direction = Vec3::from_yaw(a);
    }
}
