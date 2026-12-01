//! `3dobjs.XBX`/`3dobjsp.XBX` mesh pairs. Ports the mesh half of `engine/src/formats/xbx.ts` (`parseXbx` and
//! what it calls).
//!
//! `3dobjs.XBX` holds the mesh slots: a `u32` slot count, one 88-byte header per slot, every slot's part
//! descriptors (both groups, in slot order) and then every part's triangle strips. `3dobjsp.XBX` holds each
//! part's vertex streams in the same order. Integers are little-endian.
//!
//! The parsers borrow from their input where they can: raw headers, descriptor extensions, strips, packed
//! attributes, colours and vertex extensions are slices of it. Decoded numbers (positions, normals and UVs) match
//! TypeScript's `Float32Array`s bit for bit.

use std::fmt;

/// The size of one mesh slot header in `3dobjs.XBX`.
pub const SLOT_HEADER_BYTES: usize = 88;

/// A primary texture selector of `0xffff` means the part has no primary texture, and no `uv0` stream.
const NO_TEXTURE: u16 = 0xffff;

macro_rules! le_array {
    ($(#[$doc:meta])* $name:ident, $word:ty, $size:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Default)]
        pub struct $name<'a>(&'a [u8]);

        impl<'a> $name<'a> {
            /// The little-endian bytes, `len() * size_of::<word>()` of them.
            pub fn as_bytes(self) -> &'a [u8] {
                self.0
            }

            pub fn len(self) -> usize {
                self.0.len() / $size
            }

            pub fn is_empty(self) -> bool {
                self.0.is_empty()
            }

            pub fn get(self, index: usize) -> Option<$word> {
                let start = index.checked_mul($size)?;
                let word = self.0.get(start..)?.first_chunk::<$size>()?;
                Some(<$word>::from_le_bytes(*word))
            }

            pub fn iter(self) -> impl ExactSizeIterator<Item = $word> + 'a {
                self.0.as_chunks::<$size>().0.iter().map(|word| <$word>::from_le_bytes(*word))
            }

            pub fn to_vec(self) -> Vec<$word> {
                self.iter().collect()
            }
        }

        impl fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_list().entries(self.iter()).finish()
            }
        }
    };
}

le_array!(
    /// Little-endian `u16`s borrowed from the input, like a `Uint16Array` view of it.
    U16s,
    u16,
    2
);
le_array!(
    /// Little-endian `u32`s borrowed from the input, like a `Uint32Array` view of it.
    U32s,
    u32,
    4
);

/// One part of a mesh slot, as described in `3dobjs.XBX`. Like TypeScript's `MeshPart`.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshPart<'a> {
    pub f: u8,
    pub g: u8,
    /// `None` when the selector is `0xffff`.
    pub primary_texture: Option<u16>,
    pub vertex_count: u16,
    pub strip_count: u16,
    pub word8: u32,
    pub word12: u32,
    /// Additional material words in their serialized order ([`descriptor_extension_words`] of them).
    pub descriptor_extension: U32s<'a>,
    /// The triangle strips, each index below `vertex_count`.
    pub strips: Vec<U16s<'a>>,
    /// Consecutive triangle triples with indices local to this part: the strips expanded by
    /// [`expand_triangle_strip`].
    pub indices: Vec<u16>,
}

/// A part with its vertex streams from `3dobjsp.XBX`. Like TypeScript's `MeshPartGeometry`.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshPartGeometry<'a> {
    pub part: MeshPart<'a>,
    /// X, Y, Z per vertex, with the slot's X/Z offsets applied when [`parse_3dobjsp_xbx`] applies them.
    pub positions: Vec<f32>,
    pub packed_attributes: U32s<'a>,
    /// Unit X, Y, Z per vertex from the low three signed bytes of each packed attribute, or zero when all three
    /// are zero.
    pub normals: Vec<f32>,
    /// R, G, B, A per vertex: the packed attributes' bytes, which these borrow.
    pub colors: &'a [u8],
    /// U, V per vertex, present when the part has a primary texture.
    pub uv0: Option<Vec<f32>>,
    /// The first additional UV stream in file order: flag `0x80`'s, or else flag `0x40`'s.
    pub uv1: Option<Vec<f32>>,
    /// Flag `0x40`'s UV stream when flag `0x80`'s is also present.
    pub uv2: Option<Vec<f32>>,
    /// With `g & 0x08`: a 4-byte and a 16-byte per-vertex stream, in file order.
    pub vertex_extension: Option<[&'a [u8]; 2]>,
}

