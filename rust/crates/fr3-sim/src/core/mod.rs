//! Rigid bodies: step order, integrator, damping, mass, inertia, lists, settling (`physics-core.md`). Owner: sim-core.

use crate::world::{BodyId, World};
use fr3_base::Vec3;

/// 0x4fd070: latches of the substep, then the ground queries of all points ([`crate::collision::ground_points`]).
pub fn prologue(w: &mut World, k: i32) {
    let _ = (w, k);
    todo!("sim-core: 0x4fd070")
}

/// 0x4fd5e0: ground response, contacts, integration, list upkeep, guard.
pub fn step(w: &mut World, k: i32) {
    let _ = (w, k);
    todo!("sim-core: 0x4fd5e0")
}

/// 0x4fe350: force `d * k` at `point`, an offset from the model origin in world axes, into the accumulators of stage 0.
pub fn add_force(w: &mut World, body: BodyId, point: Vec3, d: Vec3, k: f32) {
    let _ = (w, body, point, d, k);
    todo!("sim-core: 0x4fe350")
}

/// 0x500b60: mass, centre of gravity and inertia from the mass list.
pub fn mass_properties(w: &mut World, body: BodyId) {
    let _ = (w, body);
    todo!("sim-core: 0x500b60")
}

/// 0x4f9eb0: 150 substeps that settle the cars before a race.
pub fn settle(w: &mut World) {
    let _ = w;
    todo!("sim-core: 0x4f9eb0")
}

/// 0x4fb3d0: fills a body (again) from its entity.
pub fn init_body(w: &mut World, body: BodyId) {
    let _ = (w, body);
    todo!("sim-core: 0x4fb3d0")
}

/// 0x501600: moves a body to the dead list or back.
pub fn set_active(w: &mut World, body: BodyId, active: bool) {
    let _ = (w, body, active);
    todo!("sim-core: 0x501600")
}
