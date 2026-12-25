//! The 2D primitive list: pictures, fills, text, lines, clips, films and the plugin's rule for wide screens (`addons-plugin.md` 2.2, `ui-engine.md` 6, `hud.md` 1).
//!
//! | file | what |
//! |---|---|
//! | [`shape`] | cutting polygons to the clip, the squeeze on wide screens |
//! | [`text`] | fonts |
//! | [`pictures`] | textures |
//! | [`tags`] | names over the cars of a network race |
//!
//! Everything is drawn without Z, linear and clamped from the top level of the texture, colour and alpha = texture * tint.

pub mod pictures;
pub mod shape;
pub mod tags;
pub mod text;

use std::sync::Arc;

use fr3_api::ui2d::{Argb, Blend, Corner, Layer, Picture, Prim, Rect};
use fr3_base::{Vec3, r};

use super::effects::marker::Sizes;
use super::gpu::{Constants, Cull, Draw, Frame, Gpu, Sampler, ScreenVertex, Shader, State, TexId, Write};
use super::model::ModelSet;
use super::view::View;
use super::world::World;
use super::{Files, Passes, Race};
use pictures::Pictures;
use shape::Window;
use text::{Font, Style};

/// Only plain text of a race at 640x480 is not filtered (0x41f961).
const POINT: Sampler = Sampler {
    linear: false,
    ..Sampler::WRAP
};

/// 1 / w that all 2D vertices have.
const RHW: f32 = 0.1;

/// The passes of this part.
#[derive(Default)]
pub struct Ui2d {
    pictures: Pictures,
    fonts: Option<Vec<Font>>,
    /// 0x73a470; `None`: the window.
    clip: Option<Rect>,
    /// Of the cars of the race.
    sizes: Option<Sizes>,
}

/// Creates the part, see [`super::OriginalRenderer::new`].
pub fn passes(_gpu: &mut Gpu, _files: &Files) -> Box<dyn Passes> {
    Box::new(Ui2d::default())
}

/// How polygons are filled.
#[derive(Clone, Copy)]
struct Fill {
    texture: Option<(TexId, Sampler)>,
    state: State,
}

/// Colours of a polygon that is not cut into triangles yet.
type Polygon = (Vec<Corner>, Argb);

/// The state of everything but pictures, which alone show their back: a line that turns sharply loses a triangle (CULLMODE is left at 3 by 0x420d90).
fn blended(on: bool) -> State {
    let state = State::SCREEN.write(Write::ALL).cull(Cull::CounterClockwise);
    if on { state.alpha() } else { state }
}

impl Ui2d {
    fn clip(&self, window: &Window) -> Rect {
        self.clip.unwrap_or(Rect {
            x0: 0.0,
            y0: 0.0,
            x1: window.size[0],
            y1: window.size[1],
        })
    }

    /// Cuts polygons to the clip, moves them by the rule of the layer and draws them with one call.
    fn polygons(&self, frame: &mut Frame<'_>, layer: Layer, clipped: bool, polygons: &[Polygon], fill: Fill) {
        let window = Window::new(frame.size());
        let clip = self.clip(&window);
        let mut done = Vec::new();
        for (corners, colour) in polygons {
            let mut corners = if clipped {
                shape::cut(corners, clip)
            } else {
                corners.clone()
            };
            window.fit(layer, &mut corners);
            done.push((corners, *colour));
        }
        draw(frame, &done, fill);
    }

    fn text(&mut self, frame: &mut Frame<'_>, files: &Files, layer: Layer, prim: &Prim) {
        let Prim::Text {
            text,
            x,
            y,
            font,
            style,
            colour,
            scale,
            about,
        } = prim
        else {
            return;
        };
        let size = frame.size();
        let Some(font) = self.font(frame.gpu, files, *font) else {
            return;
        };
        let written = Style {
            colour: *colour,
            style: *style,
            scale: *scale,
            about: *about,
        };
        let polygons: Vec<Polygon> = (font.quads(text, [*x, *y], &written, size).into_iter())
            .map(|(corners, colour)| (corners.to_vec(), colour))
            .collect();
        let plain = layer == Layer::Hud && *scale == 1.0 && size == [640, 480];
        let fill = Fill {
            texture: Some((font.texture, if plain { POINT } else { Sampler::WRAP })),
            state: blended(true),
        };
        self.polygons(frame, layer, true, &polygons, fill);
    }

