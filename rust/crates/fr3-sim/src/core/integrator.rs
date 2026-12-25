//! The integrator (`physics-core.md` 5, 6.1). Forces are computed once per substep and held over the four stages of a car; only damping and the
//! turning of the torque into body axes follow the stages.

use super::{body_mut, kind};
use crate::tyres;
use crate::world::race::race_state;
use crate::world::{Body, BodyId, CarId, GRAVITY, World};
use fr3_base::mem::Cell16;

use fr3_base::{Mat, Real, Vec3, r, vec3};

/// 0x4ff090: one substep of a car.
pub(super) fn step_car(w: &mut World, car: CarId, dt: f32) {
    let id = BodyId::new(car.i());
    let half = (r(dt) * 0.5).s();
    let sixth = (r(dt) * f32::from_bits(0x3e2a_aaab)).s();

    let body = body_mut(w, id);
    let old = body.cg_world;
    gravity(body);
    springs(body);
    let s = &mut body.state;
    s.force = [s.force[0]; 5];
    s.torque = [s.torque[0]; 5];
    // stage evaluated, step to the next one
    for (stage, h) in [half, half, dt, dt].into_iter().enumerate() {
        tyres::spring_stage(w, car, stage, h);
        damping(body_mut(w, id), stage);
        tyres::wheel_stage(w, car, stage, stage + 1, h);
        let body = body_mut(w, id);
        car_stage(body, stage, h);
        body.update_spin(stage + 1);
    }

    let (state, demo) = (w.flow.race_state, w.clock.attract_demo != 0);
    let body = body_mut(w, id);
    body.next_free_force = 0;
    combine_stages(body, sixth, state, demo);
    tyres::travel_limits(w, car);
    recentre(body_mut(w, id), old);
}

/// 0x4ff7d0: one substep of another body, semi-implicit Euler.
pub(super) fn step_prop(body: &mut Body, dt: f32) {
    let old = body.cg_world;
    gravity(body);
    damping(body, 0);

    let s = &mut body.state;
    let mut velocity = [Real::ZERO; 3];
    let axis = |v: Vec3, i: usize| [v.x, v.y, v.z][i];
    for (i, v) in velocity.iter_mut().enumerate() {
        let a = (r(axis(*s.force[0], i)) * body.inverse_mass).s();
        *s.acceleration[0].axis_mut(i) = a;
        *v = r(a) * dt + axis(*s.velocity[0], i);
    }
    *s.velocity[0] = vec3(velocity[0].s(), velocity[1].s(), velocity[2].s());
    for (i, v) in velocity.into_iter().enumerate() {
        let x = s.position[0].axis_mut(i);
        *x = (v * dt + *x).s();
    }
    turn(s, 0, 0, dt);
    let torque = s.attitude[0].unrotate(*s.torque[0]);
    *s.angular_momentum[0] = s.angular_momentum[0].plus_scaled(torque, r(dt));

    body.next_free_force = 0;
    body.delta = *s.velocity[0];
    s.attitude[0] = s.attitude[0].orthonormalised();
    body.update_spin(0);
    recentre(body, old);
}

/// The three components of a cell by number.
trait Axis {
    fn axis_mut(&mut self, i: usize) -> &mut f32;
}

impl Axis for Cell16 {
    fn axis_mut(&mut self, i: usize) -> &mut f32 {
        [&mut self.0.x, &mut self.0.y, &mut self.0.z]
            .into_iter()
            .nth(i)
            .expect("three axes")
    }
}

/// 0x4fe210, first part.
fn gravity(body: &mut Body) {
    let weight = (r(GRAVITY) * body.mass).s();
    body.add_force(body.cg_world, vec3(0.0, -1.0, 0.0), weight);
}

/// 0x4fe210, second part: the springs push the body along its up axis where the wheels stand.
fn springs(body: &mut Body) {
    debug_assert_eq!(body.kind, kind::CAR);
    let m = body.state.attitude[0];
    for i in 0..4 {
        let p = &body.points[i];
        let Some(wheel) = &p.wheel else { continue };
        let k = (r(wheel.damper[0]) + wheel.spring[0]).s();
        if p.grounded == 0 && k >= 0.0 {
            continue;
        }
        let point = m.rotate(vec3(wheel.anchor.x, p.position[0].y, p.position[0].z));
        let load = (m.up.dot(p.normal) * k).s();
        body.add_force(point, m.up, load);
    }
}

/// 0x4fe520: linear and angular damping of a stage. The spin is the latched one in every stage.
fn damping(body: &mut Body, stage: usize) {
    let s = &mut body.state;
    let k = -(r(body.linear_damping) * body.mass);
    *s.force[stage] = s.force[stage].plus_scaled(*s.velocity[stage], k);
    let resist = body
        .angular_damping
        .zip(body.w_world, |c, w| (r(c) * body.mass * w).s());
    *s.torque[stage] = s.torque[stage].minus(resist);
}

