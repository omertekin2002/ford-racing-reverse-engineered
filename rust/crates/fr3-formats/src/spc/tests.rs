//! Synthetic banks and indexes: what `engine/tests/formatsData.test.ts` covers, plus every rejection and the bounds
//! checks that would wrap in 32-bit arithmetic. Error messages are the ones `spc.ts` throws for the same bytes.

use super::*;

fn put_u32(bytes: &mut [u8], pos: usize, value: u32) {
    bytes[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u16(bytes: &mut [u8], pos: usize, value: u16) {
    bytes[pos..pos + 2].copy_from_slice(&value.to_le_bytes());
}

fn find(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap()
}

/// A chunk padded to an even size, like the TypeScript test's `waveChunk`.
fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = tag.to_vec();
    chunk.extend_from_slice(&(data.len() as u32).to_le_bytes());
    chunk.extend_from_slice(data);
    if data.len() % 2 == 1 {
        chunk.push(0);
    }
    chunk
}

/// A RIFF/WAVE file around `chunks`, with the right RIFF size.
fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut wave = b"RIFF\0\0\0\0WAVE".to_vec();
    for chunk in chunks {
        wave.extend_from_slice(chunk);
    }
    let size = wave.len() as u32 - 8;
    put_u32(&mut wave, 4, size);
    wave
}

fn fmt_chunk() -> Vec<u8> {
    let mut fmt = vec![0; 16];
    put_u16(&mut fmt, 0, 1);
    put_u16(&mut fmt, 2, 1);
    put_u32(&mut fmt, 4, 22050);
    put_u32(&mut fmt, 8, 44100);
    put_u16(&mut fmt, 12, 2);
    put_u16(&mut fmt, 14, 16);
    chunk(b"fmt ", &fmt)
}

fn smpl_chunk() -> Vec<u8> {
    let mut smpl = vec![0; 60];
    put_u32(&mut smpl, 28, 1);
    put_u32(&mut smpl, 36, 9);
    put_u32(&mut smpl, 44, 1);
    put_u32(&mut smpl, 48, 2);
    chunk(b"smpl", &smpl)
}

fn wsmp_chunk() -> Vec<u8> {
    let mut wsmp = vec![0; 64];
    put_u32(&mut wsmp, 0, 24); // four optional header bytes
    put_u32(&mut wsmp, 16, 2);
    put_u32(&mut wsmp, 24, 24); // eight optional bytes in the first loop
    put_u32(&mut wsmp, 36, 3);
    put_u32(&mut wsmp, 48, 16);
    put_u32(&mut wsmp, 52, 1);
    put_u32(&mut wsmp, 56, 2);
    put_u32(&mut wsmp, 60, 1);
    chunk(b"wsmp", &wsmp)
}

/// The TypeScript test's `testWave`: a padded `JUNK` chunk, `fmt `, `smpl`, six bytes of `data` and `wsmp`.
fn test_wave() -> Vec<u8> {
    riff(&[
        chunk(b"JUNK", &[3]),
        fmt_chunk(),
        smpl_chunk(),
        chunk(b"data", &[0; 6]),
        wsmp_chunk(),
    ])
}

/// The TypeScript test's two-entry bank: a 32-byte name with metadata 0xa5 and the wave at offset `len + 2`, then
/// "short" (with 0xdd after its NUL) at offset 0, two bytes of gap between the waves and one trailing byte.
fn test_bank() -> Vec<u8> {
    let wave = test_wave();
    let mut table = vec![0; 4 + 2 * 76];
    put_u32(&mut table, 0, 2);
    table[4..36].copy_from_slice(b"12345678901234567890123456789012");
    table[36] = 0xa5;
    put_u32(&mut table, 72, wave.len() as u32 + 2);
    put_u32(&mut table, 76, wave.len() as u32);
    table[80..85].copy_from_slice(b"short");
    table[86] = 0xdd;
    put_u32(&mut table, 152, wave.len() as u32);
    let mut bytes = table;
    bytes.extend_from_slice(&wave);
    bytes.extend_from_slice(&[0, 0]);
    bytes.extend_from_slice(&wave);
    bytes.push(0);
    bytes
}

