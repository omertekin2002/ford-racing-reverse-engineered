//! Synthetic collections: what `engine/tests/formatsUi.test.ts` covers, plus every rejection. Error messages are
//! the ones `parsePcg` throws for the same bytes.

use super::*;

/// An entry header and payload: the fields `parsePcg` reads, with the logical size, tiles and alpha flag fixed.
struct Graphic {
    palette: u32,
    encoding: u32,
    width: u32,
    height: u32,
    declared: u32,
    payload: Vec<u8>,
}

impl Graphic {
    fn dxt3(width: u32, height: u32, payload: Vec<u8>) -> Self {
        let declared = payload.len() as u32;
        Self {
            palette: 0,
            encoding: 1,
            width,
            height,
            declared,
            payload,
        }
    }

    fn raw(width: u32, height: u32, payload: Vec<u8>) -> Self {
        let declared = payload.len() as u32;
        Self {
            palette: 0,
            encoding: 0,
            width,
            height,
            declared,
            payload,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut header = [0u32; 32];
        header[0] = self.palette;
        header[1] = self.encoding;
        header[2] = self.width;
        header[3] = self.height;
        header[4] = self.width.wrapping_add(1);
        header[5] = self.height.wrapping_add(2);
        header[7] = 3;
        header[8] = 4;
        header[9] = 0xffff_fffd;
        header[10] = self.declared;
        let mut bytes: Vec<u8> = header.iter().flat_map(|word| word.to_le_bytes()).collect();
        bytes.extend_from_slice(&self.payload);
        bytes
    }
}

/// A collection with year 2004, creation meta 5 and reserved 6. Each directory entry is a relative offset and a
/// name of up to 12 bytes; `body` is everything from the payload base.
fn collection(directory: &[(u32, &[u8])], body: &[u8]) -> Vec<u8> {
    let mut bytes: Vec<u8> = [directory.len() as u32, 2004, 5, 6]
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    for (offset, name) in directory {
        bytes.extend(offset.to_le_bytes());
        let mut field = [0u8; 12];
        field[..name.len()].copy_from_slice(name);
        bytes.extend(field);
    }
    bytes.resize(bytes.len().next_multiple_of(128), 0xee);
    bytes.extend_from_slice(body);
    bytes
}

/// A 4×4 DXT3 block: opaque alpha, white `color0`, black `color1`, every selector 0.
fn white_block() -> Vec<u8> {
    let mut block = vec![0xff; 8];
    block.extend([0xff, 0xff, 0, 0, 0, 0, 0, 0]);
    block
}

/// Like `buildSyntheticPcg` in `engine/tests/formatsUi.test.ts`: a 4×4 DXT3 entry and a 2×2 raw one.
fn synthetic() -> Vec<u8> {
    let mut body = Graphic::dxt3(4, 4, white_block()).bytes();
    let mut raw = vec![0; 16];
    raw[..4].copy_from_slice(&[10, 20, 30, 55]);
    body.extend(Graphic::raw(2, 2, raw).bytes());
    collection(&[(0, b"dxtimg"), (144, b"rawimg")], &body)
}

fn error(bytes: &[u8]) -> String {
    parse_pcg(bytes).expect_err("parse_pcg should reject this").to_string()
}

#[test]
fn parses_and_decodes_the_typescript_synthetic_collection() {
    let bytes = synthetic();
    let pcg = parse_pcg(&bytes).unwrap();
    assert_eq!(
        (pcg.count, pcg.year, pcg.creation_meta, pcg.reserved, pcg.payload_base),
        (2, 2004, 5, 6, 128)
    );
    assert_eq!(pcg.entries.len(), 2);

    let dxt = find_pcg_entry(&pcg, "DXTIMG").unwrap();
    assert_eq!(
        (
            dxt.name.as_ref(),
            dxt.offset,
            dxt.span_size,
            dxt.encoding,
            dxt.encoding_selector
        ),
        ("dxtimg", 128, 144, PcgEncoding::Dxt3, 1)
    );
    assert_eq!(
        (
            dxt.stored_width,
            dxt.stored_height,
            dxt.logical_width,
            dxt.logical_height
        ),
        (4, 4, 5, 6)
    );
    assert_eq!((dxt.tile_columns, dxt.tile_rows, dxt.alpha_flag), (3, 4, true));
    assert_eq!((dxt.declared_payload_bytes, dxt.extra_bytes), (16, 0));
    assert!(matches!(dxt.name, Cow::Borrowed(_)));
    let rgba = decode_pcg_entry_rgba(dxt).unwrap();
    assert_eq!(rgba.len(), 64);
    assert_eq!(rgba[..4], [255, 255, 255, 255]);

    let raw = find_pcg_entry(&pcg, "rawimg").unwrap();
    assert_eq!(
        (raw.offset, raw.span_size, raw.encoding.as_str()),
        (272, 144, "raw-bgr-inva")
    );
    assert_eq!(raw.payload, &bytes[400..416]);
    let rgba = decode_pcg_entry_rgba(raw).unwrap();
    assert_eq!(rgba[..8], [30, 20, 10, 200, 0, 0, 0, 255]);
}

#[test]
fn rejects_collections_too_small_for_a_header() {
    assert_eq!(error(&[0; 15]), "PCG too small (15 bytes)");
    assert_eq!(error(&[]), "PCG too small (0 bytes)");
}

#[test]
fn rejects_a_directory_past_the_end() {
    // One entry ends the directory at 32, which rounds up to a payload base of 128.
    let mut bytes = collection(&[(0, b"a")], &[]);
    bytes.truncate(127);
    assert_eq!(error(&bytes), "PCG directory extends past EOF (128 > 127)");
    // With no entries the payload base is still 128.
    let empty = collection(&[], &[]);
    assert_eq!(parse_pcg(&empty).unwrap().entries, []);
    assert_eq!(error(&empty[..100]), "PCG directory extends past EOF (128 > 100)");
}

#[test]
fn rejects_huge_counts_without_allocating_for_them() {
    // TypeScript's 32-bit `&` wraps these payload bases. When the wrapped one is past the end it fails the EOF
    // check; otherwise TypeScript throws on a directory read.
    let with_count = |count: u32| {
        let mut bytes = synthetic();
        bytes[..4].copy_from_slice(&count.to_le_bytes());
        error(&bytes)
    };
    assert_eq!(with_count(30), "PCG directory extends past EOF (512 > 416)");
    for count in [u32::MAX, 0x1000_0000, 0x0800_0000, 0x07ff_fff8, 0x0fff_ffff] {
        assert_eq!(
            with_count(count),
            "Offset is outside the bounds of the DataView",
            "count {count:#x}"
        );
    }
    assert_eq!(
        with_count(0x2002_0000),
        "PCG directory extends past EOF (2097280 > 416)"
    );
}

#[test]
fn rejects_paletted_entries_and_unknown_encodings() {
    let mut graphic = Graphic::dxt3(4, 4, white_block());
    graphic.palette = 7;
    let bytes = collection(&[(0, b"pal")], &graphic.bytes());
    assert_eq!(
        error(&bytes),
        "Unsupported paletted PCG entry \"pal\" (paletteSelector=7)"
    );

    let mut graphic = Graphic::dxt3(4, 4, white_block());
    graphic.encoding = 2;
    let bytes = collection(&[(0, b"odd")], &graphic.bytes());
    assert_eq!(error(&bytes), "Unsupported PCG encoding selector 2 on \"odd\"");
}

#[test]
fn rejects_payload_sizes_the_dimensions_do_not_call_for() {
    let mut graphic = Graphic::dxt3(4, 4, white_block());
    graphic.declared = 15;
    let bytes = collection(&[(0, b"short")], &graphic.bytes());
    assert_eq!(
        error(&bytes),
        "PCG entry \"short\" size mismatch: computed 16 != declared 15"
    );

    // Edge blocks count whole: 5×1 DXT3 is two blocks.
    let mut graphic = Graphic::dxt3(5, 1, white_block());
    graphic.declared = 16;
    let bytes = collection(&[(0, b"edge")], &graphic.bytes());
    assert_eq!(
        error(&bytes),
        "PCG entry \"edge\" size mismatch: computed 32 != declared 16"
    );

    // Sizes past 2^53 print as the doubles TypeScript computes.
    let graphic = Graphic::raw(u32::MAX, u32::MAX, vec![]);
    let bytes = collection(&[(0, b"huge")], &graphic.bytes());
    assert_eq!(
        error(&bytes),
        "PCG entry \"huge\" size mismatch: computed 73786976260478470000 != declared 0"
    );
    let graphic = Graphic::dxt3(u32::MAX, u32::MAX, vec![]);
    let bytes = collection(&[(0, b"huge")], &graphic.bytes());
    assert_eq!(
        error(&bytes),
        "PCG entry \"huge\" size mismatch: computed 18446744073709552000 != declared 0"
    );
}

#[test]
fn rejects_entries_out_of_bounds_and_truncated_payloads() {
    // A span shorter than the 0x80-byte header.
    let body = [Graphic::dxt3(4, 4, white_block()).bytes(), vec![0; 128]].concat();
    let bytes = collection(&[(0, b"a"), (100, b"b")], &body);
    assert_eq!(error(&bytes), "PCG entry \"a\" out of bounds (128..228)");

    // The last entry starts too close to the end of the collection.
    let bytes = collection(&[(0, b"tail")], &[0; 127]);
    assert_eq!(error(&bytes), "PCG entry \"tail\" out of bounds (128..255)");

    // An offset past the end: the entry before it fails first, as its span ends there.
    let body = Graphic::dxt3(4, 4, white_block()).bytes();
    let bytes = collection(&[(0, b"first"), (u32::MAX, b"far")], &body);
    assert_eq!(error(&bytes), "PCG entry \"first\" out of bounds (128..4294967423)");
    let bytes = collection(&[(u32::MAX, b"far"), (0, b"first")], &body);
    assert_eq!(error(&bytes), "PCG entry \"far\" out of bounds (4294967423..272)");

    // A declared payload that runs past the span.
    let mut payload = white_block();
    payload.truncate(8);
    let mut graphic = Graphic::dxt3(4, 4, payload);
    graphic.declared = 16;
    let bytes = collection(&[(0, b"cut")], &graphic.bytes());
    assert_eq!(error(&bytes), "PCG entry \"cut\" payload truncated (272 > 264)");
}

#[test]
fn entries_with_the_same_offset_share_one_span() {
    let mut body = Graphic::dxt3(4, 4, white_block()).bytes();
    body.extend([1, 2, 3]);
    body.extend(Graphic::raw(1, 1, vec![0, 0, 0, 0]).bytes());
    let bytes = collection(&[(147, b"second"), (0, b"one"), (0, b"same")], &body);
    let pcg = parse_pcg(&bytes).unwrap();
    let spans: Vec<_> = pcg
        .entries
        .iter()
        .map(|entry| (entry.name.as_ref(), entry.offset, entry.span_size, entry.extra_bytes))
        .collect();
    assert_eq!(
        spans,
        [("second", 275, 132, 0), ("one", 128, 147, 3), ("same", 128, 147, 3)]
    );
    assert_eq!(pcg.entries[1].payload, pcg.entries[2].payload);
}

#[test]
fn names_stop_at_the_first_nul_and_decode_as_windows_1252() {
    let body = Graphic::raw(1, 1, vec![0; 4]).bytes();
    let bytes = collection(
        &[
            (0, &[0x80, 0x81, 0x9f, 0xe9, 0x41, 0xa0, 0xff]),
            (0, b"twelve_bytes"),
            (0, b"cut\0here"),
            (0, b""),
        ],
        &body,
    );
    let pcg = parse_pcg(&bytes).unwrap();
    let names: Vec<_> = pcg.entries.iter().map(|entry| entry.name.as_ref()).collect();
    assert_eq!(
        names,
        ["\u{20ac}\u{81}\u{178}\u{e9}A\u{a0}\u{ff}", "twelve_bytes", "cut", ""]
    );
    assert!(matches!(pcg.entries[0].name, Cow::Owned(_)));
    let all: Vec<u8> = (0x80..=0xff).collect();
    let decoded: Vec<u32> = decode_windows_1252(&all).chars().map(u32::from).collect();
    assert_eq!(decoded[..32], WINDOWS_1252_HIGH.map(u32::from));
    assert_eq!(decoded[32..], (0xa0..=0xff).collect::<Vec<_>>());
}

#[test]
fn decodes_raw_entries_as_bgr_and_inverted_alpha() {
    let entry = |payload: &'static [u8]| PcgEntry {
        name: Cow::Borrowed("raw"),
        offset: 0,
        span_size: 0,
        palette_selector: 0,
        encoding_selector: 0,
        encoding: PcgEncoding::RawBgrInva,
        stored_width: 2,
        stored_height: 1,
        logical_width: 2,
        logical_height: 1,
        tile_columns: 1,
        tile_rows: 1,
        alpha_flag: false,
        declared_payload_bytes: payload.len() as u32,
        extra_bytes: 0,
        payload,
    };
    let rgba = |payload: &'static [u8]| decode_pcg_entry_rgba(&entry(payload)).unwrap();
    assert_eq!(rgba(&[1, 2, 3, 0, 4, 5, 6, 255]), [3, 2, 1, 255, 6, 5, 4, 0]);
    // What TypeScript's loop leaves for payloads that aren't whole pixels.
    assert_eq!(rgba(&[1, 2, 3, 4, 9]), [3, 2, 1, 251, 0]);
    assert_eq!(rgba(&[1, 2, 3, 4, 9, 8]), [3, 2, 1, 251, 0, 8]);
    assert_eq!(rgba(&[1, 2, 3, 4, 9, 8, 7]), [3, 2, 1, 251, 7, 8, 9]);
    assert_eq!(rgba(&[]), [] as [u8; 0]);

