//! Making and filling bodies and slots (`physics-core.md` 8).

use super::{body_mut, kind, lists, set_active};
use crate::data::CarModel;
use crate::track::ground::{Geometry, Ground, GroundCache};
use crate::world::body::STAGES;
use crate::world::car::control;
use crate::world::{Body, BodyId, BodyRecordId, CarId, ContactPoint, MaterialId, PropId, World};
use fr3_base::mem::{Cell16, Field};

use fr3_base::{Mat, Vec3, Vec4, r, vec3};

/// Least height of the car's lower body points above the model origin.
const LOWEST_BODY_POINT: f32 = 0.34;
/// Angular damping of a car at rest (0x8ecf78).
const CAR_ANGULAR_DAMPING: Vec3 = vec3(0.85, 1.5, 1.25);
/// Force tag of the tyre of the first wheel.
const TYRE_FORCE: u8 = 3;

/// What a body gets from the thing it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// The prop, `None` for a car or an unused body.
    pub prop: Option<PropId>,
    /// Bounding box of the model (unscaled): lower and upper corner.
    pub bounds: [Vec3; 2],
}

impl Shape {
    /// A body without a model: a cube of 2 m.
    pub const NONE: Self = Self {
        prop: None,
        bounds: [vec3(-1.0, -1.0, -1.0), vec3(1.0, 1.0, 1.0)],
    };
}

/// 0x4f9fe0: allocates the body of a slot, fills it and puts it into the list of its lap tenth. `model` is the car's
/// model; without one the body is one of the pool for props.
///
/// The slot of a car must have been filled before ([`init_slot`]).
pub fn create_body(w: &mut World, id: BodyId, model: Option<&CarModel>) {
    let mut body = Body::zero();
    body.slot = id.i() as i8;
    body.energy = 1000.0;
    body.may_collide = 1;
    let (shape, material) = if let Some(model) = model {
        w.slots[id.i()].radius = model.radius;
        body.kind = kind::CAR;
        body.linear_damping = 0.02;
        body.angular_damping = CAR_ANGULAR_DAMPING;
        body.points = car_points(model);
        let bounds = [model.box_min, model.box_max];
        (Shape { prop: None, bounds }, 4)
    } else {
        body.kind = kind::PROP;
        body.points = (0..8).map(|i| body_point(i, 0.0, 0.0)).collect();
        (Shape::NONE, 2)
    };
    body.point_count = body.points.len() as u8;
    w.bodies[id.i()] = Some(Box::new(body));
    w.physics.dead.insert(0, id);
    init_body(w, id, shape, material);
    w.slots[id.i()].list = lists::list_index(w.slots[id.i()].list_lap_fraction);
    set_active(w, id, true);
}

fn body_point(index: u8, restitution: f32, friction: f32) -> ContactPoint {
    ContactPoint {
        kind: 1,
        index,
        in_use: 1,
        restitution,
        friction,
        cache: GroundCache {
            ground: Ground {
                normal: Vec3::UP,
                ..Ground::default()
            },
            ..GroundCache::default()
        },
        ..ContactPoint::zero()
    }
}

/// The four wheels and the ten body points of a car. The right wheels mirror the left ones.
fn car_points(model: &CarModel) -> Vec<ContactPoint> {
    let mirrored = |p: Vec3| vec3(-p.x, p.y, p.z);
    let [front, _, rear, _] = model.hubs;
    let mut points = Vec::with_capacity(14);
    for (i, hub) in [front, mirrored(front), rear, mirrored(rear)].into_iter().enumerate() {
        points.push(ContactPoint {
            kind: 2,
            position: [hub.into(); STAGES],
            force_tag: TYRE_FORCE + i as u8,
            wheel: Some(Box::new(crate::world::Wheel {
                anchor: hub,
                ..Field::zero()
            })),
            ..body_point(i as u8, 0.3, 0.0)
        });
    }
    let (a, b) = (model.box_min, model.box_max);
    let low = if a.y > LOWEST_BODY_POINT {
        a.y
    } else {
        LOWEST_BODY_POINT
    };
    for (y, z) in [(low, b.z), (low, 0.0), (low, a.z), (b.y, b.z), (b.y, a.z)] {
        for x in [a.x, b.x] {
            let i = points.len() as u8;
            points.push(ContactPoint {
                position: [vec3(x, y, z).into(); STAGES],
                ..body_point(i, 0.0, if i < 10 { 0.0 } else { 0.005 })
            });
        }
    }
    points
}

