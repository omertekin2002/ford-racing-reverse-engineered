//! Effects of a race: particles, skid marks, sparks, snow, leaves, boost blur, speed streaks, markers, the drawn racing line
//! (`effects.md`, `modes-special.md` 1.6, 4.1).
//!
//! | file | what |
//! |---|---|
//! | [`particles`] | particles; the projection of squares that face the camera |
//! | [`air`] | snow, leaves, sparks |
//! | [`ground`] | skid marks, racing line |
//! | [`screen`] | speed streaks, boost blur |
//! | [`marker`] | markers over cars |

pub mod air;
pub mod ground;
pub mod marker;
pub mod particles;
pub mod screen;

use std::sync::Arc;

use super::gpu::{
    Constants, Cull, Draw, Frame, Geometry, Gpu, Sampler, ScreenVertex, Shader, State, TexId, WorldVertex, Write,
};
use super::math::M4;
use super::model::ModelSet;
use super::view::{View, ViewKind};
use super::world::World;
use super::{Files, Passes, Race};
use marker::Sizes;
use screen::Blur;

/// A texture and how it is sampled.
pub type Material = (TexId, Sampler);

/// LOD bias of stage 0, which stays as the ground left it.
const LOD_BIAS: f32 = -1.0;

/// The textures of a race (0x51a130).
#[derive(Default)]
struct Textures {
    /// By particle slot (0x519f20): TYRE_SMOKE, DUST, BOOST, GRASS, SPARK, SPRAY, EXHAUST, FIRE, STREAM.
    slots: [Option<Material>; 9],
    /// `TYRE_SKID`, `TYRE_DENT`.
    marks: [Option<Material>; 2],
    snow: Option<Material>,
    spark: Option<Material>,
    leaves: Option<Material>,
    streak: Option<Material>,
    line: Option<Material>,
    /// `CAR_DRAFT_ICON`, `CAR_PLAYER_ICON`.
    icons: [Option<Material>; 2],
}

impl Textures {
    fn new(world: &World, misc: &ModelSet) -> Self {
        let track = &world.scene().set;
        let dust = track.texture("SMOKEANDDUST");
        // The code asks for linear filters where the file might not.
        let linear = |m: Option<Material>| {
            m.map(|(id, sampler)| {
                (
                    id,
                    Sampler {
                        linear: true,
                        ..sampler
                    },
                )
            })
        };
        let of_track = |name| linear(track.texture(name).or(dust));
        let of_misc = |name| linear(misc.texture(name));
        Self {
            slots: [
                of_misc("TYRE").or(linear(dust)),
                linear(dust),
                of_misc("BOOST").or(linear(dust)),
                of_track("GRASS"),
                // no fallback, and no effect that is used has it
                linear(track.texture("SPARK")),
                of_track("SPRAY"),
                of_misc("EXHAUST").or(linear(dust)),
                of_track("FIRE"),
                of_track("STREAM"),
            ],
            marks: [of_track("TYRE_SKID"), of_track("TYRE_DENT")],
            snow: of_misc("SNOW_FLAKE"),
            spark: of_misc("SPARK"),
            leaves: of_misc("LEAFS"),
            streak: of_misc("SPEED_STREAK"),
            line: of_misc("RACELINE").map(|(id, sampler)| (id, Sampler { mips: false, ..sampler })),
            icons: [misc.texture("CAR_DRAFT_ICON"), misc.texture("CAR_PLAYER_ICON")],
        }
    }
}

/// The passes of this part.
pub struct Effects {
    textures: Textures,
    sizes: Option<Sizes>,
    blur: Blur,
}

/// Creates the part, see [`super::OriginalRenderer::new`].
pub fn passes(gpu: &mut Gpu, _files: &Files) -> Box<dyn Passes> {
    Box::new(Effects {
        textures: Textures::default(),
        sizes: None,
        blur: Blur::new(gpu),
    })
}

/// The shader and the stages of a draw with one texture; states, constants and geometry are for the caller.
fn textured(material: Material) -> Draw {
    Draw {
        shader: Shader::TEXTURE_WORLD,
        state: State::OPAQUE,
        constants: Constants::default(),
        textures: [material, (TexId::BLACK, Sampler::CLAMP), (TexId::BLACK, Sampler::CLAMP)],
        geometry: Geometry::Vertices {
            layout: super::gpu::Layout::World,
            offset: 0,
            count: 0,
        },
    }
}

