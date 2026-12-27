//! Emitters and particles (`effects.md` 3).

use crate::world::effects::{
    EffectDef, Emitter, EmitterGroup, EmitterId, GroupId, PARTICLES, Particle, ParticleId, Particles,
};
use fr3_base::mem::Field;
use fr3_base::rng::Lcg16;
use fr3_base::{Mat, Real, Vec3, Vec4, r};

/// Bits of [`EffectDef::flags`]: the particle turns (no effect does), and it stands on its place instead of being centred there.
const ROLL: u8 = 1;
const STANDS: u8 = 2;
/// Growth of the drag with time, 1/s.
const DRAG: f32 = 1.8;
/// Share of the speed that a bouncing particle keeps.
const BOUNCE: f32 = 0.4;

/// The curves of growth, colour and fading, 0x89c474 (`effects.md` 2). `t` goes from 0 to 1.
pub fn curve(kind: u8, t: f32) -> Real {
    const ONE: Real = Real::ONE;
    let t = r(t);
    let below_one = |x: Real| ONE - x * x;
    match kind {
        1 => t,
        2 => ONE - t,
        3 => t * t,
        4 => below_one(ONE - t),
        5 => below_one(t),
        6 if t > r(0.2) => below_one(r(((ONE - t) / 0.8f32 + -1.0f32).s())),
        6 | 7 if t <= r(0.2) => below_one(r((t / 0.2f32 + -1.0f32).s())),
        7 => below_one(Real::ZERO),
        8 => (t * std::f32::consts::PI).sin(),
        9 => (t * 2.641_592_7_f32 + 0.5f32).sin(),
        10 if t < 0.5 => r(below_one(t * 2.0f32 + -1.0f32).s()),
        10 => ONE,
        _ => Real::ZERO,
    }
}

/// The number of an effect by its name (0x469e40).
pub fn find(defs: &[EffectDef], name: &str) -> Option<usize> {
    defs.iter().position(|d| d.name.eq_ignore_ascii_case(name))
}

impl Emitter {
    /// 0x46d7c0: an emitter of an effect, switched off.
    fn new(def: &EffectDef, effect: usize, group: GroupId) -> Self {
        Self {
            effect: (effect as i32) << 1 | 1,
            spread: def.spread,
            rate: def.rate,
            life: def.life,
            start_size: def.start_size,
            end_size: def.end_size,
            start_colour: def.start_colour,
            end_colour: def.end_colour,
            slot: def.slot as u8,
            counts: [def.sizes, def.colours, def.lives],
            curves: [def.growth, def.colour_change, def.fade, def.flags],
            group: Some(group),
            ..Self::zero()
        }
    }

    /// 0x46dc40. The timer stands still.
    pub fn off(&mut self) {
        self.on = 0;
        self.has_previous = 0;
    }

    /// 0x46e860: speed and direction of the particles.
    pub fn set_velocity(&mut self, v: Vec3) {
        self.speed = v.length().s();
        self.direction = v.unit_len(self.speed);
    }

    /// 0x46e960 with 1: entry `i` of the colour list, ARGB.
    pub fn set_colour(&mut self, i: usize, start: u32, end: u32) {
        self.start_colour[i] = start;
        self.end_colour[i] = end;
    }

    /// 0x46e960 with 0: the same red, green and blue at both ends; the alphas stay.
    pub fn tint(&mut self, i: usize, colour: u32) {
        for c in [&mut self.start_colour[i], &mut self.end_colour[i]] {
            *c = *c & 0xff00_0000 | colour & 0x00ff_ffff;
        }
    }

    /// The effect that it makes.
    pub fn effect(&self) -> usize {
        self.effect as usize >> 1
    }
}

/// What the birth of particles depends on besides the emitter.
pub struct Births<'a> {
    /// The definitions.
    pub defs: &'a [EffectDef],
    /// 0x899220.
    pub rng: &'a mut Lcg16,
    /// 1 / this many births are kept (0x58fef0).
    pub share: f32,
    /// Births since the last kept one (0x89c470).
    pub counter: &'a mut f32,
    /// Eye of the first player.
    pub camera: Option<Vec3>,
    /// Length of the tick.
    pub dt: f32,
}

impl Particles {
    /// All particles free, no emitters. The first one of the pool is used first.
    pub fn new() -> Self {
        Self {
            free: (0..PARTICLES).rev().map(ParticleId::new).collect(),
            ..Self::zero()
        }
    }

