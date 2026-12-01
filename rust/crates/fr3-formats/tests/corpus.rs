//! Parses every `*.DXT` archive and every `3dobjs.XBX`/`3dobjsp.XBX` mesh pair in the repo's `game/` and compares
//! the result with the TypeScript engine's, as written by `engine/scripts/rust-oracle-dxt.ts` and
//! `engine/scripts/rust-oracle-xbx.ts` to the files named by `FR3_TS_DXT_ORACLE` and `FR3_TS_XBX_ORACLE`. Each
//! test is skipped without `game/` or its oracle, except under CI, where either one missing is a failure.

use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::Path;

use fr3_formats::dxt::{TextureArchive, TextureRecord, decode_texture_mip, parse_textures_dxt};
use fr3_formats::xbx::{MeshPart, MeshPartGeometry, MeshSlot, XbxVertexOptions, parse_3dobjs_xbx, parse_xbx};
use fr3_vfs::{DirVfs, Vfs, unpack_fr3_resource};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// 160 cars, 127 tracks, 173 UI, 1 debug and 1 misc archive.
const ARCHIVES: usize = 462;

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The oracle's line for a parsed archive, with the number of records and mips in it.
fn describe(path: &str, archive: &TextureArchive<'_>) -> (Value, usize, usize) {
    let mut palettes = Sha256::new();
    for palette in archive.palettes256 {
        palettes.update(palette);
    }
    for palette in archive.palettes16 {
        palettes.update(palette);
    }
    for palette in archive.supplementary_palettes256 {
        palettes.update(palette);
    }
    let mut mips = 0;
    let records: Vec<Value> = archive
        .textures
        .iter()
        .map(|record| match record {
            TextureRecord::Reference { name, flags } => json!({ "name": name, "flags": flags, "kind": "reference" }),
            TextureRecord::Texture(texture) => {
                mips += texture.mips.len();
                let levels: Vec<Value> = texture
                    .mips
                    .iter()
                    .enumerate()
                    .map(|(level, mip)| {
                        let rgba = match decode_texture_mip(texture, level) {
                            Ok(rgba) => sha256(&rgba),
                            Err(error) => format!("decode error: {error}"),
                        };
                        json!({
                            "width": mip.width,
                            "height": mip.height,
                            "len": mip.data.len(),
                            "sha256": sha256(mip.data),
                            "rgbaSha256": rgba,
                        })
                    })
                    .collect();
                json!({
                    "name": texture.name,
                    "flags": texture.flags,
                    "kind": "texture",
                    "formatClass": texture.format_class,
                    "storage": texture.storage.as_str(),
                    "scalarBits": texture.scalar.to_bits(),
                    "paletteSelector": texture.palette_selector,
                    "colorMetadata": texture.color_metadata,
                    "mips": levels,
                })
            }
        })
        .collect();
    let line = json!({
        "path": path,
        "palettes256": archive.palettes256.len(),
        "palettes16": archive.palettes16.len(),
        "supplementaryPalettes256": archive.supplementary_palettes256.len(),
        "paletteSha256": format!("{:x}", palettes.finalize()),
        "records": records,
    });
    (line, archive.textures.len(), mips)
}

