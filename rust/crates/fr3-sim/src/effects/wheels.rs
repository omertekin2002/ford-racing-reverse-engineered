//! What the wheels throw up: tyre smoke, dirt, water, leaves (`effects.md` 4).

use super::{colour, leaves, skids};
use crate::world::effects::{Effects, Emitter, EmitterId, WheelEffects, wheel_emitter as slot};
use crate::world::{CarId, World};
use fr3_base::rng::Lcg16;
use fr3_base::{Mat, Real, Vec3, r, vec3};
use fr3_formats::data::names::SURFACE_EFFECTS;

/// Share of the light in the colours of smoke and dirt.
const LIGHT: f32 = 0.75;
/// Dirt flies from this speed, m/s, and turn of the wheel, rpm.
const LEAST_SPEED: f32 = 4.0;
const LEAST_RPM: f32 = 20.0;

/// The emitters of a wheel in the order in which they are made (0x518440), and their place in [`WheelEffects::emitters`].
const EFFECTS: [(&str, usize); 9] = [
    ("GRASS", slot::GRASS),
    ("SAND", slot::SAND),
    ("SAND_LOW", slot::SAND_LOW),
    ("SNOW", slot::SNOW),
    ("SNOW_LOW", slot::SNOW_LOW),
    ("MUD", slot::MUD),
    ("MUD_LOW", slot::MUD_LOW),
    ("STREAM", slot::STREAM),
    ("RUBBER", slot::RUBBER),
];

/// A wheel in this tick: the record that 0x517930 makes (0x8f6ec0, 0x5c bytes).
#[derive(Clone, Debug)]
pub struct Contact {
    /// 0 FL, 1 FR, 2 RL, 3 RR.
    pub index: usize,
    /// Hub, at the height of the ground.
    pub position: Vec3,
    /// Unit vector of the car's movement.
    pub direction: Vec3,
    /// Speed of the car, m/s.
    pub speed: f32,
    /// Turn of the wheel, rpm, never negative.
    pub rpm: f32,
    /// Slip angle / 90 degrees, 0..=1 (0x512460).
    pub lateral: f32,
    /// Slip, 0..=1 (0x5123d0).
    pub slip: f32,
    /// The wheel touches the ground.
    pub grounded: bool,
    /// Surface id.
    pub surface: u8,
    /// Average colour of the texture under it, ARGB.
    pub texture: u32,
    /// The same times the colour of the ground's vertices.
    pub ground: u32,
    /// Width of the tyre, m.
    pub width: f32,
    /// Basis of the contact patch.
    pub basis: Mat,
}

impl Contact {
    fn right(&self) -> bool {
        self.index & 1 == 1
    }

    fn front(&self) -> bool {
        self.index < 2
    }

    fn throws(&self) -> bool {
        self.speed >= LEAST_SPEED && self.rpm >= LEAST_RPM
    }
}

/// Makes the groups of the four wheels of a car (0x518440).
pub fn create(e: &mut Effects) -> Box<[WheelEffects; 4]> {
    let effects = EFFECTS.map(|(name, _)| super::effect(e, name));
    Box::new(std::array::from_fn(|_| {
        let group = e.particles.add_group(&e.defs, &effects);
        let mut w: WheelEffects = fr3_base::mem::Field::zero();
        for (made, (_, place)) in e.particles.groups[group.i()].emitters.iter().zip(EFFECTS) {
            w.emitters[place] = *made;
        }
        w.group = Some(group);
        // 0x518440: nothing found yet, on level ground
        w.ground.ground.normal = Vec3::UP;
        w
    }))
}