/// 0x4fd860: empties the slot of a car and gives it the car's database records.
pub fn init_slot(w: &mut World, car: CarId, player: i32, model_id: i32) {
    let c = &w.cars[car.i()];
    let record = c.record.expect("the car has a database record");
    let db = &w.db.cars[record.i()];
    let slot = &mut w.slots[car.i()];
    *slot = Field::zero();
    slot.flag_1f8 = 1;
    slot.in_use = 1;
    slot.control_type = c.control;
    slot.player = if c.control == control::PLAYER_ACTIVE { player } else { 0 };
    slot.model_id = model_id;
    slot.gear = 2;
    slot.rpm = 1500.0;
    slot.value_230 = 1000.0;
    slot.value_238 = 100.0;
    slot.value_23c = 100.0;
    slot.car = Some(record);
    slot.setup = db.setup;
    slot.control = db.control;
    slot.brakes = db.brakes;
    slot.body_record = db.body;
    slot.engine = db.engine;
    slot.gearbox = db.gearbox;
    slot.material =
        w.db.materials
            .iter()
            .position(|m| m.name == "METAL")
            .map(MaterialId::new);
    let [front, rear] = db.tyres;
    slot.tyres = [front, front, rear, rear];
    if let Some(body) = db.body {
        slot.masses = w.db.masses(body).to_vec();
        slot.spheres = w.db.spheres(body).to_vec();
    }
}

/// 0x4fda80: resets what a car publishes in its slot; `full` also its records.
pub fn reset_slot(w: &mut World, body: BodyId, full: bool) {
    let s = &mut w.slots[body.i()];
    if full {
        s.player = 0;
        s.body = None;
        s.setup = None;
        s.car = None;
        s.control = None;
        s.gearbox = None;
        s.engine = None;
        s.brakes = None;
        s.body_record = None;
        s.masses.clear();
        s.spheres.clear();
        s.in_use = 0;
        s.model_id = -1;
        s.control_type = 1;
        s.tyres = [None; 4];
    }
    s.flag_1f8 = 1;
    s.gear = 2;
    s.backfire = 0;
    s.value_204 = 0;
    s.node = 0;
    s.wheel_travel = [0.0; 4];
    s.wheel_steer = [0.0; 4];
    s.wheel_camber = [0.0; 4];
    s.wheel_rpm = [0.0; 4];
    s.brake_glow = [0.0; 4];
    s.skid = [0; 4];
    s.list_lap_fraction = 0.0;
    s.lap_fraction = 0.0;
    s.value_230 = 1000.0;
    s.speed = 0.0;
    s.wind = Vec3::ZERO;
    s.rpm = 1500.0;
    s.value_238 = 100.0;
    s.value_23c = 100.0;
}

/// 0x4fb3d0: fills a body (again) from its car or prop: pose, mass, contact points and the ground under them.
///
/// The velocity, the angular momentum and the accumulators of a prop's body are **not** cleared: a body that is used again goes on moving.
pub fn init_body(w: &mut World, id: BodyId, shape: Shape, material: u8) {
    let is_car = body_mut(w, id).kind == kind::CAR;
    // pose, progress, lap fraction, node and scale of the owner
    let one = Vec4 {
        x: 1.0,
        y: 1.0,
        z: 1.0,
        w: 1.0,
    };
    let owner = if is_car {
        let c = &mut w.cars[id.i()];
        c.body = Some(id);
        Some((c.matrix, c.progress, c.u, c.node, one))
    } else {
        shape.prop.map(|p| {
            let p = &mut w.props[p.i()];
            p.body = Some(id);
            (p.matrix, p.progress, p.u, p.node, p.scale)
        })
    };
    let (pose, scale) = owner.map_or((Mat::IDENTITY, one), |o| (o.0, o.4));
    let slot = &mut w.slots[id.i()];
    slot.body = Some(id);

    let body = body_mut(w, id);
    body.material = material;
    body.prop = shape.prop;
    body.scale = scale;
    [body.box_min, body.box_max] = shape.bounds;
    for s in 0..body.stages() {
        let st = &mut body.state;
        *st.position[s] = pose.pos;
        st.attitude[s] = Mat {
            pos: st.attitude[s].pos,
            ..pose
        };
        st.delta_attitude[s] = Mat::ZERO;
    }
    if !is_car {
        fill_lists(w, id, shape.prop);
    }
    super::mass_properties(w, id);

    let body = body_mut(w, id);
    if is_car {
        body.angular_damping = CAR_ANGULAR_DAMPING;
        let st = &mut body.state;
        for cells in [
            &mut st.torque,
            &mut st.force,
            &mut st.velocity,
            &mut st.acceleration,
            &mut st.angular_momentum,
            &mut st.angular_velocity,
        ] {
            *cells = [Cell16::default(); STAGES];
        }
    } else {
        body.angular_damping = vec3(1.0, 1.0, 1.0);
        body.linear_damping = 1.0;
        let (a, b) = (body.box_min, body.box_max);
        let corners = [(a.y, b.z), (a.y, a.z), (b.y, b.z), (b.y, a.z)]
            .into_iter()
            .flat_map(|(y, z)| [vec3(a.x, y, z), vec3(b.x, y, z)]);
        for (p, corner) in body.points.iter_mut().zip(corners) {
            p.restitution = 0.01;
            p.friction = 0.6;
            p.kind = 1;
            p.position = [corner.into(); STAGES];
        }
    }
    body.touching = 0;
    body.next_free_force = 0;
    body.delta = Vec3::ZERO;

    let slot = &mut w.slots[id.i()];
    slot.flags = [1; 6];
    slot.value_308 = 1.0;
    slot.value_304 = 3.0;
    if let Some((_, progress, u, node, _)) = owner {
        slot.list_lap_fraction = u;
        slot.lap_fraction = progress;
        slot.node = node.into();
    }
    let natural = slot.setup.map(|s| w.db.setups[s.i()].natural_length);
    let geometry = w.geometry.clone();
    let default_surface = w.flow.default_surface;
    for (i, p) in body_mut(w, id).points.iter_mut().enumerate() {
        p.world = pose.rotate(*p.position[0]);
        if let Some(wheel) = &mut p.wheel {
            wheel.anchor_world = pose.rotate(wheel.anchor);
        }
        ground_under(p, &pose, &geometry);
        p.surface = default_surface;
        p.spin_state = 0;
        p.grounded = 0;
        p.bump = 0.0;
        p.surface_time = 0.0;
        p.probe_length = 1.0;
        p.probe_progress = 0.0;
        if p.wheel.is_some() {
            init_wheel(p, &pose, natural.map_or(0.0, |n| n[i / 2]));
        }
    }
}

