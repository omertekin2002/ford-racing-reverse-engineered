//! Sparks (`effects.md` 6).

use crate::world::effects::{Spark, Sparks};
use fr3_base::mem::Field;
use fr3_base::rng::Lcg;
use fr3_base::{Real, Vec3, r};

/// Length of the ring.
const SPARKS: usize = 600;

/// 0x46b900, at program start: the ring with the brightness of every place.
pub fn start(rng: &mut Lcg) -> Sparks {
    let sparks = (0..SPARKS)
        .map(|_| {
            let (f, brightness) = super::snow::flake(rng);
            Spark {
                position: f.position,
                velocity: f.velocity,
                tail: f.position,
                brightness,
                ..Spark::zero()
            }
        })
        .collect();
    Sparks {
        sparks,
        ..Sparks::zero()
    }
}

/// 0x46bd50: fills the places that have been saved up since the last contact. Below 20 m/s the sparks are dead at once.
pub fn emit(s: &mut Sparks, rng: &mut Lcg, contact: Vec3, up: Vec3, velocity: Vec3, ground: f32) {
    let speed = velocity.length().s();
    let back = velocity.negated().unit();
    let across = back.cross(up);
    let normal = back.cross(across);
    let over = (r(speed) + -15.0f32).s();
    let over = over.clamp(0.0, 30.0);
    let force = (r(over) * 0.03f32).s();
    let alive = i32::from(over > 5.0);
    for i in s.written..s.allowed {
        let along = (rng.unit() * 1.0f32 + 1.2f32).s();
        let sideways = (rng.unit() * 0.4f32 + -0.2f32).s();
        let mut upwards = (0.2f32 - rng.unit() * 0.8f32).s();
        if rng.unit() < 0.09 {
            upwards = (-1.0f32 - rng.unit() * 0.4f32).s();
        }
        let jitter = [rng.unit(), rng.unit(), rng.unit()];
        rng.draw();
        let u = normal.times(upwards);
        let forward = back.times(along);
        let side = across.times(sideways);
        let v = Vec3::new(
            ((r(forward.x) + u.x + side.x) * force).s(),
            ((r(forward.y) + u.y + side.y) * force).s(),
            // the sum of the first two is stored here
            ((r((r(forward.z) + u.z).s()) + side.z) * force).s(),
        );
        let mut jitter = jitter.into_iter();
        let position = contact.plus(u.map(|u| (jitter.next().unwrap_or_default() * 0.1f32 * u).s()));
        // the ring can hold more numbers than places only between two ticks
        if let Some(spark) = s.sparks.get_mut(i as usize) {
            *spark = Spark {
                position,
                velocity: v,
                tail: v,
                ground,
                age: 0.0,
                alive,
                brightness: spark.brightness,
            };
        }
    }
    s.written = s.allowed;
}

/// 0x46bb70, once per tick.
pub fn update(s: &mut Sparks, dt: f32) {
    let dt = r(dt);
    s.accumulator = (dt * 55.0f32 + s.accumulator).s();
    while s.accumulator > 1.0 {
        s.accumulator = (r(s.accumulator) + -1.0f32).s();
        s.allowed += 1;
    }
    if s.allowed > SPARKS as i32 {
        (s.allowed, s.written) = (0, 0);
    }
    let step = r((dt * 13.0f32).s());
    let fall = (dt * 3.0f32).s();
    for spark in s.sparks.iter_mut().filter(|s| s.alive != 0) {
        let v = &mut spark.velocity;
        v.y = (r(v.y) - fall).s();
        if spark.position.y < spark.ground {
            v.y = (r(v.y) * Real::new(-0.5)).s();
            spark.position.y = spark.ground;
        }
        let left = 2.0f32 - r(spark.age);
        let long = (left * (left * left * left) * 0.1f32).s();
        spark.position = spark.position.plus(spark.velocity.times(step));
        spark.age = (r(spark.age) + dt).s();
        spark.tail = spark.velocity.times(r(long));
        if spark.age > 2.0 {
            spark.alive = 0;
        }
    }
}
