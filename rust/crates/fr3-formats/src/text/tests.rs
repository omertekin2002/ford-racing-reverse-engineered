//! Synthetic fonts: the cases `engine/tests/formatsUi.test.ts` checks against the real fonts, plus astral and lone
//! surrogates, the Ъ/ъ empty mapping, Hangul, kerning across missing glyphs, a font with no U+25A1 and `layout_text`'s
//! edge cases. Expected values are what `fonts.ts` returns for the same fonts.

use super::*;
use crate::fonts::{FontDescriptor, FontGlyph};
use crate::js_map::JsMap;

/// A font with a glyph of the given advance for each code point, 10 units tall, and the given kerning pairs.
fn font(glyphs: &[(u32, i32)], kerning: &[(u16, u16, i32)]) -> ParsedFont<'static> {
    let glyphs: Vec<FontGlyph<'static>> = glyphs
        .iter()
        .map(|&(code_point, advance)| FontGlyph {
            code_point,
            width: 2,
            height: 2,
            left_bearing: 0,
            body_width: advance,
            right_bearing: 0,
            advance: i64::from(advance),
            coverage: &[],
        })
        .collect();
    let mut glyph_map = JsMap::new();
    for (index, glyph) in glyphs.iter().enumerate() {
        glyph_map.set(glyph.code_point, index);
    }
    let mut kerning_map = JsMap::new();
    for &(left, right, adjustment) in kerning {
        kerning_map.set(crate::fonts::kerning_key(left, right), adjustment);
    }
    ParsedFont {
        descriptor: FontDescriptor {
            index: 0,
            name: "Test".into(),
            raster_mode: 1,
            glyph_count: glyphs.len() as u32,
            cell_width: 8,
            cell_height: 10,
            requested_height: 10,
            requested_width: 0,
            italic: 0,
            kerning_count: kerning.len() as u32,
            weight: 1.0,
            kerning_offset: 0,
            glyph_offset: 0,
        },
        glyphs,
        glyph_map,
        kerning: Vec::new(),
        kerning_map,
    }
}

/// Space, `.`, `'`, `-` and A–Z, each 5 units wide except the 3-unit space, plus U+25A1 (7 units).
fn uppercase_font() -> ParsedFont<'static> {
    let mut glyphs = vec![
        (0x20, 3),
        (u32::from(b'.'), 5),
        (u32::from(b'\''), 5),
        (u32::from(b'-'), 5),
    ];
    glyphs.extend((u32::from(b'A')..=u32::from(b'Z')).map(|code_point| (code_point, 5)));
    glyphs.push((FALLBACK_CODE_POINT, 7));
    font(&glyphs, &[])
}

fn code_point(glyph: Option<&FontGlyph<'_>>) -> Option<u32> {
    glyph.map(|glyph| glyph.code_point)
}

#[test]
fn transliterates_the_cases_formats_ui_test_checks() {
    let font = uppercase_font();
    assert_eq!(transliterate_for_font_str(&font, "LOADING…"), "LOADING...");
    assert_eq!(transliterate_for_font_str(&font, "SZYBKI WYŚCIG"), "SZYBKI WYSCIG");
    assert_eq!(transliterate_for_font_str(&font, "БЫСТРАЯ ГОНКА"), "BYSTRAYA GONKA");
}

#[test]
fn replacements_take_the_case_the_font_has_and_keep_units_with_none() {
    let font = uppercase_font();
    // ł is "l", which this font only has as L; ß is "ss"; щ is "shch"; ä strips to "a".
    assert_eq!(transliterate_for_font_str(&font, "łßщä"), "LSSSHCHA");
    // Ł has its own mapping; digits have no glyph and no replacement, so they stay.
    assert_eq!(transliterate_for_font_str(&font, "Ł42"), "L42");
    // Exact glyphs and `~`, `|`, LF and CR are untouched, and text the font fully covers is returned as is.
    assert_eq!(transliterate_for_font_str(&font, "A~B|C\r\nD"), "A~B|C\r\nD");
    assert_eq!(transliterate_for_font_str(&font, "É~|"), "E~|");
}

#[test]
fn hard_sign_maps_to_nothing_and_is_dropped() {
    let font = uppercase_font();
    assert_eq!(transliterate_for_font_str(&font, "ОБЪЕКТ объект"), "OBEKT OBEKT");
    // lookupGlyph only uses non-empty replacements, so Ъ draws as U+25A1.
    assert_eq!(code_point(lookup_glyph(&font, 0x042a)), Some(FALLBACK_CODE_POINT));
}

