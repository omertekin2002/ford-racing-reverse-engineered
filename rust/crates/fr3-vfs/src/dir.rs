//! A game directory on the host filesystem, indexed once for case-insensitive lookup like `NodeVfs` in
//! `engine/src/vfs/nodeVfs.ts`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{Error, Vfs, normalize_game_path};

/// The regular files under a root directory, keyed by normalized relative path. Symlinks are skipped, as
/// `NodeVfs` skips them.
#[derive(Debug, Clone)]
pub struct DirVfs {
    files: BTreeMap<String, PathBuf>,
}

impl DirVfs {
    /// Indexes every regular file under `root`. Fails if two files normalize to the same path.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, Error> {
        let mut files = BTreeMap::new();
        index(root.as_ref(), "", &mut files)?;
        Ok(Self { files })
    }
}

fn index(directory: &Path, prefix: &str, files: &mut BTreeMap<String, PathBuf>) -> Result<(), Error> {
    for entry in fs::read_dir(directory).map_err(Error::Io)? {
        let entry = entry.map_err(Error::Io)?;
        let kind = entry.file_type().map_err(Error::Io)?;
        let relative = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if kind.is_dir() {
            index(&entry.path(), &format!("{relative}/"), files)?;
        } else if kind.is_file() {
            let path = normalize_game_path(&relative);
            if files.insert(path.clone(), entry.path()).is_some() {
                return Err(Error::DuplicatePath(path));
            }
        }
    }
    Ok(())
}

impl Vfs for DirVfs {
    fn exists(&self, path: &str) -> bool {
        self.files.contains_key(&normalize_game_path(path))
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        let absolute = self
            .files
            .get(&normalize_game_path(path))
            .ok_or_else(|| Error::NotFound(path.into()))?;
        fs::read(absolute).map_err(Error::Io)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_tree(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("fr3-vfs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (path, bytes) in files {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, bytes).unwrap();
        }
        root
    }

    #[test]
    fn looks_up_and_lists_case_insensitively() {
        let wrapped = [
            &18u32.to_le_bytes()[..],
            &miniz_oxide::deflate::compress_to_vec_zlib(b"synthetic resource", 6),
        ]
        .concat();
        let root = temp_tree(
            "lookup",
            &[
                ("3DDATA/Cars/A.BIN", b"raw"),
                ("3DDATA/B.xbx", &wrapped),
                ("Sound/c.wav", b""),
            ],
        );
        let vfs = DirVfs::open(&root).unwrap();
        assert!(vfs.exists("\\3ddata\\CARS\\a.bin"));
        assert!(!vfs.exists("3ddata/cars"));
        assert_eq!(vfs.read("3ddata/cars/a.bin").unwrap(), b"raw");
        assert_eq!(vfs.read_unpacked("3ddata/b.XBX").unwrap(), b"synthetic resource");
        assert_eq!(vfs.read("3ddata/b.xbx").unwrap(), wrapped);
        assert!(matches!(vfs.read("missing"), Err(Error::NotFound(path)) if path == "missing"));
        assert_eq!(vfs.list("3DDATA/"), ["3ddata/b.xbx", "3ddata/cars/a.bin"]);
        assert_eq!(vfs.list("").len(), 3);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_paths_that_differ_only_in_case() {
        let root = temp_tree("duplicate", &[("Data/A.txt", b"1"), ("data/a.TXT", b"2")]);
        assert!(matches!(DirVfs::open(&root), Err(Error::DuplicatePath(path)) if path == "data/a.txt"));
        fs::remove_dir_all(root).unwrap();
    }
}
