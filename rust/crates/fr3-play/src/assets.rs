//! Game files for a race: read from the game directory natively, or from a pack of just the files one race needs
//! in the browser.
//!
//! A pack is `FR3PAK1\0`, a little-endian `u32` file count, then per file a `u16` path length, the UTF-8 path and a
//! `u32` byte length, then every file's bytes in the same order. Files are stored as they are on disk (FR3's own
//! zlib wrapper included), so the browser unpacks them exactly as the native build does.
//! [`RecordingVfs`] lists what a race reads, so `fr3-play pack` writes a pack that holds exactly that.
//!
//! A compressed pack (`FR3PAKS\0`, what `fr3-play pack` writes; the older `FR3PAKZ\0` still reads) is that magic followed by one Zstandard frame holding
//! a pack whose files are stored already unpacked, as [`Vfs::read_unpacked`] returns them. FR3's own zlib streams
//! are undone before Zstandard sees the bytes, so it compresses the textures, meshes and text databases together:
//! ENGAF's race is 5.3 MB as a plain pack and about 3.2 MB compressed. The decoder is `ruzstd`, pure Rust, so the
//! browser needs nothing from the page or the server to read it. In an `FR3PAKS` pack each SPC sound bank's 16-bit
//! PCM is stored delta coded with its bytes split into planes (`fr3_formats::spc::filter_spc_pcm`), which Zstandard
//! compresses about 15% better, and the reader restores the exact bytes.

use std::cell::RefCell;
use std::collections::BTreeMap;

use fr3_vfs::{Error, Vfs, normalize_game_path};

const MAGIC: &[u8; 8] = b"FR3PAK1\0";
const MAGIC_ZSTD: &[u8; 8] = b"FR3PAKZ\0";
/// A compressed pack whose SPC sound banks went through `filter_spc_pcm` before compression (what `fr3-play pack`
/// writes now); `FR3PAKZ` packs still read.
const MAGIC_ZSTD_PCM: &[u8; 8] = b"FR3PAKS\0";

/// Whether a pack path is an SPC sound bank, whose 16-bit PCM a compressed pack stores filtered.
fn is_sound_bank(path: &str) -> bool {
    path.to_lowercase().ends_with(".spc")
}

/// Files held in memory, looked up case-insensitively like the other file systems.
#[derive(Default)]
pub struct MemVfs {
    files: BTreeMap<String, Vec<u8>>,
    /// Whether the files are stored unpacked (read from a compressed pack), so `read` returns what
    /// `read_unpacked` would.
    unpacked: bool,
}

impl MemVfs {
    pub fn insert(&mut self, path: &str, bytes: Vec<u8>) {
        self.files.insert(normalize_game_path(path), bytes);
    }

    /// Takes the file at `path` out.
    /// Adds every file of `other` (a pack read the same way), replacing any of the same path.
    pub fn extend(&mut self, other: MemVfs) {
        self.files.extend(other.files);
    }

    pub fn remove(&mut self, path: &str) -> Option<Vec<u8>> {
        self.files.remove(&normalize_game_path(path))
    }

    /// Reads a pack, plain or compressed.
    pub fn from_pack(pack: &[u8]) -> Result<MemVfs, String> {
        let filtered = pack.starts_with(MAGIC_ZSTD_PCM);
        if let Some(frame) = pack
            .strip_prefix(MAGIC_ZSTD.as_slice())
            .or_else(|| pack.strip_prefix(MAGIC_ZSTD_PCM.as_slice()))
        {
            let mut inner = Vec::new();
            let mut decoder =
                ruzstd::decoding::StreamingDecoder::new(frame).map_err(|e| format!("compressed pack: {e}"))?;
            std::io::Read::read_to_end(&mut decoder, &mut inner).map_err(|e| format!("compressed pack: {e}"))?;
            let mut vfs = MemVfs::from_plain_pack(&inner)?;
            vfs.unpacked = true;
            if filtered {
                for (path, bytes) in vfs.files.iter_mut() {
                    // A bank that does not parse was stored as it is (the filter reads the same headers).
                    if is_sound_bank(path)
                        && let Ok(original) = fr3_formats::spc::unfilter_spc_pcm(bytes)
                    {
                        *bytes = original;
                    }
                }
            }
            return Ok(vfs);
        }
        MemVfs::from_plain_pack(pack)
    }

