//! Effects over the whole picture: speed streaks (0x51b630, 0x44dd80) and the blur while a car boosts (0x51b740, 0x45d550).

use fr3_base::r;

use super::particles::Projector;
use super::{Material, screen_draw};
use crate::pipeline::gpu::{Frame, Gpu, Module, Sampler, ScreenVertex, Shader, State, Target, TexId, Write};
use crate::pipeline::view::View;

/// The state of both: blended by the caller, no Z.
const OVER: State = State::SCREEN.write(Write::ALL);

/// Point sampled: the full-screen pass before it leaves the filter so, and the streaks set none of their own.
const POINT: Sampler = Sampler {
    clamp_u: true,
    clamp_v: true,
    linear: false,
    mips: false,
};

/// 42 wedges between the border of the view and a circle about its middle. `wedges` has fade and scroll of each.
pub fn streaks(frame: &mut Frame<'_>, view: &View, strength: f32, wedges: &[[f32; 2]], material: Material) {
    if strength < 0.01 {
        return;
    }
    let [x, y, w, h] = view.rect.map(|v| v as f32);
    let (left, top, right, bottom) = (x, y, x + w, y + h);
    let middle = [((r(left) + right) * 0.5).s(), ((r(top) + bottom) * 0.5).s()];
    let across = (r(w) * 0.083_333_336f32).s();
    let down = (r(h) * 0.111_111_11f32).s();
    let radius = (r(w) * 0.125).s();
    let mut corners = Vec::new();
    for (i, &[fade, scroll]) in wedges.iter().enumerate() {
        if fade <= 0.0 {
            continue;
        }
        // The places along the sides count from 0, not from the edge of the view.
        let along = |i: usize, step: f32| {
            let start = (r(i as f32) * step).s();
            (start, (r(start) + step).s())
        };
        let (a, b, strength) = match i {
            0..12 => {
                let (from, to) = along(i, across);
                ([from, top], [to, top], strength)
            }
            12..21 => {
                let (from, to) = along(i - 12, down);
                ([right, from], [right, to], strength)
            }
            21..33 => {
                let (from, to) = along(i - 21, across);
                let share = (((i - 21) as f32 - 6.0).abs()) / 6.0;
                let weaker = (r(strength) * share * share).s();
                ([from, bottom], [to, bottom], weaker)
            }
            _ => {
                let (from, to) = along(i - 33, down);
                ([left, from], [left, to], strength)
            }
        };
        let inner = |p: [f32; 2]| {
            let (dx, dy) = ((r(p[0]) - middle[0]).s(), (r(p[1]) - middle[1]).s());
            let scale = (1.0 / (r(dy) * dy + r(dx) * dx).sqrt()).s();
            [
                (r(dx) * scale * radius + middle[0]).s(),
                (r(dy) * scale * radius + middle[1]).s(),
            ]
        };
        let light = (r(fade) * strength).s();
        let grey = |full: f32, alpha: u32| {
            let c = (r(full) * light).to_i32() as u32 & 0xff;
            alpha << 24 | c << 16 | c << 8 | c
        };
        let (outer, inside) = (grey(255.0, 255), grey(63.0, 0));
        let sides = if i % 2 == 0 { [1.0, 0.0] } else { [0.0, 1.0] };
        let end = (r(scroll) + 1.0).s();
        // The two inner corners come in the wrong turn, so the wedge is folded.
        for (p, distance, colour, uv) in [
            (a, 1.0, outer, [scroll, sides[0]]),
            (b, 1.0, outer, [scroll, sides[1]]),
            (inner(a), 4.0, inside, [end, sides[0]]),
            (inner(b), 4.0, inside, [end, sides[1]]),
        ] {
            corners.push(ScreenVertex {
                position: [p[0], p[1], view.depth(distance), 1.0 / distance],
                colour,
                uv,
            });
        }
    }
    screen_draw(
        frame,
        &corners,
        OVER.add().write(Write::COLOR),
        Shader::TEXTURE,
        (material.0, POINT),
    );
}

/// One wedge of the blur: outer and inner corners, as parts of half the view.
type Wedge = [[f32; 2]; 4];

/// The blur, with the small copy of the last finished picture.
pub struct Blur {
    module: Module,
    copy: Target,
    /// The copy shows the frame before (0x58fcb4).
    valid: bool,
    wedges: [Wedge; 32],
}

