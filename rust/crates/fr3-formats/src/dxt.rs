//! `textures.DXT` texture archives and their pixel decoders. Ports `engine/src/formats/dxt.ts`.
//!
//! An archive is three groups of palettes (256-entry, 16-entry and supplementary 256-entry) followed by texture
//! records in file order, which is also texture selector order. Integers are little-endian `u32`s.
//!
//! [`parse_textures_dxt`] borrows from its input: palettes, names and mip payloads are slices of it. The decoders
//! turn one mip's payload into RGBA8 pixels.

use std::fmt;

/// The 256-entry palettes: 256 × 4 bytes each.
pub const PALETTE256_BYTES: usize = 1024;
/// The 16-entry palettes: 16 × 4 bytes each.
pub const PALETTE16_BYTES: usize = 64;

/// JavaScript's `Number.MAX_SAFE_INTEGER`, the largest size `mipChainByteSize` accepts.
const MAX_SAFE_INTEGER: u128 = (1 << 53) - 1;
/// The most extra mip levels `mipChainByteSize` accepts.
const MAX_EXTRA_MIPS: u32 = 16;
/// The largest width or height a record may have for [`is_plausible_record_at`] to accept it.
const MAX_PLAUSIBLE_DIMENSION: u32 = 8192;

/// How a texture's mip payloads are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Storage {
    /// BC1 blocks, 8 bytes per 4×4 texels.
    Dxt1,
    /// BC2 blocks, 16 bytes per 4×4 texels: explicit 4-bit alpha then a BC1 colour block.
    Dxt3,
    /// 4 bytes per pixel: R, G, B and inverted alpha (decoded by [`decode_r8g8b8t8`]).
    A8R8G8B8,
    /// 3 bytes per pixel: R, G, B.
    R8G8B8,
}

impl Storage {
    /// The name TypeScript's `TextureStorage` uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dxt1 => "dxt1",
            Self::Dxt3 => "dxt3",
            Self::A8R8G8B8 => "a8r8g8b8",
            Self::R8G8B8 => "r8g8b8",
        }
    }

    /// The payload size of one `width` × `height` mip, or `None` when a compressed mip isn't a whole number of
    /// blocks. Wide enough that no `u32` dimensions overflow it.
    fn mip_bytes(self, width: u32, height: u32) -> Option<u128> {
        let (width, height) = (u128::from(width), u128::from(height));
        match self {
            Self::Dxt1 | Self::Dxt3 if width % 4 != 0 || height % 4 != 0 => None,
            Self::Dxt1 => Some(width / 4 * (height / 4) * 8),
            Self::Dxt3 => Some(width / 4 * (height / 4) * 16),
            Self::A8R8G8B8 => Some(width * height * 4),
            Self::R8G8B8 => Some(width * height * 3),
        }
    }
}

impl fmt::Display for Storage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One mip level's dimensions and raw payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mip<'a> {
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
}

/// A texture record with pixel data.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture<'a> {
    pub name: &'a str,
    pub flags: u32,
    /// 1, 2, 3 or 5. Classes 1 and 5 are opaque (`fr3.exe` 0x442635 normalizes 1 to 5).
    pub format_class: u32,
    pub storage: Storage,
    pub scalar: f32,
    pub palette_selector: u32,
    pub color_metadata: u32,
    /// Level 0 first, each level half the size of the one before (rounded down).
    pub mips: Vec<Mip<'a>>,
}

/// One record of an archive.
#[derive(Clone, Debug, PartialEq)]
pub enum TextureRecord<'a> {
    /// A record with flag bit 0 set, which names a texture but stores no pixels.
    Reference {
        name: &'a str,
        flags: u32,
    },
    Texture(Texture<'a>),
}

impl<'a> TextureRecord<'a> {
    pub fn name(&self) -> &'a str {
        match self {
            Self::Reference { name, .. } => name,
            Self::Texture(texture) => texture.name,
        }
    }

    pub fn flags(&self) -> u32 {
        match self {
            Self::Reference { flags, .. } => *flags,
            Self::Texture(texture) => texture.flags,
        }
    }
}

/// A parsed `textures.DXT` archive.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureArchive<'a> {
    pub palettes256: &'a [[u8; PALETTE256_BYTES]],
    pub palettes16: &'a [[u8; PALETTE16_BYTES]],
    pub supplementary_palettes256: &'a [[u8; PALETTE256_BYTES]],
    /// File order, which is also texture selector order. Names can repeat across liveries.
    pub textures: Vec<TextureRecord<'a>>,
    /// Number of records the header declares. The original (0x4420e0) reads no others.
    pub declared: usize,
}

