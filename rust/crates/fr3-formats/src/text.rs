//! Text shaping for the bitmap fonts: the fallbacks for characters a font lacks, glyph lookup, line measuring and the
//! UI's word wrap and justification. Ports the text half of `engine/src/formats/fonts.ts` (`transliterateForFont`,
//! `lookupGlyph`, `measureTextLine` and `layoutText`).
//!
//! TypeScript walks strings with `charCodeAt`, so these functions work on UTF-16 code units (`&[u16]`): a character
//! outside the BMP is two surrogates, each shaped on its own, and lone surrogates are allowed. The `_str` variants take
//! and return `str`s for well-formed text, which shaping never makes ill-formed.
//!
//! [`to_upper_case`] and [`to_lower_case`] are JavaScript's whole-string `toUpperCase` and `toLowerCase`, which the UI
//! script parser matches tags and template ids with.
//!
//! The Unicode data JavaScript consults (`normalize("NFD")`, `toUpperCase`, `toLowerCase` and the Final_Sigma
//! properties) is in the generated `tables` module, written by `engine/scripts/gen-rust-text-tables.ts` from Node's ICU so the two engines
//! agree whatever Unicode version Rust's standard library has. Widths and positions are `f64`s computed in
//! TypeScript's order of operations, so they match bit for bit.

use crate::fonts::{FALLBACK_CODE_POINT, FontGlyph, ParsedFont};

mod tables;

/// `~`, which renders as a space but never breaks a line.
const TILDE: u16 = 0x7e;
/// `|`, a hard line break.
const BAR: u16 = 0x7c;
const LINE_FEED: u16 = 0x0a;
const CARRIAGE_RETURN: u16 = 0x0d;
const SPACE: u16 = 0x20;

/// The first precomposed Hangul syllable, U+AC00.
const HANGUL_FIRST: u16 = 0xac00;
/// The last precomposed Hangul syllable, U+D7A3.
const HANGUL_LAST: u16 = 0xd7a3;

/// TypeScript's `FALLBACK_TRANSLITERATION`: punctuation the fonts lack, Latin letters NFD does not reduce to ASCII and
/// Russian transliterated to ASCII. Ъ and ъ map to nothing, which drops them.
fn fallback_transliteration(unit: u16) -> Option<&'static str> {
    Some(match unit {
        0x2026 => "...",
        0x2014 | 0x2013 | 0x2212 | 0x2022 => "-",
        0x2018 | 0x2019 | 0x00b4 => "'",
        0x201c | 0x201d => "\"",
        0x00a0 => " ",
        0x0141 => "L",
        0x0142 => "l",
        0x0110 => "D",
        0x0111 => "d",
        0x00d8 => "O",
        0x00f8 => "o",
        0x00c6 => "AE",
        0x00e6 => "ae",
        0x0153 => "oe",
        0x00df => "ss",
        0x0410 => "A",
        0x0411 => "B",
        0x0412 => "V",
        0x0413 => "G",
        0x0414 => "D",
        0x0415 => "E",
        0x0401 => "YO",
        0x0416 => "ZH",
        0x0417 => "Z",
        0x0418 => "I",
        0x0419 => "Y",
        0x041a => "K",
        0x041b => "L",
        0x041c => "M",
        0x041d => "N",
        0x041e => "O",
        0x041f => "P",
        0x0420 => "R",
        0x0421 => "S",
        0x0422 => "T",
        0x0423 => "U",
        0x0424 => "F",
        0x0425 => "KH",
        0x0426 => "TS",
        0x0427 => "CH",
        0x0428 => "SH",
        0x0429 => "SHCH",
        0x042a => "",
        0x042b => "Y",
        0x042c => "'",
        0x042d => "E",
        0x042e => "YU",
        0x042f => "YA",
        0x0430 => "a",
        0x0431 => "b",
        0x0432 => "v",
        0x0433 => "g",
        0x0434 => "d",
        0x0435 => "e",
        0x0451 => "yo",
        0x0436 => "zh",
        0x0437 => "z",
        0x0438 => "i",
        0x0439 => "y",
        0x043a => "k",
        0x043b => "l",
        0x043c => "m",
        0x043d => "n",
        0x043e => "o",
        0x043f => "p",
        0x0440 => "r",
        0x0441 => "s",
        0x0442 => "t",
        0x0443 => "u",
        0x0444 => "f",
        0x0445 => "kh",
        0x0446 => "ts",
        0x0447 => "ch",
        0x0448 => "sh",
        0x0449 => "shch",
        0x044a => "",
        0x044b => "y",
        0x044c => "'",
        0x044d => "e",
        0x044e => "yu",
        0x044f => "ya",
        _ => return None,
    })
}

