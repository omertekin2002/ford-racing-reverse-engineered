//! The report of a car (car data +0x12c, 44 bytes): written by 0x4ded30, read by 0x4dee80 (`multiplayer.md` 8.3). All numbers are cut, not rounded.

use crate::world::{CarId, World};
use fr3_base::num::clamp;
use fr3_base::{Mat, Real, Vec3, r, vec3};

/// Length of a report in bytes.
pub const SIZE: usize = 44;
/// Largest length of the three packed vectors: m/s, m/s2 (0x4dedd8) and kg m2/s (0x4dee19).
pub const MAX_SPEED: f32 = 112.0;
/// See [`MAX_SPEED`].
pub const MAX_ACCELERATION: f32 = 80.0;
/// See [`MAX_SPEED`].
pub const MAX_MOMENTUM: f32 = 20_000.0;
/// 1/127 (0x55d478).
pub const STEER_UNIT: f32 = f32::from_bits(0x3c01_0204);

/// The original's pi, 3.14159265359 (0x549780).
const PI: Real = Real::new(f64::from_bits(0x4009_21fb_5444_2eea));
/// 1/2pi and 1/pi (0x549788, 0x549798), of a better pi.
const PER_TURN: Real = Real::new(f64::from_bits(0x3fc4_5f30_6dc9_c709));
const PER_HALF_TURN: Real = Real::new(f64::from_bits(0x3fd4_5f30_6dc9_c709));
/// Steps of 11 and of 10 bits, and the size of a step.
const FINE: f32 = 2047.0;
const COARSE: f32 = 1023.0;
const FINE_STEP: f32 = 1.0 / FINE;
const COARSE_STEP: f32 = 1.0 / COARSE;

/// A vector: its direction, and its length in 65535ths of a largest one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Packed {
    /// x in bits 31..21, y in 20..11, z in 10..0.
    pub direction: u32,
    /// 0..=65535.
    pub length: u16,
}

/// What a computer reports of its car.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarReport {
    /// Yaw in bits 31..21, pitch in 20..11, roll in 10..0.
    pub rotation: u32,
    /// Up to [`MAX_SPEED`].
    pub velocity: Packed,
    /// Up to [`MAX_ACCELERATION`]. The receiver does not use it.
    pub acceleration: Packed,
    /// Up to [`MAX_MOMENTUM`].
    pub momentum: Packed,
    /// Engine speed.
    pub rpm: u16,
    /// Place of the car.
    pub position: Vec3,
    /// Laps.
    pub progress: f32,
    /// 0..=255.
    pub brake: u8,
    /// 0..=255.
    pub throttle: u8,
    /// -1, 0, 1 ..
    pub gear: i8,
    /// -127..=127.
    pub steer: i8,
}

impl CarReport {
    /// 0x4ded30: the report of a car.
    pub fn of(w: &World, car: CarId) -> Self {
        let (c, m, state) = (&w.cars[car.i()], &w.models[car.i()], &w.body(car).state);
        Self {
            rotation: pack_rotation(&c.matrix),
            velocity: pack(c.velocity, MAX_SPEED),
            acceleration: pack(*state.acceleration[0], MAX_ACCELERATION),
            momentum: pack(*state.angular_momentum[0], MAX_MOMENTUM),
            rpm: r(m.rpm).to_i32() as u16,
            position: c.matrix.pos,
            progress: c.progress,
            brake: m.quantised_brake,
            throttle: m.quantised_throttle,
            gear: m.gear,
            steer: m.quantised_steer,
        }
    }

    /// As it goes over the wire, little endian.
    pub fn to_bytes(&self) -> [u8; SIZE] {
        let mut out = Vec::with_capacity(SIZE);
        let vectors = [self.velocity, self.acceleration, self.momentum];
        out.extend(self.rotation.to_le_bytes());
        out.extend(vectors.iter().flat_map(|v| v.direction.to_le_bytes()));
        out.extend(vectors.iter().flat_map(|v| v.length.to_le_bytes()));
        out.extend(self.rpm.to_le_bytes());
        let Vec3 { x, y, z } = self.position;
        out.extend([x, y, z, self.progress].iter().flat_map(|v| v.to_le_bytes()));
        out.extend([self.brake, self.throttle, self.gear as u8, self.steer as u8]);
        out.try_into().expect("44 bytes")
    }

