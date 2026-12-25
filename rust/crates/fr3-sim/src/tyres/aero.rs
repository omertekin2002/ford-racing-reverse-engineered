//! Slipstream, aerodynamic forces and damping of the rotation. The surfaces themselves, with the spoilers at the angles
//! of the setup (0x512900), come from the database loader (`fr3_formats::data::cars`).

use super::parts;
use crate::modes;
use crate::world::car::control;
use crate::world::race::event;
use crate::world::{CarId, Subject, World};
use fr3_base::{Real, Vec3, r, vec::vec3};

/// System state while the cars settle before a race.
const SETTLING: i32 = 5;

/// 0x4e8a40: metres to the right of the centre line, on the stack.
fn lateral(w: &World, car: CarId) -> Real {
    let c = &w.cars[car.i()];
    r(c.line_distance) + c.line_offset
}

/// 0x4e8b10: how far `other` is ahead of `car` along the lap, 0..length, m.
fn distance_ahead(w: &World, car: CarId, other: CarId) -> f32 {
    let length = w.line.length;
    let mut d = (r(w.cars[other.i()].progress) - w.cars[car.i()].progress) * length;
    let mut v = d.s();
    if d > length {
        d = r(v);
        while d > length {
            d = d - length;
        }
        v = d.s();
    }
    if v < 0.0 {
        v = (r(v) + length).s();
    }
    v
}

/// The slipstream of the nearest car ahead that is close and in line: 1 up to 22.5 m, 0 at 45 m; 0 at 2 m to the side.
fn slipstream(w: &World, car: CarId) -> Option<(CarId, f32)> {
    const RANGE: f32 = 45.0;
    let own = lateral(w, car).s();
    // the list runs by lap fraction; there is no wrap at the line
    let at = w.car_order.iter().position(|&c| c == car)?;
    for &other in w.car_order[..at].iter().rev() {
        if w.cars[other.i()].progress <= w.cars[car.i()].progress {
            continue;
        }
        let gap = distance_ahead(w, car, other);
        if gap >= RANGE {
            continue;
        }
        let aside = (lateral(w, other) - own).abs();
        if aside > 2.0 {
            continue;
        }
        let near = if gap > 22.5 {
            let far = r(((r(gap) - 22.5f32) * 0.044_444_446f32).s()).clamp(0.0, 1.0);
            (Real::ONE - far).s()
        } else {
            1.0
        };
        let off = (r(aside.s()) * 0.5f32).s();
        let line = r((Real::ONE - off).s()).clamp(0.0, 1.0);
        return Some((other, (r(near) * line).s()));
    }
    None
}

/// 0x511290, once per tick: slipstream, which only counts for the rules (event 12), and the forces on the aerodynamic
/// surfaces of the body. They are the only drag and downforce of the air.
pub fn slipstream_and_aero(w: &mut World, car: CarId) {
    let found = slipstream(w, car);
    w.models[car.i()].slipstream = found.map_or(0.0, |(_, strength)| strength);
    if let Some((other, strength)) = found
        && w.clock.system_state != SETTLING
        && matches!(w.cars[car.i()].control, control::PLAYER_ACTIVE | control::AI_ACTIVE)
        && strength > 0.0
        && w.body(car).active != 0
    {
        modes::send(w, event::DRAFT, Subject::Car(car), Subject::Car(other), strength);
    }

    let p = &mut parts(w, car);
    let ratio = p.tick_ratio().s();
    let attitude = p.body.state.attitude[0];
    let mut air = p.slot.wind.minus(*p.body.state.velocity[0]);
    let speed = air.length().s();
    if speed > 0.0 {
        air = air.over(speed);
    }
    let pressure = (r(speed) * speed * 0.5f32).s();
    let flow = attitude.unrotate(air);
    let record = &p.db.bodies[p.slot.body_record.expect("a car has a body record").i()];
    let (drag, lift) = (record.drag_factor, record.downforce_factor);
    for panel in &record.aerofoils {
        let facing = panel.normal.dot(flow).s();
        if facing >= 0.0 {
            continue;
        }
        let part = |factor: f32, n: f32| (r(factor) * pressure * facing * panel.area * n).s();
        let force = vec3(
            part(drag, panel.normal.x),
            part(lift, panel.normal.y),
            part(drag, panel.normal.z),
        );
        let centre = panel.w1.lerp(panel.p3, 0.5);
        p.body.add_force(attitude.rotate(centre), attitude.rotate(force), ratio);
    }
}

/// 0x4fdbf0, first part: damping of the rotation in the next substep. It grows with speed and with the rate of turn,
/// and that about the vertical axis doubles while the driver counter-steers.
///
/// The second part of the function, the push of flowing water, has no effect: its forces are cleared at once.
pub fn angular_damping(w: &mut World, car: CarId) {
    const STANDING: Vec3 = vec3(0.85, 1.5, 1.25);
    const FAST: Vec3 = vec3(1.75, 3.1, 2.75);
    let p = &mut parts(w, car);
    if p.slot.flags[1] == 0 {
        return;
    }
    let t = r((r(p.car.speed) / 60.0f32).s()).clamp(0.0, 1.0).s();
    let turn = p.body.state.angular_velocity[0].map(|x| (r(x).abs() * t).s());
    let mut damping = STANDING.lerp(FAST, t).plus(turn);
    if p.model.flags & 1 != 0 && p.body.w_world.y != 0.0 {
        damping.y = (r(damping.y) + r(damping.y).clamp(-100.0, 100.0)).s();
    }
    p.body.angular_damping = damping;
}
