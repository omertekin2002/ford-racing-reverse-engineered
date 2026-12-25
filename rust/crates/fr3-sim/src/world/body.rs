//! Rigid bodies, their contact points and wheels, and the per-slot record. Keeper: sim-core (wheels: sim-tyres).

use super::ids::{BodyId, BodyKind, BodyRecordId, BrakesId, CarRecordId, ControlId, EngineId, GearboxId, MaterialId};
use super::ids::{PropId, SetupId, TyreId};
use super::records::MassElement;
use crate::track::ground::GroundCache;
use fr3_base::mem::{Cell16, Diff, Error, Field, Loader, Original};
use fr3_base::{Mat, Vec3, Vec4, original};

/// Number of integrator stages of a car. Other bodies use stage 0 only.
pub const STAGES: usize = 5;
/// Number of body slots: 0..=5 cars, 6..=25 props.
pub const SLOTS: usize = 26;

/// The state block of a body (`physics-core.md` 3.2). Stage 0 is the state, 1..=4 are scratch of the integrator.
///
/// The inertia matrices have no position row; it is 0.
#[derive(Clone, Debug)]
pub struct BodyState {
    /// Rows right, up, forward in world axes. +0.
    pub attitude: [Mat; STAGES],
    /// Change of the attitude per second. +0x140 (other bodies +0x40).
    pub delta_attitude: [Mat; STAGES],
    /// Inertia tensor in body axes. +0x280 (+0x80).
    pub inertia: Mat,
    /// Its inverse. +0x2c0 (+0xc0).
    pub inverse_inertia: Mat,
    /// "inverse_world_inertia_tensor": in fact in body axes. +0x300 (+0x100).
    pub inverse_world_inertia: [Mat; STAGES],
    /// Torque accumulator, world axes. +0x440 (+0x140).
    pub torque: [Cell16; STAGES],
    /// Force accumulator, world axes. +0x490 (+0x150).
    pub force: [Cell16; STAGES],
    /// Angular momentum, **body** axes. +0x4e0 (+0x160).
    pub angular_momentum: [Cell16; STAGES],
    /// Angular velocity, **body** axes. +0x530 (+0x170).
    pub angular_velocity: [Cell16; STAGES],
    /// Position of the model origin. +0x580 (+0x180).
    pub position: [Cell16; STAGES],
    /// Velocity of the centre of gravity. +0x5d0 (+0x190).
    pub velocity: [Cell16; STAGES],
    /// +0x620 (+0x1a0).
    pub acceleration: [Cell16; STAGES],
}

impl BodyState {
    /// Reads the block of a car (`stages` = 5) or of another body (1); unused stages are zero.
    pub fn load(m: &Loader, at: u32, stages: u32) -> Result<Self, Error> {
        fn stage<T: Original>(m: &Loader, at: u32, n: u32) -> Result<[T; STAGES], Error> {
            let mut v = <[T; STAGES]>::zero();
            for (i, x) in v.iter_mut().enumerate().take(n as usize) {
                *x = m.get(at + i as u32 * T::SIZE)?;
            }
            Ok(v)
        }
        let n = stages;
        let v = at + 0xc0 * n + 0x80;
        Ok(Self {
            attitude: stage(m, at, n)?,
            delta_attitude: stage(m, at + 0x40 * n, n)?,
            inertia: m.get(at + 0x80 * n)?,
            inverse_inertia: m.get(at + 0x80 * n + 0x40)?,
            inverse_world_inertia: stage(m, at + 0x80 * n + 0x80, n)?,
            torque: stage(m, v, n)?,
            force: stage(m, v + 0x10 * n, n)?,
            angular_momentum: stage(m, v + 0x20 * n, n)?,
            angular_velocity: stage(m, v + 0x30 * n, n)?,
            position: stage(m, v + 0x40 * n, n)?,
            velocity: stage(m, v + 0x50 * n, n)?,
            acceleration: stage(m, v + 0x60 * n, n)?,
        })
    }
}

