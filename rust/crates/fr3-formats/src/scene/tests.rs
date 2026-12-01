//! Synthetic name tables and scene databases: what `engine/tests/formats3d.test.ts` covers for `bininfo.BIN` and
//! `3dobjdb.BIN`, plus each mode bit, each check and malformed input.

use super::*;

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// A `bininfo.BIN` with the given tables (10 or 11 of them) and their strings, offsets computed.
fn bininfo(tables: &[&[&str]]) -> Vec<u8> {
    let strings: usize = tables.iter().map(|table| table.len()).sum();
    let mut next = 4 + (tables.len() + strings) * 4;
    let mut head = Vec::new();
    let mut tail = Vec::new();
    for table in tables {
        head.push(table.len() as u32);
        for string in *table {
            head.push(next as u32);
            next += string.len() + 1;
            tail.extend(string.as_bytes());
            tail.push(0);
        }
    }
    let mut bytes = words(&[next as u32]);
    bytes.extend(words(&head));
    bytes.extend(tail);
    assert_eq!(bytes.len(), next);
    bytes
}

/// `namesFixture` from `formats3d.test.ts`: two shapes, a sub-object and a livery, all 11 tables.
fn names_fixture() -> Vec<u8> {
    bininfo(&[
        &["ROOT", "SECTOR"],
        &["WHEEL"],
        &[],
        &["PAINT"],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    ])
}

const NONE: &[&str] = &[];

const SENTINELS: [u8; 16] = [0xff; 16];

/// The first root of `sceneFixture`: mode 14 (mode boundaries, cameras with a nested camera, mode pairs), one of
/// everything, and inline children two deep.
fn fixture_root(shape_id: u32) -> Vec<u8> {
    let mut camera = vec![0; CAMERA_BYTES];
    camera[12..16].copy_from_slice(&1u32.to_le_bytes());
    [
        SENTINELS.to_vec(),
        words(&[shape_id, 0x41]),
        floats(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
        words(&[7; 15]),
        words(&[1]),
        vec![8; 28],
        words(&[1]),
        floats(&[1.0, 2.0, 3.0]),
        words(&[0x101, 14, 15, 0x10001]),
        vec![9; 32],
        words(&[0xe, 1]),
        vec![10; 28],
        words(&[22, 1]),
        camera,
        vec![0; CAMERA_BYTES],
        words(&[1, 23, 24]),
        words(&[2]),
        floats(&[0.0, 64.0]),
        words(&[2, 1, 1, 42, 5, 6, 7, 1, 25, 26, 1]),
        words(&[8, 9]),
        floats(&[10.0, 11.0, 12.0, 13.0, 14.0, 15.0]),
        words(&[1, 27, 28, 1]),
        words(&[9, 10]),
        floats(&[0.0; 6]),
        words(&[0, 0]),
    ]
    .concat()
}

/// The second root of `sceneFixture`: mode 1, one indirect child.
fn fixture_sector(shape_id: u32) -> Vec<u8> {
    [
        SENTINELS.to_vec(),
        words(&[shape_id, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 6, 0, 0, 0, 1, 0]),
    ]
    .concat()
}

const NAME: &[u8] = b"scene-entry\0";

/// The sections after the roots: one animation group with one band and range, one planar boundary group with one
/// entry, and one named record.
fn fixture_tail() -> Vec<u8> {
    [
        words(&[1, 1, 1]),
        vec![1, 0, 7, 8],
        floats(&[1.0, 2.0, 3.0, 4.0]),
        words(&[5, 6]),
        words(&[1, 1, 1]),
        floats(&[0.0, 0.0, 4.0, 0.0, 0.0, 4.0]),
        words(&[1, NAME.len() as u32, 11, 12, NAME.len() as u32]),
        NAME.to_vec(),
        vec![13; 88],
    ]
    .concat()
}

const V18_HEADER: [u32; 18] = [18, 2, 1, 1, 1, 1, 1, 0, 0, 2, 1, 1, 1, 2, 0, 1, 0, 0];

/// `sceneFixture` from `formats3d.test.ts`.
fn scene_fixture() -> Vec<u8> {
    [words(&V18_HEADER), fixture_root(0), fixture_sector(1), fixture_tail()].concat()
}

/// Byte offset of the tail in [`scene_fixture`].
fn tail_offset() -> usize {
    scene_fixture().len() - fixture_tail().len()
}

#[test]
fn bininfo_follows_absolute_offsets_across_all_eleven_tables() {
    let bytes = names_fixture();
    let parsed = parse_bininfo(&bytes).unwrap();
    assert_eq!(parsed.shapes, ["ROOT", "SECTOR"]);
    assert_eq!(parsed.sub_objects, ["WHEEL"]);
    assert_eq!(parsed.texture_liveries, ["PAINT"]);
    assert!(parsed.texture_names.is_empty());
    let tables = parsed.tables();
    assert_eq!(tables.map(|(name, _)| name), BININFO_TABLE_NAMES);
    assert_eq!(tables[3], ("textureLiveries", &["PAINT"][..]));

    let mut bad_offset = bytes.clone();
    bad_offset[8..12].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        parse_bininfo(&bad_offset),
        Err(Error::InvalidStringOffset { offset: 0 })
    );
    assert_eq!(
        Error::InvalidStringOffset { offset: 0 }.to_string(),
        "Invalid bininfo.BIN string offset 0"
    );
    let short = &bytes[..bytes.len() - 1];
    assert_eq!(parse_bininfo(short), Err(Error::BinInfoLength));
    assert_eq!(
        Error::BinInfoLength.to_string(),
        "bininfo.BIN length does not match its header"
    );
}