    // DXT3 entries go through the DXT decoder and its checks.
    let mut dxt = entry(&[]);
    dxt.encoding = PcgEncoding::Dxt3;
    dxt.stored_width = 0;
    assert_eq!(
        decode_pcg_entry_rgba(&dxt).unwrap_err().to_string(),
        "Invalid DXT dimensions"
    );
    dxt.stored_width = 4;
    assert_eq!(
        decode_pcg_entry_rgba(&dxt).unwrap_err().to_string(),
        "Invalid DXT payload size"
    );
}

#[test]
fn zero_sized_dxt3_entries_parse_but_do_not_decode() {
    let bytes = collection(&[(0, b"empty")], &Graphic::dxt3(0, 4, vec![]).bytes());
    let pcg = parse_pcg(&bytes).unwrap();
    assert_eq!(pcg.entries[0].payload, []);
    assert_eq!(
        decode_pcg_entry_rgba(&pcg.entries[0]),
        Err(Error::Dxt(dxt::Error::InvalidDxtDimensions))
    );
}

#[test]
fn finds_entries_exactly_then_by_their_first_eight_characters() {
    let body = Graphic::raw(1, 1, vec![0; 4]).bytes();
    let bytes = collection(
        &[(0, b"BKGND_LONGER"), (0, b"bkgnd_lo"), (0, b"\xc9cran"), (0, b"short")],
        &body,
    );
    let pcg = parse_pcg(&bytes).unwrap();
    let find = |name: &str| find_pcg_entry(&pcg, name).map(|entry| entry.name.as_ref());
    // An exact match wins over an earlier prefix match.
    assert_eq!(find("BKGND_LO"), Some("bkgnd_lo"));
    assert_eq!(find("bkgnd_longer"), Some("BKGND_LONGER"));
    // Otherwise the first entry whose first 8 characters match.
    assert_eq!(find("bkgnd_lox"), Some("BKGND_LONGER"));
    // Lowercasing isn't limited to ASCII.
    assert_eq!(find("\u{e9}CRAN"), Some("\u{c9}cran"));
    // Names shorter than 8 characters only match exactly.
    assert_eq!(find("short"), Some("short"));
    assert_eq!(find("shorter"), None);
    assert_eq!(find("sho"), None);
    // JavaScript slices UTF-16 code units, so an astral character straddling the 8th unit never matches.
    assert_eq!(find("bkgnd_l\u{1f600}"), None);
    assert_eq!(find(""), None);
}