/// What `stripDiacritics` returns for one code unit: at most four units (`"SHCH"`).
#[derive(Clone, Copy)]
struct Stripped {
    units: [u16; 4],
    len: usize,
}

impl Stripped {
    fn new(source: impl IntoIterator<Item = u16>) -> Self {
        let mut stripped = Self { units: [0; 4], len: 0 };
        for unit in source {
            stripped.units[stripped.len] = unit;
            stripped.len += 1;
        }
        stripped
    }

    fn as_slice(&self) -> &[u16] {
        &self.units[..self.len]
    }
}

/// TypeScript's `stripDiacritics` on one code unit: its `FALLBACK_TRANSLITERATION` replacement, else its NFD with the
/// combining diacritics U+0300–U+036F removed when that changes it, else nothing.
fn strip_diacritics(unit: u16) -> Stripped {
    if let Some(mapped) = fallback_transliteration(unit) {
        return Stripped::new(mapped.bytes().map(u16::from));
    }
    if (HANGUL_FIRST..=HANGUL_LAST).contains(&unit) {
        let index = unit - HANGUL_FIRST;
        let (lead, vowel, trail) = (0x1100 + index / 588, 0x1161 + index % 588 / 28, index % 28);
        return if trail == 0 {
            Stripped::new([lead, vowel])
        } else {
            Stripped::new([lead, vowel, 0x11a7 + trail])
        };
    }
    match tables::NFD_STRIPPED.binary_search_by_key(&unit, |&(key, _)| key) {
        Ok(index) => Stripped::new(tables::NFD_STRIPPED[index].1.iter().copied()),
        Err(_) => Stripped::new([]),
    }
}

/// The single code unit JavaScript's `toUpperCase` or `toLowerCase` (per `table`) turns `unit` into, if it changes it
/// to one unit.
fn single_unit_case(table: &[(u16, u16)], unit: u16) -> Option<u16> {
    table
        .binary_search_by_key(&unit, |&(key, _)| key)
        .ok()
        .map(|index| table[index].1)
}

fn has_glyph(font: &ParsedFont<'_>, unit: u16) -> bool {
    font.glyph_map.contains_key(&u32::from(unit))
}

/// TypeScript's `fitReplacementToFont`: each unit of `replacement` as is, uppercased or lowercased (when that is one
/// code unit), whichever the font has first, appended to `out`; `false`, with `out` unchanged, when one has no glyph in
/// any case.
fn fit_replacement_to_font(font: &ParsedFont<'_>, replacement: &[u16], out: &mut Vec<u16>) -> bool {
    let start = out.len();
    for &unit in replacement {
        let fitted = [
            Some(unit),
            single_unit_case(tables::TO_UPPER, unit),
            single_unit_case(tables::TO_LOWER, unit),
        ]
        .into_iter()
        .flatten()
        .find(|&candidate| has_glyph(font, candidate));
        match fitted {
            Some(fitted) => out.push(fitted),
            None => {
                out.truncate(start);
                return false;
            }
        }
    }
    true
}

/// Whether shaping passes a code unit through untouched whatever the font has: `~`, `|`, LF and CR.
fn is_control(unit: u16) -> bool {
    matches!(unit, TILDE | BAR | LINE_FEED | CARRIAGE_RETURN)
}