/// One mesh slot: its header fields and its two groups of parts. Like TypeScript's `MeshSlot`.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshSlot<'a, Part = MeshPart<'a>> {
    /// The slot's index in the file.
    pub id: usize,
    pub radius: f32,
    /// In serialized order: min X, max X, min Y, max Y, min Z, max Z.
    pub bounds: [f32; 6],
    pub flags: u16,
    pub group2_flags: u16,
    pub offset_x: f32,
    pub offset_z: f32,
    pub groups: [Vec<Part>; 2],
    pub raw_header: &'a [u8; SLOT_HEADER_BYTES],
}

/// Options for [`parse_3dobjsp_xbx`] and [`parse_xbx`]. Like TypeScript's `XbxVertexOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XbxVertexOptions {
    /// Add the slot's X/Z offsets to the positions of slots with flag `0x80`. Defaults to true.
    pub apply_slot_offsets: bool,
}

impl Default for XbxVertexOptions {
    fn default() -> Self {
        Self {
            apply_slot_offsets: true,
        }
    }
}

/// Why a mesh pair could not be parsed. The messages match TypeScript's.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A field or stream runs past the end of `file` (`"3dobjs.XBX"` or `"3dobjsp.XBX"`).
    Truncated {
        file: &'static str,
        offset: usize,
        need: u64,
    },
    /// A strip index is not below its part's vertex count.
    IndexOutOfRange { index: u16, slot: usize },
    /// Bytes are left after the last field of `file`.
    TrailingBytes { file: &'static str, offset: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { file, offset, need } => write!(f, "Truncated {file} at {offset} (need {need} bytes)"),
            Self::IndexOutOfRange { index, slot } => {
                write!(f, "XBX index {index} exceeds vertex count in slot {slot}")
            }
            Self::TrailingBytes { file, offset } => write!(f, "Trailing {file} bytes at {offset}"),
        }
    }
}

impl std::error::Error for Error {}

const MESHES_FILE: &str = "3dobjs.XBX";
const VERTICES_FILE: &str = "3dobjsp.XBX";

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
    file: &'static str,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], file: &'static str) -> Self {
        Self { bytes, offset: 0, file }
    }

    fn take(&mut self, length: u64) -> Result<&'a [u8], Error> {
        let truncated = Error::Truncated {
            file: self.file,
            offset: self.offset,
            need: length,
        };
        let length = usize::try_from(length).map_err(|_| truncated.clone())?;
        let bytes = self.bytes[self.offset..].get(..length).ok_or(truncated)?;
        self.offset += length;
        Ok(bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let bytes = self.take(N as u64)?;
        Ok(*bytes.first_chunk().expect("take returned N bytes"))
    }

    fn u8(&mut self) -> Result<u8, Error> {
        self.array::<1>().map(|[byte]| byte)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        self.array().map(u32::from_le_bytes)
    }

    fn end(&self) -> Result<(), Error> {
        if self.offset == self.bytes.len() {
            Ok(())
        } else {
            Err(Error::TrailingBytes {
                file: self.file,
                offset: self.offset,
            })
        }
    }
}

/// Appends a strip's triangles to `indices` like `appendStripTriangles`: degenerate triangles (any two indices
/// equal) are skipped, and every odd triangle has its last two indices swapped to keep the winding.
fn append_strip_triangles(strip: &[u16], indices: &mut Vec<u16>) {
    for (i, window) in strip.windows(3).enumerate() {
        let &[a, b, c] = window else { unreachable!() };
        if a == b || b == c || a == c {
            continue;
        }
        if i % 2 == 0 {
            indices.extend([a, b, c]);
        } else {
            indices.extend([a, c, b]);
        }
    }
}

/// A triangle strip's triangles as consecutive index triples. Like `expandTriangleStrip`.
pub fn expand_triangle_strip(strip: &[u16]) -> Vec<u16> {
    let mut indices = Vec::new();
    append_strip_triangles(strip, &mut indices);
    indices
}

/// How many extension words follow a part descriptor with flags `f` and `g`, like `readPart`: five for
/// `g & 0x08`, one for `g & 0x01`, one when there is no primary texture or `f & 0x06`, and one for each of
/// `f`'s `0x08`, `0x10`, `0x40` and `0x80`.
pub fn descriptor_extension_words(f: u8, g: u8, has_primary_texture: bool) -> usize {
    let mut words = 0;
    if g & 0x08 != 0 {
        words += 5;
    }
    if g & 0x01 != 0 {
        words += 1;
    }
    if !has_primary_texture || f & 0x06 != 0 {
        words += 1;
    }
    words + [0x08, 0x10, 0x40, 0x80].iter().filter(|&&flag| f & flag != 0).count()
}

