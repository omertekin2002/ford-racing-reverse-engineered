//! Game files for a race: read from the game directory natively, or from a pack of just the files one race needs
//! in the browser.
//!
//! A pack is `FR3PAK1\0`, a little-endian `u32` file count, then per file a `u16` path length, the UTF-8 path and a
//! `u32` byte length, then every file's bytes in the same order. Files are stored as they are on disk (FR3's own
//! zlib wrapper included), so the browser unpacks them exactly as the native build does.
//! [`RecordingVfs`] lists what a race reads, so `fr3-play pack` writes a pack that holds exactly that.

use std::cell::RefCell;
use std::collections::BTreeMap;

use fr3_vfs::{Error, Vfs, normalize_game_path};

const MAGIC: &[u8; 8] = b"FR3PAK1\0";

/// Files held in memory, looked up case-insensitively like the other file systems.
#[derive(Default)]
pub struct MemVfs {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemVfs {
    pub fn insert(&mut self, path: &str, bytes: Vec<u8>) {
        self.files.insert(normalize_game_path(path), bytes);
    }

    /// Reads a pack.
    pub fn from_pack(pack: &[u8]) -> Result<MemVfs, String> {
        let bad = || "not an FR3 pack, or a truncated one".to_owned();
        let rest = pack.strip_prefix(MAGIC.as_slice()).ok_or_else(bad)?;
        let mut at = 0usize;
        let mut take = |n: usize| -> Result<&[u8], String> {
            let slice = rest.get(at..at + n).ok_or_else(bad)?;
            at += n;
            Ok(slice)
        };
        let count = u32::from_le_bytes(take(4)?.try_into().expect("4 bytes")) as usize;
        let mut entries = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            let length = usize::from(u16::from_le_bytes(take(2)?.try_into().expect("2 bytes")));
            let path = std::str::from_utf8(take(length)?).map_err(|_| bad())?.to_owned();
            let size = u32::from_le_bytes(take(4)?.try_into().expect("4 bytes")) as usize;
            entries.push((path, size));
        }
        let mut vfs = MemVfs::default();
        for (path, size) in entries {
            vfs.insert(&path, take(size)?.to_vec());
        }
        Ok(vfs)
    }

    /// Writes every file as a pack.
    pub fn to_pack(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&(self.files.len() as u32).to_le_bytes());
        for (path, bytes) in &self.files {
            out.extend_from_slice(&(path.len() as u16).to_le_bytes());
            out.extend_from_slice(path.as_bytes());
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        }
        for bytes in self.files.values() {
            out.extend_from_slice(bytes);
        }
        out
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

impl Vfs for MemVfs {
    fn exists(&self, path: &str) -> bool {
        self.files.contains_key(&normalize_game_path(path))
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        self.files
            .get(&normalize_game_path(path))
            .cloned()
            .ok_or_else(|| Error::NotFound(path.to_owned()))
    }

    fn list(&self, prefix: &str) -> Vec<String> {
        let prefix = normalize_game_path(prefix);
        self.files
            .keys()
            .filter(|path| path.starts_with(&prefix))
            .cloned()
            .collect()
    }
}

/// Another file system, with every file read through it copied into a [`MemVfs`].
pub struct RecordingVfs<'v> {
    inner: &'v dyn Vfs,
    pub read: RefCell<MemVfs>,
}

impl<'v> RecordingVfs<'v> {
    pub fn new(inner: &'v dyn Vfs) -> Self {
        RecordingVfs {
            inner,
            read: RefCell::new(MemVfs::default()),
        }
    }
}

impl Vfs for RecordingVfs<'_> {
    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        let bytes = self.inner.read(path)?;
        self.read.borrow_mut().insert(path, bytes.clone());
        Ok(bytes)
    }

    fn list(&self, prefix: &str) -> Vec<String> {
        self.inner.list(prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_round_trip_and_look_up_case_insensitively() {
        let mut vfs = MemVfs::default();
        vfs.insert("DATA/ASCII/TRACKS.DAT", b"tracks".to_vec());
        vfs.insert("3ddata/tracks/iceaf/3dobjs.xbx", vec![1, 2, 3]);
        let pack = vfs.to_pack();
        let back = MemVfs::from_pack(&pack).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back.read("data/ascii/tracks.dat").unwrap(), b"tracks");
        assert_eq!(back.read("3DDATA/TRACKS/ICEAF/3DOBJS.XBX").unwrap(), vec![1, 2, 3]);
        assert!(MemVfs::from_pack(&pack[..pack.len() - 1]).is_err());
        assert!(MemVfs::from_pack(b"nope").is_err());
    }
}
