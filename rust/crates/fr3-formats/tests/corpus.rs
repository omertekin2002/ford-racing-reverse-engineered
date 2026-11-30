//! Parses and decodes every `*.DXT` archive in the repo's `game/` and compares the result with the TypeScript
//! engine's, as written by `engine/scripts/rust-oracle-dxt.ts` to the file named by `FR3_TS_DXT_ORACLE`. Skipped
//! without `game/` or the oracle, except under CI, where either one missing is a failure.

use std::collections::BTreeMap;
use std::path::Path;

use fr3_formats::dxt::{TextureArchive, TextureRecord, decode_texture_mip, parse_textures_dxt};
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
