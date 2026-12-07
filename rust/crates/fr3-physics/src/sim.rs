//! The per-step vehicle simulation, ported from `VehiclePhysics` in `engine/src/physics/vehiclePhysics.ts` with the
//! contact helpers of `engine/src/physics/collision.ts`: driving input and steering, the automatic gearbox, clutch,
//! engine and forced induction, the hill-start aid, the wheel contacts and suspension loads, the tyre forces, the
//! stability aid, the RK4 rigid-body integrator, barrier and ground-probe contacts, rollover recovery, and the wheel
//! spin with its brakes, differential and traction aids.
//!
//! [`Vehicle::step`] gives the same bits as TypeScript's `step` for the same car, options, track and inputs: every
//! expression keeps TypeScript's order of operations, the matrices round through `f32` where TypeScript stores them in
//! a `Float32Array`, and the `Math` functions are V8's ([`crate::jsmath`]). The test `tests/drive_oracle.rs` steps the
//! TypeScript and Rust cars side by side over scripted inputs.
//!
//! Not ported yet: car-to-car collisions (`collideWith`), and the track mesh behind [`Track`].

use std::f64::consts::{FRAC_1_SQRT_2, PI};

use fr3_formats::databases::{BrakeRecord, ControlRecord, GearboxFields, ResolvedCarConfig, SetupFields};
use fr3_formats::text::to_upper_case;

use crate::js::{clamp, js_max, js_min, lerp, pow, sign};
use crate::jsmath::{atan2, cos, hypot, sin, tan};
use crate::setup::{RPM_TO_RADIANS, TRACTION_RESERVE, VehicleOptions, VehicleSetup, WheelSetup};
use crate::track::{BarrierContact, GroundHit, Track, WorldSphere};
use crate::vehicle::{
    DEGREE, GRAVITY, MAX_PHYSICS_STEP, TyreCapacity, combined_slip, lookup_pairs, steering_target, tyre_capacity,
    wheel_rolling_resistance,
};

type Vec3 = [f64; 3];
type Quat = [f64; 4];
type Mat4 = [f32; 16];

/// Effective tyre horizontal force height blend toward the centre of mass (`tyreRollCenterBlend`).
const TYRE_ROLL_CENTER_BLEND: f64 = 0.45;
/// Driven-wheel slip ratio the traction aid holds (`tractionSlipTarget`).
const TRACTION_SLIP_TARGET: f64 = 0.12;
/// Stability aid yaw-rate damping, 1/s (`stabilityYawDamping`).
const STABILITY_YAW_DAMPING: f64 = 4.0;
/// Stability aid moment bound, as a share of weight times half-track (`stabilityMomentShare`).
const STABILITY_MOMENT_SHARE: f64 = 0.3;
/// Steepest ground a body probe rests on, cos 45° (`bodyProbeMinGroundUp`, `Math.SQRT1_2`).
const BODY_PROBE_MIN_GROUND_UP: f64 = FRAC_1_SQRT_2;
/// Tread-speed margin the traction aid always permits, m/s (`tractionLaunchMargin`).
const TRACTION_LAUNCH_MARGIN: f64 = 1.2;
/// Hill-start aid climb acceleration, in g (`hillStartAcceleration`).
const HILL_START_ACCELERATION: f64 = 0.15;
/// Upper bound of the hill-start aid's grip multiplier (`hillStartMaxGrip`).
const HILL_START_MAX_GRIP: f64 = 3.0;
/// Road speeds over which the hill-start aid fades out, m/s (`hillStartFadeSpeeds`).
const HILL_START_FADE_SPEEDS: [f64; 2] = [5.0, 10.0];
/// Auto-shift downshift hysteresis (`downshiftHysteresis`).
const DOWNSHIFT_HYSTERESIS: f64 = 0.82;
/// Minimum time in a gear between automatic shifts, s (`autoShiftDwell`).
const AUTO_SHIFT_DWELL: f64 = 0.6;
/// Peak pedal-braking force per unit tyre load (`brakeLoadLimit`).
const BRAKE_LOAD_LIMIT: f64 = 1.1;
/// `2 * Math.PI`.
const TAU: f64 = 2.0 * PI;
const WHEELS: [usize; 4] = [0, 1, 2, 3];

/// One frame's driving input (`DrivingInput`; the camera and pause fields do not reach the physics).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DrivingInput {
    pub throttle: f64,
    pub brake: f64,
    pub steer: f64,
    pub handbrake: bool,
    pub boost: bool,
    pub gear_up_pressed: bool,
    pub gear_down_pressed: bool,
    pub reset_pressed: bool,
    pub is_analog_steer: bool,
}

/// One wheel's visible state (`WheelPhysicsState`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelState {
    pub world_pos: Vec3,
    pub compression: f64,
    pub steer_angle: f64,
    pub spin_angle: f64,
    pub angular_vel: f64,
    /// Signed tread speed deficit, normalised to [-1, 1].
    pub slip_ratio: f64,
    pub slip_angle: f64,
    pub grounded: bool,
    /// The track's id for the surface name (0 for none).
    pub surface_name: u32,
}

/// The car's visible state (`CarPhysicsState`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarState {
    /// Body model origin, in world coordinates.
    pub position: Vec3,
    pub orientation: Quat,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub linear_velocity: Vec3,
    pub angular_velocity: Vec3,
    pub speed_mps: f64,
    pub speed_mph: f64,
    pub speed_kph: f64,
    pub rpm: f64,
    pub max_rpm: f64,
    pub redline_rpm: f64,
    pub induction_pressure: f64,
    pub turbo_speed: f64,
    pub gear: f64,
    pub throttle: f64,
    pub brake: f64,
    pub steer_angle_rad: f64,
    pub handbrake: bool,
    pub boost_charges: f64,
    pub boost_timer: f64,
    pub boost_active: bool,
    pub wheels: [WheelState; 4],
    pub last_impact_impulse: f64,
}

/// A wheel's suspension state that outlives a substep (`WheelRuntime`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelRuntime {
    pub length: f64,
    pub extension_speed: f64,
    pub lateral_force: f64,
}

/// The simulation's internal state, exposed for the oracle test (each field is the TypeScript private of that name).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Internals {
    pub auto_shift_timer: f64,
    pub clutch: f64,
    pub shift_remaining: f64,
    pub handbrake_amount: f64,
    pub launch_grip: f64,
    pub hill_hold: f64,
    pub boost_held: bool,
    pub fuel: f64,
    pub fuel_output: f64,
    pub engine_phase: f64,
    pub engine_load: f64,
    pub flipped_time: f64,
    pub rollover_recovery_count: u32,
    pub wheel_runtime: [WheelRuntime; 4],
}

#[derive(Clone, Copy, Debug, Default)]
struct RigidState {
    center: Vec3,
    velocity: Vec3,
    orientation: Quat,
    momentum: Vec3,
}

#[derive(Clone, Copy, Debug, Default)]
struct Pose {
    center: Vec3,
    origin: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    rotation: Mat4,
    velocity: Vec3,
    omega: Vec3,
}

#[derive(Clone, Copy, Debug, Default)]
struct Derivative {
    velocity: Vec3,
    acceleration: Vec3,
    spin: Quat,
    torque: Vec3,
}

#[derive(Clone, Copy, Debug, Default)]
struct WheelContact {
    position: Vec3,
    point: Vec3,
    normal: Vec3,
    compression: f64,
    spring: f64,
    suspension_force: f64,
    grounded: bool,
    surface_name: u32,
    friction: f64,
    rolling_drag: f64,
    road: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct TyreForce {
    force: Vec3,
    longitudinal: f64,
    lateral: f64,
    slip_ratio: f64,
    slip_angle: f64,
    forward_speed: f64,
    traction_limit: f64,
}

// Vector helpers with collision.ts's operation order.

#[inline(always)]
pub(crate) fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline(always)]
pub(crate) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline(always)]
pub(crate) fn scale(v: Vec3, s: f64) -> Vec3 {
    [v[0] * s, v[1] * s, v[2] * s]
}

#[inline(always)]
pub(crate) fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline(always)]
pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `normalizeInto(out, v, fallback)`.
#[inline(always)]
pub(crate) fn normalize(v: Vec3, fallback: Vec3) -> Vec3 {
    let length = hypot(v);
    if length > 1e-9 {
        scale(v, 1.0 / length)
    } else {
        fallback
    }
}

/// `transformDirection(m, direction)`: the matrix's `Float32Array` entries times the direction, in doubles.
#[inline(always)]
fn transform_direction(m: &Mat4, [x, y, z]: Vec3) -> Vec3 {
    let m = |i: usize| f64::from(m[i]);
    [
        m(0) * x + m(4) * y + m(8) * z,
        m(1) * x + m(5) * y + m(9) * z,
        m(2) * x + m(6) * y + m(10) * z,
    ]
}

/// `qNormalize`.
#[inline(always)]
fn q_normalize(q: Quat) -> Quat {
    let length = hypot(q);
    [q[0] / length, q[1] / length, q[2] / length, q[3] / length]
}

