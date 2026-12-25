//! The AUTOSAVE file (`save-profile.md` 2). Task: career-profile.

use crate::Career;

/// Why a save file was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// The layout hash is another one: a save of another car or track set.
    WrongLayout,
    /// Too short to hold the header.
    Unreadable,
}

/// Reads the bytes of `savedata\autosave\autosave` into the career (0x4f84a0).
pub fn load(career: &mut Career, file: &[u8]) -> Result<(), LoadError> {
    let _ = (career, file);
    todo!("career-profile: 0x4f84a0")
}

/// The bytes of the save file, 336457 with the shipped data (0x40c500). Byte compatible with the original.
pub fn save(career: &Career) -> Vec<u8> {
    let _ = career;
    todo!("career-profile: 0x4f8940")
}
