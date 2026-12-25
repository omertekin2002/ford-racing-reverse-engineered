//! The 2D primitive list: pictures, fills, text, lines, clips, movies and the plugin's rule for wide screens (`addons-plugin.md` 2.2). Task: render-effects-2d.

use super::gpu::Gpu;
use super::{Files, Passes};

/// The passes of this part.
pub struct Ui2d;

impl Passes for Ui2d {}

/// Creates the part, see [`super::OriginalRenderer::new`].
pub fn passes(_gpu: &mut Gpu, _files: &Files) -> Box<dyn Passes> {
    Box::new(Ui2d)
}
