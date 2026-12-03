//! Synthetic fonts: every rejection, kerning (which the game's fonts lack), repeated code points, the atlas grid and
//! its fallback, and offsets that would wrap in 32-bit arithmetic. Error messages are the ones `fonts.ts` throws for
//! the same bytes.

use super::*;

/// A 172-byte descriptor for a 4x4-cell font.
fn descriptor(name: &[u8], glyphs: u32, kernings: u32, kerning_offset: u32, glyph_offset: u32) -> Vec<u8> {
    let mut record = vec![0; DESCRIPTOR_BYTES];
    record[..name.len()].copy_from_slice(name);
    let words = [
        1,
        glyphs,
        4,
        4,
        12,
        6,
        0,
        kernings,
        400f32.to_bits(),
        kerning_offset,
        glyph_offset,
    ];
    for (index, word) in words.into_iter().enumerate() {
        record[0x80 + index * 4..][..4].copy_from_slice(&word.to_le_bytes());
    }
    record
}

/// A glyph header and its coverage.
fn glyph(code_point: u32, width: u32, height: u32, bearings: [i32; 3], coverage: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in [code_point, width, height] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for bearing in bearings {
        bytes.extend_from_slice(&bearing.to_le_bytes());
    }
    bytes.extend_from_slice(coverage);
    bytes
}

fn kerning(left: u16, right: u16, adjustment: i32) -> Vec<u8> {
    [&left.to_le_bytes()[..], &right.to_le_bytes(), &adjustment.to_le_bytes()].concat()
}

/// Test inputs live for the whole test run, so parsed fonts can outlive the statement that built their bytes.
fn leak(bytes: Vec<u8>) -> &'static [u8] {
    bytes.leak()
}

fn error(base: &[u8], data: &[u8]) -> String {
    parse_fonts(base, data).unwrap_err().to_string()
}

#[test]
fn fontbase_sizes_other_than_a_nonzero_multiple_of_172_are_rejected() {
    for len in [0, 1, 171, 173, 343] {
        assert_eq!(
            parse_font_base(&vec![0; len]).unwrap_err().to_string(),
            format!("Invalid fontbase.dat size {len} (not a multiple of 172)")
        );
        assert_eq!(
            error(&vec![0; len], &[]),
            format!("Invalid fontbase.dat size {len} (not a multiple of 172)")
        );
    }
}

#[test]
fn descriptors_read_every_field_and_decode_the_name_up_to_its_nul_as_windows_1252() {
    let mut base = descriptor(b"Arial\0junk", 0, 0, 0, 0);
    base.extend(descriptor(&[b'F', 0x80, 0xe9], 7, 2, 0x1234, 0xffff_ffff));
    base.extend(descriptor(&[b'x'; 128], 0, 0, 0, 0));
    let descriptors = parse_font_base(&base).unwrap();
    assert_eq!(descriptors.len(), 3);
    assert_eq!(
        descriptors[1],
        FontDescriptor {
            index: 1,
            name: Cow::Owned("F\u{20ac}\u{e9}".to_owned()),
            raster_mode: 1,
            glyph_count: 7,
            cell_width: 4,
            cell_height: 4,
            requested_height: 12,
            requested_width: 6,
            italic: 0,
            kerning_count: 2,
            weight: 400.0,
            kerning_offset: 0x1234,
            glyph_offset: 0xffff_ffff,
        }
    );
    assert_eq!(descriptors[0].name, "Arial");
    // A name with no NUL takes all 128 bytes.
    assert_eq!(descriptors[2].name, "x".repeat(128));
}

#[test]
fn glyphs_read_their_metrics_and_coverage_and_the_space_has_none() {
    let mut data = vec![0xaa; 3];
    data.extend(glyph(0x20, 3, 5, [1, 2, 3], &[]));
    data.extend(glyph(0x41, 2, 3, [-1, 2, i32::MAX], &[1, 2, 3, 4, 5, 6]));
    let fonts = parse_fonts(leak(descriptor(b"F", 2, 0, 0, 3)), &data).unwrap();
    let font = &fonts[0];
    assert_eq!(font.glyphs.len(), 2);
    let space = font.glyph(0x20).unwrap();
    assert_eq!(
        (space.width, space.height, space.advance, space.coverage),
        (3, 5, 6, &[][..])
    );
    let a = font.glyph(0x41).unwrap();
    assert_eq!(a.coverage, [1, 2, 3, 4, 5, 6]);
    // TypeScript adds in doubles, so the advance does not wrap.
    assert_eq!(a.advance, i64::from(i32::MAX) + 1);
    assert_eq!((a.left_bearing, a.body_width, a.right_bearing), (-1, 2, i32::MAX));
    assert!(font.glyph(0x42).is_none() && font.kerning.is_empty() && font.kerning_map.is_empty());
}