#[test]
fn bininfo_reads_the_eleventh_table_when_present() {
    let bytes = bininfo(&[&["A"], &[], &[], &[], &[], &[], &[], &[], &[], &[], &["TEX_A", "TEX_B"]]);
    let parsed = parse_bininfo(&bytes).unwrap();
    assert_eq!(
        (parsed.shapes, parsed.texture_names),
        (vec!["A"], vec!["TEX_A", "TEX_B"])
    );
}

#[test]
fn bininfo_without_the_eleventh_table_ends_at_the_first_string_or_the_end_of_the_file() {
    let ten: [&[&str]; 10] = [&["A", "B"], &[], &["CAM"], &[], &[], &[], &[], &[], &[], &[]];
    let bytes = bininfo(&ten);
    let parsed = parse_bininfo(&bytes).unwrap();
    assert_eq!((parsed.shapes, parsed.cameras), (vec!["A", "B"], vec!["CAM"]));
    assert!(parsed.texture_names.is_empty());

    // No strings at all: the ten offset tables end at the end of the file.
    let empty = bininfo(&[NONE; 10]);
    assert_eq!(empty.len(), 44);
    assert_eq!(parse_bininfo(&empty), Ok(BinInfo::default()));
    // Eleven empty tables still parse.
    assert_eq!(parse_bininfo(&bininfo(&[NONE; 11])), Ok(BinInfo::default()));
}