/// Why an archive could not be parsed or a mip decoded. The messages match TypeScript's.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A field or payload runs past the end of the archive.
    Truncated { offset: usize, need: u128 },
    /// A record's name is empty, not NUL-terminated, has an inner NUL or is not UTF-8; or, for a record past the
    /// declared count, is not printable ASCII.
    InvalidName { record: usize },
    /// A format class other than 1, 2, 3 or 5.
    UnsupportedClass { class: u32, name: String },
    /// A mip level is empty, or a compressed one isn't a whole number of 4×4 blocks.
    InvalidMipDimensions { width: u32, height: u32, name: String },
    /// Bytes past the declared records that don't parse as valid records to the end of the archive.
    TrailingBytes { offset: usize },
    /// Zero, or too large, DXT decode dimensions.
    InvalidDxtDimensions,
    /// A payload whose length doesn't fit its storage (`"DXT"`, `"A8R8G8B8"`, `"R8G8B8"` or `"R8G8B8T8"`).
    InvalidPayloadSize(&'static str),
    /// [`decode_texture_mip`] was asked for a level the texture doesn't have.
    MissingMip { level: usize, name: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset, need } => write!(f, "Truncated textures.DXT at {offset} (need {need} bytes)"),
            Self::InvalidName { record } => write!(f, "Invalid textures.DXT name at record {record}"),
            Self::UnsupportedClass { class, name } => write!(f, "Unsupported texture class {class} for {name}"),
            Self::InvalidMipDimensions { width, height, name } => {
                write!(f, "Invalid mip dimensions {width}x{height} for {name}")
            }
            Self::TrailingBytes { offset } => write!(f, "Trailing textures.DXT bytes at {offset}"),
            Self::InvalidDxtDimensions => f.write_str("Invalid DXT dimensions"),
            Self::InvalidPayloadSize(kind) => write!(f, "Invalid {kind} payload size"),
            Self::MissingMip { level, name } => write!(f, "Missing mip level {level} for {name}"),
        }
    }
}

impl std::error::Error for Error {}

/// Format classes TypeScript's `isSupportedFormatClass` accepts.
fn is_supported_format_class(class: u32) -> bool {
    matches!(class, 1 | 2 | 3 | 5)
}

/// Like `isPrintableAsciiName`: 2 to 256 bytes, printable ASCII, NUL-terminated.
fn is_printable_ascii_name(raw: &[u8]) -> bool {
    match raw.split_last() {
        Some((0, text)) if (2..=256).contains(&raw.len()) => text.iter().all(|byte| (0x20..=0x7e).contains(byte)),
        _ => false,
    }
}

/// The byte size of a whole mip chain, like `mipChainByteSize`: `None` when the dimensions are zero, there are
/// more than 16 extra levels, a compressed level isn't whole blocks, or the total passes `MAX_SAFE_INTEGER`.
fn mip_chain_byte_size(width: u32, height: u32, extra_mip_count: u32, storage: Storage) -> Option<u128> {
    if width == 0 || height == 0 || extra_mip_count > MAX_EXTRA_MIPS {
        return None;
    }
    let (mut mip_width, mut mip_height, mut total) = (width, height, 0u128);
    for _ in 0..=extra_mip_count {
        if mip_width == 0 || mip_height == 0 {
            return None;
        }
        total += storage.mip_bytes(mip_width, mip_height)?;
        if total > MAX_SAFE_INTEGER {
            return None;
        }
        mip_width /= 2;
        mip_height /= 2;
    }
    Some(total)
}

fn u32_at(bytes: &[u8], pos: usize) -> Option<u32> {
    bytes.get(pos..)?.first_chunk().map(|word| u32::from_le_bytes(*word))
}