    /// A font by its slot; all are loaded with the first text.
    fn font(&mut self, gpu: &mut Gpu, files: &Files, slot: u8) -> Option<&Font> {
        let fonts = self.fonts.get_or_insert_with(|| Font::load_all(gpu, files));
        fonts.get(usize::from(slot))
    }

    /// 0x41a300: a strip with the texture across it. It is not cut to the clip, and the plugin squeezes it in the HUD only (P:cab0).
    fn strip(&self, frame: &mut Frame<'_>, layer: Layer, points: &[[f32; 2]], width: f32, colour: Argb, id: TexId) {
        let window = Window::new(frame.size());
        let squeeze = layer == Layer::Hud && window.squeeze != 1.0;
        let points: Vec<_> = (points.iter())
            .map(|p| if squeeze { [window.squeezed(p[0]), p[1]] } else { *p })
            .collect();
        let width = if squeeze { width * window.squeeze } else { width };
        let half = (r(width) * 0.5).s();
        let between = |a: [f32; 2], b: [f32; 2]| Vec3::new((r(b[0]) - a[0]).s(), (r(b[1]) - a[1]).s(), 0.0);
        let mut sides = Vec::new();
        for (i, &[x, y]) in points.iter().enumerate() {
            let before = i.checked_sub(1).map(|j| between(points[j], [x, y]));
            let after = points.get(i + 1).map(|&next| between([x, y], next));
            let along = match (before, after) {
                (Some(a), Some(b)) => a.unit().plus(b.unit()),
                (Some(d), None) | (None, Some(d)) => d,
                (None, None) => return,
            };
            let d = along.unit();
            let side = |half: f32, u: f32| Corner {
                x: (r(d.y) * half + x).s(),
                y: (r(-d.x) * half + y).s(),
                u,
                v: 0.0,
            };
            sides.push([side(-half, 0.0), side(half, 1.0)]);
        }
        let polygons: Vec<Polygon> = (sides.windows(2))
            .flat_map(|w| {
                let ([a0, a1], [b0, b1]) = (w[0], w[1]);
                [vec![a0, a1, b0], vec![b0, a1, b1]]
            })
            .map(|triangle| (triangle, colour))
            .collect();
        let fill = Fill {
            texture: Some((id, Sampler::CLAMP)),
            state: blended(true),
        };
        draw(frame, &polygons, fill);
    }

    /// 0x419700: plain lines. The plugin moves their ends and keeps their thickness.
    fn lines(&self, frame: &mut Frame<'_>, layer: Layer, points: &[[f32; 2]], width: f32, colour: Argb) {
        let window = Window::new(frame.size());
        let half = (r(width) * 0.5).s();
        let ends = |p: [f32; 2]| match layer {
            Layer::Raw => p,
            Layer::Menu | Layer::Hud => [window.squeezed(p[0]), p[1]],
        };
        let clip = self.clip(&window);
        let mut polygons = Vec::new();
        for pair in points.windows(2) {
            let (a, b) = (ends(pair[0]), ends(pair[1]));
            let across = Vec3::new((r(b[1]) - a[1]).s(), (r(a[0]) - b[0]).s(), 0.0).unit();
            let (dx, dy) = ((r(across.x) * half).s(), (r(across.y) * half).s());
            let corner = |p: [f32; 2], side: f32| Corner {
                x: (r(p[0]) + r(dx) * side).s(),
                y: (r(p[1]) + r(dy) * side).s(),
                ..Corner::default()
            };
            let quad = [corner(a, -1.0), corner(a, 1.0), corner(b, 1.0), corner(b, -1.0)];
            polygons.push((shape::cut(&quad, clip), colour));
        }
        let fill = Fill {
            texture: None,
            state: blended(colour >> 24 != 0xff),
        };
        draw(frame, &polygons, fill);
    }
}

