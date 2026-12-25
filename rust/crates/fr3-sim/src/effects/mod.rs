//! Particles, tyre smoke, dirt, skid marks, sparks, snow, leaves, blur, streaks (`effects.md`). Owner: sim-effects.

use crate::world::{CarId, World};
use fr3_api::draw::EffectsDraw;
use fr3_base::Vec3;

/// 0x514f60, once per tick after all entities.
pub fn update(w: &mut World) {
    let _ = w;
    todo!("sim-effects: 0x514f60")
}

/// 0x517930: wheel effects of a car, at the end of its update.
pub fn wheels(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-effects: 0x517930")
}

/// 0x4e06b0 and 0x4dca60: boost flame and exhaust smoke of a car.
pub fn exhausts(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-effects: 0x4e06b0")
}

/// 0x4dcee0: switches all emitters of a car off.
pub fn car_off(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-effects: 0x4dcee0")
}

/// 0x46bd50: sparks at a contact.
pub fn sparks(w: &mut World, contact: Vec3, up: Vec3, velocity: Vec3, ground: f32) {
    let _ = (w, contact, up, velocity, ground);
    todo!("sim-effects: 0x46bd50")
}

/// 0x4f2000: slipstream streaks of the viewed car.
pub fn slipstream(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-effects: 0x4f2000")
}

/// 0x469110, 0x46b140, 0x46c480: pools and track emitters of a new race.
pub fn create(w: &mut World, set: &crate::data::EffectSet) {
    let _ = (w, set);
    todo!("sim-effects: 0x469110")
}

/// What the renderer needs (0x51ba30).
pub fn draw(w: &World) -> EffectsDraw {
    let _ = w;
    todo!("sim-effects: 0x51ba30")
}
