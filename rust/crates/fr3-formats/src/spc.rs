//! `*.spc` sound banks and the `*.mpc`/`*.vpc` cue indexes. Ports `engine/src/formats/spc.ts`.
//!
//! An SPC bank is a `u32` entry count, that many 76-byte entries (a 32-byte NUL-terminated printable-ASCII name, 36
//! metadata bytes, then the `u32` offset and length of the entry's RIFF/WAVE file, relative to the end of the table)
//! and the WAVE files. An MPC index is a `u32` declared count and 64-byte records, each a NUL-terminated cue stem and
//! metadata; the speech tables in `SND/SPEECH/<LANG>/*.vpc` pair each 64-byte cue stem with a 64-byte file stem.
//! Integers are little-endian.
//!
//! The parsers borrow from their input: WAVE slices, names, stems and metadata are slices of it. Offsets are summed
//! in `u64`s, as TypeScript sums them in doubles, so no bounds check wraps on any target.

use std::fmt;

/// The size of an SPC table entry.
const SPC_ENTRY_BYTES: u64 = 76;
/// The size of an MPC record, and of each half of a paired VPC record.
const MPC_ENTRY_BYTES: usize = 64;

/// A WAVE `fmt ` chunk's fields, like TypeScript's `WaveFormat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WaveFormat {
    pub codec: u16,
    pub channels: u16,
    pub sample_rate: u32,
    pub byte_rate: u32,
    pub block_align: u16,
    pub bits_per_sample: u16,
}

/// A loop from a `smpl` chunk, like TypeScript's `SmplLoop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SmplLoop {
    pub cue_id: u32,
    /// TypeScript's `type`.
    pub loop_type: u32,
    pub start_frame: u32,
    pub end_frame_inclusive: u32,
    pub fraction: u32,
    /// Zero denotes indefinite repetition.
    pub play_count: u32,
}

/// A loop from a DLS `wsmp` chunk, like TypeScript's `WsmpLoop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WsmpLoop {
    /// TypeScript's `type`.
    pub loop_type: u32,
    pub start_frame: u32,
    pub frame_count: u32,
}

/// A parsed RIFF/WAVE file, like TypeScript's `WaveSample`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaveSample<'a> {
    pub format: WaveFormat,
    /// The whole RIFF file.
    pub riff: &'a [u8],
    /// The `data` chunk's contents.
    pub data: &'a [u8],
    pub smpl_loops: Vec<SmplLoop>,
    pub wsmp_loops: Vec<WsmpLoop>,
}

/// One sound of an SPC bank, like TypeScript's `SpcEntry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpcEntry<'a> {
    /// Printable ASCII, up to the first NUL of the 32-byte name field.
    pub name: &'a str,
    /// The 36 bytes after the name field.
    pub metadata: &'a [u8],
    /// Offset relative to the start of the payload area.
    pub offset: u32,
    pub length: u32,
    pub wave: WaveSample<'a>,
}

/// A parsed SPC bank, like TypeScript's `SpcBank`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpcBank<'a> {
    /// In table order.
    pub entries: Vec<SpcEntry<'a>>,
    /// The end of the entry table, where entry offsets count from.
    pub payload_offset: usize,
    /// Bytes outside all table entries and WAVE slices, including gaps.
    pub leftover_bytes: usize,
}

/// One cue of an MPC/VPC index, like TypeScript's `MpcEntry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MpcEntry<'a> {
    /// Printable ASCII, up to the record's first NUL.
    pub stem: &'a str,
    /// The audio file stem of a 128-byte paired VPC speech record, `None` in other layouts.
    pub file_stem: Option<&'a str>,
    /// Bytes following the NUL terminator in the fixed-width record (the cue half of a paired record).
    pub metadata: &'a [u8],
}

/// A parsed MPC/VPC index, like TypeScript's `MpcIndex`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MpcIndex<'a> {
    pub declared_count: u32,
    pub entries: Vec<MpcEntry<'a>>,
    /// How many declared entries the file lacks. Always 0 unless [`ParseMpcOptions::allow_shortfall`] is set.
    pub shortfall: u32,
}