/// 0x517930: the effects of all four wheels of a car, at the end of its update.
pub fn update(w: &mut World, car: CarId) {
    let Some(mut wheels) = w.cars[car.i()].wheel_effects.take() else {
        return;
    };
    let body = w.body(car);
    let active = body.active != 0;
    let velocity = *body.state.velocity[0];
    let speed = velocity.length().s();
    let direction = velocity.unit_len(speed);
    // the rear wheel that throws the big cloud in this tick; 4 = none
    let big = (w.rng.particles.unit() * 3.0f32).to_i32() as usize + 2;
    let contacts: [Option<Contact>; 4] = std::array::from_fn(|i| contact(w, car, i, &mut wheels[i], speed, direction));
    let known = || contacts.iter().flatten();

    if active {
        for c in known() {
            // the comparison of the speed is "above", that of the dent below "at least"
            let sliding = c.speed > 0.3 && (c.slip > 0.9 || c.lateral > 0.25);
            let mut kind = skids::mark(c.surface, sliding);
            if kind == skids::DENT && c.speed < 4.0 && !sliding || !c.grounded {
                kind = skids::NONE;
            }
            let (e, dt) = (&mut w.effects, w.clock.tick_dt);
            skids::mark_ground(e, &w.geometry, &mut w.rng.particles, dt, &mut wheels[c.index], c, kind);
        }
    }
    for c in known() {
        let wheel = &mut wheels[c.index];
        if active {
            smoke_amount(w, car, c, &mut wheel.smoke);
        }
        if let Some(group) = wheel.group {
            w.effects.particles.group_off(group);
        }
    }
    if active && w.cars[car.i()].visible != 0 {
        for c in known().filter(|c| c.grounded) {
            throw_up(w, car, c, &wheels[c.index], big);
        }
    }
    w.cars[car.i()].wheel_effects = Some(wheels);
}

/// The state of a wheel; `None` when nothing is known about the ground under it (0x519a30).
fn contact(w: &World, car: CarId, i: usize, wheel: &mut WheelEffects, speed: f32, direction: Vec3) -> Option<Contact> {
    let c = &w.cars[car.i()];
    let point = &w.body(car).points[i];
    let mut position = c.matrix.rotate(c.hubs[i]).plus(c.matrix.pos);
    position.y = point.ground.y;
    w.geometry.query_cached(position.x, position.z, &mut wheel.ground);
    let triangle = wheel.ground.ground.triangle?;
    // surface 0, INVALID, counts as unknown
    let (texture, surface) = w.geometry.surface(triangle).filter(|s| s.1 != 0)?;
    let vertex = w.geometry.colour(triangle, wheel.ground.x, wheel.ground.z);
    let texture = w
        .effects
        .texture_colours
        .get(texture as usize)
        .copied()
        .unwrap_or(u32::MAX);
    let own = point.wheel.as_ref()?;
    let part = |x: Real| r(x.s()).clamp(0.0, 1.0).s();
    let tyre = c.record.and_then(|c| w.db.cars[c.i()].tyres[i / 2]);
    Some(Contact {
        index: i,
        position,
        direction,
        speed,
        rpm: own.rpm.abs(),
        lateral: part(r(own.slip_angle) * 57.295_78_f32 * 0.011_111_111_f32),
        slip: part(r(own.slip) * 0.01f32),
        grounded: point.grounded != 0,
        surface,
        texture,
        ground: colour::product(texture, vertex),
        width: tyre.map_or(0.0, |t| w.db.tyres[t.i()].width),
        basis: own.basis,
    })
}

/// Moves a value to a target, `up` and `down` per second.
fn approach(now: f32, target: f32, up: f32, down: f32, dt: f32) -> f32 {
    let (dt, target) = (r(dt), r(target));
    if r(now) < target {
        (dt * up + now).min(target).s()
    } else if r(now) > target {
        (r(now) - dt * down).max(target).s()
    } else {
        now
    }
}

/// 0x518630: how much a tyre smokes, 0..=1. Counted on every surface.
fn smoke_amount(w: &World, car: CarId, c: &Contact, amount: &mut f32) {
    let m = &w.models[car.i()];
    let (mut burn, mut side, mut brake) = (0.0, 0.0, 0.0);
    if c.grounded {
        let burnout = c.speed < 7.0 && m.rpm >= 4500.0 && m.super_start_time <= 0.0;
        if burnout && (1..=2).contains(&m.gear) && c.slip > 0.9 {
            burn = 0.9;
        }
        if c.lateral > 0.2 {
            side = ((r(c.lateral) + -0.2f32) * 5.0f32 * 0.625f32).s();
            if c.front() && c.speed < 10.0 {
                side = (r(side) * 0.1f32).s();
            }
        }
    }
    if c.speed > 2.0 {
        if m.brake > 0.8 {
            let share = match c.index {
                0 => (1.0 + r(m.steer)).s(),
                1 => (1.0 - r(m.steer)).s(),
                _ => 0.0,
            };
            brake = ((r(m.brake) + -0.8f32) * 5.0f32 * share * 0.6f32).s();
        }
        if m.handbrake > 0.95 && !c.front() {
            brake = if brake > 0.9 { brake } else { 0.9 };
        }
        if c.speed < 10.0 {
            brake = ((r(c.speed) + -2.0f32) * 0.125f32 * brake).s();
        }
        brake = r(brake).clamp(0.0, 1.0).s();
    }
    let dt = w.clock.tick_dt;
    let burn = approach(*amount, burn, 1.5, 0.25, dt);
    let side = approach(*amount, side, 1.75, 1.0, dt);
    let brake = approach(*amount, brake, 1.75, 0.75, dt);
    *amount = burn.max(side).max(brake).min(1.0);
}

