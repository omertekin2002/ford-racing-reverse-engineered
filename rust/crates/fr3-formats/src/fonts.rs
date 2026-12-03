//! The bitmap fonts in `FONTS/fontbase.dat` and `FONTS/fontdata.dat`, and the atlases the UI renderer draws text
//! from. Ports the parsing and atlas half of `engine/src/formats/fonts.ts`; the text shaping half is
//! [`crate::text`].
//!
//! `fontbase.dat` is a run of 172-byte descriptors: a NUL-terminated name in the first 128 bytes, then eleven `u32`s
//! (with the weight an `f32`) giving each font's cell size, glyph and kerning counts and their offsets in
//! `fontdata.dat`. There each glyph is a 24-byte header (code point, width, height and the three signed bearings)
//! followed by `width * height` coverage bytes, none for U+0020; each kerning pair is 8 bytes (two `u16` code
//! points and an `i32` adjustment). Integers are little-endian.
//!
//! Glyph coverage borrows from the input. Offsets are summed in `u64`s, as TypeScript sums them in doubles, so no
//! bounds check wraps on any target.

use std::borrow::Cow;
use std::fmt;

use crate::js_map::JsMap;
use crate::pcg::decode_windows_1252;

/// The size of a `fontbase.dat` descriptor.
const DESCRIPTOR_BYTES: usize = 172;
/// The size of a glyph header in `fontdata.dat`.
const GLYPH_HEADER_BYTES: u64 = 24;
/// The size of a kerning pair in `fontdata.dat`.
const KERNING_PAIR_BYTES: u64 = 8;
/// U+25A1 WHITE SQUARE, the atlas's fallback glyph when the font has one.
pub const FALLBACK_CODE_POINT: u32 = 0x25a1;
/// The largest atlas side TypeScript can compute: its `p <<= 1` is a 32-bit shift, so `nextPowerOfTwo` of anything
/// larger never returns.
const MAX_ATLAS_SIDE: u64 = 1 << 30;

/// One `fontbase.dat` descriptor, like TypeScript's `FontDescriptor`.
#[derive(Clone, Debug, PartialEq)]
pub struct FontDescriptor<'a> {
    /// The descriptor's position in `fontbase.dat`.
    pub index: usize,
    /// The first 128 bytes up to their first NUL, decoded as windows-1252 (what `TextDecoder("ascii")` decodes).
    pub name: Cow<'a, str>,
    pub raster_mode: u32,
    pub glyph_count: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub requested_height: u32,
    pub requested_width: u32,
    pub italic: u32,
    pub kerning_count: u32,
    pub weight: f32,
    /// Where the kerning pairs start in `fontdata.dat`.
    pub kerning_offset: u32,
    /// Where the glyphs start in `fontdata.dat`.
    pub glyph_offset: u32,
}

/// One glyph, like TypeScript's `FontGlyph`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontGlyph<'a> {
    pub code_point: u32,
    pub width: u32,
    pub height: u32,
    pub left_bearing: i32,
    pub body_width: i32,
    pub right_bearing: i32,
    /// `left_bearing + body_width + right_bearing`, which TypeScript sums in doubles, so it never overflows.
    pub advance: i64,
    /// Row-major 8-bit coverage, `width * height` bytes, or none for U+0020.
    pub coverage: &'a [u8],
}

/// One kerning pair, like TypeScript's `KerningPair`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KerningPair {
    pub left: u16,
    pub right: u16,
    pub adjustment: i32,
}

/// A parsed font, like TypeScript's `ParsedFont`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedFont<'a> {
    pub descriptor: FontDescriptor<'a>,
    /// In file order.
    pub glyphs: Vec<FontGlyph<'a>>,
    /// Each code point's index in `glyphs`. A repeated code point keeps its first position and maps to its last glyph,
    /// as TypeScript's `Map.set` does.
    pub glyph_map: JsMap<u32, usize>,
    /// In file order.
    pub kerning: Vec<KerningPair>,
    /// Adjustments by [`kerning_key`], the last pair winning as in `glyph_map`.
    pub kerning_map: JsMap<i32, i32>,
}

