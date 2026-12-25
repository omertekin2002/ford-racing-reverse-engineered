//! Grip and tyre force, contact of the wheels, bumps, skid state.

use super::{DEGREES, NO_WHEEL, OFFROAD, Parts, inherited, parts, table_lerp};
use crate::world::car::control;
use crate::world::{CarId, INVERSE_GRAVITY, TyreId, Wheel, World};
use fr3_base::num::sgn;
use fr3_base::{Mat, Real, Vec3, r, vec::vec3};

/// Speed at which the force point of the tyres has moved in full, m/s (0x5948dc).
const FULL_SHIFT_SPEED: f32 = 70.0;
/// 14 degrees: the slip angle at which the AI reads the available lateral force.
const REFERENCE_ANGLE: f32 = 0.244_346_1;
/// Slip percentage at which the AI reads the available longitudinal force.
const REFERENCE_SLIP: f32 = 14.0;

/// Row interval and position of an angle in a table whose rows begin with their angle in degrees.
fn angle_row<const C: usize>(table: &[[f32; C]], angle: f32) -> (usize, f32) {
    let degrees = (r(angle).abs() * DEGREES).s();
    let above = table.iter().skip(1).position(|row| row[0] >= degrees);
    let row = match above {
        Some(i) => i,
        // beyond the last angle: the last interval, extrapolated
        None => table.len() - 2,
    };
    let part = (r(degrees) - table[row][0]).s();
    (row, (r(part) / (r(table[row + 1][0]) - table[row][0])).s())
}

/// Interpolates first between the angle rows, then between two slip columns. `x` counts columns.
fn slip_table<const C: usize>(table: &[[f32; C]], angle: f32, x: Real) -> Real {
    let (row, a) = angle_row(table, angle);
    let i = x.to_i32().clamp(0, C as i32 - 3);
    let k = r((r(x.s()) - Real::int(i)).s()).clamp(0.0, 1.0);
    let column = |c: usize| a * (r(table[row + 1][c]) - table[row][c]) + table[row][c];
    let i = i as usize;
    column(i + 1) + (column(i + 2) - column(i + 1)) * k
}

/// 0x5010c0: longitudinal coefficient by slip (percent) and slip angle (rad).
fn longitudinal(p: &Parts, tyre: TyreId, slip: f32, angle: f32) -> Real {
    let table = inherited(p.db, tyre, |t| t.longitudinal.as_deref());
    slip_table(table, angle, r(slip) * 0.1f32)
}

/// 0x501250: lateral coefficient. One column is 5.263 % of slip.
fn lateral(p: &Parts, tyre: TyreId, slip: f32, angle: f32) -> Real {
    let table = inherited(p.db, tyre, |t| t.lateral.as_deref());
    slip_table(table, angle, r(slip) * Real::new(0.19))
}

/// 0x5222e0: area of the contact patch, m2: length x width x |cos camber|^108.
fn patch_area(p: &Parts, wheel: usize) -> f32 {
    let (tyre, c) = (p.tyre(wheel), p.wheel(wheel).ground_camber_cos);
    let mut area = (r(tyre.patch_length) * tyre.width).s();
    if c != 0.0 {
        let cube = |q: Real| q * (q * q);
        let q = cube(cube(cube(r(c) * c)));
        area = ((q * q).abs() * area).s();
    }
    area.max(0.0)
}