    /// 0x46d780: a group with an emitter of each effect in `effects`. It becomes the first one of the list.
    pub fn add_group(&mut self, defs: &[EffectDef], effects: &[usize]) -> GroupId {
        let group = GroupId::new(self.groups.len());
        let first = self.emitters.len();
        for &e in effects {
            self.emitters.push(Emitter::new(&defs[e], e, group));
        }
        self.groups.push(EmitterGroup {
            emitters: (first..self.emitters.len()).map(|i| Some(EmitterId::new(i))).collect(),
            ..EmitterGroup::zero()
        });
        self.order.insert(0, group);
        group
    }

    /// The emitter, if there is one.
    pub fn emitter(&mut self, id: Option<EmitterId>) -> Option<&mut Emitter> {
        id.map(|id| &mut self.emitters[id.i()])
    }

    /// 0x46dc00: all emitters of a group off.
    pub fn group_off(&mut self, group: GroupId) {
        for id in self.groups[group.i()].emitters.iter().flatten() {
            self.emitters[id.i()].off();
        }
    }

    /// 0x46dc60: one tick of all groups.
    pub fn update(&mut self, b: &mut Births) {
        for g in 0..self.order.len() {
            let group = self.order[g].i();
            for i in 0..self.groups[group].emitters.len() {
                if let Some(id) = self.groups[group].emitters[i] {
                    self.emit(id, b);
                }
            }
            self.move_group(group, b.defs, b.dt);
        }
    }

    /// 0x46dcc0: the births of an emitter in this tick, each as if it had happened on the way since the last one.
    fn emit(&mut self, id: EmitterId, b: &mut Births) {
        let e = &mut self.emitters[id.i()];
        let near = |radius: f32| {
            let far = |camera: Vec3| e.position.minus(camera).length_squared() > r(radius);
            radius == 0.0 || !b.camera.is_some_and(far)
        };
        if b.dt <= 0.0 || e.on == 0 || !near(b.defs[e.effect()].update_radius_squared) {
            return;
        }
        let moved = if e.has_previous != 0 {
            e.previous.minus(e.position)
        } else {
            Vec3::ZERO
        };
        let back = moved.times(Real::ONE / b.dt);
        e.timer = (r(e.timer) - b.dt).s();
        while e.rate > 0.0 && e.timer < 0.0 {
            let age = -e.timer;
            let [size, colour, life] = e.next.map(|i| i as usize);
            for (next, count) in e.next.iter_mut().zip(e.counts) {
                *next += 1;
                if *next == count {
                    *next = 0;
                }
            }
            let place = |p: f32, d: f32, m: f32| ((r(d) * e.speed + m) * age + p).s();
            let position = Vec3::new(
                place(e.position.x, e.direction.x, back.x),
                place(e.position.y, e.direction.y, back.y),
                place(e.position.z, e.direction.z, back.z),
            );
            let mut p = Particle {
                position,
                start_colour: e.start_colour[colour],
                end_colour: e.end_colour[colour],
                emitter: Some(id),
                slot: e.slot,
                size_index: size as u8,
                life_left: (r(e.life[life]) - age).s(),
                life: e.life[life],
                birth_height: position.y,
                curves: e.curves,
                ..Particle::zero()
            };
            spawn(&mut p, e, b, &mut self.free, &mut self.pool, &mut self.groups);
            e.timer = (1.0 / r(e.rate) + e.timer).s();
        }
        e.has_previous = 1;
        e.previous = e.position;
    }

    /// 0x46dfe0: moves the particles of a group and ends those whose life is over; bounding sphere.
    fn move_group(&mut self, group: usize, defs: &[EffectDef], dt: f32) {
        let mut ids = std::mem::take(&mut self.groups[group].particles);
        let mut bounds = [Vec3::ZERO; 2];
        if let Some(first) = ids.first().copied().flatten() {
            let p = &self.pool[first.i()];
            bounds = around(p.position, p.size);
        }
        ids.retain(|id| {
            let Some(id) = *id else { return false };
            let p = &mut self.pool[id.i()];
            if p.life_left <= 0.0 {
                self.free.push(id);
                return false;
            }
            let e = &self.emitters[p.emitter.expect("a live particle has an emitter").i()];
            step(p, e, &defs[e.effect()], dt);
            let own = around(p.position, p.size);
            bounds[0] = bounds[0].zip(own[0], |a, b| if a < b { a } else { b });
            bounds[1] = bounds[1].zip(own[1], |a, b| if a > b { a } else { b });
            true
        });
        let centre = bounds[0].zip(bounds[1], |a, b| ((r(a) + b) * 0.5f32).s());
        let g = &mut self.groups[group];
        g.particles = ids;
        g.centre = centre;
        g.radius = centre.distance(bounds[1]).s();
    }
}