impl<'a> ParsedFont<'a> {
    /// The glyph for a code point, like `glyphMap.get(codePoint)`.
    pub fn glyph(&self, code_point: u32) -> Option<&FontGlyph<'a>> {
        self.glyph_map.get(&code_point).map(|&index| &self.glyphs[index])
    }

    /// The adjustment between two code points, like `kerningMap.get((left << 16) | right)`.
    pub fn kerning_adjustment(&self, left: u16, right: u16) -> Option<i32> {
        self.kerning_map.get(&kerning_key(left, right)).copied()
    }
}

/// TypeScript's kerning key `(left << 16) | right`, a 32-bit signed integer: negative when `left >= 0x8000`.
pub fn kerning_key(left: u16, right: u16) -> i32 {
    ((u32::from(left) << 16) | u32::from(right)) as i32
}

/// Where a glyph sits in its atlas, like TypeScript's `AtlasGlyphMetrics`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtlasGlyphMetrics {
    /// The glyph's index in [`ParsedFont::glyphs`] (TypeScript keeps the glyph itself).
    pub glyph: usize,
    pub code_point: u32,
    pub cell_x: u64,
    pub cell_y: u64,
    /// `cell_x / width`, computed in doubles as TypeScript does.
    pub u0: f64,
    /// `cell_y / height`.
    pub v0: f64,
    /// `(cell_x + glyph.width) / width`, with the glyph's width even where its drawing is clipped to the cell.
    pub u1: f64,
    /// `(cell_y + glyph.height) / height`.
    pub v1: f64,
}

/// A font's glyphs drawn into one texture, like TypeScript's `FontAtlas`.
#[derive(Clone, Debug, PartialEq)]
pub struct FontAtlas {
    /// A power of two.
    pub width: u32,
    /// A power of two.
    pub height: u32,
    /// Tightly packed RGBA8: white with the coverage as alpha in each glyph's cell, transparent black elsewhere.
    pub rgba: Vec<u8>,
    /// By code point, in the order of the font's `glyph_map` (a repeated code point keeps its first position and its
    /// last glyph).
    pub glyphs: JsMap<u32, AtlasGlyphMetrics>,
    /// U+25A1's metrics, else the first code point's; `None` for a font with no glyphs.
    pub fallback: Option<AtlasGlyphMetrics>,
}

/// Why fonts could not be parsed or drawn. The parse messages match TypeScript's.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// `fontbase.dat` is empty or not a multiple of 172 bytes long.
    InvalidFontBaseSize { len: usize },
    /// Fewer than 24 bytes left for a glyph header at `at`.
    TruncatedGlyphHeader { font: usize, glyph: u32, at: u64 },
    /// A glyph's coverage, starting at `at`, runs past the end of `fontdata.dat`.
    TruncatedGlyphBitmap { font: usize, code_point: u32, at: u64 },
    /// Fewer than 8 bytes left for a kerning pair at `at`.
    TruncatedKerningPair { font: usize, at: u64 },
    /// The atlas would be wider or taller than 2^30 pixels, where TypeScript's `nextPowerOfTwo` never returns, or too
    /// big to allocate, where TypeScript's `Uint8Array` throws a `RangeError`. Rust's own error; the real fonts' atlases
    /// are 256 pixels or less on a side.
    AtlasTooLarge { columns_width: u64, rows_height: u64 },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFontBaseSize { len } => {
                write!(
                    f,
                    "Invalid fontbase.dat size {len} (not a multiple of {DESCRIPTOR_BYTES})"
                )
            }
            Self::TruncatedGlyphHeader { font, glyph, at } => {
                write!(f, "Truncated glyph header in font {font} glyph {glyph} at {at}")
            }
            Self::TruncatedGlyphBitmap { font, code_point, at } => {
                write!(f, "Truncated glyph bitmap in font {font} U+{code_point:x} at {at}")
            }
            Self::TruncatedKerningPair { font, at } => write!(f, "Truncated kerning pair in font {font} at {at}"),
            Self::AtlasTooLarge {
                columns_width,
                rows_height,
            } => write!(
                f,
                "Font atlas for {columns_width}x{rows_height} pixels of cells is too large"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// The little-endian `u32` at `pos`. Every caller has checked that it lies inside `bytes`.
fn u32_at(bytes: &[u8], pos: usize) -> u32 {
    u32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
}

/// Parses `fontbase.dat`, like `parseFontBase`.
pub fn parse_font_base(bytes: &[u8]) -> Result<Vec<FontDescriptor<'_>>, Error> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(DESCRIPTOR_BYTES) {
        return Err(Error::InvalidFontBaseSize { len: bytes.len() });
    }
    let descriptors = bytes
        .as_chunks::<DESCRIPTOR_BYTES>()
        .0
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let raw_name = &record[..128];
            let name_len = raw_name.iter().position(|&byte| byte == 0).unwrap_or(raw_name.len());
            let word = |offset: usize| u32_at(record, offset);
            FontDescriptor {
                index,
                name: decode_windows_1252(&raw_name[..name_len]),
                raster_mode: word(0x80),
                glyph_count: word(0x84),
                cell_width: word(0x88),
                cell_height: word(0x8c),
                requested_height: word(0x90),
                requested_width: word(0x94),
                italic: word(0x98),
                kerning_count: word(0x9c),
                weight: f32::from_bits(word(0xa0)),
                kerning_offset: word(0xa4),
                glyph_offset: word(0xa8),
            }
        });
    Ok(descriptors.collect())
}