#[test]
fn a_repeated_code_point_keeps_its_first_position_and_maps_to_its_last_glyph() {
    let mut data = glyph(0x41, 1, 1, [0, 1, 0], &[10]);
    data.extend(glyph(0x42, 1, 1, [0, 1, 0], &[20]));
    data.extend(glyph(0x41, 1, 1, [0, 2, 0], &[30]));
    let font = &parse_fonts(leak(descriptor(b"F", 3, 0, 0, 0)), &data).unwrap()[0];
    assert_eq!(font.glyphs.len(), 3);
    assert_eq!(font.glyph_map.iter().collect::<Vec<_>>(), [(&0x41, &2), (&0x42, &1)]);
    assert_eq!(font.glyph(0x41).unwrap().coverage, [30]);

    let atlas = build_font_atlas(font).unwrap();
    let cells: Vec<_> = atlas
        .glyphs
        .values()
        .map(|m| (m.code_point, m.glyph, m.cell_x, m.cell_y))
        .collect();
    assert_eq!(cells, [(0x41, 2, 0, 4), (0x42, 1, 4, 0)]);
    // No U+25A1, so the fallback is the first code point's metrics: its last glyph's.
    assert_eq!(atlas.fallback.map(|m| m.glyph), Some(2));
}

#[test]
fn kerning_pairs_are_read_with_typescripts_signed_32_bit_keys() {
    let mut data = kerning(0x41, 0x56, -2);
    data.extend(kerning(0x8000, 0x41, 3));
    data.extend(kerning(0x41, 0x56, -5));
    let font = &parse_fonts(leak(descriptor(b"F", 0, 3, 0, 0)), &data).unwrap()[0];
    assert_eq!(
        font.kerning,
        [
            KerningPair {
                left: 0x41,
                right: 0x56,
                adjustment: -2
            },
            KerningPair {
                left: 0x8000,
                right: 0x41,
                adjustment: 3
            },
            KerningPair {
                left: 0x41,
                right: 0x56,
                adjustment: -5
            },
        ]
    );
    // `0x8000 << 16` is negative in JavaScript's 32-bit arithmetic.
    assert_eq!(kerning_key(0x8000, 0x41), -2_147_483_583);
    assert_eq!(
        font.kerning_map.iter().collect::<Vec<_>>(),
        [(&0x0041_0056, &-5), (&-2_147_483_583, &3)]
    );
    assert_eq!(
        (font.kerning_adjustment(0x41, 0x56), font.kerning_adjustment(0x56, 0x41)),
        (Some(-5), None)
    );
}

#[test]
fn truncated_glyphs_and_kerning_pairs_are_rejected_with_typescripts_messages() {
    let a = glyph(0x41, 2, 2, [0, 2, 0], &[1, 2, 3, 4]);
    // A header one byte short, in the second font.
    let mut base = descriptor(b"F", 1, 0, 0, 0);
    base.extend(descriptor(b"G", 2, 0, 0, 0));
    assert_eq!(error(&base, &a), "Truncated glyph header in font 1 glyph 1 at 28");
    assert_eq!(
        error(&descriptor(b"F", 1, 0, 0, 0), &a[..23]),
        "Truncated glyph header in font 0 glyph 0 at 0"
    );
    // Coverage one byte short, named by its lowercase hex code point.
    let euro = glyph(0x20ac, 2, 2, [0, 2, 0], &[1, 2, 3]);
    assert_eq!(
        error(&descriptor(b"F", 1, 0, 0, 0), &euro),
        "Truncated glyph bitmap in font 0 U+20ac at 24"
    );
    // A kerning pair one byte short.
    let pair = kerning(1, 2, 3);
    assert_eq!(
        error(&descriptor(b"F", 0, 1, 1, 0), &pair),
        "Truncated kerning pair in font 0 at 1"
    );
}

#[test]
fn offsets_and_sizes_near_the_32_bit_limit_do_not_wrap() {
    let data = glyph(0x41, u32::MAX, u32::MAX, [0, 0, 0], &[]);
    assert_eq!(
        error(&descriptor(b"F", 1, 0, 0, u32::MAX), &data),
        "Truncated glyph header in font 0 glyph 0 at 4294967295"
    );
    assert_eq!(
        error(&descriptor(b"F", 1, 0, 0, 0), &data),
        "Truncated glyph bitmap in font 0 U+41 at 24"
    );
    assert_eq!(
        error(&descriptor(b"F", 0, 1, u32::MAX - 3, 0), &data),
        "Truncated kerning pair in font 0 at 4294967292"
    );
    // A huge count fails on the first glyph past the data instead of allocating for the count.
    assert_eq!(
        error(&descriptor(b"F", u32::MAX, 0, 0, 0), &glyph(0x20, 0, 0, [0, 0, 0], &[])),
        "Truncated glyph header in font 0 glyph 1 at 24"
    );
}

