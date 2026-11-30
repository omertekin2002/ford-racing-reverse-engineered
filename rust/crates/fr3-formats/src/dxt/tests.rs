//! Synthetic archives and blocks: what `engine/tests/dxt.test.ts` covers, plus malformed input.

use super::*;

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn header(palette_counts: [u32; 3], count: u32) -> Vec<u8> {
    let mut bytes = words(&palette_counts);
    bytes.resize(bytes.len() + palette_counts[0] as usize * 1024, 0x11);
    bytes.resize(bytes.len() + palette_counts[1] as usize * 64, 0x22);
    bytes.resize(bytes.len() + palette_counts[2] as usize * 1024, 0x33);
    // The name byte count, left stale by some mod tools, is ignored.
    bytes.extend(words(&[count, 0xdead_beef]));
    bytes
}

fn raw_name(name: &str) -> Vec<u8> {
    let mut raw = name.as_bytes().to_vec();
    raw.push(0);
    raw
}

fn reference(name: &str, flags: u32) -> Vec<u8> {
    let raw = raw_name(name);
    let mut bytes = words(&[flags, raw.len() as u32]);
    bytes.extend(raw);
    bytes
}

/// Like `makeRecord` in `engine/tests/dxt.test.ts`, with a scalar of 1.5, palette selector 7 and colour metadata 9.
fn record(name: &str, flags: u32, format_class: u32, extra_mips: u32, size: (u32, u32), payload: &[u8]) -> Vec<u8> {
    let raw = raw_name(name);
    let mut bytes = words(&[flags, raw.len() as u32]);
    bytes.extend(raw);
    bytes.extend(words(&[
        format_class,
        extra_mips,
        1.5f32.to_bits(),
        size.0,
        size.1,
        7,
        9,
    ]));
    bytes.extend_from_slice(payload);
    bytes
}

fn archive(declared: u32, records: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = header([0, 0, 0], declared);
    bytes.extend(records.concat());
    bytes
}

fn texture<'a>(record: &'a TextureRecord<'a>) -> &'a Texture<'a> {
    match record {
        TextureRecord::Texture(texture) => texture,
        TextureRecord::Reference { name, .. } => panic!("{name} is a reference"),
    }
}

fn summary(parsed: &TextureArchive<'_>) -> Vec<(String, u32, Storage, usize)> {
    parsed
        .textures
        .iter()
        .map(|record| {
            let texture = texture(record);
            (
                texture.name.to_owned(),
                texture.format_class,
                texture.storage,
                texture.mips.len(),
            )
        })
        .collect()
}

/// The archive from `engine/tests/dxt.test.ts`: class 1 24-bit RGB with a mip, class 5 DXT1, the SHADOW_HDR case
/// (class 3 without flag 0x10 but 32-bit pixels), a normal record after it, and one valid record past the declared
/// count of four.
fn typescript_test_archive() -> Vec<u8> {
    archive(
        4,
        &[
            record("RGB24", 0x1390, 1, 1, (4, 4), &[0x42; 60]),
            record("SNOW_CLASS5", 0x1180, 5, 0, (4, 4), &[0x11; 8]),
            record("SHADOW_HDR", 0x5384, 3, 0, (4, 4), &[0x80; 64]),
            record("AFTER_HDR", 0x12f4, 3, 0, (4, 4), &[0x20; 64]),
            record("CAP_LOGO", 0x0100_1a84, 3, 0, (4, 4), &[0x33; 16]),
        ],
    )
}