/// Parses every font `fontbase.dat` describes from `fontdata.dat`, like `parseFonts`, with the same rejections in the
/// same order.
pub fn parse_fonts<'a>(font_base: &'a [u8], font_data: &'a [u8]) -> Result<Vec<ParsedFont<'a>>, Error> {
    let len = font_data.len() as u64;
    let mut fonts = Vec::new();
    for descriptor in parse_font_base(font_base)? {
        let font = descriptor.index;
        let mut cursor = u64::from(descriptor.glyph_offset);
        // Every glyph takes at least a header, so the file bounds what the count can allocate.
        let mut glyphs = Vec::with_capacity((descriptor.glyph_count as usize).min(font_data.len() / 24));
        let mut glyph_map = JsMap::new();
        for glyph in 0..descriptor.glyph_count {
            if cursor + GLYPH_HEADER_BYTES > len {
                return Err(Error::TruncatedGlyphHeader {
                    font,
                    glyph,
                    at: cursor,
                });
            }
            // In bounds, so it fits in a usize.
            let at = cursor as usize;
            let word = |offset: usize| u32_at(font_data, at + offset);
            let (code_point, width, height) = (word(0x00), word(0x04), word(0x08));
            let (left_bearing, body_width, right_bearing) = (word(0x0c) as i32, word(0x10) as i32, word(0x14) as i32);
            cursor += GLYPH_HEADER_BYTES;

            let pixel_bytes = if code_point == 0x20 {
                0
            } else {
                u64::from(width) * u64::from(height)
            };
            if cursor + pixel_bytes > len {
                return Err(Error::TruncatedGlyphBitmap {
                    font,
                    code_point,
                    at: cursor,
                });
            }
            let coverage = &font_data[cursor as usize..(cursor + pixel_bytes) as usize];
            cursor += pixel_bytes;

            glyph_map.set(code_point, glyphs.len());
            glyphs.push(FontGlyph {
                code_point,
                width,
                height,
                left_bearing,
                body_width,
                right_bearing,
                advance: i64::from(left_bearing) + i64::from(body_width) + i64::from(right_bearing),
                coverage,
            });
        }

        let mut kerning = Vec::with_capacity((descriptor.kerning_count as usize).min(font_data.len() / 8));
        let mut kerning_map = JsMap::new();
        let mut cursor = u64::from(descriptor.kerning_offset);
        for _ in 0..descriptor.kerning_count {
            if cursor + KERNING_PAIR_BYTES > len {
                return Err(Error::TruncatedKerningPair { font, at: cursor });
            }
            let at = cursor as usize;
            let left = u16::from_le_bytes([font_data[at], font_data[at + 1]]);
            let right = u16::from_le_bytes([font_data[at + 2], font_data[at + 3]]);
            let adjustment = u32_at(font_data, at + 4) as i32;
            cursor += KERNING_PAIR_BYTES;
            kerning.push(KerningPair {
                left,
                right,
                adjustment,
            });
            kerning_map.set(kerning_key(left, right), adjustment);
        }

        fonts.push(ParsedFont {
            descriptor,
            glyphs,
            glyph_map,
            kerning,
            kerning_map,
        });
    }
    Ok(fonts)
}