fn read_part<'a>(reader: &mut Reader<'a>) -> Result<MeshPart<'a>, Error> {
    let f = reader.u8()?;
    let g = reader.u8()?;
    let selector = reader.u16()?;
    let primary_texture = (selector != NO_TEXTURE).then_some(selector);
    let vertex_count = reader.u16()?;
    let strip_count = reader.u16()?;
    let word8 = reader.u32()?;
    let word12 = reader.u32()?;
    let words = descriptor_extension_words(f, g, primary_texture.is_some());
    let descriptor_extension = U32s(reader.take(words as u64 * 4)?);
    Ok(MeshPart {
        f,
        g,
        primary_texture,
        vertex_count,
        strip_count,
        word8,
        word12,
        descriptor_extension,
        strips: Vec::new(),
        indices: Vec::new(),
    })
}

fn f32_at(header: &[u8; SLOT_HEADER_BYTES], offset: usize) -> f32 {
    f32::from_le_bytes(header[offset..offset + 4].try_into().expect("4 bytes"))
}

fn u16_at(header: &[u8; SLOT_HEADER_BYTES], offset: usize) -> u16 {
    u16::from_le_bytes(header[offset..offset + 2].try_into().expect("2 bytes"))
}

/// Parses `3dobjs.XBX`: the mesh slots, their part descriptors and their strips. Like `parse3dObjsXbx`.
pub fn parse_3dobjs_xbx(bytes: &[u8]) -> Result<Vec<MeshSlot<'_>>, Error> {
    let mut reader = Reader::new(bytes, MESHES_FILE);
    let count = reader.u32()?;
    let headers = reader.take(u64::from(count) * SLOT_HEADER_BYTES as u64)?;
    let mut slots = Vec::with_capacity(headers.len() / SLOT_HEADER_BYTES);
    for (id, raw_header) in headers.as_chunks::<SLOT_HEADER_BYTES>().0.iter().enumerate() {
        let mut bounds = [0.0; 6];
        for (index, bound) in bounds.iter_mut().enumerate() {
            *bound = f32_at(raw_header, 16 + index * 4);
        }
        let mut read_group = |count: u16| {
            (0..count)
                .map(|_| read_part(&mut reader))
                .collect::<Result<Vec<_>, _>>()
        };
        let first = read_group(u16_at(raw_header, 40))?;
        let second = read_group(u16_at(raw_header, 56))?;
        slots.push(MeshSlot {
            id,
            radius: f32_at(raw_header, 12),
            bounds,
            flags: u16_at(raw_header, 42),
            group2_flags: u16_at(raw_header, 58),
            offset_x: f32_at(raw_header, 80),
            offset_z: f32_at(raw_header, 84),
            groups: [first, second],
            raw_header,
        });
    }

    let mut strip = Vec::new();
    for slot in &mut slots {
        for part in slot.groups.iter_mut().flatten() {
            for _ in 0..part.strip_count {
                let count = reader.u16()?;
                let raw = U16s(reader.take(u64::from(count) * 2)?);
                strip.clear();
                for index in raw.iter() {
                    if index >= part.vertex_count {
                        return Err(Error::IndexOutOfRange { index, slot: slot.id });
                    }
                    strip.push(index);
                }
                part.strips.push(raw);
                append_strip_triangles(&strip, &mut part.indices);
            }
        }
    }
    reader.end()?;
    Ok(slots)
}

/// Whether a JavaScript number is truthy: neither zero nor NaN.
fn truthy(value: f32) -> bool {
    value != 0.0 && !value.is_nan()
}

