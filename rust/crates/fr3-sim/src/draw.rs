//! Border to `fr3-render`: what the race looks like after a tick. Owner: sim-core; the parts come from
//! [`crate::camera::views`], [`crate::effects::draw`].

use crate::world::World;
use fr3_api::draw::RaceDraw;

/// State of cars, props, views and effects after a tick (car parts: 0x4df0d0).
pub fn race_draw(w: &World) -> RaceDraw {
    let _ = w;
    todo!("sim-core: 0x4df0d0")
}