#[test]
fn bininfo_rejects_unterminated_strings_invalid_utf8_and_trailing_bytes() {
    let mut bytes = bininfo(&[&["AB"], &[], &[], &[], &[], &[], &[], &[], &[], &[], &[]]);
    let last = bytes.len() - 1;
    bytes[last] = b'C';
    assert_eq!(parse_bininfo(&bytes), Err(Error::UnterminatedString { offset: 52 }));
    assert_eq!(
        Error::UnterminatedString { offset: 52 }.to_string(),
        "Unterminated bininfo.BIN string at 52"
    );

    bytes[last - 1] = 0xff;
    bytes[last] = 0;
    let error = parse_bininfo(&bytes).unwrap_err();
    assert_eq!(
        error,
        Error::InvalidUtf8 {
            file: "bininfo.BIN",
            offset: 52
        }
    );
    assert_eq!(error.to_string(), "The encoded data was not valid for encoding utf-8");
    // Surrogates and overlong forms are invalid too, as in a fatal TextDecoder.
    for invalid in [&[0xed, 0xa0, 0x80][..], &[0xc0, 0x80]] {
        let mut name = b"X".to_vec();
        name.extend(invalid);
        let text = String::from_utf8_lossy(&name).into_owned();
        let mut bytes = bininfo(&[&[&text], &[], &[], &[], &[], &[], &[], &[], &[], &[], &[]]);
        // Swap the lossy text for the raw bytes, keeping the length header right.
        bytes.truncate(52);
        bytes.extend(&name);
        bytes.push(0);
        let length = bytes.len() as u32;
        bytes[..4].copy_from_slice(&length.to_le_bytes());
        assert!(
            matches!(parse_bininfo(&bytes), Err(Error::InvalidUtf8 { .. })),
            "{invalid:?}"
        );
    }

    // A byte order mark is kept, as with ignoreBOM.
    let bom = bininfo(&[&["\u{feff}BOM"], &[], &[], &[], &[], &[], &[], &[], &[], &[], &[]]);
    assert_eq!(parse_bininfo(&bom).unwrap().shapes, ["\u{feff}BOM"]);

    let mut trailing = names_fixture();
    trailing.push(0);
    let length = trailing.len() as u32;
    trailing[..4].copy_from_slice(&length.to_le_bytes());
    assert_eq!(
        parse_bininfo(&trailing),
        Err(Error::TrailingBytes {
            file: "bininfo.BIN",
            offset: trailing.len() - 1
        })
    );
}

#[test]
fn bininfo_rejects_truncated_input_at_every_length_and_huge_counts() {
    let bytes = names_fixture();
    for length in 0..bytes.len() {
        assert!(parse_bininfo(&bytes[..length]).is_err(), "{length} bytes");
    }
    // A prefix with its length header fixed runs out of offsets or strings instead.
    for length in 4..bytes.len() {
        let mut prefix = bytes[..length].to_vec();
        prefix[..4].copy_from_slice(&(length as u32).to_le_bytes());
        assert!(parse_bininfo(&prefix).is_err(), "{length} bytes");
    }
    assert_eq!(
        parse_bininfo(&[1, 0, 0]),
        Err(Error::Truncated {
            file: "bininfo.BIN",
            offset: 0,
            need: 4
        })
    );
    assert_eq!(
        parse_bininfo(&words(&[8, u32::MAX])),
        Err(Error::Truncated {
            file: "bininfo.BIN",
            offset: 8,
            need: u64::from(u32::MAX) * 4
        })
    );
}