#[test]
fn the_atlas_lays_glyphs_out_in_a_square_grid_padded_to_powers_of_two() {
    // Three 4x4 cells: two columns, two rows, an 8x8 atlas.
    let mut data = glyph(0x20, 4, 4, [0, 4, 0], &[]);
    data.extend(glyph(0x41, 2, 3, [0, 2, 0], &[1, 2, 3, 4, 5, 6]));
    data.extend(glyph(FALLBACK_CODE_POINT, 1, 1, [0, 1, 0], &[9]));
    let font = &parse_fonts(leak(descriptor(b"F", 3, 0, 0, 0)), &data).unwrap()[0];
    let atlas = build_font_atlas(font).unwrap();
    assert_eq!((atlas.width, atlas.height, atlas.rgba.len()), (8, 8, 256));

    let a = *atlas.glyphs.get(&0x41).unwrap();
    assert_eq!(
        a,
        AtlasGlyphMetrics {
            glyph: 1,
            code_point: 0x41,
            cell_x: 4,
            cell_y: 0,
            u0: 0.5,
            v0: 0.0,
            u1: 0.75,
            v1: 0.375
        }
    );
    let square = *atlas.glyphs.get(&FALLBACK_CODE_POINT).unwrap();
    assert_eq!(
        (square.cell_x, square.cell_y, square.u1, square.v1),
        (0, 4, 0.125, 0.625)
    );
    assert_eq!(atlas.fallback, Some(square));

    let pixel = |x: usize, y: usize| &atlas.rgba[(y * 8 + x) * 4..][..4];
    assert_eq!(pixel(4, 0), [255, 255, 255, 1]);
    assert_eq!(pixel(5, 2), [255, 255, 255, 6]);
    assert_eq!(pixel(0, 4), [255, 255, 255, 9]);
    // The space and everything outside a glyph stay transparent black.
    let drawn = atlas
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| **pixel != [0, 0, 0, 0])
        .count();
    assert_eq!(drawn, 7);
    assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
}

#[test]
fn glyphs_bigger_than_their_cell_are_clipped_but_keep_their_uvs() {
    let coverage: Vec<u8> = (1..=30).collect();
    let data = glyph(0x57, 6, 5, [0, 6, 0], &coverage);
    let font = &parse_fonts(leak(descriptor(b"F", 1, 0, 0, 0)), &data).unwrap()[0];
    let atlas = build_font_atlas(font).unwrap();
    assert_eq!((atlas.width, atlas.height), (4, 4));
    let alphas: Vec<u8> = atlas.rgba.as_chunks::<4>().0.iter().map(|pixel| pixel[3]).collect();
    assert_eq!(alphas, [1, 2, 3, 4, 7, 8, 9, 10, 13, 14, 15, 16, 19, 20, 21, 22]);
    let metrics = atlas.fallback.unwrap();
    assert_eq!((metrics.u1, metrics.v1), (1.5, 1.25));
}

#[test]
fn degenerate_fonts_build_atlases_as_typescript_does() {
    // No glyphs: one cell, no fallback.
    let empty = &parse_fonts(leak(descriptor(b"F", 0, 0, 0, 0)), &[]).unwrap()[0];
    let atlas = build_font_atlas(empty).unwrap();
    assert_eq!(
        (atlas.width, atlas.height, atlas.rgba, atlas.fallback),
        (4, 4, vec![0; 64], None)
    );

    // Zero-sized cells: a 1x1 atlas with every glyph at (0, 0) and nothing drawn.
    let mut base = descriptor(b"F", 2, 0, 0, 0);
    base[0x88..0x90].fill(0);
    let mut data = glyph(0x41, 1, 1, [0, 1, 0], &[5]);
    data.extend(glyph(0x42, 2, 1, [0, 2, 0], &[6, 7]));
    let font = &parse_fonts(&base, &data).unwrap()[0];
    let atlas = build_font_atlas(font).unwrap();
    assert_eq!((atlas.width, atlas.height, atlas.rgba.as_slice()), (1, 1, &[0; 4][..]));
    let b = atlas.glyphs.get(&0x42).unwrap();
    assert_eq!((b.cell_x, b.cell_y, b.u1, b.v1), (0, 0, 2.0, 1.0));
}

#[test]
fn atlases_typescript_could_never_build_are_an_error() {
    let mut base = descriptor(b"F", 1, 0, 0, 0);
    base[0x88..0x8c].copy_from_slice(&((1u32 << 30) + 1).to_le_bytes());
    let font = &parse_fonts(leak(base), leak(glyph(0x20, 0, 0, [0, 0, 0], &[]))).unwrap()[0];
    assert_eq!(
        build_font_atlas(font).unwrap_err(),
        Error::AtlasTooLarge {
            columns_width: (1 << 30) + 1,
            rows_height: 4
        }
    );
    assert_eq!(
        build_font_atlas(font).unwrap_err().to_string(),
        "Font atlas for 1073741825x4 pixels of cells is too large"
    );
}