/// TypeScript's `nextPowerOfTwo`: 1 for 0, `None` where it would never return.
fn next_power_of_two(n: u64) -> Option<u64> {
    (n <= MAX_ATLAS_SIDE).then(|| n.next_power_of_two())
}

/// Draws a font's glyphs into an atlas, like `buildFontAtlas`.
///
/// The glyphs go into a grid of `ceil(sqrt(n))` columns of cells, in file order, padded to a power of two each way.
/// Each glyph's coverage is clipped to its cell; its UVs are not.
pub fn build_font_atlas(font: &ParsedFont<'_>) -> Result<FontAtlas, Error> {
    let (cell_width, cell_height) = (
        u64::from(font.descriptor.cell_width),
        u64::from(font.descriptor.cell_height),
    );
    let count = font.glyphs.len().max(1) as u64;
    let columns = ((count as f64).sqrt().ceil() as u64).max(1);
    let rows = count.div_ceil(columns).max(1);
    let (columns_width, rows_height) = (columns * cell_width, rows * cell_height);
    let too_large = Error::AtlasTooLarge {
        columns_width,
        rows_height,
    };
    let (Some(width), Some(height)) = (next_power_of_two(columns_width), next_power_of_two(rows_height)) else {
        return Err(too_large);
    };
    let Some(rgba_len) = (width * height)
        .checked_mul(4)
        .and_then(|len| usize::try_from(len).ok())
    else {
        return Err(too_large);
    };
    let mut rgba = Vec::new();
    if rgba.try_reserve_exact(rgba_len).is_err() {
        return Err(too_large);
    }
    rgba.resize(rgba_len, 0);

    // TypeScript's `Math.max(1, Math.floor(width / cellWidth))` is Infinity for zero-width cells, which puts every
    // glyph at (0, 0).
    let cells_per_row = (cell_width > 0).then(|| (width / cell_width).max(1));
    let mut placed = Vec::with_capacity(font.glyphs.len());
    for (index, glyph) in font.glyphs.iter().enumerate() {
        let index = index as u64;
        let (cell_x, cell_y) = match cells_per_row {
            Some(per_row) => ((index % per_row) * cell_width, (index / per_row) * cell_height),
            None => (0, 0),
        };

        if !glyph.coverage.is_empty() {
            // The grid fits the atlas, so every cell, and the clipped glyph in it, is inside `rgba`.
            let draw_width = u64::from(glyph.width).min(cell_width) as usize;
            let draw_height = u64::from(glyph.height).min(cell_height) as usize;
            let (cell_x, cell_y, row_pixels) = (cell_x as usize, cell_y as usize, width as usize);
            for y in 0..draw_height {
                let source = &glyph.coverage[y * glyph.width as usize..][..draw_width];
                let start = ((cell_y + y) * row_pixels + cell_x) * 4;
                for (pixel, &coverage) in rgba[start..start + draw_width * 4]
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(source)
                {
                    *pixel = [255, 255, 255, coverage];
                }
            }
        }

        placed.push(AtlasGlyphMetrics {
            glyph: index as usize,
            code_point: glyph.code_point,
            cell_x,
            cell_y,
            u0: cell_x as f64 / width as f64,
            v0: cell_y as f64 / height as f64,
            u1: (cell_x + u64::from(glyph.width)) as f64 / width as f64,
            v1: (cell_y + u64::from(glyph.height)) as f64 / height as f64,
        });
    }

    let mut glyphs = JsMap::new();
    for metrics in placed {
        glyphs.set(metrics.code_point, metrics);
    }
    let fallback = glyphs
        .get(&FALLBACK_CODE_POINT)
        .or_else(|| glyphs.first().map(|(_, metrics)| metrics))
        .copied();
    Ok(FontAtlas {
        // Both are at most 2^30.
        width: width as u32,
        height: height as u32,
        rgba,
        glyphs,
        fallback,
    })
}

#[cfg(test)]
mod tests;
