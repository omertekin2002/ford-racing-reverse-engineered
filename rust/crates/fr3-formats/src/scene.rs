//! `bininfo.BIN` name tables and `3dobjdb.BIN` scene databases. Ports the scene half of
//! `engine/src/formats/xbx.ts` (`parseBinInfo` and `parse3dObjDb`, with what they call).
//!
//! `bininfo.BIN` starts with its own length, then up to 11 tables of absolute string offsets, then every string,
//! NUL-terminated, in table order. `3dobjdb.BIN` holds a 17- or 18-word header, one root per shape named in
//! `bininfo.BIN`, then the animation groups, the planar boundary groups and the named records. Integers are
//! little-endian.
//!
//! The parsers borrow from their input: strings, raw records and word and float arrays are slices of it.
//! Malformed input returns an [`Error`], never a panic, and no count read from the file can make them allocate
//! more than the input could hold.

use std::collections::BTreeSet;
use std::fmt;

use crate::le::{F32s, U32s, WordPairs};

/// The names of `bininfo.BIN`'s tables, in file order. Like TypeScript's `binInfoTableNames`.
pub const BININFO_TABLE_NAMES: [&str; 11] = [
    "shapes",
    "subObjects",
    "cameras",
    "textureLiveries",
    "skeletalAnimations",
    "sceneLinkTypes",
    "lights",
    "boundaryTypes",
    "textureTransformSets",
    "unknown",
    "textureNames",
];

/// The size of a boundary record (in a root's `boundaries` and `mode_boundaries`).
pub const BOUNDARY_BYTES: usize = 28;
/// The size of a root's secondary record.
pub const SECONDARY_RECORD_BYTES: usize = 32;
/// The size of a camera record, without its children.
pub const CAMERA_BYTES: usize = 108;
/// The size of a named record's field block.
pub const NAMED_RECORD_FIELD_BYTES: usize = 88;
/// How deeply inline children or cameras may nest. TypeScript reads them recursively until the JavaScript stack
/// runs out, which no game file comes close to; deeper nesting is an [`Error::NestingTooDeep`] here so that
/// hostile input cannot overflow the Rust stack.
pub const MAX_NESTING: usize = 256;

const BININFO_FILE: &str = "bininfo.BIN";
const SCENE_FILE: &str = "3dobjdb.BIN";

/// A parsed `bininfo.BIN`: the names that `3dobjdb.BIN` and the meshes refer to by index. Like TypeScript's
/// `BinInfo`. A file without the 11th table (UI track previews and FR2 tracks) has empty `texture_names`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BinInfo<'a> {
    pub shapes: Vec<&'a str>,
    pub sub_objects: Vec<&'a str>,
    pub cameras: Vec<&'a str>,
    pub texture_liveries: Vec<&'a str>,
    pub skeletal_animations: Vec<&'a str>,
    pub scene_link_types: Vec<&'a str>,
    pub lights: Vec<&'a str>,
    pub boundary_types: Vec<&'a str>,
    pub texture_transform_sets: Vec<&'a str>,
    pub unknown: Vec<&'a str>,
    pub texture_names: Vec<&'a str>,
}

impl<'a> BinInfo<'a> {
    /// Every table with its TypeScript name, in file order.
    pub fn tables(&self) -> [(&'static str, &[&'a str]); 11] {
        let tables = [
            &self.shapes,
            &self.sub_objects,
            &self.cameras,
            &self.texture_liveries,
            &self.skeletal_animations,
            &self.scene_link_types,
            &self.lights,
            &self.boundary_types,
            &self.texture_transform_sets,
            &self.unknown,
            &self.texture_names,
        ];
        std::array::from_fn(|index| (BININFO_TABLE_NAMES[index], tables[index].as_slice()))
    }

    fn from_tables(tables: [Vec<&'a str>; 11]) -> Self {
        let [
            shapes,
            sub_objects,
            cameras,
            texture_liveries,
            skeletal_animations,
            scene_link_types,
            lights,
            boundary_types,
            texture_transform_sets,
            unknown,
            texture_names,
        ] = tables;
        Self {
            shapes,
            sub_objects,
            cameras,
            texture_liveries,
            skeletal_animations,
            scene_link_types,
            lights,
            boundary_types,
            texture_transform_sets,
            unknown,
            texture_names,
        }
    }
}