/// What [`parse_mpc`] tolerates, like TypeScript's `ParseMpcOptions`. The default tolerates neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParseMpcOptions {
    /// Accept fewer entries than declared, recording the difference as the shortfall.
    pub allow_shortfall: bool,
    /// Accept a final record shorter than 64 bytes, parsed as an entry.
    pub allow_partial_trailing_entry: bool,
}

/// Why a WAVE file, SPC bank or MPC index could not be parsed. The messages match TypeScript's.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Shorter than 12 bytes, or missing the `RIFF` or `WAVE` tag.
    NotRiffWave,
    /// The RIFF size plus 8 is not the length of the input.
    RiffSizeMismatch,
    /// Fewer than 8 bytes left for the next chunk header, which would start at `at`.
    TruncatedChunkHeader { at: usize },
    /// The chunk at `at`, padded to an even size, runs past the end of the file.
    TruncatedChunk { chunk_type: [u8; 4], at: usize },
    /// A `fmt ` chunk shorter than 16 bytes, or a second one.
    InvalidFmt,
    /// A second `data` chunk.
    DuplicateData,
    /// A `smpl` chunk shorter than 36 bytes.
    TruncatedSmplHeader,
    /// A `smpl` chunk too short for its loops and sampler data.
    TruncatedSmplLoops,
    /// A `wsmp` chunk shorter than 20 bytes.
    TruncatedWsmpHeader,
    /// A `wsmp` header size under 20, or too short a chunk for it and its loops.
    InvalidWsmpHeader,
    /// Fewer than 16 bytes left in a `wsmp` chunk for its next loop.
    TruncatedWsmpLoop,
    /// A `wsmp` loop record size under 16 or past the end of its chunk.
    InvalidWsmpLoopSize,
    /// No `fmt ` chunk or no `data` chunk.
    MissingFmtOrData,
    /// A name or stem byte outside printable ASCII, at `at` (in the SPC bank, or in the MPC record half).
    InvalidName { at: usize },
    /// Fewer than 4 bytes.
    TruncatedSpcCount,
    /// The entry table runs past the end of the bank.
    TruncatedSpcTable,
    /// An entry's WAVE is shorter than 12 bytes or runs past the end of the bank.
    InvalidPayloadRange { index: u32 },
    /// An entry's WAVE could not be parsed, for the reason in `cause`.
    InvalidWave {
        index: u32,
        name: String,
        cause: Box<Error>,
    },
    /// Two entries' WAVE slices overlap.
    OverlappingSlices,
    /// Fewer than 4 bytes.
    TruncatedMpcCount,
    /// A record whose stem is empty or has no NUL.
    MissingStem { index: usize },
    /// A paired record whose file stem is empty or has no NUL.
    MissingFileStem { index: usize },
    /// A record shorter than 64 bytes at the end, without [`ParseMpcOptions::allow_partial_trailing_entry`].
    PartialEntry,
    /// More entries than declared, or fewer without [`ParseMpcOptions::allow_shortfall`].
    CountMismatch { declared: u32, present: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRiffWave => f.write_str("Expected a RIFF/WAVE header"),
            Self::RiffSizeMismatch => f.write_str("RIFF size does not match the supplied slice"),
            Self::TruncatedChunkHeader { at } => write!(f, "Truncated WAVE chunk header at byte {at}"),
            // TypeScript builds the type with `String.fromCharCode` on each byte, which is Latin-1.
            Self::TruncatedChunk { chunk_type, at } => {
                let chunk_type: String = chunk_type.iter().map(|&byte| char::from(byte)).collect();
                write!(f, "Truncated WAVE chunk \"{chunk_type}\" at byte {at}")
            }
            Self::InvalidFmt => f.write_str("Invalid or duplicate WAVE fmt chunk"),
            Self::DuplicateData => f.write_str("Duplicate WAVE data chunk"),
            Self::TruncatedSmplHeader => f.write_str("Truncated WAVE smpl header"),
            Self::TruncatedSmplLoops => f.write_str("Truncated WAVE smpl loop table or sampler data"),
            Self::TruncatedWsmpHeader => f.write_str("Truncated WAVE wsmp header"),
            Self::InvalidWsmpHeader => f.write_str("Invalid WAVE wsmp header or loop count"),
            Self::TruncatedWsmpLoop => f.write_str("Truncated WAVE wsmp loop"),
            Self::InvalidWsmpLoopSize => f.write_str("Invalid WAVE wsmp loop size"),
            Self::MissingFmtOrData => f.write_str("WAVE requires fmt and data chunks"),
            Self::InvalidName { at } => write!(f, "Invalid ASCII name at byte {at}"),
            Self::TruncatedSpcCount => f.write_str("Truncated SPC count"),
            Self::TruncatedSpcTable => f.write_str("Truncated SPC entry table"),
            Self::InvalidPayloadRange { index } => write!(f, "SPC entry {index} has an invalid payload range"),
            // TypeScript keeps the WAVE error as the `cause`, out of the message.
            Self::InvalidWave { index, name, .. } => write!(f, "Invalid SPC WAVE for entry {index} \"{name}\""),
            Self::OverlappingSlices => f.write_str("Overlapping SPC WAVE slices"),
            Self::TruncatedMpcCount => f.write_str("Truncated MPC count"),
            Self::MissingStem { index } => write!(f, "MPC entry {index} requires a nonempty NUL-terminated stem"),
            Self::MissingFileStem { index } => {
                write!(f, "MPC entry {index} requires a nonempty NUL-terminated file stem")
            }
            Self::PartialEntry => f.write_str("Partial MPC entry"),
            Self::CountMismatch { declared, present } => {
                write!(f, "MPC declares {declared} entries but contains {present}")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidWave { cause, .. } => Some(cause.as_ref()),
            _ => None,
        }
    }
}