/// 0x45d110: a wedge that ends on the right border.
fn wedge(number: usize) -> Wedge {
    let angle = (r(number as f32) * 0.032_258_064f32 * 0.760_854_5f32 + 0.012_271_847f32).s();
    // The angles stay below 45 degrees.
    let tan = r(angle).tan().s();
    let unit = (1.0 / (r(tan) * tan + 1.0).sqrt()).s();
    let dx = (r(tan) * unit * 0.031_25).s();
    let dy = ((-r(unit)).s() * r(0.031_25f32)).s();
    let cut = |v: fr3_base::Real| v.s().clamp(0.0, 1.0);
    let outer = [
        [cut(1.0 - r(dx)), cut(r(tan) - dy)],
        [cut(r(1.0f32) + dx), cut(r(tan) + dy)],
    ];
    let scale = if number % 2 == 1 { 0.1f32 } else { 0.2 };
    let inner = outer.map(|p| p.map(|v| (r(v) * scale).s()));
    [outer[0], outer[1], inner[0], inner[1]]
}

/// 0x45d010, 0x45d050: the 32 wedges, shuffled with the generator that starts at 1.
fn wedges() -> [Wedge; 32] {
    let mut table = std::array::from_fn(wedge);
    let mut seed = 1u32;
    for i in 0..32 {
        seed = seed.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
        table.swap(i, (seed >> 16 & 0x7fff) as usize % 32);
    }
    table
}

impl Blur {
    /// Creates the copy.
    pub fn new(gpu: &mut Gpu) -> Self {
        Self {
            module: gpu.module(include_str!("screen.wgsl")),
            copy: gpu.target("boost blur", [256, 256], false),
            valid: false,
            wedges: wedges(),
        }
    }

    /// 0x45da70: nobody boosts, so there is no copy for the next frame.
    pub fn forget(&mut self) {
        self.valid = false;
    }

    /// 0x45d550: draws the wedges in a view; `strength` of its car's flame, `time`: phase.
    pub fn draw(&self, frame: &mut Frame<'_>, view: &View, strength: f32, time: f32) {
        if !self.valid {
            return;
        }
        let [left, top, right, bottom] = Projector::new(view).rect;
        let half = [((r(right) - left) * 0.5).s(), ((r(bottom) - top) * 0.5).s()];
        let middle = [((r(right) + left) * 0.5).s(), ((r(bottom) + top) * 0.5).s()];
        let [window_w, window_h] = frame.size().map(|v| v as f32);
        let mut corners = Vec::new();
        for (i, wedge) in self.wedges.iter().enumerate() {
            let phase = (r((r(i as f32) * 0.031_25 + time).frac()) * strength).s();
            let y0 = r(wedge[0][1]);
            let alpha = ((1.0 - y0 * y0) * phase * 255.0).to_i32() as u32 & 0xff;
            if alpha < 32 {
                continue;
            }
            for mirror in [[1.0f32, 1.0], [1.0, -1.0], [-1.0, 1.0], [-1.0, -1.0]] {
                for (corner, p) in wedge.iter().enumerate() {
                    let [px, py]: [f32; 2] = std::array::from_fn(|k| (r(p[k]) * mirror[k] * half[k] + middle[k]).s());
                    let alpha = if corner < 2 { alpha } else { alpha >> 2 };
                    corners.push(ScreenVertex {
                        position: [px, py, 0.1, 0.1],
                        colour: alpha << 24 | 0x0086_8686,
                        uv: [(r(px) / window_w).s(), (r(py) / window_h).s()],
                    });
                }
            }
        }
        let shader = Shader {
            module: self.module,
            vs: "screen_vs",
            fs: "blur_fs",
        };
        let source = (frame.gpu.target_texture(self.copy), Sampler::CLAMP);
        screen_draw(frame, &corners, OVER.alpha(), shader, source);
    }

    /// 0x45d9f0: copies the finished picture, blur included and HUD not, for the next frame.
    pub fn capture(&mut self, frame: &mut Frame<'_>) {
        let main: TexId = frame.gpu.target_texture(Target::MAIN);
        frame.target(self.copy);
        let edge = 256.0 - 0.5;
        frame.screen_quad(
            [-0.5, -0.5, edge, edge],
            [0.0, 0.0, 1.0, 1.0],
            u32::MAX,
            OVER,
            (main, POINT),
        );
        frame.target(Target::MAIN);
        self.valid = true;
    }
}