/// An inline child of a root, or of another child. Like TypeScript's `SceneChild`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneChild<'a> {
    pub mesh_slot_id: u32,
    pub flags: u32,
    /// Six floats.
    pub transform: F32s<'a>,
    pub pairs: WordPairs<'a>,
    /// At most 255: the serialized count is masked with `0xff`.
    pub children: Vec<SceneChild<'a>>,
}

/// A 108-byte camera record and the cameras nested in it. Like TypeScript's `SceneCamera`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneCamera<'a> {
    pub raw: &'a [u8; CAMERA_BYTES],
    /// As many as the `u32` at byte 12 of `raw` says.
    pub children: Vec<SceneCamera<'a>>,
}

/// One of a root's transforms. Like TypeScript's `SceneTransform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneTransform<'a> {
    /// Three floats.
    pub first: F32s<'a>,
    /// Three floats.
    pub second: F32s<'a>,
    /// Fifteen words.
    pub words: U32s<'a>,
}

/// A root's children: inline nodes, or (with mode bit 1) references. Like TypeScript's `SceneRoot["children"]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SceneChildren<'a> {
    Inline(Vec<SceneChild<'a>>),
    Indirect(U32s<'a>),
}

/// The scene node of one shape. Like TypeScript's `SceneRoot`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneRoot<'a> {
    /// The root's index in [`SceneDatabase::roots`] and in [`BinInfo::shapes`].
    pub shape_id: u32,
    /// At most 63: the serialized count is masked with `0x3f`.
    pub transforms: Vec<SceneTransform<'a>>,
    pub boundaries: &'a [[u8; BOUNDARY_BYTES]],
    /// Three floats per point.
    pub points: F32s<'a>,
    pub references: WordPairs<'a>,
    pub secondary_records: &'a [[u8; SECONDARY_RECORD_BYTES]],
    pub mode: u32,
    /// Present with mode bit 4.
    pub mode_boundaries: &'a [[u8; BOUNDARY_BYTES]],
    /// Present with mode bit 2, like `cameras`.
    pub camera_control: Option<u32>,
    pub cameras: Vec<SceneCamera<'a>>,
    /// Present with mode bit 8.
    pub mode_pairs: WordPairs<'a>,
    pub lod_values: F32s<'a>,
    pub declared_inline_children: u32,
    pub declared_child_pairs: u32,
    pub pre_mesh_words: U32s<'a>,
    pub mesh_slot_id: u32,
    pub control_words: [u32; 2],
    pub mesh_pairs: WordPairs<'a>,
    pub children: SceneChildren<'a>,
}

/// Like TypeScript's `SceneRange`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneRange<'a> {
    /// Four floats.
    pub values: F32s<'a>,
    pub trailing_words: [u32; 2],
}

/// Like TypeScript's `SceneRangeBand`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneRangeBand<'a> {
    pub option0: u8,
    pub option1: u8,
    pub ranges: Vec<SceneRange<'a>>,
}

/// Like TypeScript's `SceneNamedRecord`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneNamedRecord<'a> {
    pub identifier: u32,
    pub flags: u32,
    /// `name_bytes` up to its first NUL, or all of it when it has none.
    pub name: &'a str,
    pub name_bytes: &'a [u8],
    pub fields: &'a [u8; NAMED_RECORD_FIELD_BYTES],
}

/// Like TypeScript's `ScenePlanarBoundary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScenePlanarBoundary<'a> {
    /// Three pairs of floats under the planar triangle interpretation: all 24 bytes of the record.
    pub points: F32s<'a>,
    /// The record's last word, as the loader copies it.
    pub last_word: u32,
}

/// A parsed `3dobjdb.BIN`. Like TypeScript's `SceneDatabase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneDatabase<'a> {
    /// 17 or 18.
    pub version: u32,
    /// The header words, starting with the version: 17 of them in version 17, 18 in version 18.
    pub header: U32s<'a>,
    /// `roots[i].shape_id == i`, whatever order the file stores them in.
    pub roots: Vec<SceneRoot<'a>>,
    pub animation_groups: Vec<Vec<SceneRangeBand<'a>>>,
    pub boundary_groups: Vec<Vec<ScenePlanarBoundary<'a>>>,
    pub named_records: Vec<SceneNamedRecord<'a>>,
}

