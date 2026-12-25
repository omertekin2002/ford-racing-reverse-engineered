//! Cars: surfaces, reflection view, shadow pictures, lamps, liveries, opacity; the models of the menu pages (`render-cars.md`). Task: render-cars.

use super::gpu::Gpu;
use super::{Files, Passes};

/// The passes of this part.
pub struct Cars;

impl Passes for Cars {}

/// Creates the part, see [`super::OriginalRenderer::new`].
pub fn passes(_gpu: &mut Gpu, _files: &Files) -> Box<dyn Passes> {
    Box::new(Cars)
}
