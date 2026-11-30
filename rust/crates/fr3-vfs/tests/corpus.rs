//! Unpacks every file in the repo's `game/` and compares the result with the TypeScript engine's, as written by
//! `engine/scripts/rust-oracle.ts` to the file named by `FR3_TS_ORACLE`. Skipped without `game/` or the oracle,
//! except under CI, where either one missing is a failure.

use std::collections::BTreeMap;
use std::path::Path;

use fr3_vfs::{DirVfs, Vfs, has_fr3_wrapper, unpack_fr3_resource};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const TRAILING_JUNK_CARS: [&str; 5] = ["75ranch", "cnmust", "fiestast", "v6must", "v6mus2"];

#[test]
fn unpacks_every_game_file_like_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_ORACLE pointing at engine/scripts/rust-oracle.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "corpus test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the corpus test: it {reason}");
        return;
    };

    let vfs = DirVfs::open(&game).unwrap();
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(root.join("analysis/game-file-manifest.json")).unwrap()).unwrap();
    let manifest = manifest.as_array().unwrap();
    for entry in manifest {
        let path = entry["path"].as_str().unwrap();
        assert!(vfs.exists(path), "manifest path {path} does not resolve");
    }

    let expected: BTreeMap<String, Value> = std::fs::read_to_string(oracle)
        .unwrap()
        .lines()
        .map(|line| {
            let line: Value = serde_json::from_str(line).unwrap();
            (line["path"].as_str().unwrap().to_owned(), line)
        })
        .collect();
    let paths = vfs.list("");
    assert_eq!(
        paths,
        expected.keys().cloned().collect::<Vec<_>>(),
        "DirVfs and NodeVfs index different files"
    );

    let mut mismatches = 0;
    for path in &paths {
        let raw = vfs.read(path).unwrap();
        let actual = match unpack_fr3_resource(&raw) {
            Ok(bytes) => json!({
                "path": path,
                "wrapped": has_fr3_wrapper(&raw),
                "len": bytes.len(),
                "sha256": format!("{:x}", Sha256::digest(&bytes)),
            }),
            Err(error) => json!({ "path": path, "error": error.to_string() }),
        };
        let wanted = &expected[path];
        // Error messages come from different decoders, so only whether there was an error is compared.
        let same = match (wanted.get("error"), actual.get("error")) {
            (Some(_), Some(_)) => true,
            (None, None) => *wanted == actual,
            _ => false,
        };
        if !same {
            mismatches += 1;
            eprintln!("mismatch for {path}:\n  typescript: {wanted}\n  rust:       {actual}");
        }
    }
    println!("compared {} files, {mismatches} mismatches", paths.len());
    assert_eq!(mismatches, 0);
    assert_eq!(paths.len(), manifest.len());

    // The trailing-junk car models unpack, and a flipped Adler-32 byte in each is still rejected.
    for car in TRAILING_JUNK_CARS {
        for name in ["3dobjs.xbx", "3dobjsp.xbx"] {
            let raw = vfs.read(&format!("3ddata/cars/{car}/{name}")).unwrap();
            let unpacked = unpack_fr3_resource(&raw).unwrap();
            let trailer = adler32(&unpacked).to_be_bytes();
            let at = raw.windows(4).rposition(|window| window == trailer).unwrap();
            assert!(at + 4 < raw.len(), "{car}/{name} has no trailing junk");
            let mut corrupt = raw.clone();
            corrupt[at + 3] ^= 0xff;
            assert!(
                unpack_fr3_resource(&corrupt).is_err(),
                "{car}/{name} with a bad Adler-32 was accepted"
            );
        }
    }
}

fn adler32(bytes: &[u8]) -> u32 {
    let (a, b) = bytes.iter().fold((1u32, 0u32), |(a, b), &byte| {
        let a = (a + u32::from(byte)) % 65521;
        (a, (b + a) % 65521)
    });
    (b << 16) | a
}
