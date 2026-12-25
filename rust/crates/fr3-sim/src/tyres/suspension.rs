//! Springs and dampers in the integrator, travel limits, camber, anti-roll bars, contact points across.

use super::{DEGREES, NO_WHEEL, axle, feedback, inherited, parts, table_lerp};
use crate::world::{CarId, GRAVITY, World};
use fr3_base::num::sgn;
use fr3_base::{Real, r, vec::vec3};

/// The hubs of the car model are raised by this much when the wheels are made (0x50c5e0); the wishbones hang from the
/// authored height.
pub(crate) const HUB_RAISE: f32 = 0.3;

/// 0x500990: spring, damper and deflection of all wheels for stage `s`, `h` = length of the step that led to it.
pub fn spring_stage(w: &mut World, car: CarId, s: usize, h: f32) {
    let p = &mut parts(w, car);
    let inverse_h = (Real::ONE / h).s();
    let up = p.body.state.attitude[0].up.y;
    for i in 0..4 {
        let a = axle(i);
        let tyre = p.tyre(i);
        let point = &mut p.body.points[i];
        let wheel = point.wheel.as_mut().expect(NO_WHEEL);
        let old = wheel.deflection[s];
        let length = (r(wheel.anchor.y) - point.position[s].y).s();
        let x = (r(length) - p.setup.natural_length[a]).s();
        wheel.deflection[s] = x;
        wheel.delta_deflection = (r(old) - x).s();
        let mut spring = (-(r(p.setup.spring_moe[a]) * x) * p.setup.inverse_natural_length[a]).s();
        if point.grounded == 0 {
            spring = (r(tyre.mass) * GRAVITY * up + spring).s();
        }
        wheel.spring[s] = spring;
        wheel.damper[s] = (r(wheel.delta_deflection) * inverse_h * p.setup.damping[a]).s();
    }
}

/// 0x4fed90: movement of all wheels in one integrator stage, `h` long: evaluated at stage `s` from the start values
/// (stage 0), written to stage `n`. Spring and damper are the mean of two implicit steps.
pub fn wheel_stage(w: &mut World, car: CarId, s: usize, n: usize, h: f32) {
    let p = &mut parts(w, car);
    let third = (r(h) * 0.333f32).s();
    for i in 0..4 {
        let a = axle(i);
        let inverse_mass = p.tyre(i).inverse_mass;
        let (moe, damping) = (p.setup.spring_moe[a], p.setup.damping[a]);
        let inverse_length = p.setup.inverse_natural_length[a];
        let point = &mut p.body.points[i];
        let wheel = point.wheel.as_mut().expect(NO_WHEEL);
        let x = r(wheel.deflection[s]);
        let force = |z: f32| -((x + z) * moe) * inverse_length;

        let v1 = (r(-wheel.spring[0]) - wheel.damper[0]) * inverse_mass * third + wheel.velocity[0];
        let z1 = (v1 * third).s();
        let v1 = v1.s();
        let (spring1, damper1) = (force(z1), r(damping) * v1);
        let v2 = (-spring1 - damper1.s()) * inverse_mass * third + v1;
        let z2 = (third * v2 + z1).s();
        let spring = (force(z2) + spring1.s()).s();
        let damper = (r(damping) * v2.s() + damper1.s()).s();
        let (spring, damper) = ((r(spring) * 0.5f32).s(), (0.5 * r(damper)).s());
        wheel.spring[s] = spring;
        wheel.damper[s] = damper;
        let acceleration = ((r(-spring) - damper) * inverse_mass).s();
        wheel.acceleration[s] = acceleration;
        point.position[n].y = (r(wheel.velocity[s]) * h + point.position[0].y).s();
        wheel.velocity[n] = (r(h) * acceleration + wheel.velocity[0]).s();
    }
}

/// 0x4f9bc0: end value of a Runge-Kutta step from the values at its four stages.
fn combine(start: f32, k: &[f32; 5], sixth: f32) -> f32 {
    (((r(k[1]) + k[2]) * 2.0f32 + k[0] + k[3]) * sixth + start).s()
}

/// 0x4ff479 .. 0x4ff653, the end of the car integrator: height and speed of each wheel from the four stages, travel
/// limits, the push of a wheel at its upper stop on the body, and the bottom-out vibration. The attitude of the body
/// is already the new one, its position not yet corrected for the turn about the centre of gravity.
pub fn travel_limits(w: &mut World, car: CarId) {
    let location = w.flow.location;
    let player = w.drivers[car.i()].player;
    let p = &mut parts(w, car);
    let sixth = (r(p.clock.substep) * (1.0f32 / 6.0)).s();
    let up = p.body.state.attitude[0].up;
    let mut push = 0.0f32;
    let mut bottomed = false;
    for i in 0..4 {
        let a = axle(i);
        let diameter = r(p.tyre(i).radius) * 2.0f32;
        let point = &mut p.body.points[i];
        let wheel = point.wheel.as_mut().expect(NO_WHEEL);
        let y = combine(point.position[0].y, &wheel.velocity, sixth);
        wheel.velocity[0] = combine(wheel.velocity[0], &wheel.acceleration, sixth);
        let high = (r(p.setup.min_extension[a]) + diameter).s();
        let low = (diameter + p.setup.max_extension[a]).s();
        if y > high {
            let over = r(y) - high;
            bottomed |= over > 0.035f32;
            let mut over = (r(over.s()) * up.y).s();
            if up.y < 0.8 {
                over = 0.0;
            }
            if over > push {
                push = over;
            }
        }
        point.position[0].y = r(y).clamp(low, high).s();
    }
    let position = &mut p.body.state.position[0].0;
    *position = position.plus_scaled(up, r(push));
    if bottomed {
        feedback::bottom_out(w, car, location, player);
    }
}