#[test]
fn parses_the_typescript_test_archive() {
    let bytes = typescript_test_archive();
    let parsed = parse_textures_dxt(&bytes).unwrap();
    assert_eq!(
        summary(&parsed),
        [
            ("RGB24".to_owned(), 1, Storage::R8G8B8, 2),
            ("SNOW_CLASS5".to_owned(), 5, Storage::Dxt1, 1),
            ("SHADOW_HDR".to_owned(), 3, Storage::A8R8G8B8, 1),
            ("AFTER_HDR".to_owned(), 3, Storage::A8R8G8B8, 1),
            ("CAP_LOGO".to_owned(), 3, Storage::Dxt3, 1),
        ]
    );
    let first = texture(&parsed.textures[0]);
    assert_eq!(
        (first.flags, first.scalar, first.palette_selector, first.color_metadata),
        (0x1390, 1.5, 7, 9)
    );
    assert_eq!(
        first
            .mips
            .iter()
            .map(|mip| (mip.width, mip.height, mip.data.len()))
            .collect::<Vec<_>>(),
        [(4, 4, 48), (2, 2, 12)]
    );
    assert_eq!(parsed.textures[4].flags(), 0x0100_1a84);

    for record in &parsed.textures {
        let texture = texture(record);
        for (level, mip) in texture.mips.iter().enumerate() {
            let rgba = decode_texture_mip(texture, level).unwrap();
            assert_eq!(rgba.len(), (mip.width * mip.height * 4) as usize);
        }
        assert_eq!(
            decode_texture_mip(texture, texture.mips.len()),
            Err(Error::MissingMip {
                level: texture.mips.len(),
                name: texture.name.to_owned()
            })
        );
    }

    // Genuine trailing garbage is still rejected.
    let trailing_start = bytes.len() - 16 - (8 + 9 + 28);
    for garbage in [&[1, 2, 3, 4, 5][..], &[0; 32]] {
        let mut corrupt = bytes.clone();
        corrupt.extend_from_slice(garbage);
        assert_eq!(
            parse_textures_dxt(&corrupt),
            Err(Error::TrailingBytes { offset: trailing_start })
        );
    }
}

#[test]
fn reads_palettes_and_references() {
    let mut bytes = header([2, 1, 1], 2);
    bytes.extend(reference("REF", 0x0001));
    bytes.extend(record("TEX", 0x10, 2, 0, (1, 1), &[1, 2, 3, 4]));
    let parsed = parse_textures_dxt(&bytes).unwrap();
    assert_eq!(parsed.palettes256, [[0x11; 1024]; 2]);
    assert_eq!(parsed.palettes16, [[0x22; 64]]);
    assert_eq!(parsed.supplementary_palettes256, [[0x33; 1024]]);
    assert_eq!(parsed.textures[0], TextureRecord::Reference { name: "REF", flags: 1 });
    let tex = texture(&parsed.textures[1]);
    assert_eq!(tex.storage, Storage::A8R8G8B8);
    assert_eq!(
        tex.mips,
        [Mip {
            width: 1,
            height: 1,
            data: &[1, 2, 3, 4]
        }]
    );
    assert_eq!(decode_texture_mip(tex, 0).unwrap(), [1, 2, 3, 251]);
}

#[test]
fn flag_0x10_and_format_class_pick_the_storage() {
    let bytes = archive(
        4,
        &[
            record("A", 0x10, 5, 0, (1, 1), &[0; 3]),
            record("B", 0x10, 2, 0, (1, 1), &[0; 4]),
            record("C", 0, 2, 0, (4, 4), &[0; 8]),
            record("D", 0, 1, 0, (4, 4), &[0; 8]),
        ],
    );
    let storages: Vec<_> = summary(&parse_textures_dxt(&bytes).unwrap())
        .into_iter()
        .map(|t| t.2)
        .collect();
    assert_eq!(
        storages,
        [Storage::R8G8B8, Storage::A8R8G8B8, Storage::Dxt1, Storage::Dxt1]
    );
}

#[test]
fn missing_flag_fallback_needs_the_uncompressed_size_to_fit() {
    // A last record whose compressed size ends at EOF stays compressed...
    let compressed = archive(1, &[record("X", 0, 3, 0, (4, 4), &[0; 16])]);
    assert_eq!(summary(&parse_textures_dxt(&compressed).unwrap())[0].2, Storage::Dxt3);
    // ...one whose uncompressed size does falls back...
    let uncompressed = archive(1, &[record("X", 0, 1, 0, (4, 4), &[0; 48])]);
    assert_eq!(
        summary(&parse_textures_dxt(&uncompressed).unwrap())[0].2,
        Storage::R8G8B8
    );
    // ...and when neither fits it stays compressed and the leftover bytes are rejected as trailing.
    let neither = archive(1, &[record("X", 0, 3, 0, (4, 4), &[0; 20])]);
    assert!(matches!(parse_textures_dxt(&neither), Err(Error::TrailingBytes { .. })));
    // More than 16 extra mips disables the fallback, so the record reads as DXT3 and fails at its 2×2 level.
    let many_mips = archive(1, &[record("X", 0, 3, 17, (4, 4), &[0; 64])]);
    assert!(matches!(
        parse_textures_dxt(&many_mips),
        Err(Error::InvalidMipDimensions { .. })
    ));
    // A record before the last one is only "ended" by a plausible next record, never by EOF: this one stays DXT3,
    // and the second declared record starts in its leftover zeros, with an empty name.
    let not_last = archive(2, &[record("X", 0, 3, 0, (4, 4), &[0; 64])]);
    assert_eq!(parse_textures_dxt(&not_last), Err(Error::InvalidName { record: 1 }));
}