fn texture_named<'a>(archive: &'a TextureArchive<'a>, name: &str) -> &'a fr3_formats::dxt::Texture<'a> {
    archive
        .textures
        .iter()
        .find_map(|record| match record {
            TextureRecord::Texture(texture) if texture.name == name => Some(texture),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no texture named {name}"))
}

#[test]
fn parses_and_decodes_every_dxt_archive_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_DXT_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_DXT_ORACLE pointing at engine/scripts/rust-oracle-dxt.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "DXT corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the DXT corpus test: it {reason}");
        return;
    };

    let vfs = DirVfs::open(&game).unwrap();
    let expected: BTreeMap<String, Value> = std::fs::read_to_string(oracle)
        .unwrap()
        .lines()
        .map(|line| {
            let line: Value = serde_json::from_str(line).unwrap();
            (line["path"].as_str().unwrap().to_owned(), line)
        })
        .collect();
    let paths: Vec<String> = vfs.list("").into_iter().filter(|path| path.ends_with(".dxt")).collect();
    assert_eq!(
        paths,
        expected.keys().cloned().collect::<Vec<_>>(),
        "DirVfs and NodeVfs list different DXT archives"
    );
    assert_eq!(paths.len(), ARCHIVES);

    let (mut mismatches, mut rejected, mut records, mut mips) = (0, 0, 0, 0);
    for path in &paths {
        let raw = vfs.read(path).unwrap();
        let actual = match unpack_fr3_resource(&raw) {
            Ok(bytes) => match parse_textures_dxt(&bytes) {
                Ok(archive) => {
                    let (line, record_count, mip_count) = describe(path, &archive);
                    records += record_count;
                    mips += mip_count;
                    line
                }
                Err(error) => json!({ "path": path, "error": error.to_string() }),
            },
            Err(error) => json!({ "path": path, "error": error.to_string() }),
        };
        let wanted = &expected[path];
        // Error messages can come from different decoders, so only whether there was an error is compared.
        let same = match (wanted.get("error"), actual.get("error")) {
            (Some(_), Some(_)) => {
                rejected += 1;
                true
            }
            (None, None) => *wanted == actual,
            _ => false,
        };
        if !same {
            mismatches += 1;
            eprintln!("mismatch for {path}:\n  typescript: {wanted}\n  rust:       {actual}");
        }
    }
    println!(
        "compared {} DXT archives ({rejected} rejected by both), {records} records, {mips} mips: {mismatches} mismatches",
        paths.len()
    );
    assert_eq!(mismatches, 0);
    // Every archive in the game parses; matching rejections would hide a regression shared by both engines.
    assert_eq!(rejected, 0);

    // The edge cases engine/tests/dxt.test.ts checks are really in the corpus.
    let read = |path: &str| vfs.read_unpacked(path).unwrap();
    let cap78 = read("3ddata/cars/78cap/textures.dxt");
    let cap78 = parse_textures_dxt(&cap78).unwrap();
    let trailing: Vec<_> = cap78.textures[9..]
        .iter()
        .map(|record| (record.name(), record.flags()))
        .collect();
    assert_eq!(trailing, [("78CAP_LOGO", 0x0100_1a84), ("78CAP_LOGO", 0x0200_1a84)]);
    let dtown3f = read("3ddata/tracks/dtown3f/textures.dxt");
    let dtown3f = parse_textures_dxt(&dtown3f).unwrap();
    let shadow = texture_named(&dtown3f, "SHADOW_HDR");
    assert_eq!((shadow.storage.as_str(), shadow.mips[0].data.len()), ("a8r8g8b8", 8192));
    assert_eq!(decode_texture_mip(shadow, 0).unwrap()[..4], [0, 0, 0, 0]);
    let iceaf = read("3ddata/tracks/iceaf/textures.dxt");
    let iceaf = parse_textures_dxt(&iceaf).unwrap();
    let snow = texture_named(&iceaf, "SNOW_DRIVEABLE_ALASKA_SNOWTRACK_B");
    assert_eq!((snow.format_class, snow.storage.as_str()), (5, "dxt1"));
    let tbirdm = read("3ddata/cars/tbirdm/textures.dxt");
    let tbirdm = parse_textures_dxt(&tbirdm).unwrap();
    let movie = texture_named(&tbirdm, "TBIRD_MOVIE_512");
    assert_eq!(decode_texture_mip(movie, 0).unwrap()[..4], [0xb2, 0x09, 0x0c, 255]);
}

/// `3dobjs.XBX`/`3dobjsp.XBX` pairs: 160 cars, 127 tracks, 173 UI, 1 debug and 1 misc.
const XBX_PAIRS: usize = 462;
/// The one `3dobjs*.XBX` file without a `3dobjsp.XBX` beside it.
const LONE_MESHES: &str = "3ddata/cars/mach1a/3dobjs1.xbx";

fn sha256_of<T, const N: usize>(values: &[T], bytes: impl Fn(&T) -> [u8; N]) -> String {
    let mut hash = Sha256::new();
    for value in values {
        hash.update(bytes(value));
    }
    format!("{:x}", hash.finalize())
}

