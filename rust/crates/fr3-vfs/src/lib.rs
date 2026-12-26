//! Game file access for the Rust rewrite of the Ford Racing 3 engine.
//!
//! The core (path normalization, FR3 resource unpacking and the [`Vfs`] trait) does no I/O and builds for
//! `wasm32-unknown-unknown`. [`DirVfs`] reads a game directory from the host and sits behind the default
//! `std-fs` feature. Each function names the TypeScript code in `engine/src/vfs/` it reimplements.
#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::fmt;

#[cfg(feature = "std-fs")]
mod dir;
mod zlib;

#[cfg(feature = "std-fs")]
pub use dir::DirVfs;
pub use zlib::{Unpacker, has_fr3_wrapper, unpack_fr3_resource};

/// Lower-cases a game path, turns backslashes into slashes and drops leading slashes, like `normalizeGamePath`
/// in `engine/src/vfs/types.ts`.
pub fn normalize_game_path(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches('/').to_lowercase()
}

/// Read access to a game's files, looked up case-insensitively through [`normalize_game_path`].
pub trait Vfs {
    /// Whether `path` names a file.
    fn exists(&self, path: &str) -> bool;
    /// The file's raw bytes, still wrapped if it is an FR3 zlib resource.
    fn read(&self, path: &str) -> Result<Vec<u8>, Error>;
    /// The normalized paths that start with the normalized `prefix`, sorted.
    fn list(&self, prefix: &str) -> Vec<String>;

    /// The file's bytes with any FR3 zlib wrapper inflated.
    fn read_unpacked(&self, path: &str) -> Result<Vec<u8>, Error> {
        let raw = self.read(path)?;
        if has_fr3_wrapper(&raw) {
            unpack_fr3_resource(&raw).map(Cow::into_owned)
        } else {
            Ok(raw)
        }
    }
}

/// Why a file could not be found, read or unpacked.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// No file has this path.
    NotFound(String),
    /// Two files normalize to the same path.
    DuplicatePath(String),
    /// A complete stream inflated to more bytes than its size prefix declares.
    ExceedsDeclaredSize { declared: usize, actual: usize },
    /// A complete stream inflated to fewer bytes than its size prefix declares.
    SizeMismatch { declared: usize, actual: usize },
    /// The output passed the most this resource may inflate to.
    TooLarge { limit: usize },
    /// The stream ended before its final block and Adler-32 trailer.
    Truncated,
    /// The stream's Adler-32 trailer does not match its output.
    Adler32Mismatch,
    /// The deflate data is invalid.
    CorruptDeflate,
    #[cfg(feature = "std-fs")]
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(path) => write!(f, "File not found: {path}"),
            Self::DuplicatePath(path) => write!(f, "Duplicate filesystem path: {path}"),
            Self::ExceedsDeclaredSize { declared, actual } => {
                write!(f, "Inflated size {actual} exceeds declared size {declared}")
            }
            Self::SizeMismatch { declared, actual } => {
                write!(f, "Inflated size {actual} does not match declared size {declared}")
            }
            Self::TooLarge { limit } => write!(f, "Inflated data exceeds {limit} bytes"),
            Self::Truncated => f.write_str("Truncated zlib stream"),
            Self::Adler32Mismatch => f.write_str("Adler-32 checksum mismatch"),
            Self::CorruptDeflate => f.write_str("Corrupt deflate data"),
            #[cfg(feature = "std-fs")]
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::normalize_game_path;

    #[test]
    fn normalizes_paths_like_the_typescript_engine() {
        assert_eq!(
            normalize_game_path("\\3DDATA\\Cars\\01ESCAP\\3dobjs.XBX"),
            "3ddata/cars/01escap/3dobjs.xbx"
        );
        assert_eq!(normalize_game_path("//Sound/A.WAV"), "sound/a.wav");
        assert_eq!(normalize_game_path("\\/x"), "x");
        assert_eq!(normalize_game_path("a//B/"), "a//b/");
        assert_eq!(normalize_game_path(""), "");
    }
}
