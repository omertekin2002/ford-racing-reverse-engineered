//! Parses every `*.DXT` archive, every `3dobjs.XBX`/`3dobjsp.XBX` mesh pair, every `bininfo.BIN`/`3dobjdb.BIN`
//! scene pair, every `graphics.pcg` collection, every `*.spc` sound bank and `*.mpc`/`*.vpc` cue index, the fonts and
//! their atlases and every `LANGUAGE/*.DAT` translation table in the repo's `game/` and compares the result with the
//! TypeScript engine's, as written by `engine/scripts/rust-oracle-dxt.ts`, `engine/scripts/rust-oracle-xbx.ts`,
//! `engine/scripts/rust-oracle-scene.ts`, `engine/scripts/rust-oracle-pcg.ts`, `engine/scripts/rust-oracle-spc.ts`
//! and `engine/scripts/rust-oracle-fonts.ts` to the files named by `FR3_TS_DXT_ORACLE`, `FR3_TS_XBX_ORACLE`,
//! `FR3_TS_SCENE_ORACLE`, `FR3_TS_PCG_ORACLE`, `FR3_TS_SPC_ORACLE` and `FR3_TS_FONTS_ORACLE`. It also shapes every code
//! unit, every translation, hand-picked and fuzzed strings with each font and compares that with the TypeScript
//! engine's text shaping, as written by `engine/scripts/rust-oracle-text.ts` to the file named by `FR3_TS_TEXT_ORACLE`,
//! and parses every `*.UI` script and fuzzed ones like the TypeScript engine's UI script parser, as written by
//! `engine/scripts/rust-oracle-ui.ts` to the file named by `FR3_TS_UI_ORACLE`, and reads the ten vehicle databases,
//! every car, every other `DATA/**/*.DAT` and `*.TXT` text database and fuzzed vehicle files like the TypeScript
//! engine's database readers, as written by `engine/scripts/rust-oracle-db.ts` to the file named by
//! `FR3_TS_DB_ORACLE`, and parses every racing line, `TRACKS.DAT`, every main gate file, every track config,
//! `SURFACE.DAT`, the camera files and fuzzed ones like the TypeScript engine's track and camera parsers, as written by
//! `engine/scripts/rust-oracle-tracks.ts` to the file named by `FR3_TS_TRACKS_ORACLE`, and parses `GAMEDATA.DAT`, the
//! `DIFFMULT/` tables, `RULES.DAT`, every race definition, `COMP.DAT`, `WORLD.DAT`, the reward objectives, `UNLOCK.DAT`
//! and fuzzed ones like the TypeScript engine's race and career parsers, as written by
//! `engine/scripts/rust-oracle-race.ts` to the file named by `FR3_TS_RACE_ORACLE`, and parses `ENGSND.DAT`,
//! `VOLUMES.DAT`, `SND_TRKS.DAT`, every track's `STATIC.DAT`, `ANIMATED.DAT` and `REVERB.DAT`, `SPEECH.DAT`,
//! `TRK_PART.TPE`, every `BONUS/`, `CONES/`, `TIME/`, `TUNING/` and `VIBRATE/` file and fuzzed ones like the TypeScript
//! engine's sound and track-extras parsers, as written by `engine/scripts/rust-oracle-sound.ts` to the file named by
//! `FR3_TS_SOUND_ORACLE`.
//! Each test is skipped without `game/` or its oracle, except under CI, where either one missing is a failure.

use std::collections::{BTreeMap, HashMap};
use std::io::BufRead;
use std::path::Path;

use fr3_formats::databases::grammar::{FieldValue, Schema};
use fr3_formats::databases::{
    BodyRecord, BrakeRecord, CameraDefinition, CarRecord, CollisionSphere, Competition, ControlRecord, Database,
    DatabaseText, DifficultyMultiplierKind, EngineRecord, Error as DbError, GearboxRecord, MaterialRecord,
    MountingSpecific, OverlayRecord, Pair, PointMass, RaceParticipant, RacingLine, ResolvedCarConfig, RewardObjective,
    RewardValue, SetupRecord, SurfaceRecord, TextRow, TrackCone, TrackConfig, TrackGroupValues,
    TrackGroupValuesOptions, TrackPath, TrackRecord, TyreRecord, VEHICLE_FILES, ViewportConfiguration,
    decode_database_text, load_vehicle_databases, parse_animated_sounds, parse_body_database, parse_brake_database,
    parse_camera_database, parse_camera_override, parse_camera_viewports, parse_car_database, parse_collection_unlocks,
    parse_competitions, parse_control_database, parse_difficulty_multipliers, parse_engine_database,
    parse_engine_sound_database, parse_game_data, parse_gearbox_database, parse_material_database,
    parse_overlay_database, parse_quick_race, parse_race_definition, parse_racing_line, parse_reverb_sounds,
    parse_reward_objectives, parse_rules_database, parse_setup_database, parse_sound_tracks, parse_speech_database,
    parse_static_sounds, parse_surface_database, parse_track_bonuses, parse_track_cones, parse_track_config,
    parse_track_database, parse_track_gates, parse_track_group_values, parse_track_group_values_with,
    parse_track_particles, parse_tyre_database, parse_vibration_patterns, parse_volume_database, parse_world_ratings,
    read_database_text, resolve_car_config,
};
use fr3_formats::dxt::{TextureArchive, TextureRecord, decode_texture_mip, parse_textures_dxt};
use fr3_formats::fonts::{FontAtlas, ParsedFont, build_font_atlas, parse_fonts};
use fr3_formats::js_map::JsMap;
use fr3_formats::le::WordPairs;
use fr3_formats::pcg::{
    PcgCollection, PcgEncoding, decode_pcg_entry_rgba, find_pcg_entry, parse_pcg, resolve_ui_texture_ref,
};
use fr3_formats::scene::{
    BinInfo, SceneCamera, SceneChild, SceneChildren, SceneDatabase, SceneRoot, parse_3dobjdb, parse_bininfo,
};
use fr3_formats::spc::{MpcIndex, ParseMpcOptions, SpcBank, parse_mpc, parse_spc};
use fr3_formats::text::{layout_text, lookup_glyph, measure_text_line, to_lower_case, transliterate_for_font};
use fr3_formats::tlate::{TranslationTable, parse_translation_table};
use fr3_formats::ui_script::{
    Error as UiError, ParsedUiScript, UiNode, UiScriptLoaderOptions, Vec2, collect_ui_nodes, decode_ui_source,
    index_ui_templates, parse_ui_script, tokenize_ui,
};
use fr3_formats::xbx::{MeshPart, MeshPartGeometry, MeshSlot, XbxVertexOptions, parse_3dobjs_xbx, parse_xbx};
use fr3_vfs::{DirVfs, Vfs, normalize_game_path, unpack_fr3_resource};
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

/// `bininfo.BIN`/`3dobjdb.BIN` pairs: 160 cars, 127 tracks, 173 UI, 1 debug and 1 misc.
const SCENE_PAIRS: usize = 462;

/// Hashes little-endian bytes in file order, like rust-oracle-scene.ts's `Digest`.
struct SceneDigest(Sha256);

impl SceneDigest {
    fn new() -> Self {
        Self(Sha256::new())
    }

    fn u32(&mut self, value: u32) -> &mut Self {
        self.0.update(value.to_le_bytes());
        self
    }

    fn len(&mut self, len: usize) -> &mut Self {
        self.u32(u32::try_from(len).unwrap())
    }

    fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.update(bytes);
        self
    }

    fn hex(&mut self) -> String {
        format!("{:x}", std::mem::take(&mut self.0).finalize())
    }
}

fn records_sha256<const N: usize>(records: &[[u8; N]]) -> String {
    SceneDigest::new().bytes(records.as_flattened()).hex()
}

fn pairs_sha256(pairs: WordPairs<'_>) -> String {
    sha256(pairs.as_bytes())
}

fn hash_child(digest: &mut SceneDigest, child: &SceneChild<'_>) {
    digest
        .u32(child.mesh_slot_id)
        .u32(child.flags)
        .bytes(child.transform.as_bytes());
    digest.len(child.pairs.len()).bytes(child.pairs.as_bytes());
    digest.len(child.children.len());
    for nested in &child.children {
        hash_child(digest, nested);
    }
}

fn hash_camera(digest: &mut SceneDigest, camera: &SceneCamera<'_>) {
    digest.bytes(camera.raw).len(camera.children.len());
    for nested in &camera.children {
        hash_camera(digest, nested);
    }
}

/// What the oracle records for a root.
fn describe_root(root: &SceneRoot<'_>) -> Value {
    let mut transforms = SceneDigest::new();
    for transform in &root.transforms {
        transforms
            .bytes(transform.first.as_bytes())
            .bytes(transform.second.as_bytes())
            .bytes(transform.words.as_bytes());
    }
    let mut cameras = SceneDigest::new();
    for camera in &root.cameras {
        hash_camera(&mut cameras, camera);
    }
    let children = match &root.children {
        SceneChildren::Indirect(references) => json!({ "kind": "indirect", "references": references.to_vec() }),
        SceneChildren::Inline(nodes) => {
            let mut inline = SceneDigest::new();
            for child in nodes {
                hash_child(&mut inline, child);
            }
            json!({ "kind": "inline", "count": nodes.len(), "sha256": inline.hex() })
        }
    };
    json!({
        "shapeId": root.shape_id,
        "mode": root.mode,
        "cameraControl": root.camera_control,
        "declaredInlineChildren": root.declared_inline_children,
        "declaredChildPairs": root.declared_child_pairs,
        "meshSlotId": root.mesh_slot_id,
        "controlWords": root.control_words,
        "transforms": root.transforms.len(),
        "transformsSha256": transforms.hex(),
        "boundaries": root.boundaries.len(),
        "boundariesSha256": records_sha256(root.boundaries),
        "points": root.points.len(),
        "pointsSha256": sha256(root.points.as_bytes()),
        "references": root.references.len(),
        "referencesSha256": pairs_sha256(root.references),
        "secondaryRecords": root.secondary_records.len(),
        "secondaryRecordsSha256": records_sha256(root.secondary_records),
        "modeBoundaries": root.mode_boundaries.len(),
        "modeBoundariesSha256": records_sha256(root.mode_boundaries),
        "cameras": root.cameras.len(),
        "camerasSha256": cameras.hex(),
        "modePairs": root.mode_pairs.len(),
        "modePairsSha256": pairs_sha256(root.mode_pairs),
        "lodValues": root.lod_values.len(),
        "lodValuesSha256": sha256(root.lod_values.as_bytes()),
        "preMeshWords": root.pre_mesh_words.len(),
        "preMeshWordsSha256": sha256(root.pre_mesh_words.as_bytes()),
        "meshPairs": root.mesh_pairs.len(),
        "meshPairsSha256": pairs_sha256(root.mesh_pairs),
        "children": children,
    })
}

/// What the oracle records for a scene database.
fn describe_scene(scene: &SceneDatabase<'_>) -> Value {
    let mut animation = SceneDigest::new();
    for group in &scene.animation_groups {
        animation.len(group.len());
        for band in group {
            animation.bytes(&[band.option0, band.option1]).len(band.ranges.len());
            for range in &band.ranges {
                let [first, second] = range.trailing_words;
                animation.bytes(range.values.as_bytes()).u32(first).u32(second);
            }
        }
    }
    let mut boundary = SceneDigest::new();
    for group in &scene.boundary_groups {
        boundary.len(group.len());
        for entry in group {
            boundary.bytes(entry.points.as_bytes()).u32(entry.last_word);
        }
    }
    let mut named = SceneDigest::new();
    for record in &scene.named_records {
        named
            .u32(record.identifier)
            .u32(record.flags)
            .len(record.name_bytes.len())
            .bytes(record.name_bytes);
        named
            .len(record.name.len())
            .bytes(record.name.as_bytes())
            .bytes(record.fields);
    }
    json!({
        "version": scene.version,
        "header": scene.header.to_vec(),
        "roots": scene.roots.iter().map(describe_root).collect::<Vec<_>>(),
        "animationGroups": scene.animation_groups.len(),
        "animationSha256": animation.hex(),
        "boundaryGroups": scene.boundary_groups.len(),
        "boundarySha256": boundary.hex(),
        "namedRecords": scene.named_records.len(),
        "namedRecordsSha256": named.hex(),
    })
}

/// What the oracle records for a name table file.
fn describe_bininfo(bininfo: &BinInfo<'_>) -> Value {
    let tables = bininfo
        .tables()
        .into_iter()
        .map(|(name, strings)| {
            let line = json!({ "count": strings.len(), "sha256": sha256(strings.join("\0").as_bytes()) });
            (name.to_owned(), line)
        })
        .collect();
    Value::Object(tables)
}

/// Counts of what the scene corpus test compared, and of the branches it reached.
#[derive(Default)]
struct SceneCounts {
    roots: usize,
    inline_children: usize,
    cameras: usize,
    named_records: usize,
    version17: usize,
    indirect_roots: usize,
    out_of_order: usize,
    animation_ranges: usize,
    planar_boundaries: usize,
    max_depth: usize,
}