/// Switches the emitter on that belongs to the ground (0x517dbf).
fn throw_up(w: &mut World, car: CarId, c: &Contact, wheel: &WheelEffects, big: usize) {
    let effect = w.db.surfaces.get(c.surface as usize).map_or(0, |s| s.effect);
    let Some(&effect) = SURFACE_EFFECTS.get(effect as usize) else {
        return;
    };
    let car_matrix = w.cars[car.i()].matrix;
    match effect {
        "CONCRETE" | "KERB" | "PAVING" | "STONE" | "TARMAC" => smoke(w, car, c, wheel, &car_matrix),
        "FOLIAGE" => {
            if c.throws() {
                let mut v = c.direction.times(r(c.speed) * -0.8f32);
                v.y = (r(c.rpm) * 0.0085f32 + v.y).s();
                leaves::throw(&mut w.effects.thrown, &mut w.rng.engine, c.position, v);
            }
        }
        "DRYGRASS" | "GRASS" => {
            if let Some(e) = start(w, wheel, slot::GRASS, c) {
                let mut v = car_matrix.forward.times(-2.5);
                v.y = 2.0;
                e.set_velocity(v);
                e.tint(0, c.texture);
            }
        }
        "GRAVEL" | "MUDSOFT" | "MUDHARD" | "MUDHARD_WET" => mud(w, car, c, wheel, &car_matrix, big),
        "SANDPACKED" | "SANDLOOSE" => {
            dust(w, car, c, wheel, &car_matrix, big, [slot::SAND, slot::SAND_LOW]);
        }
        "SNOW" => {
            dust(w, car, c, wheel, &car_matrix, big, [slot::SNOW, slot::SNOW_LOW]);
        }
        "STREAM" | "WATERFALL" => {
            if let Some(e) = start(w, wheel, slot::STREAM, c) {
                let side = car_matrix.right.times(2.0);
                let side = if c.right() { side } else { side.negated() };
                let away = side.plus(car_matrix.up).unit_fast();
                e.set_velocity(away.times(r(c.speed) * 0.015_384_615_f32 * 3.0f32));
            }
        }
        _ => {}
    }
}

/// The emitter in a place, switched on at the wheel; `None` when the wheel is too slow to throw anything up.
fn start<'a>(w: &'a mut World, wheel: &WheelEffects, place: usize, c: &Contact) -> Option<&'a mut Emitter> {
    if !c.throws() {
        return None;
    }
    on(&mut w.effects, wheel.emitters[place], c.position)
}

fn on(e: &mut Effects, id: Option<EmitterId>, position: Vec3) -> Option<&mut Emitter> {
    let e = e.particles.emitter(id)?;
    e.on = 1;
    e.position = position;
    Some(e)
}

/// The colour of the ground, a little lighter or darker each time, in the light of the place.
fn dirt(w: &mut World, car: CarId, c: &Contact) -> u32 {
    let own = colour::jitter(c.ground, &mut w.rng.particles);
    colour::lit(&w.effects, car.i(), own, LIGHT)
}

/// Where dirt flies: along with the car; the small clouds of the front wheels also to their side.
fn drift(c: &Contact, car: &Mat, big: bool) -> Vec3 {
    let v = c.direction.times(r(c.speed) * 0.5f32);
    if big || !c.front() {
        return v;
    }
    let out = if c.right() { car.right } else { car.right.negated() };
    v.plus(out.times(r(c.speed) * 0.1f32))
}