/// 0x4fe7a0: evaluates stage `s` and writes stage `s + 1`, always from the state of stage 0.
fn car_stage(body: &mut Body, s: usize, h: f32) {
    let (st, n) = (&mut body.state, s + 1);
    let a = st.force[s].times(r(body.inverse_mass));
    *st.acceleration[s] = a;
    *st.velocity[n] = st.velocity[0].plus_scaled(a, r(h));
    *st.position[n] = st.position[0].plus_scaled(*st.velocity[s], r(h));
    turn(st, s, n, h);
    let torque = st.attitude[s].unrotate(*st.torque[s]);
    *st.angular_momentum[n] = st.angular_momentum[0].plus_scaled(torque, r(h));
}

/// Attitude of stage `n` from the spin of stage `s`. It is not made orthonormal here.
fn turn(st: &mut crate::world::BodyState, s: usize, n: usize, h: f32) {
    let d = Mat::skew(*st.angular_velocity[s]).times(&st.attitude[s]);
    let m = st.attitude[0];
    set_rows(&mut st.delta_attitude[n], &d);
    let rows = Mat {
        right: m.right.plus_scaled(d.right, r(h)),
        up: m.up.plus_scaled(d.up, r(h)),
        forward: m.forward.plus_scaled(d.forward, r(h)),
        pos: Vec3::ZERO,
    };
    set_rows(&mut st.attitude[n], &rows);
}

/// Writes the three rows of a rotation and leaves the unused fourth one alone.
fn set_rows(m: &mut Mat, rows: &Mat) {
    *m = Mat { pos: m.pos, ..*rows };
}

/// `d + (k0 + 2 (k1 + k2) + k3) * h6` with the stores of 0x4f9be0, which differ from axis to axis.
fn combine(d: Vec3, k: [Vec3; 4], h6: f32) -> Vec3 {
    let sum = |a: f32, b: f32, c: f32| (r(b) + c) * 2.0 + a;
    let [k0, k1, k2, k3] = k;
    vec3(
        ((sum(k0.x, k1.x, k2.x) + k3.x) * h6 + d.x).s(),
        ((r(sum(k0.y, k1.y, k2.y).s()) + k3.y) * h6 + d.y).s(),
        (h6 * (sum(k0.z, k1.z, k2.z) + k3.z) + d.z).s(),
    )
}

/// The end of 0x4ff090: velocity, position, attitude and momentum from the four stages, in this order.
fn combine_stages(body: &mut Body, h6: f32, state: i32, demo: bool) {
    let first = |c: &[Cell16; 5]| [c[0].0, c[1].0, c[2].0, c[3].0];
    let s = &mut body.state;
    *s.velocity[0] = combine(*s.velocity[0], first(&s.acceleration), h6);
    // the first velocity of the sum is already the new one
    let mut delta = combine(Vec3::ZERO, first(&s.velocity), h6);
    if state == race_state::LOADING && !demo {
        delta.x = 0.0;
        delta.z = 0.0;
    }
    body.delta = delta;
    if state == race_state::PRE_RACE {
        // held on the grid
        for wheel in body.points.iter_mut().filter_map(|p| p.wheel.as_mut()) {
            wheel.rpm = 0.0;
        }
    } else {
        *s.position[0] = delta.plus(*s.position[0]);
    }

    let row = |i: usize| [1, 2, 3, 4].map(|n| s.delta_attitude[n].row(i));
    let m = s.attitude[0];
    let m = Mat {
        right: combine(m.right, row(0), h6),
        up: combine(m.up, row(1), h6),
        forward: combine(m.forward, row(2), h6),
        pos: m.pos,
    };
    let momentum = combine(m.rotate(*s.angular_momentum[0]), first(&s.torque), h6);
    *s.angular_momentum[0] = m.unrotate(momentum);
    s.attitude[0] = m.orthonormalised();
    body.update_spin(0);
}

/// The centre of gravity, not the origin, follows the integrated path: `old` is its offset at the start.
fn recentre(body: &mut Body, old: Vec3) {
    let s = &mut body.state;
    let now = s.attitude[0].rotate(body.cg);
    *s.position[0] = s.position[0].plus(old).minus(now);
}

impl Body {
    /// 0x4ff910: "world" inverse inertia of a stage and its angular velocity, which always uses the tensor of stage 0.
    pub(super) fn update_spin(&mut self, stage: usize) {
        let s = &mut self.state;
        let m = s.attitude[stage];
        let inverse = m.times_transposed(&s.inverse_inertia.times(&m));
        set_rows(&mut s.inverse_world_inertia[stage], &inverse);
        *s.angular_velocity[stage] = s.inverse_world_inertia[0].rotate(*s.angular_momentum[stage]);
    }
}