/// The little-endian `u32` at `pos`. Every caller has checked that it lies inside `bytes`.
fn u32_at(bytes: &[u8], pos: usize) -> u32 {
    u32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
}

/// The little-endian `u16` at `pos`. Every caller has checked that it lies inside `bytes`.
fn u16_at(bytes: &[u8], pos: usize) -> u16 {
    u16::from_le_bytes([bytes[pos], bytes[pos + 1]])
}

/// The name in `bytes[start..start + len]` up to its first NUL, like TypeScript's `ascii(..., true)`: any other
/// byte outside 32..=126 is an error naming its index in `bytes`.
fn ascii_name(bytes: &[u8], start: usize, len: usize) -> Result<&str, Error> {
    let field = &bytes[start..start + len];
    let end = field.iter().position(|&byte| byte == 0).unwrap_or(len);
    if let Some(bad) = field[..end].iter().position(|byte| !(32..=126).contains(byte)) {
        return Err(Error::InvalidName { at: start + bad });
    }
    // Printable ASCII is UTF-8, so this never fails.
    std::str::from_utf8(&field[..end]).map_err(|_| Error::InvalidName { at: start })
}

/// Parses a RIFF/WAVE file, like `parseWaveSample`, with the same rejections in the same order.
///
/// It walks the chunks (each padded to an even size), reading `fmt `, `data`, `smpl` loops and `wsmp` loops and
/// skipping any other type. The RIFF size must match the input exactly.
pub fn parse_wave_sample(riff: &[u8]) -> Result<WaveSample<'_>, Error> {
    let len = riff.len() as u64;
    if riff.len() < 12 || &riff[..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
        return Err(Error::NotRiffWave);
    }
    if u64::from(u32_at(riff, 4)) + 8 != len {
        return Err(Error::RiffSizeMismatch);
    }

    let mut format = None;
    let mut data = None;
    let mut smpl_loops = Vec::new();
    let mut wsmp_loops = Vec::new();
    let mut cursor = 12u64;
    while cursor < len {
        if len - cursor < 8 {
            return Err(Error::TruncatedChunkHeader { at: cursor as usize });
        }
        let at = cursor as usize;
        let chunk_type = [riff[at], riff[at + 1], riff[at + 2], riff[at + 3]];
        let size = u32_at(riff, at + 4);
        let start = cursor + 8;
        let end = start + u64::from(size);
        cursor = end + u64::from(size & 1);
        if cursor > len {
            return Err(Error::TruncatedChunk { chunk_type, at });
        }
        // The whole chunk lies inside `riff`, so these fit in a usize.
        let (start, end) = (start as usize, end as usize);

        match &chunk_type {
            b"fmt " => {
                if size < 16 || format.is_some() {
                    return Err(Error::InvalidFmt);
                }
                format = Some(WaveFormat {
                    codec: u16_at(riff, start),
                    channels: u16_at(riff, start + 2),
                    sample_rate: u32_at(riff, start + 4),
                    byte_rate: u32_at(riff, start + 8),
                    block_align: u16_at(riff, start + 12),
                    bits_per_sample: u16_at(riff, start + 14),
                });
            }
            b"data" => {
                if data.is_some() {
                    return Err(Error::DuplicateData);
                }
                data = Some(&riff[start..end]);
            }
            b"smpl" => {
                if size < 36 {
                    return Err(Error::TruncatedSmplHeader);
                }
                let count = u32_at(riff, start + 28);
                let sampler_bytes = u32_at(riff, start + 32);
                if 36 + u64::from(count) * 24 + u64::from(sampler_bytes) > u64::from(size) {
                    return Err(Error::TruncatedSmplLoops);
                }
                // The check above puts all `count` loops inside the chunk.
                let table = &riff[start + 36..start + 36 + count as usize * 24];
                smpl_loops.extend(table.as_chunks::<24>().0.iter().map(|record| SmplLoop {
                    cue_id: u32_at(record, 0),
                    loop_type: u32_at(record, 4),
                    start_frame: u32_at(record, 8),
                    end_frame_inclusive: u32_at(record, 12),
                    fraction: u32_at(record, 16),
                    play_count: u32_at(record, 20),
                }));
            }
            b"wsmp" => {
                if size < 20 {
                    return Err(Error::TruncatedWsmpHeader);
                }
                let header_size = u32_at(riff, start);
                let count = u32_at(riff, start + 16);
                if header_size < 20 || u64::from(header_size) + u64::from(count) * 16 > u64::from(size) {
                    return Err(Error::InvalidWsmpHeader);
                }
                // The check above keeps the header, and so `offset`, inside the chunk: `offset <= end` throughout.
                let mut offset = start + header_size as usize;
                for _ in 0..count {
                    if end - offset < 16 {
                        return Err(Error::TruncatedWsmpLoop);
                    }
                    let record_size = u32_at(riff, offset);
                    if record_size < 16 || u64::from(record_size) > (end - offset) as u64 {
                        return Err(Error::InvalidWsmpLoopSize);
                    }
                    wsmp_loops.push(WsmpLoop {
                        loop_type: u32_at(riff, offset + 4),
                        start_frame: u32_at(riff, offset + 8),
                        frame_count: u32_at(riff, offset + 12),
                    });
                    offset += record_size as usize;
                }
            }
            _ => {}
        }
    }

    let (Some(format), Some(data)) = (format, data) else {
        return Err(Error::MissingFmtOrData);
    };
    Ok(WaveSample {
        format,
        riff,
        data,
        smpl_loops,
        wsmp_loops,
    })
}