/// 0x5195c0 and 0x519100: sand and snow.
fn dust(w: &mut World, car: CarId, c: &Contact, wheel: &WheelEffects, matrix: &Mat, big: usize, places: [usize; 2]) {
    if !c.throws() {
        return;
    }
    let is_big = c.index == big;
    let colour = colour::scale(dirt(w, car, c), 1.4);
    if let Some(e) = start(w, wheel, places[usize::from(!is_big)], c) {
        e.set_velocity(drift(c, matrix, is_big));
        e.tint(0, colour);
    }
}

/// 0x519300: mud and gravel.
fn mud(w: &mut World, car: CarId, c: &Contact, wheel: &WheelEffects, matrix: &Mat, big: usize) {
    if !c.throws() {
        return;
    }
    let is_big = c.index == big;
    let colour = dirt(w, car, c);
    // 0x519ec0: a long tail throws it differently
    let anchor = w.body(car).points[2].wheel.as_ref().map_or(0.0, |w| w.anchor.z);
    let tail = r(anchor) - w.cars[car.i()].model_box[0].z;
    let growth = match (c.front(), tail > 0.9) {
        (true, _) => 0,
        (false, true) => 3,
        (false, false) => 1,
    };
    let place = if is_big { slot::MUD } else { slot::MUD_LOW };
    if let Some(e) = start(w, wheel, place, c) {
        e.set_velocity(drift(c, matrix, is_big));
        e.tint(0, colour);
        e.tint(1, colour::scale(colour, 0.95));
        e.tint(2, colour::scale(colour, 1.05));
        e.curves[0] = growth;
    }
}

/// 0x5189b0: tyre smoke.
fn smoke(w: &mut World, car: CarId, c: &Contact, wheel: &WheelEffects, m: &Mat) {
    if wheel.smoke <= 0.0 {
        return;
    }
    let strength = r(wheel.smoke.min(1.0));
    let alpha = (strength * strength * 96.0f32).to_i32() as u8;
    if alpha == 0 {
        return;
    }
    let end = colour::lit(&w.effects, car.i(), u32::from_be_bytes([alpha, 220, 226, 238]), LIGHT);
    let rng = &mut w.rng.particles;
    let spin = r((r(c.rpm) * 0.001f32).s());
    let mut v = m.forward.times(-spin * 3.0f32);
    v = c.direction.zip(v, |d, v| (r(d) * c.speed * 0.2f32 + v).s());
    v = scatter(v, m.right, rng, |x| {
        let x = x * 1.375f32;
        if c.right() { x + -0.5f32 } else { 0.5f32 - x }
    });
    v = scatter(v, m.forward, rng, |x| (x + -0.5f32) * 2.0f32);
    v.y = 0.0;

    let (life, rate) = if c.speed <= 7.5 {
        (2.0, 8.0)
    } else if c.speed >= 45.0 {
        (1.0, 100.0)
    } else {
        let k = (r(c.speed) + -7.5f32) * 0.026_666_667_f32;
        ((k * -1.0f32 + 2.0f32).s(), (k * 92.0f32 + 8.0f32).s())
    };
    let longer = rng.unit();
    let life = (r(life) * 0.4f32 * longer + life).s();
    let mut p = vec3(c.position.x, (r(c.position.y) + 0.08f32).s(), c.position.z);
    let across = [rng.unit(), rng.unit(), rng.unit()];
    rng.draw();
    let mut across = across.into_iter();
    let offset = m.right.map(|x| (across.next().unwrap_or_default() * c.width * x).s());
    p = p.plus(offset).minus(m.right.times(r(c.width) * 0.5f32));

    if let Some(e) = on(&mut w.effects, wheel.emitters[slot::RUBBER], p) {
        e.set_velocity(v);
        e.set_colour(0, end & 0x00ff_ffff, end);
        e.rate = rate;
        e.life[0] = life;
    }
}

/// `v + axis * f(random)`, with a number for each component, and one for the fourth that nobody reads.
fn scatter(v: Vec3, axis: Vec3, rng: &mut Lcg16, f: impl Fn(Real) -> Real) -> Vec3 {
    let draws = [rng.unit(), rng.unit(), rng.unit()];
    rng.draw();
    let mut draws = draws.into_iter();
    v.zip(axis, |v, a| (f(draws.next().unwrap_or_default()) * a + v).s())
}