#[test]
fn trailing_records_need_printable_names() {
    let valid = record("LOGO", 0, 3, 0, (4, 4), &[0; 16]);
    let mut bytes = archive(1, &[valid.clone(), valid.clone()]);
    assert_eq!(parse_textures_dxt(&bytes).unwrap().textures.len(), 2);
    let tab = bytes.len() - valid.len() + 8;
    bytes[tab] = b'\t';
    assert!(matches!(parse_textures_dxt(&bytes), Err(Error::TrailingBytes { .. })));
    // A declared record may have one.
    let declared = archive(1, &[record("TAB\tNAME", 0, 3, 0, (4, 4), &[0; 16])]);
    assert_eq!(parse_textures_dxt(&declared).unwrap().textures[0].name(), "TAB\tNAME");
}

#[test]
fn every_truncation_is_an_error() {
    let mut bytes = header([1, 1, 1], 3);
    bytes.extend(reference("REF", 1));
    bytes.extend(record("DXT", 0x1180, 5, 1, (8, 8), &[0x55; 40]));
    bytes.extend(record("RGB", 0x10, 1, 0, (2, 2), &[0x66; 12]));
    assert_eq!(parse_textures_dxt(&bytes).unwrap().textures.len(), 3);
    for len in 0..bytes.len() {
        match parse_textures_dxt(&bytes[..len]) {
            Err(Error::Truncated { offset, need }) => assert!(offset as u128 + need > len as u128, "at {len}"),
            other => panic!("a {len}-byte prefix parsed as {other:?}"),
        }
    }
}

#[test]
fn huge_counts_and_sizes_are_truncation_errors() {
    let palettes = words(&[u32::MAX, 0, 0, 0, 0]);
    assert_eq!(
        parse_textures_dxt(&palettes),
        Err(Error::Truncated {
            offset: 12,
            need: u128::from(u32::MAX) * 1024
        })
    );
    let records = archive(u32::MAX, &[reference("R", 1)]);
    assert!(matches!(parse_textures_dxt(&records), Err(Error::Truncated { .. })));
    let name = archive(1, &[words(&[0, u32::MAX])]);
    assert!(matches!(
        parse_textures_dxt(&name),
        Err(Error::Truncated { need: 0xffff_ffff, .. })
    ));
    let pixels = archive(1, &[record("BIG", 0x10, 2, 0, (u32::MAX, u32::MAX), &[])]);
    let need = u128::from(u32::MAX) * u128::from(u32::MAX) * 4;
    assert!(matches!(parse_textures_dxt(&pixels), Err(Error::Truncated { need: n, .. }) if n == need));
}

#[test]
fn rejects_invalid_names() {
    let name_record = |name: &[u8]| {
        let mut bytes = words(&[1, name.len() as u32]);
        bytes.extend_from_slice(name);
        archive(1, &[bytes])
    };
    for name in [&b""[..], b"NO_NUL", b"IN\0NER\0", b"\xff\xfe\0"] {
        assert_eq!(
            parse_textures_dxt(&name_record(name)),
            Err(Error::InvalidName { record: 0 }),
            "{name:?}"
        );
    }
    // A lone NUL is an empty name, which TypeScript accepts outside trailing records.
    assert_eq!(parse_textures_dxt(&name_record(b"\0")).unwrap().textures[0].name(), "");
    // TextDecoder drops a byte order mark.
    let bom = name_record(b"\xef\xbb\xbfBOM\0");
    assert_eq!(parse_textures_dxt(&bom).unwrap().textures[0].name(), "BOM");
}

#[test]
fn rejects_unsupported_classes() {
    for class in [0, 4, 6, u32::MAX] {
        let bytes = archive(1, &[record("CLS", 0x10, class, 0, (1, 1), &[0; 4])]);
        assert_eq!(
            parse_textures_dxt(&bytes),
            Err(Error::UnsupportedClass {
                class,
                name: "CLS".to_owned()
            })
        );
    }
}

