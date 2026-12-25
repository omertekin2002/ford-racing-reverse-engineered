//! Snow (0x470980), leaves (0x46d600, 0x46d6b0, 0x470fd0) and sparks (0x471850).

use fr3_api::draw::{EffectsDraw, FlakeDraw, LeavesDraw, SparkDraw};
use fr3_base::num::sin_cos;
use fr3_base::{Vec3, r};

use super::particles::Projector;
use super::{Material, screen_quads, world_quads};
use crate::pipeline::gpu::{Factor, Frame, State, WorldVertex};
use crate::pipeline::view::View;

/// Half the width of a flake, and the radius of a leaf, m.
const SMALL: f32 = 0.12;

/// The snow of the player of a view.
pub fn snow(frame: &mut Frame<'_>, view: &View, flakes: &[FlakeDraw], material: Material) {
    let projector = Projector::new(view);
    let mut corners = Vec::new();
    for flake in flakes {
        if let Some(square) = projector.square(projector.to_view(flake.position), SMALL) {
            let alpha = (r(flake.alpha) * 255.0).to_i32() as u8;
            let colour = u32::from(alpha) << 24 | 0x00ff_ffff;
            corners.extend(square.corners(colour, colour));
        }
    }
    screen_quads(frame, &corners, State::OPAQUE.alpha(), material);
}

/// The leaves that turn with one clock.
pub fn leaves(frame: &mut Frame<'_>, view: &View, leaves: &LeavesDraw, material: Material) {
    let eye = Vec3::new(view.camera.0[3][0], view.camera.0[3][1], view.camera.0[3][2]);
    let opacity = match leaves.centre {
        None => 1.0,
        Some(centre) => {
            let away = eye.distance_xz(centre).s();
            if away > 120.0 {
                return;
            }
            if away > 90.0 {
                ((120.0 - r(away)) * 0.033_333_335f32).s()
            } else {
                1.0
            }
        }
    };
    // Sixteen poses for all leaves.
    let poses: [[Vec3; 4]; 16] = std::array::from_fn(|i| pose(i, leaves.time));
    let strength = (r(opacity) * 255.0).s();
    let mut corners = Vec::new();
    for leaf in &leaves.leaves {
        let at = leaf.position.minus(eye);
        let alpha = (r(strength) * leaf.alpha).to_i32() as u8;
        let colour = u32::from(alpha) << 24 | 0x00cd_cdcd;
        // One of the four leaves of the picture.
        let u = if leaf.index & 2 == 0 { 0.5 } else { 0.0 };
        let v = if leaf.index & 1 == 0 { 0.5 } else { 0.0 };
        let pose = &poses[usize::from(leaf.index & 15)];
        for (corner, [du, dv]) in pose.iter().zip([[0.0, 0.0], [0.5, 0.0], [0.5, 0.5], [0.0, 0.5]]) {
            let p = at.plus(*corner);
            corners.push(WorldVertex {
                position: [p.x, p.y, p.z],
                colour,
                uv: [u + du, v + dv],
            });
        }
    }
    world_quads(frame, view, &corners, State::OPAQUE.alpha(), material);
}

/// Corners of a leaf about its place: a flat square that turns, two of its corners up and two down.
fn pose(number: usize, time: f32) -> [Vec3; 4] {
    use std::f32::consts::{FRAC_PI_2, PI};
    const TURNS: [f32; 4] = [0.0, FRAC_PI_2, PI, 4.712_389];
    let angle = (r(number as f32) * 0.5 + r(time) * 2.0).s();
    let points = TURNS.map(|turn| {
        let (sin, cos) = sin_cos((r(angle) + turn).s());
        Vec3::new((r(sin) * SMALL).s(), 0.0, (r(cos) * SMALL).s())
    });
    let up = points[3].x;
    let [a, b, c, d] = points;
    [
        Vec3 { y: up, ..a },
        Vec3 { y: up, ..b },
        Vec3 { y: -up, ..c },
        Vec3 { y: -up, ..d },
    ]
}

/// The sparks.
pub fn sparks(frame: &mut Frame<'_>, view: &View, effects: &EffectsDraw, material: Material) {
    let eye = Vec3::new(view.camera.0[3][0], view.camera.0[3][1], view.camera.0[3][2]);
    let corners: Vec<_> = effects.sparks.iter().flat_map(|s| spark(s, eye)).collect();
    let state = State::OPAQUE.blend(Factor::SrcAlpha, Factor::One);
    world_quads(frame, view, &corners, state, material);
}

/// A streak along the tail of a spark that faces the camera.
fn spark(s: &SparkDraw, eye: Vec3) -> [WorldVertex; 4] {
    let gone = (r(s.age) * 0.6f32).s().min(1.0);
    let mut alpha = 128i32.wrapping_sub((r(gone) * 128.0).to_i32());
    if s.index & 0x20 == 0 {
        // The byte wraps: these flicker.
        alpha *= 4;
    }
    let shade = (r(s.brightness) * 255.0).to_i32() as u8;
    let colour = u32::from_le_bytes([shade, shade, 0xff, alpha as u8]);
    let at = s.position.minus(eye);
    let side = s.tail.unit().cross(at.unit());
    let (width, length) = if s.index & 0x10 == 0 {
        (0.3, r(0.3f32))
    } else {
        (0.25, r((r(1.8f32) - s.brightness).s()))
    };
    let length = (length * 0.8f32).s();
    let (across, along) = (side.times(width), s.tail.times(length));
    let (a, b) = (at.plus(across), at.minus(across));
    [
        (a, [0.0, 0.0]),
        (a.plus(along), [1.0, 0.0]),
        (b.plus(along), [1.0, 1.0]),
        (b, [0.0, 1.0]),
    ]
    .map(|(p, uv)| WorldVertex {
        position: [p.x, p.y, p.z],
        colour,
        uv,
    })
}
