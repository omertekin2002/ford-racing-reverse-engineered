//! What a camera looks at, its axes and its field of view (`camera.md` 4, 5, 7.4, 7.5).

use super::eye::{self, car_centre};
use super::{director_of, driving_camera, shake};
use crate::world::camera::{Blend, group, subtype};
use crate::world::{CameraId, Car, World};
use fr3_base::{Mat, Vec3, r};

/// 0x55c6ac.
const DEGREES: f32 = 57.295_78;
/// Smallest automatic field of view, degrees (0x55c6a8).
const LEAST_FOV: f32 = 5.0;
/// Half width that the zoom keeps in the picture, m (0x55c818).
const FRAME: f32 = 2.2;
/// Farther than this the look-at point jumps, m (0x55c6b4).
const JUMP: f32 = 5.0;

/// 0x4d32f0: a camera begins to film. `store`: its group becomes the setting of the player.
pub(super) fn activate(w: &mut World, camera: CameraId, store: bool) {
    w.cameras[camera.i()].time = 0.0;
    eye::init(w, camera);
    reset(w, camera);
    let c = &w.cameras[camera.i()];
    if store && matches!(c.group, group::BONNET | group::CHASE_HIGH | group::CHASE_LOW) {
        let (player, group) = (director_of(w, camera).player as usize, c.group);
        if let Some(s) = w.settings.get_mut(player) {
            s.camera = group;
        }
    }
    reset_type(w, camera);
}

/// 0x4d3360: eye, look-at point and shake begin anew.
pub(super) fn reset(w: &mut World, camera: CameraId) {
    let position = w.mountings[camera.i()].position;
    let velocity = subject(w, camera).map_or(Vec3::ZERO, |c| c.velocity);
    let look_at = target(w, camera);
    let c = &mut w.cameras[camera.i()];
    c.velocity = if tracks(c.subtype) { velocity } else { Vec3::ZERO };
    c.matrix.pos = position;
    c.look_at = look_at;
    if let Some(s) = &mut c.shake {
        shake::reset(s);
    }
}

/// 0x4d34b0: the data of the camera's subtype begin anew.
pub(super) fn reset_type(w: &mut World, camera: CameraId) {
    let c = &w.cameras[camera.i()];
    match c.subtype {
        kind if tracks(kind) && c.group == group::TV_TRACK => {
            // 0x4d3530
            let Some(velocity) = subject(w, camera).map(|c| c.velocity) else {
                return;
            };
            let look_at = target(w, camera);
            let c = &mut w.cameras[camera.i()];
            (c.velocity, c.look_at) = (velocity, look_at);
        }
        subtype::SUBJECT_TRANSITION => {
            w.cameras[camera.i()].transition = Some(Box::new(Blend::START));
            begin_hand_over(w, camera);
        }
        _ => {}
    }
}

fn tracks(kind: i32) -> bool {
    matches!(kind, subtype::ARTIST_TRACK | subtype::TRACK)
}

fn subject(w: &World, camera: CameraId) -> Option<&Car> {
    director_of(w, camera).subject.map(|car| &w.cars[car.i()])
}

/// 0x4d5770: remembers how far the ideal eye and look-at point of the old car are from those of the new one.
fn begin_hand_over(w: &mut World, camera: CameraId) {
    let director = super::director_index(w, camera);
    let d = &w.directors[director];
    let (Some(driving), Some(new), Some(old)) = (d.previous, d.subject, d.previous_subject) else {
        return;
    };
    super::follow(w, director, old);
    let old_target = target(w, driving);
    let old_eye = eye::ideal(w, driving).unwrap_or_default();
    super::follow(w, director, new);
    let new_target = target(w, driving);
    let new_eye = eye::ideal(w, driving).unwrap_or_default();
    let fov = w.cameras[driving.i()].fov;
    let c = &mut w.cameras[camera.i()];
    c.matrix.pos = old_eye;
    c.look_at = old_target;
    c.fov = fov;
    if let Some(b) = &mut c.transition {
        b.distance = old_target.minus(new_target);
    }
    let m = &mut w.mountings[camera.i()];
    m.position = old_eye;
    if let Some(b) = &mut m.transition {
        b.distance = old_eye.minus(new_eye);
    }
}

/// 0x4d5180: the point to look at, without lag and shake.
pub(super) fn target(w: &World, camera: CameraId) -> Vec3 {
    let c = &w.cameras[camera.i()];
    let d = director_of(w, camera);
    let Some(car) = subject(w, camera) else {
        return Vec3::ZERO;
    };
    let fixed = |offset: Vec3| car_centre(car).plus(car.matrix.rotate(offset));
    match c.subtype {
        subtype::ARTIST_TRACK | subtype::HILL_CLIMB | subtype::TRACK => {
            // 0x4d59b0
            let mut p = car_centre(car).plus(eye::lead(car, d));
            p.y = (r(p.y) + 0.5f32).s();
            p
        }
        subtype::SUBJECT_TRANSITION => match (d.previous, &c.transition) {
            // 0x4d5640
            (Some(driving), Some(b)) => b.point(fixed(w.cameras[driving.i()].look_at_offset)),
            _ => fixed(c.look_at_offset),
        },
        _ => fixed(c.look_at_offset),
    }
}