/// Parses an SPC sound bank, like `parseSpc`, with the same rejections in the same order.
///
/// Each entry's WAVE is parsed with [`parse_wave_sample`]; its errors come back as [`Error::InvalidWave`], naming
/// the entry. The WAVE slices, taken in offset order, must not overlap; the bytes between and after them count as
/// leftover.
pub fn parse_spc(bytes: &[u8]) -> Result<SpcBank<'_>, Error> {
    let len = bytes.len() as u64;
    if bytes.len() < 4 {
        return Err(Error::TruncatedSpcCount);
    }
    let count = u32_at(bytes, 0);
    let payload_offset = 4 + u64::from(count) * SPC_ENTRY_BYTES;
    if payload_offset > len {
        return Err(Error::TruncatedSpcTable);
    }
    // The table lies inside `bytes`, so every entry's fields do too.
    let payload_offset = payload_offset as usize;

    let mut entries = Vec::with_capacity(count as usize);
    for index in 0..count {
        let entry = 4 + index as usize * SPC_ENTRY_BYTES as usize;
        let name = ascii_name(bytes, entry, 32)?;
        let offset = u32_at(bytes, entry + 68);
        let length = u32_at(bytes, entry + 72);
        let start = payload_offset as u64 + u64::from(offset);
        let end = start + u64::from(length);
        if length < 12 || end > len {
            return Err(Error::InvalidPayloadRange { index });
        }
        let metadata = &bytes[entry + 32..entry + 68];
        let wave = parse_wave_sample(&bytes[start as usize..end as usize]).map_err(|cause| Error::InvalidWave {
            index,
            name: name.to_owned(),
            cause: Box::new(cause),
        })?;
        entries.push(SpcEntry {
            name,
            metadata,
            offset,
            length,
            wave,
        });
    }

    let mut slices: Vec<(u64, u64)> = entries
        .iter()
        .map(|entry| (u64::from(entry.offset), u64::from(entry.length)))
        .collect();
    slices.sort_by_key(|&(offset, _)| offset);
    let (mut cursor, mut leftover_bytes) = (0u64, 0u64);
    for (offset, length) in slices {
        if offset < cursor {
            return Err(Error::OverlappingSlices);
        }
        leftover_bytes += offset - cursor;
        cursor = offset + length;
    }
    // Every slice ends inside `bytes`, so `cursor` is at most the payload area's length.
    leftover_bytes += len - payload_offset as u64 - cursor;
    Ok(SpcBank {
        entries,
        payload_offset,
        leftover_bytes: leftover_bytes as usize,
    })
}