impl Field for BodyState {
    fn zero() -> Self {
        Self {
            attitude: Field::zero(),
            delta_attitude: Field::zero(),
            inertia: Field::zero(),
            inverse_inertia: Field::zero(),
            inverse_world_inertia: Field::zero(),
            torque: Field::zero(),
            force: Field::zero(),
            angular_momentum: Field::zero(),
            angular_velocity: Field::zero(),
            position: Field::zero(),
            velocity: Field::zero(),
            acceleration: Field::zero(),
        }
    }
    fn diff(&self, o: &Self, d: &mut Diff) {
        d.field("attitude", &self.attitude, &o.attitude);
        d.field("delta_attitude", &self.delta_attitude, &o.delta_attitude);
        d.field("inertia", &self.inertia, &o.inertia);
        d.field("inverse_inertia", &self.inverse_inertia, &o.inverse_inertia);
        d.field(
            "inverse_world_inertia",
            &self.inverse_world_inertia,
            &o.inverse_world_inertia,
        );
        d.field("torque", &self.torque, &o.torque);
        d.field("force", &self.force, &o.force);
        d.field("angular_momentum", &self.angular_momentum, &o.angular_momentum);
        d.field("angular_velocity", &self.angular_velocity, &o.angular_velocity);
        d.field("position", &self.position, &o.position);
        d.field("velocity", &self.velocity, &o.velocity);
        d.field("acceleration", &self.acceleration, &o.acceleration);
    }
}

