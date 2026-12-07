//! Car-to-car collisions: `resolveCarCollision` from `engine/src/physics/collision.ts`, with its helpers.
//!
//! The wall contacts (`resolveStaticContact`, `resolveBarrierContact`) live on [`Vehicle`] itself, since every step
//! runs them; this module adds the contact between two cars, which the race step resolves once per pair after every
//! car has stepped. Each operation keeps TypeScript's order, so `tests/ai_oracle.rs` gets the same bits.

use crate::jsmath::expm1;
use crate::sim::{Vehicle, add, dot, normalize, scale, sub};
use crate::track::WorldSphere;

type Vec3 = [f64; 3];

/// `carContactImpulseShare`: the share of the closing speed at the contact point one car-to-car contact takes out per
/// resolve (issue #144: 0.3 lets a shove play out over a few frames instead of one spin-inducing kick).
pub const CAR_CONTACT_IMPULSE_SHARE: f64 = 0.3;

/// `saturateCollisionImpulse`: `-40000 · expm1(-|raw| / 40000)`, an impulse that saturates at 40,000.
pub fn saturate_collision_impulse(raw: f64) -> f64 {
    -40000.0 * expm1(-raw.abs() / 40000.0)
}

struct SphereContact {
    point: Vec3,
    normal: Vec3,
    penetration: f64,
}

/// `sphereContact(a, b, fallback)`.
fn sphere_contact(a: &WorldSphere, b: &WorldSphere, fallback: Vec3) -> Option<SphereContact> {
    let delta = sub(b.center, a.center);
    let distance_sq = dot(delta, delta);
    let radius = a.radius + b.radius;
    // `distanceSq > radius * radius` returns; NaN falls through, as in TypeScript.
    if distance_sq > radius * radius {
        return None;
    }
    let distance = distance_sq.sqrt();
    let normal = if distance > 1e-9 {
        scale(delta, 1.0 / distance)
    } else {
        fallback
    };
    Some(SphereContact {
        point: add(a.center, scale(normal, a.radius)),
        normal,
        penetration: radius - distance,
    })
}

/// `resolveCarCollision(a, b)`: resolve the deepest sphere contact between two cars once, returning the impulse
/// (0 without contact or closing speed). Two distinct cars only: TypeScript's `a === b` guard is Rust's borrow rule.
pub fn resolve_car_collision(a: &mut Vehicle, b: &mut Vehicle) -> f64 {
    let inverse_mass = a.inverse_mass() + b.inverse_mass();
    if inverse_mass <= 0.0 {
        return 0.0;
    }
    let spheres_a = a.world_spheres();
    let spheres_b = b.world_spheres();
    let fallback = normalize(sub(a.state.linear_velocity, b.state.linear_velocity), [1.0, 0.0, 0.0]);
    let mut contact: Option<SphereContact> = None;
    for sphere_a in &spheres_a {
        for sphere_b in &spheres_b {
            if let Some(candidate) = sphere_contact(sphere_a, sphere_b, fallback) {
                // `!contact || candidate.penetration > contact.penetration`.
                if contact.as_ref().is_none_or(|c| candidate.penetration > c.penetration) {
                    contact = Some(candidate);
                }
            }
        }
    }
    let Some(SphereContact {
        point,
        normal,
        penetration,
    }) = contact
    else {
        return 0.0;
    };

    let closing = dot(sub(a.point_velocity(point), b.point_velocity(point)), normal);
    let mut j = 0.0;
    if closing > 0.0 {
        let denominator = a.effective_inverse_mass(point, normal) + b.effective_inverse_mass(point, normal);
        if denominator > 0.0 {
            j = saturate_collision_impulse(CAR_CONTACT_IMPULSE_SHARE * closing / denominator);
            a.apply_impulse(scale(normal, -j), point);
            b.apply_impulse(scale(normal, j), point);
        }
    }

    if penetration > 0.0 {
        a.translate(scale(normal, -penetration * a.inverse_mass() / inverse_mass));
        b.translate(scale(normal, penetration * b.inverse_mass() / inverse_mass));
    }
    j
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saturation_is_odd_free_and_bounded() {
        assert_eq!(saturate_collision_impulse(0.0), 0.0);
        assert_eq!(saturate_collision_impulse(-5.0), saturate_collision_impulse(5.0));
        assert!(saturate_collision_impulse(1e9) <= 40000.0);
        assert!((saturate_collision_impulse(1.0) - 1.0).abs() < 1e-4);
    }
}
