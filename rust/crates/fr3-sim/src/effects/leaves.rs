//! Leaves that fall in boxes of the track and leaves that wheels throw up (`effects.md` 8).

use crate::world::effects::{Leaf, LeafBox, ThrownLeaf, ThrownLeaves};
use fr3_base::mem::Field;
use fr3_base::rng::Lcg;
use fr3_base::{Real, Vec3, r, vec3};

/// Leaves of a box, and of the ring for all wheels.
const LEAVES: usize = 128;
/// Squared distance up to which a box is kept moving and drawn, m^2.
const NEAR: Real = Real::new(14_400.0);
/// A leaf starts again when it is this far below the middle of its box.
const DEPTH: f32 = -11.5;
/// Leaves that one wheel throws up at a time, and the last place of the ring from which it may begin.
const HANDFUL: usize = 10;
const LAST_START: i32 = 118;
/// How long thrown leaves live, s.
const LIFE: f32 = 4.0;

impl LeafBox {
    /// 0x46caa0: a box without leaves.
    pub fn new([centre, forward, up, right]: [Vec3; 4]) -> Self {
        Self {
            centre,
            axes: [forward.into(), up.into(), right.into()],
            leaves: vec![Leaf::zero(); LEAVES],
            ..Self::zero()
        }
    }

    /// `at + axis * f(random)`, with a number for each component, and one for the fourth.
    fn along(at: Vec3, axis: Vec3, rng: &mut Lcg, f: impl Fn(Real) -> Real) -> Vec3 {
        let p = at.zip(axis, |p, a| (f(rng.unit()) * a + p).s());
        rng.draw();
        p
    }

    /// 0x46c480: leaves everywhere in the box.
    pub fn fill(&mut self, rng: &mut Lcg) {
        let [forward, up, right] = self.axes.map(|a| *a);
        (self.time, self.time2) = (0.0, 0.0);
        for leaf in &mut self.leaves {
            rng.draw();
            let p = Self::along(self.centre, forward, rng, |u| u + -0.5f32);
            let p = Self::along(p, up, rng, |u| u * 2.0f32 + -0.6f32);
            let p = Self::along(p, right, rng, |u| u + -0.5f32);
            let sideways = |rng: &mut Lcg| {
                let n = Real::int(rng.draw() as i32 - 0x4000);
                (n * 6.103_515_6e-5_f32 * 2.5f32 * 0.9f32).s()
            };
            let vx = sideways(rng);
            let vy = (-(rng.unit() * 5.0f32 + 5.0f32) * 0.25f32).s();
            let vz = sideways(rng);
            // a brightness that nothing reads
            rng.draw();
            *leaf = Leaf {
                position: p,
                velocity: vec3(vx, vy, vz),
                ..Leaf::zero()
            };
        }
    }

    /// One tick (0x46cc10).
    fn update(&mut self, rng: &mut Lcg, cameras: &[Option<Vec3>; 2], dt: f32) {
        self.time = (r(dt) + self.time).s();
        self.time2 = (r(self.time2) + dt).s();
        let near = |c: &Vec3| self.centre.distance_xz_squared(*c) < NEAR;
        self.near = i32::from(cameras.iter().flatten().any(near));
        if self.near == 0 {
            return;
        }
        let [forward, up, right] = self.axes.map(|a| *a);
        let bottom = (r(self.centre.y) + DEPTH).s();
        for leaf in &mut self.leaves {
            leaf.alive = 1;
            if r(bottom) - rng.unit() > r(leaf.position.y) {
                let p = Self::along(self.centre, forward, rng, |u| u + -0.5f32);
                let p = Self::along(p, up, rng, |u| 2.0f32 - u * 0.3f32);
                leaf.position = Self::along(p, right, rng, |u| u + -0.5f32);
                leaf.age = 0.0;
            }
            leaf.age = (r(dt) + leaf.age).s();
            leaf.position = leaf.position.plus_scaled(leaf.velocity, dt);
        }
    }
}