original! {
    /// Rigid body (`physics-core.md` 3.1): list node + 0x20. Its index is its slot.
    pub struct Body: 0xbc {
        /// Slot; -1 stands for slot 0.
        0x00 slot: i8,
        /// 2 = prop, 5 = car. (1, 3 and 4 never occur.)
        0x01 kind: u8,
        /// Inactive bodies are in the dead list and are not stepped.
        0x02 active: u8,
        0x03 may_collide: u8,
        /// Material or surface number.
        0x04 material: u8,
        /// Number of contact points: car 14, prop 8.
        0x05 point_count: u8,
        /// Points that touched in the last substep.
        0x06 touching: u8,
        0x07 next_free_force: u8,
        /// The prop that this body moves. The original has the entity here; a car's body has the car's index.
        0x0c prop: Option<PropId> = |m, at| Ok(m.id_of(m.ptr(at + 0x0c)?)),
        0x10 mass: f32,
        0x14 inverse_mass: f32,
        /// Props: energy, the replacement priority of the pool.
        0x18 energy: f32,
        /// atan2(forward.x, forward.z).
        0x1c heading: f32,
        /// Contact bits for the AI (`collision.md` 10), 1 at the start of a tick.
        0x20 contact_flags: i32,
        /// dot(forward, normal) of the last contact.
        0x24 contact_dot: f32,
        /// Nearest distance of this tick.
        0x28 contact_range: f32,
        0x2c state: BodyState = |m, at| {
            let stages = if m.get::<u8>(at + 1)? == 5 { 5 } else { 1 };
            BodyState::load(m, m.ptr(at + 0x2c)?, stages)
        },
        /// Centre of gravity, body axes.
        0x3c cg: Vec3,
        /// Car: movement of the centre of gravity in the last substep. Prop: velocity.
        0x4c delta: Vec3,
        /// Angular damping per axis for the next substep.
        0x5c angular_damping: Vec3,
        /// Centre of gravity in world axes, relative to the position. Latched at the start of the substep.
        0x6c cg_world: Vec3,
        /// Scale x, y, z and mass scale of a prop; 1 for cars.
        0x7c scale: Vec4,
        /// Angular velocity in world axes, **latched at the start of the substep**.
        0x8c w_world: Vec3,
        0x9c points: Vec<ContactPoint> = |m, at| {
            m.array(m.ptr(at + 0x9c)?, m.get::<u8>(at + 5)? as usize)
        },
        0xa0 box_min: Vec3,
        0xac box_max: Vec3,
        /// Car 0.02, prop 1.
        0xb8 linear_damping: f32,
    }

    /// Contact point (`physics-core.md` 3.3, `car-tyres-suspension.md` 3): 0..=3 the wheels FL FR RL RR of a car, 4..=13 its
    /// body points.
    pub struct ContactPoint: 0x10c {
        /// Body axes, one per stage. For a wheel y is the lowest point of the tyre.
        0x000 position: [Cell16; 5],
        /// In world axes, without the body's position.
        0x050 world: Vec3,
        /// 1 body point, 2 wheel.
        0x060 kind: i32,
        0x064 texture_index: i32,
        0x068 texture: i32,
        0x06c friction: f32,
        0x070 restitution: f32,
        0x074 normal: Vec3,
        /// From probe 1 to probe 2, unit length in space.
        0x084 probe_direction: Vec3,
        /// Ground point.
        0x094 ground: Vec3,
        0x0a4 probe1: Vec3,
        0x0b4 probe1_normal: Vec3,
        0x0c4 probe2: Vec3,
        0x0d4 probe2_normal: Vec3,
        0x0e4 probe_length: f32,
        /// Progress along the probe pair, m.
        0x0e8 probe_progress: f32,
        /// Seconds on the present surface.
        0x0ec surface_time: f32,
        /// Bump height, m.
        0x0f0 bump: f32,
        0x0f4 inverse_probe_length: f32,
        /// Cache of the ground query: triangle, place, height and normal of the last hit.
        0x0f8 cache: GroundCache = |m, at| crate::track::ground::cache(m, at),
        0x0fc grounded: u8,
        /// Wheels only.
        0x100 wheel: Option<Box<Wheel>>,
        0x104 index: u8,
        /// The point is tested against the ground.
        0x105 in_use: u8,
        /// Surface id ([`super::Records::surfaces`]).
        0x106 surface: u8,
        0x107 force_tag: u8,
        /// Wheel: 0 rolling, 2 wheelspin, 3 locked (`car-drivetrain.md` 13.4).
        0x108 spin_state: u8,
    }

    /// Wheel (`car-tyres-suspension.md` 3).
    pub struct Wheel: 0x158 {
        /// Basis of the contact patch: right, up, forward.
        0x000 basis: Mat,
        /// Hub in body axes.
        0x040 anchor: Vec3,
        0x050 anchor_world: Vec3,
        /// (sin, 0, cos) of the steering angle, world axes.
        0x060 direction: Vec3,
        /// Tyre force in world axes with the opposite sign.
        0x070 force: Vec3,
        /// Relaxed lateral force in x.
        0x080 relaxed: Vec3,
        /// x: lateral force, z: longitudinal reaction for the wheel spin.
        0x090 applied: Vec3,
        /// Lateral force available at 14 degrees.
        0x0a0 max_lateral: f32,
        /// Longitudinal force available at 14 % slip.
        0x0a4 max_longitudinal: f32,
        /// Grip force F.
        0x0a8 grip_force: f32,
        0x0ac friction: f32,
        0x0b0 grip: f32,
        /// Always 0.
        0x0b4 extra_grip: f32,
        /// Camber against the body, rad.
        0x0b8 camber: f32,
        /// Camber against the ground, rad.
        0x0bc ground_camber: f32,
        0x0c0 ground_camber_cos: f32,
        0x0c4 rpm: f32,
        /// Turn in the last substep, rad.
        0x0c8 angle_step: f32,
        0x0cc angle: f32,
        0x0d0 steer_angle: f32,
        0x0d4 slip_angle: f32,
        /// Percent.
        0x0d8 slip: f32,
        /// Signed cosine of the slip angle.
        0x0dc raw_slip_angle: f32,
        0x0e0 raw_slip: f32,
        0x0e4 lateral_coefficient: f32,
        0x0e8 longitudinal_coefficient: f32,
        0x0ec delta_deflection: f32,
        /// Spring force by stage.
        0x0f0 spring: [f32; 5],
        0x104 acceleration: [f32; 5],
        0x118 damper: [f32; 5],
        0x12c velocity: [f32; 5],
        /// Deflection by stage.
        0x140 deflection: [f32; 5],
        0x154 driven: u8,
    }

    /// Slot record 0x8ecf88 + 0x31c * slot (`physics-core.md` 3.5): what a body publishes and its database records.
    pub struct Slot: 0x31c {
        /// Always 0.
        0x000 wind: Vec3,
        /// Collision spheres placed in the world in this substep.
        0x010 placed_spheres: [Vec4; 30],
        0x1f0 body: Option<BodyId>,
        /// Collision list 0..=9 of the body.
        0x1f4 list: i32,
        /// 1 since the slot was filled.
        0x1f8 flag_1f8: i32,
        /// Control type of the car when it was made.
        0x1fc control_type: i32,
        /// Human player, 0 for others.
        0x200 player: i32,
        0x204 value_204: i32,
        /// Node of the track line.
        0x208 node: i32,
        /// -1, 0, 1 ...
        0x20c gear: i32,
        /// Skid state per wheel for sound and effects (`car-tyres-suspension.md` 13).
        0x210 skid: [i32; 4],
        0x220 model_id: i32,
        /// Bounding radius of the model (0x43f2b0), 0 when an image does not hold the model table.
        0x220 radius: f32 = |m, at| Ok(crate::collision::props::PropShape::of_model(m, m.ptr(at + 0x220)?).radius),
        0x224 lap_fraction: f32,
        /// The lap fraction that chooses the collision list.
        0x228 list_lap_fraction: f32,
        0x22c rpm: f32,
        0x230 value_230: f32,
        /// Speed in the car's own floor plane, never negative.
        0x234 speed: f32,
        0x238 value_238: f32,
        0x23c value_23c: f32,
        0x240 wheel_travel: [f32; 4],
        0x250 wheel_steer: [f32; 4],
        0x260 wheel_camber: [f32; 4],
        0x270 wheel_rpm: [f32; 4],
        /// Only ever 0.
        0x280 brake_glow: [f32; 4],
        0x290 car: Option<CarRecordId>,
        0x294 setup: Option<SetupId>,
        0x298 control: Option<ControlId>,
        0x29c brakes: Option<BrakesId>,
        0x2a0 body_record: Option<BodyRecordId>,
        0x2a4 engine: Option<EngineId>,
        0x2a8 gearbox: Option<GearboxId>,
        0x2ac material: Option<MaterialId>,
        /// Per wheel.
        0x2b0 tyres: [Option<TyreId>; 4],
        0x2c0 masses: Vec<MassElement> = |m, at| m.linked_list(at + 0x2c0, 0x18),
        0x2c4 spheres: Vec<Vec4> = |m, at| super::records::spheres(m, at + 0x2c4),
        0x2c8 spheres_placed: i32,
        0x2cc mark_2cc: i32,
        /// The car touched a wall in this tick.
        0x2d0 wall_hit: i32,
        0x2d4 car_hit: i32,
        0x2d8 body_on_ground: i32,
        0x2dc mark_2dc: i32,
        /// Over-run at high rpm: exhaust flame.
        0x2e0 backfire: i32,
        0x2e4 gear_changed: i32,
        0x2e8 mark_2e8: i32,
        0x2ec mark_2ec: i32,
        /// Dump-valve sound cooldown, s.
        0x2f0 dump_valve_timer: f32,
        /// Impact cooldown shared by sound and rumble, s.
        0x2f4 impact_timer: f32,
        /// Exhaust flame time left, s.
        0x2f8 flame_timer: f32,
        0x304 value_304: f32,
        0x308 value_308: f32,
        /// +0x30e of these: angular damping is updated.
        0x30d flags: [u8; 6],
        0x31a in_use: u8,
    }
}