#[test]
fn astral_characters_are_two_lone_surrogates_shaped_separately() {
    let font = uppercase_font();
    // 😀 is U+D83D U+DE00: neither unit has a glyph or a replacement, so both stay and each draws as U+25A1.
    assert_eq!(transliterate_for_font_str(&font, "A😀é"), "A😀E");
    assert_eq!(code_point(lookup_glyph(&font, 0xd83d)), Some(FALLBACK_CODE_POINT));
    assert_eq!(code_point(lookup_glyph(&font, 0xde00)), Some(FALLBACK_CODE_POINT));
    assert_eq!(measure_text_line_str(&font, "A😀"), 5.0 + 7.0 + 7.0);
    // A lone surrogate survives transliteration too.
    assert_eq!(
        transliterate_for_font(&font, &[0xdc00, 0xe9]),
        vec![0xdc00, u16::from(b'E')]
    );
}

#[test]
fn hangul_syllables_decompose_to_their_jamo() {
    let font = font(&[(0x1100, 4), (0x1161, 4), (0x11a8, 4)], &[]);
    // 가 is lead + vowel, 각 adds the trailing ㄱ.
    assert_eq!(
        transliterate_for_font(&font, &[0xac00, 0xac01]),
        vec![0x1100, 0x1161, 0x1100, 0x1161, 0x11a8]
    );
    assert_eq!(code_point(lookup_glyph(&font, 0xac01)), Some(0x1100));
}

#[test]
fn lookup_maps_tilde_to_space_then_tries_the_stripped_form_then_u25a1() {
    let font = uppercase_font();
    assert_eq!(code_point(lookup_glyph(&font, u16::from(b'~'))), Some(0x20));
    assert_eq!(code_point(lookup_glyph(&font, 0x0158)), Some(u32::from(b'R'))); // Ř
    assert_eq!(code_point(lookup_glyph(&font, 0x0142)), Some(u32::from(b'L'))); // ł → l → L
    assert_eq!(code_point(lookup_glyph(&font, 0x0429)), Some(u32::from(b'S'))); // Щ → SHCH, first unit
    assert_eq!(
        code_point(lookup_glyph(&font, u16::from(b'7'))),
        Some(FALLBACK_CODE_POINT)
    );
}

#[test]
fn a_missing_glyph_with_no_fallback_is_none_and_measures_nothing() {
    let font = font(&[(0x20, 4), (0x41, 6)], &[(0x41, 0x41, -1)]);
    assert_eq!(lookup_glyph(&font, u16::from(b'7')), None);
    assert_eq!(lookup_glyph(&font, 0x042a), None);
    // The missing 7 neither adds width nor breaks the A–A kerning.
    assert_eq!(measure_text_line_str(&font, "A7A"), 6.0 - 1.0 + 6.0);
    assert_eq!(measure_text_line_str(&font, "A~A"), 6.0 + 4.0 + 6.0);
}

#[test]
fn kerning_keys_are_signed_like_typescripts() {
    // Code points from U+8000 make `(prev << 16) | next` negative.
    let font = font(&[(0x9000, 10), (0x41, 6)], &[(0x9000, 0x41, -3), (0x41, 0x9000, 2)]);
    assert!(crate::fonts::kerning_key(0x9000, 0x41) < 0);
    assert_eq!(
        measure_text_line(&font, &[0x9000, 0x41, 0x9000]),
        10.0 - 3.0 + 6.0 + 2.0 + 10.0
    );
}

#[test]
fn an_empty_string_is_one_empty_line() {
    let font = uppercase_font();
    assert_eq!(transliterate_for_font_str(&font, ""), "");
    assert_eq!(measure_text_line_str(&font, ""), 0.0);
    let lines = layout_text_str(&font, "", 100.0, 40.0, 0.0, true, 1.0);
    assert_eq!(
        lines,
        vec![TextLineLayout {
            text: String::new(),
            width: 0.0,
            x: 50.0,
            y: 15.0
        }]
    );
}