/// 0x500ed0: the greatest force of a tyre under `load` kg. Also writes the friction in use.
///
/// The original has a term that lowers the friction with the wheel's speed, multiplied by a variable that is always 0
/// (0x5948f8).
fn grip(p: &mut Parts, wheel: usize, load: f32) -> f32 {
    const PATCH: f32 = 0.15;
    let surface = r(p.surface(wheel).friction).clamp(0.0, 1.0);
    let area = patch_area(p, wheel);
    let filled = r((r(area) / 0.1f32).s()).clamp(0.0, 1.0);
    let patch = ((Real::ONE - PATCH) + (Real::ONE - filled) * PATCH).s();
    let vertical = inherited(p.db, p.tyre_id(wheel), |t| t.vertical_load.as_deref());
    let vertical = (table_lerp(vertical, (r(load) * 0.01f32).s()) * 100.0f32).s();
    let up = p.body.points[wheel].normal.y;
    let force = ((r(p.wheel(wheel).grip) * up) * (r(area) * 5.4f32 + 0.8f32)).s();
    let friction = (surface * patch).s();
    p.wheel_mut(wheel).friction = friction;
    let force = ((r(force) * vertical) * friction).s();
    if p.car.control == control::AI_ACTIVE {
        (r(force) * 1.25f32).s()
    } else {
        force
    }
}

/// Forgets the forces of a wheel that does not touch or carries nothing.
fn no_force(wheel: &mut Wheel) {
    wheel.grip_force = 0.0;
    wheel.slip = 0.0;
    wheel.applied = Vec3::ZERO;
    wheel.slip_angle = 1.0;
    wheel.raw_slip_angle = 1.0;
    wheel.lateral_coefficient = 1.0;
    wheel.longitudinal_coefficient = 1.0;
}

/// Basis of the contact patch. The front wheels follow the steering, the rear wheels the body.
fn patch_basis(p: &Parts, i: usize) -> Mat {
    let normal = p.body.points[i].normal;
    if i <= 1 {
        let heading = (r(p.wheel(i).steer_angle) + p.body.heading).s();
        Mat::from_up_heading(normal, heading)
    } else {
        let right = normal.cross(p.body.state.attitude[0].forward);
        Mat {
            right,
            up: normal,
            forward: right.cross(normal),
            pos: Vec3::ZERO,
        }
    }
}

