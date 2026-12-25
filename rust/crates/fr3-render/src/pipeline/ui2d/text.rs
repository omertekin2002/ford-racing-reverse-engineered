//! Text (0x41f140) with the bitmap fonts of `FONTS`, whose glyphs lie in one texture for each font (0x41e7f0).

use std::collections::HashMap;

use fr3_api::ui2d::{Argb, Corner};
use fr3_base::{Real, r};
use fr3_formats::fonts::{ParsedFont, parse_fonts};

use crate::pipeline::Files;
use crate::pipeline::gpu::{Gpu, Pixels, TexId};

/// Shown for a character that the font does not have (0x40e27f).
const MISSING: u16 = 0x25a1;

/// A character of a font (0x2c bytes).
#[derive(Clone, Copy)]
struct Glyph {
    size: [u8; 2],
    left: i32,
    body: i32,
    advance: i32,
    /// u0, v0, u1, v1.
    uv: [f32; 4],
}

/// A font with its texture.
pub struct Font {
    /// The glyphs: white, with their shape as alpha.
    pub texture: TexId,
    /// Height that was asked for when the font was made (+0x20), a little less than that of a line.
    height: i32,
    line: i32,
    glyphs: HashMap<u16, Glyph>,
    kerning: HashMap<(u16, u16), i32>,
}

/// How a text is written.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// Colour.
    pub colour: Argb,
    /// 1 with a shadow, 2 raised, others plain.
    pub style: u8,
    /// Factor about a point.
    pub scale: f32,
    /// That point.
    pub about: [f32; 2],
}

/// Side lengths of the texture for a font (0x41ea40): powers of two, wide rather than high.
fn texture_size([cell_w, cell_h]: [u32; 2], count: u32) -> [u32; 2] {
    let (mut w, mut h) = (16, 16);
    while (h / cell_h) * (w / cell_w) < count {
        if h < w {
            h *= 2;
        } else {
            w *= 2;
        }
    }
    [w, h]
}

/// 0x418c60: a layout width in pixels.
fn across(v: i32, window: [u32; 2]) -> Real {
    match window[0] {
        640 => Real::int(v),
        w => Real::int(w as i32) * (1.0f32 / 640.0) * v as f32,
    }
}

/// 0x418cb0: a layout height in pixels.
fn down(v: i32, window: [u32; 2]) -> Real {
    match window[1] {
        480 => Real::int(v),
        h => Real::int(h as i32) * (1.0f32 / 480.0) * v as f32,
    }
}

impl Font {
    /// The fonts of `FONTS/FONTBASE.DAT`, by slot.
    pub fn load_all(gpu: &mut Gpu, files: &Files) -> Vec<Self> {
        let (Some(base), Some(data)) = (files("FONTS/FONTBASE.DAT"), files("FONTS/FONTDATA.DAT")) else {
            return Vec::new();
        };
        let fonts = parse_fonts(&base, &data).unwrap_or_default();
        fonts.iter().map(|f| Self::new(gpu, f)).collect()
    }

    fn new(gpu: &mut Gpu, font: &ParsedFont<'_>) -> Self {
        let cell = [font.descriptor.cell_width.max(1), font.descriptor.cell_height.max(1)];
        let [w, h] = texture_size(cell, font.glyphs.len() as u32);
        // The game means to fill it with transparent white, but 0x418470 does nothing outside a scene: a filtered glyph has dark edges.
        let mut pixels = vec![0; (w * h * 4) as usize];
        let mut glyphs = HashMap::new();
        let (mut x, mut y) = (0, 0);
        // Half a texel to the left, and as much up, measured in the width of the texture.
        let half = 1.0 / (2.0 * w as f32);
        for g in &font.glyphs {
            let rows = g.coverage.chunks_exact(g.width.max(1) as usize);
            for (row, line) in rows.enumerate() {
                for (column, alpha) in line.iter().enumerate() {
                    let at = ((y + row as u32) * w + x + column as u32) as usize * 4;
                    if let Some(pixel) = pixels.get_mut(at..at + 4) {
                        pixel.copy_from_slice(&[255, 255, 255, *alpha]);
                    }
                }
            }
            let (u, v) = (x as f32 / w as f32 - half, y as f32 / h as f32 - half);
            let glyph = Glyph {
                size: [g.width as u8, g.height as u8],
                left: g.left_bearing,
                body: g.body_width,
                advance: g.left_bearing + g.body_width + g.right_bearing,
                uv: [
                    u,
                    v,
                    (g.width as f32 + 1.0) / w as f32 + u,
                    g.height as f32 / h as f32 + v,
                ],
            };
            // The one that was read last is found first.
            glyphs.insert(g.code_point as u16, glyph);
            x += cell[0];
            if x + cell[0] > w {
                (x, y) = (0, y + cell[1]);
            }
        }
        let kerning = font.kerning.iter().rev();
        Self {
            texture: gpu.texture("font", [w, h], &Pixels::Rgba(vec![pixels])),
            height: font.descriptor.requested_height as i32,
            line: font.descriptor.cell_height as i32,
            glyphs,
            kerning: kerning.map(|k| ((k.left, k.right), k.adjustment)).collect(),
        }
    }