/// Why a `bininfo.BIN` or `3dobjdb.BIN` could not be parsed. The messages match TypeScript's.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A field runs past the end of `file` (`"bininfo.BIN"` or `"3dobjdb.BIN"`).
    Truncated {
        file: &'static str,
        offset: usize,
        need: u64,
    },
    /// Bytes are left after the last field of `file`.
    TrailingBytes {
        file: &'static str,
        offset: usize,
    },
    /// `bininfo.BIN`'s first word is not its length.
    BinInfoLength,
    /// A `bininfo.BIN` string offset is not where the previous string ended.
    InvalidStringOffset {
        offset: u32,
    },
    /// A `bininfo.BIN` string has no NUL after it.
    UnterminatedString {
        offset: u32,
    },
    /// A `bininfo.BIN` string or a `3dobjdb.BIN` record name at `offset` in `file` is not UTF-8. TypeScript's
    /// `TextDecoder` reports no position.
    InvalidUtf8 {
        file: &'static str,
        offset: usize,
    },
    UnsupportedVersion {
        version: u32,
    },
    /// The header's root count is not the number of shapes in `bininfo.BIN`.
    RootCountMismatch {
        roots: u32,
        shapes: usize,
    },
    /// The four `0xffffffff` words before a root are not, at `offset`.
    InvalidSentinel {
        offset: usize,
    },
    InvalidShapeId {
        id: u32,
        root_count: u32,
    },
    DuplicateRoot {
        shape_id: u32,
    },
    AnimationBandTotal,
    AnimationRangeTotal,
    BoundaryEntryTotal,
    NamedRecordByteTotal,
    /// Inline children or cameras nest more than [`MAX_NESTING`] deep, at `offset`. TypeScript has no such limit
    /// short of running out of stack.
    NestingTooDeep {
        offset: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { file, offset, need } => write!(f, "Truncated {file} at {offset} (need {need} bytes)"),
            Self::TrailingBytes { file, offset } => write!(f, "Trailing {file} bytes at {offset}"),
            Self::BinInfoLength => f.write_str("bininfo.BIN length does not match its header"),
            Self::InvalidStringOffset { offset } => write!(f, "Invalid bininfo.BIN string offset {offset}"),
            Self::UnterminatedString { offset } => write!(f, "Unterminated bininfo.BIN string at {offset}"),
            Self::InvalidUtf8 { .. } => f.write_str("The encoded data was not valid for encoding utf-8"),
            Self::UnsupportedVersion { version } => write!(f, "Unsupported 3dobjdb.BIN version {version}"),
            Self::RootCountMismatch { .. } => f.write_str("3dobjdb.BIN root count does not match bininfo.BIN"),
            Self::InvalidSentinel { offset } => write!(f, "Invalid 3dobjdb.BIN shape header sentinel at {offset}"),
            Self::InvalidShapeId { id, root_count } => {
                write!(f, "Invalid 3dobjdb.BIN shape header id {id} (root count {root_count})")
            }
            Self::DuplicateRoot { shape_id } => write!(f, "Duplicate 3dobjdb.BIN root for shape {shape_id}"),
            Self::AnimationBandTotal => f.write_str("3dobjdb.BIN animation band total does not match"),
            Self::AnimationRangeTotal => f.write_str("3dobjdb.BIN animation range total does not match"),
            Self::BoundaryEntryTotal => f.write_str("3dobjdb.BIN planar boundary entry total does not match"),
            Self::NamedRecordByteTotal => f.write_str("3dobjdb.BIN named record byte total does not match"),
            Self::NestingTooDeep { offset } => {
                write!(f, "3dobjdb.BIN nests deeper than {MAX_NESTING} levels at {offset}")
            }
        }
    }
}

