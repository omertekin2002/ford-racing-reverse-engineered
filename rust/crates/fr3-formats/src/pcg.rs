//! `graphics.pcg` UI texture collections: menus, loading screens, HUD sprites and backgrounds. Ports
//! `engine/src/formats/pcg.ts`.
//!
//! A collection is a 16-byte header (`count`, `year`, `creation_meta`, `reserved`), `count` 16-byte directory
//! entries (a `u32` offset relative to the payload base, then a 12-byte NUL-padded name) and, from the payload base
//! (the end of the directory rounded up to 128 bytes), one span per entry. A span is a 0x80-byte entry header and
//! the first plane's pixels, DXT3 blocks or RGB + inverted alpha, sometimes followed by extra bytes. Integers are
//! little-endian `u32`s.
//!
//! [`parse_pcg`] borrows from its input: each entry's payload is a slice of it, and so is its name when the name
//! is ASCII. [`decode_pcg_entry_rgba`] turns an entry into RGBA8 pixels.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use crate::dxt;

/// The size of the collection header and of each directory entry.
const HEADER_BYTES: u64 = 16;
/// The size of each entry's header, which its payload follows.
const ENTRY_HEADER_BYTES: u64 = 0x80;
/// How many characters `findPcgEntry`'s legacy fallback compares.
const SHORT_NAME_UNITS: usize = 8;

/// How an entry's payload is stored, chosen by its encoding selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PcgEncoding {
    /// Selector 1: BC2 blocks, 16 bytes per 4×4 texels (edge blocks cropped).
    Dxt3,
    /// Selector 0: 4 bytes per pixel, R, G, B and inverted alpha.
    RawRgbInva,
}

impl PcgEncoding {
    /// The name TypeScript's `PcgEncoding` uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dxt3 => "dxt3",
            Self::RawRgbInva => "raw-rgb-inva",
        }
    }
}

impl fmt::Display for PcgEncoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One graphic of a collection, like TypeScript's `PcgEntry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcgEntry<'a> {
    /// The directory name up to its first NUL, decoded as windows-1252 (what `TextDecoder("ascii")` decodes).
    pub name: Cow<'a, str>,
    /// Where the entry's header starts in the collection.
    pub offset: usize,
    /// From `offset` to the next distinct entry offset, or to the end of the collection.
    pub span_size: usize,
    /// Always 0: paletted entries are rejected.
    pub palette_selector: u32,
    pub encoding_selector: u32,
    pub encoding: PcgEncoding,
    pub stored_width: u32,
    pub stored_height: u32,
    pub logical_width: u32,
    pub logical_height: u32,
    pub tile_columns: u32,
    pub tile_rows: u32,
    /// Bit 0 of the word at 0x24.
    pub alpha_flag: bool,
    pub declared_payload_bytes: u32,
    /// The bytes in the span after the payload.
    pub extra_bytes: usize,
    /// The first plane's pixels: DXT3 blocks or RGB + inverted alpha.
    pub payload: &'a [u8],
}

/// A parsed `graphics.pcg` collection, like TypeScript's `PcgCollection`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcgCollection<'a> {
    pub count: u32,
    pub year: u32,
    pub creation_meta: u32,
    pub reserved: u32,
    /// The end of the directory rounded up to 128 bytes, where entry offsets count from.
    pub payload_base: usize,
    /// In directory order. Entries with the same offset share one span.
    pub entries: Vec<PcgEntry<'a>>,
}

/// Where a UI texture path points, like TypeScript's `UiTextureTarget`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UiTextureTarget {
    /// The collection's path, lowercased: `graphics/game/graphics.pcg`.
    pub pcg_path: String,
    /// The entry's name, lowercased: `startus`.
    pub entry_name: String,
    /// The canonical registered key: lowercased, with forward slashes and a `.psd` suffix.
    pub registered_key: String,
}