/// 0x4ff9d0: slip, coefficients and force of a wheel that touches the ground; adds the force to the body.
fn tyre_force(p: &mut Parts, i: usize) {
    let basis = patch_basis(p, i);
    let (tyre, id) = (p.tyre(i), p.tyre_id(i));
    let inverse_dt = p.clock.inverse_substep;
    let mass = p.body.mass;
    let load = (r(p.wheel(i).spring[0]) * INVERSE_GRAVITY + tyre.mass).s();
    p.wheel_mut(i).basis = basis;
    if load <= 0.0 {
        let wheel = p.wheel_mut(i);
        no_force(wheel);
        wheel.relaxed = Vec3::ZERO;
        return;
    }

    // velocity of the contact point, with the arm from the model origin
    let point = p.body.points[i].world;
    let v = p.body.state.velocity[0].plus(point.cross(p.body.w_world));
    let speed = v.length().s();
    let u = if speed > 0.0 { v.over(speed) } else { v };
    let rolling = (r(p.wheel(i).rpm) * (1.0f32 / 60.0) * tyre.radius * std::f32::consts::TAU).s();
    let along = v.dot(basis.forward).s();
    let slip = if along == 0.0 {
        20.0
    } else {
        ((Real::ONE - (r(rolling) / along).abs()) * 100.0f32).s()
    };
    let slip = slip.abs().clamp(0.0, 100.0);
    let direction = if rolling > along { -1.0f32 } else { 1.0 };

    let mut fy = grip(p, i, load);
    p.wheel_mut(i).grip_force = fy;
    let number = p.wheel(i).grip;
    let mut fx = if number > 0.0 {
        (r(fy) / number * tyre.road_grip).s()
    } else {
        fy
    };
    if p.model.boost > 0.0 {
        let ai = p.car.control == control::AI_ACTIVE;
        fy = (r(fy) * 1.25f32).s();
        fx = (r(fx) * 2.0f32).s();
        fy = (r(fy) * if ai { 1.5f32 } else { 1.25 }).s();
    }

    // (0.4 v)^4: share of the tyre model against the force that stops the contact, 1 from 2.5 m/s
    let q = r(speed) * 0.4f32;
    let q = q * q.s();
    let t = r((q * q.s()).s()).clamp(0.0, 1.0).s();

    let cos = basis.forward.dot(u).s().abs().min(1.0);
    let side = sgn(basis.right.dot(u));
    let angle = r(cos).acos().s();
    let signed_cos = (r(cos) * side).s();
    let signed_slip = (r(direction) * slip).s();
    let cx = longitudinal(p, id, slip, angle).s();
    let cy = lateral(p, id, slip, angle);
    let mut x = (cy * side * fy).s();
    let mut z = (r(cx) * direction * fx).s();
    let cy = cy.s();

    // the lateral force follows with the distance rolled
    let relaxation = p.setup.relaxation_length;
    let wheel = p.wheel_mut(i);
    if r(wheel.rpm).abs() > 60.0 && relaxation != 0.0 {
        let last = wheel.relaxed.x;
        let mut k = (r(wheel.angle_step) * 0.159_154_94f32 * relaxation).abs().s();
        if last.abs() > x.abs() {
            k = (r(k) * 5.0f32).s();
        }
        x = ((r(x) - last) * k.min(1.0) + last).s();
        wheel.relaxed.x = x;
    } else {
        wheel.relaxed.x = 0.0;
    }

    let creep = (t < 1.0).then(|| {
        let c = longitudinal(p, id, slip, 0.0).s();
        let x = (v.dot(basis.right) * inverse_dt * mass * 0.25f32).s();
        let k = ((r(rolling) - along).abs() * inverse_dt).s();
        let z = (r(c) * direction * (r(k) * mass).s()).s();
        (c, x, z)
    });
    let max_lateral = (lateral(p, id, slip, REFERENCE_ANGLE) * fy).s();
    let max_longitudinal = (longitudinal(p, id, REFERENCE_SLIP, angle) * fx).s();

    let wheel = p.wheel_mut(i);
    wheel.max_lateral = max_lateral;
    wheel.max_longitudinal = max_longitudinal;
    wheel.slip = slip;
    if let Some((c0, x0, z0)) = creep {
        let mix = |a: f32, b: f32| ((r(b) - a) * t + a).s();
        x = mix(x0, x);
        z = mix(z0, z);
        wheel.applied = vec3(x0, 0.0, 0.0).lerp(wheel.relaxed, t);
        wheel.lateral_coefficient = mix(0.0, cy);
        wheel.longitudinal_coefficient = mix(c0, cx);
        wheel.raw_slip_angle = mix(0.0, signed_cos);
        wheel.slip_angle = mix(0.0, angle);
        wheel.raw_slip = mix(signed_slip, signed_slip);
    } else {
        wheel.applied = wheel.relaxed;
        wheel.lateral_coefficient = cy;
        wheel.longitudinal_coefficient = cx;
        wheel.raw_slip_angle = signed_cos;
        wheel.slip_angle = angle;
        wheel.raw_slip = signed_slip;
    }
    wheel.force = basis.rotate(vec3(x, 0.0, z));

    // no more than stops the car (or the wheel) within the substep
    let spinning = r((r(wheel.rpm).abs() * (1.0f32 / 300.0)).s()).clamp(0.0, 1.0);
    let excess = r(rolling) - along;
    let limit_x = fy.min((basis.right.dot(v) * load * inverse_dt).abs().s());
    let limit_z = fx.min((excess * load * inverse_dt).abs().s());
    let limit_wheel = (excess * tyre.mass * inverse_dt).abs().s();
    let limit_wheel = limit_z.min(((spinning * 2.0f32 + 1.0f32) * limit_wheel * tyre.radius).s());
    let x = r(x).clamp(-limit_x, limit_x).s();
    let z = r(z).clamp(-limit_z, limit_z).s();
    let reaction = r(z).clamp(-limit_wheel, limit_wheel).s();
    wheel.applied.z = (r(reaction) + (r(z) - reaction) * spinning).s();
    let force = basis.rotate(vec3(x, 0.0, z));

    // with speed the point of attack rises to 0.9 of the centre of gravity and moves inwards
    let k = r((r(p.slot.speed).abs() / FULL_SHIFT_SPEED).s()).clamp(0.0, 1.0).s();
    let rise = (r((r(0.9) * p.body.cg.y).s()) * k).s();
    let inwards = (r(k) * (r(tyre.radius) * 0.5f32 * sgn(p.body.points[i].position[0].x)).s()).s();
    let attitude = p.body.state.attitude[0];
    let at = point
        .plus_scaled(attitude.up, r(rise))
        .plus_scaled(attitude.right, r(-inwards));
    p.body.add_force(at, force, -1.0);
}