    /// 0x40e250.
    fn glyph(&self, c: u16) -> Option<&Glyph> {
        let c = if matches!(c, 0x7c | 0x7e) { 0x20 } else { c };
        self.glyphs.get(&c).or_else(|| self.glyphs.get(&MISSING))
    }

    /// 0x40e5e0: width of a text in pixels, without the free space behind the last character.
    pub fn width(&self, text: &str, window: [u32; 2]) -> f32 {
        let characters: Vec<u16> = text.encode_utf16().collect();
        let mut width = 0.0f32;
        let mut rest = 0;
        for (i, &c) in characters.iter().enumerate() {
            let Some(g) = self.glyph(c).filter(|_| !matches!(c, 9 | 10)) else {
                break;
            };
            width = (across(g.advance + self.kerning(&characters[i..]), window) + width).s();
            rest = i32::from(g.size[0]) - g.body;
        }
        (across(rest, window) + width).s()
    }

    /// 0x420ca0: height of a line in pixels.
    pub fn line_height(&self, window: [u32; 2]) -> f32 {
        down(self.line, window).s()
    }

    /// Of the first of these characters with the one behind it.
    fn kerning(&self, characters: &[u16]) -> i32 {
        let next = characters.get(1).copied().unwrap_or(0);
        self.kerning.get(&(characters[0], next)).copied().unwrap_or(0)
    }

    /// The quads of a text up to a line feed or tab, from the top left corner on, with their colours.
    pub fn quads(&self, text: &str, at: [f32; 2], style: &Style, window: [u32; 2]) -> Vec<([Corner; 4], Argb)> {
        let across = |v| across(v, window);
        let down = |v| down(v, window);
        let place = |p: f32, axis: usize| {
            let about = style.about[axis];
            let moved = ((r(-about) * style.scale).s(), about);
            let shift = (r(moved.0) + moved.1).s();
            (r(p) * style.scale + shift).s()
        };
        let layers = self.layers(style);
        let characters: Vec<u16> = text.encode_utf16().collect();
        let mut out = Vec::new();
        let mut pen = 0.0f32;
        for (i, &c) in characters.iter().enumerate() {
            if matches!(c, 9 | 10) {
                break;
            }
            let Some(g) = self.glyph(c) else { break };
            let x0 = ((across(g.left) + pen).s() + r(at[0])).s();
            let y0 = at[1];
            let height = down(g.size[1].into()).s();
            let x1 = (r(across(i32::from(g.size[0]) + 1).s()) + x0).s();
            let y1 = (r(height) + y0).s();
            let [left, right] = [x0, x1].map(|x| place(x, 0));
            let [top, bottom] = [y0, y1].map(|y| place(y, 1));
            let [u0, v0, u1, v1] = g.uv;
            for &(colour, [dx, dy], of_font) in &layers {
                let unit = if of_font { down(self.height).s() } else { height };
                let (dx, dy) = ((r(unit) * dx).s(), (r(unit) * dy).s());
                let corner = |x: f32, y: f32, u, v| Corner {
                    x: (r(x) + dx).s(),
                    y: (r(y) + dy).s(),
                    u,
                    v,
                };
                out.push((
                    [
                        corner(left, top, u0, v0),
                        corner(right, top, u1, v0),
                        corner(right, bottom, u1, v1),
                        corner(left, bottom, u0, v1),
                    ],
                    colour,
                ));
            }
            pen = (across(g.advance + self.kerning(&characters[i..])) + pen).s();
        }
        out
    }

    /// Colour, shift as parts of a height, and whether that is the font's instead of the glyph's, for each layer of a glyph.
    fn layers(&self, style: &Style) -> Vec<(Argb, [f32; 2], bool)> {
        let alpha = style.colour & 0xff00_0000;
        let faint = ((r(f32::from((style.colour >> 24) as u8)) * 0.4f32).to_i32() as u32) << 24;
        let mut out = match style.style {
            1 => vec![(alpha, [0.06, 0.06], true)],
            2 => vec![
                (faint | 0x00ff_ffff, [0.04, 0.05], false),
                (faint, [-0.04, -0.05], false),
            ],
            _ => Vec::new(),
        };
        out.push((style.colour, [0.0; 2], false));
        out
    }
}