/// Replaces each code unit the font has no glyph for with its diacritic-stripped or transliterated form, when the font
/// has glyphs for all of that (in some case). Ports `transliterateForFont`.
///
/// Units the font has, `~`, `|`, LF and CR are kept, as is any unit with no usable replacement. Ъ and ъ are dropped.
pub fn transliterate_for_font(font: &ParsedFont<'_>, text: &[u16]) -> Vec<u16> {
    if text.iter().all(|&unit| is_control(unit) || has_glyph(font, unit)) {
        return text.to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    for &unit in text {
        if is_control(unit) || has_glyph(font, unit) {
            out.push(unit);
            continue;
        }
        let stripped = strip_diacritics(unit);
        // An empty replacement only counts when it is Ъ or ъ's, which drops the character.
        let replaceable = stripped.len > 0 || fallback_transliteration(unit) == Some("");
        if !(replaceable && fit_replacement_to_font(font, stripped.as_slice(), &mut out)) {
            out.push(unit);
        }
    }
    out
}

/// [`transliterate_for_font`] on a `str`.
pub fn transliterate_for_font_str(font: &ParsedFont<'_>, text: &str) -> String {
    from_utf16(&transliterate_for_font(font, &utf16(text)))
}

/// The glyph a code unit draws with: its own (`~` drawing U+0020's), else the glyph of the first unit of its
/// diacritic-stripped or transliterated form (in some case), else U+25A1's, else none. Ports `lookupGlyph`.
///
/// TypeScript's `lookupGlyph` takes a code point, but every caller passes a `charCodeAt` code unit.
pub fn lookup_glyph<'f, 'a>(font: &'f ParsedFont<'a>, unit: u16) -> Option<&'f FontGlyph<'a>> {
    let mapped = if unit == TILDE { SPACE } else { unit };
    if let Some(glyph) = font.glyph(u32::from(mapped)) {
        return Some(glyph);
    }
    let stripped = strip_diacritics(mapped);
    if let Some(&first) = stripped.as_slice().first() {
        let mut fitted = Vec::with_capacity(1);
        if fit_replacement_to_font(font, &[first], &mut fitted)
            && let Some(glyph) = font.glyph(u32::from(fitted[0]))
        {
            return Some(glyph);
        }
    }
    font.glyph(FALLBACK_CODE_POINT)
}

/// The advance width of one line in font units: each glyph's advance plus the kerning between consecutive glyphs,
/// after [`transliterate_for_font`], with `~` measured as a space. Ports `measureTextLine`, summing in `f64` as it
/// does. Code units with no glyph add nothing and do not break kerning.
pub fn measure_text_line(font: &ParsedFont<'_>, line: &[u16]) -> f64 {
    let normalized = transliterate_for_font(font, line);
    let mut width = 0.0;
    let mut previous: Option<u32> = None;
    for &raw in &normalized {
        let unit = if raw == TILDE { SPACE } else { raw };
        let Some(glyph) = lookup_glyph(font, unit) else {
            continue;
        };
        if let Some(previous) = previous {
            // TypeScript's `(prev << 16) | glyph.codePoint`, in 32-bit signed arithmetic.
            let key = ((previous << 16) | glyph.code_point) as i32;
            width += f64::from(font.kerning_map.get(&key).copied().unwrap_or(0));
        }
        // The sum of three `i32`s, exact in an `f64`.
        width += glyph.advance as f64;
        previous = Some(glyph.code_point);
    }
    width
}

/// [`measure_text_line`] on a `str`.
pub fn measure_text_line_str(font: &ParsedFont<'_>, line: &str) -> f64 {
    measure_text_line(font, &utf16(line))
}

/// One laid-out line, like TypeScript's `TextLineLayout`: its text after transliteration, its scaled width and where
/// it starts in the box.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLineLayout<T = Vec<u16>> {
    pub text: T,
    pub width: f64,
    pub x: f64,
    pub y: f64,
}

/// Breaks text into lines and places them in a box, with FR3's rules. Ports `layoutText`.
///
/// The text is transliterated for the font, then split at every `|`. With `word_wrap` and a positive `box_width`,
/// each piece is wrapped greedily at spaces (never at `~`) so that a line's unscaled width stays within
/// `box_width / scale` (`box_width` when `scale` is not positive) unless it is one word. `justify` is truncated and
/// clamped to 0..=8 and picks the alignment: `justify % 3` is centre, left or right, `justify / 3` centre, top or
/// bottom; NaN, as in TypeScript, aligns right and bottom. Lines are `cell_height * scale` apart. TypeScript's `scale`
/// defaults to 1.
pub fn layout_text(
    font: &ParsedFont<'_>,
    text: &[u16],
    box_width: f64,
    box_height: f64,
    justify: f64,
    word_wrap: bool,
    scale: f64,
) -> Vec<TextLineLayout> {
    let normalized = transliterate_for_font(font, text);
    let inverse_scale = if scale > 0.0 { 1.0 / scale } else { 1.0 };
    let max_font_width = if word_wrap && box_width > 0.0 {
        box_width * inverse_scale
    } else {
        f64::INFINITY
    };

    let mut lines: Vec<Vec<u16>> = Vec::new();
    for segment in normalized.split(|&unit| unit == BAR) {
        if !word_wrap || !max_font_width.is_finite() {
            lines.push(segment.to_vec());
            continue;
        }
        let mut current: Vec<u16> = Vec::new();
        for word in segment.split(|&unit| unit == SPACE) {
            if current.is_empty() {
                current.extend_from_slice(word);
                continue;
            }
            let mut candidate = Vec::with_capacity(current.len() + 1 + word.len());
            candidate.extend_from_slice(&current);
            candidate.push(SPACE);
            candidate.extend_from_slice(word);
            if measure_text_line(font, &candidate) > max_font_width {
                lines.push(std::mem::replace(&mut current, word.to_vec()));
            } else {
                current = candidate;
            }
        }
        lines.push(current);
    }

    let line_height = f64::from(font.descriptor.cell_height) * scale;
    let total_height = lines.len() as f64 * line_height;
    // `Math.max(0, Math.min(8, Math.trunc(justify)))` is NaN for NaN, which matches none of the centre/left or
    // centre/top cases, so it falls through to right and bottom.
    let (horizontal, vertical) = if justify.is_nan() {
        (2, 2)
    } else {
        let j = justify.trunc().clamp(0.0, 8.0) as u8;
        (j % 3, j / 3)
    };

    let start_y = match vertical {
        0 => (box_height - total_height) * 0.5,
        1 => 0.0,
        _ => box_height - total_height,
    };
    lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            let width = measure_text_line(font, &line) * scale;
            let x = match horizontal {
                0 => (box_width - width) * 0.5,
                1 => 0.0,
                _ => box_width - width,
            };
            TextLineLayout {
                text: line,
                width,
                x,
                y: start_y + index as f64 * line_height,
            }
        })
        .collect()
}