impl Default for Particles {
    fn default() -> Self {
        Self::new()
    }
}

/// The box around a particle; only half of what is drawn.
fn around(p: Vec3, size: f32) -> [Vec3; 2] {
    let half = (r(size) * 0.5f32).s();
    [p.map(|x| (r(x) - half).s()), p.map(|x| (r(x) + half).s())]
}

/// 0x46e5e0: takes a particle from the pool, unless it is the turn of one that is left out (two players) or the pool is empty.
fn spawn(
    p: &mut Particle,
    e: &Emitter,
    b: &mut Births,
    free: &mut Vec<ParticleId>,
    pool: &mut [Particle],
    groups: &mut [EmitterGroup],
) {
    *b.counter = (1.0 + r(*b.counter)).s();
    if 1.0 / r(b.share) > *b.counter {
        return;
    }
    *b.counter = 0.0;
    let Some(id) = free.pop() else { return };
    let def = &b.defs[e.effect()];
    p.bucket = match (def.z_write != 0, def.additive != 0) {
        (true, false) => 0,
        (true, true) => 1,
        (false, true) => 2,
        (false, false) => 3,
    };
    p.velocity = e.direction.times(r(e.speed));
    if e.spread > 0.0 {
        let mut angle = || ((b.rng.unit() + -0.5f32) * e.spread * 2.0f32).s();
        let (yaw, pitch) = (angle(), angle());
        let v = Vec3::from_yaw_pitch(yaw, pitch).times(r(e.speed));
        let basis = Mat::from_direction(e.direction, 0.0, Vec3::ZERO);
        p.velocity = basis.combine(Vec4 {
            x: v.x,
            y: v.y,
            z: v.z,
            w: e.speed,
        });
    }
    if def.flags & ROLL != 0 {
        p.roll = (b.rng.unit() * 6.2f32).s();
    }
    // the place in memory keeps its old age until the group moves
    p.t = pool[id.i()].t;
    pool[id.i()] = p.clone();
    if let Some(group) = e.group {
        groups[group.i()].particles.insert(0, Some(id));
    }
}

/// One tick of a particle (0x46e1aa .. 0x46e42a, 0x46e4c0).
fn step(p: &mut Particle, e: &Emitter, def: &EffectDef, dt: f32) {
    if p.life_left < p.life {
        let drag = if def.drag != 0 { (r(dt) * DRAG).s() } else { 0.0 };
        p.position = p.position.plus_scaled(p.velocity, dt);
        let v = &mut p.velocity;
        let slower = |x: f32| (r(x) - (r(x) * drag).s()).s();
        (v.x, v.z) = (slower(v.x), slower(v.z));
        v.y = (r(v.y) - r(def.gravity) * dt).s();
    }
    let t = (1.0 - r(p.life_left) / p.life).s();
    p.t = t.clamp(0.0, 1.0);
    let grown = curve(p.curves[0], p.t).s();
    if def.bounce != 0 && p.position.y < p.birth_height {
        p.position.y = p.birth_height;
        p.velocity.y = (-(r(p.velocity.y) * BOUNCE)).s();
    }
    let (start, end) = (e.start_size[p.size_index as usize], e.end_size[p.size_index as usize]);
    let before = p.size;
    p.size = if def.growth != 0 {
        ((r(end) - start) * grown + start).s()
    } else {
        start
    };
    if def.flags & STANDS != 0 {
        p.position.y = (r(p.size) - before + p.position.y).s();
    }
    p.life_left = (r(p.life_left) - dt).s();
}

/// Colour of a particle after its curves, ARGB (0x46fc59).
pub fn colour(p: &Particle) -> u32 {
    let [_, change, fade, _] = p.curves;
    if change == 0 && fade == 0 {
        return p.start_colour;
    }
    let (a, b) = (p.start_colour.to_be_bytes(), p.end_colour.to_be_bytes());
    let k = [fade, change, change, change].map(|c| curve(c, p.t).s());
    u32::from_be_bytes(std::array::from_fn(|i| {
        let (a, b) = (r(a[i].into()), r(b[i].into()));
        r(((b - a) * k[i] + a).s()).to_i32() as u8
    }))
}