impl std::error::Error for Error {}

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

    /// `count` items of `size` bytes each, checked against the remaining bytes before anything is read.
    fn take_items(&mut self, count: u64, size: u64) -> Result<&'a [u8], Error> {
        // count is at most u32::MAX * 3 and size at most 108, so this cannot overflow.
        self.take(count * size)
    }

    fn array<const N: usize>(&mut self) -> Result<&'a [u8; N], Error> {
        let bytes = self.take(N as u64)?;
        Ok(bytes.first_chunk().expect("take returned N bytes"))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        self.array().map(|word| u32::from_le_bytes(*word))
    }

    fn u32s(&mut self, count: u64) -> Result<U32s<'a>, Error> {
        self.take_items(count, 4).map(U32s)
    }

    fn floats(&mut self, count: u64) -> Result<F32s<'a>, Error> {
        self.take_items(count, 4).map(F32s)
    }

    fn pairs(&mut self, count: u64) -> Result<WordPairs<'a>, Error> {
        self.take_items(count, 8).map(WordPairs)
    }

    fn records<const N: usize>(&mut self, count: u64) -> Result<&'a [[u8; N]], Error> {
        Ok(self.take_items(count, N as u64)?.as_chunks::<N>().0)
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

/// Decodes like TypeScript's `TextDecoder("utf-8", { fatal: true, ignoreBOM: true })`: invalid UTF-8 is an error
/// and a leading byte order mark is kept.
fn decode<'a>(bytes: &'a [u8], file: &'static str, offset: usize) -> Result<&'a str, Error> {
    std::str::from_utf8(bytes).map_err(|_| Error::InvalidUtf8 { file, offset })
}

/// Parses `bininfo.BIN`. Like `parseBinInfo`.
pub fn parse_bininfo(bytes: &[u8]) -> Result<BinInfo<'_>, Error> {
    let mut reader = Reader::new(bytes, BININFO_FILE);
    if u64::from(reader.u32()?) != bytes.len() as u64 {
        return Err(Error::BinInfoLength);
    }
    // FR3 standard bundles contain all 11 tables; UI track previews and FR2 tracks omit the 11th (textureNames),
    // which shows as the offsets ending at the end of the file or at the first string.
    let mut offset_tables = [U32s::default(); 11];
    let mut first_string_offset: Option<u32> = None;
    for (index, table) in offset_tables.iter_mut().enumerate() {
        let at = reader.offset as u64;
        if index == BININFO_TABLE_NAMES.len() - 1
            && (reader.offset == bytes.len() || first_string_offset.is_some_and(|first| u64::from(first) == at))
        {
            break;
        }
        let count = reader.u32()?;
        *table = reader.u32s(u64::from(count))?;
        if first_string_offset.is_none() {
            first_string_offset = table.get(0);
        }
    }

    let mut tables: [Vec<&str>; 11] = Default::default();
    for (strings, offsets) in tables.iter_mut().zip(offset_tables) {
        strings.reserve_exact(offsets.len());
        for offset in offsets.iter() {
            if u64::from(offset) != reader.offset as u64 {
                return Err(Error::InvalidStringOffset { offset });
            }
            let length = bytes[reader.offset..]
                .iter()
                .position(|&byte| byte == 0)
                .ok_or(Error::UnterminatedString { offset })?;
            let start = reader.offset;
            let raw = reader.take(length as u64 + 1)?;
            strings.push(decode(&raw[..length], BININFO_FILE, start)?);
        }
    }
    reader.end()?;
    Ok(BinInfo::from_tables(tables))
}

fn read_child<'a>(reader: &mut Reader<'a>, depth: usize) -> Result<SceneChild<'a>, Error> {
    if depth > MAX_NESTING {
        return Err(Error::NestingTooDeep { offset: reader.offset });
    }
    let mesh_slot_id = reader.u32()?;
    let flags = reader.u32()?;
    let transform = reader.floats(6)?;
    let pair_count = reader.u32()?;
    let pairs = reader.pairs(u64::from(pair_count))?;
    let count = reader.u32()? & 0xff;
    let children = (0..count)
        .map(|_| read_child(reader, depth + 1))
        .collect::<Result<_, _>>()?;
    Ok(SceneChild {
        mesh_slot_id,
        flags,
        transform,
        pairs,
        children,
    })
}