/// [`layout_text`] on a `str`.
pub fn layout_text_str(
    font: &ParsedFont<'_>,
    text: &str,
    box_width: f64,
    box_height: f64,
    justify: f64,
    word_wrap: bool,
    scale: f64,
) -> Vec<TextLineLayout<String>> {
    layout_text(font, &utf16(text), box_width, box_height, justify, word_wrap, scale)
        .into_iter()
        .map(|line| TextLineLayout {
            text: from_utf16(&line.text),
            width: line.width,
            x: line.x,
            y: line.y,
        })
        .collect()
}

/// JavaScript's `text.toUpperCase()`: every code point's full uppercase mapping, as Node's ICU computes it ("ß" becomes
/// "SS", "ŉ" becomes "ʼN"), whatever Unicode version Rust's standard library has.
pub fn to_upper_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        push_case_mapping(&mut out, ch, tables::TO_UPPER, tables::UPPER_SPECIAL);
    }
    out
}

/// JavaScript's `text.toLowerCase()`: every code point's full lowercase mapping, as Node's ICU computes it ("İ"
/// becomes "i̇"), with Unicode's Final_Sigma context: "Σ" becomes "ς" when a cased letter precedes it and none follows
/// it, skipping case-ignorable characters both ways, and "σ" otherwise.
pub fn to_lower_case(text: &str) -> String {
    const CAPITAL_SIGMA: char = '\u{3a3}';
    let mut out = String::with_capacity(text.len());
    for (at, ch) in text.char_indices() {
        if ch == CAPITAL_SIGMA {
            let preceded = cased_after_case_ignorables(text[..at].chars().rev());
            let followed = cased_after_case_ignorables(text[at + ch.len_utf8()..].chars());
            out.push(if preceded && !followed { '\u{3c2}' } else { '\u{3c3}' });
        } else {
            push_case_mapping(&mut out, ch, tables::TO_LOWER, tables::LOWER_SPECIAL);
        }
    }
    out
}

fn push_case_mapping(out: &mut String, ch: char, single: &[(u16, u16)], special: &[(u32, &str)]) {
    let code_point = u32::from(ch);
    if let Some(mapped) = u16::try_from(code_point)
        .ok()
        .and_then(|unit| single_unit_case(single, unit))
        .and_then(|unit| char::from_u32(u32::from(unit)))
    {
        out.push(mapped);
        return;
    }
    match special.binary_search_by_key(&code_point, |&(key, _)| key) {
        Ok(index) => out.push_str(special[index].1),
        Err(_) => out.push(ch),
    }
}

fn in_ranges(ranges: &[(u32, u32)], ch: char) -> bool {
    let code_point = u32::from(ch);
    let index = ranges.partition_point(|&(_, last)| last < code_point);
    ranges.get(index).is_some_and(|&(first, _)| first <= code_point)
}

/// Whether the first character of `chars` that is not Case_Ignorable is Cased, as ICU's Final_Sigma test checks
/// (a character with both properties counts as case-ignorable).
fn cased_after_case_ignorables(mut chars: impl Iterator<Item = char>) -> bool {
    chars
        .find(|&ch| !in_ranges(tables::CASE_IGNORABLE, ch))
        .is_some_and(|ch| in_ranges(tables::CASED, ch))
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Shaping only ever replaces a BMP non-surrogate unit with others and splits at ASCII units, so well-formed input
/// stays well-formed.
fn from_utf16(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

#[cfg(test)]
mod tests;
