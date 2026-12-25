//! What lies on the road: skid marks (0x46f400) and the drawn racing line (0x468b20).

use fr3_api::draw::{EffectVertex, StripDraw};
use fr3_base::{Mat, Vec3, r};

use super::particles::Projector;
use super::{Material, relative_constants, textured};
use crate::pipeline::gpu::{Cull, Draw, Frame, Sampler, State, WorldVertex, Write};
use crate::pipeline::view::View;
use crate::pipeline::world::World;

/// Marks fade from this distance on and end after another 25 m.
const FADE: f32 = 50.0;

fn corner(v: &EffectVertex, eye: Vec3, colour: u32) -> WorldVertex {
    let p = v.position.minus(eye);
    WorldVertex {
        position: [p.x, p.y, p.z],
        colour,
        uv: v.uv,
    }
}

/// 0x445640: the alpha of a vertex falls with its distance.
fn faded(v: &EffectVertex, eye: Vec3) -> u32 {
    let away = v.position.minus(eye).length();
    let gone = ((away - FADE) / 25.0).s().clamp(0.0, 1.0);
    let alpha = r((1.0 - r(gone)).s()) * f32::from((v.colour >> 24) as u8);
    (alpha.to_i32() as u32) << 24 | v.colour & 0x00ff_ffff
}

/// Skid marks and dents whose cell of the track is visible, in a main view or a reflection.
pub fn skids(
    frame: &mut Frame<'_>,
    view: &View,
    world: &World,
    strips: &[StripDraw],
    materials: [Option<Material>; 2],
) {
    if strips.is_empty() {
        return;
    }
    let projector = Projector::new(view);
    // Each strip is put before the ones of its kind that were found earlier.
    let mut found: [Vec<&StripDraw>; 2] = [Vec::new(), Vec::new()];
    for cell in world.grid().with_marks(view) {
        for strip in strips.iter().filter(|s| s.cell == cell.map(|i| i as i32)) {
            if strip.vertices.len() > 3
                && in_view(&projector, view, strip)
                && let Some(kind) = found.get_mut(usize::from(strip.kind).wrapping_sub(1))
            {
                kind.push(strip);
            }
        }
    }
    let [x, y, z] = view.eye();
    let eye = Vec3::new(x, y, z);
    // The original sets the texture without its sampler states: those of the draw before stay.
    let sampler = frame.last_sampler().unwrap_or(Sampler::WRAP);
    let state = State {
        strip: true,
        ..State::OPAQUE
            .z_write(false)
            .cull(Cull::None)
            .alpha()
            .write(Write::COLOR)
    };
    for (strips, material) in found.iter().zip(materials) {
        let Some(material) = material else { continue };
        for strip in strips.iter().rev() {
            let corners: Vec<_> = (strip.vertices.iter()).map(|v| corner(v, eye, faded(v, eye))).collect();
            let mut constants = relative_constants(view);
            constants.alpha_test(1);
            let geometry = frame.vertices(&corners);
            frame.draw(&Draw {
                state,
                constants,
                geometry,
                ..textured((material.0, sampler))
            });
        }
    }
}

/// 0x46f600: whether the box of a strip touches the picture. In the numbers of the original, whose places are a tenth of a millimetre off so far from
/// the middle of the world: marks are flat and often end just at the border.
fn in_view(projector: &Projector, view: &View, strip: &StripDraw) -> bool {
    let camera = &projector.camera;
    let back = camera.pos.negated();
    let to_view = Mat {
        pos: Vec3 {
            x: camera.right.dot(back).s(),
            y: camera.up.dot(back).s(),
            z: camera.forward.dot(back).s(),
        },
        ..camera.transposed()
    };
    let [side_cos, side_sin, top_cos, top_sin] = view.planes().map(r);
    let [low, high] = strip.bounds;
    let mut outside = 0x3fu32;
    for x in [low.x, high.x] {
        for y in [low.y, high.y] {
            for z in [low.z, high.z] {
                let p = to_view.point(Vec3 { x, y, z });
                let (x, y, z) = (r(p.x), r(p.y), r(p.z));
                let mut code = u32::from(x * side_cos + z * side_sin < 0.0);
                code |= u32::from(z * side_sin - x * side_cos < 0.0) << 2;
                code |= u32::from(z * top_sin - y * top_cos < 0.0) << 1;
                code |= u32::from(z * top_sin + y * top_cos < 0.0) << 3;
                code |= u32::from(z < view.range[0]) << 5;
                outside &= code;
            }
        }
    }
    outside == 0
}

/// The line of RACELINE in a main view.
pub fn racing_line(frame: &mut Frame<'_>, view: &View, line: &[[EffectVertex; 2]], material: Material) {
    if line.len() < 2 {
        return;
    }
    let [x, y, z] = view.eye();
    let eye = Vec3::new(x, y, z);
    let corners: Vec<_> = line.iter().flatten().map(|v| corner(v, eye, v.colour)).collect();
    let geometry = frame.vertices(&corners);
    frame.draw(&Draw {
        state: State {
            strip: true,
            ..State::OPAQUE.z_write(false).cull(Cull::None).add().write(Write::COLOR)
        },
        constants: relative_constants(view),
        geometry,
        ..textured(material)
    });
}
