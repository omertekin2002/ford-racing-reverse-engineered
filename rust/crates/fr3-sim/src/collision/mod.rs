//! Walls, body points, bodies against bodies, contact flags, impact effects, overturned cars (`collision.md`). Owner:
//! sim-collision.
//!
//! | file | what |
//! |---|---|
//! | [`probes`] | the ground under every contact point |
//! | [`response`] | impulses; body points and corners of props on the ground |
//! | [`walls`] | a car against the wall segments of its cell |
//! | [`pairs`] | two bodies, sphere by sphere |
//! | [`impact`] | sound, vibration, sparks and messages of a hit; contact flags for the AI |
//! | [`props`] | movable props: creation, first contact, rest, reset, removal |
//! | [`overturned`] | blinking and reset of a car on its side or roof |

pub mod impact;
mod overturned;
mod pairs;
mod probes;
pub mod props;
mod response;
mod walls;

pub use overturned::{overturned, put_back};
pub use pairs::pairs;
pub use probes::ground_points;
pub use response::ground_response;
pub use walls::walls;

use crate::world::{Body, BodyId, Slot};
use fr3_base::Vec3;
use fr3_base::vec::vec3;

/// Two different elements of a list, both mutable.
fn two<T>(list: &mut [T], a: usize, b: usize) -> (&mut T, &mut T) {
    let [a, b] = list.get_disjoint_mut([a, b]).expect("two different bodies with slots");
    (a, b)
}

/// The body in a slot.
fn body(bodies: &mut [Option<Box<Body>>], id: BodyId) -> &mut Body {
    bodies[id.i()].as_mut().expect("the slot has a body")
}

/// Centre and radius of a placed sphere.
#[derive(Clone, Copy, Debug)]
struct Sphere {
    centre: Vec3,
    radius: f32,
}

/// 0x5078d0: puts the collision spheres of a body into the world.
pub(crate) fn place_spheres(slot: &mut Slot, body: &Body) {
    use fr3_base::r;
    slot.spheres_placed = 1;
    let (m, pos, scale) = (&body.state.attitude[0], *body.state.position[0], body.scale);
    for (placed, s) in slot.placed_spheres.iter_mut().zip(&slot.spheres) {
        let own = vec3((r(s.x) * scale.x).s(), (r(s.y) * scale.y).s(), (r(s.z) * scale.z).s());
        let p = m.rotate(own).plus(pos);
        (placed.x, placed.y, placed.z) = (p.x, p.y, p.z);
        placed.w = (r(s.w) * scale.w).s();
    }
}

impl Slot {
    /// Placed sphere `i`.
    fn sphere(&self, i: usize) -> Sphere {
        let s = self.placed_spheres[i];
        Sphere {
            centre: vec3(s.x, s.y, s.z),
            radius: s.w,
        }
    }
}