fn read_camera<'a>(reader: &mut Reader<'a>, depth: usize) -> Result<SceneCamera<'a>, Error> {
    if depth > MAX_NESTING {
        return Err(Error::NestingTooDeep { offset: reader.offset });
    }
    let raw: &[u8; CAMERA_BYTES] = reader.array()?;
    let count = u32::from_le_bytes(raw[12..16].try_into().expect("4 bytes"));
    // Read incrementally, as TypeScript does, so an out-of-bounds count cannot cause a large preallocation: each
    // child takes at least 108 bytes, so the loop ends at the end of the input.
    let mut children = Vec::new();
    for _ in 0..count {
        children.push(read_camera(reader, depth + 1)?);
    }
    Ok(SceneCamera { raw, children })
}

fn read_root<'a>(reader: &mut Reader<'a>, root_count: u32) -> Result<SceneRoot<'a>, Error> {
    let sentinel = reader.u32s(4)?;
    if sentinel.iter().any(|word| word != 0xffff_ffff) {
        return Err(Error::InvalidSentinel {
            offset: reader.offset - 16,
        });
    }
    let shape_id = reader.u32()?;
    if shape_id >= root_count {
        return Err(Error::InvalidShapeId {
            id: shape_id,
            root_count,
        });
    }
    let transform_count = reader.u32()? & 0x3f;
    let transforms = (0..transform_count)
        .map(|_| {
            Ok(SceneTransform {
                first: reader.floats(3)?,
                second: reader.floats(3)?,
                words: reader.u32s(15)?,
            })
        })
        .collect::<Result<_, Error>>()?;
    let count = reader.u32()?;
    let boundaries = reader.records(u64::from(count))?;
    let count = reader.u32()?;
    let points = reader.floats(u64::from(count) * 3)?;
    let count = reader.u32()? & 0xff;
    let references = reader.pairs(u64::from(count))?;
    let count = reader.u32()? & 0xffff;
    let secondary_records = reader.records(u64::from(count))?;
    let mode = reader.u32()?;
    let mode_boundaries = if mode & 4 != 0 {
        let count = reader.u32()?;
        reader.records(u64::from(count))?
    } else {
        &[]
    };
    let (camera_control, cameras) = if mode & 2 != 0 {
        let control = reader.u32()?;
        let count = reader.u32()? & 0xff;
        let cameras = (0..count).map(|_| read_camera(reader, 1)).collect::<Result<_, _>>()?;
        (Some(control), cameras)
    } else {
        (None, Vec::new())
    };
    let mode_pairs = if mode & 8 != 0 {
        let count = reader.u32()? & 0xff;
        reader.pairs(u64::from(count))?
    } else {
        WordPairs::default()
    };
    let count = reader.u32()? & 0xff;
    let lod_values = reader.floats(u64::from(count))?;
    let declared_inline_children = reader.u32()?;
    let declared_child_pairs = reader.u32()?;
    let count = reader.u32()? & 0xff;
    let pre_mesh_words = reader.u32s(u64::from(count))?;
    let mesh_slot_id = reader.u32()?;
    let control_words = [reader.u32()?, reader.u32()?];
    let count = reader.u32()? & 0xff;
    let mesh_pairs = reader.pairs(u64::from(count))?;
    let child_count = reader.u32()? & 0xff;
    let children = if mode & 1 != 0 {
        SceneChildren::Indirect(reader.u32s(u64::from(child_count))?)
    } else {
        SceneChildren::Inline(
            (0..child_count)
                .map(|_| read_child(reader, 1))
                .collect::<Result<_, _>>()?,
        )
    };
    Ok(SceneRoot {
        shape_id,
        transforms,
        boundaries,
        points,
        references,
        secondary_records,
        mode,
        mode_boundaries,
        camera_control,
        cameras,
        mode_pairs,
        lod_values,
        declared_inline_children,
        declared_child_pairs,
        pre_mesh_words,
        mesh_slot_id,
        control_words,
        mesh_pairs,
        children,
    })
}