    fn from_plain_pack(pack: &[u8]) -> Result<MemVfs, String> {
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

    /// Writes every file unpacked, as a compressed pack at Zstandard `level` (1 to 22).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn to_compressed_pack(&self, level: i32) -> Result<Vec<u8>, String> {
        let mut unpacked = MemVfs::default();
        for path in self.files.keys() {
            let mut bytes = self.read_unpacked(path).map_err(|e| format!("{path}: {e}"))?;
            if is_sound_bank(path)
                && let Ok(filtered) = fr3_formats::spc::filter_spc_pcm(&bytes)
            {
                bytes = filtered;
            }
            unpacked.insert(path, bytes);
        }
        let plain = unpacked.to_pack();
        let mut out = MAGIC_ZSTD_PCM.to_vec();
        let mut encoder = zstd::Encoder::new(&mut out, level).map_err(|e| e.to_string())?;
        encoder.include_checksum(true).map_err(|e| e.to_string())?;
        encoder
            .set_pledged_src_size(Some(plain.len() as u64))
            .map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut encoder, &plain).map_err(|e| e.to_string())?;
        encoder.finish().map_err(|e| e.to_string())?;
        Ok(out)
    }

    /// Adds every file of `other` (a later pack: a track's or a car's), replacing files with the same path. Both
    /// end up stored unpacked when either was.
    pub fn merge(&mut self, other: MemVfs) {
        if other.unpacked && !self.unpacked {
            let paths: Vec<String> = self.files.keys().cloned().collect();
            for path in paths {
                if let Ok(bytes) = self.read_unpacked(&path) {
                    self.files.insert(path, bytes);
                }
            }
            self.unpacked = true;
        }
        for path in other.files.keys() {
            if let Ok(bytes) = if self.unpacked {
                other.read_unpacked(path)
            } else {
                other.read(path)
            } {
                self.files.insert(path.clone(), bytes);
            }
        }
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

    fn read_unpacked(&self, path: &str) -> Result<Vec<u8>, Error> {
        let bytes = self.read(path)?;
        if self.unpacked || !fr3_vfs::has_fr3_wrapper(&bytes) {
            return Ok(bytes);
        }
        fr3_vfs::unpack_fr3_resource(&bytes).map(std::borrow::Cow::into_owned)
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

    #[test]
    fn merged_packs_hold_both_packs_files() {
        let mut base = MemVfs::default();
        base.insert("a.dat", b"a".to_vec());
        base.insert("b.dat", b"old".to_vec());
        let mut more = MemVfs::default();
        more.insert("B.DAT", b"new".to_vec());
        more.insert("c.dat", b"c".to_vec());
        base.merge(MemVfs::from_pack(&more.to_pack()).unwrap());
        assert_eq!(base.len(), 3);
        assert_eq!(base.read("b.dat").unwrap(), b"new");
        assert_eq!(base.read_unpacked("c.dat").unwrap(), b"c");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn compressed_packs_hold_the_unpacked_files() {
        // A wrapped resource: a u32 size, then a zlib stream of b"hello hello hello".
        let body = b"hello hello hello";
        let mut wrapped = (body.len() as u32).to_le_bytes().to_vec();
        wrapped.extend(miniz_oxide::deflate::compress_to_vec_zlib(body, 9));
        let mut vfs = MemVfs::default();
        vfs.insert("3ddata/x/3dobjs.xbx", wrapped.clone());
        vfs.insert("data/ascii/tracks.dat", b"tracks".to_vec());
        assert_eq!(vfs.read_unpacked("3ddata/x/3dobjs.xbx").unwrap(), body);
        let pack = vfs.to_compressed_pack(19).unwrap();
        assert!(pack.starts_with(MAGIC_ZSTD_PCM));
        let back = MemVfs::from_pack(&pack).unwrap();
        assert_eq!(back.read_unpacked("3DDATA/X/3DOBJS.XBX").unwrap(), body);
        assert_eq!(back.read_unpacked("data/ascii/tracks.dat").unwrap(), b"tracks");
        assert!(MemVfs::from_pack(&pack[..pack.len() - 3]).is_err());
    }
}