/// Why a collection could not be parsed or an entry decoded. The messages match TypeScript's.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Fewer than 16 bytes.
    TooSmall { len: usize },
    /// The directory, rounded up to the payload base, runs past the end of the collection. `payload_base` is the
    /// one TypeScript computes, whose 32-bit `&` wraps it for counts of 2^27 - 8 and more.
    DirectoryPastEof { payload_base: i32, len: usize },
    /// The directory runs past the end of the collection, but a wrapped payload base passed the EOF check, so
    /// TypeScript throws when a `DataView` read leaves the collection, with V8's message.
    DirectoryReadOutOfBounds { len: usize },
    /// An entry's span is shorter than its header or runs past the end of the collection.
    EntryOutOfBounds { name: String, start: u64, end: u64 },
    /// An entry with a non-zero palette selector.
    Paletted { name: String, palette_selector: u32 },
    /// An encoding selector other than 0 or 1.
    UnsupportedEncoding { name: String, selector: u32 },
    /// The payload size the dimensions call for isn't the declared one.
    SizeMismatch {
        name: String,
        computed: u128,
        declared: u32,
    },
    /// The payload runs past the end of the entry's span.
    PayloadTruncated { name: String, payload_end: u64, end: u64 },
    /// The DXT3 decoder rejected an entry's dimensions or payload.
    Dxt(dxt::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooSmall { len } => write!(f, "PCG too small ({len} bytes)"),
            Self::DirectoryPastEof { payload_base, len } => {
                write!(f, "PCG directory extends past EOF ({payload_base} > {len})")
            }
            Self::DirectoryReadOutOfBounds { .. } => f.write_str("Offset is outside the bounds of the DataView"),
            Self::EntryOutOfBounds { name, start, end } => {
                write!(f, "PCG entry \"{name}\" out of bounds ({start}..{end})")
            }
            Self::Paletted { name, palette_selector } => {
                write!(
                    f,
                    "Unsupported paletted PCG entry \"{name}\" (paletteSelector={palette_selector})"
                )
            }
            Self::UnsupportedEncoding { name, selector } => {
                write!(f, "Unsupported PCG encoding selector {selector} on \"{name}\"")
            }
            // TypeScript computes the size in doubles, which round it once, as this conversion does, and prints
            // them without an exponent below 1e21, which holds every product of two u32 dimensions and 16.
            Self::SizeMismatch {
                name,
                computed,
                declared,
            } => write!(
                f,
                "PCG entry \"{name}\" size mismatch: computed {} != declared {declared}",
                *computed as f64
            ),
            Self::PayloadTruncated { name, payload_end, end } => {
                write!(f, "PCG entry \"{name}\" payload truncated ({payload_end} > {end})")
            }
            Self::Dxt(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Dxt(error) => Some(error),
            _ => None,
        }
    }
}

impl From<dxt::Error> for Error {
    fn from(error: dxt::Error) -> Self {
        Self::Dxt(error)
    }
}

/// The code points windows-1252 gives bytes 0x80 to 0x9f. WHATWG maps its five undefined bytes to the C1 controls.
const WINDOWS_1252_HIGH: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{2c6}', '\u{2030}',
    '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}',
    '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}',
    '\u{17e}', '\u{178}',
];

/// Decodes like WHATWG's `TextDecoder("ascii")`, which is windows-1252 and never fails. Borrows ASCII input.
pub(crate) fn decode_windows_1252(bytes: &[u8]) -> Cow<'_, str> {
    if bytes.is_ascii() {
        // ASCII is UTF-8, so this never fails.
        return std::str::from_utf8(bytes).map_or_else(|_| Cow::Owned(String::new()), Cow::Borrowed);
    }
    let decoded = bytes.iter().map(|&byte| match byte {
        0x80..=0x9f => WINDOWS_1252_HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    });
    Cow::Owned(decoded.collect())
}

fn u32_at(bytes: &[u8], pos: usize) -> Option<u32> {
    bytes.get(pos..)?.first_chunk().map(|word| u32::from_le_bytes(*word))
}

