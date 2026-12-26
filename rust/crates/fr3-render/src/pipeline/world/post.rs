//! Full-screen steps of a race frame: alpha clear, mask of the sun glint, specular bloom, depth of field.

use crate::pipeline::gpu::{
    Constants, Cull, Draw, Factor, Frame, Gpu, Module, Sampler, ScreenVertex, Shader, State, Target, TexId, Write,
};
use crate::pipeline::view::View;

/// COLORWRITEENABLE 8: every pass that follows starts with an empty alpha channel (0x51a6a0).
pub fn clear_alpha(frame: &mut Frame<'_>, view: &View) {
    let [x, y, w, h] = view.rect.map(|v| v as f32);
    frame.screen_quad(
        [x - 0.5, y - 0.5, x + w - 0.5, y + h - 0.5],
        [0.0; 4],
        0,
        State::SCREEN.write(Write::ALPHA),
        (TexId::BLACK, Sampler::CLAMP),
    );
}

/// 0x446ea0: the picture of the sun on the horizon goes into the alpha channel. `sun` is its world position, which the
/// original takes as a direction: made flat, then set 4000 m from the origin of the world.
pub fn glint_mask(frame: &mut Frame<'_>, view: &View, texture: (TexId, Sampler), sun: [f32; 3]) {
    let flat = [sun[0], 0.0, sun[2]];
    if crate::pipeline::math::length(sun).powi(2) <= 0.0001 || crate::pipeline::math::length(flat) == 0.0 {
        return;
    }
    let point = crate::pipeline::math::normalise(flat).map(|x| x * 4000.0);
    let p = view.to_view(point);
    if p[2] < 0.0001 {
        return;
    }
    let [x, y, ..] = view.project(p);
    let half = view.rect[2] as f32 * 0.5;
    frame.screen_quad(
        [x - half, y - half, x + half, y + half],
        [0.0, 0.0, 1.0, 1.0],
        u32::MAX,
        State::SCREEN.write(Write::ALPHA),
        texture,
    );
}

/// Specular bloom and depth of field.
pub struct Post {
    module: Module,
    bloom: [Target; 4],
    half: Target,
}

/// Four taps about each pixel: a quad over a whole target.
struct Taps {
    source: TexId,
    target: Target,
    /// Texture coordinates between the pixel and each tap.
    offset: [f32; 2],
    /// Factor of each tap.
    factor: f32,
    state: State,
    fs: &'static str,
}

impl Post {
    /// Creates the pictures.
    pub fn new(gpu: &mut Gpu) -> Self {
        Self {
            module: gpu.module(include_str!("post.wgsl")),
            bloom: [256, 128, 64, 32].map(|size| gpu.target("bloom", [size, size], false)),
            half: gpu.target("half", [1, 1], false),
        }
    }

    fn taps(&self, frame: &mut Frame<'_>, taps: &Taps) {
        frame.target(taps.target);
        let [w, h] = frame.size().map(|x| x as f32);
        let geometry = strip(frame, [w, h], u32::MAX);
        let mut c = Constants::default();
        c.0[20] = [w, h, 0.0, 0.0];
        c.0[0] = [taps.offset[0], taps.offset[1], taps.factor, 48.0 / 255.0];
        frame.draw(&Draw {
            shader: Shader {
                module: self.module,
                vs: "gather_vs",
                fs: taps.fs,
            },
            state: taps.state,
            constants: c,
            textures: [(taps.source, Sampler::CLAMP); 3],
            geometry,
        });
    }