fn floats_sha256(values: &[f32]) -> String {
    sha256_of(values, |value| value.to_le_bytes())
}

/// What the oracle records for a part's descriptor and strips.
fn describe_part(part: &MeshPart<'_>) -> serde_json::Map<String, Value> {
    let mut strips = Sha256::new();
    for strip in &part.strips {
        strips.update((strip.len() as u32).to_le_bytes());
        strips.update(strip.as_bytes());
    }
    let line = json!({
        "f": part.f,
        "g": part.g,
        "primaryTexture": part.primary_texture,
        "vertexCount": part.vertex_count,
        "stripCount": part.strip_count,
        "word8": part.word8,
        "word12": part.word12,
        "descriptorExtension": part.descriptor_extension.to_vec(),
        "stripsSha256": format!("{:x}", strips.finalize()),
        "indicesSha256": sha256_of(&part.indices, |index| index.to_le_bytes()),
    });
    let Value::Object(line) = line else { unreachable!() };
    line
}

/// What the oracle records for a part with its vertex streams.
fn describe_geometry(part: &MeshPartGeometry<'_>) -> Value {
    let mut line = describe_part(&part.part);
    let optional = |uv: &Option<Vec<f32>>| uv.as_deref().map(floats_sha256);
    let extension = part.vertex_extension.map(|[first, second]| {
        let mut hash = Sha256::new();
        hash.update(first);
        hash.update(second);
        format!("{:x}", hash.finalize())
    });
    let Value::Object(geometry) = json!({
        "positionsSha256": floats_sha256(&part.positions),
        "packedAttributesSha256": sha256(part.packed_attributes.as_bytes()),
        "normalsSha256": floats_sha256(&part.normals),
        "colorsSha256": sha256(part.colors),
        "uv0Sha256": optional(&part.uv0),
        "uv1Sha256": optional(&part.uv1),
        "uv2Sha256": optional(&part.uv2),
        "vertexExtensionSha256": extension,
    }) else {
        unreachable!()
    };
    line.extend(geometry);
    Value::Object(line)
}

