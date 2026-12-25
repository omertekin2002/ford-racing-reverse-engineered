//! Packs of game files for the browser and the downloads (`fr3-play packs`).
//!
//! A pack is `FR3PAK2\0` and one Zstandard frame. In it: the number of files (`u32`, little endian), for each the length of its path (`u16`), the
//! path and the length of its bytes (`u32`), then the bytes of all files in this order. The files are unpacked: the game's own zlib streams are
//! undone before Zstandard sees them. The samples of a sound bank are stored as differences with their bytes apart
//! ([`fr3_formats::spc::filter_spc_pcm`]), which makes them smaller, and come out exactly as they were.
//!
//! [`pack_of`] says which pack a file is in, so nobody needs a list of all files; the base pack has a list of the packs ([`INDEX`]).

use std::collections::BTreeMap;

use fr3_formats::spc::unfilter_spc_pcm;

const MAGIC: &[u8; 8] = b"FR3PAK2\0";
/// The base pack, which is read at the start.
pub const BASE: &str = "base.pak";
/// The names of the other packs, one a line, as a file of the base pack.
pub const INDEX: &str = "PACKS.TXT";
/// What the game's directory holds beside the data: programs, their settings and the save file.
const NOT_DATA: [&str; 6] = ["config", "icons", "readme", "scripts", "savedata", "pshaders"];

fn is_bank(path: &str) -> bool {
    path.ends_with(".spc")
}

/// The pack of a file, by its path in any case; `None` for the base pack.
pub fn pack_of(path: &str) -> Option<String> {
    let path = path.to_lowercase();
    let parts: Vec<&str> = path.split('/').collect();
    let name = match *parts.as_slice() {
        ["3ddata", "tracks", "configs", ..] => return None,
        ["3ddata", "tracks", track, _] | ["snd", "track", _, track, ..] => format!("track-{track}"),
        ["3ddata", "cars", car, _] => format!("car-{car}"),
        ["3ddata", "ui", model, _] => format!("ui-{model}"),
        ["graphics", "game", group, _, ..] => format!("graphics-{group}"),
        ["snd", "music", _, file] => format!("music-{}", file.strip_suffix(".wma")?),
        ["snd", "speech", language, _] => format!("speech-{language}"),
        ["snd", "ui.spc" | "misc.spc" | "tyres.spc" | "gen_eng.spc"] => return None,
        ["snd", file] => format!("engine-{}", file.strip_suffix(".spc")?),
        ["anims", folder, _] => format!("anims-{folder}"),
        _ => return None,
    };
    Some(format!("{name}.pak"))
}

/// Whether the game reads a file of its directory while it runs.
pub fn is_data(path: &str) -> bool {
    let first = path.split('/').next().unwrap_or_default().to_lowercase();
    path.contains('/') && !NOT_DATA.contains(&first.as_str())
}

/// An open pack.
#[derive(Debug, Default)]
pub struct Pack {
    files: BTreeMap<String, Vec<u8>>,
}

impl Pack {
    /// Reads a pack.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let frame = bytes.strip_prefix(MAGIC.as_slice()).ok_or("not a pack of this build")?;
        let mut all = Vec::new();
        let mut decoder = ruzstd::decoding::StreamingDecoder::new(frame).map_err(|e| e.to_string())?;
        std::io::Read::read_to_end(&mut decoder, &mut all).map_err(|e| e.to_string())?;
        let mut rest = all.as_slice();
        let mut take = |n: usize| rest.split_off(..n).ok_or("the pack is cut off");
        let number = |b: &[u8]| b.iter().rev().fold(0, |n, &b| n << 8 | usize::from(b));
        let count = number(take(4)?);
        let mut entries = Vec::new();
        for _ in 0..count {
            let length = number(take(2)?);
            let path = String::from_utf8_lossy(take(length)?).into_owned();
            entries.push((path, number(take(4)?)));
        }
        let mut pack = Self::default();
        for (path, size) in entries {
            let mut bytes = take(size)?.to_vec();
            // a bank that cannot be read was stored as it is
            if is_bank(&path)
                && let Ok(bank) = unfilter_spc_pcm(&bytes)
            {
                bytes = bank;
            }
            pack.files.insert(path, bytes);
        }
        Ok(pack)
    }

    /// Adds a file.
    pub fn insert(&mut self, path: &str, bytes: Vec<u8>) {
        self.files.insert(path.to_lowercase(), bytes);
    }

    /// A file by its path in any case.
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(&path.to_lowercase()).map(Vec::as_slice)
    }

    /// The bytes of the pack, `level` 1..=22.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn write(&self, level: i32) -> Result<Vec<u8>, String> {
        let stored: Vec<_> = (self.files.iter())
            .map(|(path, bytes)| {
                let filtered = is_bank(path).then(|| fr3_formats::spc::filter_spc_pcm(bytes).ok());
                (path, filtered.flatten().unwrap_or_else(|| bytes.clone()))
            })
            .collect();
        let mut all = (stored.len() as u32).to_le_bytes().to_vec();
        for (path, bytes) in &stored {
            all.extend((path.len() as u16).to_le_bytes());
            all.extend(path.as_bytes());
            all.extend((bytes.len() as u32).to_le_bytes());
        }
        stored.iter().for_each(|(_, bytes)| all.extend(bytes));
        let mut out = MAGIC.to_vec();
        out.extend(zstd::encode_all(all.as_slice(), level).map_err(|e| e.to_string())?);
        Ok(out)
    }
}

