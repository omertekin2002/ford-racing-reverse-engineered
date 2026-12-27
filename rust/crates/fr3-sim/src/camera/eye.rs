//! Mountings: where the eye is (`camera.md` 3).

use super::{director_of, driving_camera, shake};
use crate::track::ground::Crossing;
use crate::world::camera::{Blend, Chase, subtype};
use crate::world::{Camera, CameraId, Car, CarId, Director, Mounting, World};
use fr3_base::{Real, Vec3, r, vec3};

/// 0x55ca88.
const CHASE_SPEED: f32 = 2.332;
/// Distance to the wall that the eye was moved from, m (0x55c9fc).
const WALL_GAP: f32 = 0.01;
/// Height above the ground, m (0x55caf4).
const CLEARANCE: f32 = 0.4;
/// Radius of the eye for the fading of cars, m.
const EYE_RADIUS: f32 = 0.75;
/// 0x55ca00.
const LEAST_OPACITY: f32 = 0.2;

/// Images made before the blocks behind a mounting were known do not have them.
const NO_BLOCK: &str = "a mounting has the data of its subtype; an old memory image must be made again";

/// A mounting with what it depends on: its camera, director, the car that is filmed and the box that offsets are made for.
struct Rig<'a> {
    mounting: &'a mut Mounting,
    camera: &'a Camera,
    car: &'a Car,
    generic: &'a [Vec3; 2],
    dt: f32,
}

/// 0x4e5040: middle of the car's box, on its floor.
pub fn car_centre(car: &Car) -> Vec3 {
    let [low, high] = car.model_box;
    let middle = |a: f32, b: f32| ((r(a) + b) * 0.5f32).s();
    let offset = vec3(middle(high.x, low.x), 0.0, middle(high.z, low.z));
    car.matrix.pos.plus(car.matrix.rotate(offset))
}

fn size([low, high]: &[Vec3; 2]) -> [Real; 3] {
    [r(high.x) - low.x, r(high.y) - low.y, r(high.z) - low.z]
}

/// 0x4d8460: an offset in car axes, for a car of this size.
fn scaled(offset: Vec3, chase: bool, k: f32, car: &[Vec3; 2], generic: &[Vec3; 2]) -> Vec3 {
    let ([cx, cy, cz], [gx, gy, gz]) = (size(car), size(generic));
    if !chase {
        return vec3(
            (cx / gx * k * offset.x).s(),
            (cy / gy * k * offset.y).s(),
            (cz / gz * k * offset.z).s(),
        );
    }
    let length = offset.length().s();
    let wider = (r(cx.s()) * length / gx.s()).s();
    let longer = (r(generic[1].z) - car[1].z + wider).s();
    let distance = (r(length) + longer) * 0.5f32 * k;
    let unit = offset.unit_len(length);
    vec3(
        (r(unit.x) * distance).s(),
        (r(cy.s()) / gy.s() * k * offset.y).s(),
        (r(unit.z) * distance).s(),
    )
}