fn message<T: fmt::Debug>(result: Result<T, Error>) -> String {
    result.unwrap_err().to_string()
}

#[test]
fn spc_uses_declared_ranges_and_wave_walks_padded_chunks_and_both_loop_formats() {
    let wave = test_wave();
    let bytes = test_bank();
    let bank = parse_spc(&bytes).unwrap();
    assert_eq!((bank.payload_offset, bank.leftover_bytes), (156, 3));
    let names: Vec<&str> = bank.entries.iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["12345678901234567890123456789012", "short"]);
    let entry = &bank.entries[0];
    assert_eq!((entry.metadata.len(), entry.metadata[0]), (36, 0xa5));
    assert_eq!((entry.offset, entry.length), (wave.len() as u32 + 2, wave.len() as u32));
    assert_eq!(entry.wave.riff, &wave[..]);
    assert_eq!(entry.wave.data, &[0; 6]);
    assert_eq!(
        entry.wave.format,
        WaveFormat {
            codec: 1,
            channels: 1,
            sample_rate: 22050,
            byte_rate: 44100,
            block_align: 2,
            bits_per_sample: 16,
        }
    );
    assert_eq!(
        entry.wave.smpl_loops,
        [SmplLoop {
            cue_id: 9,
            loop_type: 0,
            start_frame: 1,
            end_frame_inclusive: 2,
            fraction: 0,
            play_count: 0,
        }]
    );
    assert_eq!(
        entry.wave.wsmp_loops,
        [
            WsmpLoop {
                loop_type: 0,
                start_frame: 0,
                frame_count: 3,
            },
            WsmpLoop {
                loop_type: 1,
                start_frame: 2,
                frame_count: 1,
            },
        ]
    );
    // The WAVE slices borrow from the bank.
    assert!(std::ptr::eq(
        entry.wave.riff.as_ptr(),
        bytes[156 + wave.len() + 2..].as_ptr()
    ));

    assert_eq!(message(parse_spc(&bytes[..80])), "Truncated SPC entry table");
    let mut out_of_bounds = bytes.clone();
    put_u32(&mut out_of_bounds, 72, u32::MAX);
    assert_eq!(
        message(parse_spc(&out_of_bounds)),
        "SPC entry 0 has an invalid payload range"
    );
    let mut overlap = bytes.clone();
    put_u32(&mut overlap, 72, 0);
    assert_eq!(message(parse_spc(&overlap)), "Overlapping SPC WAVE slices");
    let mut bad_chunk = wave.clone();
    put_u32(&mut bad_chunk, 16, 0x7fff_ffff);
    assert_eq!(
        message(parse_wave_sample(&bad_chunk)),
        "Truncated WAVE chunk \"JUNK\" at byte 12"
    );
    let mut bad_loop = wave.clone();
    let wsmp = find(&bad_loop, b"wsmp");
    put_u32(&mut bad_loop, wsmp + 8 + 24, 0);
    assert_eq!(message(parse_wave_sample(&bad_loop)), "Invalid WAVE wsmp loop size");
}

#[test]
fn spc_rejections_match_typescript() {
    assert_eq!(message(parse_spc(&[1, 0, 0])), "Truncated SPC count");
    assert_eq!(
        parse_spc(&[0; 4]).unwrap(),
        SpcBank {
            entries: vec![],
            payload_offset: 4,
            leftover_bytes: 0,
        }
    );

    let bytes = test_bank();
    let mut bad_name = bytes.clone();
    bad_name[80 + 2] = 0x7f;
    assert_eq!(message(parse_spc(&bad_name)), "Invalid ASCII name at byte 82");
    // A non-printable byte after the NUL is not part of the name.
    let mut after_nul = bytes.clone();
    after_nul[80 + 6] = 0x01;
    assert_eq!(parse_spc(&after_nul).unwrap().entries[1].name, "short");
    let mut short_length = bytes.clone();
    put_u32(&mut short_length, 152, 11);
    assert_eq!(
        message(parse_spc(&short_length)),
        "SPC entry 1 has an invalid payload range"
    );

    // A WAVE error names the entry and keeps the WAVE's own error as its source.
    let mut bad_wave = bytes.clone();
    let wave_len = test_wave().len();
    put_u32(&mut bad_wave, 152, wave_len as u32 - 2);
    let error = parse_spc(&bad_wave).unwrap_err();
    assert_eq!(error.to_string(), "Invalid SPC WAVE for entry 1 \"short\"");
    let source = std::error::Error::source(&error).unwrap();
    assert_eq!(source.to_string(), "RIFF size does not match the supplied slice");
}