/// Writes the packs of a game directory. `only` names tracks and cars (their folders) to be packed, for a small set; without it all are.
/// Returns the number of packs and their bytes.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_all(
    game: &dyn fr3_vfs::Vfs,
    out: &std::path::Path,
    level: i32,
    only: &dyn Fn(&str) -> bool,
) -> Result<(usize, u64), String> {
    let mut packs: BTreeMap<Option<String>, Vec<String>> = BTreeMap::new();
    for path in game.list("").into_iter().filter(|p| is_data(p)) {
        let name = pack_of(&path);
        if name.as_deref().is_none_or(only) {
            packs.entry(name).or_default().push(path);
        }
    }
    let index: Vec<_> = packs.keys().flatten().cloned().collect();
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut written = 0;
    for (name, paths) in &packs {
        let mut pack = Pack::default();
        for path in paths {
            pack.insert(path, game.read_unpacked(path).map_err(|e| format!("{path}: {e}"))?);
        }
        if name.is_none() {
            pack.insert(INDEX, index.join("\n").into_bytes());
        }
        let name = name.as_deref().unwrap_or(BASE);
        // music and films are compressed already
        let level = if name.starts_with("music") || name.starts_with("anims") {
            1
        } else {
            level
        };
        let bytes = pack.write(level)?;
        written += bytes.len() as u64;
        std::fs::write(out.join(name), bytes).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok((packs.len(), written))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_gives_back_what_went_in() {
        let mut pack = Pack::default();
        pack.insert("DATA/ASCII/TRACKS.DAT", b"tracks".to_vec());
        pack.insert("snd/broken.spc", vec![1, 2, 3]);
        let bytes = pack.write(3).unwrap();
        let back = Pack::read(&bytes).unwrap();
        assert_eq!(back.get("data/ascii/tracks.dat").unwrap(), b"tracks");
        assert_eq!(back.get("SND/BROKEN.SPC").unwrap(), [1, 2, 3]);
        assert!(back.get("other").is_none());
        assert!(Pack::read(&bytes[..bytes.len() - 3]).is_err());
        assert!(Pack::read(b"nope").is_err());
    }

    #[test]
    fn every_file_has_its_pack() {
        let of = |path: &str| pack_of(path).unwrap_or_else(|| "base".to_owned());
        assert_eq!(of("3DDATA/TRACKS/JAPBF/TEXTURES.DXT"), "track-japbf.pak");
        assert_eq!(of("3DDATA/TRACKS/CONFIGS/JAPBF.CFG"), "base");
        assert_eq!(of("SND/TRACK/JAPAN/JAPBF/STATIC/STATIC.SPC"), "track-japbf.pak");
        assert_eq!(of("3DDATA/CARS/COBRA/3DOBJS.XBX"), "car-cobra.pak");
        assert_eq!(of("SND/MUSIC/FRONTEND/A.WMA"), "music-a.pak");
        assert_eq!(of("SND/MUSIC/FRONTEND/FRONTEND.MPC"), "base");
        assert_eq!(of("SND/UI.SPC"), "base");
        assert_eq!(of("SND/ENGINE1.SPC"), "engine-engine1.pak");
        assert_eq!(of("UI/CAR.UI"), "base");
    }
}