/// Like `isPlausibleRecordAt`: whether a record that looks real starts at `pos`. Used to find where a record
/// without flag `0x10` really ends.
fn is_plausible_record_at(bytes: &[u8], pos: usize) -> bool {
    let (Some(flags), Some(name_length)) = (u32_at(bytes, pos), u32_at(bytes, pos.saturating_add(4))) else {
        return false;
    };
    let name_start = pos + 8;
    let Some(name) = usize::try_from(name_length)
        .ok()
        .and_then(|length| bytes.get(name_start..name_start.checked_add(length)?))
    else {
        return false;
    };
    if !is_printable_ascii_name(name) {
        return false;
    }
    if flags & 1 != 0 {
        return true;
    }
    let meta = name_start + name.len();
    if bytes.len() < meta + 28 {
        return false;
    }
    let field = |index: usize| u32_at(bytes, meta + index * 4).unwrap_or(0);
    let (class, extra, width, height) = (field(0), field(1), field(3), field(4));
    is_supported_format_class(class)
        && extra <= MAX_EXTRA_MIPS
        && (1..=MAX_PLAUSIBLE_DIMENSION).contains(&width)
        && (1..=MAX_PLAUSIBLE_DIMENSION).contains(&height)
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    fn remaining(&self) -> usize {
        self.bytes.len() - self.offset
    }

    fn take(&mut self, length: u128) -> Result<&'a [u8], Error> {
        let truncated = Error::Truncated {
            offset: self.offset,
            need: length,
        };
        let length = usize::try_from(length).map_err(|_| truncated.clone())?;
        let bytes = self
            .bytes
            .get(self.offset..)
            .and_then(|rest| rest.get(..length))
            .ok_or(truncated)?;
        self.offset += length;
        Ok(bytes)
    }

    fn word(&mut self) -> Result<[u8; 4], Error> {
        let truncated = Error::Truncated {
            offset: self.offset,
            need: 4,
        };
        let word = *self
            .bytes
            .get(self.offset..)
            .and_then(<[u8]>::first_chunk)
            .ok_or(truncated)?;
        self.offset += 4;
        Ok(word)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        self.word().map(u32::from_le_bytes)
    }

    fn palettes<const N: usize>(&mut self, count: u32) -> Result<&'a [[u8; N]], Error> {
        let group = self.take(u128::from(count) * N as u128)?;
        Ok(group.as_chunks().0)
    }

    /// Whether a record payload ending at `end` (an absolute offset, possibly past the archive) is followed by
    /// the end of the archive (when `allow_eof_after`) or by a plausible record.
    fn ends_plausibly(&self, end: Option<u128>, allow_eof_after: bool) -> bool {
        let len = self.bytes.len();
        match end.and_then(|end| usize::try_from(end).ok()) {
            Some(end) if end <= len => (allow_eof_after && end == len) || is_plausible_record_at(self.bytes, end),
            _ => false,
        }
    }

    /// Like `readRecord`. `strict_trailing` additionally requires a printable ASCII name.
    fn record(
        &mut self,
        record_index: usize,
        allow_eof_after: bool,
        strict_trailing: bool,
    ) -> Result<TextureRecord<'a>, Error> {
        let flags = self.u32()?;
        let name_length = self.u32()?;
        let raw_name = self.take(name_length.into())?;
        let invalid_name = Error::InvalidName { record: record_index };
        let text = match raw_name.split_last() {
            Some((0, text)) if !text.contains(&0) && (!strict_trailing || is_printable_ascii_name(raw_name)) => text,
            _ => return Err(invalid_name),
        };
        // `TextDecoder` with `fatal: true`, which also drops a leading byte order mark.
        let name = std::str::from_utf8(text).map_err(|_| invalid_name)?;
        let name = name.strip_prefix('\u{feff}').unwrap_or(name);

        if flags & 1 != 0 {
            return Ok(TextureRecord::Reference { name, flags });
        }

        let format_class = self.u32()?;
        let extra_mip_count = self.u32()?;
        let scalar = f32::from_le_bytes(self.word()?);
        let width = self.u32()?;
        let height = self.u32()?;
        let palette_selector = self.u32()?;
        let color_metadata = self.u32()?;
        if !is_supported_format_class(format_class) {
            return Err(Error::UnsupportedClass {
                class: format_class,
                name: name.to_owned(),
            });
        }

        let opaque = matches!(format_class, 1 | 5);
        let uncompressed = if opaque { Storage::R8G8B8 } else { Storage::A8R8G8B8 };
        let mut storage = match (flags & 0x10 != 0, format_class) {
            (true, _) => uncompressed,
            (false, 3) => Storage::Dxt3,
            (false, _) => Storage::Dxt1,
        };

        // Some assets (e.g. DTOWN3F/R SHADOW_HDR) omit flag 0x10 despite storing uncompressed pixels.
        if flags & 0x10 == 0 {
            let end_of = |storage| {
                mip_chain_byte_size(width, height, extra_mip_count, storage).map(|size| self.offset as u128 + size)
            };
            if !self.ends_plausibly(end_of(storage), allow_eof_after)
                && self.ends_plausibly(end_of(uncompressed), allow_eof_after)
            {
                storage = uncompressed;
            }
        }

        let mut mips = Vec::new();
        let (mut mip_width, mut mip_height) = (width, height);
        // Bounded: each pass halves the dimensions, and a zero one is an error.
        for _ in 0..=extra_mip_count {
            let size = match storage.mip_bytes(mip_width, mip_height) {
                Some(size) if mip_width != 0 && mip_height != 0 => size,
                _ => {
                    let name = name.to_owned();
                    return Err(Error::InvalidMipDimensions {
                        width: mip_width,
                        height: mip_height,
                        name,
                    });
                }
            };
            mips.push(Mip {
                width: mip_width,
                height: mip_height,
                data: self.take(size)?,
            });
            mip_width /= 2;
            mip_height /= 2;
        }

        Ok(TextureRecord::Texture(Texture {
            name,
            flags,
            format_class,
            storage,
            scalar,
            palette_selector,
            color_metadata,
            mips,
        }))
    }
}

