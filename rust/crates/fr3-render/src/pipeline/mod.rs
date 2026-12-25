//! The original's Direct3D 9 renderer on wgpu (`render-world.md` 1, `render-cars.md` 1). It replaces
//! [`crate::renderer`]; until `fr3-play` uses it both exist.
//!
//! | folder | task |
//! |---|---|
//! | this file, [`gpu`], [`world`] | render-world: frame order, device objects, track, sky, flares, bloom, depth of field |
//! | [`cars`] | render-cars: cars, reflection view, shadows, lamps, menu models |
//! | [`effects`], [`ui2d`] | render-effects-2d: particles, skids, sparks, snow, leaves, blur, streaks, markers; pictures, text, wide-screen rule |
//!
//! Vertex positions in the specs are Direct3D 9 positions: pixel centres at whole numbers. Add 0.5 for wgpu.

pub mod cars;
pub mod effects;
pub mod gpu;
pub mod ui2d;
pub mod world;

use fr3_api::draw::RaceDraw;
use fr3_api::ui2d::DrawList;

/// Gives any file of the game directory, unpacked, by its upper-case path with `/`.
pub type Files = std::sync::Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// The renderer: one per window.
pub struct OriginalRenderer {}

impl OriginalRenderer {
    /// `format` is the format of the targets that [`OriginalRenderer::draw`] gets.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, files: Files) -> Self {
        let _ = (device, queue, format, files);
        todo!("render-world")
    }

    /// Loads a track and the cars of a race: track name and, by grid index, car name and livery number (0x45e800).
    pub fn load_race(&mut self, track: &str, cars: &[(String, u8)]) -> Result<(), String> {
        let _ = (track, cars);
        todo!("render-world: 0x45e800")
    }

    /// Releases the race.
    pub fn unload_race(&mut self) {
        todo!("render-world")
    }

    /// Draws the race views at the `Scene` entries of the list, the menu models at its `Model` entries and all 2D
    /// primitives, in list order (0x51a750). `new_step` is false for a frame between two ticks: animations stand still.
    pub fn draw(
        &mut self,
        target: &wgpu::TextureView,
        size: [u32; 2],
        race: Option<&RaceDraw>,
        new_step: bool,
        list: &DrawList,
    ) {
        let _ = (target, size, race, new_step, list);
        todo!("render-world: 0x51a750")
    }
}