/// 0x502760, wheel part: contact test, suspension state and tyre force (0x4ff9d0) of the four wheels. Runs after
/// the body points of the car.
pub fn wheels_on_ground(w: &mut World, car: CarId) {
    let p = &mut parts(w, car);
    // all contacts are tested before the first force acts
    let position = *p.body.state.position[0];
    let gap = |a: f32, b: f32, g: f32| (r((r(a) + b).s()) - g).s();
    for i in 0..4 {
        let depth = p.tyre(i).grip_depth;
        let point = &mut p.body.points[i];
        point.wheel.as_mut().expect(NO_WHEEL).force = Vec3::ZERO;
        let (at, ground) = (point.world, point.ground);
        let d = vec3(
            // the first sum is not stored
            (r(position.x) + at.x - ground.x).s(),
            gap(position.y, at.y, ground.y),
            gap(position.z, at.z, ground.z),
        );
        point.grounded = u8::from(d.dot(point.normal) <= depth);
        p.body.touching += point.grounded;
    }
    for i in 0..4 {
        if p.body.points[i].grounded == 0 {
            let wheel = p.wheel_mut(i);
            no_force(wheel);
            wheel.friction = 0.0;
            continue;
        }
        push_wheel_up(p, i, position);
        tyre_force(p, i);
    }
}

/// The part of 0x502760 that lifts a wheel out of the ground: into all integrator stages at once.
fn push_wheel_up(p: &mut Parts, i: usize, position: Vec3) {
    let attitude = p.body.state.attitude[0];
    let point = &p.body.points[i];
    let depth = point.ground.minus(position.plus(point.world)).dot(point.normal).s();
    let tilt = attitude.unrotate(point.normal).x;
    let depth = ((Real::ONE - r(tilt).abs()) * depth).s();
    if depth <= 0.0 {
        return;
    }
    let arm = point.world.minus(p.body.cg_world);
    let v = p.body.state.velocity[0].plus(arm.cross(p.body.w_world));
    let rise = (r((r(depth) * p.clock.inverse_substep).s()) - attitude.up.dot(v)).s();
    let a = super::axle(i);
    let (damping, moe, inverse_length) = (
        p.setup.damping[a],
        p.setup.spring_moe[a],
        p.setup.inverse_natural_length[a],
    );
    let point = &mut p.body.points[i];
    let wheel = point.wheel.as_mut().expect(NO_WHEEL);
    for s in 0..crate::world::body::STAGES {
        let y = &mut point.position[s].y;
        *y = (r(*y) + depth).s();
        if rise > wheel.velocity[s] {
            wheel.velocity[s] = rise;
        }
        wheel.acceleration[s] = 0.0;
        wheel.damper[s] = (r(damping) * wheel.velocity[s]).s();
        wheel.spring[s] = (-((r(wheel.deflection[s]) + depth) * moe) * inverse_length).s();
    }
}