/// `mat4FromQuatTranslation(rotation, [0, 0, 0])`, stored as `f32`s.
fn mat4_from_quat(q: Quat) -> Mat4 {
    let [x, y, z, w] = q;
    let (xx, xy, xz) = (2.0 * x * x, 2.0 * x * y, 2.0 * x * z);
    let (yy, yz, zz) = (2.0 * y * y, 2.0 * y * z, 2.0 * z * z);
    let (wx, wy, wz) = (2.0 * w * x, 2.0 * w * y, 2.0 * w * z);
    [
        (1.0 - yy - zz) as f32,
        (xy + wz) as f32,
        (xz - wy) as f32,
        0.0,
        (xy - wz) as f32,
        (1.0 - xx - zz) as f32,
        (yz + wx) as f32,
        0.0,
        (xz + wy) as f32,
        (yz - wx) as f32,
        (1.0 - xx - yy) as f32,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

/// `quatMultiply(a, b)`.
#[inline(always)]
fn quat_multiply(a: Quat, b: Quat) -> Quat {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// `quatFromAxisAngle([0, 1, 0], radians)`.
fn quat_from_y_angle(radians: f64) -> Quat {
    let length = hypot([0.0, 1.0, 0.0]);
    let half = radians / 2.0;
    let scale = if length == 0.0 { 0.0 } else { sin(half) / length };
    [
        0.0 * scale,
        1.0 * scale,
        0.0 * scale,
        if length == 0.0 { 1.0 } else { cos(half) },
    ]
}

/// `wrapAngle`: radians wrapped to [-π, π), with -0 as +0.
pub(crate) fn wrap_angle(radians: f64) -> f64 {
    let wrapped = radians % TAU;
    if wrapped >= PI {
        return wrapped - TAU;
    }
    if wrapped < -PI {
        return wrapped + TAU;
    }
    if wrapped == 0.0 { 0.0 } else { wrapped }
}

/// JavaScript's `a || b` for numbers.
#[inline(always)]
fn or(a: f64, b: f64) -> f64 {
    if a == 0.0 || a.is_nan() { b } else { a }
}

/// `unsprungAcceleration`.
fn unsprung_acceleration(wheel: &WheelSetup, up_y: f64, length: f64, speed: f64) -> f64 {
    (wheel.spring * (wheel.natural - length) / wheel.natural - wheel.damper * speed) / wheel.mass + GRAVITY * up_y
}

/// `axleTraction`.
fn axle_traction(tyres: &[TyreForce; 4], contacts: &[WheelContact; 4], axle: usize) -> f64 {
    let (left, right) = (&tyres[axle * 2], &tyres[axle * 2 + 1]);
    let (left_grounded, right_grounded) = (contacts[axle * 2].grounded, contacts[axle * 2 + 1].grounded);
    if !left_grounded && !right_grounded {
        return f64::INFINITY;
    }
    let both = left_grounded && right_grounded;
    let only = if left_grounded { left } else { right };
    let speed = if both {
        js_max(left.forward_speed.abs(), right.forward_speed.abs())
    } else {
        only.forward_speed.abs()
    };
    let limit = if both {
        js_min(left.traction_limit, right.traction_limit)
    } else {
        only.traction_limit
    };
    limit * lerp(1.0, TRACTION_RESERVE, clamp((speed - 3.0) / 7.0, 0.0, 1.0))
}

/// `transferLoad`.
fn transfer_load(loads: &mut [f64; 4], contacts: &[WheelContact; 4], a: usize, b: usize, stiffness: f64) {
    let correction = (contacts[a].spring - contacts[b].spring) * stiffness * 0.0005;
    loads[a] += correction;
    loads[b] -= correction;
}

/// A car driven by the vehicle model (`VehiclePhysics`) over a [`Track`].
#[derive(Clone, Debug)]
pub struct Vehicle {
    pub setup: VehicleSetup,
    pub state: CarState,
    internals: Internals,
    inverse_inertia: Mat4,
    control: ControlRecord,
    brakes: BrakeRecord,
    setup_fields: SetupFields,
    gearbox: GearboxFields,
    aspiration: Option<String>,
    differential: Option<String>,
    downforce_factor: Option<f64>,
    contacts_buffer: Vec<BarrierContact>,
}

/// Why a car cannot be simulated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VehicleError {
    /// Even the raised inertia tensor is singular: TypeScript's constructor stores a `null` inverse and its first
    /// step throws.
    SingularInertia,
}

impl Vehicle {
    /// `new VehiclePhysics(config, track, { ...options, position, yaw })`: the car set down with its origin at
    /// `position`, heading `yaw`.
    pub fn new(
        config: &ResolvedCarConfig<'_>,
        options: VehicleOptions,
        track: &impl Track,
        position: Vec3,
        yaw: f64,
    ) -> Result<Self, VehicleError> {
        let setup = VehicleSetup::new(config, options);
        let inverse_inertia = setup.inverse_inertia.ok_or(VehicleError::SingularInertia)?;
        let max_rpm = setup.max_rpm;
        let state = CarState {
            position: [0.0; 3],
            orientation: [0.0, 0.0, 0.0, 1.0],
            forward: [0.0, 0.0, 1.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            linear_velocity: [0.0; 3],
            angular_velocity: [0.0; 3],
            speed_mps: 0.0,
            speed_mph: 0.0,
            speed_kph: 0.0,
            rpm: setup.idle_rpm,
            max_rpm,
            redline_rpm: setup.redline_rpm,
            induction_pressure: 0.0,
            turbo_speed: 0.0,
            gear: 1.0,
            throttle: 0.0,
            brake: 0.0,
            steer_angle_rad: 0.0,
            handbrake: false,
            boost_charges: 2.0,
            boost_timer: 0.0,
            boost_active: false,
            wheels: [WheelState::default(); 4],
            last_impact_impulse: 0.0,
        };
        let internals = Internals {
            launch_grip: 1.0,
            wheel_runtime: setup.wheels.map(|wheel| WheelRuntime {
                length: wheel.natural,
                extension_speed: 0.0,
                lateral_force: 0.0,
            }),
            ..Internals::default()
        };
        let mut vehicle = Vehicle {
            state,
            internals,
            inverse_inertia,
            control: config.control.clone(),
            brakes: config.brakes.clone(),
            setup_fields: config.setup.fields.clone(),
            gearbox: config.gearbox.fields.clone(),
            aspiration: config.engine.fields.aspiration_type.as_deref().map(to_upper_case),
            differential: config.gearbox.fields.diff_type.as_deref().map(to_upper_case),
            downforce_factor: config.body.fields.model_downforce_factor,
            contacts_buffer: Vec::new(),
            setup,
        };
        vehicle.set_pose(track, position, yaw);
        Ok(vehicle)
    }

    /// The internal state, for tests.
    pub fn internals(&self) -> &Internals {
        &self.internals
    }

    /// How many times the car was auto-righted after staying inverted for 1 s (`rolloverResets`).
    pub fn rollover_resets(&self) -> u32 {
        self.internals.rollover_recovery_count
    }

    /// Whether the car is upside down (`isFlipped`).
    pub fn is_flipped(&self) -> bool {
        self.state.up[1] < 0.35
    }

    fn inertia(&self, i: usize) -> f64 {
        f64::from(self.setup.inertia[i])
    }

    /// `toWorld`: a body-frame direction in world space.
    fn to_world(&self, [x, y, z]: Vec3) -> Vec3 {
        let CarState { right, up, forward, .. } = self.state;
        [
            right[0] * x + (up[0] * y + forward[0] * z),
            right[1] * x + (up[1] * y + forward[1] * z),
            right[2] * x + (up[2] * y + forward[2] * z),
        ]
    }

    /// `bodyPointToWorld`.
    fn body_point_to_world(&self, v: Vec3) -> Vec3 {
        add(self.state.position, self.to_world(v))
    }

    /// `inverseMass`.
    pub fn inverse_mass(&self) -> f64 {
        self.setup.inverse_mass
    }

    /// `centerOfMassWorld`.
    pub fn center_of_mass_world(&self) -> Vec3 {
        self.body_point_to_world(self.setup.mass_properties.center_of_mass)
    }

    /// `inverseInertiaWorld`.
    fn inverse_inertia_world(&self, v: Vec3) -> Vec3 {
        let CarState { right, up, forward, .. } = self.state;
        self.to_world(transform_direction(
            &self.inverse_inertia,
            [dot(v, right), dot(v, up), dot(v, forward)],
        ))
    }

    /// The collision spheres in world space (`getWorldSpheres`).
    pub fn world_spheres(&self) -> Vec<WorldSphere> {
        self.setup
            .collision_spheres
            .iter()
            .map(|sphere| WorldSphere {
                center: self.body_point_to_world(sphere.position),
                radius: sphere.radius,
            })
            .collect()
    }

    /// `translate`.
    pub(crate) fn translate(&mut self, offset: Vec3) {
        self.state.position = add(self.state.position, offset);
        for wheel in &mut self.state.wheels {
            wheel.world_pos = add(wheel.world_pos, offset);
        }
    }

    /// `applyImpulse`: an impulse through a world point (collisions apply these).
    pub fn apply_impulse(&mut self, impulse: Vec3, point: Vec3) {
        self.state.linear_velocity = add(self.state.linear_velocity, scale(impulse, self.setup.inverse_mass));
        let angular = cross(sub(point, self.center_of_mass_world()), impulse);
        self.state.angular_velocity = add(self.state.angular_velocity, self.inverse_inertia_world(angular));
        self.update_speed();
    }

    /// collision.ts's `pointVelocity`.
    pub(crate) fn point_velocity(&self, point: Vec3) -> Vec3 {
        add(
            self.state.linear_velocity,
            cross(self.state.angular_velocity, sub(point, self.center_of_mass_world())),
        )
    }

    /// collision.ts's `effectiveInverseMass`.
    pub(crate) fn effective_inverse_mass(&self, point: Vec3, direction: Vec3) -> f64 {
        let r = sub(point, self.center_of_mass_world());
        self.setup.inverse_mass + dot(direction, cross(self.inverse_inertia_world(cross(r, direction)), r))
    }

    /// collision.ts's `resolveStaticContact`.
    fn resolve_static_contact(&mut self, point: Vec3, normal: Vec3, restitution: f64, cap: f64) -> f64 {
        let speed = dot(self.point_velocity(point), normal);
        if speed >= 0.0 || self.setup.inverse_mass <= 0.0 {
            return 0.0;
        }
        let denominator = self.effective_inverse_mass(point, normal);
        if denominator <= 0.0 {
            return 0.0;
        }
        let j = js_min(cap, -(1.0 + restitution) * speed / denominator);
        self.apply_impulse(scale(normal, j), point);
        j
    }

    /// collision.ts's `resolveBarrierContact`.
    fn resolve_barrier_contact(&mut self, contact: &BarrierContact) -> f64 {
        let BarrierContact {
            point,
            normal,
            penetration,
            ..
        } = *contact;
        if penetration <= 0.0 || self.setup.inverse_mass <= 0.0 {
            return 0.0;
        }
        let j = self.resolve_static_contact(point, normal, 0.5, 50000.0);
        let tangent = [-normal[2], 0.0, normal[0]];
        let speed = dot(self.point_velocity(point), tangent);
        if j > 0.0 && speed.abs() > 1e-6 {
            let denominator = self.effective_inverse_mass(point, tangent);
            let sliding_impulse = 40.0 + 960.0 * js_min(1.0, speed.abs() * 0.01);
            let friction = js_min(js_min(speed.abs() / denominator, sliding_impulse), 0.25 * j);
            self.apply_impulse(scale(tangent, -sign(speed) * friction), point);
        }
        self.translate(scale(normal, penetration + 1e-5));
        j
    }

    /// Place the model origin at `position`, heading `yaw`, and clear accumulated motion (`setPose`).
    pub fn set_pose(&mut self, track: &impl Track, position: Vec3, yaw: f64) {
        let state = &mut self.state;
        state.position = position;
        state.orientation = quat_from_y_angle(yaw);
        state.right = [cos(yaw), 0.0, -sin(yaw)];
        state.up = [0.0, 1.0, 0.0];
        state.forward = [sin(yaw), 0.0, cos(yaw)];
        state.linear_velocity = [0.0; 3];
        state.angular_velocity = [0.0; 3];
        state.rpm = self.setup.idle_rpm;
        state.gear = 1.0;
        state.throttle = 0.0;
        state.brake = 0.0;
        state.steer_angle_rad = 0.0;
        state.last_impact_impulse = 0.0;
        state.handbrake = false;
        let internals = &mut self.internals;
        internals.clutch = 0.0;
        internals.shift_remaining = 0.0;
        internals.handbrake_amount = 0.0;
        internals.fuel = 0.0;
        internals.fuel_output = 0.0;
        internals.auto_shift_timer = 0.0;
        internals.engine_phase = 0.0;
        internals.engine_load = 0.0;
        internals.flipped_time = 0.0;
        state.induction_pressure = 0.0;
        state.turbo_speed = 0.0;
        self.update_speed();
        let pose = self.pose(&self.rigid_state());
        for i in WHEELS {
            let runtime = &mut self.internals.wheel_runtime[i];
            runtime.length = self.setup.wheels[i].natural;
            runtime.extension_speed = 0.0;
            runtime.lateral_force = 0.0;
            let contact = self.wheel_contact(track, &pose, i);
            self.state.wheels[i] = WheelState {
                world_pos: contact.position,
                compression: contact.compression,
                grounded: contact.grounded,
                surface_name: contact.surface_name,
                ..WheelState::default()
            };
        }
    }

    /// [`Vehicle::set_pose`], then the car rolling straight ahead at `speed` m/s with every wheel at road speed, the
    /// clutch engaged and the lowest gear below its upshift point (`placeRolling`).
    pub fn place_rolling(&mut self, track: &impl Track, position: Vec3, yaw: f64, speed: f64) {
        self.set_pose(track, position, yaw);
        let v = if speed.is_finite() { js_max(0.0, speed) } else { 0.0 };
        if v == 0.0 {
            return;
        }
        let forward = self.state.forward;
        self.state.linear_velocity = [forward[0] * v, 0.0, forward[2] * v];
        for i in WHEELS {
            self.state.wheels[i].angular_vel = v / self.setup.wheels[i].radius;
        }
        let rpm_in = |gear: f64| v / self.setup.driven_radius * self.setup.raw_ratio(gear).abs() / RPM_TO_RADIANS;
        let mut gear = 1.0;
        while gear < self.setup.gear_count
            && self.setup.raw_ratio(gear + 1.0) != 0.0
            && rpm_in(gear) >= self.upshift_rpm(gear)
        {
            gear += 1.0;
        }
        self.state.gear = gear;
        self.state.rpm = clamp(rpm_in(gear), self.setup.idle_rpm, self.state.max_rpm);
        self.internals.clutch = 1.0;
        self.update_speed();
    }

    /// `resetToTrack()`: back onto the track at the progress point nearest the car.
    pub fn reset_to_track(&mut self, track: &impl Track) {
        let (point, forward) = track.reset_point(self.state.position[0], self.state.position[2]);
        self.reset_to(track, point, forward);
    }

    /// `resetToTrack(progress)` with a progress `point` and `forward`, for example
    /// [`crate::track_spatial::TrackSpatial::start_progress`]'s, where the constructor puts a car given no position.
    pub fn reset_to(&mut self, track: &impl Track, point: Vec3, forward: Vec3) {
        let [x, y, z] = point;
        let ground = track.ground(x, y, z);
        let height = if ground.hit { ground.height } else { y };
        self.set_pose(track, [x, height + 0.025, z], atan2(forward[0], forward[2]));
    }

    /// `replenishBoost(completedLap, totalLaps)`.
    pub fn replenish_boost(&mut self, completed_lap: f64, total_laps: f64) {
        if completed_lap < total_laps {
            self.state.boost_charges = 2.0;
        }
    }

    /// `upshiftRpm[gear]`.
    fn upshift_rpm(&self, gear: f64) -> f64 {
        // `upshift_rpm[gear - 1]` for gears 1 to gear_count; TypeScript reads `undefined` (NaN) outside.
        if gear >= 1.0 && gear.fract() == 0.0 {
            self.setup
                .upshift_rpm
                .get(gear as usize - 1)
                .copied()
                .unwrap_or(f64::NAN)
        } else {
            f64::NAN
        }
    }

    /// Advance the car by `dt` seconds of `input` in equal substeps of at most 1/120 s (`step`).
    pub fn step(&mut self, track: &impl Track, dt: f64, input: &DrivingInput) -> &CarState {
        if !dt.is_finite() || dt <= 0.0 {
            return &self.state;
        }
        if input.reset_pressed {
            self.reset_to_track(track);
        }
        self.state.last_impact_impulse = 0.0;
        if input.boost && !self.internals.boost_held && self.state.boost_charges > 0.0 && self.state.boost_timer == 0.0
        {
            self.state.boost_charges -= 1.0;
            self.state.boost_timer = 7.0;
        }
        self.internals.boost_held = input.boost;
        let manual_shift = f64::from(u8::from(input.gear_up_pressed)) - f64::from(u8::from(input.gear_down_pressed));
        if manual_shift != 0.0 {
            self.shift(self.state.gear + manual_shift);
        }

        let count = (dt / MAX_PHYSICS_STEP).ceil();
        let h = dt / count;
        let mut i = 0.0;
        while i < count {
            self.state.boost_active = self.state.boost_timer > 0.0;
            self.update_controls(input, h);
            let drive_torque = self.update_powertrain(h, manual_shift == 0.0);
            self.update_hill_start(track);
            let rigid = self.integrate_body(track, h);
            self.apply_pose(&rigid);
            self.resolve_track_contacts(track);
            self.update_rollover_recovery(track, h);
            let pose = self.pose(&self.rigid_state());
            self.update_wheels(track, &pose, drive_torque, h);
            self.state.boost_timer = js_max(0.0, self.state.boost_timer - h);
            i += 1.0;
        }
        if self.state.boost_timer < 1e-9 {
            self.state.boost_timer = 0.0;
        }
        self.state.boost_active = self.state.boost_timer > 0.0;
        &self.state
    }

    fn update_controls(&mut self, input: &DrivingInput, dt: f64) {
        let brake_rate = js_max(0.0, self.brakes.brake_speed);
        let mut throttle = clamp(input.throttle, 0.0, 1.0);
        let mut brake = clamp(input.brake, 0.0, 1.0);
        let forward_speed = dot(self.state.linear_velocity, self.state.forward);
        if self.setup.automatic && self.internals.shift_remaining == 0.0 && !input.handbrake {
            let state = &self.state;
            if brake > 0.1 && throttle == 0.0 && state.gear >= 0.0 && forward_speed < 0.5 && state.speed_mps < 0.8 {
                self.shift(-1.0);
            }
            let state = &self.state;
            if throttle > 0.1 && state.gear < 0.0 && forward_speed > -0.5 && state.speed_mps < 0.8 {
                self.shift(1.0);
            }
        }
        if self.setup.automatic && self.state.gear < 0.0 {
            (throttle, brake) = (brake, throttle);
        }
        let state = &mut self.state;
        let ramp = js_max(0.0, self.setup.engine().fields.accelerator_speed.unwrap_or(10.0)) * dt;
        state.throttle = if throttle > state.throttle {
            js_min(throttle, state.throttle + ramp)
        } else {
            throttle
        };
        state.brake = js_min(brake, state.brake + brake_rate * dt);
        state.handbrake = input.handbrake;
        self.internals.handbrake_amount = if input.handbrake {
            js_min(1.0, self.internals.handbrake_amount + brake_rate * dt)
        } else {
            0.0
        };

        let control = &self.control.fields;
        let target = steering_target(&self.control, state.speed_mps, input.steer, input.is_analog_steer);
        let speed_scale = control
            .steering_speed_max_speed
            .filter(|speed| *speed > 0.0)
            .unwrap_or(100.0);
        let mut rate = lookup_pairs(
            control.steering_speed_array.as_deref(),
            10.0 * state.speed_mps / speed_scale,
            90.0,
        ) * DEGREE;
        if target * state.steer_angle_rad < 0.0 || target.abs() < state.steer_angle_rad.abs() {
            rate *= js_max(0.0, control.steering_return_speed.unwrap_or(1.0));
        }
        state.steer_angle_rad += clamp(target - state.steer_angle_rad, -rate * dt, rate * dt);
        let tangent = tan(state.steer_angle_rad);
        let wheels = &self.setup.wheels;
        let wheelbase = wheels[0].mount[2] - wheels[2].mount[2];
        for i in WHEELS {
            let toe = self
                .setup_fields
                .wheel_toe_in
                .map_or(0.0, |toe| toe[if i < 2 { 0 } else { 1 }])
                * DEGREE;
            let steer = if i < 2 {
                atan2(wheelbase * tangent, wheelbase - tangent * wheels[i].mount[0])
            } else {
                0.0
            };
            state.wheels[i].steer_angle = steer + if i % 2 == 0 { toe } else { -toe };
        }
    }

    /// `shift`.
    fn shift(&mut self, gear: f64) {
        let next = clamp(gear, self.setup.lowest_gear(), self.setup.gear_count);
        if next == self.state.gear {
            return;
        }
        self.state.gear = next;
        self.internals.clutch = 0.0;
        self.internals.shift_remaining = self.setup.shift_delay;
    }

    /// `ratio(gear)` with the current boost.
    fn ratio_of(&self, gear: f64) -> f64 {
        self.setup.ratio(gear, self.state.boost_active)
    }

    /// `ratio()`: the current gear's.
    fn ratio(&self) -> f64 {
        self.ratio_of(self.state.gear)
    }

    /// `drivenRpm`.
    fn driven_rpm(&self) -> f64 {
        let wheels = &self.state.wheels;
        let front_rpm = (wheels[0].angular_vel + wheels[1].angular_vel) / (2.0 * RPM_TO_RADIANS);
        let rear_rpm = (wheels[2].angular_vel + wheels[3].angular_vel) / (2.0 * RPM_TO_RADIANS);
        let ratio = self.ratio();
        let [front, rear] = self.setup.driven_axles;
        if !front {
            rear_rpm
        } else if !rear {
            front_rpm
        } else if ratio < 0.0 {
            js_min(front_rpm, rear_rpm)
        } else {
            js_max(front_rpm, rear_rpm)
        }
    }

    /// `updateHillStart`.
    fn update_hill_start(&mut self, track: &impl Track) {
        self.internals.launch_grip = 1.0;
        self.internals.hill_hold = 0.0;
        let state = &self.state;
        let ratio = self.ratio();
        if !self.setup.traction_control
            || ratio == 0.0
            || state.throttle < 0.1
            || state.brake > 0.05
            || self.internals.handbrake_amount > 0.0
        {
            return;
        }
        let drive_sign = sign(ratio);
        let road_speed = dot(state.linear_velocity, state.forward) * drive_sign;
        let [fade_start, fade_end] = HILL_START_FADE_SPEEDS;
        let active = 1.0 - clamp((road_speed.abs() - fade_start) / (fade_end - fade_start), 0.0, 1.0);
        let grade = state.forward[1] * drive_sign;
        if active <= 0.0 || grade <= 0.0 {
            return;
        }
        self.internals.hill_hold = active;
        let pose = self.pose(&self.rigid_state());
        let contacts = self.wheel_contacts(track, &pose);
        let loads = self.contact_loads(&contacts);
        let mut available = 0.0;
        let mut rolling = 0.0;
        for axle in 0..2 {
            let (first, second) = (axle * 2, axle * 2 + 1);
            let (first_grounded, second_grounded) = (contacts[first].grounded, contacts[second].grounded);
            if first_grounded {
                rolling += self.rolling_resistance(first, js_max(0.0, loads[first]), 0.0, contacts[first].rolling_drag);
            }
            if second_grounded {
                rolling +=
                    self.rolling_resistance(second, js_max(0.0, loads[second]), 0.0, contacts[second].rolling_drag);
            }
            if !self.setup.driven_axles[axle] || !(first_grounded || second_grounded) {
                continue;
            }
            let long_capacity = |i: usize| {
                self.capacity(i, js_max(0.0, loads[i]), contacts[i].friction, contacts[i].road, 0.0)
                    .long_capacity
            };
            available += if first_grounded && second_grounded {
                2.0 * js_min(long_capacity(first), long_capacity(second))
            } else {
                long_capacity(if first_grounded { first } else { second })
            };
        }
        if available <= 0.0 || available.is_nan() {
            return;
        }
        let mass = self.setup.mass_properties.mass;
        let required = rolling + mass * GRAVITY * (grade + HILL_START_ACCELERATION * clamp(grade / 0.05, 0.0, 1.0));
        self.internals.launch_grip = lerp(1.0, clamp(required / available, 1.0, HILL_START_MAX_GRIP), active);
    }

    fn rolling_resistance(&self, i: usize, load: f64, angular_speed: f64, surface_drag: f64) -> f64 {
        wheel_rolling_resistance(
            self.setup.tyre(&self.setup.wheels[i]),
            load,
            angular_speed,
            surface_drag,
        )
    }

    fn capacity(&self, i: usize, load: f64, friction: f64, road: bool, camber: f64) -> TyreCapacity {
        let wheel = &self.setup.wheels[i];
        tyre_capacity(self.setup.tyre(wheel), wheel.mass, load, friction, road, camber)
    }

    /// `autoShift`.
    fn auto_shift(&mut self, dt: f64) {
        let CarState {
            gear,
            max_rpm,
            throttle,
            ..
        } = self.state;
        self.internals.auto_shift_timer = js_max(0.0, self.internals.auto_shift_timer - dt);
        if gear == 0.0 {
            self.shift(1.0);
            return;
        }
        if gear < 0.0 || (self.internals.clutch < 0.99 && !self.state.handbrake) {
            return;
        }
        let ratio = self.ratio_of(gear).abs();
        if ratio <= 0.0 {
            return;
        }
        let road_speed = js_max(0.0, dot(self.state.linear_velocity, self.state.forward));
        let rpm = road_speed / self.setup.driven_radius * ratio / RPM_TO_RADIANS;
        let lower = self.ratio_of(gear - 1.0).abs();
        if gear > 1.0 && lower > ratio {
            let lower_rpm = rpm * lower / ratio;
            let stalled = rpm < self.setup.idle_rpm * 1.1;
            if stalled
                || (self.internals.auto_shift_timer == 0.0
                    && lower_rpm < DOWNSHIFT_HYSTERESIS * self.upshift_rpm(gear - 1.0))
            {
                self.shift(gear - 1.0);
                self.internals.auto_shift_timer = AUTO_SHIFT_DWELL;
                return;
            }
        }
        if gear >= self.setup.gear_count || throttle <= 0.1 || self.internals.auto_shift_timer > 0.0 {
            return;
        }
        let shift_rpm = js_min(js_max(rpm, self.driven_rpm() * ratio), rpm * 1.2);
        if shift_rpm < self.upshift_rpm(gear) {
            return;
        }
        if self.setup.steady_wheel_force(gear + 1.0, road_speed, max_rpm) <= self.setup.road_resistance(road_speed) {
            return;
        }
        self.shift(gear + 1.0);
        self.internals.auto_shift_timer = AUTO_SHIFT_DWELL;
    }

    /// `updatePowertrain`: the drive torque the clutch passes to the driven wheels this substep.
    fn update_powertrain(&mut self, dt: f64, allow_auto_shift: bool) -> f64 {
        let horizontal_speed = hypot([self.state.linear_velocity[0], self.state.linear_velocity[2]]);
        let shift_delay = self.setup.shift_delay;
        self.internals.shift_remaining = js_max(0.0, self.internals.shift_remaining - dt);
        if self.internals.shift_remaining == 0.0 {
            if allow_auto_shift && self.setup.automatic {
                self.auto_shift(dt);
            }
            if self.internals.shift_remaining == 0.0 {
                let state = &self.state;
                self.internals.clutch = if state.throttle > 1e-4 || state.brake > 1e-4 || horizontal_speed > 0.5 {
                    js_min(1.0, self.internals.clutch + dt / shift_delay)
                } else {
                    js_max(0.0, self.internals.clutch - dt / shift_delay)
                };
            }
        }
        let ratio = self.ratio();
        let engine = &self.setup.engine().fields;
        let internals = &mut self.internals;
        let state = &mut self.state;
        let CarState {
            rpm, throttle, max_rpm, ..
        } = *state;
        let air = rpm / 60.0 * engine.capacity.unwrap_or(2.0) * 0.001;
        let max_pressure = js_max(0.0, engine.max_turbo_pressure.unwrap_or(0.0));
        match self.aspiration.as_deref() {
            Some("TURBO") => {
                state.induction_pressure = if throttle <= 0.2 || internals.clutch <= 0.5 {
                    0.0
                } else {
                    clamp(
                        lerp(state.induction_pressure, pow(throttle, 2.0) * max_pressure, 3.0 * dt),
                        0.0,
                        max_pressure,
                    )
                };
                state.turbo_speed = clamp(
                    state.turbo_speed
                        + dt * state.induction_pressure * 800000.0 * self.setup.engine().inverse_turbo_mass,
                    0.0,
                    100000.0,
                );
            }
            Some("SUPER_CHARGER") => state.induction_pressure = max_pressure * rpm / max_rpm,
            _ => {}
        }

        let input = js_max(throttle, clamp(1.0 - rpm / self.setup.idle_rpm, 0.0, 1.0));
        let fuel_rate = js_max(0.0, engine.max_delta_fuelflow.unwrap_or(1000.0));
        internals.fuel += dt * clamp(10.0 * (air * input / 44100.0 - internals.fuel), -fuel_rate, fuel_rate);
        if rpm > state.redline_rpm && sin(internals.engine_phase) < 0.85 {
            internals.fuel *= clamp(engine.fuel_cutoff.unwrap_or(0.7), 0.0, 1.0);
        }
        let roughness = if state.gear == -1.0 {
            0.0
        } else {
            engine.roughness.unwrap_or(0.0)
        };
        if roughness > 0.0 {
            internals.engine_phase = (internals.engine_phase + rpm * RPM_TO_RADIANS) % (2000.0 * PI);
        }
        let base_fuel = lerp(
            internals.fuel_output,
            if air > 0.0 { internals.fuel * 44100.0 / air } else { 0.0 },
            dt * 50.0,
        );
        let rough_ripple = if throttle > 1e-4 {
            (1.0 - throttle) * sin(internals.engine_phase * 0.001) * roughness * clamp(1.0 - rpm / max_rpm, 0.0, 1.0)
        } else {
            0.0
        };
        internals.fuel_output = clamp(base_fuel - rough_ripple, 0.0, 1.0);

        let turbos = engine.number_of_turbos.unwrap_or(0.0);
        let mut torque = crate::vehicle::engine_torque_at_rpm(self.setup.engine(), rpm)
            * (1.0 + 0.1 * turbos * state.induction_pressure);
        if torque > 0.0 {
            torque *= internals.fuel_output
                * if state.boost_active {
                    self.setup.boost_torque_multiplier
                } else {
                    1.0
                };
        }
        let idle = self.setup.idle_rpm;
        torque -= 0.1 * internals.engine_load
            + js_max(
                0.0,
                (1.0 - throttle)
                    * (1.4 + 0.1 * (self.setup.gear_count - state.gear.abs()))
                    * ((rpm - idle) / idle)
                    * 60.0
                    * engine.engine_braking.unwrap_or(0.0),
            );
        if state.speed_mps < 2.5 && rpm <= max_rpm {
            torque = js_max(0.0, torque);
        }

        let shift_open = internals.shift_remaining > 0.0;
        let free = internals.fuel_output * max_rpm * if ratio == 0.0 || shift_open { 2.0 } else { 1.0 };
        let driven_rpm = {
            let wheels = &state.wheels;
            let front_rpm = (wheels[0].angular_vel + wheels[1].angular_vel) / (2.0 * RPM_TO_RADIANS);
            let rear_rpm = (wheels[2].angular_vel + wheels[3].angular_vel) / (2.0 * RPM_TO_RADIANS);
            let [front, rear] = self.setup.driven_axles;
            if !front {
                rear_rpm
            } else if !rear {
                front_rpm
            } else if ratio < 0.0 {
                js_min(front_rpm, rear_rpm)
            } else {
                js_max(front_rpm, rear_rpm)
            }
        };
        let coupled = js_max(0.0, driven_rpm * ratio);
        let mut engagement = if ratio == 0.0 || shift_open {
            0.0
        } else {
            internals.clutch
        };
        let derived = self.setup.derived_rpm;
        if state.gear.abs() == 1.0 && coupled < derived && derived < free {
            engagement = js_min(engagement, js_max(0.55, (derived - free) / (coupled - free)));
        }
        let correction = if shift_open {
            2.0 * (free - rpm)
        } else {
            clamp(
                10.0 * (1.0 + engagement) * (lerp(free, coupled, engagement) - rpm),
                -6000.0,
                6000.0,
            )
        };
        let predicted = rpm + dt * (correction + 60.0 * torque * (1.0 - engagement)) / self.setup.flywheel;
        state.rpm = clamp(
            lerp(predicted, coupled, engagement * dt / shift_delay),
            idle,
            max_rpm * 1.05,
        );
        let driven_torque = if throttle <= 1e-4 && torque > 0.0 { 0.0 } else { torque };
        let transfer = js_min(4.0 * engagement, 1.0)
            * js_min(driven_torque, self.gearbox.clutch_max_power.unwrap_or(f64::INFINITY));
        internals.engine_load = js_max(0.0, transfer);
        transfer * ratio * self.setup.power_multiplier
    }

    /// `rigidState`.
    fn rigid_state(&self) -> RigidState {
        let CarState {
            orientation,
            right,
            up,
            forward,
            angular_velocity,
            linear_velocity,
            ..
        } = self.state;
        let local_omega = [
            dot(angular_velocity, right),
            dot(angular_velocity, up),
            dot(angular_velocity, forward),
        ];
        RigidState {
            center: self.body_point_to_world(self.setup.mass_properties.center_of_mass),
            velocity: linear_velocity,
            orientation,
            momentum: self.to_world(transform_direction(&self.setup.inertia, local_omega)),
        }
    }

    /// `pose`.
    fn pose(&self, state: &RigidState) -> Pose {
        let rotation = mat4_from_quat(q_normalize(state.orientation));
        let r = |i: usize| f64::from(rotation[i]);
        let right = [r(0), r(1), r(2)];
        let up = [r(4), r(5), r(6)];
        let forward = [r(8), r(9), r(10)];
        let local_momentum = [
            dot(state.momentum, right),
            dot(state.momentum, up),
            dot(state.momentum, forward),
        ];
        Pose {
            center: state.center,
            origin: sub(
                state.center,
                transform_direction(&rotation, self.setup.mass_properties.center_of_mass),
            ),
            right,
            up,
            forward,
            rotation,
            velocity: state.velocity,
            omega: transform_direction(&rotation, transform_direction(&self.inverse_inertia, local_momentum)),
        }
    }

    /// `applyPose`.
    fn apply_pose(&mut self, rigid: &RigidState) {
        let pose = self.pose(rigid);
        let state = &mut self.state;
        state.position = pose.origin;
        state.orientation = q_normalize(rigid.orientation);
        state.right = pose.right;
        state.up = pose.up;
        state.forward = pose.forward;
        state.linear_velocity = pose.velocity;
        state.angular_velocity = pose.omega;
        self.update_speed();
    }

    /// `updateSpeed`.
    fn update_speed(&mut self) {
        let state = &mut self.state;
        state.speed_mps = hypot(state.linear_velocity);
        state.speed_mph = state.speed_mps * 2.236936292;
        state.speed_kph = state.speed_mps * 3.6;
    }

    /// `wheelContacts`.
    fn wheel_contacts(&self, track: &impl Track, pose: &Pose) -> [WheelContact; 4] {
        WHEELS.map(|i| self.wheel_contact(track, pose, i))
    }

    /// `wheelContact`.
    fn wheel_contact(&self, track: &impl Track, pose: &Pose, i: usize) -> WheelContact {
        let wheel = &self.setup.wheels[i];
        let runtime = &self.internals.wheel_runtime[i];
        let mount = add(pose.origin, transform_direction(&pose.rotation, wheel.mount));
        let probe = sub(mount, scale(pose.up, runtime.length + wheel.radius));
        let hit: GroundHit = track.ground_below(probe[0], mount[1], probe[2]);
        let normal = hit.normal;
        let offset = sub(mount, probe);
        let plane_distance =
            (mount[1] - hit.height) * normal[1] + (offset[0] * normal[0] + offset[1] * 0.0 + offset[2] * normal[2]);
        let up = dot(pose.up, normal);
        let required_length = (plane_distance - wheel.radius) / js_max(0.1, up);
        let tyre = self.setup.tyre(wheel);
        let grounded = hit.hit
            && up > 0.1
            && required_length <= wheel.maximum
            && required_length <= runtime.length + tyre.fields.tyre_grip_depth.unwrap_or(0.1);
        let length = if grounded {
            clamp(required_length, wheel.minimum, wheel.maximum)
        } else {
            runtime.length
        };
        let position = sub(mount, scale(pose.up, length));
        let point = sub(position, scale(normal, wheel.radius));
        let compression = wheel.natural - length;
        let spring = wheel.spring * compression / wheel.natural;
        let mut length_speed = runtime.extension_speed;
        if grounded {
            let mount_velocity = add(pose.velocity, cross(pose.omega, sub(mount, pose.center)));
            length_speed = dot(mount_velocity, normal) / up;
        }
        let bump_stop = if grounded {
            wheel.spring * js_max(0.0, wheel.minimum - required_length) / wheel.natural
        } else {
            0.0
        };
        let surface = hit.surface;
        WheelContact {
            position,
            point,
            normal,
            compression,
            spring,
            suspension_force: spring - wheel.damper * length_speed + bump_stop,
            grounded,
            surface_name: if grounded { hit.surface_name } else { 0 },
            friction: clamp(surface.and_then(|s| s.friction).unwrap_or(1.0), 0.0, 1.0),
            rolling_drag: js_max(0.0, surface.and_then(|s| s.drag).unwrap_or(0.0)),
            road: surface.and_then(|s| s.valid_racing_surface).unwrap_or(true),
        }
    }

    /// `contactLoads`.
    fn contact_loads(&self, contacts: &[WheelContact; 4]) -> [f64; 4] {
        let mut loads = contacts.map(|contact| contact.suspension_force);
        let setup = &self.setup_fields;
        let at = |pair: Option<[f64; 2]>, axle: usize| pair.map_or(0.0, |pair| pair[axle]);
        transfer_load(&mut loads, contacts, 0, 1, at(setup.anti_rollbar_stiffness, 0));
        transfer_load(&mut loads, contacts, 2, 3, at(setup.anti_rollbar_stiffness, 1));
        transfer_load(&mut loads, contacts, 0, 2, at(setup.anti_dive_stiffness, 0));
        transfer_load(&mut loads, contacts, 1, 3, at(setup.anti_dive_stiffness, 1));
        loads
    }

    /// `wheelEffectiveMass`.
    fn wheel_effective_mass(&self, i: usize) -> f64 {
        self.setup.wheels[i].mass
            + if self.setup.driven_axles[if i < 2 { 0 } else { 1 }] {
                self.ratio().abs() * self.setup.flywheel
            } else {
                0.0
            }
    }

    /// `tyreForce`.
    fn tyre_force(&self, pose: &Pose, i: usize, contact: &WheelContact, load: f64, dt: f64) -> TyreForce {
        if !contact.grounded {
            return TyreForce::default();
        }
        let wheel = &self.setup.wheels[i];
        let tyre = self.setup.tyre(wheel);
        let state = &self.state.wheels[i];
        let WheelContact { point, normal, .. } = *contact;
        let (steer_cos, steer_sin) = (cos(state.steer_angle), sin(state.steer_angle));
        let wheel_heading = [
            pose.forward[0] * steer_cos + pose.right[0] * steer_sin,
            pose.forward[1] * steer_cos + pose.right[1] * steer_sin,
            pose.forward[2] * steer_cos + pose.right[2] * steer_sin,
        ];
        let side = normalize(cross(normal, wheel_heading), pose.right);
        let forward = normalize(cross(side, normal), pose.forward);
        let velocity = add(pose.velocity, cross(pose.omega, sub(point, pose.center)));
        let (forward_speed, side_speed) = (dot(velocity, forward), dot(velocity, side));
        let speed = hypot([forward_speed, side_speed]);
        let tread = state.angular_vel * wheel.radius;
        let deviation = tread - forward_speed;
        let slip = js_min(
            100.0,
            if forward_speed.abs() < 1e-6 {
                20.0
            } else {
                (1.0 - (tread / forward_speed).abs()).abs() * 100.0
            },
        );
        let angle = atan2(side_speed.abs(), forward_speed.abs());
        let blend = clamp(pow(0.4 * speed, 4.0), 0.0, 1.0);
        let slip_angle = sign(side_speed) * angle * blend;

        let camber = clamp(dot(normal, cross(pose.up, wheel_heading)), -1.0, 1.0);
        let TyreCapacity {
            capacity,
            long_capacity,
            ..
        } = self.capacity(i, load, contact.friction, contact.road, camber);
        let rpm = state.angular_vel.abs() / RPM_TO_RADIANS;
        let driven_axle = self.setup.driven_axles[if i < 2 { 0 } else { 1 }];
        let power_grip = if driven_axle && deviation * forward_speed >= 0.0 {
            self.setup.power_multiplier
        } else {
            1.0
        };
        let boost = self.state.boost_active;
        let tyre_long_scale =
            (if boost { 3.0 } else { 1.0 }) * if driven_axle { self.internals.launch_grip } else { 1.0 };
        let boost_long_scale = tyre_long_scale * power_grip;
        let boost_lat_scale = if boost { 1.5625 } else { 1.0 };
        let longitudinal_slip = tyre.longitudinal_slip.as_deref();
        let longitudinal_limit = lerp(
            combined_slip(longitudinal_slip, slip, 0.0, false),
            combined_slip(longitudinal_slip, slip, angle, false),
            blend,
        ) * long_capacity
            * boost_long_scale;
        let wheel_mass = self.wheel_effective_mass(i);
        let longitudinal_constraint = deviation.abs() / (dt * (1.0 / wheel_mass + self.setup.inverse_mass));
        let mut longitudinal = sign(deviation)
            * js_min(
                longitudinal_constraint,
                js_max(
                    0.0,
                    lerp(
                        long_capacity * boost_long_scale,
                        longitudinal_limit,
                        clamp(rpm / 300.0, 0.0, 1.0),
                    ),
                ),
            );
        let target_lateral = -sign(side_speed)
            * combined_slip(tyre.lateral_slip.as_deref(), slip, slip_angle.abs(), true)
            * capacity
            * boost_lat_scale;
        let relaxation = self.setup_fields.relaxation_length;
        let previous = self.internals.wheel_runtime[i].lateral_force;
        let relax = js_min(
            1.0,
            (state.angular_vel * dt / (2.0 * PI) * relaxation.unwrap_or(1.0)).abs()
                * if target_lateral.abs() < previous.abs() {
                    5.0
                } else {
                    1.0
                },
        );
        let lateral_constraint = side_speed.abs() / (dt * self.setup.inverse_mass * 4.0);
        let locked_lateral = if side_speed.abs() > 1e-4 {
            -sign(side_speed)
                * js_min(
                    lateral_constraint,
                    js_max(target_lateral.abs(), capacity * 0.5 * clamp(side_speed.abs(), 0.0, 1.0)),
                )
        } else {
            0.0
        };
        let mut lateral = if rpm <= 60.0 {
            locked_lateral
        } else if relaxation.is_some_and(|relaxation| relaxation != 0.0 && !relaxation.is_nan()) {
            lerp(previous, target_lateral, relax)
        } else {
            target_lateral
        };
        let max_combined = js_max(capacity * boost_lat_scale, long_capacity * tyre_long_scale);
        let combined_mag = hypot([longitudinal, lateral]);
        if max_combined > 0.0 && combined_mag > max_combined {
            let shrink = max_combined / combined_mag;
            longitudinal *= shrink;
            lateral *= shrink;
        }
        let camber_force = -sign(camber)
            * 0.02
            * capacity
            * lookup_pairs(tyre.camber_thrust.as_deref(), camber.abs() / DEGREE * 0.1, 0.0);
        let brake_limit = js_min(long_capacity * 1.0, BRAKE_LOAD_LIMIT * load);
        let retarding = if longitudinal * forward_speed < 0.0 {
            longitudinal.abs()
        } else {
            0.0
        };
        if self.state.brake > 0.0 && retarding > brake_limit {
            longitudinal *= brake_limit / retarding;
        }
        let raw_brake = self.brakes.additional_braking * self.state.brake * 0.25;
        let max_extra_brake = js_max(0.0, brake_limit - js_min(retarding, brake_limit));
        let additional = sign(forward_speed)
            * js_min(
                js_min(raw_brake, max_extra_brake),
                forward_speed.abs() / (dt * self.setup.inverse_mass * 4.0),
            );
        let (along, across) = (longitudinal - additional, lateral + camber_force);
        TyreForce {
            force: [
                forward[0] * along + side[0] * across,
                forward[1] * along + side[1] * across,
                forward[2] * along + side[2] * across,
            ],
            longitudinal,
            lateral,
            forward_speed,
            slip_ratio: -sign(deviation) * slip / 100.0,
            slip_angle,
            traction_limit: lerp(1.0, wheel.peak_longitudinal, clamp(rpm / 300.0, 0.0, 1.0))
                * long_capacity
                * boost_long_scale,
        }
    }

    /// `forces`: the RK4 derivative of a rigid state.
    fn forces(&self, track: &impl Track, rigid: &RigidState, dt: f64) -> Derivative {
        let pose = self.pose(rigid);
        let contacts = self.wheel_contacts(track, &pose);
        let loads = self.contact_loads(&contacts);
        let [width, height, _] = self.setup.dimensions;
        let (velocity, center) = (rigid.velocity, rigid.center);
        let speed = hypot(velocity);
        let dynamic_pressure_area = 0.6125 * width * height * pow(speed, 2.0);
        let drag = self.setup.drag_coefficient * dynamic_pressure_area;
        let downforce = self.downforce_factor.unwrap_or(0.0) * 0.1 * dynamic_pressure_area;
        let lift = -downforce;
        let mass = self.setup.mass_properties.mass;
        let mut force = [
            0.0 + pose.up[0] * lift,
            -mass * GRAVITY + pose.up[1] * lift,
            0.0 + pose.up[2] * lift,
        ];
        if speed > 1e-9 {
            force = add(force, scale(velocity, -drag / speed));
        }
        let mut torque = scale(rigid.momentum, -0.6);
        for i in WHEELS {
            let contact = &contacts[i];
            let suspension = if contact.grounded { js_max(0.0, loads[i]) } else { 0.0 };
            let tyre = self.tyre_force(&pose, i, contact, suspension, dt);
            let spring = scale(contact.normal, suspension);
            for k in 0..3 {
                force[k] += spring[k] + tyre.force[k];
            }
            let tyre_point = [
                contact.point[0],
                lerp(contact.point[1], center[1], TYRE_ROLL_CENTER_BLEND),
                contact.point[2],
            ];
            let moment = cross(sub(contact.position, center), spring);
            let lever = cross(sub(tyre_point, center), tyre.force);
            for k in 0..3 {
                torque[k] += moment[k] + lever[k];
            }
        }
        if self.setup.stability_control {
            torque = add(torque, self.stability_torque(&pose, &contacts));
        }
        let spin = quat_multiply(
            [pose.omega[0], pose.omega[1], pose.omega[2], 0.0],
            q_normalize(rigid.orientation),
        );
        Derivative {
            velocity,
            acceleration: scale(force, self.setup.inverse_mass),
            torque,
            spin: [spin[0] / 2.0, spin[1] / 2.0, spin[2] / 2.0, spin[3] / 2.0],
        }
    }

    /// `stabilityTorque`.
    fn stability_torque(&self, pose: &Pose, contacts: &[WheelContact; 4]) -> Vec3 {
        let grounded = contacts.iter().filter(|contact| contact.grounded).count();
        if grounded < 3 || self.internals.handbrake_amount > 0.0 {
            return [0.0; 3];
        }
        let forward_speed = dot(pose.velocity, pose.forward);
        let wheels = &self.setup.wheels;
        let wheelbase = js_max(0.5, wheels[0].mount[2] - wheels[2].mount[2]);
        let reference = forward_speed * tan(self.state.steer_angle_rad) / wheelbase;
        let yaw_rate = dot(pose.omega, pose.up);
        let excess = if yaw_rate * reference > 0.0 && reference.abs() > 1e-3 {
            sign(yaw_rate) * js_max(0.0, yaw_rate.abs() - reference.abs())
        } else if reference.abs() <= 1e-3 {
            yaw_rate
        } else {
            0.0
        };
        let fade = clamp((forward_speed.abs() - 3.0) / 7.0, 0.0, 1.0);
        let half_track = (wheels[1].mount[0] - wheels[0].mount[0]).abs() / 2.0;
        let limit = STABILITY_MOMENT_SHARE * self.setup.mass_properties.mass * GRAVITY * half_track;
        let moment = clamp(STABILITY_YAW_DAMPING * self.inertia(5) * excess * fade, -limit, limit);
        scale(pose.up, -moment)
    }

    /// `VehiclePhysics.advance`.
    fn advance(base: &RigidState, d: &Derivative, t: f64) -> RigidState {
        let mut out = RigidState::default();
        for k in 0..3 {
            out.center[k] = base.center[k] + d.velocity[k] * t;
            out.velocity[k] = base.velocity[k] + d.acceleration[k] * t;
            out.momentum[k] = base.momentum[k] + d.torque[k] * t;
        }
        for k in 0..4 {
            out.orientation[k] = base.orientation[k] + t * d.spin[k];
        }
        out
    }

    /// `integrateBody`: one classic RK4 step.
    fn integrate_body(&self, track: &impl Track, h: f64) -> RigidState {
        let base = self.rigid_state();
        let a = self.forces(track, &base, h);
        let b = self.forces(track, &Self::advance(&base, &a, h / 2.0), h);
        let c = self.forces(track, &Self::advance(&base, &b, h / 2.0), h);
        let d = self.forces(track, &Self::advance(&base, &c, h), h);
        let mut sum = Derivative::default();
        for k in 0..3 {
            sum.velocity[k] = a.velocity[k] + d.velocity[k] + (b.velocity[k] + c.velocity[k]) * 2.0;
            sum.acceleration[k] = a.acceleration[k] + d.acceleration[k] + (b.acceleration[k] + c.acceleration[k]) * 2.0;
            sum.torque[k] = a.torque[k] + d.torque[k] + (b.torque[k] + c.torque[k]) * 2.0;
        }
        for k in 0..4 {
            sum.spin[k] = a.spin[k] + 2.0 * (b.spin[k] + c.spin[k]) + d.spin[k];
        }
        Self::advance(&base, &sum, h / 6.0)
    }

    /// `resolveTrackContacts`: barrier impulses, then the deepest ground probe.
    fn resolve_track_contacts(&mut self, track: &impl Track) {
        let mut contacts = std::mem::take(&mut self.contacts_buffer);
        for _ in 0..4 {
            contacts.clear();
            track.barrier_contacts(&self.world_spheres(), &mut contacts);
            let mut deepest: Option<BarrierContact> = None;
            for contact in &contacts {
                if deepest.is_none_or(|deepest| contact.penetration > deepest.penetration) {
                    deepest = Some(*contact);
                }
            }
            let Some(mut deepest) = deepest else { break };
            // Vertical-wall impulses act at the centre of mass's height.
            if deepest.normal[1].abs() < 0.2 {
                deepest.point = [deepest.point[0], self.center_of_mass_world()[1], deepest.point[2]];
            }
            let impulse = self.resolve_barrier_contact(&deepest);
            self.state.last_impact_impulse = js_max(self.state.last_impact_impulse, impulse);
        }
        self.contacts_buffer = contacts;
        let mut deepest = 0.0;
        let mut point = [0.0; 3];
        let mut normal = [0.0; 3];
        for probe in self.setup.ground_probes {
            let candidate = self.body_point_to_world(probe);
            let ground = track.ground(candidate[0], candidate[1], candidate[2]);
            let penetration = (ground.height - candidate[1]) * ground.normal[1];
            if ground.hit && ground.normal[1] >= BODY_PROBE_MIN_GROUND_UP && penetration > deepest {
                deepest = penetration;
                normal = ground.normal;
                point = candidate;
            }
        }
        if deepest > 0.0 {
            let impulse = self.resolve_static_contact(point, normal, 0.05, 50000.0);
            self.state.last_impact_impulse = js_max(self.state.last_impact_impulse, impulse);
            self.translate(scale(normal, deepest));
        }
    }

    /// `updateRolloverRecovery`.
    fn update_rollover_recovery(&mut self, track: &impl Track, dt: f64) {
        if self.state.up[1] < 0.35 {
            self.internals.flipped_time += dt;
            if self.internals.flipped_time >= 1.0 {
                let [x, y, z] = self.state.position;
                let ground = track.ground(x, y + 1.0, z);
                let yaw = atan2(self.state.forward[0], self.state.forward[2]);
                let velocity = self.state.linear_velocity;
                let linear_velocity = [velocity[0] * 0.5, 0.0, velocity[2] * 0.5];
                let height = if ground.hit { ground.height } else { y };
                self.set_pose(track, [x, height + 0.08, z], yaw);
                self.state.linear_velocity = linear_velocity;
                self.update_speed();
                self.internals.rollover_recovery_count += 1;
            }
        } else {
            self.internals.flipped_time = js_max(0.0, self.internals.flipped_time - dt * 2.0);
        }
    }

    /// `axialBias`: the torque split bias of an axle's limited-slip differential.
    fn axial_bias(&self, axle: usize, drive_torque: f64) -> f64 {
        let differential = self.differential.as_deref();
        if differential == Some("QUAIFE") && axle == 0 {
            return clamp(
                self.gearbox.torque_shift.unwrap_or(0.0) * self.state.steer_angle_rad,
                -1.0,
                1.0,
            );
        }
        if differential != Some("TORSON") && differential != Some("TORSEN") {
            return 0.0;
        }
        let wheels = &self.state.wheels;
        let diff = (wheels[axle * 2].angular_vel - wheels[axle * 2 + 1].angular_vel) / RPM_TO_RADIANS;
        let limit = if axle == 1 && self.state.boost_active { 0.1 } else { 1.0 };
        0.1 * sign(drive_torque) * clamp(0.005 * diff, -limit, limit)
    }

    /// `updateWheels`.
    fn update_wheels(&mut self, track: &impl Track, pose: &Pose, drive_torque: f64, dt: f64) {
        let contacts = self.wheel_contacts(track, pose);
        let loads = self.contact_loads(&contacts);
        let distribution = clamp(self.setup_fields.brake_distribution.unwrap_or(0.6), 0.0, 1.0);
        let brake_force = self.brakes.brake_max_force;
        let brake_radius = self.brakes.brake_radius;
        let (front_bias, rear_bias) = (self.axial_bias(0, drive_torque), self.axial_bias(1, drive_torque));
        let tyres = WHEELS.map(|i| self.tyre_force(pose, i, &contacts[i], js_max(0.0, loads[i]), dt));
        let (front_traction, rear_traction) =
            (axle_traction(&tyres, &contacts, 0), axle_traction(&tyres, &contacts, 1));
        let anti_wheelspin = self.gearbox.anti_wheelspin.unwrap_or(0.0);
        let anti_wheelskid = self.gearbox.anti_wheelskid.unwrap_or(0.0);
        for i in WHEELS {
            let wheel = self.setup.wheels[i];
            let contact = &contacts[i];
            let tyre = &tyres[i];
            let mut runtime = self.internals.wheel_runtime[i];
            if contact.grounded {
                runtime.length = wheel.natural - contact.compression;
                let up = dot(pose.up, contact.normal);
                let velocity = add(pose.velocity, cross(pose.omega, sub(contact.position, pose.center)));
                runtime.extension_speed = dot(velocity, contact.normal) / up;
            } else {
                // Two spring predictions advance the unsprung wheel to its travel stop.
                let initial = unsprung_acceleration(&wheel, pose.up[1], runtime.length, runtime.extension_speed);
                let provisional = runtime.extension_speed + initial * dt / 3.0;
                let predicted =
                    unsprung_acceleration(&wheel, pose.up[1], runtime.length + provisional * dt / 3.0, provisional);
                runtime.extension_speed += (initial + predicted) * dt / 2.0;
                let length = runtime.length + runtime.extension_speed * dt;
                runtime.length = clamp(length, wheel.minimum, wheel.maximum);
                if runtime.length != length {
                    runtime.extension_speed = 0.0;
                }
            }
            runtime.lateral_force = tyre.lateral;
            self.internals.wheel_runtime[i] = runtime;

            let axle = if i < 2 { 0 } else { 1 };
            let driven = self.setup.driven_axles[axle];
            let left = i % 2 == 0;
            let side = if left { -1.0 } else { 1.0 };
            let engine_drive = drive_torque
                * self.setup.drive_weights[i]
                * (1.0 + side * if axle == 0 { front_bias } else { rear_bias })
                / wheel.radius;
            let forward_drive = engine_drive * or(tyre.forward_speed, engine_drive) > 0.0;
            let drive = if self.setup.traction_control && driven && forward_drive && contact.grounded {
                sign(engine_drive)
                    * js_min(
                        engine_drive.abs(),
                        if axle == 0 { front_traction } else { rear_traction },
                    )
            } else {
                engine_drive
            };
            let state = self.state;
            let w = state.wheels[i];
            let speed = w.angular_vel * wheel.radius;
            let effective_mass = self.wheel_effective_mass(i);
            let rolling = if contact.grounded {
                self.rolling_resistance(i, js_max(0.0, loads[i]), w.angular_vel.abs(), contact.rolling_drag)
            } else {
                0.0
            };
            let mut free = speed + (drive - tyre.longitudinal) / effective_mass * dt;
            free -= sign(free) * js_min(free.abs(), rolling / effective_mass * dt);

            let pedal = state.brake
                * if axle == 0 {
                    1.0 + side * 0.85 * sin(state.steer_angle_rad)
                } else {
                    1.0
                };
            let rear_handbrake = axle == 1 && self.internals.handbrake_amount > 0.0;
            let pad = self.setup_fields.brake_pad_friction.map_or(1.0, |pad| pad[axle]);
            let brake = js_max(
                0.0,
                5.2 * brake_force[axle]
                    * (if axle == 0 { distribution } else { 1.0 - distribution })
                    * brake_radius[axle]
                    / wheel.radius
                    * pad
                    * pedal,
            );
            let stop = if rear_handbrake {
                free.abs() * 0.5 * self.internals.handbrake_amount
            } else {
                js_min(free.abs(), brake / effective_mass * dt)
            };
            let mut tread = free - sign(free) * stop;
            // Hill-start aid: no wheel may roll against the drive direction while it is active.
            if self.internals.hill_hold > 0.0 && contact.grounded && tread * sign(self.ratio()) < 0.0 {
                tread *= 1.0 - self.internals.hill_hold;
            }

            if contact.grounded {
                let road = tyre.forward_speed;
                let direction = sign(or(or(road, drive), tread));
                let road_speed = road.abs();
                let margin = js_max(
                    1.0,
                    road_speed * clamp((1.0 - 0.01 * state.speed_mps) * 0.45, 0.04, 0.45),
                );
                if anti_wheelspin > 0.0 && driven && tread * direction > road_speed + margin {
                    tread = direction * (road_speed + margin);
                }
                if anti_wheelskid > 0.0 && !rear_handbrake && state.brake > 0.0 && tread * direction < road_speed * 0.55
                {
                    tread = direction * road_speed * 0.55;
                }
                // Traction aid: hold driven tread speed near peak slip in the drive direction.
                let drive_sign = sign(drive);
                if self.setup.traction_control && driven && drive_sign != 0.0 {
                    let along = road * drive_sign;
                    let allowed = along + TRACTION_LAUNCH_MARGIN + TRACTION_SLIP_TARGET * js_max(0.0, along);
                    if tread * drive_sign > allowed {
                        tread = drive_sign * allowed;
                    }
                }
            } else if !driven {
                tread *= 1.0 - dt;
            }
            let ratio = self.ratio();
            let limit = if driven && ratio != 0.0 {
                state.max_rpm / ratio.abs()
            } else {
                5000.0
            };
            let mount = add(pose.origin, transform_direction(&pose.rotation, wheel.mount));
            let length = runtime.length;
            let w = &mut self.state.wheels[i];
            w.angular_vel = clamp(tread / wheel.radius, -limit * RPM_TO_RADIANS, limit * RPM_TO_RADIANS);
            w.spin_angle = wrap_angle(w.spin_angle + w.angular_vel * dt);
            w.world_pos = [
                mount[0] - pose.up[0] * length,
                mount[1] - pose.up[1] * length,
                mount[2] - pose.up[2] * length,
            ];
            w.compression = wheel.natural - length;
            w.grounded = contact.grounded;
            w.surface_name = contact.surface_name;
            w.slip_angle = tyre.slip_angle;
            w.slip_ratio = tyre.slip_ratio;
        }
    }
}