/// A bank holding only the entries at `keep` (table indexes, in the order given), copying each 76-byte table entry
/// as it is (name field and metadata bytes included) with its offset and length rewritten, then the entries' WAVE
/// files back to back. Indexes out of range are skipped. The result parses with [`parse_spc`] to the same names,
/// metadata and WAVE files.
pub fn write_spc_subset(bytes: &[u8], keep: &[usize]) -> Result<Vec<u8>, Error> {
    let bank = parse_spc(bytes)?;
    let kept: Vec<usize> = keep.iter().copied().filter(|&i| i < bank.entries.len()).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&(kept.len() as u32).to_le_bytes());
    let mut offset = 0u32;
    for &index in &kept {
        let at = 4 + index * SPC_ENTRY_BYTES as usize;
        let riff = bank.entries[index].wave.riff;
        out.extend_from_slice(&bytes[at..at + 68]);
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&(riff.len() as u32).to_le_bytes());
        offset += riff.len() as u32;
    }
    for &index in &kept {
        out.extend_from_slice(bank.entries[index].wave.riff);
    }
    Ok(out)
}

/// The byte ranges, within an SPC bank, of the `data` chunks of its 16-bit PCM entries, with their channel counts.
fn pcm16_data_ranges(bytes: &[u8]) -> Result<Vec<(usize, usize, usize)>, Error> {
    let bank = parse_spc(bytes)?;
    let base = bytes.as_ptr() as usize;
    Ok(bank
        .entries
        .iter()
        .filter(|entry| {
            let format = entry.wave.format;
            format.codec == 1 && format.bits_per_sample == 16 && format.channels > 0
        })
        .map(|entry| {
            let start = entry.wave.data.as_ptr() as usize - base;
            (
                start,
                entry.wave.data.len() & !1,
                usize::from(entry.wave.format.channels),
            )
        })
        .collect())
}

/// Rewrites, in a copy of an SPC bank, the `data` chunk of every 16-bit PCM entry so a general-purpose compressor
/// finds more redundancy, losslessly: each sample becomes its difference from the previous sample of its channel
/// (wrapping), then the low bytes of every sample are stored before the high bytes. Headers, names, loops and every
/// other entry are untouched, so the bank still parses and [`unfilter_spc_pcm`] (which reads the same headers)
/// restores the original bytes exactly. Engine sounds compress about 15% better with Zstandard this way.
pub fn filter_spc_pcm(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = bytes.to_vec();
    for (start, len, channels) in pcm16_data_ranges(bytes)? {
        let samples = len / 2;
        let src = &bytes[start..start + len];
        let mut previous = vec![0i16; channels];
        let dst = &mut out[start..start + len];
        for i in 0..samples {
            let value = i16::from_le_bytes([src[2 * i], src[2 * i + 1]]);
            let delta = value.wrapping_sub(previous[i % channels]);
            previous[i % channels] = value;
            let [low, high] = delta.to_le_bytes();
            dst[i] = low;
            dst[samples + i] = high;
        }
    }
    Ok(out)
}