#[test]
fn scene_parses_root_modes_recursive_children_and_all_trailing_sections() {
    let data = scene_fixture();
    let names = names_fixture();
    let names = parse_bininfo(&names).unwrap();
    let scene = parse_3dobjdb(&data, Some(&names)).unwrap();
    assert_eq!((scene.version, scene.header.to_vec()), (18, V18_HEADER.to_vec()));
    let [root, sector] = &scene.roots[..] else {
        panic!("two roots")
    };
    assert_eq!((root.shape_id, root.mode, root.mesh_slot_id), (0, 0xe, 5));
    assert_eq!(root.transforms.len(), 1);
    assert_eq!(root.transforms[0].first.to_vec(), [1.0, 2.0, 3.0]);
    assert_eq!(root.transforms[0].second.to_vec(), [4.0, 5.0, 6.0]);
    assert_eq!(root.transforms[0].words.to_vec(), [7; 15]);
    assert_eq!((root.boundaries.len(), root.boundaries[0][27]), (1, 8));
    assert_eq!(root.points.to_vec(), [1.0, 2.0, 3.0]);
    assert_eq!(root.references.to_vec(), [[14, 15]]);
    assert_eq!((root.secondary_records.len(), root.secondary_records[0][31]), (1, 9));
    assert_eq!((root.mode_boundaries.len(), root.mode_boundaries[0][27]), (1, 10));
    assert_eq!(root.camera_control, Some(22));
    assert_eq!(root.cameras.len(), 1);
    assert_eq!(root.cameras[0].children.len(), 1);
    assert!(root.cameras[0].children[0].children.is_empty());
    assert_eq!(root.mode_pairs.to_vec(), [[23, 24]]);
    assert_eq!(root.lod_values.to_vec(), [0.0, 64.0]);
    assert_eq!((root.declared_inline_children, root.declared_child_pairs), (2, 1));
    assert_eq!(root.pre_mesh_words.to_vec(), [42]);
    assert_eq!(root.control_words, [6, 7]);
    assert_eq!(root.mesh_pairs.to_vec(), [[25, 26]]);
    let SceneChildren::Inline(nodes) = &root.children else {
        panic!("inline children")
    };
    let child = &nodes[0];
    assert_eq!((child.mesh_slot_id, child.flags), (8, 9));
    assert_eq!(child.transform.to_vec(), [10.0, 11.0, 12.0, 13.0, 14.0, 15.0]);
    assert_eq!(child.pairs.to_vec(), [[27, 28]]);
    assert_eq!(child.children.len(), 1);
    assert_eq!((child.children[0].mesh_slot_id, child.children[0].flags), (9, 10));
    assert!(child.children[0].pairs.is_empty() && child.children[0].children.is_empty());

    assert_eq!((sector.shape_id, sector.mode, sector.mesh_slot_id), (1, 1, 6));
    assert_eq!(sector.camera_control, None);
    assert!(sector.cameras.is_empty() && sector.mode_boundaries.is_empty() && sector.mode_pairs.is_empty());
    assert!(matches!(&sector.children, SceneChildren::Indirect(refs) if refs.to_vec() == [0]));

    let band = &scene.animation_groups[0][0];
    assert_eq!((band.option0, band.option1, band.ranges.len()), (7, 8, 1));
    assert_eq!(band.ranges[0].values.to_vec(), [1.0, 2.0, 3.0, 4.0]);
    assert_eq!(band.ranges[0].trailing_words, [5, 6]);
    let boundary = scene.boundary_groups[0][0];
    assert_eq!(boundary.points.to_vec(), [0.0, 0.0, 4.0, 0.0, 0.0, 4.0]);
    assert_eq!(boundary.last_word, 0x4080_0000);
    let record = scene.named_records[0];
    assert_eq!((record.identifier, record.flags, record.name), (11, 12, "scene-entry"));
    assert_eq!((record.name_bytes, record.fields[87]), (NAME, 13));

    // The root count is only checked against bininfo.BIN when it is given.
    assert_eq!(parse_3dobjdb(&data, None).unwrap(), scene);
}

#[test]
fn scene_reads_version_17_with_its_shorter_header() {
    let mut header = V18_HEADER[..17].to_vec();
    header[0] = 17;
    let data = [words(&header), fixture_root(0), fixture_sector(1), fixture_tail()].concat();
    let scene = parse_3dobjdb(&data, None).unwrap();
    assert_eq!((scene.version, scene.header.len(), scene.roots.len()), (17, 17, 2));
    assert_eq!(scene.named_records[0].name, "scene-entry");

    for version in [0u32, 16, 19] {
        let mut data = scene_fixture();
        data[..4].copy_from_slice(&version.to_le_bytes());
        assert_eq!(parse_3dobjdb(&data, None), Err(Error::UnsupportedVersion { version }));
    }
    assert_eq!(
        Error::UnsupportedVersion { version: 19 }.to_string(),
        "Unsupported 3dobjdb.BIN version 19"
    );
}

