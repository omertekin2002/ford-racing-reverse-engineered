//! The ghost car of TIMEATTACK (`track-progress.md` 8). Owner: sim-track.
//!
//! It shows the player's best lap of this race. While a lap is driven the car's pose is sampled every half second; at the
//! line a better recording takes the place of the best one, which is played along with the next lap.

use crate::tyres::HUB_RAISE;
use crate::world::camera::ghost::{Ghost, SAMPLES};
use crate::world::{Car, CarId, World};
use fr3_api::draw::{CarDraw, WheelDraw};
use fr3_base::mem::Field;
use fr3_base::vec::hermite_weights;
use fr3_base::{Mat, Real, Vec3, Vec4, r};
use std::f32::consts::{PI, TAU};

/// Seconds between two samples (0x55da08).
const INTERVAL: f32 = 0.5;
/// Laps that must lie between two crossings of the line, and that a car must have driven for its lap to count (0x55d27c).
const LEAST_LAP: f32 = 0.5;
/// Turns of a wheel per metre: a radius of 0.35 m (0x55d840).
const TURNS_PER_METRE: f32 = f32::from_bits(0x3ee8_d229);
/// Turn of a wheel in one tick from which the blurred wheel is shown (0x55d84c).
#[allow(clippy::approx_constant)] // the exe has these few digits
const BLUR: Real = Real::new(1.570_796_326_795);
/// Greatest steering angle (0x55d854, 0x55d85c).
const MAX_STEER: f32 = 0.8;
/// 2 pi as the wrapping of the wheels has it (0x55d864, 0x55d874).
#[allow(clippy::approx_constant)] // the exe has these few digits
const TURN: Real = Real::new(6.283_185_307_18);
/// -pi in the same place (0x55d86c).
#[allow(clippy::approx_constant)] // the exe has these few digits
const HALF_TURN_BACK: Real = Real::new(-3.141_592_653_59);
/// Greatest opacity, out of 255 (0x55da28).
const MAX_OPACITY: f32 = 200.0;

/// 0x4e26d0 for every ghost, once per tick.
pub fn update(w: &mut World) {
    let dt = w.clock.tick_dt;
    for ghost in &mut w.ghosts {
        if let Some(car) = ghost.car {
            ghost.tick(&w.cars[car.i()], dt);
        }
    }
}

/// 0x4e1930: the ghost of a human car. The one made last comes first in the list of entities.
pub fn create(w: &mut World, car: CarId) {
    let ghost = Ghost {
        car: Some(car),
        matrix: Mat::IDENTITY,
        last_crossing: -1.0,
        // as a new model has them: opaque, all meshes shown
        opacity: 1.0,
        moving: true,
        ..Ghost::zero()
    };
    w.ghosts.insert(0, ghost);
}

/// 0x4dcf40: the car crosses the line, in either direction.
pub fn crossed_line(w: &mut World, car: CarId) {
    if let Some(ghost) = w.ghosts.iter_mut().find(|g| g.car == Some(car)) {
        ghost.cross(&w.cars[car.i()]);
    }
}

/// Pose, wheels and opacity of the visible ghosts for the renderer.
pub fn draw(w: &World) -> Vec<CarDraw> {
    let visible = w.ghosts.iter().filter(|g| g.visible);
    visible.filter_map(|g| Some(g.draw(w, g.car?))).collect()
}