/// Undoes [`filter_spc_pcm`].
pub fn unfilter_spc_pcm(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = bytes.to_vec();
    for (start, len, channels) in pcm16_data_ranges(bytes)? {
        let samples = len / 2;
        let src = &bytes[start..start + len];
        let mut previous = vec![0i16; channels];
        let dst = &mut out[start..start + len];
        for i in 0..samples {
            let delta = i16::from_le_bytes([src[i], src[samples + i]]);
            let value = previous[i % channels].wrapping_add(delta);
            previous[i % channels] = value;
            dst[2 * i..2 * i + 2].copy_from_slice(&value.to_le_bytes());
        }
    }
    Ok(out)
}

/// A record's stem: the bytes up to its first NUL, which must exist and not come first.
fn stem_of(record: &[u8]) -> Option<usize> {
    record.iter().position(|&byte| byte == 0).filter(|&end| end > 0)
}

/// Parses an MPC/VPC cue index, like `parseMpc`, with the same rejections in the same order.
///
/// When the count is non-zero and the file holds exactly that many 128-byte records, it is a paired speech table:
/// each record is a 64-byte cue stem and a 64-byte file stem. Otherwise it holds 64-byte records, the last one
/// partial only with [`ParseMpcOptions::allow_partial_trailing_entry`], and fewer than declared only with
/// [`ParseMpcOptions::allow_shortfall`].
pub fn parse_mpc(bytes: &[u8], options: ParseMpcOptions) -> Result<MpcIndex<'_>, Error> {
    if bytes.len() < 4 {
        return Err(Error::TruncatedMpcCount);
    }
    let declared_count = u32_at(bytes, 0);
    let payload = &bytes[4..];

    let paired_bytes = 2 * MPC_ENTRY_BYTES;
    if declared_count > 0 && payload.len() as u64 == u64::from(declared_count) * paired_bytes as u64 {
        let mut entries = Vec::with_capacity(declared_count as usize);
        for (index, record) in payload.chunks_exact(paired_bytes).enumerate() {
            let (cue, file) = record.split_at(MPC_ENTRY_BYTES);
            let cue_end = stem_of(cue).ok_or(Error::MissingStem { index })?;
            let file_end = stem_of(file).ok_or(Error::MissingFileStem { index })?;
            entries.push(MpcEntry {
                stem: ascii_name(cue, 0, cue_end)?,
                file_stem: Some(ascii_name(file, 0, file_end)?),
                metadata: &cue[cue_end + 1..],
            });
        }
        return Ok(MpcIndex {
            declared_count,
            entries,
            shortfall: 0,
        });
    }

    let remainder = payload.len() % MPC_ENTRY_BYTES;
    if remainder != 0 && !options.allow_partial_trailing_entry {
        return Err(Error::PartialEntry);
    }
    let present = payload.len().div_ceil(MPC_ENTRY_BYTES);
    let shortfall = i64::from(declared_count) - present as i64;
    if shortfall < 0 || (shortfall > 0 && !options.allow_shortfall) {
        return Err(Error::CountMismatch {
            declared: declared_count,
            present,
        });
    }

    let mut entries = Vec::with_capacity(present);
    for (index, record) in payload.chunks(MPC_ENTRY_BYTES).enumerate() {
        let end = stem_of(record).ok_or(Error::MissingStem { index })?;
        entries.push(MpcEntry {
            stem: ascii_name(record, 0, end)?,
            file_stem: None,
            metadata: &record[end + 1..],
        });
    }
    Ok(MpcIndex {
        declared_count,
        entries,
        // At most `declared_count`.
        shortfall: shortfall as u32,
    })
}

/// 0x475640: the track names of a music list (`FRONTEND.MPC`, `INGAME.MPC`) as the game's playlist gets them. It reads as
/// many records as the file declares, each into the same buffer; the two shipped files hold fewer, so their last name is
/// repeated (18 names of 12 tracks, 41 of 29).
pub fn playlist_names(bytes: &[u8]) -> Result<Vec<String>, Error> {
    let options = ParseMpcOptions {
        allow_shortfall: true,
        allow_partial_trailing_entry: true,
    };
    let index = parse_mpc(bytes, options)?;
    let mut names: Vec<String> = index.entries.iter().map(|e| e.stem.to_string()).collect();
    if let Some(last) = names.last().cloned() {
        // A wrong count must not ask for memory without end: the original's list has room for 16.
        names.resize((index.declared_count as usize).min(names.len() + 1024), last);
    }
    Ok(names)
}

#[cfg(test)]
mod tests;