impl Rig<'_> {
    fn scaled(&self, offset: Vec3) -> Vec3 {
        let chase = self.camera.subtype == subtype::CHASE;
        scaled(offset, chase, self.mounting.scale, &self.car.model_box, self.generic)
    }

    /// 0x4d8260: the offset in world axes.
    fn offset(&self) -> Vec3 {
        self.car.matrix.rotate(self.scaled(self.mounting.offset))
    }

    fn ideal(&self) -> Vec3 {
        self.offset().plus(car_centre(self.car))
    }

    /// Height of the eye if the car stood level (0x4d8350).
    fn level_height(&self) -> f32 {
        let up = self.scaled(self.mounting.offset).y;
        (r(car_centre(self.car).y) + up).s()
    }

    /// 0x4d8c10.
    fn expansion(&self, c: &Chase) -> f32 {
        let speed = r(self.car.speed) / self.car.top_speed;
        let e = r(c.expansion);
        let grown = ((speed * c.multiplier) * ((speed * c.max_expansion - e) * self.dt) + e).s();
        let e = (r(grown) - r(self.dt) * grown * c.shrink).s();
        if e < 0.0 { 0.0 } else { e }
    }

    /// 0x4d88f0.
    fn chase(&mut self) -> Vec3 {
        let mut c = self.mounting.chase.take().expect(NO_BLOCK);
        let ideal = self.ideal();
        let dt = self.dt.clamp(0.0, 0.1);
        let rate = r(c.speed) * CHASE_SPEED * dt;
        let lagging = self.mounting.position;
        let p = lagging.plus(ideal.zip(lagging, |t, p| ((r(t) - p) * rate).s()));
        let centre = car_centre(self.car);
        let distance = ideal.minus(centre).length().s();
        c.expansion = self.expansion(&c);
        let distance = (r(distance) + c.expansion).s();
        let mut p = centre.plus(p.minus(centre).unit().times(distance));
        let level = self.level_height();
        c.height = ((r(ideal.y) - (r(level) + c.height)) * dt * c.height_speed + c.height).s();
        p.y = (r(level) + c.height).s();
        self.mounting.chase = Some(c);
        p
    }

    /// 0x4d8ca0: looking back from a chase view.
    fn reverse_chase(&mut self) -> Vec3 {
        let ideal = self.ideal();
        let centre = car_centre(self.car);
        let mut c = self.mounting.reverse.take().expect(NO_BLOCK);
        let step = ideal.minus(c.position).times(r(self.dt) * c.rate);
        c.position = c.position.plus(step);
        let right = self.car.matrix.right;
        let lag = ideal.minus(c.position).dot(right);
        let lag = if lag < -c.limit { -c.limit } else { lag.s().min(c.limit) };
        let aim = ideal.plus(right.times(lag)).minus(centre).unit();
        self.mounting.reverse = Some(c);
        aim.zip(centre, |a, c| (r(a) * self.mounting.offset.z + c).s())
    }

    /// 0x4d8620: fixed to the car, in some axes moved by an edge of its box.
    fn bonnet(&self) -> Vec3 {
        let mut p = self.ideal();
        let Some(binding) = &self.mounting.binding else {
            return p;
        };
        let [low, high] = self.car.model_box;
        let m = &self.car.matrix;
        let edges = [
            (m.right, low.x, high.x),
            (m.up, low.y, high.y),
            (m.forward, low.z, high.z),
        ];
        for (moved, (axis, least, most)) in binding.axes.into_iter().zip(edges) {
            if moved == 1 {
                // 0x4d8750
                p = p.plus(match binding.edge {
                    1 => axis.times(most),
                    2 => axis.times(least),
                    _ => axis,
                });
            }
        }
        p
    }

    /// 0x4d75e0: a camera of a model file. One of a car stands in the car's axes, but is stretched for its size in those of the world.
    fn stored(&self) -> Vec3 {
        let position = self
            .camera
            .model
            .as_ref()
            .map_or(Vec3::ZERO, |m| m.pose(self.camera.time).0.pos);
        if self.camera.subtype != subtype::ARTIST_CAR {
            return position;
        }
        let at = self.car.matrix.pos;
        let from_car = at.plus(self.car.matrix.rotate(position)).minus(at);
        at.plus(self.scaled(from_car))
    }
}

/// 0x4d95d0: factor for a car, 1 for all that CAMERAS.DAT does not name.
fn scale_of(w: &World, camera: CameraId, car: CarId) -> f32 {
    let name = w.cars[car.i()].record.map(|r| w.db.cars[r.i()].name.as_str());
    let scales = &w.mountings[camera.i()].scales;
    scales
        .iter()
        .find(|(n, _)| Some(n.as_str()) == name)
        .map_or(1.0, |s| s.1)
}

fn rig<T>(w: &mut World, camera: CameraId, f: impl FnOnce(&mut Rig) -> T) -> Option<T> {
    let car = director_of(w, camera).subject?;
    Some(f(&mut Rig {
        mounting: &mut w.mountings[camera.i()],
        camera: &w.cameras[camera.i()],
        car: &w.cars[car.i()],
        generic: &w.generic_box,
        dt: w.clock.tick_dt,
    }))
}