fn read_animation_groups<'a>(reader: &mut Reader<'a>, group_count: u32) -> Result<Vec<Vec<SceneRangeBand<'a>>>, Error> {
    if group_count == 0 {
        return Ok(Vec::new());
    }
    let band_count = reader.u32()?;
    let range_count = reader.u32()?;
    let group_sizes = reader.u32s(u64::from(group_count))?;
    if group_sizes.iter().map(u64::from).sum::<u64>() != u64::from(band_count) {
        return Err(Error::AnimationBandTotal);
    }
    // The group sizes add up to band_count, and the packed bands are in the input, so every count below is
    // bounded by the input's length.
    let mut packed_bands = reader.records::<4>(u64::from(band_count))?.iter();
    let mut ranges_read = 0u64;
    let mut groups = Vec::with_capacity(group_sizes.len());
    for size in group_sizes.iter() {
        let mut bands = Vec::with_capacity(size as usize);
        for packed in packed_bands.by_ref().take(size as usize) {
            let count = u16::from_le_bytes([packed[0], packed[1]]);
            ranges_read += u64::from(count);
            let mut ranges = Vec::new();
            for _ in 0..count {
                let values = reader.floats(4)?;
                ranges.push(SceneRange {
                    values,
                    trailing_words: [reader.u32()?, reader.u32()?],
                });
            }
            bands.push(SceneRangeBand {
                option0: packed[2],
                option1: packed[3],
                ranges,
            });
        }
        groups.push(bands);
    }
    if ranges_read != u64::from(range_count) {
        return Err(Error::AnimationRangeTotal);
    }
    Ok(groups)
}

/// Parses `3dobjdb.BIN`, checking its root count against `bininfo`'s shapes when it is given (as the engine's
/// asset loader does). Like `parse3dObjDb`.
pub fn parse_3dobjdb<'a>(bytes: &'a [u8], bininfo: Option<&BinInfo<'_>>) -> Result<SceneDatabase<'a>, Error> {
    let mut reader = Reader::new(bytes, SCENE_FILE);
    let version = reader.u32()?;
    if version != 17 && version != 18 {
        return Err(Error::UnsupportedVersion { version });
    }
    // Version 17 (FR2 ports and UI track previews) has a 17-word header; version 18 (FR3) adds word 17 (the
    // modePairs allocation total).
    let header_length = if version == 17 { 17 } else { 18 };
    reader.u32s(header_length - 1)?;
    let header = U32s(&bytes[..header_length as usize * 4]);
    let word = |index| header.get(index).expect("header word");
    let root_count = word(1);
    if let Some(bininfo) = bininfo
        && u64::from(root_count) != bininfo.shapes.len() as u64
    {
        return Err(Error::RootCountMismatch {
            roots: root_count,
            shapes: bininfo.shapes.len(),
        });
    }

    // fr3.exe places each root directly at roots[shapeId] regardless of file order, and treats header words
    // 2..14/16/17 purely as pool-size hints. The roots are read in file order (each takes at least 84 bytes, so
    // a hostile count runs out of input before it can allocate much) and sorted into place at the end.
    let mut roots = Vec::new();
    let mut seen = BTreeSet::new();
    for _ in 0..root_count {
        let root = read_root(&mut reader, root_count)?;
        if !seen.insert(root.shape_id) {
            return Err(Error::DuplicateRoot {
                shape_id: root.shape_id,
            });
        }
        roots.push(root);
    }
    // root_count distinct ids below root_count: roots[i].shape_id == i once sorted.
    roots.sort_unstable_by_key(|root| root.shape_id);

    let animation_groups = read_animation_groups(&mut reader, word(15))?;

    let boundary_group_count = reader.u32()?;
    let boundary_entry_count = reader.u32()?;
    let mut boundary_groups = Vec::new();
    let mut boundary_entries_read = 0u64;
    for _ in 0..boundary_group_count {
        let count = reader.u32()?;
        let entries = reader
            .records::<24>(u64::from(count))?
            .iter()
            .map(|raw| ScenePlanarBoundary {
                points: F32s(raw),
                last_word: u32::from_le_bytes(raw[20..].try_into().expect("4 bytes")),
            })
            .collect();
        boundary_groups.push(entries);
        boundary_entries_read += u64::from(count);
    }
    if boundary_entries_read != u64::from(boundary_entry_count) {
        return Err(Error::BoundaryEntryTotal);
    }

    let named_record_count = reader.u32()?;
    let name_byte_count = reader.u32()?;
    let mut named_records = Vec::new();
    let mut name_bytes_read = 0u64;
    for _ in 0..named_record_count {
        let identifier = reader.u32()?;
        let flags = reader.u32()?;
        let length = reader.u32()?;
        let start = reader.offset;
        let name_bytes = reader.take(u64::from(length))?;
        let end = name_bytes
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(name_bytes.len());
        let name = decode(&name_bytes[..end], SCENE_FILE, start)?;
        let fields = reader.array()?;
        named_records.push(SceneNamedRecord {
            identifier,
            flags,
            name,
            name_bytes,
            fields,
        });
        name_bytes_read += u64::from(length);
    }
    if name_bytes_read != u64::from(name_byte_count) {
        return Err(Error::NamedRecordByteTotal);
    }
    reader.end()?;
    Ok(SceneDatabase {
        version,
        header,
        roots,
        animation_groups,
        boundary_groups,
        named_records,
    })
}