/// `Math.hypot` as V8 computes it (`MathHypot` in `src/builtins/math.tq`): each absolute value divided by the
/// largest, squared and summed with Kahan compensation, then the square root times the largest. Only called with
/// finite values.
fn js_hypot(values: [f64; 3]) -> f64 {
    let values = values.map(f64::abs);
    let max = values
        .iter()
        .fold(0.0, |max, &value| if value > max { value } else { max });
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0f64, 0.0f64);
    for value in values {
        let n = value / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// The unit normal in a packed attribute's low three signed bytes, or zero, as `readVertices` computes it in f64
/// and stores it in a `Float32Array`.
fn unpack_normal(packed: u32) -> [f32; 3] {
    let [x, y, z, _] = packed.to_le_bytes().map(|byte| f64::from(byte as i8));
    let length = js_hypot([x, y, z]);
    if length == 0.0 {
        return [0.0; 3];
    }
    [(x / length) as f32, (y / length) as f32, (z / length) as f32]
}

/// `count` U, V pairs of `i16`s divided by 2048, like `Reader.uv`.
fn read_uv(reader: &mut Reader<'_>, count: usize) -> Result<Vec<f32>, Error> {
    let raw = U16s(reader.take(count as u64 * 4)?);
    Ok(raw
        .iter()
        .map(|value| (f64::from(value as i16) / 2048.0) as f32)
        .collect())
}

fn read_vertices<'a>(
    reader: &mut Reader<'a>,
    part: MeshPart<'a>,
    offset_x: f32,
    offset_z: f32,
) -> Result<MeshPartGeometry<'a>, Error> {
    let count = usize::from(part.vertex_count);
    let raw_positions = reader.take(count as u64 * 12)?;
    let mut positions: Vec<f32> = raw_positions
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| f32::from_le_bytes(*word))
        .collect();
    if truthy(offset_x) || truthy(offset_z) {
        // A JavaScript addition of two f32 values, stored back into a Float32Array.
        let add = |value: f32, offset: f32| (f64::from(value) + f64::from(offset)) as f32;
        for position in positions.as_chunks_mut::<3>().0 {
            position[0] = add(position[0], offset_x);
            position[2] = add(position[2], offset_z);
        }
    }
    let vertex_extension = if part.g & 0x08 != 0 {
        Some([reader.take(count as u64 * 4)?, reader.take(count as u64 * 16)?])
    } else {
        None
    };
    let packed_attributes = U32s(reader.take(count as u64 * 4)?);
    let normals = packed_attributes.iter().flat_map(unpack_normal).collect();

    let uv0 = match part.primary_texture {
        Some(_) => Some(read_uv(reader, count)?),
        None => None,
    };
    let uv80 = if part.f & 0x80 != 0 {
        Some(read_uv(reader, count)?)
    } else {
        None
    };
    let uv40 = if part.f & 0x40 != 0 {
        Some(read_uv(reader, count)?)
    } else {
        None
    };
    let (uv1, uv2) = match uv80 {
        Some(uv80) => (Some(uv80), uv40),
        None => (uv40, None),
    };
    Ok(MeshPartGeometry {
        part,
        positions,
        packed_attributes,
        normals,
        colors: packed_attributes.as_bytes(),
        uv0,
        uv1,
        uv2,
        vertex_extension,
    })
}

/// Parses `3dobjsp.XBX`, the vertex streams of the parts of `slots` (from [`parse_3dobjs_xbx`]). Like
/// `parse3dObjspXbx`.
pub fn parse_3dobjsp_xbx<'a>(
    bytes: &'a [u8],
    slots: Vec<MeshSlot<'a>>,
    options: XbxVertexOptions,
) -> Result<Vec<MeshSlot<'a, MeshPartGeometry<'a>>>, Error> {
    let mut reader = Reader::new(bytes, VERTICES_FILE);
    let mut meshes = Vec::with_capacity(slots.len());
    for slot in slots {
        let apply = options.apply_slot_offsets && slot.flags & 0x80 != 0;
        let (x, z) = if apply {
            (slot.offset_x, slot.offset_z)
        } else {
            (0.0, 0.0)
        };
        let [first, second] = slot.groups;
        let mut read_group = |group: Vec<MeshPart<'a>>| {
            group
                .into_iter()
                .map(|part| read_vertices(&mut reader, part, x, z))
                .collect::<Result<Vec<_>, _>>()
        };
        let groups = [read_group(first)?, read_group(second)?];
        meshes.push(MeshSlot {
            id: slot.id,
            radius: slot.radius,
            bounds: slot.bounds,
            flags: slot.flags,
            group2_flags: slot.group2_flags,
            offset_x: slot.offset_x,
            offset_z: slot.offset_z,
            groups,
            raw_header: slot.raw_header,
        });
    }
    reader.end()?;
    Ok(meshes)
}

/// Parses a `3dobjs.XBX`/`3dobjsp.XBX` pair. Like `parseXbx`.
pub fn parse_xbx<'a>(
    meshes: &'a [u8],
    vertices: &'a [u8],
    options: XbxVertexOptions,
) -> Result<Vec<MeshSlot<'a, MeshPartGeometry<'a>>>, Error> {
    parse_3dobjsp_xbx(vertices, parse_3dobjs_xbx(meshes)?, options)
}

#[cfg(test)]
mod tests;
