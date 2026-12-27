//! Movable props (`collision.md` 8). Owner: sim-collision.

mod contact;
mod create;

pub use contact::first_contacts;
pub use create::{
    Cones, FIRST_LIMITS, add_mode_prop, add_track_props, build_segments, cone, create, create_segments, models, shape,
};
pub(crate) use create::{body_record, nearest};

use crate::core;
use crate::track::progress;
use crate::world::props::prop_flags;
use crate::world::{BodyId, Prop, PropId, World};
use fr3_base::mem::{Diff, Error, Field, Loader};
use fr3_base::{Vec3, r, vec3};

/// Seconds between two looks at a prop.
const INTERVAL: f32 = 5.0;
/// Ten times the energy over the squared distance of the nearest car: below this an awake prop goes to rest (0x55cd30).
const REST: f32 = 2.75;
/// Squared distance of a car that keeps a prop where it is, m2 (0x55cd38).
const NEAR: f32 = 10_000.0;
/// A prop that stands higher than this when it is removed is no longer drawn, m (0x55cd34).
const TALL: f32 = 0.3;
/// Where the body of a removed prop goes.
const OUT_OF_WORLD: Vec3 = vec3(0.0, 9000.0, 0.0);

/// Measures of the model of a prop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PropShape {
    /// Handle of the model in the original, 0 in a race that the port made.
    pub handle: u32,
    /// Bounding box.
    pub bounds: [Vec3; 2],
    /// Bounding radius (0x43f2b0).
    pub radius: f32,
}

impl PropShape {
    /// Reads the measures behind a model handle; zero when an image does not hold the model tables.
    pub fn of_model(m: &Loader, handle: u32) -> Self {
        Self::read(m, handle).unwrap_or(Self {
            handle,
            ..Self::default()
        })
    }

    fn read(m: &Loader, handle: u32) -> Result<Self, Error> {
        let none = Self {
            handle,
            ..Self::default()
        };
        if handle >> 16 == 0xffff {
            return Ok(none);
        }
        let table = |handle: u32| 0x75_1b40 + (handle >> 8 & 0xf) * 0x118;
        // 0x438810
        let model = m.ptr(table(handle) + 0x1c)? + (handle >> 16) * 0x5c;
        // 0x43e360, 0x43f240: the mesh whose box counts
        let meshes = m.ptr(table(handle) + 0x20)?;
        let index = |at: u32| m.get::<i16>(model + at).map(|i| i as u32);
        let mesh = if index(6)? != 0 {
            index(6)?
        } else if index(4)? != 0 {
            index(4)?
        } else if index(2)? != 0 {
            m.ptr(model)? >> 16
        } else if m.get::<u8>(model + 0x11)? != 0 {
            m.ptr(m.ptr(model + 0x58)?)? >> 16
        } else {
            return Ok(none);
        };
        let [min_x, max_x, min_y, max_y, min_z, max_z]: [f32; 6] = m.get(meshes + mesh * 0x58 + 0x10)?;
        Ok(Self {
            handle,
            bounds: [vec3(min_x, min_y, min_z), vec3(max_x, max_y, max_z)],
            radius: m.get(model + 0x48)?,
        })
    }
}

impl Field for PropShape {
    fn zero() -> Self {
        Self::default()
    }
    /// Box and radius are compared; the handle has no meaning in the port.
    fn diff(&self, o: &Self, d: &mut Diff) {
        d.field("bounds", &self.bounds, &o.bounds);
        d.field("radius", &self.radius, &o.radius);
    }
}

fn body(w: &mut World, id: BodyId) -> &mut crate::world::Body {
    super::body(&mut w.bodies, id)
}

fn has(prop: &Prop, flag: u8) -> bool {
    prop.flags & flag != 0
}

/// 0x4eae10: the lap segment that holds a lap fraction, or one `offset` places after it. None from 0.999999 on.
fn segment(w: &World, u: f32, offset: i32) -> Option<usize> {
    let i = w.segments.iter().position(|s| u >= s.range[0] && u < s.range[1])?;
    Some((i as i32 + offset).rem_euclid(w.segments.len() as i32) as usize)
}