/// The numbers are positive or zero: `x` above 1 becomes 1, and below 0 it is 0.
fn unit(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

impl Ghost {
    fn cross(&mut self, car: &Car) {
        let total = car.progress;
        if r(self.last_crossing) + LEAST_LAP >= total {
            return;
        }
        let whole_lap = total > LEAST_LAP;
        if self.lap_time < self.best_time && whole_lap && self.have_best != 0 {
            self.keep();
        }
        if self.have_best == 0 && whole_lap {
            if self.recorded < SAMPLES as i32 {
                self.record(car);
            }
            self.keep();
        }
        self.index = 0;
        self.play_time = self.best_times[0];
        self.recorded = 0;
        self.lap_time = 0.0;
        self.record_time = 0.0;
        self.next_sample = 0.0;
        self.playing = 1;
        self.last_crossing = total;
    }

    /// 0x4dd070: the recording becomes the best lap.
    fn keep(&mut self) {
        let n = self.recorded as usize;
        self.best_time = self.lap_time;
        self.best_count = self.recorded - 1;
        self.visible = true;
        self.best_positions[..n].copy_from_slice(&self.positions[..n]);
        self.best_rotations[..n].copy_from_slice(&self.rotations[..n]);
        self.best_times[..n].copy_from_slice(&self.times[..n]);
        self.have_best = 1;
    }

    /// 0x4e2a30: a sample of the car's pose.
    fn record(&mut self, car: &Car) {
        let i = self.recorded as usize;
        self.positions[i] = car.matrix.pos.into();
        self.rotations[i] = car.matrix.to_quaternion();
        self.times[i] = self.record_time;
        self.recorded += 1;
        self.next_sample = (r(self.next_sample) + INTERVAL).s();
    }

    fn tick(&mut self, car: &Car, dt: f32) {
        if car.progress >= 0.0 {
            if self.next_sample <= self.record_time && self.recorded < SAMPLES as i32 {
                self.record(car);
            }
            self.lap_time = (r(self.lap_time) + dt).s();
            self.record_time = (r(self.record_time) + dt).s();
        }
        if self.have_best == 0 || self.playing == 0 {
            self.visible = false;
            return;
        }
        self.play_time = (r(self.play_time) + dt).s();
        if self.play_time >= self.next_time() {
            while self.play_time >= self.next_time() {
                self.index += 1;
                if self.index > self.best_count - 2 {
                    // it is still drawn in this tick
                    self.playing = 0;
                    return;
                }
            }
            self.prepare_spline();
        }
        self.pose();
        self.fade(car.matrix.pos);
    }

    /// Time of the sample after `index`.
    fn next_time(&self) -> f32 {
        self.best_times[self.index as usize + 1]
    }

    /// 0x4e2840.
    fn prepare_spline(&mut self) {
        let i = self.index as usize;
        let p = |k: usize| self.best_positions[k].0;
        let slope = |a: Vec3, b: Vec3| b.minus(a).times(0.5f32);
        self.spline = [p(i), p(i + 1), slope(p(i - 1), p(i + 1)), slope(p(i), p(i + 2))].map(Into::into);
    }

    /// 0x4e2b00: the pose at `play_time`.
    fn pose(&mut self) {
        let i = self.index as usize;
        let (from, to) = (self.best_times[i], self.best_times[i + 1]);
        let s = ((r(self.play_time) - from) / (r(to) - from)).s();
        let rotation = self.best_rotations[i].slerp(self.best_rotations[i + 1], s);
        let [x, y, z, w] = hermite_weights(s);
        let [right, up, forward, pos] = self.spline.map(|c| c.0);
        let spline = Mat {
            right,
            up,
            forward,
            pos,
        };
        let next = Mat {
            pos: spline.combine(Vec4 { x, y, z, w }),
            ..Mat::from_quaternion(rotation)
        };
        self.turn_wheels(next.pos);
        self.matrix = next;
    }

    /// 0x4e1c00: steering and turning of the wheels, which are not recorded, from the move of this tick.
    fn turn_wheels(&mut self, next: Vec3) {
        let delta = next.minus(self.matrix.pos);
        let direction = delta.unit();
        let sideways = self.matrix.right.dot(direction).s();
        let ahead = self.matrix.forward.dot(direction).s();
        let turns = (delta.length() * TURNS_PER_METRE).s();
        let sign: f32 = if ahead < 0.0 { -1.0 } else { 1.0 };
        let turn = r(sign) * TAU * turns;
        self.moving = turn > BLUR;
        let angle = (r(sideways) / ahead).atan();
        // a car that has not moved has no direction: the comparison with NaN takes the first branch
        self.steer = if angle.compare(Real::new(-0.8)).is_none_or(|o| o.is_lt()) {
            -MAX_STEER
        } else {
            angle.s().min(MAX_STEER)
        };
        // 0x4e1e50
        self.spin = (r(self.spin) + turn.s()).s();
        while self.spin > PI {
            self.spin = (r(self.spin) - TURN).s();
        }
        while r(self.spin) < HALF_TURN_BACK {
            self.spin = (r(self.spin) + TURN).s();
        }
    }

    /// 0x4e2c30: opacity by the distance from the player's car, and at both ends of the lap.
    fn fade(&mut self, car: Vec3) {
        if self.index <= 0 {
            self.visible = false;
            self.opacity = 0.0;
            return;
        }
        let near = (car.distance_squared(self.matrix.pos) + Real::new(-16.0)) * 0.0025f32;
        let near = (r(unit(near.s())) * MAX_OPACITY).s();
        let t = &self.best_times;
        let end = if self.index == 1 {
            ((r(self.play_time) - t[1]) / (r(t[2]) - t[1])).s()
        } else if self.index == self.best_count - 2 {
            (Real::ONE - (r(self.play_time) - t[self.index as usize]) * 2.0f32).s()
        } else {
            1.0
        };
        let end = (r(unit(end)) * MAX_OPACITY).s();
        self.visible = true;
        self.opacity = (r(near.min(end)) * f32::from_bits(0x3b80_8081)).s();
    }

    fn draw(&self, w: &World, car: CarId) -> CarDraw {
        // not the livery of the player's car: that of a challenge comes from its race file, and the ghost still wears the menu's letter
        let owner = w.flow.race.participants.iter().find(|p| p.grid_index == car.i() as i32);
        let livery = owner
            .and_then(|p| w.flow.menu_liveries.get(p.player as usize))
            .copied()
            .unwrap_or_default();
        // the hubs are never posed: they stay where the model file has them. The body of the car keeps those places, raised
        let travel = |i: usize| {
            let hub = w.body(car).points[i].wheel.as_ref().map_or(0.0, |wheel| wheel.anchor.y);
            let radius = w.slots[car.i()].tyres[i].map_or(0.0, |t| w.db.tyres[t.i()].radius);
            (r(hub) - HUB_RAISE - radius).s()
        };
        CarDraw {
            car: car.i() as u8,
            ghost: true,
            record: w.cars[car.i()].record.map_or(0, |c| w.db.cars[c.i()].index as u16),
            livery: livery as u8,
            matrix: self.matrix,
            // the plugin interpolates the matrices of cars only
            cut: true,
            wheels: std::array::from_fn(|i| WheelDraw {
                travel: travel(i),
                steer: if i < 2 { self.steer } else { 0.0 },
                camber: 0.0,
                spin: self.spin,
                moving: self.moving,
            }),
            brake_lights: false,
            brake_flare: 0.0,
            reverse_lights: false,
            exhaust_flame: 0,
            spoiler: 0.0,
            opacity: [self.opacity; 2],
            height: 0.0,
            marker: None,
            name: None,
        }
    }
}