#[test]
fn spc_bounds_checks_do_not_wrap_in_32_bits() {
    // 56,512,728 entries of 76 bytes end 32 bytes past 2^32: a u32 table end would be 36, inside the bank.
    let mut bytes = vec![0; 64];
    put_u32(&mut bytes, 0, 56_512_728);
    assert_eq!(message(parse_spc(&bytes)), "Truncated SPC entry table");
    assert_eq!(message(parse_spc(&[0xff; 64])), "Truncated SPC entry table");

    // An offset near u32::MAX would wrap the payload range back inside the bank in 32 bits.
    let mut bank = test_bank();
    put_u32(&mut bank, 72, u32::MAX - 155);
    assert_eq!(message(parse_spc(&bank)), "SPC entry 0 has an invalid payload range");
    let mut bank = test_bank();
    put_u32(&mut bank, 76, u32::MAX - 155);
    assert_eq!(message(parse_spc(&bank)), "SPC entry 0 has an invalid payload range");
}

#[test]
fn wave_rejections_match_typescript() {
    let wave = test_wave();
    assert_eq!(message(parse_wave_sample(&wave[..11])), "Expected a RIFF/WAVE header");
    let mut not_riff = wave.clone();
    not_riff[0] = b'r';
    assert_eq!(message(parse_wave_sample(&not_riff)), "Expected a RIFF/WAVE header");
    let mut not_wave = wave.clone();
    not_wave[11] = b'F';
    assert_eq!(message(parse_wave_sample(&not_wave)), "Expected a RIFF/WAVE header");
    assert_eq!(
        message(parse_wave_sample(&wave[..wave.len() - 1])),
        "RIFF size does not match the supplied slice"
    );

    let mut header = riff(&[fmt_chunk(), chunk(b"data", &[])]);
    header.extend_from_slice(&[0; 7]);
    let size = header.len() as u32 - 8;
    put_u32(&mut header, 4, size);
    assert_eq!(
        message(parse_wave_sample(&header)),
        "Truncated WAVE chunk header at byte 44"
    );

    // An odd chunk's pad byte must be present too; the type is Latin-1, as `String.fromCharCode` builds it.
    let mut odd = riff(&[fmt_chunk(), chunk(b"data", &[])]);
    odd.extend_from_slice(b"\xe9xyz\x01\0\0\0\x07");
    let size = odd.len() as u32 - 8;
    put_u32(&mut odd, 4, size);
    assert_eq!(
        message(parse_wave_sample(&odd)),
        "Truncated WAVE chunk \"\u{e9}xyz\" at byte 44"
    );

    let short_fmt = riff(&[chunk(b"fmt ", &[0; 14]), chunk(b"data", &[])]);
    assert_eq!(
        message(parse_wave_sample(&short_fmt)),
        "Invalid or duplicate WAVE fmt chunk"
    );
    let two_fmt = riff(&[fmt_chunk(), fmt_chunk(), chunk(b"data", &[])]);
    assert_eq!(
        message(parse_wave_sample(&two_fmt)),
        "Invalid or duplicate WAVE fmt chunk"
    );
    let two_data = riff(&[fmt_chunk(), chunk(b"data", &[]), chunk(b"data", &[1])]);
    assert_eq!(message(parse_wave_sample(&two_data)), "Duplicate WAVE data chunk");
    let no_data = riff(&[fmt_chunk()]);
    assert_eq!(
        message(parse_wave_sample(&no_data)),
        "WAVE requires fmt and data chunks"
    );
    let no_fmt = riff(&[chunk(b"data", &[1, 2])]);
    assert_eq!(message(parse_wave_sample(&no_fmt)), "WAVE requires fmt and data chunks");
    // An empty data chunk is still a data chunk.
    assert_eq!(
        parse_wave_sample(&riff(&[fmt_chunk(), chunk(b"data", &[])]))
            .unwrap()
            .data,
        &[]
    );

    let short_smpl = riff(&[fmt_chunk(), chunk(b"smpl", &[0; 35]), chunk(b"data", &[])]);
    assert_eq!(message(parse_wave_sample(&short_smpl)), "Truncated WAVE smpl header");
    let mut smpl = vec![0; 60];
    put_u32(&mut smpl, 28, 1);
    put_u32(&mut smpl, 32, 1);
    let sampler_overflow = riff(&[fmt_chunk(), chunk(b"smpl", &smpl), chunk(b"data", &[])]);
    assert_eq!(
        message(parse_wave_sample(&sampler_overflow)),
        "Truncated WAVE smpl loop table or sampler data"
    );

    let short_wsmp = riff(&[fmt_chunk(), chunk(b"wsmp", &[0; 19]), chunk(b"data", &[])]);
    assert_eq!(message(parse_wave_sample(&short_wsmp)), "Truncated WAVE wsmp header");
    let mut wsmp = vec![0; 20];
    put_u32(&mut wsmp, 0, 19);
    let small_header = riff(&[fmt_chunk(), chunk(b"wsmp", &wsmp), chunk(b"data", &[])]);
    assert_eq!(
        message(parse_wave_sample(&small_header)),
        "Invalid WAVE wsmp header or loop count"
    );
    put_u32(&mut wsmp, 0, 20);
    put_u32(&mut wsmp, 16, 1);
    let too_many = riff(&[fmt_chunk(), chunk(b"wsmp", &wsmp), chunk(b"data", &[])]);
    assert_eq!(
        message(parse_wave_sample(&too_many)),
        "Invalid WAVE wsmp header or loop count"
    );

    // The header and count fit, but a 24-byte first loop leaves less than 16 bytes for the second.
    let mut wsmp = vec![0; 52];
    put_u32(&mut wsmp, 0, 20);
    put_u32(&mut wsmp, 16, 2);
    put_u32(&mut wsmp, 20, 24);
    let truncated_loop = riff(&[fmt_chunk(), chunk(b"wsmp", &wsmp), chunk(b"data", &[])]);
    assert_eq!(message(parse_wave_sample(&truncated_loop)), "Truncated WAVE wsmp loop");
    put_u32(&mut wsmp, 20, 33);
    let past_chunk = riff(&[fmt_chunk(), chunk(b"wsmp", &wsmp), chunk(b"data", &[])]);
    assert_eq!(message(parse_wave_sample(&past_chunk)), "Invalid WAVE wsmp loop size");
}