/// Parses a `graphics.pcg` collection, like `parsePcg`, with the same rejections in the same order.
///
/// Offsets are computed without wrapping, in `u64`s on every target. TypeScript rounds the directory end up to the
/// payload base with a 32-bit `&`, which wraps for huge counts; the errors report what TypeScript reports then, and
/// the two only diverge on collections of 2 GiB or more, where a wrapped payload base would fit in TypeScript.
pub fn parse_pcg(bytes: &[u8]) -> Result<PcgCollection<'_>, Error> {
    let len = bytes.len();
    let word = |pos: usize| u32_at(bytes, pos).ok_or(Error::TooSmall { len });
    if len < HEADER_BYTES as usize {
        return Err(Error::TooSmall { len });
    }
    let (count, year, creation_meta, reserved) = (word(0)?, word(4)?, word(8)?, word(12)?);

    let directory_end = HEADER_BYTES + u64::from(count) * HEADER_BYTES;
    let payload_base = (directory_end + 127) & !127;
    // JavaScript's `(dirEnd + 127) & ~127` takes the low 32 bits as a signed integer.
    let js_payload_base = ((directory_end + 127) as u32 as i32) & !127;
    if i64::from(js_payload_base) > len as i64 {
        return Err(Error::DirectoryPastEof {
            payload_base: js_payload_base,
            len,
        });
    }
    if payload_base > len as u64 {
        return Err(Error::DirectoryReadOutOfBounds { len });
    }
    // The checks above put the whole directory, and so `count` entries, inside the input.
    let payload_base = payload_base as usize;

    let directory: Vec<(u64, Cow<'_, str>)> = bytes[HEADER_BYTES as usize..]
        .as_chunks::<16>()
        .0
        .iter()
        .take(count as usize)
        .map(|record| {
            let (offset, name) = record.split_at(4);
            let relative = u32::from_le_bytes([offset[0], offset[1], offset[2], offset[3]]);
            let name = name.split(|&byte| byte == 0).next().unwrap_or(&[]);
            (payload_base as u64 + u64::from(relative), decode_windows_1252(name))
        })
        .collect();

    // Each distinct start runs to the next one, or to the end of the collection. Duplicates share one span.
    let mut span_ends = BTreeMap::new();
    for &(start, _) in &directory {
        span_ends.insert(start, len as u64);
    }
    let starts: Vec<u64> = span_ends.keys().copied().collect();
    for pair in starts.windows(2) {
        span_ends.insert(pair[0], pair[1]);
    }

    let mut entries = Vec::with_capacity(directory.len());
    for (start, name) in directory {
        let end = span_ends[&start];
        if start + ENTRY_HEADER_BYTES > end || end > len as u64 {
            return Err(Error::EntryOutOfBounds {
                name: name.into_owned(),
                start,
                end,
            });
        }
        // In bounds: the header ends inside the collection.
        let (start, end) = (start as usize, end as usize);
        let header = &bytes[start..start + ENTRY_HEADER_BYTES as usize];
        let field = |pos: usize| u32_at(header, pos).unwrap_or(0);
        let palette_selector = field(0x00);
        let encoding_selector = field(0x04);
        let stored_width = field(0x08);
        let stored_height = field(0x0c);
        let logical_width = field(0x10);
        let logical_height = field(0x14);
        let tile_columns = field(0x1c);
        let tile_rows = field(0x20);
        let alpha_flag = field(0x24) & 1 != 0;
        let declared_payload_bytes = field(0x28);

        if palette_selector != 0 {
            return Err(Error::Paletted {
                name: name.into_owned(),
                palette_selector,
            });
        }
        let (width, height) = (u128::from(stored_width), u128::from(stored_height));
        let (encoding, computed) = match encoding_selector {
            1 => (PcgEncoding::Dxt3, 16 * width.div_ceil(4) * height.div_ceil(4)),
            0 => (PcgEncoding::RawRgbInva, 4 * width * height),
            selector => {
                return Err(Error::UnsupportedEncoding {
                    name: name.into_owned(),
                    selector,
                });
            }
        };
        if computed != u128::from(declared_payload_bytes) {
            return Err(Error::SizeMismatch {
                name: name.into_owned(),
                computed,
                declared: declared_payload_bytes,
            });
        }
        let payload_start = start + ENTRY_HEADER_BYTES as usize;
        let payload_end = payload_start as u64 + u64::from(declared_payload_bytes);
        if payload_end > end as u64 {
            return Err(Error::PayloadTruncated {
                name: name.into_owned(),
                payload_end,
                end: end as u64,
            });
        }
        let payload_end = payload_end as usize;

        entries.push(PcgEntry {
            name,
            offset: start,
            span_size: end - start,
            palette_selector,
            encoding_selector,
            encoding,
            stored_width,
            stored_height,
            logical_width,
            logical_height,
            tile_columns,
            tile_rows,
            alpha_flag,
            declared_payload_bytes,
            extra_bytes: end - payload_end,
            payload: &bytes[payload_start..payload_end],
        });
    }

    Ok(PcgCollection {
        count,
        year,
        creation_meta,
        reserved,
        payload_base,
        entries,
    })
}

