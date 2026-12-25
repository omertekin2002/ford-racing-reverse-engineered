//! The shipped game files.
#![allow(dead_code)]

use fr3_career::content::Content;
use std::path::PathBuf;

pub fn data(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Reads a file of `game/`. The names on disk have the same letters, mostly in upper case.
pub fn game(path: &str) -> Option<Vec<u8>> {
    let mut at = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    for part in path.split('/') {
        let direct = at.join(part);
        at = if direct.exists() {
            direct
        } else {
            let mut names = std::fs::read_dir(&at).ok()?.filter_map(|e| Some(e.ok()?.file_name()));
            at.join(names.find(|n| n.to_string_lossy().eq_ignore_ascii_case(part))?)
        };
    }
    std::fs::read(at).ok()
}

pub fn content() -> Content {
    Content::load(&game, 0).expect("the shipped databases")
}
