//! Where the save file lies (`save-profile.md` 2): `savedata\autosave\autosave` in the directory of the game, as in the original; in the browser
//! the storage of the page.

use fr3_ui::FileResult;

/// A place for the one save file.
pub trait Saves {
    /// The file, `None` when nothing was saved yet.
    fn read(&self) -> Result<Option<Vec<u8>>, String>;
    /// Writes it.
    fn write(&self, bytes: &[u8]) -> Result<(), String>;
}

/// Path of the file in the directory of the game.
#[cfg(not(target_arch = "wasm32"))]
const PATH: [&str; 3] = ["SAVEDATA", "AUTOSAVE", "AUTOSAVE"];

/// A file on the disk.
#[cfg(not(target_arch = "wasm32"))]
pub struct SaveFile(std::path::PathBuf);

#[cfg(not(target_arch = "wasm32"))]
impl SaveFile {
    /// The save file of a game directory. Windows does not care about the case of the names; here a file that is there is found in any case.
    pub fn of_game(directory: &std::path::Path) -> Self {
        let mut path = directory.to_owned();
        for part in PATH {
            let entries = std::fs::read_dir(&path).into_iter().flatten().flatten();
            let there = entries.map(|e| e.path()).find(|p| {
                let name = p.file_name().unwrap_or_default();
                name.eq_ignore_ascii_case(part)
            });
            path = there.unwrap_or_else(|| path.join(part));
        }
        Self(path)
    }

    /// A file of any name.
    pub fn at(path: impl Into<std::path::PathBuf>) -> Self {
        Self(path.into())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Saves for SaveFile {
    /// 0x40c430: a file that cannot be opened is none, whatever the reason. Windows does not open a directory.
    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        let error = |e: std::io::Error| format!("{}: {e}", self.0.display());
        match std::fs::File::open(&self.0) {
            Ok(_) if self.0.is_dir() => Ok(None),
            Ok(mut file) => {
                let mut bytes = Vec::new();
                std::io::Read::read_to_end(&mut file, &mut bytes).map_err(error)?;
                Ok(Some(bytes))
            }
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("{}", error(e));
                }
                Ok(None)
            }
        }
    }

    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let error = |e: std::io::Error| format!("{}: {e}", self.0.display());
        if let Some(folder) = self.0.parent() {
            std::fs::create_dir_all(folder).map_err(error)?;
        }
        std::fs::write(&self.0, bytes).map_err(error)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn a_place_that_cannot_be_opened_is_no_file() {
    let place = std::env::temp_dir().join(format!("fr3-saves-{}", std::process::id()));
    std::fs::create_dir_all(&place).unwrap();
    assert_eq!(SaveFile::at(&place).read(), Ok(None));
    let file = SaveFile::at(place.join("AUTOSAVE"));
    assert_eq!(file.read(), Ok(None));
    file.write(b"FR3").unwrap();
    assert_eq!(file.read(), Ok(Some(b"FR3".to_vec())));
    std::fs::remove_dir_all(&place).unwrap();
}

/// Reads or writes the file for the page that asked.
pub fn run(action: fr3_ui::FileAction, saves: &dyn Saves, career: &mut fr3_career::Career) -> FileResult {
    let result = match action {
        fr3_ui::FileAction::Save => saves.write(&fr3_career::save::save(career)).map(|()| FileResult::Done),
        fr3_ui::FileAction::Load => saves.read().map(|file| match file {
            None => FileResult::NoFile,
            Some(file) => match fr3_career::save::load(career, &file) {
                Ok(()) => FileResult::Done,
                Err(error) => {
                    log::warn!("the save file: {error:?}");
                    FileResult::Failed
                }
            },
        }),
    };
    result.unwrap_or_else(|error| {
        log::error!("{error}");
        FileResult::Failed
    })
}