/// Constants for vertices whose positions are relative to the eye.
fn relative_constants(view: &View) -> Constants {
    let mut c = view.constants(&M4::IDENTITY);
    // Fog is off for all effects.
    c.0[18][1] = 0.0;
    c.lod_bias(LOD_BIAS);
    c
}

/// Z test, but no Z write and no culling.
fn effect_state(state: State) -> State {
    state.z_write(false).cull(Cull::None).write(Write::ALL)
}

/// Quads relative to the eye, four corners each.
fn world_quads(frame: &mut Frame<'_>, view: &View, corners: &[WorldVertex], state: State, material: Material) {
    if corners.is_empty() {
        return;
    }
    let geometry = frame.quads(corners);
    frame.draw(&Draw {
        state: effect_state(state),
        constants: relative_constants(view),
        geometry,
        ..textured(material)
    });
}

/// Quads in pixels with a depth, four corners each.
fn screen_quads(frame: &mut Frame<'_>, corners: &[ScreenVertex], state: State, material: Material) {
    screen_draw(frame, corners, effect_state(state), Shader::TEXTURE, material);
}

/// Quads in pixels with these very states.
fn screen_draw(frame: &mut Frame<'_>, corners: &[ScreenVertex], state: State, shader: Shader, material: Material) {
    if corners.is_empty() {
        return;
    }
    let geometry = frame.quads(corners);
    let [w, h] = frame.size().map(|x| x as f32);
    let mut constants = Constants::default();
    constants.lod_bias(LOD_BIAS);
    constants.0[20] = [w, h, 0.0, 0.0];
    frame.draw(&Draw {
        shader,
        state,
        constants,
        geometry,
        ..textured(material)
    });
}

impl Passes for Effects {
    fn load_race(
        &mut self,
        _gpu: &mut Gpu,
        files: &Files,
        world: &World,
        misc: &Arc<ModelSet>,
        cars: &[(String, u8)],
    ) -> Result<(), String> {
        self.textures = Textures::new(world, misc);
        self.sizes = Some(Sizes::new(files, cars));
        Ok(())
    }

    fn unload_race(&mut self, _gpu: &mut Gpu) {
        self.textures = Textures::default();
        self.sizes = None;
    }

    fn ground_marks(&mut self, frame: &mut Frame<'_>, race: Race<'_>, view: &View, player: usize) {
        let strips = &race.draw.effects.strips;
        ground::skids(frame, view, race.world, strips, self.textures.marks);
        if view.kind == ViewKind::Main
            && let (Some(line), Some(material)) = (race.draw.racing_line.get(player), self.textures.line)
        {
            ground::racing_line(frame, view, line, material);
        }
    }

    fn particles(&mut self, frame: &mut Frame<'_>, race: Race<'_>, view: &View, _player: usize) {
        let effects = &race.draw.effects;
        particles::draw(frame, view, effects, &self.textures.slots);
        if let (Some(flakes), Some(material)) = (effects.snow.get(view.player), self.textures.snow) {
            air::snow(frame, view, flakes, material);
        }
        if let Some(material) = self.textures.leaves {
            for leaves in &effects.leaves {
                air::leaves(frame, view, leaves, material);
            }
        }
        if let Some(material) = self.textures.spark {
            air::sparks(frame, view, effects, material);
        }
    }

    fn markers(&mut self, frame: &mut Frame<'_>, race: Race<'_>, view: &View, _player: usize) {
        if let Some(sizes) = &mut self.sizes {
            marker::markers(frame, view, view.player as u8, race.draw, sizes, self.textures.icons);
        }
    }

    fn full_screen(&mut self, frame: &mut Frame<'_>, race: Race<'_>, view: &View, player: usize) {
        let views = &race.draw.views;
        let effects = &race.draw.effects;
        if let Some(material) = self.textures.streak {
            screen::streaks(frame, view, views[player].streaks, &effects.streaks, material);
        }
        // While the game is paused the copy stays as it is.
        if race.draw.paused {
            return;
        }
        if views[player].boost_blur > 0.0 {
            self.blur
                .draw(frame, view, views[player].boost_blur, effects.blur_phase);
        }
        if player + 1 == views.len() {
            if views.iter().any(|v| v.boost_blur > 0.0) {
                self.blur.capture(frame);
            } else {
                self.blur.forget();
            }
        }
    }
}
