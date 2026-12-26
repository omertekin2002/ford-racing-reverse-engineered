//! The files of the game: from its directory, from packs beside the program, or from packs on a web server.
//!
//! All parts of the port ask for a file by its path and get its unpacked bytes at once, as the original does with its blocking reads. In the
//! browser a pack that is not there yet is therefore fetched while the page stands still; [`GameFiles::prepare`] fetches the packs of a race
//! beforehand, behind the loading picture, so that this stays the exception.

pub mod packs;
pub mod pictures;

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use fr3_vfs::Vfs;
use packs::{INDEX, Pack, pack_of};
use pictures::Collection;

/// Gives any file, unpacked, by its upper-case path with `/`. [`pictures`] tells how a collection of pictures is read in pieces.
pub type Files = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Reads a whole pack by its name.
pub type ReadPack = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Packs that stay in memory beside the base pack. The six cars of a race, its track and its sounds are fewer.
const KEPT: usize = 24;

/// A set of packs: `base.pak` always in memory, the others when a file in them is wanted.
pub struct PackSet {
    base: Pack,
    names: BTreeSet<String>,
    read: ReadPack,
    /// The one used last is at the end.
    loaded: Mutex<Vec<(String, Arc<Pack>)>>,
}

impl PackSet {
    /// Opens the set whose base pack has these bytes.
    pub fn new(base: &[u8], read: ReadPack) -> Result<Self, String> {
        let base = Pack::read(base)?;
        let index = base.get(INDEX).unwrap_or_default();
        Ok(Self {
            names: String::from_utf8_lossy(&index).lines().map(str::to_owned).collect(),
            base,
            read,
            loaded: Mutex::default(),
        })
    }

    fn get(&self, path: &str) -> Option<Vec<u8>> {
        if let Some(bytes) = self.base.get(path) {
            return Some(bytes);
        }
        let name = pack_of(path).filter(|name| self.names.contains(name))?;
        let pack = self.pack(&name)?;
        pack.get(path)
    }

    fn pack(&self, name: &str) -> Option<Arc<Pack>> {
        let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(i) = loaded.iter().position(|(n, _)| n == name) {
            let entry = loaded.remove(i);
            let pack = entry.1.clone();
            loaded.push(entry);
            return Some(pack);
        }
        let bytes = (self.read)(name)?;
        Self::keep(&mut loaded, name, &bytes)
    }

    fn keep(loaded: &mut Vec<(String, Arc<Pack>)>, name: &str, bytes: &[u8]) -> Option<Arc<Pack>> {
        let pack = match Pack::read(bytes) {
            Ok(pack) => Arc::new(pack),
            Err(error) => {
                log::error!("{name}: {error}");
                return None;
            }
        };
        if loaded.len() >= KEPT {
            loaded.remove(0);
        }
        loaded.push((name.to_owned(), pack.clone()));
        Some(pack)
    }

    /// The packs that hold these paths and are not in memory.
    fn missing(&self, paths: &[String]) -> Vec<String> {
        let loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted: BTreeSet<_> = paths.iter().filter_map(|p| pack_of(p)).collect();
        let there = |name: &String| loaded.iter().any(|(n, _)| n == name);
        wanted
            .into_iter()
            .filter(|n| self.names.contains(n) && !there(n))
            .collect()
    }
}

/// Where the files come from.
#[derive(Clone)]
pub struct GameFiles {
    /// For all parts of the port.
    pub get: Files,
    packs: Option<Arc<PackSet>>,
}

impl GameFiles {
    /// Any other file system, such as the directory of the game.
    pub fn from_vfs(vfs: impl Vfs + Send + Sync + 'static) -> Self {
        let collections: Mutex<HashMap<String, Option<Arc<Collection>>>> = Mutex::default();
        let get = move |path: &str| {
            let Some((file, entry)) = pictures::piece(path) else {
                return vfs.read_unpacked(path).ok();
            };
            let mut collections = collections.lock().unwrap_or_else(PoisonError::into_inner);
            let read = || vfs.read(file).ok().and_then(Collection::new).map(Arc::new);
            let collection = collections.entry(file.to_owned()).or_insert_with(read).clone();
            drop(collections);
            collection?.get(entry)
        };
        Self {
            get: Arc::new(get),
            packs: None,
        }
    }

    /// Packs.
    pub fn from_packs(packs: PackSet) -> Self {
        let packs = Arc::new(packs);
        let from = packs.clone();
        Self {
            get: Arc::new(move |path: &str| from.get(path)),
            packs: Some(packs),
        }
    }

    /// Fetches the packs of these files, all at once, so that reading them does not stop the page. Elsewhere there is nothing to do.
    pub async fn prepare(&self, paths: &[String]) {
        let Some(packs) = &self.packs else { return };
        let missing = packs.missing(paths);
        #[cfg(target_arch = "wasm32")]
        for (name, bytes) in crate::web::fetch_all(&missing).await {
            let mut loaded = packs.loaded.lock().unwrap_or_else(PoisonError::into_inner);
            PackSet::keep(&mut loaded, &name, &bytes);
        }
        #[cfg(not(target_arch = "wasm32"))]
        for name in missing {
            packs.pack(&name);
        }
    }
}