#[test]
fn wraps_at_spaces_not_tildes_and_breaks_at_bars() {
    // The synthetic font of formatsUi.test.ts: "A~A" = 6 + 4 + 6 = 16 fits, the next "A" wraps, "|A" breaks.
    let font = font(&[(0x20, 4), (0x41, 6)], &[]);
    let lines = layout_text_str(&font, "A~A A|A", 16.0, 40.0, 4.0, true, 1.0);
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["A~A", "A", "A"]);
    assert_eq!(
        lines.iter().map(|line| (line.x, line.y)).collect::<Vec<_>>(),
        [(0.0, 0.0), (0.0, 10.0), (0.0, 20.0)]
    );
    // Without wrapping, or with a box no wider than zero, only `|` breaks.
    for (box_width, wrap) in [(16.0, false), (0.0, true), (-5.0, true)] {
        let lines = layout_text_str(&font, "A~A A|A", box_width, 40.0, 4.0, wrap, 1.0);
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["A~A A", "A"]);
    }
    // A word wider than the box still gets its own line; the empty word between two spaces starts the next line, so
    // the following word does not get a leading space.
    let lines = layout_text_str(&font, "AAAA  A", 10.0, 0.0, 4.0, true, 1.0);
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["AAAA", "A"]);
    // Within a line, both spaces are kept.
    let lines = layout_text_str(&font, "AA  A", 100.0, 0.0, 4.0, true, 1.0);
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["AA  A"]);
}

#[test]
fn scale_divides_the_wrap_width_and_multiplies_widths_and_line_height() {
    let font = font(&[(0x20, 4), (0x41, 6)], &[]);
    // At scale 2 the 32-wide box fits 16 font units, as at scale 1 in a 16-wide box.
    let lines = layout_text_str(&font, "A~A A", 32.0, 100.0, 4.0, true, 2.0);
    assert_eq!(
        lines.iter().map(|line| (line.width, line.y)).collect::<Vec<_>>(),
        [(32.0, 0.0), (12.0, 20.0)]
    );
    // A scale of 0 wraps as 1 but flattens every width and the line height to 0; a negative scale wraps as 1 too.
    let lines = layout_text_str(&font, "A~A A", 16.0, 30.0, 0.0, true, 0.0);
    assert_eq!(
        lines
            .iter()
            .map(|line| (line.width, line.x, line.y))
            .collect::<Vec<_>>(),
        [(0.0, 8.0, 15.0), (0.0, 8.0, 15.0)]
    );
    let lines = layout_text_str(&font, "A~A A", 16.0, 30.0, 4.0, true, -1.0);
    assert_eq!(
        lines.iter().map(|line| (line.width, line.y)).collect::<Vec<_>>(),
        [(-16.0, 0.0), (-6.0, -10.0)]
    );
}

#[test]
fn justify_is_truncated_clamped_and_nan_aligns_right_and_bottom() {
    let font = font(&[(0x41, 6)], &[]);
    let place = |justify: f64| {
        let lines = layout_text_str(&font, "AA|A", 100.0, 50.0, justify, false, 1.0);
        lines.iter().map(|line| (line.x, line.y)).collect::<Vec<_>>()
    };
    // Lines of widths 12 and 6, 20 units tall in all.
    assert_eq!(place(0.0), [(44.0, 15.0), (47.0, 25.0)]);
    assert_eq!(place(1.0), [(0.0, 15.0), (0.0, 25.0)]);
    assert_eq!(place(2.0), [(88.0, 15.0), (94.0, 25.0)]);
    assert_eq!(place(3.0), [(44.0, 0.0), (47.0, 10.0)]);
    assert_eq!(place(4.0), [(0.0, 0.0), (0.0, 10.0)]);
    assert_eq!(place(5.0), [(88.0, 0.0), (94.0, 10.0)]);
    assert_eq!(place(6.0), [(44.0, 30.0), (47.0, 40.0)]);
    assert_eq!(place(7.0), [(0.0, 30.0), (0.0, 40.0)]);
    assert_eq!(place(8.0), [(88.0, 30.0), (94.0, 40.0)]);
    assert_eq!(place(4.9), place(4.0));
    assert_eq!(place(-0.5), place(0.0));
    assert_eq!(place(-3.0), place(0.0));
    assert_eq!(place(9.0), place(8.0));
    assert_eq!(place(f64::INFINITY), place(8.0));
    assert_eq!(place(f64::NEG_INFINITY), place(0.0));
    assert_eq!(place(f64::NAN), place(8.0));
}