    /// The report in a message. `None` when it is too short.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        let data = data.get(..SIZE)?;
        let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().expect("4 bytes"));
        let half = |at: usize| u16::from_le_bytes(data[at..at + 2].try_into().expect("2 bytes"));
        let real = |at: usize| f32::from_bits(word(at));
        let packed = |i: usize| Packed {
            direction: word(4 + 4 * i),
            length: half(0x10 + 2 * i),
        };
        Some(Self {
            rotation: word(0),
            velocity: packed(0),
            acceleration: packed(1),
            momentum: packed(2),
            rpm: half(0x16),
            position: vec3(real(0x18), real(0x1c), real(0x20)),
            progress: real(0x24),
            brake: data[0x28],
            throttle: data[0x29],
            gear: data[0x2a] as i8,
            steer: data[0x2b] as i8,
        })
    }
}

fn join(high: i32, middle: i32, low: i32) -> u32 {
    (high as u32 & 0x7ff) << 21 | (middle as u32 & 0x3ff) << 11 | low as u32 & 0x7ff
}

fn split(v: u32) -> [Real; 3] {
    [v >> 21, v >> 11 & 0x3ff, v & 0x7ff].map(|n| Real::int(n as i32))
}

/// 0x42baf0 and 0x42bc90: direction and length of a vector.
pub fn pack(v: Vec3, max: f32) -> Packed {
    let unit = v.unit().map(|c| clamp(c, -1.0, 1.0));
    let part = |c: f32| (r(c) + 1.0) * 0.5;
    let x = (part(unit.x) * FINE).s();
    let y = (part(unit.y) * COARSE).s();
    let z = part(unit.z) * FINE;
    let length = clamp(v.length().s(), 0.0, max);
    Packed {
        direction: join(r(x).to_i32(), r(y).to_i32(), z.to_i32()),
        length: (r(length) / max * 65535.0f32).to_i32() as u16,
    }
}

/// 0x42bd00: the vector again.
pub fn vector(p: Packed, max: f32) -> Vec3 {
    let [x, y, z] = split(p.direction);
    let x = (x * FINE_STEP * 2.0).s();
    let y = (y * COARSE_STEP * 2.0).s();
    let z = z * FINE_STEP * 2.0;
    let unit = vec3((r(x) - 1.0).s(), (r(y) - 1.0).s(), (z - 1.0).s()).map(|c| clamp(c, -1.0, 1.0));
    let share = (Real::int(p.length.into()) * (1.0f32 / 65535.0)).s();
    let length = clamp((r(max) * share).s(), 0.0, max);
    unit.unit().times(r(length))
}

/// 0x42cdd0: yaw, pitch and roll of a rotation.
pub fn pack_rotation(m: &Mat) -> u32 {
    let yaw = r(m.forward.x).atan2(m.forward.z);
    let pitch = r(m.forward.y).asin();
    let roll = r(-m.right.y).atan2(m.up.y);
    let turn = |a: Real| ((a + PI) * PER_TURN * FINE).to_i32();
    let pitch = ((pitch + PI * 0.5) * PER_HALF_TURN * COARSE).to_i32();
    join(turn(yaw), pitch, turn(roll))
}

/// 0x42ceb0: the rotation again, without a place.
pub fn rotation(packed: u32) -> Mat {
    let [yaw, pitch, roll] = split(packed);
    let yaw = (yaw * FINE_STEP * (PI * 2.0)).s();
    let pitch = (pitch * COARSE_STEP * PI).s();
    let roll = (roll * FINE_STEP * (PI * 2.0) - PI).s();
    Mat::from_angles((r(yaw) - PI).s(), (r(pitch) - PI * 0.5).s(), roll, Vec3::ZERO)
}