#[test]
fn rejects_invalid_mip_dimensions() {
    let invalid = |width, height, name: &str| Error::InvalidMipDimensions {
        width,
        height,
        name: name.to_owned(),
    };
    let parse = |bytes: Vec<u8>| parse_textures_dxt(&bytes).unwrap_err();
    // Zero-sized level 0, uncompressed and compressed.
    assert_eq!(
        parse(archive(1, &[record("Z", 0x10, 2, 0, (0, 4), &[])])),
        invalid(0, 4, "Z")
    );
    assert_eq!(
        parse(archive(1, &[record("Z", 0, 2, 0, (4, 0), &[])])),
        invalid(4, 0, "Z")
    );
    // A compressed level that isn't whole blocks (and whose uncompressed size doesn't fit either).
    assert_eq!(
        parse(archive(1, &[record("P", 0, 2, 0, (6, 4), &[])])),
        invalid(6, 4, "P")
    );
    // A mip chain that shrinks past whole blocks, or to zero.
    assert_eq!(
        parse(archive(1, &[record("C", 0x1000, 3, 2, (8, 8), &[0; 80])])),
        invalid(2, 2, "C")
    );
    assert_eq!(
        parse(archive(1, &[record("C", 0x10, 3, 3, (4, 1), &[0; 16])])),
        invalid(2, 0, "C")
    );
}

#[test]
fn decodes_uncompressed_storages() {
    assert_eq!(
        decode_r8g8b8(&[0x5d, 0x7a, 0x97, 0xb2, 0x09, 0x0c]).unwrap(),
        [0x5d, 0x7a, 0x97, 255, 0xb2, 0x09, 0x0c, 255]
    );
    assert_eq!(decode_r8g8b8(&[1, 2]), Err(Error::InvalidPayloadSize("R8G8B8")));
    assert_eq!(
        decode_r8g8b8t8(&[0x97, 0xa8, 0xbd, 0xff, 0x10, 0x20, 0x30, 0x00]).unwrap(),
        [0x97, 0xa8, 0xbd, 0, 0x10, 0x20, 0x30, 255]
    );
    assert_eq!(decode_r8g8b8t8(&[1, 2, 3]), Err(Error::InvalidPayloadSize("R8G8B8T8")));
    assert_eq!(decode_a8r8g8b8(&[1, 2, 3, 4]).unwrap(), [3, 2, 1, 4]);
    assert_eq!(
        decode_a8r8g8b8(&[1, 2, 3, 4, 5]),
        Err(Error::InvalidPayloadSize("A8R8G8B8"))
    );
    assert_eq!(decode_r8g8b8(&[]).unwrap(), []);
    assert_eq!(
        Error::InvalidPayloadSize("R8G8B8").to_string(),
        "Invalid R8G8B8 payload size"
    );
}

/// A colour block whose four texels per row pick palette entries 0, 1, 2 and 3.
fn color_block(color0: u16, color1: u16) -> Vec<u8> {
    let mut block = color0.to_le_bytes().to_vec();
    block.extend(color1.to_le_bytes());
    block.extend(0xe4e4_e4e4u32.to_le_bytes());
    block
}

fn rows_of(entries: [[u8; 4]; 4]) -> Vec<u8> {
    entries.concat().repeat(4)
}

#[test]
fn decodes_dxt1_four_colour_blocks_with_truncated_interpolation() {
    // 0x0841 expands to (8, 8, 8); the thirds 16/3 and 8/3 truncate to 5 and 2, as a Uint8Array store does.
    let rgba = decode_dxt1(&color_block(0x0841, 0), 4, 4).unwrap();
    assert_eq!(
        rgba,
        rows_of([[8, 8, 8, 255], [0, 0, 0, 255], [5, 5, 5, 255], [2, 2, 2, 255]])
    );
    let rgba = decode_dxt1(&color_block(0xf800, 0x001f), 4, 4).unwrap();
    assert_eq!(
        rgba,
        rows_of([[255, 0, 0, 255], [0, 0, 255, 255], [170, 0, 85, 255], [85, 0, 170, 255]])
    );
}

#[test]
fn decodes_dxt1_three_colour_blocks_with_transparent_black() {
    for (color0, color1) in [(0, 0x0841), (0x0841, 0x0841)] {
        let rgba = decode_dxt1(&color_block(color0, color1), 4, 4).unwrap();
        let expand = |color: u16| if color == 0 { [0, 0, 0, 255] } else { [8, 8, 8, 255] };
        let middle = if color0 == color1 {
            [8, 8, 8, 255]
        } else {
            [4, 4, 4, 255]
        };
        assert_eq!(rgba, rows_of([expand(color0), expand(color1), middle, [0, 0, 0, 0]]));
    }
}

