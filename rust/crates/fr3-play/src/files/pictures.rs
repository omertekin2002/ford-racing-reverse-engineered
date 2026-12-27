//! The collections of pictures in pieces. `GRAPHICS/GAME/BKGNDS/GRAPHICS.PCG` has 300 MB when it is unpacked, and a page shows one picture of it.
//!
//! `X/GRAPHICS.PCG/3` is a collection with nothing but entry 3 of `X/GRAPHICS.PCG`, and `X/GRAPHICS.PCG/` is the collection without its pixels.

use std::collections::BTreeMap;

use fr3_formats::pcg::Head;
use fr3_vfs::Unpacker;

/// Splits a path to a piece: the collection, and the number of the entry or `None` for the collection without pixels.
pub fn piece(path: &str) -> Option<(&str, Option<usize>)> {
    let (file, entry) = path.rsplit_once('/')?;
    let ending = file.len().checked_sub(4)?;
    if !file.is_char_boundary(ending) || !file[ending..].eq_ignore_ascii_case(".pcg") {
        return None;
    }
    match entry {
        "" => Some((file, None)),
        _ => Some((file, Some(entry.parse().ok()?))),
    }
}

/// A collection that stays packed. The places where its entries begin are known, so that one can be unpacked alone.
pub struct Collection {
    packed: Vec<u8>,
    head: Head,
    headers: Vec<u8>,
    /// For each entry its reader and its length.
    entries: Vec<(Unpacker, usize)>,
}

impl Collection {
    /// Reads through a collection once. `None` when it is not wrapped or broken.
    pub fn new(packed: Vec<u8>) -> Option<Self> {
        let size = u32::from_le_bytes(*packed.first_chunk()?) as usize;
        let mut reader = Unpacker::new(&packed)?;
        let mut head = reader.read(&packed, 16).ok()?;
        let rest = Head::len_of(&head).filter(|&len| len <= size)?;
        head.extend(reader.read(&packed, rest - head.len()).ok()?);
        let head = Head::new(head)?;
        let starts: Vec<usize> = head.offsets().collect();
        let mut spans: BTreeMap<usize, usize> = starts.iter().map(|&s| (s, size)).collect();
        let ends: Vec<usize> = spans.keys().skip(1).copied().collect();
        spans.values_mut().zip(ends).for_each(|(span, end)| *span = end);
        let mut read = BTreeMap::new();
        let mut at = rest;
        for (start, end) in spans {
            if start > at {
                reader.read(&packed, start - at).ok()?;
            }
            let place = reader.clone();
            let bytes = reader.read(&packed, end.checked_sub(start)?).ok()?;
            if bytes.len() != end - start {
                return None;
            }
            read.insert(
                start,
                (place, end - start, bytes[..bytes.len().min(Head::ENTRY)].to_vec()),
            );
            at = end;
        }
        let entries: Vec<_> = starts.iter().map(|s| &read[s]).collect();
        Some(Self {
            headers: head.with_headers(entries.iter().map(|e| e.2.as_slice())),
            entries: entries.iter().map(|e| (e.0.clone(), e.1)).collect(),
            head,
            packed,
        })
    }

    /// See the module. `None` is the collection without pixels.
    pub fn get(&self, entry: Option<usize>) -> Option<Vec<u8>> {
        let Some(index) = entry else {
            return Some(self.headers.clone());
        };
        let (place, size) = self.entries.get(index)?;
        let span = place.clone().read(&self.packed, *size).ok()?;
        self.head.with_one(index, &span)
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// It has no entry.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use fr3_formats::pcg::{find_name, find_pcg_entry, parse_pcg};
    use fr3_vfs::Vfs;

    #[test]
    fn paths_of_pieces() {
        assert_eq!(piece("A/B.PCG/12"), Some(("A/B.PCG", Some(12))));
        assert_eq!(piece("A/b.pcg/"), Some(("A/b.pcg", None)));
        assert_eq!(piece("A/B.PCG"), None);
        assert_eq!(piece("A/B.PCG/x"), None);
        assert_eq!(piece("DATA/ASCII/"), None);
    }

    /// Every entry of every collection of the game, but for the largest file: that one has the same layout, and takes long.
    #[test]
    fn pieces_have_what_the_collection_has() {
        let game = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
        if !game.is_dir() {
            assert!(std::env::var_os("CI").is_none(), "this test needs game/ in CI");
            return;
        }
        let game = fr3_vfs::DirVfs::open(&game).unwrap();
        let paths = game.list("graphics/").into_iter().filter(|p| p.ends_with(".pcg"));
        let mut entries = 0;
        for path in paths.filter(|p| p != "graphics/game/bkgnds/graphics.pcg") {
            let packed = game.read(&path).unwrap();
            let whole = game.read_unpacked(&path).unwrap();
            let whole = parse_pcg(&whole).unwrap();
            let Some(collection) = Collection::new(packed) else {
                panic!("{path}");
            };
            assert_eq!(collection.len(), whole.entries.len());
            let head = Head::new(collection.get(None).unwrap()).unwrap();
            for (i, entry) in whole.entries.iter().enumerate() {
                let one = collection.get(Some(i)).unwrap();
                let one = parse_pcg(&one).unwrap();
                let mut same = one.entries[0].clone();
                same.offset = entry.offset;
                assert_eq!(same, *entry, "{path} {i}");
                let names = head.names();
                let found = find_name(names.iter().map(|n| &**n), &entry.name).unwrap();
                assert_eq!(find_pcg_entry(&whole, &entry.name), whole.entries.get(found));
                entries += 1;
            }
            assert!(collection.get(Some(collection.len())).is_none());
        }
        assert!(entries > 300, "{entries}");
    }
}
