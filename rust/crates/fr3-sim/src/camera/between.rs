//! Pictures between two ticks, as FR3AddOns draws them (`addons-plugin.md` 3): cars and cameras stand between their last two places, everything
//! else stays as the newest tick left it.
//!
//! The plugin is compiled for SSE: numbers here are plain `f32` operations, rounded to nearest.

use fr3_api::draw::RaceDraw;
use fr3_base::{Mat, Vec3};

/// Faster than this nothing moves, m/s (P:10038c30); what does was put to another place.
const FASTEST: f32 = 150.0;
/// Least sum of the products of the three axes before and after (P:10038c00).
const LEAST_LIKENESS: f32 = 2.5;

/// The places before the newest tick.
#[derive(Clone, Debug, Default)]
pub struct Between {
    cars: Vec<Option<Mat>>,
    /// By player. A view that was off keeps the place that it had.
    views: [Option<Mat>; 2],
}

impl Between {
    /// To be called before each tick with the picture of the last one (P:cd10, P:ac90). `moving`: the tick has physics. In an intro it has none; then
    /// the plugin, which asks where the cars publish their places (0x512ad0), knows of no car and leaves all as they are.
    pub fn before_tick(&mut self, last: &RaceDraw, moving: bool) {
        self.cars.clear();
        for car in last.cars.iter().filter(|c| moving && !c.ghost) {
            let i = usize::from(car.car);
            if self.cars.len() <= i {
                self.cars.resize(i + 1, None);
            }
            self.cars[i] = Some(car.matrix);
        }
        for view in &last.views {
            if let Some(v) = self.views.get_mut(usize::from(view.player)) {
                *v = Some(view.camera);
            }
        }
    }

    /// The tick had no physics after all: no car has published its place. So it is with the tick that finds the replay at its end, which has row 0 of the
    /// frame table.
    pub fn stood(&mut self) {
        self.cars.clear();
    }

    /// Forgets all places, for a new race.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// P:8590: moves the cars and views of the newest picture back to where they were at the part `f` (0..=1) of the way from the last tick.
    /// `wait`: units of 0.1 ms from tick to tick (`addons-plugin.md` 3).
    ///
    /// Not while the race is paused or the time scale is not 1: then the game draws each tick once. The ghost is not among the cars; it jumps from
    /// tick to tick.
    pub fn place(&self, newest: &mut RaceDraw, f: f32, wait: u32) {
        let reach = reach(wait);
        for car in newest.cars.iter_mut().filter(|c| !c.ghost) {
            if let Some(Some(from)) = self.cars.get(usize::from(car.car)) {
                car.matrix = between(from, &car.matrix, f, reach);
            }
        }
        for view in &mut newest.views {
            if let Some(Some(from)) = self.views.get(usize::from(view.player)) {
                view.camera = between(from, &view.camera, f, reach);
            }
        }
    }
}

/// How far a thing can move in a tick, m. The plugin counts in ticks of the performance counter, 10 million a second.
pub fn reach(wait: u32) -> f32 {
    (wait * 1000) as f32 * FASTEST / 1e7
}

fn dot(a: Vec3, b: Vec3) -> [f32; 3] {
    [a.x * b.x, a.y * b.y, a.z * b.z]
}

/// P:2d20: the place at the part `f` of the way; the new one when it is too far away or turned too much.
pub fn between(from: &Mat, to: &Mat, f: f32, reach: f32) -> Mat {
    let step = |a: Vec3, b: Vec3| Vec3::new(b.x - a.x, b.y - a.y, b.z - a.z);
    let way = step(from.pos, to.pos);
    let distance = way.y * way.y + way.x * way.x + way.z * way.z;
    let [[r0, r1, r2], [u0, u1, u2], [f0, f1, f2]] = [
        dot(from.right, to.right),
        dot(from.up, to.up),
        dot(from.forward, to.forward),
    ];
    let likeness = r1 + r0 + r2 + 0.0 + u1 + u0 + u2 + f1 + f0 + f2;
    let near = distance <= reach * reach && likeness >= LEAST_LIKENESS;
    if !near {
        return *to;
    }
    let mix = |a: f32, b: f32| (b - a) * f + a;
    let mixed = |a: Vec3, b: Vec3| Vec3::new(mix(a.x, b.x), mix(a.y, b.y), mix(a.z, b.z));
    let axis = |a: Vec3, b: Vec3| {
        let v = mixed(a, b);
        let length = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
        if length > 0.0 {
            Vec3::new(v.x / length, v.y / length, v.z / length)
        } else {
            v
        }
    };
    Mat {
        right: axis(from.right, to.right),
        up: axis(from.up, to.up),
        forward: axis(from.forward, to.forward),
        pos: mixed(from.pos, to.pos),
    }
}