/// Decodes an entry to tightly packed RGBA8 at its stored dimensions, like `decodePcgEntryRgba`.
///
/// DXT3 entries go through [`dxt::decode_dxt3`]. Raw entries hold R, G, B and 255 - alpha (the TypeScript engine took them
/// for B, G, R: its title cars are blue, the original's red). Bytes after the last whole pixel, which [`parse_pcg`] never
/// returns, are dropped.
pub fn decode_pcg_entry_rgba(entry: &PcgEntry<'_>) -> Result<Vec<u8>, Error> {
    match entry.encoding {
        PcgEncoding::Dxt3 => Ok(dxt::decode_dxt3(
            entry.payload,
            entry.stored_width,
            entry.stored_height,
        )?),
        PcgEncoding::RawRgbInva => {
            let (pixels, _) = entry.payload.as_chunks::<4>();
            Ok(pixels.iter().flat_map(|&[r, g, b, a]| [r, g, b, 255 - a]).collect())
        }
    }
}

/// The first `SHORT_NAME_UNITS` UTF-16 code units, as JavaScript's `slice(0, 8)` takes them.
fn short_name(name: &str) -> impl Iterator<Item = u16> + '_ {
    name.encode_utf16().take(SHORT_NAME_UNITS)
}

/// Finds an entry like `findPcgEntry`: the first whose name matches case-insensitively, or else the first whose
/// name's first 8 UTF-16 code units match the target's, both lowercased.
pub fn find_pcg_entry<'c, 'a>(collection: &'c PcgCollection<'a>, name: &str) -> Option<&'c PcgEntry<'a>> {
    let index = find_name(collection.entries.iter().map(|entry| &*entry.name), name)?;
    collection.entries.get(index)
}

/// The rule of [`find_pcg_entry`]: the place of a name among those of a collection.
pub fn find_name<'n>(names: impl Iterator<Item = &'n str>, name: &str) -> Option<usize> {
    let target = name.to_lowercase();
    let names: Vec<String> = names.map(str::to_lowercase).collect();
    (names.iter().position(|name| *name == target))
        .or_else(|| names.iter().position(|name| short_name(name).eq(short_name(&target))))
}

/// The head of a collection, that is what stands before its pictures: for a reader that does not want to have all of them in memory.
#[derive(Clone, Debug)]
pub struct Head {
    bytes: Vec<u8>,
}

impl Head {
    /// Bytes of the head of a collection with these first 16 bytes.
    pub fn len_of(start: &[u8]) -> Option<usize> {
        let count = u32_at(start, 0)? as usize;
        Some((16 + 16 * count).next_multiple_of(128))
    }

    /// The head of a collection; what follows it in `bytes` is left out.
    pub fn new(mut bytes: Vec<u8>) -> Option<Self> {
        let len = Self::len_of(&bytes).filter(|&len| len <= bytes.len())?;
        bytes.truncate(len);
        Some(Self { bytes })
    }