/// Parses a `textures.DXT` archive, like `parseTexturesDxt`.
///
/// Matches TypeScript's edge cases: records without flag `0x10` whose compressed size doesn't end at the end of
/// the archive or at a plausible record fall back to uncompressed storage when that size does; valid
/// printable-name records past the declared count are kept (CAPRI_78/85/87), any other trailing bytes are an
/// error; and the header's name byte count, which some mod tools leave stale, is ignored.
pub fn parse_textures_dxt(bytes: &[u8]) -> Result<TextureArchive<'_>, Error> {
    let mut reader = Reader { bytes, offset: 0 };
    let count256 = reader.u32()?;
    let count16 = reader.u32()?;
    let supplementary_count = reader.u32()?;
    let palettes256 = reader.palettes(count256)?;
    let palettes16 = reader.palettes(count16)?;
    let supplementary_palettes256 = reader.palettes(supplementary_count)?;
    let count = reader.u32()?;
    let _name_bytes = reader.u32()?;

    let mut textures = Vec::new();
    // Bounded by the archive's size: every record takes at least 9 bytes.
    for index in 0..count {
        textures.push(reader.record(index as usize, index == count - 1, false)?);
    }

    // Some assets (e.g. CAPRI_78/85/87) append valid texture records past the declared header count.
    let trailing_start = reader.offset;
    while reader.remaining() > 0 {
        let record = reader
            .record(textures.len(), true, true)
            .map_err(|_| Error::TrailingBytes { offset: trailing_start })?;
        textures.push(record);
    }

    Ok(TextureArchive {
        palettes256,
        palettes16,
        supplementary_palettes256,
        textures,
        declared: count as usize,
    })
}

fn write_rgb565(entry: &mut [u8], packed: u16) {
    let (r, g, b) = ((packed >> 11) as u8, ((packed >> 5) & 63) as u8, (packed & 31) as u8);
    entry[0] = (r << 3) | (r >> 2);
    entry[1] = (g << 2) | (g >> 4);
    entry[2] = (b << 3) | (b >> 2);
    entry[3] = 255;
}