/// A camera stored in a model: the TV cameras beside a track and those of `GENERIC_CAR` (`camera.md` 7.1).
#[derive(Clone, Debug, PartialEq)]
pub struct StoredCamera<'a> {
    /// What it is for: `CAMERA` or `CAR_<role>` beside a track, `FRONT`, `ROOF` ... on a car. A name of
    /// [`BinInfo::cameras`].
    pub role: &'a str,
    /// The words w0..=w21 of its record. w1..=w14 are +0x1c..=+0x50 and w15..=w21 +0..=+0x18 in the original's memory.
    pub words: [u32; 22],
    /// Animation curves: channel (0..=2 position, 3..=5 rotation, 6 focal length) and keys (time, value, in x, in y, out x,
    /// out y). Empty for a camera that stands still.
    pub curves: Vec<(u8, Vec<[f32; 6]>)>,
    /// Triangles (x0, z0, x1, z1, x2, z2) of the area in which the car is filmed by it.
    pub volume: Vec<[f32; 6]>,
}

impl<'a> SceneDatabase<'a> {
    /// The cameras of a model in the order of its list, as 0x4e3660 walks them. A track keeps them in
    /// `<TRACK>_OBJECTS`.
    pub fn stored_cameras(&self, names: &BinInfo<'a>, shape: &str) -> Vec<StoredCamera<'a>> {
        let Some(root) = names.shapes.iter().position(|s| s.eq_ignore_ascii_case(shape)) else {
            return Vec::new();
        };
        let floats = |f: F32s<'_>, from: usize| f.get(from).unwrap_or(0.0);
        (0..self.roots[root].references.len())
            .filter_map(|i| {
                let [role, record] = self.roots[root].references.get(i)?;
                let record = self.named_records.get(record as usize)?;
                let words = std::array::from_fn(|w| {
                    let b = &record.fields[4 * w..4 * w + 4];
                    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
                });
                let curves = self.animation_groups.get(words[0] as usize).map(|bands| {
                    let keys = |b: &SceneRangeBand<'_>| {
                        let key = |r: &SceneRange<'_>| {
                            let [x, y] = r.trailing_words.map(f32::from_bits);
                            [
                                floats(r.values, 0),
                                floats(r.values, 1),
                                floats(r.values, 2),
                                floats(r.values, 3),
                                x,
                                y,
                            ]
                        };
                        b.ranges.iter().map(key).collect()
                    };
                    bands.iter().map(|b| (b.option1, keys(b))).collect()
                });
                let volume = self.boundary_groups.get(record.identifier as usize).map(|group| {
                    let triangle = |b: &ScenePlanarBoundary<'_>| std::array::from_fn(|k| floats(b.points, k));
                    group.iter().map(triangle).collect()
                });
                Some(StoredCamera {
                    role: names.cameras.get(role as usize).copied().unwrap_or(""),
                    words,
                    curves: curves.unwrap_or_default(),
                    volume: volume.unwrap_or_default(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