#[test]
fn resolves_ui_texture_paths_like_typescript() {
    let target = |raw: &str| {
        resolve_ui_texture_ref(raw).map(|target| (target.pcg_path, target.entry_name, target.registered_key))
    };
    let owned = |pcg: &str, entry: &str, key: &str| Some((pcg.to_owned(), entry.to_owned(), key.to_owned()));
    assert_eq!(
        target("GRAPHICS\\GAME\\STARTUS.PSD"),
        owned("graphics/game/graphics.pcg", "startus", "graphics/game/startus.psd")
    );
    assert_eq!(
        target("GRAPHICS\\GAME\\BKGNDS\\FORD"),
        owned(
            "graphics/game/bkgnds/graphics.pcg",
            "ford",
            "graphics/game/bkgnds/ford.psd"
        )
    );
    assert_eq!(
        target(" \"\\\\Graphics/Hud\\Arrow.psd\"\t"),
        owned("graphics/hud/graphics.pcg", "arrow", "graphics/hud/arrow.psd")
    );
    assert_eq!(target("STARTUS.PSD"), owned("graphics.pcg", "startus", "startus.psd"));
    assert_eq!(target("a/"), owned("a/graphics.pcg", "", "a/.psd"));
    assert_eq!(target(".psd"), owned("graphics.pcg", "", ".psd"));
    // Only one quote comes off each end.
    assert_eq!(target("\"\"x\"\""), owned("graphics.pcg", "\"x\"", "\"x\".psd"));
    for empty in [
        "",
        "none",
        "NONE",
        " None ",
        "\"none\"",
        "\"",
        "\"\"",
        "\\\\",
        "/",
        "\u{feff}none\u{3000}",
    ] {
        assert_eq!(target(empty), None, "{empty:?}");
    }
    // JavaScript's trim keeps U+0085, which Rust's would strip.
    assert_eq!(
        target("\u{85}none"),
        owned("graphics.pcg", "\u{85}none", "\u{85}none.psd")
    );
}