#[test]
fn wave_bounds_checks_do_not_wrap_in_32_bits() {
    // A chunk size near u32::MAX would wrap the chunk end back inside the file in 32 bits.
    let mut huge = riff(&[fmt_chunk(), chunk(b"data", &[]), chunk(b"JUNK", &[0; 8])]);
    let junk = find(&huge, b"JUNK");
    put_u32(&mut huge, junk + 4, u32::MAX - 8);
    assert_eq!(
        message(parse_wave_sample(&huge)),
        format!("Truncated WAVE chunk \"JUNK\" at byte {junk}")
    );

    // 0x0aaa_aaab loops of 24 bytes come to 2^32 + 8 bytes: 8 in 32 bits, which the chunk would hold.
    let mut smpl = vec![0; 60];
    put_u32(&mut smpl, 28, 0x0aaa_aaab);
    let loops = riff(&[fmt_chunk(), chunk(b"smpl", &smpl), chunk(b"data", &[])]);
    assert_eq!(
        message(parse_wave_sample(&loops)),
        "Truncated WAVE smpl loop table or sampler data"
    );
    put_u32(&mut smpl, 28, 0);
    put_u32(&mut smpl, 32, u32::MAX - 20);
    let sampler = riff(&[fmt_chunk(), chunk(b"smpl", &smpl), chunk(b"data", &[])]);
    assert_eq!(
        message(parse_wave_sample(&sampler)),
        "Truncated WAVE smpl loop table or sampler data"
    );

    // 2^28 loops of 16 bytes are 2^32 bytes, 0 in 32 bits; a header size near u32::MAX wraps the same way.
    let mut wsmp = vec![0; 20];
    put_u32(&mut wsmp, 0, 20);
    put_u32(&mut wsmp, 16, 1 << 28);
    let count = riff(&[fmt_chunk(), chunk(b"wsmp", &wsmp), chunk(b"data", &[])]);
    assert_eq!(
        message(parse_wave_sample(&count)),
        "Invalid WAVE wsmp header or loop count"
    );
    put_u32(&mut wsmp, 0, u32::MAX - 14);
    put_u32(&mut wsmp, 16, 1);
    let header = riff(&[fmt_chunk(), chunk(b"wsmp", &wsmp), chunk(b"data", &[])]);
    assert_eq!(
        message(parse_wave_sample(&header)),
        "Invalid WAVE wsmp header or loop count"
    );

    // A loop size near u32::MAX must not step past the chunk.
    let mut wsmp = vec![0; 36];
    put_u32(&mut wsmp, 0, 20);
    put_u32(&mut wsmp, 16, 1);
    put_u32(&mut wsmp, 20, u32::MAX);
    let record = riff(&[fmt_chunk(), chunk(b"wsmp", &wsmp), chunk(b"data", &[])]);
    assert_eq!(message(parse_wave_sample(&record)), "Invalid WAVE wsmp loop size");
}

