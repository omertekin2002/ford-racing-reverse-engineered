//! Particles, skid marks, sparks, snow, leaves, boost blur, speed streaks, markers, the drawn racing line (`effects.md`, `modes-special.md` 1.6, 4.1). Task: render-effects-2d.

use super::gpu::Gpu;
use super::{Files, Passes};

/// The passes of this part.
pub struct Effects;

impl Passes for Effects {}

/// Creates the part, see [`super::OriginalRenderer::new`].
pub fn passes(_gpu: &mut Gpu, _files: &Files) -> Box<dyn Passes> {
    Box::new(Effects)
}
