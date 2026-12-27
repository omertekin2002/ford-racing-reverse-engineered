//! Synthetic mesh pairs: what `engine/tests/formats3d.test.ts` covers for XBX, plus each flag and malformed input.

use super::*;

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn shorts(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|&value| (value as u16).to_le_bytes()).collect()
}

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// A slot header with radius 5, bounds ±1/±2/±3, the given part counts and flags, and X/Z offsets 100 and -50.
fn slot_header(first: u16, flags: u16, second: u16, group2_flags: u16) -> Vec<u8> {
    let mut slot = vec![0; SLOT_HEADER_BYTES];
    slot[0x0c..0x10].copy_from_slice(&5f32.to_le_bytes());
    slot[0x10..0x28].copy_from_slice(&floats(&[-1.0, 1.0, -2.0, 2.0, -3.0, 3.0]));
    slot[0x28..0x2c].copy_from_slice(&shorts(&[first.into(), flags.into()]));
    slot[0x38..0x3c].copy_from_slice(&shorts(&[second.into(), group2_flags.into()]));
    slot[0x50..0x58].copy_from_slice(&floats(&[100.0, -50.0]));
    slot
}

/// A part descriptor with word8 7, word12 8 and the extension words its flags call for (0, 1, 2, ...).
fn descriptor(f: u8, g: u8, selector: u16, vertex_count: u16, strip_count: u16) -> Vec<u8> {
    let mut bytes = vec![f, g];
    bytes.extend(shorts(&[selector.into(), vertex_count.into(), strip_count.into()]));
    bytes.extend(words(&[7, 8]));
    let extension = descriptor_extension_words(f, g, selector != 0xffff) as u32;
    bytes.extend(words(&(0..extension).collect::<Vec<_>>()));
    bytes
}

/// A one-slot `3dobjs.XBX` with one part and one strip.
fn one_part_meshes(flags: u16, f: u8, g: u8, selector: u16, vertex_count: u16, strip: &[i32]) -> Vec<u8> {
    let mut bytes = words(&[1]);
    bytes.extend(slot_header(1, flags, 0, 0));
    bytes.extend(descriptor(f, g, selector, vertex_count, 1));
    bytes.extend(shorts(&[strip.len() as i32]));
    bytes.extend(shorts(strip));
    bytes
}

/// The fixture of `engine/tests/formats3d.test.ts`'s XBX test: an empty slot, then a slot with offsets, one part
/// with every stream in group 1 and one untextured part in group 2.
fn fixture() -> (Vec<u8>, Vec<u8>) {
    let mut descriptors = vec![0xde, 0x09];
    descriptors.extend(shorts(&[1, 3, 1]));
    descriptors.extend(words(&[7, 8]));
    descriptors.extend(words(&(0..11).collect::<Vec<_>>()));
    descriptors.extend([0, 0]);
    descriptors.extend(shorts(&[0xffff, 1, 0]));
    descriptors.extend(words(&[9, 10, 11]));
    let meshes = [
        words(&[2]),
        vec![0; SLOT_HEADER_BYTES],
        slot_header(1, 0x80, 1, 3),
        descriptors,
        shorts(&[3, 0, 1, 2]),
    ]
    .concat();
    let vertices = [
        floats(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]),
        vec![1; 12],
        vec![2; 48],
        words(&[0xff00_03fc, 0x3f00_8000, 0]),
        shorts(&[2048, -4096, 0, 0, 0, 0]),
        shorts(&[-2048, 2048, 0, 0, 0, 0]),
        shorts(&[4096, 2048, 0, 0, 0, 0]),
        floats(&[10.0, 11.0, 12.0]),
        words(&[0x0102_0304]),
    ]
    .concat();
    (meshes, vertices)
}

#[test]
fn strips_alternate_winding_across_degenerate_triples() {
    let expand = |strip: &[u16]| {
        let mut indices = Vec::new();
        append_strip_triangles(strip, &mut indices);
        indices
    };
    assert_eq!(expand(&[0, 1, 2, 1, 3, 4]), [0, 1, 2, 2, 1, 3, 1, 4, 3]);
    assert_eq!(expand(&[0, 1]), [0u16; 0]);
    assert_eq!(expand(&[]), [0u16; 0]);
    // Triangles 0 (even) and 3 (odd) survive; 1 and 2 repeat an index.
    assert_eq!(expand(&[0, 1, 2, 2, 3, 4]), [0, 1, 2, 2, 4, 3]);
    assert_eq!(expand(&[5, 5, 5]), [0u16; 0]);
    assert_eq!(expand(&[0, 1, 0]), [0u16; 0]);
}