/// A 64-byte-record index: `count`, then each stem NUL-terminated in its record.
fn mpc(count: u32, stems: &[&str]) -> Vec<u8> {
    let mut bytes = count.to_le_bytes().to_vec();
    for stem in stems {
        let mut record = [0; 64];
        record[..stem.len()].copy_from_slice(stem.as_bytes());
        bytes.extend_from_slice(&record);
    }
    bytes
}

#[test]
fn mpc_strict_and_demo_tolerant_modes_retain_the_declared_count_and_reject_partial_entries() {
    let mut bytes = mpc(7, &["TRACK001"]);
    bytes[13] = 0x7f;
    assert_eq!(
        message(parse_mpc(&bytes, ParseMpcOptions::default())),
        "MPC declares 7 entries but contains 1"
    );
    let shortfall = ParseMpcOptions {
        allow_shortfall: true,
        ..ParseMpcOptions::default()
    };
    let index = parse_mpc(&bytes, shortfall).unwrap();
    assert_eq!((index.declared_count, index.shortfall), (7, 6));
    assert_eq!((index.entries[0].stem, index.entries[0].file_stem), ("TRACK001", None));
    assert_eq!(
        (index.entries[0].metadata.len(), index.entries[0].metadata[0]),
        (55, 0x7f)
    );
    assert_eq!(message(parse_mpc(&bytes[..67], shortfall)), "Partial MPC entry");

    // A trailing partial entry with an intact NUL-terminated stem is accepted only when explicitly allowed.
    let tolerant = ParseMpcOptions {
        allow_shortfall: true,
        allow_partial_trailing_entry: true,
    };
    let partial = parse_mpc(&bytes[..67], tolerant).unwrap();
    assert_eq!(partial.entries.len(), 1);
    assert_eq!(
        (partial.entries[0].stem, partial.entries[0].metadata.len()),
        ("TRACK001", 54)
    );
    assert_eq!(partial.shortfall, 6);
    // Partial entries are allowed without a shortfall too.
    let mut partial_exact = bytes[..67].to_vec();
    put_u32(&mut partial_exact, 0, 1);
    let only_partial = ParseMpcOptions {
        allow_partial_trailing_entry: true,
        ..ParseMpcOptions::default()
    };
    assert_eq!(parse_mpc(&partial_exact, only_partial).unwrap().shortfall, 0);

    // 128-byte paired VPC speech table (64-byte cue stem + 64-byte file stem).
    let paired = mpc(2, &["RACE_START_THREE", "RS01", "RACE_START_TWO", "RS02"]);
    let speech = parse_mpc(&paired, ParseMpcOptions::default()).unwrap();
    assert_eq!((speech.declared_count, speech.shortfall), (2, 0));
    let pairs: Vec<_> = speech
        .entries
        .iter()
        .map(|entry| (entry.stem, entry.file_stem))
        .collect();
    assert_eq!(
        pairs,
        [("RACE_START_THREE", Some("RS01")), ("RACE_START_TWO", Some("RS02"))]
    );
    // A paired record's metadata is the rest of its cue half.
    assert_eq!(speech.entries[0].metadata.len(), 64 - 17);
    // The same records under a count of 4 are four 64-byte entries.
    let four = mpc(4, &["RACE_START_THREE", "RS01", "RACE_START_TWO", "RS02"]);
    let unpaired = parse_mpc(&four, ParseMpcOptions::default()).unwrap();
    let stems: Vec<_> = unpaired
        .entries
        .iter()
        .map(|entry| (entry.stem, entry.file_stem))
        .collect();
    assert_eq!(
        stems,
        [
            ("RACE_START_THREE", None),
            ("RS01", None),
            ("RACE_START_TWO", None),
            ("RS02", None)
        ]
    );
}