/// 0x5077f0: height of a wheel above its ground line, m along the normal: the bump of the surface less the sink. The
/// result stays on the stack. Runs in the ground query of each substep, for wheels only.
pub fn surface_bump(w: &mut World, car: CarId, wheel: usize) -> Real {
    let p = &mut parts(w, car);
    let surface = p.surface(wheel);
    let point = &mut p.body.points[wheel];
    point.surface_time = (r(p.clock.substep) + point.surface_time).s();
    let mut sink = surface.sink;
    if sink != 0.0 {
        sink = (r(point.surface_time).clamp(0.0, 0.5) * 2.0f32 * sink).s();
    }
    let amplitude = surface.bump_amplitude;
    let sink = r(sink).clamp(-amplitude, amplitude);
    let angle = point.wheel.as_ref().expect(NO_WHEEL).angle;
    let bump = (r(surface.bump_frequency) * angle).sin() * amplitude;
    point.bump = bump.s();
    bump - sink
}

/// 0x511d30: grip numbers of a human car, every substep, but with the length of the tick.
///
/// Full lock lets the rear grip fall towards 0.75, a released throttle gives the front 8 % more.
pub fn grip_factors(w: &mut World, car: CarId) {
    let offroad = w.flow.terrain == OFFROAD;
    let p = &mut parts(w, car);
    let (front, rear) = (p.tyre(1), p.tyre(2));
    let number = if offroad { rear.offroad_grip } else { rear.road_grip };
    let full = ((Real::ONE + p.wheel(2).extra_grip) * number).s();
    let now = p.wheel(2).grip;
    let (steer, throttle) = (p.model.steer, p.model.throttle);
    const PEDAL: f32 = 0.6;
    let share = (r(PEDAL) * throttle + (Real::ONE - PEDAL)) * r(steer).abs();
    let target = r(full) - share * (r(now) - r(0.5) * full);
    let mut rate = if target < full { 0.75f32 } else { 1.25 };
    let mut target = target.s();
    let sideways = p.body.state.velocity[0].dot(p.body.state.attitude[0].right).s();
    if steer == 0.0 {
        // the rate stands where a speed was meant: always 1.025
        let more = r((r(rate) / 50.0f32).s()).clamp(0.0, 0.25);
        target = ((Real::ONE + more) * full).s();
        rate = 1.25;
    } else if r(steer) * sideways > 0.0 && steer.abs() > 0.05 {
        target = full;
        rate = 0.1;
    }
    let change = ((r(target) - now) * rate).s();
    let rear_grip = (r(p.clock.model_dt) * change + now).s();
    let front_grip = (((Real::ONE - throttle) * 0.08f32 + 1.0f32) * front.road_grip).s();
    for (i, grip) in [front_grip, front_grip, rear_grip, rear_grip].into_iter().enumerate() {
        p.wheel_mut(i).grip = grip;
    }
}

/// 0x4de8b0: grip numbers of an AI car, once, when its driver is made.
pub fn ai_grip(w: &mut World, car: CarId) {
    let offroad = w.flow.terrain == OFFROAD;
    let p = &mut parts(w, car);
    let record = &p.db.cars[p.car.record.expect("a car has a record").i()];
    for i in 0..4 {
        let tyre = &p.db.tyres[record.tyres[super::axle(i)].expect("a car has tyres").i()];
        p.wheel_mut(i).grip = if offroad { tyre.offroad_grip } else { tyre.road_grip };
    }
}

/// 0x510b50: skid state for effects and sound: 2 above 25 % slip, 1 above 45 degrees, 3 above 49.5 degrees, later
/// tests win. A wheel in the air reports 3 at speed: readers test the contact themselves.
pub fn skid_state(w: &mut World, car: CarId) {
    let p = &mut parts(w, car);
    let fast = p.slot.speed.abs() > 5.0;
    for i in 0..4 {
        let wheel = p.wheel(i);
        let mut state = 0;
        if wheel.rpm.abs() > 300.0 || fast {
            let slip = r((r(wheel.slip) * 0.01f32).s()).clamp(0.0, 1.0);
            let angle = r((r(wheel.slip_angle) * DEGREES * (1.0f32 / 90.0)).s()).clamp(0.0, 1.0);
            if slip > 0.25 {
                state = 2;
            }
            if angle > 0.5 {
                state = 1;
            }
            if angle > 0.55 {
                state = 3;
            }
        }
        p.slot.skid[i] = state;
    }
}