/// Eye of a camera without any lag.
pub(super) fn ideal(w: &mut World, camera: CameraId) -> Option<Vec3> {
    rig(w, camera, |rig| rig.ideal())
}

/// 0x4d6990: puts the eye to its place.
pub(super) fn init(w: &mut World, camera: CameraId) {
    let scale = director_of(w, camera)
        .subject
        .map_or(1.0, |car| scale_of(w, camera, car));
    rig(w, camera, |rig| {
        rig.mounting.position = rig.ideal();
        rig.mounting.scale = scale;
        // 0x4d6ab0
        match rig.camera.subtype {
            subtype::CHASE => {
                rig.mounting.position = rig.ideal();
                let height = (r(rig.mounting.position.y) - rig.level_height()).s();
                if let Some(c) = &mut rig.mounting.chase {
                    (c.height, c.expansion) = (height, 0.0);
                }
            }
            subtype::REVERSE_CHASE => {
                let position = car_centre(rig.car).plus(rig.offset());
                if let Some(c) = &mut rig.mounting.reverse {
                    c.position = position;
                }
            }
            subtype::SUBJECT_TRANSITION => rig.mounting.transition = Some(Box::new(Blend::START)),
            _ => {}
        }
    });
}

/// 0x4d7410: moves the eye of the active camera. `forced`: of any camera.
pub(super) fn update(w: &mut World, camera: CameraId, forced: bool) {
    if director_of(w, camera).active != Some(camera) && !forced {
        return;
    }
    let kind = w.cameras[camera.i()].subtype;
    if matches!(kind, subtype::ARTIST_CAR | subtype::ARTIST_TRACK) {
        if let Some(p) = rig(w, camera, |rig| rig.stored()) {
            w.mountings[camera.i()].position = p;
        }
    } else {
        follow(w, camera, kind);
    }
    if !matches!(kind, subtype::BONNET | subtype::REVERSE_BONNET) {
        fade_cars(w, camera);
    }
}

/// 0x4d77e0: the cameras of CAMERAS.DAT.
fn follow(w: &mut World, camera: CameraId, kind: i32) {
    let Some(car) = director_of(w, camera).subject else {
        return;
    };
    let eye = match kind {
        subtype::BONNET | subtype::CAR | subtype::REVERSE_BONNET => rig(w, camera, |rig| rig.bonnet()),
        subtype::CHASE => rig(w, camera, |rig| rig.chase()),
        subtype::REVERSE_CHASE => rig(w, camera, |rig| rig.reverse_chase()),
        subtype::INTRO_PROGRAMMED => Some(swoop(w, camera)),
        subtype::SUBJECT_TRANSITION => hand_over(w, camera),
        // the mirror; look ahead (8), hill climb (6) and the plan view (0xa) are never chosen
        _ => rig(w, camera, |rig| rig.ideal()),
    };
    let Some(mut eye) = eye else { return };
    clip_at_wall(w, car, &mut eye);
    // 0x4d9560
    w.camera_ground.ground = w.geometry.query(eye.x, eye.z, &w.camera_ground.ground);
    let least = (r(w.camera_ground.ground.height) + CLEARANCE).s();
    if eye.y < least {
        eye.y = least;
    }
    let mounting = &mut w.mountings[camera.i()];
    mounting.velocity = w.cars[car.i()].velocity;
    if let Some(s) = &mut mounting.shake
        && s.on
    {
        // 0x4d7950
        shake::update(s, &w.cameras[camera.i()].matrix, w.clock.tick_dt, &mut w.rng.game);
        eye = s.offset.plus(eye);
    }
    mounting.position = eye;
}

/// 0x4d8f80: from far behind the car to the driving camera, which is made anew every tick.
fn swoop(w: &mut World, camera: CameraId) -> Vec3 {
    let from = w.mountings[camera.i()].position;
    let Some(target) = driving_camera(w, camera) else {
        return from;
    };
    init(w, target);
    update(w, target, true);
    let c = &w.cameras[camera.i()];
    let rate = w.mountings[camera.i()].intro_rate.as_deref().copied().unwrap_or(0.0);
    towards(from, w.mountings[target.i()].position, c, rate)
}