#[test]
fn mpc_rejections_match_typescript() {
    let strict = ParseMpcOptions::default();
    assert_eq!(message(parse_mpc(&[2, 0, 0], strict)), "Truncated MPC count");
    assert_eq!(parse_mpc(&[0; 4], strict).unwrap().entries, []);
    assert_eq!(
        message(parse_mpc(&mpc(1, &["A", "B", "C"]), strict)),
        "MPC declares 1 entries but contains 3"
    );
    let tolerant = ParseMpcOptions {
        allow_shortfall: true,
        allow_partial_trailing_entry: true,
    };
    assert_eq!(
        message(parse_mpc(&mpc(0, &["A"]), tolerant)),
        "MPC declares 0 entries but contains 1"
    );
    assert_eq!(
        message(parse_mpc(&mpc(2, &["A", ""]), strict)),
        "MPC entry 1 requires a nonempty NUL-terminated stem"
    );
    let mut no_nul = mpc(1, &[""]);
    no_nul[4..].fill(b'A');
    assert_eq!(
        message(parse_mpc(&no_nul, strict)),
        "MPC entry 0 requires a nonempty NUL-terminated stem"
    );
    assert_eq!(
        message(parse_mpc(&mpc(1, &["A\u{1}B"]), strict)),
        "Invalid ASCII name at byte 1"
    );

    assert_eq!(
        message(parse_mpc(&mpc(2, &["CUE", "FILE", "", "FILE"]), strict)),
        "MPC entry 1 requires a nonempty NUL-terminated stem"
    );
    assert_eq!(
        message(parse_mpc(&mpc(2, &["CUE", "FILE", "CUE", ""]), strict)),
        "MPC entry 1 requires a nonempty NUL-terminated file stem"
    );
    // A bad byte's index counts from the start of the record half, as `ascii` is called on the half.
    assert_eq!(
        message(parse_mpc(&mpc(1, &["CUE", "FI\u{7f}LE"]), strict)),
        "Invalid ASCII name at byte 2"
    );
}

