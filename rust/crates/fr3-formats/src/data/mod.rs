//! The text files of the game as the original's own loaders read them: the same tags, the same inexact numbers, the
//! same defaults and the same derived values.
//!
//! | module | files | original |
//! |---|---|---|
//! | [`scanner`], [`names`] | how words, tags and numbers are read; lists of words | 0x42cfc0..0x42e8e0 |
//! | [`cars`] | `CARS/*.DAT`, `ENGSND.DAT` | 0x51dc80..0x5224e0, 0x51ee10 |
//!
//! The records carry their original offsets ([`fr3_base::original!`]), so each table is compared bit by bit with what
//! the original's loader puts into memory (`tests/data_tables.rs`). Numbers are `f32`s that the original stores; do not
//! parse these files with [`crate::databases`], which rounds correctly and is kept for the older crates only.
//!
//! Files that no code of the original opens: `CARS/OVERDATA.DAT`, `SPEECH.DAT`, `UNLOCK/UNLOCK.DAT`, `CAMERAS/CA_ALL.DAT`,
//! `CAMERAS/CA_DEBUG.DAT`, `REWARD/REWARD_NORMAL.DAT`, `VIBRATE/PS2.DAT`, `VIBRATE/XBOX.DAT`, `CONES/*.DAT`.

pub mod cars;
pub mod names;
pub mod scanner;
mod tags;

pub use scanner::{Error, Result, Scanner, Tag, Tags};

/// Gives the unpacked content of a file by its path in upper case with `/`, `None` when it does not exist.
pub type Files<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// Reads a file that must exist.
pub(crate) fn read(files: Files, path: &str) -> Result<Vec<u8>> {
    files(path).ok_or_else(|| Error {
        file: path.to_string(),
        line: 0,
        message: "no such file".into(),
    })
}

/// Runs a loader on a database file.
pub(crate) fn with_file<T>(files: Files, path: &str, load: impl FnOnce(&mut Scanner) -> Result<T>) -> Result<T> {
    let text = read(files, path)?;
    load(&mut Scanner::new(path, &text, Tags::Data))
}