fn describe_slots<Part>(
    path: &str,
    slots: &[MeshSlot<'_, Part>],
    geometry: bool,
    part: impl Fn(&Part) -> Value,
) -> Value {
    let slots: Vec<Value> = slots
        .iter()
        .map(|slot| {
            json!({
                "radiusBits": slot.radius.to_bits(),
                "boundsBits": slot.bounds.map(f32::to_bits),
                "flags": slot.flags,
                "group2Flags": slot.group2_flags,
                "offsetXBits": slot.offset_x.to_bits(),
                "offsetZBits": slot.offset_z.to_bits(),
                "rawHeaderSha256": sha256(slot.raw_header),
                "groups": slot.groups.iter().map(|group| group.iter().map(&part).collect::<Vec<_>>()).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "path": path, "geometry": geometry, "slots": slots })
}

/// Counts of what the XBX corpus test compared, and of the branches it reached.
#[derive(Default)]
struct XbxCounts {
    slots: usize,
    parts: usize,
    vertices: usize,
    offset_slots: usize,
    untextured: usize,
    uv1: usize,
    uv2: usize,
    extended: usize,
}

impl XbxCounts {
    fn add(&mut self, slots: &[MeshSlot<'_, MeshPartGeometry<'_>>]) {
        for slot in slots {
            self.slots += 1;
            self.offset_slots += usize::from(slot.flags & 0x80 != 0 && (slot.offset_x != 0.0 || slot.offset_z != 0.0));
            for part in slot.groups.iter().flatten() {
                self.parts += 1;
                self.vertices += usize::from(part.part.vertex_count);
                self.untextured += usize::from(part.part.primary_texture.is_none());
                self.uv1 += usize::from(part.uv1.is_some());
                self.uv2 += usize::from(part.uv2.is_some());
                self.extended += usize::from(part.vertex_extension.is_some());
            }
        }
    }
}

#[test]
fn parses_every_xbx_mesh_pair_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_XBX_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_XBX_ORACLE pointing at engine/scripts/rust-oracle-xbx.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "XBX corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the XBX corpus test: it {reason}");
        return;
    };

    let vfs = DirVfs::open(&game).unwrap();
    // Like rust-oracle-xbx.ts: every 3dobjs*.xbx but 3dobjsp.xbx, paired with the 3dobjsp.xbx beside it.
    let paths: Vec<String> = vfs
        .list("")
        .into_iter()
        .filter(|path| {
            let name = path.rsplit('/').next().unwrap();
            name.starts_with("3dobjs") && name.ends_with(".xbx") && !path.ends_with("/3dobjsp.xbx")
        })
        .collect();
    // The oracle is a few hundred megabytes, so it is read one line at a time.
    let lines: Vec<String> = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(Result::unwrap)
        .collect();
    assert_eq!(lines.len(), paths.len(), "DirVfs and NodeVfs list different XBX files");

    let (mut mismatches, mut rejected, mut pairs, mut counts) = (0, 0, 0, XbxCounts::default());
    for (path, line) in paths.iter().zip(&lines) {
        let wanted: Value = serde_json::from_str(line).unwrap();
        assert_eq!(wanted["path"], **path, "DirVfs and NodeVfs list different XBX files");
        let vertices = path.strip_suffix("/3dobjs.xbx").map(|dir| format!("{dir}/3dobjsp.xbx"));
        let vertices = vertices.filter(|vertices| vfs.exists(vertices));
        let unpack = |path: &str| unpack_fr3_resource(&vfs.read(path).unwrap()).map(|bytes| bytes.into_owned());
        let actual = match (unpack(path), vertices.as_deref().map(unpack)) {
            (Ok(meshes), Some(Ok(vertices))) => match parse_xbx(&meshes, &vertices, XbxVertexOptions::default()) {
                Ok(slots) => {
                    pairs += 1;
                    counts.add(&slots);
                    describe_slots(path, &slots, true, describe_geometry)
                }
                Err(error) => json!({ "path": path, "error": error.to_string() }),
            },
            (Ok(meshes), None) => match parse_3dobjs_xbx(&meshes) {
                Ok(slots) => describe_slots(path, &slots, false, |part| Value::Object(describe_part(part))),
                Err(error) => json!({ "path": path, "error": error.to_string() }),
            },
            (Err(error), _) | (_, Some(Err(error))) => json!({ "path": path, "error": error.to_string() }),
        };
        // Error messages can come from different decoders, so only whether there was an error is compared.
        let same = match (wanted.get("error"), actual.get("error")) {
            (Some(_), Some(_)) => {
                rejected += 1;
                true
            }
            (None, None) => wanted == actual,
            _ => false,
        };
        if !same {
            mismatches += 1;
            let shorten = |value: &Value| value.to_string().chars().take(2000).collect::<String>();
            eprintln!(
                "mismatch for {path}:\n  typescript: {}\n  rust:       {}",
                shorten(&wanted),
                shorten(&actual)
            );
        }
    }
    let XbxCounts {
        slots,
        parts,
        vertices,
        offset_slots,
        untextured,
        uv1,
        uv2,
        extended,
    } = counts;
    println!(
        "compared {} XBX files ({pairs} pairs, {rejected} rejected by both): {slots} slots, {parts} parts, \
         {vertices} vertices; {offset_slots} offset slots, {untextured} untextured parts, {uv1} with uv1, {uv2} with \
         uv2, {extended} with a vertex extension: {mismatches} mismatches",
        paths.len()
    );
    assert_eq!(mismatches, 0);
    // Every file in the game parses, including the five trailing-junk cars' pairs; matching rejections would hide
    // a regression shared by both engines.
    assert_eq!(rejected, 0);
    assert_eq!((pairs, paths.len()), (XBX_PAIRS, XBX_PAIRS + 1));
    assert!(paths.iter().any(|path| path == LONE_MESHES));
    // The corpus reaches every optional branch of readVertices.
    for (branch, count) in [
        ("offset slots", offset_slots),
        ("untextured parts", untextured),
        ("uv1", uv1),
        ("uv2", uv2),
        ("vertex extensions", extended),
    ] {
        assert!(count > 0, "no {branch} in the corpus");
    }
}