/// The step of the intro: `rate` of the way per tick at its end, less before.
pub(super) fn towards(from: Vec3, to: Vec3, camera: &Camera, rate: f32) -> Vec3 {
    let (t, whole) = (camera.time, camera.duration);
    let part = (r(t) / whole * rate).s();
    if t > whole {
        return from;
    }
    from.plus(to.minus(from).times(part))
}

/// 0x4d7da0: from the old car to the new one.
fn hand_over(w: &mut World, camera: CameraId) -> Option<Vec3> {
    let driving = director_of(w, camera).previous?;
    let ideal = ideal(w, driving)?;
    let dt = w.clock.tick_dt;
    let blend = w.mountings[camera.i()].transition.as_mut()?;
    Some(blend.step(ideal, dt))
}

impl Blend {
    /// 0x4d6d90.
    pub(super) const START: Self = Self {
        left: 1.0,
        distance: Vec3::ZERO,
    };

    /// 0x4d9270, 0x4d5640: the point for the new car, moved towards that of the old one; then the time goes on (0x4d7da0, 0x4d4820).
    pub(super) fn step(&mut self, ideal: Vec3, dt: f32) -> Vec3 {
        let p = self.point(ideal);
        if self.left > 0.0 {
            let left = (r(self.left) - r(dt) * 1.0f32).s();
            self.left = if left > 0.0 { left } else { 0.0 };
        }
        p
    }

    pub(super) fn point(&self, ideal: Vec3) -> Vec3 {
        ideal.plus(self.distance.times(self.left))
    }
}

/// 0x4d7e40: no wall may stand between the car and the eye. The first one of the eye's cell counts.
fn clip_at_wall(w: &World, car: CarId, eye: &mut Vec3) {
    let flat = |p: Vec3| vec3(p.x, 0.0, p.z);
    let (from, to) = (flat(w.cars[car.i()].matrix.pos), flat(*eye));
    for wall in w.geometry.walls(eye.x, eye.z) {
        let [start, end] = wall.ends();
        if let Some(c) = Crossing::new(start, end, from, to)
            && c.within()
        {
            let along = start.minus(end);
            let normal = vec3(along.z, 0.0, -along.x).unit();
            eye.x = (r(normal.x) * WALL_GAP + c.point.x).s();
            eye.z = (r(normal.z) * WALL_GAP + c.point.z).s();
            return;
        }
    }
}

/// 0x4d80a0: cars near the eye become transparent in the view of this director.
fn fade_cars(w: &mut World, camera: CameraId) {
    let view = director_of(w, camera).player as usize;
    let eye = w.mountings[camera.i()].position;
    for i in 0..w.cars.len() {
        let Some(body) = w.bodies[i].as_ref().filter(|b| b.active == 1) else {
            continue;
        };
        let Some(record) = w.slots[i].car else { continue };
        // 0x507b70, 0x5042b0
        let (centre, radius) = (*body.state.position[0], w.db.cars[record.i()].camera_sphere);
        let distance = eye.distance_squared(centre);
        let reach = r(radius) + EYE_RADIUS;
        if distance > (reach * reach).s() {
            continue;
        }
        let towards = eye.minus(centre).unit_len(r(distance.s()).sqrt().s());
        let surface = centre.plus_scaled(towards, radius);
        // 0x4d81c0
        let contact = surface.plus_scaled(towards, EYE_RADIUS);
        let opacity = Real::ONE - contact.distance(eye).s();
        let opacity = if opacity < LEAST_OPACITY {
            LEAST_OPACITY
        } else {
            opacity.s().min(1.0)
        };
        let car = &mut w.cars[i];
        if let Some(shown) = car.camera_opacity.get_mut(view) {
            *shown = opacity.min(car.opacity);
        }
    }
}

/// 0x4d5af0: how far a track camera looks ahead of the car.
pub(super) fn lead(car: &Car, director: &Director) -> Vec3 {
    let distance = (r(car.speed) / car.top_speed * director.lead_distance).s();
    car.matrix.forward.unit().times(distance)
}