    /// 0x44cdb0: the alpha of the picture, blurred over four sizes, is added in the colour of the sun (R, G, B).
    pub fn bloom(&self, frame: &mut Frame<'_>, colour: [f32; 4]) {
        let main = frame.gpu.target_texture(Target::MAIN);
        let [w, h] = frame.gpu.target_size(Target::MAIN).map(|x| x as f32);
        let write_all = State::SCREEN.write(Write::ALL);
        let texture = |frame: &Frame<'_>, i: usize| frame.gpu.target_texture(self.bloom[i]);
        let mut source = (main, [1.0 / w, 1.0 / h]);
        for i in 0..4 {
            self.taps(
                frame,
                &Taps {
                    source: source.0,
                    target: self.bloom[i],
                    offset: source.1,
                    factor: 64.0 / 255.0,
                    state: write_all,
                    fs: if i == 0 { "gather_alpha_fs" } else { "gather_fs" },
                },
            );
            let size = 1.0 / frame.size()[0] as f32;
            source = (texture(frame, i), [size, size]);
        }
        for i in [3, 2, 1] {
            let size = 0.5 / frame.gpu.target_size(self.bloom[i])[0] as f32;
            self.taps(
                frame,
                &Taps {
                    source: texture(frame, i),
                    target: self.bloom[i - 1],
                    offset: [size, size],
                    factor: 56.0 / 255.0,
                    state: write_all.blend(Factor::One, Factor::SrcAlpha),
                    fs: "gather_fs",
                },
            );
        }
        let source = texture(frame, 0);
        frame.target(Target::MAIN);
        let [r, g, b, _] = colour.map(|x| (x * 255.0).round() as u32);
        let geometry = strip(frame, [w, h], 0xff00_0000 | r << 16 | g << 8 | b);
        let mut c = Constants::default();
        c.0[20] = [w, h, 0.0, 0.0];
        frame.draw(&Draw {
            shader: Shader::TEXTURE,
            state: State::SCREEN.add(),
            constants: c,
            textures: [(source, Sampler::CLAMP); 3],
            geometry,
        });
    }

    /// 0x44bfe0: everything farther than 30 m is taken from a copy of half the size.
    pub fn depth_of_field(&mut self, frame: &mut Frame<'_>, view: &View) {
        let [w, h] = frame.gpu.target_size(Target::MAIN);
        frame.gpu.resize(self.half, [(w / 2).max(1), (h / 2).max(1)]);
        let main = frame.gpu.target_texture(Target::MAIN);
        frame.target(self.half);
        let [hw, hh] = frame.size().map(|x| x as f32);
        frame.screen_quad(
            [-0.5, -0.5, hw - 0.5, hh - 0.5],
            [0.0, 0.0, 1.0, 1.0],
            u32::MAX,
            State::SCREEN.write(Write::ALL),
            (main, Sampler::CLAMP),
        );
        frame.target(Target::MAIN);
        let [w, h] = [w as f32, h as f32];
        // Drawn twice in the original, which changes nothing.
        let geometry = full_quad(frame, [w, h], view.depth(30.0), 1.0 / 30.0);
        let mut c = Constants::default();
        c.0[20] = [w, h, 0.0, 0.0];
        let source = (frame.gpu.target_texture(self.half), Sampler::CLAMP);
        frame.draw(&Draw {
            shader: Shader {
                module: Module::COMMON,
                vs: "screen_vs",
                fs: "texture_fs",
            },
            state: State::OPAQUE.cull(Cull::None),
            constants: c,
            textures: [source; 3],
            geometry,
        });
    }
}

/// 0x44d740: a strip of two triangles over the whole target, all of it at a distance of 10.
fn strip(frame: &mut Frame<'_>, [w, h]: [f32; 2], colour: u32) -> crate::pipeline::gpu::Geometry {
    let corner = |u: f32, v: f32| ScreenVertex {
        position: [u * w - 0.5, v * h - 0.5, 0.0, 0.1],
        colour,
        uv: [u, v],
    };
    let corners = [corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0)];
    frame.indexed(&corners, &[0, 1, 2, 2, 1, 3])
}

fn full_quad(frame: &mut Frame<'_>, [w, h]: [f32; 2], z: f32, rhw: f32) -> crate::pipeline::gpu::Geometry {
    let corner = |u: f32, v: f32| ScreenVertex {
        position: [u * w - 0.5, v * h - 0.5, z, rhw],
        colour: u32::MAX,
        uv: [u, v],
    };
    frame.quads(&[corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)])
}