#[test]
fn counts_extension_words_for_each_flag() {
    assert_eq!(descriptor_extension_words(0, 0, true), 0);
    assert_eq!(descriptor_extension_words(0, 0, false), 1);
    assert_eq!(descriptor_extension_words(0, 0x08, true), 5);
    assert_eq!(descriptor_extension_words(0, 0x01, true), 1);
    assert_eq!(descriptor_extension_words(0x02, 0, true), 1);
    assert_eq!(descriptor_extension_words(0x04, 0, true), 1);
    // 0x06 and a missing primary texture share one word.
    assert_eq!(descriptor_extension_words(0x06, 0, false), 1);
    for flag in [0x08, 0x10, 0x40, 0x80] {
        assert_eq!(descriptor_extension_words(flag, 0, true), 1, "f = {flag:#x}");
    }
    // Bits without a word of their own.
    assert_eq!(descriptor_extension_words(0x21, 0xf6, true), 0);
    assert_eq!(descriptor_extension_words(0xff, 0xff, false), 11);
    assert_eq!(descriptor_extension_words(0xde, 0x09, true), 11);
}

#[test]
fn reads_both_descriptor_groups_before_indices_and_unpacks_parallel_vertex_arrays() {
    let (meshes, vertices) = fixture();
    let model = parse_xbx(&meshes, &vertices, XbxVertexOptions::default()).unwrap();
    assert_eq!(model.len(), 2);
    assert!(model[0].groups.iter().all(Vec::is_empty));
    let vehicle = &model[1];
    assert_eq!(
        (vehicle.id, vehicle.radius, vehicle.flags, vehicle.group2_flags),
        (1, 5.0, 0x80, 3)
    );
    assert_eq!(vehicle.bounds, [-1.0, 1.0, -2.0, 2.0, -3.0, 3.0]);
    assert_eq!((vehicle.offset_x, vehicle.offset_z), (100.0, -50.0));
    assert_eq!(
        vehicle.raw_header[..],
        meshes[4 + SLOT_HEADER_BYTES..4 + 2 * SLOT_HEADER_BYTES]
    );

    let first = &vehicle.groups[0][0];
    let second = &vehicle.groups[1][0];
    assert_eq!(
        (first.part.f, first.part.g, first.part.primary_texture),
        (0xde, 0x09, Some(1))
    );
    assert_eq!((first.part.vertex_count, first.part.strip_count), (3, 1));
    assert_eq!((first.part.word8, first.part.word12), (7, 8));
    assert_eq!(first.part.descriptor_extension.to_vec(), (0..11).collect::<Vec<_>>());
    assert_eq!(
        first.part.strips.iter().map(|strip| strip.to_vec()).collect::<Vec<_>>(),
        [[0, 1, 2]]
    );
    assert_eq!(first.part.indices, [0, 1, 2]);
    assert_eq!(
        first.positions,
        [101.0, 2.0, -47.0, 104.0, 5.0, -44.0, 107.0, 8.0, -41.0]
    );
    assert_eq!(first.normals, [-0.8, 0.6, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(first.colors[..4], [252, 3, 0, 255]);
    assert_eq!(first.colors, first.packed_attributes.as_bytes());
    assert_eq!(first.packed_attributes.to_vec(), [0xff00_03fc, 0x3f00_8000, 0]);
    assert_eq!(first.uv0.as_ref().unwrap()[..2], [1.0, -2.0]);
    assert_eq!(first.uv1.as_ref().unwrap()[..2], [-1.0, 1.0]);
    assert_eq!(first.uv2.as_ref().unwrap()[..2], [2.0, 1.0]);
    let extension = first.vertex_extension.unwrap();
    assert_eq!(extension.map(|block| (block.len(), block[0])), [(12, 1), (48, 2)]);

    assert_eq!(second.part.primary_texture, None);
    assert_eq!((second.part.word8, second.part.word12), (9, 10));
    assert_eq!(second.part.descriptor_extension.to_vec(), [11]);
    assert_eq!(second.uv0, None);
    assert_eq!(second.positions, [110.0, 11.0, -38.0]);
    assert_eq!(second.vertex_extension, None);

    let raw = parse_xbx(
        &meshes,
        &vertices,
        XbxVertexOptions {
            apply_slot_offsets: false,
        },
    )
    .unwrap();
    assert_eq!(raw[1].groups[0][0].positions[..3], [1.0, 2.0, 3.0]);

    // parse_xbx is parse_3dobjs_xbx then parse_3dobjsp_xbx.
    let slots = parse_3dobjs_xbx(&meshes).unwrap();
    assert_eq!(slots[1].groups[0][0], first.part);
    assert_eq!(
        parse_3dobjsp_xbx(&vertices, slots, XbxVertexOptions::default()).unwrap(),
        model
    );
}

#[test]
fn an_ffff_selector_has_no_primary_texture_and_no_uv0() {
    let meshes = one_part_meshes(0, 0, 0, 0xffff, 1, &[0, 0, 0]);
    let slots = parse_3dobjs_xbx(&meshes).unwrap();
    let part = &slots[0].groups[0][0];
    assert_eq!(part.primary_texture, None);
    assert_eq!(part.descriptor_extension.len(), 1);
    assert!(part.indices.is_empty());
    let vertices = [floats(&[1.0, 2.0, 3.0]), words(&[0])].concat();
    let geometry = &parse_xbx(&meshes, &vertices, XbxVertexOptions::default()).unwrap()[0].groups[0][0];
    assert_eq!((&geometry.uv0, &geometry.uv1, &geometry.uv2), (&None, &None, &None));
    // A UV stream past the packed attributes would be trailing bytes.
    let with_uv = [vertices, shorts(&[0, 0])].concat();
    assert!(matches!(
        parse_xbx(&meshes, &with_uv, XbxVertexOptions::default()),
        Err(Error::TrailingBytes {
            file: "3dobjsp.XBX",
            offset: 16
        })
    ));
}

/// `uv1` and `uv2` of one vertex with uv0 (1, 1) then, in file order, each stream `f` calls for: (2, 2) and then
/// (3, 3).
fn uv_streams(f: u8) -> [Option<Vec<f32>>; 2] {
    let meshes = one_part_meshes(0, f, 0, 0, 1, &[0]);
    let extra = usize::from(f & 0x80 != 0) + usize::from(f & 0x40 != 0);
    let mut vertices = [floats(&[0.0; 3]), words(&[0]), shorts(&[2048, 2048])].concat();
    for stream in 0..extra as i32 {
        vertices.extend(shorts(&[4096 + stream * 2048, 4096 + stream * 2048]));
    }
    let part = parse_xbx(&meshes, &vertices, XbxVertexOptions::default()).unwrap()[0].groups[0][0].clone();
    assert_eq!(part.uv0, Some(vec![1.0, 1.0]));
    [part.uv1, part.uv2]
}

#[test]
fn maps_the_additional_uv_streams_to_uv1_and_uv2_in_file_order() {
    assert_eq!(uv_streams(0), [None, None]);
    // 0x80 only, 0x40 only: either is uv1.
    assert_eq!(uv_streams(0x80), [Some(vec![2.0, 2.0]), None]);
    assert_eq!(uv_streams(0x40), [Some(vec![2.0, 2.0]), None]);
    // Both: 0x80's stream comes first in the file and is uv1.
    assert_eq!(uv_streams(0xc0), [Some(vec![2.0, 2.0]), Some(vec![3.0, 3.0])]);
}

#[test]
fn converts_uvs_from_signed_fixed_point() {
    let meshes = one_part_meshes(0, 0, 0, 0, 2, &[0, 1]);
    let vertices = [floats(&[0.0; 6]), words(&[0, 0]), shorts(&[-32768, 32767, 1, -1])].concat();
    let part = &parse_xbx(&meshes, &vertices, XbxVertexOptions::default()).unwrap()[0].groups[0][0];
    assert_eq!(
        part.uv0.as_deref().unwrap(),
        [-16.0, 32767.0 / 2048.0, 1.0 / 2048.0, -1.0 / 2048.0]
    );
}

/// The first vertex's position, (1, 2, -0) on disk, after a slot with `flags` and offsets (`x`, `z`).
fn offset_position(flags: u16, x: f32, z: f32, apply_slot_offsets: bool) -> [f32; 3] {
    let mut meshes = one_part_meshes(flags, 0, 0, 0, 1, &[0]);
    meshes[4 + 0x50..4 + 0x58].copy_from_slice(&floats(&[x, z]));
    let vertices = [floats(&[1.0, 2.0, -0.0]), words(&[0]), shorts(&[0, 0])].concat();
    let options = XbxVertexOptions { apply_slot_offsets };
    let slots = parse_xbx(&meshes, &vertices, options).unwrap();
    assert_eq!(
        (slots[0].offset_x.to_bits(), slots[0].offset_z.to_bits()),
        (x.to_bits(), z.to_bits())
    );
    slots[0].groups[0][0].positions[..3].try_into().unwrap()
}

#[test]
fn applies_slot_offsets_only_with_flag_0x80_and_when_asked() {
    assert_eq!(offset_position(0x80, 100.0, -50.0, true), [101.0, 2.0, -50.0]);
    assert_eq!(offset_position(0x81, 0.5, 0.25, true), [1.5, 2.0, 0.25]);
    // Without the flag, or with offsets off, positions stay as stored.
    assert_eq!(offset_position(0x7f, 100.0, -50.0, true), [1.0, 2.0, -0.0]);
    assert_eq!(offset_position(0x80, 100.0, -50.0, false), [1.0, 2.0, -0.0]);
    // A zero X offset still adds +0 to X when Z's is non-zero, as JavaScript's `offsetX || offsetZ` does, which
    // turns a stored -0 into +0; with both zero (or NaN) nothing is added.
    let both_zero = offset_position(0x80, 0.0, 0.0, true);
    assert_eq!(both_zero[2].to_bits(), (-0.0f32).to_bits());
    let added_zero = offset_position(0x80, 1.0, 0.0, true);
    assert_eq!(added_zero[2].to_bits(), 0.0f32.to_bits());
    let nan = offset_position(0x80, f32::NAN, 0.0, true);
    assert_eq!(nan[0], 1.0);
    // The sum is computed in f64 and rounded once to f32, like a Float32Array store.
    let rounded = offset_position(0x80, 16_777_216.0, 0.0, true)[0];
    assert_eq!(rounded, 16_777_216.0);
}

#[test]
fn normalizes_packed_normals_and_leaves_zero_vectors_at_zero() {
    assert_eq!(unpack_normal(0x1200_0000), [0.0; 3]);
    assert_eq!(unpack_normal(0xff00_03fc), [-0.8, 0.6, 0.0]);
    assert_eq!(unpack_normal(0x0000_8000), [0.0, -1.0, 0.0]);
    assert_eq!(unpack_normal(0x007f_0000), [0.0, 0.0, 1.0]);
    // Each component in f64, rounded once to f32.
    let [x, y, z] = unpack_normal(0x0001_0101);
    let third = (1.0 / 3f64.sqrt()) as f32;
    assert_eq!([x, y, z], [third; 3]);
    // V8's Math.hypot (Kahan summation of squares scaled by the largest) is not always the correctly rounded
    // square root of the sum of squares; these bit patterns are what Node 22 returns.
    assert_eq!(js_hypot([-127.0, -127.0, -119.0]).to_bits(), 0x406a_ee6c_0e4d_c1b9);
    assert_eq!(
        (-127.0f64 * -127.0 * 2.0 + 119.0 * 119.0).sqrt().to_bits(),
        0x406a_ee6c_0e4d_c1b8
    );
    assert_eq!(js_hypot([-127.0, -127.0, -118.0]).to_bits(), 0x406a_dccc_9c01_9e92);
    assert_eq!(js_hypot([-3.0, 4.0, 0.0]), 5.0);
    assert_eq!(js_hypot([0.0, -0.0, 0.0]), 0.0);
}

#[test]
fn rejects_an_index_at_or_past_the_vertex_count() {
    let meshes = one_part_meshes(0, 0, 0, 0, 3, &[0, 1, 3]);
    assert_eq!(
        parse_3dobjs_xbx(&meshes),
        Err(Error::IndexOutOfRange { index: 3, slot: 0 })
    );
    assert_eq!(
        Error::IndexOutOfRange { index: 3, slot: 0 }.to_string(),
        "XBX index 3 exceeds vertex count in slot 0"
    );
    let (mut meshes, vertices) = fixture();
    let at = meshes.len() - 2;
    meshes[at..].copy_from_slice(&shorts(&[3]));
    assert!(matches!(
        parse_xbx(&meshes, &vertices, XbxVertexOptions::default()),
        Err(Error::IndexOutOfRange { index: 3, slot: 1 })
    ));
}

#[test]
fn rejects_truncated_headers_descriptors_and_strips_at_every_length() {
    let (meshes, _) = fixture();
    for length in 0..meshes.len() {
        match parse_3dobjs_xbx(&meshes[..length]) {
            Err(Error::Truncated { file: "3dobjs.XBX", .. }) => {}
            other => panic!("{length} bytes: {other:?}"),
        }
    }
    // A slot count whose headers can't fit, even on a 32-bit target.
    assert_eq!(
        parse_3dobjs_xbx(&words(&[u32::MAX])),
        Err(Error::Truncated {
            file: "3dobjs.XBX",
            offset: 4,
            need: u64::from(u32::MAX) * 88
        })
    );
    assert_eq!(
        parse_3dobjs_xbx(&words(&[1])).unwrap_err().to_string(),
        "Truncated 3dobjs.XBX at 4 (need 88 bytes)"
    );
}

#[test]
fn rejects_a_truncated_vertex_stream_at_every_length() {
    let (meshes, vertices) = fixture();
    for length in 0..vertices.len() {
        match parse_xbx(&meshes, &vertices[..length], XbxVertexOptions::default()) {
            Err(Error::Truncated {
                file: "3dobjsp.XBX", ..
            }) => {}
            other => panic!("{length} bytes: {other:?}"),
        }
    }
    assert_eq!(
        parse_xbx(&meshes, &vertices[..vertices.len() - 1], XbxVertexOptions::default())
            .unwrap_err()
            .to_string(),
        "Truncated 3dobjsp.XBX at 156 (need 4 bytes)"
    );
}

#[test]
fn rejects_trailing_bytes_in_either_file() {
    let (meshes, vertices) = fixture();
    let longer_meshes = [&meshes[..], &[0]].concat();
    let error = parse_xbx(&longer_meshes, &vertices, XbxVertexOptions::default()).unwrap_err();
    assert_eq!(
        error,
        Error::TrailingBytes {
            file: "3dobjs.XBX",
            offset: meshes.len()
        }
    );
    assert_eq!(
        error.to_string(),
        format!("Trailing 3dobjs.XBX bytes at {}", meshes.len())
    );
    let longer_vertices = [&vertices[..], &[0]].concat();
    assert_eq!(
        parse_xbx(&meshes, &longer_vertices, XbxVertexOptions::default()),
        Err(Error::TrailingBytes {
            file: "3dobjsp.XBX",
            offset: vertices.len()
        })
    );
}

#[test]
fn never_panics_on_corrupted_bytes() {
    let (meshes, vertices) = fixture();
    for at in 0..meshes.len() {
        for value in [0x00, 0x01, 0x7f, 0x80, 0xff] {
            let mut corrupt = meshes.clone();
            corrupt[at] = value;
            let _ = parse_xbx(&corrupt, &vertices, XbxVertexOptions::default());
        }
    }
    for at in 0..vertices.len() {
        let mut corrupt = vertices.clone();
        corrupt[at] = 0xff;
        let _ = parse_xbx(&meshes, &corrupt, XbxVertexOptions::default());
    }
}

#[test]
fn borrowed_arrays_read_little_endian_words() {
    let bytes = [1, 0, 2, 0, 0xff, 0xff];
    let shorts = U16s(&bytes);
    assert_eq!(
        (shorts.len(), shorts.get(1), shorts.get(3), shorts.get(usize::MAX)),
        (3, Some(2), None, None)
    );
    assert_eq!(shorts.to_vec(), [1, 2, 0xffff]);
    assert_eq!(format!("{shorts:?}"), "[1, 2, 65535]");
    let words = U32s(&bytes[..4]);
    assert_eq!(
        (words.len(), words.get(0), words.is_empty()),
        (1, Some(0x0002_0001), false)
    );
    assert!(U32s::default().is_empty());
}