/// 0x50e940: camber of all wheels from the double wishbones, and the camber thrust on the body. Once per tick.
pub fn camber(w: &mut World, car: CarId) {
    let p = &mut parts(w, car);
    let ratio = p.tick_ratio();
    let stored_ratio = ratio.s();
    let attitude = p.body.state.attitude[0];
    let forward = attitude.forward;
    for i in 0..4 {
        let a = axle(i);
        let tyre = p.tyre(i);
        let (upper, lower) = (p.setup.upper_tie[a], p.setup.lower_tie[a]);
        let (inner, outer) = (p.setup.inner_tie_spacing[a], p.setup.outer_tie_spacing[a]);
        let anchor = p.wheel(i).anchor;
        let (y, z) = (p.body.points[i].position[0].y, p.body.points[i].position[0].z);
        let half = r(0.5);
        let reach = (half * (r(upper) + lower)).s();
        // joints at the body, then at the hub
        let half_inner = r(inner) * half;
        let inner_up = vec3(anchor.x, ((r(-HUB_RAISE) + half_inner) + anchor.y).s(), anchor.z);
        let inner_low = vec3(anchor.x, ((r(-HUB_RAISE) - half_inner.s()) + anchor.y).s(), anchor.z);
        let outer_x = (r(sgn(anchor.x)) * reach + anchor.x).s();
        let half_outer = r(outer) * half;
        let across = (r(outer_x) - anchor.x).s();
        let along = (r(z) - anchor.z).s();
        let high = r((half_outer + tyre.radius + y).s()) - inner_up.y;
        let low = (r(tyre.radius) - half_outer + y) - inner_low.y;
        let upper_arm = vec3(across, high.s(), along).unit().times(upper);
        let lower_arm = vec3(across, low.s(), along).unit().times(lower);
        let hub = upper_arm.plus(inner_up).minus(inner_low).minus(lower_arm).unit();

        // the ground normal across the car
        let normal = p.body.points[i].normal;
        let k = normal.dot(forward).s();
        let normal = normal.plus_scaled(forward, r(-k)).unit();
        let axis = attitude.rotate(hub);
        let camber = (r(hub.y).clamp(-1.0, 1.0).acos() * -sgn(axis.dot(attitude.right))).s();
        let cos = r(axis.dot(normal).s()).clamp(-1.0, 1.0).s();
        let angle = r(cos).acos().s();
        let side = sgn(axis.dot(normal.cross(forward)));
        let ground_camber = (r(side) * angle).s();
        let wheel = p.wheel_mut(i);
        wheel.camber = camber;
        wheel.ground_camber_cos = (r(side) * cos).s();
        wheel.ground_camber = ground_camber;

        let grip = wheel.grip_force;
        let right = wheel.basis.right;
        let table = inherited(p.db, p.tyre_id(i), |t| t.camber_thrust.as_deref());
        let thrust = (table_lerp(table, ((r(ground_camber) * DEGREES).abs() * 0.1f32).s()) * side).s();
        let thrust = (r(grip) * 0.02f32 * thrust).s();
        if p.body.points[i].grounded != 0 {
            // the ratio of tick and substep twice, as the original has it
            let force = (ratio * (r(thrust) * stored_ratio).s()).s();
            let at = p.body.points[i].world;
            p.body.add_force(at, right, force);
        }
    }
}

/// 0x50f100: anti-roll bars and anti-dive, once per tick: forces at the hubs along the body's up axis. The load of the
/// tyres does not change. Both sides use the first anti-dive value.
pub fn anti_roll(w: &mut World, car: CarId) {
    let p = &mut parts(w, car);
    let ratio = p.tick_ratio().s();
    let up = p.body.state.attitude[0].up;
    let (roll, dive) = (p.setup.anti_roll, p.setup.anti_dive[0]);
    for (i, j, stiffness) in [(0, 1, roll[0]), (2, 3, roll[1]), (0, 2, dive), (1, 3, dive)] {
        let difference = (r(p.wheel(i).spring[0]) - p.wheel(j).spring[0]) * 0.5f32;
        let force = r(stiffness) * 0.001f32 * difference;
        let (at_i, at_j) = (p.wheel(i).anchor_world, p.wheel(j).anchor_world);
        p.body.add_force(at_i, up, (force * ratio).s());
        p.body.add_force(at_j, up, (r((-force).s()) * ratio).s());
    }
}

/// 0x5101d0: lateral position of the contact points, once per tick: 0.4 tyre widths outside of the hub.
pub fn wheel_offsets(w: &mut World, car: CarId) {
    let p = &mut parts(w, car);
    for i in 0..4 {
        let (x, width) = (p.wheel(i).anchor.x, p.tyre(i).width);
        p.body.points[i].position[0].x = (r(sgn(x)) * 0.5f32 * width * 0.8f32 + x).s();
    }
}