/// 0x463120: the boxes of a track. Each is filled three times, twice of them before it has its place.
pub fn boxes(places: &[[Vec3; 4]], rng: &mut Lcg) -> Vec<LeafBox> {
    let mut all: Vec<LeafBox> = places.iter().map(|&p| LeafBox::new(p)).collect();
    for _ in 0..2 {
        all.iter_mut().for_each(|b| b.fill(rng));
    }
    all.iter_mut().for_each(|b| b.fill(rng));
    all
}

/// 0x46cc10.
pub fn update_boxes(boxes: &mut [LeafBox], rng: &mut Lcg, cameras: &[Option<Vec3>; 2], dt: f32) {
    for b in boxes {
        b.update(rng, cameras, dt);
    }
}

/// 0x46c900, at program start: the ring without leaves.
pub fn ring(rng: &mut Lcg) -> ThrownLeaves {
    // filled twice; the numbers are a brightness that nothing reads
    for _ in 0..2 * 2 * LEAVES {
        rng.draw();
    }
    ThrownLeaves {
        leaves: vec![ThrownLeaf::zero(); LEAVES],
        ..ThrownLeaves::zero()
    }
}

/// 0x46d200: a wheel throws up ten leaves with about this velocity.
pub fn throw(ring: &mut ThrownLeaves, rng: &mut Lcg, position: Vec3, velocity: Vec3) {
    let speed = velocity.length();
    if speed <= 15.0 {
        return;
    }
    let speed = (r(speed.s()) + -14.0f32).s();
    let k = (r(if speed < 8.0 { speed } else { 8.0 }) * 0.7f32).s();
    let mut wide = (r(k) * 0.066_666_67_f32 * 1.7f32).s();
    let along = velocity.unit_fast();
    let side = along.cross(Vec3::UP);
    let along = along.times(k);
    let first = ring.index as usize;
    for leaf in &mut ring.leaves[first..first + HANDFUL] {
        if rng.unit() < 0.1 {
            wide = ((rng.unit() * 0.5f32 + 1.2f32) * wide).s();
        }
        let v = LeafBox::along(along, Vec3::UP, rng, |u| (u * 2.8f32 + 1.9f32) * wide);
        let v = LeafBox::along(v, side, rng, |u| (u * 20.0f32 + -10.0f32) * wide);
        *leaf = ThrownLeaf {
            position,
            velocity: v,
            age: 0.0,
            alive: 1,
        };
        ring.live += 1;
    }
}

/// 0x46d040: the leaves that wheels have thrown up.
pub fn update_thrown(ring: &mut ThrownLeaves, dt: f32) {
    if ring.live == 0 {
        return;
    }
    ring.live = 0;
    let dt = r(dt);
    ring.index_time = (dt * 15.0f32 + ring.index_time).s();
    ring.time = (dt + ring.time).s();
    while ring.index_time > 1.0 {
        ring.index_time = (r(ring.index_time) + -1.0f32).s();
        ring.index += 1;
    }
    if ring.index > LAST_START {
        ring.index = 0;
    }
    let pull = vec3((0.0f32 * dt).s(), (dt * -1.2f32).s(), (0.0f32 * dt).s());
    let slower = r((-dt * 0.81f32).s());
    for leaf in ring.leaves.iter_mut().filter(|l| l.alive != 0) {
        let v = leaf.velocity;
        let step = |p: f32, v: f32, g: f32| ((r(v) + g) * dt + p).s();
        leaf.position = vec3(
            step(leaf.position.x, v.x, pull.x),
            step(leaf.position.y, v.y, pull.y),
            step(leaf.position.z, v.z, pull.z),
        );
        leaf.velocity = v.plus(pull).map(|x| (r(x) * slower + x).s());
        leaf.age = (r(leaf.age) + dt).s();
        if leaf.age > LIFE {
            leaf.alive = 0;
        } else {
            ring.live += 1;
        }
    }
}