/// Like `decodeBlocks`. `width` and `height` need not be multiples of 4: edge blocks are cropped.
fn decode_blocks(data: &[u8], width: u32, height: u32, explicit_alpha: bool) -> Result<Vec<u8>, Error> {
    let output_size = u128::from(width) * u128::from(height) * 4;
    if width == 0 || height == 0 || output_size > MAX_SAFE_INTEGER {
        return Err(Error::InvalidDxtDimensions);
    }
    let (columns, rows) = (width.div_ceil(4) as usize, height.div_ceil(4) as usize);
    let block_bytes = if explicit_alpha { 16 } else { 8 };
    if data.len() as u128 != columns as u128 * rows as u128 * block_bytes as u128 {
        return Err(Error::InvalidPayloadSize("DXT"));
    }
    // The payload check above bounds the output to 8× the payload, so this fits in memory.
    let output_size = usize::try_from(output_size).map_err(|_| Error::InvalidDxtDimensions)?;
    let (width, height) = (width as usize, height as usize);

    let mut pixels = vec![0u8; output_size];
    let mut palette = [0u8; 16];
    for (index, block) in data.chunks_exact(block_bytes).enumerate() {
        let (row, column) = (index / columns, index % columns);
        let (alpha, color) = block.split_at(block_bytes - 8);
        let color0 = u16::from_le_bytes([color[0], color[1]]);
        let color1 = u16::from_le_bytes([color[2], color[3]]);
        let selectors = u32::from_le_bytes([color[4], color[5], color[6], color[7]]);
        let transparent = !explicit_alpha && color0 <= color1;
        write_rgb565(&mut palette[0..4], color0);
        write_rgb565(&mut palette[4..8], color1);
        for channel in 0..3 {
            let (a, b) = (u16::from(palette[channel]), u16::from(palette[4 + channel]));
            // TypeScript stores the fractions into a Uint8Array, which truncates them.
            palette[8 + channel] = (if transparent { (a + b) / 2 } else { (2 * a + b) / 3 }) as u8;
            palette[12 + channel] = if transparent { 0 } else { ((a + 2 * b) / 3) as u8 };
        }
        palette[11] = 255;
        palette[15] = if transparent { 0 } else { 255 };

        for y in 0..4.min(height - row * 4) {
            for x in 0..4.min(width - column * 4) {
                let texel = y * 4 + x;
                let source = ((selectors >> (texel * 2)) & 3) as usize * 4;
                let target = ((row * 4 + y) * width + column * 4 + x) * 4;
                let pixel = &mut pixels[target..target + 4];
                pixel[..3].copy_from_slice(&palette[source..source + 3]);
                pixel[3] = if explicit_alpha {
                    ((alpha[texel >> 1] >> ((texel & 1) * 4)) & 15) * 17
                } else {
                    palette[source + 3]
                };
            }
        }
    }
    Ok(pixels)
}

/// Decodes BC1 blocks to RGBA8, like `decodeDxt1`. A block with `color0 <= color1` uses the 3-colour mode,
/// whose fourth entry is transparent black.
pub fn decode_dxt1(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, Error> {
    decode_blocks(data, width, height, false)
}

/// Decodes BC2 blocks (4-bit explicit alpha) to RGBA8, like `decodeDxt3`.
pub fn decode_dxt3(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, Error> {
    decode_blocks(data, width, height, true)
}

/// Converts little-endian A8R8G8B8 words from BGRA byte order into RGBA, like `decodeA8R8G8B8`.
/// [`decode_texture_mip`] doesn't use it: `Storage::A8R8G8B8` payloads are R8G8B8T8.
pub fn decode_a8r8g8b8(data: &[u8]) -> Result<Vec<u8>, Error> {
    let (pixels, []) = data.as_chunks::<4>() else {
        return Err(Error::InvalidPayloadSize("A8R8G8B8"));
    };
    Ok(pixels.iter().flat_map(|&[b, g, r, a]| [r, g, b, a]).collect())
}

/// Expands 24-bit RGB payloads (`fr3.exe` 0x424640) into opaque RGBA, like `decodeR8G8B8`.
pub fn decode_r8g8b8(data: &[u8]) -> Result<Vec<u8>, Error> {
    let (pixels, []) = data.as_chunks::<3>() else {
        return Err(Error::InvalidPayloadSize("R8G8B8"));
    };
    Ok(pixels.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect())
}

/// Decodes 32-bit payloads stored as RGB + inverted alpha (`fr3.exe` 0x424bd0 / 0x424ee0), like `decodeR8G8B8T8`.
pub fn decode_r8g8b8t8(data: &[u8]) -> Result<Vec<u8>, Error> {
    let (pixels, []) = data.as_chunks::<4>() else {
        return Err(Error::InvalidPayloadSize("R8G8B8T8"));
    };
    Ok(pixels.iter().flat_map(|&[r, g, b, t]| [r, g, b, 255 - t]).collect())
}

/// Decodes one mip level of a texture to RGBA8, like `decodeTextureMip`.
pub fn decode_texture_mip(texture: &Texture<'_>, level: usize) -> Result<Vec<u8>, Error> {
    let mip = texture.mips.get(level).ok_or_else(|| Error::MissingMip {
        level,
        name: texture.name.to_owned(),
    })?;
    match texture.storage {
        Storage::Dxt1 => decode_dxt1(mip.data, mip.width, mip.height),
        Storage::Dxt3 => decode_dxt3(mip.data, mip.width, mip.height),
        Storage::R8G8B8 => decode_r8g8b8(mip.data),
        Storage::A8R8G8B8 => decode_r8g8b8t8(mip.data),
    }
}

#[cfg(test)]
mod tests;