#[test]
fn mpc_bounds_checks_do_not_wrap_in_32_bits() {
    // 2^25 + 1 paired records are 2^32 + 128 bytes: 128 in 32 bits, which one 128-byte payload would match.
    let bytes = mpc((1 << 25) + 1, &["CUE", "FILE"]);
    assert_eq!(
        message(parse_mpc(&bytes, ParseMpcOptions::default())),
        "MPC declares 33554433 entries but contains 2"
    );
    let index = parse_mpc(
        &bytes,
        ParseMpcOptions {
            allow_shortfall: true,
            allow_partial_trailing_entry: false,
        },
    )
    .unwrap();
    assert_eq!((index.shortfall, index.entries[1].stem), ((1 << 25) - 1, "FILE"));
    let most = mpc(u32::MAX, &["A"]);
    let index = parse_mpc(
        &most,
        ParseMpcOptions {
            allow_shortfall: true,
            allow_partial_trailing_entry: false,
        },
    )
    .unwrap();
    assert_eq!((index.declared_count, index.shortfall), (u32::MAX, u32::MAX - 1));
}

#[test]
fn subsets_keep_the_chosen_entries_byte_for_byte() {
    let bytes = test_bank();
    let bank = parse_spc(&bytes).unwrap();
    for keep in [vec![1], vec![0], vec![1, 0], vec![0, 1, 7]] {
        let subset = write_spc_subset(&bytes, &keep).unwrap();
        let trimmed = parse_spc(&subset).unwrap();
        let kept: Vec<usize> = keep.iter().copied().filter(|&i| i < 2).collect();
        assert_eq!(trimmed.entries.len(), kept.len());
        assert_eq!(trimmed.leftover_bytes, 0);
        for (entry, &index) in trimmed.entries.iter().zip(&kept) {
            let original = &bank.entries[index];
            assert_eq!(entry.name, original.name);
            assert_eq!(entry.metadata, original.metadata);
            assert_eq!(entry.wave, original.wave);
            // The whole table entry up to the offset, name field bytes after the NUL included.
            let at = 4 + index * 76;
            let new_at = 4 + kept.iter().position(|&i| i == index).unwrap() * 76;
            assert_eq!(subset[new_at..new_at + 68], bytes[at..at + 68]);
        }
    }
}

#[test]
fn pcm_filter_round_trips_and_keeps_headers() {
    // Two 16-bit entries: mono and stereo, with odd-length data in the stereo one, and an 8-bit entry left alone.
    let wave16 = |channels: u16, data: &[u8]| {
        let mut fmt = vec![0; 16];
        put_u16(&mut fmt, 0, 1);
        put_u16(&mut fmt, 2, channels);
        put_u32(&mut fmt, 4, 22050);
        put_u16(&mut fmt, 14, 16);
        riff(&[fmt_chunk_with(fmt), smpl_chunk(), chunk(b"data", data)])
    };
    let samples: Vec<u8> = (0..400u32)
        .flat_map(|i| (((i * 37) % 700) as i16 - 350).to_le_bytes())
        .collect();
    let mut odd = samples[..301].to_vec();
    odd[0] = 0xff;
    let waves = [wave16(1, &samples), wave16(2, &odd), test_wave()];
    let mut bytes = (waves.len() as u32).to_le_bytes().to_vec();
    let mut offset = 0u32;
    for (i, wave) in waves.iter().enumerate() {
        let mut entry = vec![0u8; 76];
        entry[..5].copy_from_slice(format!("WAVE{i}").as_bytes());
        put_u32(&mut entry, 68, offset);
        put_u32(&mut entry, 72, wave.len() as u32);
        offset += wave.len() as u32;
        bytes.extend(entry);
    }
    for wave in &waves {
        bytes.extend_from_slice(wave);
    }
    let filtered = filter_spc_pcm(&bytes).unwrap();
    assert_ne!(filtered, bytes);
    let (a, b) = (parse_spc(&bytes).unwrap(), parse_spc(&filtered).unwrap());
    for (x, y) in a.entries.iter().zip(&b.entries) {
        assert_eq!(
            (x.name, x.wave.format, &x.wave.smpl_loops),
            (y.name, y.wave.format, &y.wave.smpl_loops)
        );
    }
    assert_eq!(a.entries[2].wave.data, b.entries[2].wave.data);
    assert_eq!(unfilter_spc_pcm(&filtered).unwrap(), bytes);
}

fn fmt_chunk_with(fmt: Vec<u8>) -> Vec<u8> {
    chunk(b"fmt ", &fmt)
}