/// The body lists and constants of `physics.c`.
#[derive(Clone, Debug, Default)]
pub struct Physics {
    /// Active bodies by tenth of the lap (0x8ecf40), head first. The order decides the order of contacts.
    pub lists: [Vec<BodyId>; 10],
    /// Inactive bodies (0x594894).
    pub dead: Vec<BodyId>,
    /// The 20 bodies for props (0x8f2490).
    pub pool: Vec<BodyId>,
    /// The body released last: the next one handed out (0x594a54).
    pub last_freed: Option<BodyId>,
    /// Game time at which each body of the pool was taken (0x8f24e0).
    pub pool_times: [f32; 20],
}

impl Physics {
    /// Reads lists and pool; the bodies must be registered.
    pub fn load(m: &Loader) -> Result<Self, Error> {
        let list = |root: u32| -> Result<Vec<BodyId>, Error> {
            node_addresses(m, root)?
                .into_iter()
                .map(|b| {
                    m.id_of::<BodyKind>(b).ok_or(Error::UnknownPointer {
                        at: root,
                        target: b,
                        kind: "body",
                    })
                })
                .collect()
        };
        let mut lists: [Vec<BodyId>; 10] = Default::default();
        for (i, l) in lists.iter_mut().enumerate() {
            *l = list(m.ptr(0x8e_cf40 + 4 * i as u32)?)?;
        }
        Ok(Self {
            lists,
            dead: list(m.ptr(0x59_4894)?)?,
            pool: m
                .get::<[Option<BodyId>; 20]>(0x8f_2490)?
                .into_iter()
                .flatten()
                .collect(),
            last_freed: m.get(0x59_4a54)?,
            pool_times: m.get(0x8f_24e0)?,
        })
    }
}

/// Addresses of the objects of an exe list: first node at root + 0x10, next at node + 0x10, object at node + 0x20.
pub fn node_addresses(m: &Loader, root: u32) -> Result<Vec<u32>, Error> {
    let mut out = Vec::new();
    let mut n = if root == 0 { 0 } else { m.ptr(root + 0x10)? };
    while n != 0 {
        out.push(n + 0x20);
        n = m.ptr(n + 0x10)?;
    }
    Ok(out)
}

impl Field for Physics {
    fn zero() -> Self {
        Self::default()
    }
    fn diff(&self, o: &Self, d: &mut Diff) {
        let all = |p: &Self| -> Vec<Vec<Option<BodyId>>> {
            let some = |l: &Vec<BodyId>| l.iter().copied().map(Some).collect();
            p.lists.iter().chain([&p.dead, &p.pool]).map(some).collect()
        };
        d.field("lists", &all(self), &all(o));
        d.field("last_freed", &self.last_freed, &o.last_freed);
        d.field("pool_times", &self.pool_times, &o.pool_times);
    }
}