/// 0x50afe0: a body for a prop that wakes up. `hitter` is not taken. When all are in use, one is taken from the prop that moves least and
/// longest.
fn take_body(w: &mut World, hitter: BodyId) -> BodyId {
    let now = w.clock.game_time;
    if let Some(body) = w.physics.last_freed.take() {
        // 0x8f24c8 + 4 * slot: the first body of the pool has slot 6
        w.physics.pool_times[body.i() - 6] = now;
        return body;
    }
    let (mut least, mut chosen) = (f32::MAX, 0);
    for (i, &id) in w.physics.pool.clone().iter().enumerate() {
        if id == hitter {
            continue;
        }
        let energy = body(w, id).energy;
        let age = (r(now) - w.physics.pool_times[i]).s();
        if energy < 2.0 && age > 0.0 {
            chosen = i;
            break;
        }
        let worth = if age > 0.0 {
            (r(energy) / (r(age) * age).s()).s()
        } else {
            f32::MAX
        };
        if worth <= least {
            (least, chosen) = (worth, i);
        }
    }
    let id = w.physics.pool[chosen];
    if body(w, id).prop.is_some() {
        free_body(w, id);
    }
    if w.physics.last_freed == Some(id) {
        w.physics.last_freed = None;
    }
    w.physics.pool_times[chosen] = now;
    id
}

/// 0x50b0f0: the prop comes to rest where it is, even in mid-air. Its body is the next one that is handed out.
fn free_body(w: &mut World, id: BodyId) {
    let Some(prop) = body(w, id).prop.take() else { return };
    w.props[prop.i()].body = None;
    core::set_active(w, id, false);
    w.physics.last_freed = Some(id);
    let new = segment(w, w.props[prop.i()].u, 0);
    let old = w.segments.iter().position(|s| s.props.contains(&prop));
    if let Some(new) = new
        && old != Some(new)
    {
        for s in &mut w.segments {
            s.props.retain(|&p| p != prop);
        }
        w.segments[new].props.insert(0, prop);
    }
}

/// 0x4d9de0 for every prop: pose of the awake ones, and every 5 s rest, reset or removal.
pub fn update(w: &mut World) {
    for prop in w.prop_updates.clone() {
        if has(&w.props[prop.i()], prop_flags::IN_PLAY) {
            update_one(w, prop);
        }
    }
}

fn update_one(w: &mut World, id: PropId) {
    let i = id.i();
    let timer = (r(w.props[i].timer) - w.clock.tick_dt).s().clamp(0.0, 10_000.0);
    if let Some(b) = w.props[i].body {
        // the place on the track follows the pose of the tick before
        let p = &mut w.props[i];
        progress::follow(&w.line, p.matrix.pos, &mut p.node, &mut p.progress, &mut p.u);
        let s = &body(w, b).state;
        let mut matrix = s.attitude[0];
        matrix.pos = *s.position[0];
        let velocity = *s.velocity[0];
        let p = &mut w.props[i];
        p.matrix = matrix;
        p.velocity = velocity;
        let (p, slot) = (&w.props[i], &mut w.slots[b.i()]);
        slot.lap_fraction = p.progress;
        slot.list_lap_fraction = p.u;
        slot.node = p.node.into();
    }
    if timer > 0.0 {
        w.props[i].timer = timer;
        return;
    }
    if let Some(b) = w.props[i].body
        && r(body(w, b).energy) * 10.0f32 / w.props[i].near_squared < REST
    {
        free_body(w, b);
    }
    let p = &w.props[i];
    if (has(p, prop_flags::TOUCHED) || p.body.is_some()) && p.linked && !car_near(w, p) {
        if has(p, prop_flags::RESETTABLE) {
            let p = &mut w.props[i];
            p.flags &= !prop_flags::TOUCHED;
            p.matrix = p.start;
        } else {
            remove(w, id);
        }
        if let Some(b) = w.props[i].body {
            free_body(w, b);
        }
    }
    w.props[i].timer = INTERVAL;
}

/// Whether any car of the race is within 100 m, straight or along the track from where the prop **stood at the start**.
fn car_near(w: &World, p: &Prop) -> bool {
    w.car_order.iter().any(|&car| {
        let c = &w.cars[car.i()];
        let straight = p.matrix.pos.distance_squared(c.matrix.pos).s();
        let along = (r(c.u) - p.start_u) * w.line.length;
        let along = (along * along.s()).s();
        (if straight >= along { along } else { straight }) < NEAR
    })
}

/// 0x4da215 and 0x4da330: out of play for the rest of the race. What lies flat stays in the picture.
fn remove(w: &mut World, id: PropId) {
    let p = &mut w.props[id.i()];
    let d = p.record.map_or(Vec3::ZERO, |b| w.db.bodies[b.i()].dimensions);
    let corners = [d, vec3(-d.x, d.y, d.z), vec3(d.x, d.y, -d.z)];
    p.drawn = !corners.iter().any(|&c| p.matrix.rotate(c).y.abs() > TALL);
    p.flags &= !prop_flags::IN_PLAY;
    if let Some(b) = p.body {
        *body(w, b).state.position[0] = OUT_OF_WORLD;
    }
}