    fn records(&self) -> impl Iterator<Item = &[u8; 16]> {
        let count = u32_at(&self.bytes, 0).unwrap_or(0) as usize;
        self.bytes[16..].as_chunks::<16>().0.iter().take(count)
    }

    /// Where the entries begin in the collection, in the order of the directory.
    pub fn offsets(&self) -> impl Iterator<Item = usize> {
        self.records()
            .map(|r| self.bytes.len() + u32::from_le_bytes([r[0], r[1], r[2], r[3]]) as usize)
    }

    /// Their names.
    pub fn names(&self) -> Vec<Cow<'_, str>> {
        self.records()
            .map(|r| decode_windows_1252(r[4..].split(|&byte| byte == 0).next().unwrap_or(&[])))
            .collect()
    }

    /// A collection with one of the entries; `span` are its bytes up to the next one.
    pub fn with_one(&self, index: usize, span: &[u8]) -> Option<Vec<u8>> {
        let record = self.records().nth(index)?;
        let mut out = 1u32.to_le_bytes().to_vec();
        out.extend(&self.bytes[4..16]);
        out.extend([0; 4]);
        out.extend(&record[4..]);
        out.resize(128, 0);
        out.extend(span);
        Some(out)
    }

    /// The collection without pixels: `headers` are the first [`Head::ENTRY`] bytes of each entry.
    pub fn with_headers<'h>(&self, headers: impl Iterator<Item = &'h [u8]>) -> Vec<u8> {
        let mut out = self.bytes.clone();
        for (i, header) in headers.enumerate() {
            let offset = (out.len() - self.bytes.len()) as u32;
            out[16 + 16 * i..20 + 16 * i].copy_from_slice(&offset.to_le_bytes());
            out.extend(header);
            out.resize(self.bytes.len() + (i + 1) * Self::ENTRY, 0);
        }
        out
    }

    /// Bytes before the pixels of an entry.
    pub const ENTRY: usize = ENTRY_HEADER_BYTES as usize;
}

/// What JavaScript's `String.prototype.trim` strips: `WhiteSpace` and `LineTerminator`, which differ from
/// Rust's `char::is_whitespace` in U+FEFF (stripped) and U+0085 (kept).
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// Resolves a UI `:TEXTURE_ENUM` or `:CREATE_TEXTURE_GRAPHIC` path, like `resolveUiTextureRef`:
/// `GRAPHICS\GAME\STARTUS.PSD` is entry `startus` of `graphics/game/graphics.pcg`, registered as
/// `graphics/game/startus.psd`. Trims whitespace, then one leading and one trailing `"`, turns backslashes into
/// slashes and drops leading slashes. Empty and `none` paths are `None`, and a path without a directory points
/// into `graphics.pcg`.
pub fn resolve_ui_texture_ref(raw: &str) -> Option<UiTextureTarget> {
    let trimmed = raw.trim_matches(is_js_whitespace);
    let unquoted = trimmed.strip_prefix('"').unwrap_or(trimmed);
    let unquoted = unquoted.strip_suffix('"').unwrap_or(unquoted);
    let slashed = unquoted.replace('\\', "/");
    let cleaned = slashed.trim_start_matches('/');
    let lower = cleaned.to_lowercase();
    if cleaned.is_empty() || lower == "none" {
        return None;
    }

    let without_ext = lower.strip_suffix(".psd").unwrap_or(&lower);
    let registered_key = format!("{without_ext}.psd");
    Some(match without_ext.rsplit_once('/') {
        None => UiTextureTarget {
            pcg_path: "graphics.pcg".to_owned(),
            entry_name: without_ext.to_owned(),
            registered_key,
        },
        Some((dir, entry_name)) => UiTextureTarget {
            pcg_path: format!("{dir}/graphics.pcg"),
            entry_name: entry_name.to_owned(),
            registered_key,
        },
    })
}

#[cfg(test)]
mod tests;