/// 0x4d3fd0: moves a camera by one tick. `step`: how much older it gets.
pub(super) fn update(w: &mut World, camera: CameraId, step: f32) {
    eye::update(w, camera, false);
    let position = w.mountings[camera.i()].position;
    let c = &mut w.cameras[camera.i()];
    c.time = (r(c.time) + step).s();
    c.matrix.pos = position;
    let Some(model) = c.model.clone() else {
        // 0x4d4070
        look(w, camera);
        zoom(w, camera);
        return;
    };
    // 0x4d4260
    if model.zooms() {
        zoom(w, camera);
    } else {
        c.fov = (r(model.pose(c.time).1) * DEGREES).s();
    }
    if model.follows() {
        look(w, camera);
    } else {
        // 0x4d42e0
        let c = &w.cameras[camera.i()];
        let mut axes = model.pose(c.time).0;
        if c.subtype == subtype::ARTIST_CAR
            && let Some(car) = subject(w, camera)
        {
            axes = axes.times(&car.matrix);
        }
        w.cameras[camera.i()].matrix = Mat { pos: position, ..axes };
    }
}

/// 0x4d4090: turns the camera to its look-at point.
fn look(w: &mut World, camera: CameraId) {
    let mut p = target(w, camera);
    let c = &mut w.cameras[camera.i()];
    if let Some(s) = &mut c.shake
        && s.on
    {
        shake::update(s, &c.matrix, w.clock.tick_dt, &mut w.rng.game);
        p = p.plus(s.offset);
    }
    // 0x4d46e0
    let p = match c.subtype {
        kind if tracks(kind) => spring(w, camera, p),
        subtype::INTRO_PROGRAMMED => swoop(w, camera),
        subtype::SUBJECT_TRANSITION => hand_over(w, camera).unwrap_or(p),
        _ => p,
    };
    w.cameras[camera.i()].look_at = p;
    let axes = direction(w, camera, p);
    let c = &mut w.cameras[camera.i()];
    c.matrix = Mat {
        pos: c.matrix.pos,
        ..axes.orthonormalised()
    };
}

/// 0x4d4890.
fn spring(w: &mut World, camera: CameraId, to: Vec3) -> Vec3 {
    let d = director_of(w, camera);
    let (k, damping, dt) = (d.spring, d.damping, w.clock.tick_dt);
    let c = &mut w.cameras[camera.i()];
    let way = to.minus(c.look_at);
    if way.length() > JUMP {
        return to;
    }
    let [mut p, mut v] = [c.look_at, c.velocity].map(|v| [v.x, v.y, v.z]);
    for (i, way) in [way.x, way.y, way.z].into_iter().enumerate() {
        let push = r((r(way) * k).s()) - (r(v[i]) * damping).s();
        let speed = push * dt + v[i];
        v[i] = speed.s();
        // x is moved by the speed before it is stored
        p[i] = (if i == 0 { speed } else { r(v[i]) } * dt + p[i]).s();
    }
    c.velocity = Vec3::new(v[0], v[1], v[2]);
    Vec3::new(p[0], p[1], p[2])
}

/// 0x4d5330: the look-at point of the intro. The driving camera is updated for it without moving its eye.
fn swoop(w: &mut World, camera: CameraId) -> Vec3 {
    let from = w.cameras[camera.i()].look_at;
    let Some(driving) = driving_camera(w, camera) else {
        return from;
    };
    update(w, driving, w.clock.tick_dt);
    let c = &w.cameras[camera.i()];
    let rate = c.intro_rate.as_deref().copied().unwrap_or(0.0);
    eye::towards(from, w.cameras[driving.i()].look_at, c, rate)
}

/// 0x4d4820.
fn hand_over(w: &mut World, camera: CameraId) -> Option<Vec3> {
    let driving = director_of(w, camera).previous?;
    let car = subject(w, camera)?;
    let ideal = car_centre(car).plus(car.matrix.rotate(w.cameras[driving.i()].look_at_offset));
    let dt = w.clock.tick_dt;
    let blend = w.cameras[camera.i()].transition.as_mut()?;
    Some(blend.step(ideal, dt))
}

/// 0x4d5000: the bonnet view has the axes of the car, those to the rear are turned round; all others look at the point and do not roll.
fn direction(w: &World, camera: CameraId, p: Vec3) -> Mat {
    let c = &w.cameras[camera.i()];
    let car = subject(w, camera).map_or(Mat::IDENTITY, |c| c.matrix);
    match c.subtype {
        subtype::BONNET => car,
        subtype::MIRROR | subtype::REVERSE_BONNET => Mat {
            right: car.right.negated(),
            forward: car.forward.negated(),
            ..car
        },
        _ => Mat::from_direction(p.minus(c.matrix.pos).unit(), 0.0, c.matrix.pos),
    }
}

/// 0x4d4170: field of view of the next picture.
fn zoom(w: &mut World, camera: CameraId) {
    let c = &w.cameras[camera.i()];
    let fov = if tracks(c.subtype) { framing(w, camera) } else { c.fov };
    let fov = if LEAST_FOV <= fov { fov } else { LEAST_FOV };
    let c = &mut w.cameras[camera.i()];
    c.fov = match &c.model {
        None => fov,
        Some(model) => {
            let [least, most] = model.fov_range().map(|a| (r(a) * DEGREES).s());
            if fov < least { least } else { fov.min(most) }
        }
    };
}

/// 0x4d5c00: the angle that the car and a margin take, in degrees.
fn framing(w: &World, camera: CameraId) -> f32 {
    let c = &w.cameras[camera.i()];
    let Some(car) = subject(w, camera) else { return 0.0 };
    // 0x4d5d00
    let half = c.matrix.right.times(FRAME);
    let centre = car_centre(car);
    let side = |p: Vec3| c.matrix.pos.minus(p).unit();
    let cosine = side(centre.minus(half)).dot(side(centre.plus(half)));
    let cosine = if cosine < -1.0 { -1.0 } else { cosine.s().min(1.0) };
    (r(cosine).acos() * DEGREES).s()
}