impl SceneCounts {
    fn add_children(&mut self, children: &[SceneChild<'_>], depth: usize) {
        for child in children {
            self.inline_children += 1;
            self.max_depth = self.max_depth.max(depth);
            self.add_children(&child.children, depth + 1);
        }
    }

    fn add_cameras(&mut self, cameras: &[SceneCamera<'_>], depth: usize) {
        for camera in cameras {
            self.cameras += 1;
            self.max_depth = self.max_depth.max(depth);
            self.add_cameras(&camera.children, depth + 1);
        }
    }

    fn add(&mut self, scene: &SceneDatabase<'_>, in_file_order: bool) {
        self.roots += scene.roots.len();
        self.named_records += scene.named_records.len();
        self.version17 += usize::from(scene.version == 17);
        self.out_of_order += usize::from(!in_file_order);
        self.animation_ranges += scene
            .animation_groups
            .iter()
            .flatten()
            .map(|band| band.ranges.len())
            .sum::<usize>();
        self.planar_boundaries += scene.boundary_groups.iter().map(Vec::len).sum::<usize>();
        for root in &scene.roots {
            self.add_cameras(&root.cameras, 1);
            match &root.children {
                SceneChildren::Inline(nodes) => self.add_children(nodes, 1),
                SceneChildren::Indirect(_) => self.indirect_roots += 1,
            }
        }
    }
}

/// Whether the file stores its roots in shape order: the first root's shape id, at byte 16 after the header, is 0.
fn roots_in_file_order(bytes: &[u8], scene: &SceneDatabase<'_>) -> bool {
    let first = scene.header.len() * 4 + 16;
    scene.roots.is_empty() || bytes.get(first..first + 4) == Some(&[0, 0, 0, 0][..])
}

#[test]
fn parses_every_scene_pair_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_SCENE_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_SCENE_ORACLE pointing at engine/scripts/rust-oracle-scene.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "scene corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the scene corpus test: it {reason}");
        return;
    };

    let vfs = DirVfs::open(&game).unwrap();
    // Like rust-oracle-scene.ts: every directory with a bininfo.bin and a 3dobjdb.bin.
    let dirs: Vec<String> = vfs
        .list("")
        .into_iter()
        .filter_map(|path| path.strip_suffix("/bininfo.bin").map(str::to_owned))
        .filter(|dir| vfs.exists(&format!("{dir}/3dobjdb.bin")))
        .collect();
    let lines: Vec<String> = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(Result::unwrap)
        .collect();
    assert_eq!(lines.len(), dirs.len(), "DirVfs and NodeVfs list different scene pairs");

    let (mut mismatches, mut typescript_errors, mut rust_errors, mut counts) = (0, 0, 0, SceneCounts::default());
    for (dir, line) in dirs.iter().zip(&lines) {
        let wanted: Value = serde_json::from_str(line).unwrap();
        assert_eq!(wanted["path"], **dir, "DirVfs and NodeVfs list different scene pairs");
        let unpack = |name: &str| {
            unpack_fr3_resource(&vfs.read(&format!("{dir}/{name}")).unwrap()).map(|bytes| bytes.into_owned())
        };
        let actual = match (unpack("bininfo.bin"), unpack("3dobjdb.bin")) {
            (Ok(names), Ok(data)) => match parse_bininfo(&names) {
                Ok(bininfo) => match parse_3dobjdb(&data, Some(&bininfo)) {
                    Ok(scene) => {
                        counts.add(&scene, roots_in_file_order(&data, &scene));
                        json!({ "path": dir, "bininfo": describe_bininfo(&bininfo), "scene": describe_scene(&scene) })
                    }
                    Err(error) => json!({ "path": dir, "error": error.to_string() }),
                },
                Err(error) => json!({ "path": dir, "error": error.to_string() }),
            },
            (Err(error), _) | (_, Err(error)) => json!({ "path": dir, "error": error.to_string() }),
        };
        typescript_errors += usize::from(wanted.get("error").is_some());
        rust_errors += usize::from(actual.get("error").is_some());
        // Error messages can come from different decoders, so only whether there was an error is compared.
        let same = match (wanted.get("error"), actual.get("error")) {
            (Some(_), Some(_)) => true,
            (None, None) => wanted == actual,
            _ => false,
        };
        if !same {
            mismatches += 1;
            let shorten = |value: &Value| value.to_string().chars().take(2000).collect::<String>();
            eprintln!(
                "mismatch for {dir}:\n  typescript: {}\n  rust:       {}",
                shorten(&wanted),
                shorten(&actual)
            );
        }
    }
    let SceneCounts {
        roots,
        inline_children,
        cameras,
        named_records,
        version17,
        indirect_roots,
        out_of_order,
        animation_ranges,
        planar_boundaries,
        max_depth,
    } = counts;
    println!(
        "compared {} scene pairs ({typescript_errors} rejected by TypeScript, {rust_errors} by Rust): {roots} roots, \
         {inline_children} inline children, {cameras} cameras, {named_records} named records, {animation_ranges} \
         animation ranges, {planar_boundaries} planar boundaries; {version17} version 17, {indirect_roots} indirect \
         roots, {out_of_order} stored out of shape order, nesting \
         {max_depth} deep: {mismatches} mismatches",
        dirs.len()
    );
    assert_eq!(mismatches, 0);
    // Every pair in the game parses; matching rejections would hide a regression shared by both engines.
    assert_eq!((typescript_errors, rust_errors), (0, 0));
    assert_eq!(dirs.len(), SCENE_PAIRS);
    // The corpus reaches the branches the unit tests build by hand.
    for (branch, count) in [
        ("inline children", inline_children),
        ("cameras", cameras),
        ("named records", named_records),
        ("version 17 files", version17),
        ("indirect roots", indirect_roots),
        ("animation ranges", animation_ranges),
        ("planar boundaries", planar_boundaries),
    ] {
        assert!(count > 0, "no {branch} in the corpus");
    }
    assert!(max_depth <= fr3_formats::scene::MAX_NESTING);
}

/// `graphics.pcg` collections: boot, loading, HUD, menu and background graphics.
const PCG_COLLECTIONS: usize = 58;
/// The entries in them: 1,206 DXT3 and 16 raw.
const PCG_ENTRIES: usize = 1222;

/// The index `find_pcg_entry` returns, as rust-oracle-pcg.ts writes it.
fn find_index(collection: &PcgCollection<'_>, name: &str) -> Value {
    find_pcg_entry(collection, name)
        .and_then(|found| collection.entries.iter().position(|entry| std::ptr::eq(entry, found)))
        .map_or(Value::Null, Value::from)
}

/// The oracle's line for a parsed collection.
fn describe_pcg(path: &str, bytes: &[u8], collection: &PcgCollection<'_>) -> Value {
    let entries: Vec<Value> = collection
        .entries
        .iter()
        .map(|entry| {
            // The TypeScript engine takes the R, G, B of raw pictures for B, G, R (`data_tables.rs` has the original's).
            let raw = entry.encoding == PcgEncoding::RawRgbInva;
            let rgba = match decode_pcg_entry_rgba(entry) {
                Ok(mut rgba) => {
                    if raw {
                        rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
                    }
                    sha256(&rgba)
                }
                Err(error) => format!("decode error: {error}"),
            };
            let payload_end = entry.offset + 0x80 + entry.payload.len();
            json!({
                "name": entry.name,
                "offset": entry.offset,
                "spanSize": entry.span_size,
                "paletteSelector": entry.palette_selector,
                "encodingSelector": entry.encoding_selector,
                "encoding": if raw { "raw-bgr-inva" } else { entry.encoding.as_str() },
                "storedWidth": entry.stored_width,
                "storedHeight": entry.stored_height,
                "logicalWidth": entry.logical_width,
                "logicalHeight": entry.logical_height,
                "tileColumns": entry.tile_columns,
                "tileRows": entry.tile_rows,
                "alphaFlag": entry.alpha_flag,
                "declaredPayloadBytes": entry.declared_payload_bytes,
                "extraBytes": entry.extra_bytes,
                "payloadSha256": sha256(entry.payload),
                "extraSha256": sha256(&bytes[payload_end..entry.offset + entry.span_size]),
                "rgbaSha256": rgba,
                "findUpper": find_index(collection, &entry.name.to_uppercase()),
                "findPrefix": find_index(collection, &format!("{}~", entry.name)),
            })
        })
        .collect();
    json!({
        "path": path,
        "count": collection.count,
        "year": collection.year,
        "creationMeta": collection.creation_meta,
        "reserved": collection.reserved,
        "payloadBase": collection.payload_base,
        "entries": entries,
    })
}