/// Mass and sphere list of a prop's slot, when the slot has none yet: those of the prop's body record.
fn fill_lists(w: &mut World, id: BodyId, prop: Option<PropId>) {
    let record = match prop {
        Some(p) => w.props[p.i()].record,
        // 0x51e660("CUBE")
        None => w.db.bodies.iter().position(|b| b.name == "CUBE").map(BodyRecordId::new),
    };
    let Some(record) = record else { return };
    let slot = &mut w.slots[id.i()];
    if slot.masses.is_empty() {
        slot.masses = w.db.masses(record).to_vec();
    }
    if slot.spheres.is_empty() {
        slot.spheres = w.db.spheres(record).to_vec();
    }
}

/// First ground query of a point: both probes start from the ground under it.
fn ground_under(p: &mut ContactPoint, pose: &Mat, geometry: &Geometry) {
    let at = p.world.plus(pose.pos);
    geometry.query_cached(at.x, at.z, &mut p.cache);
    let ground = p.cache.ground;
    p.normal = ground.normal;
    p.ground = vec3(at.x, ground.height, at.z);
    p.probe1 = p.ground;
    p.probe2 = p.ground.plus(pose.forward);
    p.probe2.y = p.ground.y;
    p.probe1_normal = p.normal;
    p.probe2_normal = p.normal;
    p.probe_direction = pose.forward;
    set_texture(p, geometry);
}

/// 0x466ed0: texture of the cached triangle.
pub(super) fn set_texture(p: &mut ContactPoint, geometry: &Geometry) {
    let surface = p.cache.ground.triangle.and_then(|t| geometry.surface(t));
    p.texture = surface.map_or(-1, |(texture, _)| Geometry::surface_word(texture));
    if let Some((texture, _)) = surface {
        p.texture_index = texture as i32;
    }
}

/// The part of a contact point that only wheels have: unloaded, straight ahead.
fn init_wheel(p: &mut ContactPoint, pose: &Mat, natural_length: f32) {
    let Some(w) = &mut p.wheel else { return };
    w.direction = vec3(0.0, 0.0, 1.0);
    let roll = (-r(pose.right.y)).atan2(pose.up.y).s();
    w.basis = Mat::from_direction(pose.rotate(w.direction), roll, Vec3::ZERO);
    w.force = Vec3::ZERO;
    w.applied = Vec3::ZERO;
    w.relaxed = Vec3::ZERO;
    w.max_lateral = 0.0;
    w.max_longitudinal = 0.0;
    w.ground_camber_cos = 0.0;
    w.camber = 0.0;
    w.angle_step = 0.0;
    w.angle = 0.0;
    w.grip_force = 0.0;
    w.friction = 0.0;
    w.extra_grip = 0.0;
    w.rpm = 0.0;
    w.steer_angle = 0.0;
    w.raw_slip_angle = 0.0;
    w.slip_angle = 0.0;
    w.slip = 0.0;
    w.lateral_coefficient = 0.0;
    w.longitudinal_coefficient = 0.0;
    w.delta_deflection = 0.0;
    w.spring = [0.0; STAGES];
    w.acceleration = [0.0; STAGES];
    w.damper = [0.0; STAGES];
    w.velocity = [0.0; STAGES];
    for (s, position) in p.position.iter_mut().enumerate() {
        position.y = 0.0;
        w.deflection[s] = (r(w.anchor.y) - position.y - natural_length).s();
    }
}