/// One draw call with polygons that are where they belong.
fn draw(frame: &mut Frame<'_>, polygons: &[Polygon], fill: Fill) {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for (corners, colour) in polygons {
        let first = vertices.len() as u32;
        vertices.extend(corners.iter().map(|c| ScreenVertex {
            position: [c.x, c.y, 0.0, RHW],
            colour: *colour,
            uv: [c.u, c.v],
        }));
        for i in 2..corners.len() as u32 {
            indices.extend([first, first + i - 1, first + i]);
        }
    }
    if indices.is_empty() {
        return;
    }
    let geometry = frame.indexed(&vertices, &indices);
    let [w, h] = frame.size().map(|x| x as f32);
    let mut constants = Constants::default();
    constants.0[20] = [w, h, 0.0, 0.0];
    frame.draw(&Draw {
        shader: Shader {
            fs: if fill.texture.is_some() {
                "texture_fs"
            } else {
                "colour_fs"
            },
            ..Shader::TEXTURE
        },
        state: fill.state,
        constants,
        textures: [
            fill.texture.unwrap_or((TexId::WHITE, Sampler::CLAMP)),
            (TexId::BLACK, Sampler::CLAMP),
            (TexId::BLACK, Sampler::CLAMP),
        ],
        geometry,
    });
}

impl Passes for Ui2d {
    fn load_race(
        &mut self,
        _gpu: &mut Gpu,
        files: &Files,
        _world: &World,
        misc: &Arc<ModelSet>,
        cars: &[(String, u8)],
    ) -> Result<(), String> {
        self.pictures.keep_set("3DDATA/MISC", misc);
        self.sizes = Some(Sizes::new(files, cars));
        Ok(())
    }

    fn unload_race(&mut self, _gpu: &mut Gpu) {
        self.sizes = None;
    }

    fn markers(&mut self, frame: &mut Frame<'_>, race: Race<'_>, view: &View, _player: usize) {
        self.name_tags(frame, race.draw, view);
    }

    fn begin_list(&mut self) {
        self.clip = None;
        self.pictures.next_list();
    }

    fn movie(&mut self, gpu: &mut Gpu, picture: Option<([u32; 2], &[u8])>) {
        self.pictures.set_movie(gpu, picture);
    }

    fn primitive(&mut self, frame: &mut Frame<'_>, files: &Files, layer: Layer, prim: &Prim) -> bool {
        match prim {
            Prim::Picture {
                picture,
                corners,
                colour,
                blend,
            } => {
                self.pictures.trim(frame.gpu);
                let Some(shown) = self.pictures.get(frame.gpu, files, picture) else {
                    return true;
                };
                let corners = corners.map(|c| Corner {
                    u: (r(c.u) * shown.part[0]).s(),
                    v: (r(if shown.flipped { 1.0 - c.v } else { c.v }) * shown.part[1]).s(),
                    ..c
                });
                // Films (0x4274a0) and those of model sets, the dots of the map (0x4185d0), are drawn by functions that do not cut.
                let clipped = matches!(picture, Picture::Pcg(..));
                let state = match blend {
                    Blend::Alpha => blended(shown.alpha || colour >> 24 != 0xff),
                    Blend::Add => blended(false).add(),
                    Blend::Opaque => blended(false),
                };
                let fill = Fill {
                    texture: Some((shown.texture, Sampler::CLAMP)),
                    state: if clipped { state.cull(Cull::None) } else { state },
                };
                self.polygons(frame, layer, clipped, &[(corners.to_vec(), *colour)], fill);
            }
            Prim::Fill { rect, colour } => {
                let corner = |x, y| Corner {
                    x,
                    y,
                    ..Corner::default()
                };
                let corners = vec![
                    corner(rect.x0, rect.y0),
                    corner(rect.x1, rect.y0),
                    corner(rect.x1, rect.y1),
                    corner(rect.x0, rect.y1),
                ];
                let fill = Fill {
                    texture: None,
                    state: blended(colour >> 24 != 0xff),
                };
                self.polygons(frame, layer, false, &[(corners, *colour)], fill);
            }
            Prim::Text { .. } => self.text(frame, files, layer, prim),
            Prim::Line {
                points,
                width,
                colour,
                picture: Some(picture),
            } => {
                if let Some(shown) = self.pictures.get(frame.gpu, files, picture) {
                    self.strip(frame, layer, points, *width, *colour, shown.texture);
                }
            }
            Prim::Line {
                points,
                width,
                colour,
                picture: None,
            } => self.lines(frame, layer, points, *width, *colour),
            Prim::Clip(clip) => self.clip = *clip,
            Prim::Model(_) | Prim::Scene(_) => return false,
        }
        true
    }
}