#[test]
fn decodes_dxt3_explicit_alpha_without_the_three_colour_mode() {
    let mut block = vec![0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe];
    block.extend(color_block(0, 0x0841));
    let rgba = decode_dxt3(&block, 4, 4).unwrap();
    let colors = [[0, 0, 0], [8, 8, 8], [2, 2, 2], [5, 5, 5]];
    let expected: Vec<u8> = (0..16u8)
        .flat_map(|texel| {
            let [r, g, b] = colors[usize::from(texel % 4)];
            [r, g, b, texel * 17]
        })
        .collect();
    assert_eq!(rgba, expected);
}

#[test]
fn crops_edge_blocks_and_checks_sizes() {
    let rgba = decode_dxt1(&color_block(0xf800, 0x001f), 2, 1).unwrap();
    assert_eq!(rgba, [255, 0, 0, 255, 0, 0, 255, 255]);
    let blocks = [color_block(0xf800, 0), color_block(0x001f, 0)].concat().repeat(2);
    let rgba = decode_dxt1(&blocks, 5, 5).unwrap();
    assert_eq!(rgba.len(), 5 * 5 * 4);
    // Column 4 comes from the second block in each block row.
    assert_eq!(rgba[4 * 4..4 * 4 + 4], [0, 0, 255, 255]);
    assert_eq!(rgba[(4 * 5 + 4) * 4..(4 * 5 + 4) * 4 + 4], [0, 0, 255, 255]);

    assert_eq!(decode_dxt1(&[0; 8], 0, 4), Err(Error::InvalidDxtDimensions));
    assert_eq!(
        decode_dxt1(&[0; 8], u32::MAX, u32::MAX),
        Err(Error::InvalidDxtDimensions)
    );
    assert_eq!(decode_dxt1(&[0; 16], 4, 4), Err(Error::InvalidPayloadSize("DXT")));
    assert_eq!(decode_dxt3(&[0; 8], 4, 4), Err(Error::InvalidPayloadSize("DXT")));
}

#[test]
fn error_messages_match_typescript() {
    assert_eq!(
        Error::Truncated { offset: 3, need: 4 }.to_string(),
        "Truncated textures.DXT at 3 (need 4 bytes)"
    );
    assert_eq!(
        Error::InvalidName { record: 2 }.to_string(),
        "Invalid textures.DXT name at record 2"
    );
    assert_eq!(
        Error::TrailingBytes { offset: 9 }.to_string(),
        "Trailing textures.DXT bytes at 9"
    );
    let mip = Error::InvalidMipDimensions {
        width: 6,
        height: 4,
        name: "P".to_owned(),
    };
    assert_eq!(mip.to_string(), "Invalid mip dimensions 6x4 for P");
}

#[test]
fn plausible_records_have_a_printable_name_and_sane_header() {
    let plausible = |bytes: &[u8]| is_plausible_record_at(bytes, 0);
    assert!(plausible(&reference("REF", 1)));
    assert!(plausible(&record("TEX", 0, 3, 16, (8192, 8192), &[])));
    assert!(plausible(&record("TEX", 0x10, 5, 0, (1, 1), &[])));
    for bad in [
        record("TEX", 0, 3, 17, (4, 4), &[]),
        record("TEX", 0, 3, 0, (8193, 4), &[]),
        record("TEX", 0, 3, 0, (4, 8193), &[]),
        record("TEX", 0, 3, 0, (0, 4), &[]),
        record("TEX", 0, 3, 0, (4, 0), &[]),
        record("TEX", 0, 4, 0, (4, 4), &[]),
        record("TAB\t", 0, 3, 0, (4, 4), &[]),
        record("", 0, 3, 0, (4, 4), &[]),
        reference(&"N".repeat(256), 1),
    ] {
        assert!(!plausible(&bad), "{bad:?}");
    }
    assert!(plausible(&reference(&"N".repeat(255), 1)));
    // Every field must be in the archive.
    let whole = record("TEX", 0, 3, 0, (4, 4), &[]);
    assert!(plausible(&whole));
    for len in 0..whole.len() {
        assert!(!plausible(&whole[..len]), "a {len}-byte prefix");
    }
    assert!(!is_plausible_record_at(&whole, whole.len()));
}