#[test]
fn parses_and_decodes_every_pcg_collection_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_PCG_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_PCG_ORACLE pointing at engine/scripts/rust-oracle-pcg.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "PCG corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the PCG corpus test: it {reason}");
        return;
    };

    let vfs = DirVfs::open(&game).unwrap();
    let mut lines: Vec<Value> = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    // The last line holds the UI texture paths and what they resolve to.
    let wanted_refs = lines.pop().unwrap()["uiTextureRefs"].as_array().unwrap().clone();
    let paths: Vec<String> = vfs.list("").into_iter().filter(|path| path.ends_with(".pcg")).collect();
    assert_eq!(
        paths,
        lines
            .iter()
            .map(|line| line["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        "DirVfs and NodeVfs list different PCG collections"
    );

    // Resolved up front, so each collection's lookups run while it is parsed and none is kept: the corpus decodes
    // to about 116 million pixels.
    let mut refs: Vec<Value> = wanted_refs
        .iter()
        .map(|wanted| {
            let raw = wanted["raw"].as_str().unwrap();
            let target = resolve_ui_texture_ref(raw).map(|target| {
                json!({
                    "pcgPath": target.pcg_path,
                    "entryName": target.entry_name,
                    "registeredKey": target.registered_key,
                })
            });
            json!({ "raw": raw, "target": target, "entryIndex": null })
        })
        .collect();

    let (mut mismatches, mut rejected, mut entries, mut raw, mut extra, mut pixels) = (0, 0, 0, 0, 0, 0u64);
    for (path, wanted) in paths.iter().zip(&lines) {
        let actual = match vfs.read_unpacked(path) {
            Ok(bytes) => match parse_pcg(&bytes) {
                Ok(collection) => {
                    entries += collection.entries.len();
                    for entry in &collection.entries {
                        raw += usize::from(entry.encoding == PcgEncoding::RawRgbInva);
                        extra += usize::from(entry.extra_bytes > 0);
                        pixels += u64::from(entry.stored_width) * u64::from(entry.stored_height);
                    }
                    for found in refs.iter_mut().filter(|found| found["target"]["pcgPath"] == **path) {
                        let name = found["target"]["entryName"].as_str().unwrap().to_owned();
                        found["entryIndex"] = find_index(&collection, &name);
                    }
                    describe_pcg(path, &bytes, &collection)
                }
                Err(error) => json!({ "path": path, "error": error.to_string() }),
            },
            Err(error) => json!({ "path": path, "error": error.to_string() }),
        };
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
    let mut ref_mismatches = 0;
    for (wanted, actual) in wanted_refs.iter().zip(&refs) {
        if wanted != actual {
            ref_mismatches += 1;
            eprintln!("UI texture ref mismatch:\n  typescript: {wanted}\n  rust:       {actual}");
        }
    }
    let found = refs.iter().filter(|found| !found["entryIndex"].is_null()).count();
    println!(
        "compared {} PCG collections ({rejected} rejected by both), {entries} entries ({raw} raw, {extra} with extra \
         bytes), {pixels} decoded pixels, and {} UI texture paths ({found} found in their collection): {mismatches} \
         collection and {ref_mismatches} UI texture path mismatches",
        paths.len(),
        refs.len()
    );
    assert_eq!((mismatches, ref_mismatches), (0, 0));
    // Every collection in the game parses; matching rejections would hide a regression shared by both engines.
    assert_eq!(rejected, 0);
    assert_eq!(
        (paths.len(), entries, raw, extra),
        (PCG_COLLECTIONS, PCG_ENTRIES, 16, 16)
    );
}

/// `*.spc` sound banks.
const SPC_BANKS: usize = 119;
/// `*.mpc` music and `*.vpc` speech cue indexes.
const MPC_INDEXES: usize = 6;

/// The oracle's line for a parsed SPC bank.
fn describe_spc(path: &str, bank: &SpcBank<'_>) -> Value {
    let entries: Vec<Value> = bank
        .entries
        .iter()
        .map(|entry| {
            let wave = &entry.wave;
            let format = wave.format;
            let smpl_loops: Vec<Value> = wave
                .smpl_loops
                .iter()
                .map(|found| {
                    json!({
                        "cueId": found.cue_id,
                        "type": found.loop_type,
                        "startFrame": found.start_frame,
                        "endFrameInclusive": found.end_frame_inclusive,
                        "fraction": found.fraction,
                        "playCount": found.play_count,
                    })
                })
                .collect();
            let wsmp_loops: Vec<Value> = wave
                .wsmp_loops
                .iter()
                .map(|found| {
                    json!({
                        "type": found.loop_type,
                        "startFrame": found.start_frame,
                        "frameCount": found.frame_count,
                    })
                })
                .collect();
            json!({
                "name": entry.name,
                "metadataSha256": sha256(entry.metadata),
                "offset": entry.offset,
                "length": entry.length,
                "format": {
                    "codec": format.codec,
                    "channels": format.channels,
                    "sampleRate": format.sample_rate,
                    "byteRate": format.byte_rate,
                    "blockAlign": format.block_align,
                    "bitsPerSample": format.bits_per_sample,
                },
                "smplLoops": smpl_loops,
                "wsmpLoops": wsmp_loops,
                "riffSha256": sha256(wave.riff),
                "dataSha256": sha256(wave.data),
            })
        })
        .collect();
    json!({
        "path": path,
        "payloadOffset": bank.payload_offset,
        "leftoverBytes": bank.leftover_bytes,
        "entries": entries,
    })
}

/// The oracle's line for an MPC/VPC index: parsed strictly, or failing that with both tolerances.
fn describe_mpc<'a>(path: &str, bytes: &'a [u8]) -> (Value, Option<MpcIndex<'a>>) {
    let (strict_error, parsed) = match parse_mpc(bytes, ParseMpcOptions::default()) {
        Ok(index) => (None, Ok(index)),
        Err(error) => {
            let tolerant = ParseMpcOptions {
                allow_shortfall: true,
                allow_partial_trailing_entry: true,
            };
            (Some(error.to_string()), parse_mpc(bytes, tolerant))
        }
    };
    let index = match parsed {
        Ok(index) => index,
        Err(error) => return (json!({ "path": path, "error": error.to_string() }), None),
    };
    let entries: Vec<Value> = index
        .entries
        .iter()
        .map(|entry| {
            json!({
                "stem": entry.stem,
                "fileStem": entry.file_stem,
                "metadataSha256": sha256(entry.metadata),
            })
        })
        .collect();
    let line = json!({
        "path": path,
        "mode": if strict_error.is_none() { "strict" } else { "tolerant" },
        "strictError": strict_error,
        "declaredCount": index.declared_count,
        "shortfall": index.shortfall,
        "entries": entries,
    });
    (line, Some(index))
}

#[test]
fn parses_every_spc_bank_and_mpc_index_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_SPC_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_SPC_ORACLE pointing at engine/scripts/rust-oracle-spc.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "SPC corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the SPC corpus test: it {reason}");
        return;
    };

    let vfs = DirVfs::open(&game).unwrap();
    let lines: Vec<Value> = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    let paths: Vec<String> = vfs
        .list("")
        .into_iter()
        .filter(|path| path.ends_with(".spc") || path.ends_with(".mpc") || path.ends_with(".vpc"))
        .collect();
    assert_eq!(
        paths,
        lines
            .iter()
            .map(|line| line["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        "DirVfs and NodeVfs list different SPC, MPC and VPC files"
    );

    let (mut mismatches, mut rejected, mut banks, mut indexes) = (0, 0, 0, 0);
    let (mut entries, mut smpl_loops, mut wsmp_loops, mut leftover) = (0, 0, 0, 0);
    let (mut cues, mut paired, mut tolerant, mut shortfall) = (0, 0, 0, 0u64);
    for (path, wanted) in paths.iter().zip(&lines) {
        let actual = match vfs.read_unpacked(path) {
            Ok(bytes) if path.ends_with(".spc") => match parse_spc(&bytes) {
                Ok(bank) => {
                    banks += 1;
                    entries += bank.entries.len();
                    leftover += bank.leftover_bytes;
                    for entry in &bank.entries {
                        smpl_loops += entry.wave.smpl_loops.len();
                        wsmp_loops += entry.wave.wsmp_loops.len();
                    }
                    describe_spc(path, &bank)
                }
                Err(error) => json!({ "path": path, "error": error.to_string() }),
            },
            Ok(bytes) => {
                let (line, index) = describe_mpc(path, &bytes);
                if let Some(index) = index {
                    indexes += 1;
                    cues += index.entries.len();
                    paired += usize::from(index.entries.iter().any(|entry| entry.file_stem.is_some()));
                    tolerant += usize::from(!line["strictError"].is_null());
                    shortfall += u64::from(index.shortfall);
                }
                line
            }
            Err(error) => json!({ "path": path, "error": error.to_string() }),
        };
        rejected += usize::from(wanted.get("error").is_some());
        // Every field is compared, error messages included: both engines throw the same ones for these formats.
        if *wanted != actual {
            mismatches += 1;
            eprintln!("mismatch for {path}:\n  typescript: {wanted}\n  rust:       {actual}");
        }
    }
    println!(
        "compared {banks} SPC banks ({entries} entries, {smpl_loops} smpl loops, {wsmp_loops} wsmp loops, {leftover} \
         leftover bytes) and {indexes} MPC/VPC indexes ({cues} cues, {paired} paired, {tolerant} only parsed \
         tolerantly with {shortfall} missing entries), {rejected} rejected by TypeScript: {mismatches} mismatches",
    );
    assert_eq!(mismatches, 0);
    // Every file in the game parses; matching rejections would hide a regression shared by both engines.
    assert_eq!(rejected, 0);
    assert_eq!((banks, indexes), (SPC_BANKS, MPC_INDEXES));
}

/// The fonts in `FONTS/fontbase.dat`.
const FONTS: usize = 6;
/// The glyphs in each of them.
const GLYPHS_PER_FONT: usize = 134;
/// The 12 `TLATE_*.DAT` tables and `ADDON.DAT`.
const TRANSLATION_TABLES: usize = 13;

fn f64_bits(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

/// The oracle's `atlas` for a font.
fn describe_atlas(atlas: &FontAtlas) -> Value {
    let glyphs: Vec<Value> = atlas
        .glyphs
        .values()
        .map(|metrics| {
            json!({
                "codePoint": metrics.code_point,
                "glyph": metrics.glyph,
                "cellX": metrics.cell_x,
                "cellY": metrics.cell_y,
                "u0": f64_bits(metrics.u0),
                "v0": f64_bits(metrics.v0),
                "u1": f64_bits(metrics.u1),
                "v1": f64_bits(metrics.v1),
            })
        })
        .collect();
    json!({
        "width": atlas.width,
        "height": atlas.height,
        "rgbaSha256": sha256(&atlas.rgba),
        "glyphs": glyphs,
        "fallback": atlas.fallback.map(|metrics| metrics.glyph),
    })
}

/// The oracle's line for a parsed font.
fn describe_font(font: &ParsedFont<'_>) -> Value {
    let descriptor = &font.descriptor;
    let atlas = match build_font_atlas(font) {
        Ok(atlas) => describe_atlas(&atlas),
        Err(error) => json!({ "error": error.to_string() }),
    };
    let glyphs: Vec<Value> = font
        .glyphs
        .iter()
        .map(|glyph| {
            json!({
                "codePoint": glyph.code_point,
                "width": glyph.width,
                "height": glyph.height,
                "leftBearing": glyph.left_bearing,
                "bodyWidth": glyph.body_width,
                "rightBearing": glyph.right_bearing,
                "advance": glyph.advance,
                "coverageSha256": sha256(glyph.coverage),
            })
        })
        .collect();
    let kerning: Vec<Value> = font
        .kerning
        .iter()
        .map(|pair| json!({ "left": pair.left, "right": pair.right, "adjustment": pair.adjustment }))
        .collect();
    json!({
        "font": descriptor.index,
        "name": descriptor.name,
        "rasterMode": descriptor.raster_mode,
        "glyphCount": descriptor.glyph_count,
        "cellWidth": descriptor.cell_width,
        "cellHeight": descriptor.cell_height,
        "requestedHeight": descriptor.requested_height,
        "requestedWidth": descriptor.requested_width,
        "italic": descriptor.italic,
        "kerningCount": descriptor.kerning_count,
        "weightBits": descriptor.weight.to_bits(),
        "kerningOffset": descriptor.kerning_offset,
        "glyphOffset": descriptor.glyph_offset,
        "glyphs": glyphs,
        "glyphMap": font.glyph_map.iter().map(|(code_point, glyph)| json!([code_point, glyph])).collect::<Vec<_>>(),
        "kerning": kerning,
        "kerningMap": font.kerning_map.iter().map(|(key, adjustment)| json!([key, adjustment])).collect::<Vec<_>>(),
        "atlas": atlas,
    })
}

/// The oracle's line for a parsed translation table.
fn describe_table(path: &str, table: &TranslationTable) -> Value {
    let pairs = |map: &fr3_formats::js_map::JsMap<String, String>| -> Vec<Value> {
        map.iter().map(|(key, value)| json!([key, value])).collect()
    };
    json!({
        "path": path,
        "lineCount": table.line_count,
        "commentLines": table.comment_lines,
        "blankLines": table.blank_lines,
        "entries": pairs(&table.entries),
        "lowerIndex": pairs(&table.lower_index),
    })
}

#[test]
fn parses_the_fonts_and_every_translation_table_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_FONTS_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_FONTS_ORACLE pointing at engine/scripts/rust-oracle-fonts.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "fonts and TLATE corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the fonts and TLATE corpus test: it {reason}");
        return;
    };

    let vfs = DirVfs::open(&game).unwrap();
    let lines: Vec<Value> = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    let (wanted_fonts, wanted_tables) =
        lines.split_at(lines.iter().take_while(|line| line.get("path").is_none()).count());

    let mut actual_fonts = Vec::new();
    let (mut glyphs, mut atlas_pixels, mut kerning_pairs) = (0, 0u64, 0);
    let read = |path: &str| vfs.read_unpacked(path).map_err(|error| error.to_string());
    match read("FONTS/fontbase.dat").and_then(|base| Ok((base, read("FONTS/fontdata.dat")?))) {
        Ok((base, data)) => match parse_fonts(&base, &data) {
            Ok(fonts) => {
                for font in &fonts {
                    glyphs += font.glyphs.len();
                    kerning_pairs += font.kerning.len();
                    assert_eq!(font.glyphs.len(), GLYPHS_PER_FONT, "font {}", font.descriptor.index);
                    if let Ok(atlas) = build_font_atlas(font) {
                        atlas_pixels += u64::from(atlas.width) * u64::from(atlas.height);
                    }
                    actual_fonts.push(describe_font(font));
                }
            }
            Err(error) => actual_fonts.push(json!({ "error": error.to_string() })),
        },
        Err(error) => actual_fonts.push(json!({ "error": error })),
    }

    let paths: Vec<String> = vfs
        .list("language/")
        .into_iter()
        .filter(|path| path.to_ascii_lowercase().ends_with(".dat"))
        .collect();
    assert_eq!(
        paths,
        wanted_tables
            .iter()
            .map(|line| line["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        "DirVfs and NodeVfs list different LANGUAGE/*.DAT files"
    );

    // Every field is compared, error messages included: both engines throw the same ones for these formats.
    let mut mismatches = 0;
    if actual_fonts.len() != wanted_fonts.len() {
        mismatches += 1;
        eprintln!(
            "TypeScript read {} font lines, Rust {}",
            wanted_fonts.len(),
            actual_fonts.len()
        );
    }
    for (wanted, actual) in wanted_fonts.iter().zip(&actual_fonts) {
        if wanted != actual {
            mismatches += 1;
            eprintln!("font mismatch:\n  typescript: {wanted}\n  rust:       {actual}");
        }
    }

    let (mut tables, mut entries, mut duplicates, mut rejected) = (0, 0, 0, 0);
    for (path, wanted) in paths.iter().zip(wanted_tables) {
        let actual = match vfs.read_unpacked(path) {
            Ok(bytes) => match parse_translation_table(&bytes) {
                Ok(table) => {
                    tables += 1;
                    entries += table.entries.len();
                    duplicates += table.line_count - table.comment_lines - table.blank_lines - table.entries.len();
                    describe_table(path, &table)
                }
                Err(error) => json!({ "path": path, "error": error.to_string() }),
            },
            Err(error) => json!({ "path": path, "error": error.to_string() }),
        };
        rejected += usize::from(wanted.get("error").is_some());
        if *wanted != actual {
            mismatches += 1;
            eprintln!("mismatch for {path}:\n  typescript: {wanted}\n  rust:       {actual}");
        }
    }
    println!(
        "compared {} fonts ({glyphs} glyphs, {kerning_pairs} kerning pairs, {atlas_pixels} atlas pixels) and {tables} \
         translation tables ({entries} entries, {duplicates} repeated keys), {rejected} tables rejected by TypeScript: \
         {mismatches} mismatches",
        actual_fonts.len(),
    );
    assert_eq!(mismatches, 0);
    // Every file in the game parses; matching rejections would hide a regression shared by both engines.
    assert_eq!(rejected, 0);
    assert_eq!((actual_fonts.len(), tables), (FONTS, TRANSLATION_TABLES));
}

/// The values in all 13 translation tables.
const TRANSLATION_VALUES: usize = 21_038;

/// The oracle's doubles are the hex bits of their encoding.
fn f64_from_bits(value: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(value.as_str().unwrap(), 16).unwrap())
}

fn code_units(value: &Value) -> Vec<u16> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|unit| u16::try_from(unit.as_u64().unwrap()).unwrap())
        .collect()
}

/// The `layoutText` settings the oracle's `grid` line lists.
struct LayoutGrid {
    /// `[box_width, scale, word_wrap]`.
    configs: Vec<(f64, f64, bool)>,
    justify: Vec<f64>,
    heights: Vec<f64>,
}

impl LayoutGrid {
    fn from_oracle(grid: &Value) -> Self {
        let doubles = |key: &str| grid[key].as_array().unwrap().iter().map(f64_from_bits).collect();
        let configs = grid["configs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|config| {
                (
                    f64_from_bits(&config[0]),
                    f64_from_bits(&config[1]),
                    config[2].as_bool().unwrap(),
                )
            })
            .collect();
        Self {
            configs,
            justify: doubles("justify"),
            heights: doubles("heights"),
        }
    }

    /// The oracle's layout digest for the `index`th string of a set, and the number of layouts it covers.
    fn digest(&self, font: &ParsedFont<'_>, text: &[u16], index: usize, full: bool) -> (String, usize) {
        let mut hash = Sha256::new();
        let mut layouts = 0;
        let mut add = |box_width, box_height, justify, wrap, scale| {
            let lines = layout_text(font, text, box_width, box_height, justify, wrap, scale);
            hash.update((lines.len() as u32).to_le_bytes());
            for line in &lines {
                hash.update((line.text.len() as u32).to_le_bytes());
                for unit in &line.text {
                    hash.update(unit.to_le_bytes());
                }
                for value in [line.width, line.x, line.y] {
                    hash.update(value.to_le_bytes());
                }
            }
            layouts += 1;
        };
        for (k, &(box_width, scale, wrap)) in self.configs.iter().enumerate() {
            if full {
                for &justify in &self.justify {
                    for &height in &self.heights {
                        add(box_width, height, justify, wrap, scale);
                    }
                }
            } else {
                let justify = self.justify[(index + k) % self.justify.len()];
                let height = self.heights[(index + 3 * k) % self.heights.len()];
                add(box_width, height, justify, wrap, scale);
            }
        }
        (format!("{:x}", hash.finalize())[..16].to_owned(), layouts)
    }
}

/// Compares two lists element by element, printing the first few differences; returns the number of differences.
fn count_differences(what: &str, wanted: &[Value], actual: &[Value]) -> usize {
    let mut differences = usize::from(wanted.len() != actual.len());
    if differences > 0 {
        eprintln!("{what}: TypeScript has {} items, Rust {}", wanted.len(), actual.len());
    }
    for (index, (wanted, actual)) in wanted.iter().zip(actual).enumerate() {
        if wanted != actual {
            differences += 1;
            if differences <= 5 {
                eprintln!("{what} item {index}:\n  typescript: {wanted}\n  rust:       {actual}");
            }
        }
    }
    differences
}

#[test]
fn shapes_text_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_TEXT_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_TEXT_ORACLE pointing at engine/scripts/rust-oracle-text.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "text shaping corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the text shaping corpus test: it {reason}");
        return;
    };

    let vfs = DirVfs::open(&game).unwrap();
    let (base, data) = (
        vfs.read_unpacked("FONTS/fontbase.dat").unwrap(),
        vfs.read_unpacked("FONTS/fontdata.dat").unwrap(),
    );
    let fonts = parse_fonts(&base, &data).unwrap();
    let tables: BTreeMap<String, Vec<Vec<u16>>> = vfs
        .list("language/")
        .into_iter()
        .filter(|path| path.to_ascii_lowercase().ends_with(".dat"))
        .map(|path| {
            let table = parse_translation_table(&vfs.read_unpacked(&path).unwrap()).unwrap();
            let values = table
                .entries
                .values()
                .map(|value| value.encode_utf16().collect())
                .collect();
            (path, values)
        })
        .collect();

    let mut lines = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let grid = LayoutGrid::from_oracle(&lines.next().unwrap()["grid"]);

    let mut mismatches = 0;
    let (mut unit_fonts, mut strings, mut layouts) = (0, 0, 0);
    let mut tlate_values: BTreeMap<usize, usize> = BTreeMap::new();
    let mut sets = BTreeMap::new();
    for line in lines {
        if let Some(index) = line.get("units") {
            let font = &fonts[index.as_u64().unwrap() as usize];
            let (mut transliterated, mut lookup_runs) = (Vec::new(), Vec::new());
            let mut last_glyph = None;
            for unit in 0..=u16::MAX {
                let result = transliterate_for_font(font, &[unit]);
                if result != [unit] {
                    transliterated.push(json!([unit, result]));
                }
                let glyph = lookup_glyph(font, unit).map_or(-1, |glyph| {
                    font.glyphs.iter().position(|g| std::ptr::eq(g, glyph)).unwrap() as i64
                });
                if last_glyph != Some(glyph) {
                    lookup_runs.push(json!([unit, glyph]));
                    last_glyph = Some(glyph);
                }
            }
            let what = format!("font {index}");
            mismatches += count_differences(
                &format!("{what} transliterated units"),
                line["transliterated"].as_array().unwrap(),
                &transliterated,
            );
            mismatches += count_differences(
                &format!("{what} lookupGlyph runs"),
                line["lookupRuns"].as_array().unwrap(),
                &lookup_runs,
            );
            unit_fonts += 1;
            continue;
        }

        let source = line["strings"].as_str().unwrap();
        let font_index = line["font"].as_u64().unwrap() as usize;
        let font = &fonts[font_index];
        let full = line["full"].as_bool().unwrap();
        let texts = match line.get("texts") {
            Some(texts) => texts.as_array().unwrap().iter().map(code_units).collect(),
            None => {
                *tlate_values.entry(font_index).or_default() += tables[source].len();
                tables[source].clone()
            }
        };
        let set = sets.entry(source.to_owned()).or_insert((0, 0));
        *set = (set.0 + 1, texts.len());
        let actual: Vec<Value> = texts
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let transliterated = transliterate_for_font(font, text);
                let (digest, count) = grid.digest(font, text, index, full);
                layouts += count;
                json!([
                    (transliterated != *text).then_some(transliterated),
                    f64_bits(measure_text_line(font, text)),
                    digest,
                ])
            })
            .collect();
        strings += texts.len();
        mismatches += count_differences(
            &format!("{source} in font {font_index}"),
            line["results"].as_array().unwrap(),
            &actual,
        );
    }

    println!(
        "compared {} code units in each of {unit_fonts} fonts, {strings} strings ({} TLATE values per font, {} \
         handpicked and {} fuzz) and {layouts} layouts: {mismatches} mismatches",
        u16::MAX as usize + 1,
        tlate_values.values().next().copied().unwrap_or(0),
        sets.get("handpicked").map_or(0, |set| set.1),
        sets.get("fuzz").map_or(0, |set| set.1),
    );
    assert_eq!(mismatches, 0);
    assert_eq!(unit_fonts, fonts.len());
    assert_eq!(fonts.len(), FONTS);
    assert_eq!(sets.len(), TRANSLATION_TABLES + 2);
    assert!(sets.values().all(|&(fonts, _)| fonts == FONTS));
    assert!(tlate_values.values().all(|&count| count == TRANSLATION_VALUES));
}

/// The `.UI` scripts under `UI/`.
const UI_SCRIPTS: usize = 92;
/// The oracle's generated scripts.
const UI_FUZZ_CASES: usize = 3000;

fn describe_pair(value: Vec2) -> Value {
    json!([f64_bits(value[0]), f64_bits(value[1])])
}

/// A node as the UI oracle writes it: an array, in `describeNode`'s order.
fn describe_ui_node(node: &UiNode) -> Value {
    json!([
        node.widget_type.name(),
        node.object_id,
        node.inherited_from,
        node.children.len(),
        f64_bits(node.animation_type),
        f64_bits(node.autosize),
        f64_bits(node.clear),
        f64_bits(node.drawable),
        f64_bits(node.stretch_graphic),
        f64_bits(node.word_wrap),
        describe_pair(node.flip_graphic),
        f64_bits(node.font),
        f64_bits(node.highlighted_font),
        f64_bits(node.item_number),
        node.text,
        f64_bits(node.text_justify),
        node.texture_enum,
        node.colour,
        node.colour_start,
        node.colour_end,
        node.highlighted_colour,
        node.font_colour,
        node.font_colour_start,
        node.highlighted_font_colour,
        node.highlighted_font_colour_start,
        describe_pair(node.position_start),
        describe_pair(node.position_end),
        describe_pair(node.size),
        node.size_start.map(describe_pair),
        node.size_end.map(describe_pair),
        describe_pair(node.justify_offset),
        f64_bits(node.time_length),
        f64_bits(node.offset_time),
    ])
}

/// What the UI oracle's `describe` writes for a parse: `[nodes, connections, resources, diagnostics,
/// balancedBlocks]`, or `[message]` for an error.
fn describe_ui_parse(parsed: &Result<ParsedUiScript, UiError>) -> Value {
    let parsed = match parsed {
        Ok(parsed) => parsed,
        Err(error) => return json!([error.to_string()]),
    };
    let nodes: Vec<Value> = collect_ui_nodes(&parsed.roots)
        .into_iter()
        .map(describe_ui_node)
        .collect();
    let connections: Vec<Value> = parsed
        .connections
        .iter()
        .map(|c| json!([c.source_id, c.up, c.down, c.left, c.right]))
        .collect();
    let resources: Vec<Value> = parsed
        .resources
        .iter()
        .map(|r| json!([r.kind.name(), r.path, f64_bits(r.arg0), f64_bits(r.arg1)]))
        .collect();
    json!([
        nodes,
        connections,
        resources,
        parsed.diagnostics,
        parsed.balanced_blocks
    ])
}

fn describe_ui_templates(templates: &JsMap<String, UiNode>) -> Value {
    templates
        .iter()
        .map(|(key, node)| {
            let nodes: Vec<Value> = collect_ui_nodes(std::slice::from_ref(node))
                .into_iter()
                .map(describe_ui_node)
                .collect();
            json!([key, nodes])
        })
        .collect()
}

fn from_hex(value: &Value) -> Vec<u8> {
    let hex = value.as_str().unwrap();
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

/// Tallies of what a UI parse produced, for the summary line.
#[derive(Default)]
struct UiCounts {
    files: usize,
    nodes: usize,
    connections: usize,
    resources: usize,
    diagnostics: usize,
    errors: usize,
}

impl UiCounts {
    fn add(&mut self, parsed: &Result<ParsedUiScript, UiError>) {
        self.files += 1;
        match parsed {
            Ok(parsed) => {
                self.nodes += collect_ui_nodes(&parsed.roots).len();
                self.connections += parsed.connections.len();
                self.resources += parsed.resources.len();
                self.diagnostics += parsed.diagnostics.len();
            }
            Err(_) => self.errors += 1,
        }
    }
}

impl std::fmt::Display for UiCounts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} scripts ({} nodes, {} connections, {} resources, {} diagnostics, {} errors)",
            self.files, self.nodes, self.connections, self.resources, self.diagnostics, self.errors
        )
    }
}

#[test]
fn parses_every_ui_script_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_UI_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_UI_ORACLE pointing at engine/scripts/rust-oracle-ui.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "UI script corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the UI script corpus test: it {reason}");
        return;
    };

    // Read as demoAssets.ts's loadInterfaceAssets and readUiScript read them.
    let vfs = DirVfs::open(&game).unwrap();
    let paths: Vec<String> = vfs
        .list("ui/")
        .into_iter()
        .filter(|path| path.to_ascii_lowercase().ends_with(".ui"))
        .collect();
    let scripts: HashMap<String, String> = paths
        .iter()
        .map(|path| {
            (
                normalize_game_path(path),
                decode_ui_source(&vfs.read_unpacked(path).unwrap()),
            )
        })
        .collect();
    let read_file = |path: &str| scripts.get(&normalize_game_path(path)).cloned();
    let mut templates = JsMap::new();
    for common in ["UI/COMOBJ/COMOBJ.UI", "UI/STD_OBJS.UI"] {
        if let Some(source) = read_file(common) {
            let options = UiScriptLoaderOptions {
                read_file: Some(&read_file),
                templates: Some(&templates),
                ..UiScriptLoaderOptions::default()
            };
            let parsed = parse_ui_script(&source, &options).unwrap();
            index_ui_templates(&parsed.roots, &mut templates);
        }
    }

    let mut lines = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let mut mismatches = 0;
    mismatches += count_differences(
        "templates",
        lines.next().unwrap()["templates"].as_array().unwrap(),
        describe_ui_templates(&templates).as_array().unwrap(),
    );

    let options = UiScriptLoaderOptions {
        read_file: Some(&read_file),
        templates: Some(&templates),
        ..UiScriptLoaderOptions::default()
    };
    let (mut bare_counts, mut templated_counts) = (UiCounts::default(), UiCounts::default());
    let mut oracle_paths = Vec::new();
    let mut fuzz_lines = Vec::new();
    for line in lines {
        if line.get("fuzz").is_some() {
            fuzz_lines.push(line);
            continue;
        }
        let path = line["path"].as_str().unwrap().to_owned();
        let source = &scripts[&normalize_game_path(&path)];
        let bare = parse_ui_script(source, &UiScriptLoaderOptions::default());
        let templated = parse_ui_script(source, &options);
        bare_counts.add(&bare);
        templated_counts.add(&templated);
        for (mode, actual) in [("bare", &bare), ("templated", &templated)] {
            let actual = describe_ui_parse(actual);
            if line[mode] != actual {
                mismatches += 1;
                eprintln!(
                    "{mode} mismatch for {path}:\n  typescript: {}\n  rust:       {actual}",
                    line[mode]
                );
            }
        }
        oracle_paths.push(path);
    }
    assert_eq!(paths, oracle_paths, "DirVfs and NodeVfs list different UI/*.UI files");

    let mut fuzz_counts = UiCounts::default();
    let mut fuzz_mismatches = 0;
    let mut errors: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut long_numbers, mut negative_zeros, mut non_ascii, mut invalid_utf8) = (0, 0, 0, 0);
    for line in &fuzz_lines {
        let index = line["fuzz"].as_u64().unwrap();
        let main = from_hex(&line["main"]);
        let includes: HashMap<String, String> = line["includes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|include| {
                (
                    include[0].as_str().unwrap().to_owned(),
                    decode_ui_source(&from_hex(&include[1])),
                )
            })
            .collect();
        let read_include = |path: &str| includes.get(&to_lower_case(&path.replace('\\', "/"))).cloned();
        let read_file = line["readFile"]
            .as_bool()
            .unwrap()
            .then_some(&read_include as &dyn Fn(&str) -> Option<String>);
        let max_depth = line["maxDepth"].as_u64().map_or(20, |depth| depth as usize);
        let mut templates = JsMap::new();
        let mut template_results = Vec::new();
        for source in line["templates"].as_array().unwrap() {
            let options = UiScriptLoaderOptions {
                read_file,
                templates: Some(&templates),
                max_depth,
            };
            let parsed = parse_ui_script(&decode_ui_source(&from_hex(source)), &options);
            template_results.push(describe_ui_parse(&parsed));
            if let Ok(parsed) = parsed {
                index_ui_templates(&parsed.roots, &mut templates);
            }
        }
        let options = UiScriptLoaderOptions {
            read_file,
            templates: Some(&templates),
            max_depth,
        };
        let source = decode_ui_source(&main);
        let parsed = parse_ui_script(&source, &options);
        fuzz_counts.add(&parsed);
        if let Err(error) = &parsed {
            let kind = match error {
                UiError::NestingDepth { .. } => "nesting depth",
                UiError::CyclicInclude { .. } => "cyclic include",
                UiError::IncludeDepth { .. } => "include depth",
                _ => "other",
            };
            *errors.entry(kind).or_default() += 1;
        }
        let tokens = tokenize_ui(&source);
        long_numbers += usize::from(tokens.iter().any(|token| {
            token
                .trim_start_matches(['+', '-'])
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count()
                > 19
        }));
        negative_zeros += usize::from(tokens.contains(&"-0"));
        non_ascii += usize::from(!main.is_ascii());
        invalid_utf8 += usize::from(std::str::from_utf8(&main).is_err());

        let description = json!([
            template_results,
            describe_ui_templates(&templates),
            describe_ui_parse(&parsed)
        ]);
        let digest = format!("{:x}", Sha256::digest(serde_json::to_string(&description).unwrap()));
        if digest[..16] != *line["digest"].as_str().unwrap() {
            fuzz_mismatches += 1;
            if fuzz_mismatches <= 5 {
                eprintln!("fuzz case {index} mismatch: rust {description}");
            }
        }
    }

    println!(
        "compared {UI_SCRIPTS} UI scripts bare ({bare_counts}) and with {} templates and includes ({templated_counts}): \
         {mismatches} mismatches; {} fuzz cases ({fuzz_counts}; errors {errors:?}; {long_numbers} with numbers longer \
         than i64, {negative_zeros} with -0, {non_ascii} with non-ASCII bytes, {invalid_utf8} with invalid UTF-8): \
         {fuzz_mismatches} mismatches",
        templates.len(),
        fuzz_lines.len(),
    );
    assert_eq!((mismatches, fuzz_mismatches), (0, 0));
    assert_eq!((paths.len(), fuzz_lines.len()), (UI_SCRIPTS, UI_FUZZ_CASES));
    // Every game script parses; matching errors would hide a regression shared by both engines.
    assert_eq!((bare_counts.errors, templated_counts.errors), (0, 0));
    for kind in ["nesting depth", "cyclic include", "include depth"] {
        assert!(
            errors.get(kind).is_some_and(|&count| count > 0),
            "no fuzz case hit the {kind} error"
        );
    }
    assert!(long_numbers > 0 && negative_zeros > 0 && non_ascii > 0 && invalid_utf8 > 0);
}

/// The car ids in `CARDATA.DAT`.
const CARS: usize = 148;
/// The `DATA/**/*.DAT` and `*.TXT` files other than the ten vehicle databases.
const OTHER_TEXT_DATABASES: usize = 676;
/// The oracle's generated vehicle files.
const DB_FUZZ_CASES: usize = 3000;

fn bits(values: &[f64]) -> Value {
    values.iter().map(|value| json!(f64_bits(*value))).collect()
}

fn pair_bits(values: &[Pair]) -> Value {
    values.iter().map(|pair| bits(pair)).collect()
}

/// A schema's values in its tag order, as the database oracle's `fields` writes them.
fn describe_fields<S: Schema>(fields: &S) -> Value {
    fields
        .values()
        .into_iter()
        .map(|(_, value)| match value {
            None => Value::Null,
            Some(FieldValue::Number(value)) => json!(f64_bits(value)),
            Some(FieldValue::Identifier(value)) => json!(value),
            Some(FieldValue::Flag(value)) => json!(value),
            Some(FieldValue::Numbers(values)) => bits(values),
            Some(FieldValue::Curve(values)) => pair_bits(values),
        })
        .collect()
}

fn describe_mass(mass: &PointMass) -> Value {
    json!([mass.component, f64_bits(mass.mass), bits(&mass.position)])
}

fn describe_spheres(spheres: &[CollisionSphere]) -> Value {
    spheres
        .iter()
        .map(|sphere| json!([bits(&sphere.position), f64_bits(sphere.radius)]))
        .collect()
}

fn describe_engine(r: &EngineRecord) -> Value {
    json!([
        r.id,
        r.parent_id,
        describe_fields(&r.fields),
        pair_bits(&r.torque_curve),
        bits(&r.torque),
        f64_bits(r.peak_power_rpm),
        f64_bits(r.inverse_turbo_mass)
    ])
}

fn describe_gearbox(r: &GearboxRecord) -> Value {
    json!([r.id, r.parent_id, describe_fields(&r.fields)])
}

fn describe_tyre(r: &TyreRecord) -> Value {
    let table = |rows: &Option<Vec<Vec<f64>>>| {
        rows.as_ref()
            .map(|rows| rows.iter().map(|row| bits(row)).collect::<Value>())
    };
    let sounds: Vec<Value> = r
        .sounds
        .iter()
        .map(|s| json!([s.sound_type, pair_bits(&s.values), f64_bits(s.start_rpm)]))
        .collect();
    json!([
        r.id,
        r.parent_id,
        describe_fields(&r.fields),
        table(&r.longitudinal_slip),
        table(&r.lateral_slip),
        r.vertical_load.as_deref().map(pair_bits),
        r.camber_thrust.as_deref().map(pair_bits),
        sounds
    ])
}

fn describe_car(r: &CarRecord) -> Value {
    let performance: Vec<Value> = r
        .performance
        .iter()
        .map(|p| json!([p.performance_type, f64_bits(p.value)]))
        .collect();
    let liveries: Vec<Value> = r.liveries.iter().map(|l| json!([l.livery_type, l.stem])).collect();
    json!([r.id, describe_fields(&r.fields), performance, liveries])
}

fn describe_body(r: &BodyRecord) -> Value {
    let masses: Vec<Value> = r.masses.iter().map(describe_mass).collect();
    let aerofoils: Vec<Value> = r
        .aerofoils
        .iter()
        .map(|a| json!([a.aerofoil_type, a.vertices.iter().map(|v| bits(v)).collect::<Value>()]))
        .collect();
    json!([
        r.id,
        r.parent_id,
        describe_fields(&r.fields),
        masses,
        describe_spheres(&r.collision_spheres),
        aerofoils
    ])
}

fn describe_brake(r: &BrakeRecord) -> Value {
    json!([
        r.id,
        r.parent_id,
        f64_bits(r.brake_speed),
        bits(&r.brake_radius),
        bits(&r.brake_max_force),
        f64_bits(r.additional_braking)
    ])
}

fn describe_setup(r: &SetupRecord) -> Value {
    let gears: Vec<Value> = r
        .gear_ratios
        .iter()
        .map(|g| json!([f64_bits(g.index), f64_bits(g.ratio)]))
        .collect();
    json!([
        r.id,
        r.parent_id,
        describe_fields(&r.fields),
        gears,
        r.ballast.as_ref().map(describe_mass)
    ])
}

fn describe_control(r: &ControlRecord) -> Value {
    json!([r.id, describe_fields(&r.fields)])
}

fn describe_material(r: &MaterialRecord) -> Value {
    json!([r.id, describe_fields(&r.fields)])
}

fn describe_overlay(r: &OverlayRecord) -> Value {
    let gauges: Vec<Value> = r
        .gauges
        .iter()
        .map(|g| {
            json!([
                g.kind.name(),
                g.asset,
                f64_bits(g.maximum),
                describe_fields(&g.placement)
            ])
        })
        .collect();
    json!([r.id, describe_fields(&r.fields), gauges])
}

/// `[entries]` with each entry `[key, record]`, or `[message]`.
fn describe_database<T>(
    parsed: Result<Database<T>, DbError>,
    describe: fn(&T) -> Value,
) -> (Value, Result<(), String>) {
    match parsed {
        Ok(db) => {
            let entries: Vec<Value> = db.iter().map(|(key, record)| json!([key, describe(record)])).collect();
            (json!([entries]), Ok(()))
        }
        Err(error) => (json!([error.to_string()]), Err(error.to_string())),
    }
}

/// Parses a vehicle file with its parser and describes the result, with the error message if it failed.
fn parse_vehicle_file(file: &str, text: &str) -> (Value, Result<(), String>) {
    match file {
        "CARDATA.DAT" => describe_database(parse_car_database(text), describe_car),
        "BODYDATA.DAT" => describe_database(parse_body_database(text), describe_body),
        "ENGDATA.DAT" => describe_database(parse_engine_database(text), describe_engine),
        "GEARDATA.DAT" => describe_database(parse_gearbox_database(text), describe_gearbox),
        "TYREDATA.DAT" => describe_database(parse_tyre_database(text), describe_tyre),
        "BRAKDATA.DAT" => describe_database(parse_brake_database(text), describe_brake),
        "CARSETUP.DAT" => describe_database(parse_setup_database(text), describe_setup),
        "CTRLDATA.DAT" => describe_database(parse_control_database(text), describe_control),
        "MATDATA.DAT" => describe_database(parse_material_database(text), describe_material),
        "OVERDATA.DAT" => describe_database(parse_overlay_database(text), describe_overlay),
        other => panic!("{other} is not a vehicle database"),
    }
}

fn describe_text_rows(rows: &[TextRow]) -> Value {
    rows.iter().map(|row| json!([row.line, row.tokens])).collect()
}

/// `[preamble, directives]`, or `[message]`.
fn describe_grammar(read: &Result<DatabaseText, DbError>) -> Value {
    match read {
        Ok(read) => {
            let directives: Vec<Value> = read
                .directives
                .iter()
                .map(|d| json!([d.tag, d.line, d.tokens, describe_text_rows(&d.rows)]))
                .collect();
            json!([describe_text_rows(&read.preamble), directives])
        }
        Err(error) => json!([error.to_string()]),
    }
}

fn describe_resolved(resolved: Result<ResolvedCarConfig<'_>, DbError>) -> Value {
    match resolved {
        Ok(c) => {
            let masses: Vec<Value> = c.body.masses.iter().map(describe_mass).collect();
            json!([
                c.car.id,
                c.body.id,
                c.body.parent_id,
                masses,
                describe_spheres(&c.body.collision_spheres),
                c.shape_folder,
                c.engine.id,
                c.gearbox.id,
                c.front_tyre.id,
                c.rear_tyre.id,
                c.brakes.id,
                c.setup.id,
                c.control.id,
                c.overlay.map(|overlay| &overlay.id)
            ])
        }
        Err(error) => json!([error.to_string()]),
    }
}

/// A value's JSON, cut to its first 2000 characters for a failure message.
fn clip(value: &Value) -> String {
    value.to_string().chars().take(2000).collect()
}

fn digest16(value: &Value) -> String {
    format!("{:x}", Sha256::digest(serde_json::to_string(value).unwrap()))[..16].to_owned()
}

/// The kind of a fuzzed parse error the test requires the fuzz to reach.
fn database_error_kind(message: &str) -> &'static str {
    [
        ("duplicate record", "duplicate record"),
        ("Missing :", "missing field"),
        ("must be declared earlier", "undeclared parent"),
        ("invalid real number", "bad number"),
        ("invalid integer", "bad number"),
        (" rows, got ", "row count"),
        ("unterminated quoted value", "unterminated quote"),
    ]
    .into_iter()
    .find(|(needle, _)| message.contains(needle))
    .map_or("other", |(_, kind)| kind)
}

#[test]
fn reads_every_text_database_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_DB_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_DB_ORACLE pointing at engine/scripts/rust-oracle-db.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "text database corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the text database corpus test: it {reason}");
        return;
    };

    // Read as TypeScript's vfs.readText reads them.
    let vfs = DirVfs::open(&game).unwrap();
    let read_text = |path: &str| vfs.read_unpacked(path).map(|bytes| decode_database_text(&bytes));
    let db = load_vehicle_databases(read_text).unwrap();

    let lines = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let mut mismatches = 0;
    let mut report = |what: String, wanted: &Value, actual: &Value| {
        if wanted != actual {
            mismatches += 1;
            if mismatches <= 5 {
                eprintln!(
                    "{what} mismatch:\n  typescript: {}\n  rust:       {}",
                    clip(wanted),
                    clip(actual)
                );
            }
        }
    };
    let mut texts: HashMap<String, String> = HashMap::new();
    let (mut records, mut car_lines, mut resolved) = (0, Vec::new(), 0);
    let (mut other_paths, mut other_directives, mut other_errors) = (Vec::new(), 0, 0);
    let mut fuzz_lines = Vec::new();
    for line in lines {
        if line.get("fuzz").is_some() {
            fuzz_lines.push(line);
        } else if let Some(file) = line.get("file").and_then(Value::as_str) {
            let text = read_text(&format!("DATA/ASCII/CARS/{file}")).unwrap();
            report(
                format!("{file} grammar"),
                &line["grammar"],
                &describe_grammar(&read_database_text(&text)),
            );
            let (parsed, outcome) = parse_vehicle_file(file, &text);
            assert_eq!(outcome, Ok(()), "{file} does not parse");
            records += parsed[0].as_array().unwrap().len();
            report(format!("{file} records"), &line["parsed"], &parsed);
            texts.insert(file.to_owned(), text);
        } else if let Some(car) = line.get("car").and_then(Value::as_str) {
            let actual = describe_resolved(resolve_car_config(&db, car));
            resolved += usize::from(actual.as_array().unwrap().len() > 1);
            report(format!("car {car:?}"), &line["resolved"], &actual);
            car_lines.push(car.to_owned());
        } else if let Some(path) = line.get("path").and_then(Value::as_str) {
            let read = read_database_text(&read_text(path).unwrap());
            match &read {
                Ok(read) => other_directives += read.directives.len(),
                Err(_) => other_errors += 1,
            }
            report(
                path.to_owned(),
                &line["digest"],
                &json!(digest16(&describe_grammar(&read))),
            );
            other_paths.push(path.to_owned());
        } else {
            panic!("unexpected oracle line {}", clip(&line));
        }
    }
    assert_eq!(
        texts.len(),
        VEHICLE_FILES.len(),
        "the oracle did not cover every vehicle database"
    );
    let ids: Vec<String> = db.cars.values().map(|car| car.id.clone()).collect();
    assert_eq!(car_lines[..ids.len()], ids, "the oracle and Rust list different cars");
    let vehicle_paths: Vec<String> = VEHICLE_FILES
        .iter()
        .map(|file| normalize_game_path(&format!("DATA/ASCII/CARS/{file}")))
        .collect();
    let listed: Vec<String> = vfs
        .list("data/")
        .into_iter()
        .filter(|path| {
            let lower = path.to_ascii_lowercase();
            (lower.ends_with(".dat") || lower.ends_with(".txt")) && !vehicle_paths.contains(path)
        })
        .collect();
    assert_eq!(listed, other_paths, "DirVfs and NodeVfs list different text databases");

    let mut fuzz_mismatches = 0;
    let mut outcomes: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut errors: BTreeMap<&str, usize> = BTreeMap::new();
    for line in &fuzz_lines {
        let file = VEHICLE_FILES.iter().find(|file| **file == line["file"]).unwrap();
        let base: Vec<&str> = texts[*file].split('\n').collect();
        let mut lines = Vec::new();
        for segment in line["segments"].as_array().unwrap() {
            match segment {
                Value::String(line) => lines.push(line.as_str()),
                range => {
                    let (start, end) = (range[0].as_u64().unwrap() as usize, range[1].as_u64().unwrap() as usize);
                    lines.extend_from_slice(&base[start..end]);
                }
            }
        }
        let (parsed, outcome) = parse_vehicle_file(file, &lines.join("\n"));
        let counts = outcomes.entry(file).or_default();
        match outcome {
            Ok(()) => counts.0 += 1,
            Err(message) => {
                counts.1 += 1;
                *errors.entry(database_error_kind(&message)).or_default() += 1;
            }
        }
        if digest16(&parsed) != line["digest"] {
            fuzz_mismatches += 1;
            if fuzz_mismatches <= 5 {
                eprintln!("fuzz case {} ({file}) mismatch: rust {}", line["fuzz"], clip(&parsed));
            }
        }
    }

    println!(
        "compared {} vehicle databases ({records} records) and {} cars ({resolved} resolved, {} more ids), and read \
         {} other text databases ({other_directives} directives, {other_errors} errors): {mismatches} mismatches; {} \
         fuzz cases (ok, error by file {outcomes:?}; errors {errors:?}): {fuzz_mismatches} mismatches",
        texts.len(),
        ids.len(),
        car_lines.len() - ids.len(),
        other_paths.len(),
        fuzz_lines.len(),
    );
    assert_eq!((mismatches, fuzz_mismatches), (0, 0));
    assert_eq!(
        (ids.len(), other_paths.len(), fuzz_lines.len()),
        (CARS, OTHER_TEXT_DATABASES, DB_FUZZ_CASES)
    );
    for file in VEHICLE_FILES {
        let (ok, failed) = outcomes.get(file).copied().unwrap_or_default();
        assert!(
            ok > 0 && failed > 0,
            "the fuzz needs both parses and errors for {file}: {ok} parsed, {failed} failed"
        );
    }
    for kind in [
        "duplicate record",
        "missing field",
        "undeclared parent",
        "bad number",
        "row count",
        "unterminated quote",
    ] {
        assert!(
            errors.get(kind).is_some_and(|&count| count > 0),
            "no fuzz case hit the {kind} error"
        );
    }
}

/// The racing lines: every `DATA/ASCII/TRACKS/` file and `DATA/ASCII/AI_DFLT.DAT`.
const RACING_LINES: usize = 127;
/// The `DATA/ASCII/GATE/MAIN/` files.
const GATE_FILES: usize = 125;
/// The `3DDATA/TRACKS/CONFIGS/*.cfg` files.
const TRACK_CONFIGS: usize = 125;
/// The `DATA/ASCII/CAMERAS/` files, each read with the three camera parsers.
const CAMERA_FILES: usize = 4;
/// The track oracle's generated files.
const TRACK_FUZZ_CASES: usize = 3200;

fn describe_path(path: Option<&TrackPath>) -> Value {
    path.map_or(Value::Null, |path| {
        json!([
            f64_bits(path.length),
            path.points.iter().map(|p| bits(p)).collect::<Value>()
        ])
    })
}

fn describe_racing_line(r: &RacingLine) -> Value {
    let points: Vec<Value> = r
        .points
        .iter()
        .map(|p| {
            json!([
                bits(&p.position),
                bits(&p.lateral),
                bits(&p.forward),
                f64_bits(p.width),
                f64_bits(p.offset),
                f64_bits(p.curvature_radius)
            ])
        })
        .collect();
    json!([
        f64_bits(r.version),
        r.creation_date,
        f64_bits(r.timestamp),
        r.scene_name,
        f64_bits(r.tolerance),
        r.reverse,
        f64_bits(r.length),
        f64_bits(r.edge_modifier),
        points,
        describe_path(r.pit_lane.as_ref()),
        describe_path(r.garage_line.as_ref()),
        f64_bits(r.flying_lap_start_interpolant),
        describe_fields(&r.metadata)
    ])
}

fn describe_track(r: &TrackRecord) -> Value {
    let difficulty: Vec<Value> = r.difficulty.iter().map(|values| bits(values)).collect();
    json!([r.id, describe_fields(&r.fields), difficulty])
}

fn describe_track_config(c: &TrackConfig) -> Value {
    json!([
        [f64_bits(c.fog.density), bits(&c.fog.colour)],
        f64_bits(c.car_headlight_strength),
        f64_bits(c.track_wetness),
        f64_bits(c.sun_flare_size),
        c.heat_haze_strength.map(f64_bits),
        c.snow_density.map(f64_bits)
    ])
}

fn describe_surface(r: &SurfaceRecord) -> Value {
    json!([r.id, describe_fields(&r.fields)])
}

fn describe_camera(c: &CameraDefinition) -> Value {
    let specific = c.mounting.type_specific.as_ref().map(|specific| match specific {
        MountingSpecific::Parameters(values) => json!(["parameters", bits(values)]),
        MountingSpecific::SubjectBinding { binding, values } => json!(["subjectBinding", binding, bits(values)]),
    });
    let shake = c
        .mounting
        .shake
        .as_ref()
        .map(|shake| json!([shake.enabled, bits(&shake.values)]));
    let scales: Vec<Value> = c
        .subject_scales
        .iter()
        .map(|s| json!([s.subject_id, f64_bits(s.scale)]))
        .collect();
    json!([
        c.subtype,
        c.group,
        c.label,
        c.level,
        describe_fields(&c.fields),
        [c.mounting.offset.as_ref().map(|offset| bits(offset)), specific, shake],
        scales
    ])
}

fn describe_viewports(v: &ViewportConfiguration) -> Value {
    let aspects: Vec<Value> = v
        .aspects
        .iter()
        .map(|a| json!([a.aspect_ratio, bits(&a.single), [bits(&a.split[0]), bits(&a.split[1])]]))
        .collect();
    json!([v.viewport_type, aspects])
}

/// `[result]`, or `[message]`, with the error message if it failed.
fn describe_result<T>(parsed: Result<T, DbError>, describe: impl FnOnce(T) -> Value) -> (Value, Result<(), String>) {
    match parsed {
        Ok(value) => (json!([describe(value)]), Ok(())),
        Err(error) => (json!([error.to_string()]), Err(error.to_string())),
    }
}

/// Parses a track or camera file with the oracle's parser `kind` and describes the result.
fn parse_track_file(kind: &str, text: &str) -> (Value, Result<(), String>) {
    fn entries<T>(db: &Database<T>, describe: fn(&T) -> Value) -> Value {
        db.iter().map(|(key, record)| json!([key, describe(record)])).collect()
    }
    match kind {
        "racingLine" => describe_result(parse_racing_line(text), |r| describe_racing_line(&r)),
        "tracks" => describe_result(parse_track_database(text), |db| entries(&db, describe_track)),
        "gates" => describe_result(parse_track_gates(text), |gates| {
            gates.iter().map(describe_fields).collect()
        }),
        "config" => describe_result(parse_track_config(text), |c| describe_track_config(&c)),
        "surface" => describe_result(parse_surface_database(text), |db| entries(&db, describe_surface)),
        "cameras" => describe_result(parse_camera_database(text), |cameras| {
            cameras.iter().map(describe_camera).collect()
        }),
        "viewports" => describe_result(parse_camera_viewports(text), |viewports| {
            viewports.iter().map(describe_viewports).collect()
        }),
        "override" => describe_result(parse_camera_override(text), |o| {
            json!([o.subtype, f64_bits(o.fov), o.source_token])
        }),
        other => panic!("unknown track oracle kind {other}"),
    }
}

#[test]
fn reads_every_track_and_camera_database_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_TRACKS_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_TRACKS_ORACLE pointing at engine/scripts/rust-oracle-tracks.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "track database corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the track database corpus test: it {reason}");
        return;
    };

    // Read as TypeScript's vfs.readText reads them.
    let vfs = DirVfs::open(&game).unwrap();
    let read_text = |path: &str| decode_database_text(&vfs.read_unpacked(path).unwrap());

    let lines = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let mut mismatches = 0;
    let mut texts: HashMap<String, String> = HashMap::new();
    let mut corpus: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // Per kind: files that parsed, files that failed, and records (points, tracks, gates, cameras, ...) compared.
    let mut parsed_counts: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    let mut fuzz_lines = Vec::new();
    for line in lines {
        if line.get("fuzz").is_some() {
            fuzz_lines.push(line);
            continue;
        }
        let (Some(kind), Some(path)) = (line["kind"].as_str(), line["path"].as_str()) else {
            panic!("unexpected oracle line {}", clip(&line));
        };
        let text = texts.entry(path.to_owned()).or_insert_with(|| read_text(path));
        let (actual, outcome) = parse_track_file(kind, text);
        let counts = parsed_counts.entry(kind.to_owned()).or_default();
        match outcome {
            Ok(()) => {
                counts.0 += 1;
                let result = &actual[0];
                counts.2 += match kind {
                    "racingLine" => result[8].as_array().unwrap().len(),
                    "config" | "override" => 1,
                    _ => result.as_array().unwrap().len(),
                };
            }
            Err(_) => counts.1 += 1,
        }
        if actual != line["parsed"] {
            mismatches += 1;
            if mismatches <= 5 {
                eprintln!(
                    "{kind} {path} mismatch:\n  typescript: {}\n  rust:       {}",
                    clip(&line["parsed"]),
                    clip(&actual)
                );
            }
        }
        corpus.entry(kind.to_owned()).or_default().push(path.to_owned());
    }

    // The oracle covered exactly the files DirVfs finds.
    let listed = |prefix: &str| {
        let mut files = vfs.list(prefix);
        files.sort();
        files
    };
    let mut racing_lines = listed("data/ascii/tracks/");
    racing_lines.push(normalize_game_path("DATA/ASCII/AI_DFLT.DAT"));
    let cameras = listed("data/ascii/cameras/");
    let expected: BTreeMap<String, Vec<String>> = [
        ("racingLine", racing_lines),
        ("tracks", vec![normalize_game_path("DATA/ASCII/TRACKS.DAT")]),
        ("gates", listed("data/ascii/gate/main/")),
        ("config", listed("3ddata/tracks/configs/")),
        ("surface", vec![normalize_game_path("DATA/ASCII/SURFACE.DAT")]),
        ("cameras", cameras.clone()),
        ("viewports", cameras.clone()),
        ("override", cameras),
    ]
    .into_iter()
    .map(|(kind, files)| (kind.to_owned(), files))
    .collect();
    assert_eq!(corpus, expected, "the oracle and DirVfs list different files");

    let mut fuzz_mismatches = 0;
    let mut outcomes: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for line in &fuzz_lines {
        let (kind, path) = (line["kind"].as_str().unwrap(), line["path"].as_str().unwrap());
        let base: Vec<&str> = texts[path].split('\n').collect();
        let mut lines = Vec::new();
        for segment in line["segments"].as_array().unwrap() {
            match segment {
                Value::String(line) => lines.push(line.as_str()),
                range => {
                    let (start, end) = (range[0].as_u64().unwrap() as usize, range[1].as_u64().unwrap() as usize);
                    lines.extend_from_slice(&base[start..end]);
                }
            }
        }
        let (parsed, outcome) = parse_track_file(kind, &lines.join("\n"));
        let counts = outcomes.entry(kind.to_owned()).or_default();
        match outcome {
            Ok(()) => counts.0 += 1,
            Err(_) => counts.1 += 1,
        }
        if digest16(&parsed) != line["digest"] {
            fuzz_mismatches += 1;
            if fuzz_mismatches <= 5 {
                eprintln!(
                    "fuzz case {} ({kind} {path}) mismatch: rust {}",
                    line["fuzz"],
                    clip(&parsed)
                );
            }
        }
    }

    let files: usize = corpus.values().map(Vec::len).sum();
    let records: usize = parsed_counts.values().map(|counts| counts.2).sum();
    println!(
        "compared {files} track and camera files ({records} records; parsed, failed, records by parser \
         {parsed_counts:?}): {mismatches} mismatches; {} fuzz cases (parsed, failed by parser {outcomes:?}): \
         {fuzz_mismatches} mismatches",
        fuzz_lines.len(),
    );
    assert_eq!((mismatches, fuzz_mismatches), (0, 0));
    assert_eq!(
        (
            corpus["racingLine"].len(),
            corpus["gates"].len(),
            corpus["config"].len(),
            corpus["cameras"].len(),
            fuzz_lines.len()
        ),
        (RACING_LINES, GATE_FILES, TRACK_CONFIGS, CAMERA_FILES, TRACK_FUZZ_CASES)
    );
    for (kind, (ok, failed)) in &outcomes {
        assert!(
            *ok > 0 && *failed > 0,
            "the fuzz needs both parses and errors for {kind}: {ok} parsed, {failed} failed"
        );
    }
    assert_eq!(outcomes.len(), 8, "the fuzz must cover every parser");
    // Every file parses with its own parser; the three camera parsers reject each other's files.
    let failed: BTreeMap<&str, usize> = parsed_counts
        .iter()
        .map(|(kind, counts)| (kind.as_str(), counts.1))
        .filter(|(_, failed)| *failed > 0)
        .collect();
    assert_eq!(
        failed,
        BTreeMap::from([("cameras", 2), ("override", 3), ("viewports", 3)])
    );
}

/// The `DATA/ASCII/DIFFMULT/` files, each read with the three multiplier kinds.
const MULTIPLIER_FILES: usize = 3;
/// The `DATA/ASCII/GAMEPLAY/` race definitions (every file but `RULES.DAT`), each read as a race and a quick race.
const RACE_FILES: usize = 41;
/// The `DATA/ASCII/REWARD/` files.
const REWARD_FILES: usize = 2;
/// The race oracle's generated files.
const RACE_FUZZ_CASES: usize = 3300;

fn describe_race(track_id: &str, gameplay_id: &str, laps: Option<f64>, participants: &[RaceParticipant]) -> Value {
    let participants: Vec<Value> = participants
        .iter()
        .map(|p| json!([p.car_id, p.control, p.player_index, p.team.map(f64_bits)]))
        .collect();
    json!([track_id, gameplay_id, laps.map(f64_bits), participants])
}

fn describe_competition(c: &Competition) -> Value {
    let rounds: Vec<Value> = c
        .rounds
        .iter()
        .map(|round| json!([round.track_id, f64_bits(round.laps), round.gameplay_id]))
        .collect();
    json!([c.id, describe_fields(&c.fields), c.cars, rounds])
}

fn describe_reward(o: &RewardObjective) -> Value {
    let goals: Vec<Value> = o
        .goals
        .iter()
        .map(|g| {
            let values: Vec<Value> = g
                .values
                .iter()
                .map(|value| match value {
                    RewardValue::Integer(value) => json!([f64_bits(*value)]),
                    RewardValue::Identifier(value) => json!(value),
                })
                .collect();
            let groups: Vec<Value> = g
                .reward_groups
                .iter()
                .map(|group| {
                    group
                        .iter()
                        .map(|reward| json!([reward.reward_type, reward.target]))
                        .collect()
                })
                .collect();
            json!([g.goal_type, values, describe_fields(&g.fields), groups])
        })
        .collect();
    json!([o.id, goals])
}

/// Parses a race or career file with the oracle's parser `kind` and describes the result.
fn parse_race_file(kind: &str, text: &str) -> (Value, Result<(), String>) {
    fn entries<T>(db: &Database<T>, describe: fn(&T) -> Value) -> Value {
        db.iter().map(|(key, record)| json!([key, describe(record)])).collect()
    }
    let multipliers = |kind: DifficultyMultiplierKind| {
        describe_result(parse_difficulty_multipliers(text, kind), |levels| {
            levels.iter().map(|values| bits(values)).collect()
        })
    };
    match kind {
        "gameData" => describe_result(parse_game_data(text), |g| {
            let levels: Vec<Value> = g.difficulty.iter().map(describe_fields).collect();
            json!([describe_fields(&g.global), levels])
        }),
        "seconds" => multipliers(DifficultyMultiplierKind::Seconds),
        "skills" => multipliers(DifficultyMultiplierKind::Skills),
        "timeAttack" => multipliers(DifficultyMultiplierKind::TimeAttack),
        "rules" => describe_result(parse_rules_database(text), |db| {
            entries(&db, |r| json!([r.id, describe_fields(&r.fields)]))
        }),
        "race" => describe_result(parse_race_definition(text), |r| {
            describe_race(&r.track_id, &r.gameplay_id, r.laps, &r.participants)
        }),
        "quickRace" => describe_result(parse_quick_race(text), |r| {
            describe_race(&r.track_id, &r.gameplay_id, Some(r.laps), &r.participants)
        }),
        "competitions" => describe_result(parse_competitions(text), |db| entries(&db, describe_competition)),
        "world" => describe_result(parse_world_ratings(text), |w| {
            let scores: Vec<Value> = w
                .rating_scores
                .iter()
                .map(|(name, score)| json!([name, f64_bits(*score)]))
                .collect();
            let points: Vec<Value> = w
                .difficulty_points
                .iter()
                .map(|(level, points)| json!([level.name(), f64_bits(*points)]))
                .collect();
            json!([scores, points])
        }),
        "rewards" => describe_result(parse_reward_objectives(text), |db| entries(&db, describe_reward)),
        "unlocks" => describe_result(parse_collection_unlocks(text), |unlocks| {
            unlocks
                .iter()
                .map(|u| json!([f64_bits(u.collection_total), u.driver_rating, u.choice, u.challenges]))
                .collect()
        }),
        other => panic!("unknown race oracle kind {other}"),
    }
}

#[test]
fn reads_every_race_and_career_database_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_RACE_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_RACE_ORACLE pointing at engine/scripts/rust-oracle-race.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "race database corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the race database corpus test: it {reason}");
        return;
    };

    // Read as TypeScript's vfs.readText reads them.
    let vfs = DirVfs::open(&game).unwrap();
    let read_text = |path: &str| decode_database_text(&vfs.read_unpacked(path).unwrap());

    let lines = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let mut mismatches = 0;
    let mut texts: HashMap<String, String> = HashMap::new();
    let mut corpus: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // Per kind: files that parsed and files that failed.
    let mut parsed_counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut fuzz_lines = Vec::new();
    for line in lines {
        if line.get("fuzz").is_some() {
            fuzz_lines.push(line);
            continue;
        }
        let (Some(kind), Some(path)) = (line["kind"].as_str(), line["path"].as_str()) else {
            panic!("unexpected oracle line {}", clip(&line));
        };
        let text = texts.entry(path.to_owned()).or_insert_with(|| read_text(path));
        let (actual, outcome) = parse_race_file(kind, text);
        let counts = parsed_counts.entry(kind.to_owned()).or_default();
        match outcome {
            Ok(()) => counts.0 += 1,
            Err(_) => counts.1 += 1,
        }
        if actual != line["parsed"] {
            mismatches += 1;
            if mismatches <= 5 {
                eprintln!(
                    "{kind} {path} mismatch:\n  typescript: {}\n  rust:       {}",
                    clip(&line["parsed"]),
                    clip(&actual)
                );
            }
        }
        corpus.entry(kind.to_owned()).or_default().push(path.to_owned());
    }

    // The oracle covered exactly the files DirVfs finds.
    let listed = |prefix: &str| {
        let mut files = vfs.list(prefix);
        files.sort();
        files
    };
    let multiplier_files = listed("data/ascii/diffmult/");
    let rules = normalize_game_path("DATA/ASCII/GAMEPLAY/RULES.DAT");
    let race_files: Vec<String> = listed("data/ascii/gameplay/")
        .into_iter()
        .filter(|file| *file != rules)
        .collect();
    let expected: BTreeMap<String, Vec<String>> = [
        ("gameData", vec![normalize_game_path("DATA/ASCII/GAMEDATA.DAT")]),
        ("seconds", multiplier_files.clone()),
        ("skills", multiplier_files.clone()),
        ("timeAttack", multiplier_files),
        ("rules", vec![rules]),
        ("race", race_files.clone()),
        ("quickRace", race_files),
        ("competitions", vec![normalize_game_path("DATA/ASCII/COMP.DAT")]),
        ("world", vec![normalize_game_path("DATA/ASCII/WORLD.DAT")]),
        ("rewards", listed("data/ascii/reward/")),
        ("unlocks", listed("data/ascii/unlock/")),
    ]
    .into_iter()
    .map(|(kind, files)| (kind.to_owned(), files))
    .collect();
    assert_eq!(corpus, expected, "the oracle and DirVfs list different files");

    let mut fuzz_mismatches = 0;
    let mut outcomes: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for line in &fuzz_lines {
        let (kind, path) = (line["kind"].as_str().unwrap(), line["path"].as_str().unwrap());
        let base: Vec<&str> = texts[path].split('\n').collect();
        let mut lines = Vec::new();
        for segment in line["segments"].as_array().unwrap() {
            match segment {
                Value::String(line) => lines.push(line.as_str()),
                range => {
                    let (start, end) = (range[0].as_u64().unwrap() as usize, range[1].as_u64().unwrap() as usize);
                    lines.extend_from_slice(&base[start..end]);
                }
            }
        }
        let (parsed, outcome) = parse_race_file(kind, &lines.join("\n"));
        let counts = outcomes.entry(kind.to_owned()).or_default();
        match outcome {
            Ok(()) => counts.0 += 1,
            Err(_) => counts.1 += 1,
        }
        if digest16(&parsed) != line["digest"] {
            fuzz_mismatches += 1;
            if fuzz_mismatches <= 5 {
                eprintln!(
                    "fuzz case {} ({kind} {path}) mismatch: rust {}",
                    line["fuzz"],
                    clip(&parsed)
                );
            }
        }
    }

    let files: usize = corpus.values().map(Vec::len).sum();
    println!(
        "compared {files} race and career files (parsed, failed by parser {parsed_counts:?}): {mismatches} \
         mismatches; {} fuzz cases (parsed, failed by parser {outcomes:?}): {fuzz_mismatches} mismatches",
        fuzz_lines.len(),
    );
    assert_eq!((mismatches, fuzz_mismatches), (0, 0));
    assert_eq!(
        (
            corpus["seconds"].len(),
            corpus["race"].len(),
            corpus["rewards"].len(),
            fuzz_lines.len()
        ),
        (MULTIPLIER_FILES, RACE_FILES, REWARD_FILES, RACE_FUZZ_CASES)
    );
    for (kind, (ok, failed)) in &outcomes {
        assert!(
            *ok > 0 && *failed > 0,
            "the fuzz needs both parses and errors for {kind}: {ok} parsed, {failed} failed"
        );
    }
    assert_eq!(outcomes.len(), 11, "the fuzz must cover every parser");
    // Every file parses with its own parser; each multiplier kind rejects the other two files.
    let failed: BTreeMap<&str, usize> = parsed_counts
        .iter()
        .map(|(kind, counts)| (kind.as_str(), counts.1))
        .filter(|(_, failed)| *failed > 0)
        .collect();
    assert_eq!(
        failed,
        BTreeMap::from([("seconds", 2), ("skills", 2), ("timeAttack", 2)])
    );
}

/// The `SOUND/<region>/<track>/` directories, each with a `STATIC.DAT` and a `REVERB.DAT`.
const SOUND_TRACKS: usize = 46;
/// The `ANIMATED.DAT` files and `SOUND/JAPAN/JAPBR/ANIM.DAT`.
const ANIMATED_FILES: usize = 47;
/// The `BONUS/` files.
const BONUS_FILES: usize = 125;
/// The `CONES/` files.
const CONE_FILES: usize = 82;
/// `TIME/TIME.DAT` and the `TUNING/` tables.
const GROUP_VALUE_FILES: usize = 12;
/// The `VIBRATE/` files.
const VIBRATION_FILES: usize = 3;
/// The sound oracle's generated files, then its generated DRAFTING tables.
const SOUND_FUZZ_CASES: usize = 3600;
const DRAFTING_FUZZ_CASES: usize = 400;
/// `DRAFTING_TABLE_FILES` as the VFS lists them.
const DRAFTING_FILES: [&str; 2] = ["drtime.dat", "drmod.dat"];

fn describe_group_values(t: &TrackGroupValues) -> Value {
    let groups: Vec<Value> = t
        .car_groups
        .iter()
        .map(|(group, values)| json!([group, bits(values)]))
        .collect();
    json!([t.id, groups])
}

/// Parses a sound or track-extras file with the oracle's parser `kind` and describes the result.
fn parse_sound_file(kind: &str, text: &str) -> (Value, Result<(), String>) {
    fn entries<T>(db: &Database<T>, describe: fn(&T) -> Value) -> Value {
        db.iter().map(|(key, record)| json!([key, describe(record)])).collect()
    }
    match kind {
        "engineSound" => describe_result(parse_engine_sound_database(text), |db| {
            entries(&db, |r| {
                let samples: Vec<Value> = r
                    .samples
                    .iter()
                    .map(|s| {
                        json!([
                            s.sample_type,
                            f64_bits(s.start_rpm),
                            f64_bits(s.rpm_to_hz),
                            f64_bits(s.max_volume),
                            s.edit_points.as_ref().map(|points| bits(points))
                        ])
                    })
                    .collect();
                let crossfades: Vec<Value> = r
                    .crossfades
                    .iter()
                    .map(|c| json!([c.crossfade_type, bits(&c.values)]))
                    .collect();
                json!([r.id, r.bank, f64_bits(r.pitch_modifier), samples, crossfades])
            })
        }),
        "volumes" => describe_result(parse_volume_database(text), |db| {
            entries(&db, |m| {
                let levels: Vec<Value> = m.levels.iter().map(|(t, level)| json!([t, f64_bits(*level)])).collect();
                json!([m.id, levels])
            })
        }),
        "soundTracks" => describe_result(parse_sound_tracks(text), |tracks| json!(tracks)),
        "static" => describe_result(parse_static_sounds(text), |sounds| {
            sounds
                .iter()
                .map(|s| {
                    json!([
                        s.sample_id,
                        f64_bits(s.sample_index),
                        bits(&s.position),
                        bits(&s.parameters),
                        f64_bits(s.flag),
                        f64_bits(s.value),
                        s.extra.map(f64_bits)
                    ])
                })
                .collect()
        }),
        "animated" => describe_result(parse_animated_sounds(text), |sounds| {
            sounds
                .iter()
                .map(|s| json!([s.animation_type, s.sample_id, bits(&s.parameters)]))
                .collect()
        }),
        "reverb" => describe_result(parse_reverb_sounds(text), |sounds| {
            sounds.iter().map(|values| bits(values)).collect()
        }),
        "speech" => describe_result(parse_speech_database(text), |db| {
            entries(&db, |g| json!([g.id, g.samples]))
        }),
        "particles" => describe_result(parse_track_particles(text), |particles| {
            particles.iter().map(describe_fields).collect()
        }),
        "bonuses" => describe_result(parse_track_bonuses(text), |bonuses| {
            bonuses.iter().map(describe_fields).collect()
        }),
        "cones" => describe_result(parse_track_cones(text), |cones| {
            cones
                .iter()
                .map(|cone| match cone {
                    TrackCone::Cone { interpolant, position } => {
                        json!(["cone", f64_bits(*interpolant), bits(position)])
                    }
                    TrackCone::Trigger { trigger_type, position } => json!(["trigger", trigger_type, bits(position)]),
                })
                .collect()
        }),
        "groupValues" => describe_result(parse_track_group_values(text), |db| entries(&db, describe_group_values)),
        "draftingValues" => describe_result(
            parse_track_group_values_with(
                text,
                TrackGroupValuesOptions {
                    identical_duplicate_tracks: true,
                },
            ),
            |db| entries(&db, describe_group_values),
        ),
        "vibration" => describe_result(parse_vibration_patterns(text), |db| {
            entries(&db, |p| {
                let steps: Vec<Value> = p
                    .steps
                    .iter()
                    .map(|step| json!([f64_bits(step.index), bits(&step.parameters)]))
                    .collect();
                json!([p.id, steps])
            })
        }),
        other => panic!("unknown sound oracle kind {other}"),
    }
}

#[test]
fn reads_every_sound_and_track_extras_database_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_SOUND_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_SOUND_ORACLE pointing at engine/scripts/rust-oracle-sound.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "sound database corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the sound database corpus test: it {reason}");
        return;
    };

    // Read as TypeScript's vfs.readText reads them.
    let vfs = DirVfs::open(&game).unwrap();
    let read_text = |path: &str| decode_database_text(&vfs.read_unpacked(path).unwrap());

    let lines = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let mut mismatches = 0;
    let mut texts: HashMap<String, String> = HashMap::new();
    let mut corpus: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // Per kind: files that parsed and files that failed.
    let mut parsed_counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut fuzz_lines = Vec::new();
    for line in lines {
        if line.get("fuzz").is_some() {
            fuzz_lines.push(line);
            continue;
        }
        let (Some(kind), Some(path)) = (line["kind"].as_str(), line["path"].as_str()) else {
            panic!("unexpected oracle line {}", clip(&line));
        };
        let text = texts.entry(path.to_owned()).or_insert_with(|| read_text(path));
        let (actual, outcome) = parse_sound_file(kind, text);
        let counts = parsed_counts.entry(kind.to_owned()).or_default();
        match outcome {
            Ok(()) => counts.0 += 1,
            Err(_) => counts.1 += 1,
        }
        if actual != line["parsed"] {
            mismatches += 1;
            if mismatches <= 5 {
                eprintln!(
                    "{kind} {path} mismatch:\n  typescript: {}\n  rust:       {}",
                    clip(&line["parsed"]),
                    clip(&actual)
                );
            }
        }
        corpus.entry(kind.to_owned()).or_default().push(path.to_owned());
    }

    // The oracle covered exactly the files DirVfs finds.
    let listed = |prefix: &str| {
        let mut files = vfs.list(prefix);
        files.sort();
        files
    };
    let sound = listed("data/ascii/sound/");
    let named = |names: &[&str]| -> Vec<String> {
        let mut files: Vec<String> = sound
            .iter()
            .filter(|file| names.iter().any(|name| file.ends_with(&format!("/{name}"))))
            .cloned()
            .collect();
        files.sort();
        files
    };
    let drafting_files: Vec<String> = listed("data/ascii/tuning/")
        .into_iter()
        .filter(|file| DRAFTING_FILES.iter().any(|name| file.ends_with(&format!("/{name}"))))
        .collect();
    let mut group_files = listed("data/ascii/time/");
    group_files.extend(listed("data/ascii/tuning/"));
    let expected: BTreeMap<String, Vec<String>> = [
        ("engineSound", vec![normalize_game_path("DATA/ASCII/ENGSND.DAT")]),
        ("volumes", vec![normalize_game_path("DATA/ASCII/VOLUMES.DAT")]),
        (
            "soundTracks",
            vec![normalize_game_path("DATA/ASCII/SOUND/SND_TRKS.DAT")],
        ),
        ("static", named(&["static.dat"])),
        ("animated", named(&["animated.dat", "anim.dat"])),
        ("reverb", named(&["reverb.dat"])),
        ("speech", vec![normalize_game_path("DATA/ASCII/SPEECH.DAT")]),
        ("particles", vec![normalize_game_path("DATA/ASCII/TRK_PART.TPE")]),
        ("bonuses", listed("data/ascii/bonus/")),
        ("cones", listed("data/ascii/cones/")),
        ("groupValues", group_files),
        ("vibration", listed("data/ascii/vibrate/")),
        ("draftingValues", drafting_files),
    ]
    .into_iter()
    .map(|(kind, files)| (kind.to_owned(), files))
    .collect();
    assert_eq!(corpus, expected, "the oracle and DirVfs list different files");
    // Every sound file is one of the above.
    let covered: usize = ["snd_trks.dat", "static.dat", "animated.dat", "anim.dat", "reverb.dat"]
        .iter()
        .map(|name| named(&[name]).len())
        .sum();
    assert_eq!(covered, sound.len(), "a SOUND/ file no parser reads");

    let mut fuzz_mismatches = 0;
    let mut outcomes: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for line in &fuzz_lines {
        let (kind, path) = (line["kind"].as_str().unwrap(), line["path"].as_str().unwrap());
        let base: Vec<&str> = texts[path].split('\n').collect();
        let mut lines = Vec::new();
        for segment in line["segments"].as_array().unwrap() {
            match segment {
                Value::String(line) => lines.push(line.as_str()),
                range => {
                    let (start, end) = (range[0].as_u64().unwrap() as usize, range[1].as_u64().unwrap() as usize);
                    lines.extend_from_slice(&base[start..end]);
                }
            }
        }
        let (parsed, outcome) = parse_sound_file(kind, &lines.join("\n"));
        let counts = outcomes.entry(kind.to_owned()).or_default();
        match outcome {
            Ok(()) => counts.0 += 1,
            Err(_) => counts.1 += 1,
        }
        if digest16(&parsed) != line["digest"] {
            fuzz_mismatches += 1;
            if fuzz_mismatches <= 5 {
                eprintln!(
                    "fuzz case {} ({kind} {path}) mismatch: rust {}",
                    line["fuzz"],
                    clip(&parsed)
                );
            }
        }
    }

    let files: usize = corpus.values().map(Vec::len).sum();
    println!(
        "compared {files} sound and track-extras files (parsed, failed by parser {parsed_counts:?}): {mismatches} \
         mismatches; {} fuzz cases (parsed, failed by parser {outcomes:?}): {fuzz_mismatches} mismatches",
        fuzz_lines.len(),
    );
    assert_eq!((mismatches, fuzz_mismatches), (0, 0));
    assert_eq!(
        (
            corpus["static"].len(),
            corpus["animated"].len(),
            corpus["reverb"].len(),
            corpus["bonuses"].len(),
            corpus["cones"].len(),
            corpus["groupValues"].len(),
            corpus["vibration"].len(),
            fuzz_lines.len()
        ),
        (
            SOUND_TRACKS,
            ANIMATED_FILES,
            SOUND_TRACKS,
            BONUS_FILES,
            CONE_FILES,
            GROUP_VALUE_FILES,
            VIBRATION_FILES,
            SOUND_FUZZ_CASES + DRAFTING_FUZZ_CASES
        )
    );
    assert_eq!(corpus["draftingValues"].len(), DRAFTING_FILES.len());
    for (kind, (ok, failed)) in &outcomes {
        assert!(
            *ok > 0 && *failed > 0,
            "the fuzz needs both parses and errors for {kind}: {ok} parsed, {failed} failed"
        );
    }
    assert_eq!(outcomes.len(), 13, "the fuzz must cover every parser");
    // Every file parses but `TUNING/DRTIME.DAT` read strictly, which repeats its `ENGAR` track; DRAFTING's own parse
    // (draftingValues) accepts it.
    let failed: BTreeMap<&str, usize> = parsed_counts
        .iter()
        .map(|(kind, counts)| (kind.as_str(), counts.1))
        .filter(|(_, failed)| *failed > 0)
        .collect();
    assert_eq!(failed, BTreeMap::from([("groupValues", 1)]));
}
