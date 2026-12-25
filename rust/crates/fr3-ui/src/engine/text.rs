//! Widths, line breaks and line heights of the bitmap fonts (0x40e250 .. 0x40e6c0, 0x420ca0). The glyphs are drawn by the
//! renderer (0x41f140).

use crate::Files;
use fr3_base::{Real, r};
use std::collections::HashMap;

/// Shown for a character that the font does not have (0x40e27f).
const MISSING: u16 = 0x25a1;

#[derive(Clone, Copy, Debug, Default)]
struct Glyph {
    width: u8,
    left: i32,
    body: i32,
    right: i32,
}

/// One font slot.
#[derive(Clone, Debug, Default)]
struct Font {
    height: i32,
    glyphs: HashMap<u16, Glyph>,
    kerning: HashMap<(u16, u16), i32>,
}

/// The six font slots of `FONTS/fontbase.dat`.
#[derive(Clone, Debug, Default)]
pub struct Fonts(Vec<Font>);

/// 0x418c60: a layout width in pixels.
pub fn scale_x(v: f32, screen: [i32; 2]) -> f32 {
    if screen[0] == 640 {
        v
    } else {
        (Real::int(screen[0]) * (1.0f32 / 640.0) * v).s()
    }
}

/// 0x418cb0: a layout height in pixels.
pub fn scale_y(v: f32, screen: [i32; 2]) -> f32 {
    if screen[1] == 480 {
        v
    } else {
        (Real::int(screen[1]) * (1.0f32 / 480.0) * v).s()
    }
}

/// A piece of a broken text: its characters and where the next piece starts, `None` at the end.
pub(crate) type Line<'a> = (&'a [u16], Option<&'a [u16]>);

impl Fonts {
    /// Reads `FONTS/FONTBASE.DAT` and `FONTS/FONTDATA.DAT`.
    pub fn load(files: &Files) -> Self {
        let (Some(base), Some(data)) = (files("FONTS/FONTBASE.DAT"), files("FONTS/FONTDATA.DAT")) else {
            return Self::default();
        };
        let fonts = fr3_formats::fonts::parse_fonts(&base, &data).unwrap_or_default();
        let font = |f: &fr3_formats::fonts::ParsedFont| Font {
            height: f.descriptor.cell_height as i32,
            glyphs: f
                .glyphs
                .iter()
                .map(|g| {
                    let glyph = Glyph {
                        width: g.width as u8,
                        left: g.left_bearing,
                        body: g.body_width,
                        right: g.right_bearing,
                    };
                    (g.code_point as u16, glyph)
                })
                .collect(),
            kerning: f
                .kerning
                .iter()
                .rev()
                .map(|k| ((k.left, k.right), k.adjustment))
                .collect(),
        };
        Self(fonts.iter().map(font).collect())
    }

    fn font(&self, slot: i32) -> &Font {
        static NONE: std::sync::LazyLock<Font> = std::sync::LazyLock::new(Font::default);
        usize::try_from(slot).ok().and_then(|i| self.0.get(i)).unwrap_or(&NONE)
    }

    /// 0x420ca0: height of a line in pixels.
    pub fn line_height(&self, slot: i32, screen: [i32; 2]) -> f32 {
        let h = Real::int(self.font(slot).height);
        if screen == [640, 480] {
            h.s()
        } else {
            (h * (Real::int(screen[1]) * (1.0f32 / 480.0))).s()
        }
    }

    /// 0x40e5e0: width in pixels up to the first line feed or tab, without the free space behind the last character.
    pub fn width(&self, slot: i32, text: &[u16], screen: [i32; 2]) -> f32 {
        let font = self.font(slot);
        let mut width = 0.0;
        let mut last = None;
        for (i, &c) in text.iter().enumerate() {
            if c == 10 || c == 9 {
                break;
            }
            let Some(g) = font.glyph(c) else { break };
            width = (r(scale_x(font.advance(&g, &text[i..]) as f32, screen)) + width).s();
            last = Some(g);
        }
        if let Some(g) = last {
            let rest = (Real::int(i32::from(g.width)) - Real::int(g.body)).s();
            width = (r(scale_x(rest, screen)) + width).s();
        }
        width
    }

    /// Width of a string.
    pub fn text_width(&self, slot: i32, text: &str, screen: [i32; 2]) -> f32 {
        self.width(slot, &text.encode_utf16().collect::<Vec<_>>(), screen)
    }

    /// 0x40e430, 0x40e4f0: takes one line of at most `width` pixels. A line breaks at a space, `|`, a tab or a line feed.
    pub(crate) fn line<'a>(&self, slot: i32, text: &'a [u16], width: f32, screen: [i32; 2]) -> Option<Line<'a>> {
        if text.is_empty() {
            return None;
        }
        let font = self.font(slot);
        let mut used = 0.0;
        // the end of the line at the last space, and what follows it
        let (mut len, mut next) = (0, text);
        for (i, &c) in text.iter().enumerate() {
            if matches!(c, 9 | 10 | 0x7c) {
                return Some((&text[..i], Some(&text[i + 1..])));
            }
            if c == 0x20 {
                (len, next) = (i, &text[i + 1..]);
            }
            let Some(g) = font.glyph(c) else {
                return Some((&text[..i], None));
            };
            let sum = r(scale_x(font.advance(&g, &text[i..]) as f32, screen)) + used;
            used = sum.s();
            if sum > width && next.len() != text.len() {
                return Some((&text[..len], Some(next)));
            }
        }
        Some((text, None))
    }

    /// 0x48f6d0: how many lines [`Self::line`] makes.
    pub fn line_count(&self, slot: i32, text: &str, width: f32, screen: [i32; 2]) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let (mut rest, mut n) = (Some(&text[..]), 0);
        while let Some((_, next)) = rest.and_then(|t| self.line(slot, t, width, screen)) {
            (rest, n) = (next, n + 1);
        }
        n
    }
}

impl Font {
    /// 0x40e250: `~` and `|` look like a space.
    fn glyph(&self, c: u16) -> Option<Glyph> {
        let c = if c == 0x7e || c == 0x7c { 0x20 } else { c };
        self.glyphs.get(&c).or_else(|| self.glyphs.get(&MISSING)).copied()
    }

    /// Bearings and body with the kerning towards the next character (0x40e2a0).
    fn advance(&self, g: &Glyph, text: &[u16]) -> i32 {
        let pair = (text[0], text.get(1).copied().unwrap_or(0));
        let kerning = if matches!(pair.0, 0x7e | 0x7c) || !self.glyphs.contains_key(&pair.0) {
            0
        } else {
            self.kerning.get(&pair).copied().unwrap_or(0)
        };
        g.left + g.body + g.right + kerning
    }
}
