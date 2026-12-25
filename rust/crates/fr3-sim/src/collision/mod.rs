//! Walls, body points, bodies against bodies, contact flags, impact effects, overturned cars (`collision.md`). Owner:
//! sim-collision.

pub mod props;

use crate::world::{BodyId, CarId, World};

/// Ground queries of all points of a body for this substep: 0x501e30 (cars), 0x501b50 (props), each through
/// 0x5068a0.
pub fn ground_points(w: &mut World, body: BodyId) {
    let _ = (w, body);
    todo!("sim-collision: 0x5068a0")
}

/// 0x502760, first part, or 0x5023d0 for props: body points on the ground. Cars go on with
/// `tyres::wheels_on_ground`.
pub fn ground_response(w: &mut World, body: BodyId) {
    let _ = (w, body);
    todo!("sim-collision: 0x502760")
}

/// 0x504ff0: a car against the walls of its cell.
pub fn walls(w: &mut World, body: BodyId) {
    let _ = (w, body);
    todo!("sim-collision: 0x504ff0")
}

/// 0x503830: two bodies.
pub fn pair(w: &mut World, a: BodyId, b: BodyId) {
    let _ = (w, a, b);
    todo!("sim-collision: 0x503830")
}

/// 0x50cd90: blinking and reset of an overturned car, once per tick.
pub fn overturned(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-collision: 0x50cd90")
}