#[test]
fn scene_places_roots_by_shape_id_whatever_the_file_order() {
    let data = [words(&V18_HEADER), fixture_sector(1), fixture_root(0), fixture_tail()].concat();
    let scene = parse_3dobjdb(&data, None).unwrap();
    assert_eq!(scene.roots.iter().map(|root| root.shape_id).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(scene.roots, parse_3dobjdb(&scene_fixture(), None).unwrap().roots);
}

#[test]
fn scene_rejects_bad_roots() {
    let names = names_fixture();
    let names = parse_bininfo(&names).unwrap();
    let mut header = V18_HEADER;
    header[1] = 3;
    let data = [words(&header), fixture_root(0), fixture_sector(1), fixture_tail()].concat();
    let error = parse_3dobjdb(&data, Some(&names)).unwrap_err();
    assert_eq!(error, Error::RootCountMismatch { roots: 3, shapes: 2 });
    assert_eq!(error.to_string(), "3dobjdb.BIN root count does not match bininfo.BIN");

    let duplicate = [words(&V18_HEADER), fixture_root(0), fixture_sector(0), fixture_tail()].concat();
    let error = parse_3dobjdb(&duplicate, None).unwrap_err();
    assert_eq!(error, Error::DuplicateRoot { shape_id: 0 });
    assert_eq!(error.to_string(), "Duplicate 3dobjdb.BIN root for shape 0");

    let out_of_range = [words(&V18_HEADER), fixture_root(0), fixture_sector(2), fixture_tail()].concat();
    let error = parse_3dobjdb(&out_of_range, None).unwrap_err();
    assert_eq!(error, Error::InvalidShapeId { id: 2, root_count: 2 });
    assert_eq!(
        error.to_string(),
        "Invalid 3dobjdb.BIN shape header id 2 (root count 2)"
    );

    let mut bad_sentinel = scene_fixture();
    let second_root = 72 + fixture_root(0).len();
    bad_sentinel[second_root + 15] = 0xfe;
    let error = parse_3dobjdb(&bad_sentinel, None).unwrap_err();
    assert_eq!(error, Error::InvalidSentinel { offset: second_root });
    assert_eq!(
        error.to_string(),
        format!("Invalid 3dobjdb.BIN shape header sentinel at {second_root}")
    );
}

/// A root with the given mode, and the sections each of its mode bits calls for.
fn mode_root(shape_id: u32, mode: u32) -> Vec<u8> {
    let mut bytes = [SENTINELS.to_vec(), words(&[shape_id, 0, 0, 0, 0, 0, mode])].concat();
    if mode & 4 != 0 {
        bytes.extend(words(&[2]));
        bytes.extend(vec![4; 56]);
    }
    if mode & 2 != 0 {
        bytes.extend(words(&[99, 0x102]));
        bytes.extend(vec![2; CAMERA_BYTES * 2]);
        let last = bytes.len() - CAMERA_BYTES;
        bytes[last + 12..last + 16].copy_from_slice(&0u32.to_le_bytes());
        bytes[last - CAMERA_BYTES + 12..last - CAMERA_BYTES + 16].copy_from_slice(&0u32.to_le_bytes());
    }
    if mode & 8 != 0 {
        bytes.extend(words(&[0x301, 81, 82]));
    }
    bytes.extend(words(&[0, 0, 0, 0, 0, 0, 0, 0, 2]));
    if mode & 1 != 0 {
        bytes.extend(words(&[5, 6]));
    } else {
        bytes.extend(words(&[1, 2]));
        bytes.extend(floats(&[0.0; 6]));
        bytes.extend(words(&[0, 0]));
        bytes.extend(words(&[3, 4]));
        bytes.extend(floats(&[0.0; 6]));
        bytes.extend(words(&[0, 0]));
    }
    bytes
}

fn empty_tail() -> Vec<u8> {
    words(&[0, 0, 0, 0])
}

#[test]
fn scene_reads_each_mode_bit_alone() {
    let mut header = V18_HEADER;
    header[1] = 1;
    header[15] = 0;
    for mode in [0, 1, 2, 4, 8, 0xf, 0xffff_fff0] {
        let data = [words(&header), mode_root(0, mode), empty_tail()].concat();
        let scene = parse_3dobjdb(&data, None).unwrap_or_else(|error| panic!("mode {mode:#x}: {error}"));
        let root = &scene.roots[0];
        assert_eq!(root.mode, mode);
        assert_eq!(root.mode_boundaries.len(), if mode & 4 != 0 { 2 } else { 0 });
        assert_eq!(root.camera_control, (mode & 2 != 0).then_some(99));
        assert_eq!(root.cameras.len(), if mode & 2 != 0 { 2 } else { 0 });
        // Camera counts are masked with 0xff: 0x102 is 2.
        assert_eq!(
            root.mode_pairs.to_vec(),
            if mode & 8 != 0 { vec![[81, 82]] } else { vec![] }
        );
        match &root.children {
            SceneChildren::Indirect(references) => {
                assert!(mode & 1 != 0);
                assert_eq!(references.to_vec(), [5, 6]);
            }
            SceneChildren::Inline(nodes) => {
                assert!(mode & 1 == 0);
                assert_eq!(nodes.iter().map(|node| node.mesh_slot_id).collect::<Vec<_>>(), [1, 3]);
            }
        }
        assert!(scene.animation_groups.is_empty() && scene.boundary_groups.is_empty());
    }
}

#[test]
fn scene_rejects_each_total_mismatch() {
    let tail = tail_offset();
    let cases: [(usize, u32, Error); 4] = [
        (tail, 2, Error::AnimationBandTotal),
        (tail + 4, 2, Error::AnimationRangeTotal),
        (tail + 44, 2, Error::BoundaryEntryTotal),
        (tail + 80, 1, Error::NamedRecordByteTotal),
    ];
    for (at, value, error) in cases {
        let mut data = scene_fixture();
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        assert_eq!(parse_3dobjdb(&data, None), Err(error.clone()), "{error}");
    }
    assert_eq!(
        Error::AnimationBandTotal.to_string(),
        "3dobjdb.BIN animation band total does not match"
    );
    assert_eq!(
        Error::AnimationRangeTotal.to_string(),
        "3dobjdb.BIN animation range total does not match"
    );
    assert_eq!(
        Error::BoundaryEntryTotal.to_string(),
        "3dobjdb.BIN planar boundary entry total does not match"
    );
    assert_eq!(
        Error::NamedRecordByteTotal.to_string(),
        "3dobjdb.BIN named record byte total does not match"
    );
}

#[test]
fn scene_named_records_decode_up_to_the_first_nul_and_keep_the_raw_bytes() {
    let tail = tail_offset();
    let name_at = tail + 96;
    let mut data = scene_fixture();
    data[name_at + 5] = 0;
    let scene = parse_3dobjdb(&data, None).unwrap();
    assert_eq!(scene.named_records[0].name, "scene");
    assert_eq!(scene.named_records[0].name_bytes, b"scene\0entry\0");

    // Without a NUL the whole slice is the name.
    data[name_at + 5] = b'-';
    data[name_at + NAME.len() - 1] = b'!';
    let scene = parse_3dobjdb(&data, None).unwrap();
    assert_eq!(scene.named_records[0].name, "scene-entry!");

    // Invalid UTF-8 before the NUL is an error; after it, it is kept raw.
    data[name_at + NAME.len() - 1] = 0;
    data[name_at] = 0xff;
    assert_eq!(
        parse_3dobjdb(&data, None),
        Err(Error::InvalidUtf8 {
            file: "3dobjdb.BIN",
            offset: name_at
        })
    );
    data[name_at] = b's';
    data[name_at + 5] = 0;
    data[name_at + 6] = 0xff;
    let scene = parse_3dobjdb(&data, None).unwrap();
    assert_eq!(
        (scene.named_records[0].name, scene.named_records[0].name_bytes[6]),
        ("scene", 0xff)
    );
}

#[test]
fn scene_rejects_trailing_bytes() {
    let data = [scene_fixture(), vec![0]].concat();
    let error = parse_3dobjdb(&data, None).unwrap_err();
    assert_eq!(
        error,
        Error::TrailingBytes {
            file: "3dobjdb.BIN",
            offset: data.len() - 1
        }
    );
    assert_eq!(
        error.to_string(),
        format!("Trailing 3dobjdb.BIN bytes at {}", data.len() - 1)
    );
}

#[test]
fn scene_rejects_truncated_input_at_every_length() {
    let data = scene_fixture();
    let names = names_fixture();
    let names = parse_bininfo(&names).unwrap();
    for length in 0..data.len() {
        for bininfo in [None, Some(&names)] {
            match parse_3dobjdb(&data[..length], bininfo) {
                Err(Error::Truncated {
                    file: "3dobjdb.BIN", ..
                }) => {}
                other => panic!("{length} bytes: {other:?}"),
            }
        }
    }
    assert_eq!(
        parse_3dobjdb(&data[..data.len() - 1], None).unwrap_err().to_string(),
        format!("Truncated 3dobjdb.BIN at {} (need 88 bytes)", data.len() - 88)
    );
}

#[test]
fn scene_rejects_huge_counts_without_reading_past_the_input() {
    let mut header = V18_HEADER;
    header[1] = u32::MAX;
    // No bininfo, so the root count is only bounded by the input.
    assert!(matches!(
        parse_3dobjdb(&words(&header), None),
        Err(Error::Truncated { offset: 72, .. })
    ));
    // A camera claiming u32::MAX children.
    let mut header = V18_HEADER;
    header[1] = 1;
    let mut camera = vec![0; CAMERA_BYTES];
    camera[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    let data = [
        words(&header),
        SENTINELS.to_vec(),
        words(&[0, 0, 0, 0, 0, 0, 2, 0, 1]),
        camera,
    ]
    .concat();
    assert!(matches!(parse_3dobjdb(&data, None), Err(Error::Truncated { .. })));
    // u32::MAX points, child pairs, boundary groups and named records; u32::MAX animation groups in the header.
    let points = [words(&header), SENTINELS.to_vec(), words(&[0, 0, 0, u32::MAX])].concat();
    assert_eq!(
        parse_3dobjdb(&points, None),
        Err(Error::Truncated {
            file: "3dobjdb.BIN",
            offset: 104,
            need: u64::from(u32::MAX) * 12
        })
    );
    let data = scene_fixture();
    let tail = tail_offset();
    for at in [tail + 40, tail + 76, tail + 8] {
        let mut data = data.clone();
        data[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_3dobjdb(&data, None).is_err(), "{at}");
    }
    let mut groups = data.clone();
    groups[60..64].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(parse_3dobjdb(&groups, None), Err(Error::Truncated { .. })));
}

/// A one-root scene whose inline children, or cameras, nest `depth` levels deep.
fn nested(depth: usize, cameras: bool) -> Vec<u8> {
    let mut header = V18_HEADER;
    header[1] = 1;
    header[15] = 0;
    let mode = if cameras { 2 } else { 0 };
    let mut bytes = [words(&header), SENTINELS.to_vec(), words(&[0, 0, 0, 0, 0, 0, mode])].concat();
    if cameras {
        bytes.extend(words(&[0, 1]));
        for level in 1..=depth {
            let mut camera = vec![0; CAMERA_BYTES];
            let children = u32::from(level < depth);
            camera[12..16].copy_from_slice(&children.to_le_bytes());
            bytes.extend(camera);
        }
        bytes.extend(words(&[0, 0, 0, 0, 0, 0, 0, 0, 0]));
    } else {
        bytes.extend(words(&[0, 0, 0, 0, 0, 0, 0, 0, 1]));
        for level in 1..=depth {
            bytes.extend(words(&[level as u32, 0]));
            bytes.extend(floats(&[0.0; 6]));
            bytes.extend(words(&[0, u32::from(level < depth)]));
        }
    }
    bytes.extend(empty_tail());
    bytes
}

fn depth_of(children: &[SceneChild<'_>]) -> usize {
    children
        .iter()
        .map(|child| 1 + depth_of(&child.children))
        .max()
        .unwrap_or(0)
}

fn camera_depth(cameras: &[SceneCamera<'_>]) -> usize {
    cameras
        .iter()
        .map(|camera| 1 + camera_depth(&camera.children))
        .max()
        .unwrap_or(0)
}

#[test]
fn scene_limits_how_deep_children_and_cameras_nest() {
    let children = nested(MAX_NESTING, false);
    let scene = parse_3dobjdb(&children, None).unwrap();
    let SceneChildren::Inline(nodes) = &scene.roots[0].children else {
        panic!("inline")
    };
    assert_eq!(depth_of(nodes), MAX_NESTING);
    let cameras = nested(MAX_NESTING, true);
    let scene = parse_3dobjdb(&cameras, None).unwrap();
    assert_eq!(camera_depth(&scene.roots[0].cameras), MAX_NESTING);

    for cameras in [false, true] {
        let error = parse_3dobjdb(&nested(MAX_NESTING + 1, cameras), None).unwrap_err();
        assert!(matches!(error, Error::NestingTooDeep { .. }), "{error}");
        // Far deeper input fails the same way instead of overflowing the stack.
        assert!(matches!(
            parse_3dobjdb(&nested(100_000, cameras), None),
            Err(Error::NestingTooDeep { .. })
        ));
    }
    assert_eq!(
        Error::NestingTooDeep { offset: 9 }.to_string(),
        "3dobjdb.BIN nests deeper than 256 levels at 9"
    );
}

#[test]
fn never_panics_on_corrupted_bytes() {
    let names = names_fixture();
    for at in 0..names.len() {
        for value in [0x00, 0x01, 0x7f, 0x80, 0xff] {
            let mut corrupt = names.clone();
            corrupt[at] = value;
            let _ = parse_bininfo(&corrupt);
        }
    }
    let data = scene_fixture();
    for at in 0..data.len() {
        for value in [0x00, 0x01, 0x7f, 0x80, 0xff] {
            let mut corrupt = data.clone();
            corrupt[at] = value;
            let _ = parse_3dobjdb(&corrupt, None);
        }
    }
}

#[test]
fn scene_masks_counts_as_typescript_does() {
    let mut header = V18_HEADER;
    header[1] = 1;
    header[15] = 0;
    // Every masked count has bits set above its mask, and only the masked bits are read: transforms & 0x3f,
    // references, cameras, mode pairs, LOD values, pre-mesh words, mesh pairs and children & 0xff, secondary
    // records & 0xffff, and an inline child's own children & 0xff.
    let data = [
        words(&header),
        SENTINELS.to_vec(),
        words(&[0, 0x40, 0, 0, 0x100, 0x1_0000, 0xe]),
        words(&[0]),
        words(&[5, 0x100]),
        words(&[0x100]),
        words(&[0x100, 0, 0, 0x100, 0, 0, 0, 0x100, 0x101]),
        words(&[1, 2]),
        floats(&[0.0; 6]),
        words(&[0, 0x100]),
        empty_tail(),
    ]
    .concat();
    let scene = parse_3dobjdb(&data, None).unwrap();
    let root = &scene.roots[0];
    assert!(root.transforms.is_empty() && root.references.is_empty() && root.secondary_records.is_empty());
    assert!(root.cameras.is_empty() && root.mode_pairs.is_empty() && root.lod_values.is_empty());
    assert!(root.pre_mesh_words.is_empty() && root.mesh_pairs.is_empty());
    assert_eq!(root.camera_control, Some(5));
    let SceneChildren::Inline(nodes) = &root.children else {
        panic!("inline")
    };
    assert_eq!(nodes.len(), 1);
    assert!(nodes[0].children.is_empty());
}

#[test]
fn scene_reads_packed_band_counts_as_two_bytes() {
    // A band of 0x0100 ranges: low byte 0, high byte 1.
    let mut header = V18_HEADER;
    header[1] = 0;
    let mut data = [words(&header), words(&[1, 256, 1]), vec![0, 1, 3, 4]].concat();
    for index in 0..256 {
        data.extend(floats(&[index as f32, 0.0, 0.0, 0.0]));
        data.extend(words(&[index, 0]));
    }
    data.extend(empty_tail());
    let scene = parse_3dobjdb(&data, None).unwrap();
    let band = &scene.animation_groups[0][0];
    assert_eq!((band.option0, band.option1, band.ranges.len()), (3, 4, 256));
    assert_eq!(band.ranges[255].trailing_words, [255, 0]);
    assert!(scene.roots.is_empty());
}
