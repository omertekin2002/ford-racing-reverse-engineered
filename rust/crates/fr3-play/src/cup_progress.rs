//! The Shuffle Competition cup in progress, kept between runs: a port of the TypeScript build's
//! `engine/src/game/cupProgress.ts`, in the same format under the same key, so a save written by either build loads in
//! the other. This build has no driver profiles or save slots (`FILE.UI`), so one versioned key holds the one cup in
//! progress. What is saved and when it is removed are the reimplementation's choices (docs/game-modes.md, "Cups"), not
//! how fr3.exe saves.
//!
//! The value is `{"version":1,"cupId":"COMPETITION2","rounds":[["C","player",null,...],...]}`: per raced round, the
//! entrant ids in finishing order as [`CupSession::record_round`] placed them (`null` for a row that matched no
//! entrant). Standings are never stored; [`CupSession::restore`] rebuilds them.
//!
//! Where it is kept is a [`CupStore`]: `window.localStorage` in the browser ([`LocalStorage`]), one file in a
//! per-user data directory natively ([`FileStore`]), a map in tests ([`MemoryStore`]). A store that fails only loses
//! the save; the menus keep the cup in memory as they did before saves existed.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::Value;

use crate::cup::CupSession;
use crate::ui::menu::MenuCup;

/// The key both builds keep the cup under (`CUP_PROGRESS_KEY`).
pub const CUP_PROGRESS_KEY: &str = "fr3.cupProgress.v1";

/// The save format's version (`CUP_PROGRESS_VERSION`).
pub const CUP_PROGRESS_VERSION: u32 = 1;

/// The file [`FileStore`] keeps [`CUP_PROGRESS_KEY`] in.
pub const CUP_PROGRESS_FILE: &str = "cup-progress.json";

/// A saved cup as the menus resume it (`RestoredCup`): its id, the saved rounds and the session they rebuild.
#[derive(Clone, Debug)]
pub struct RestoredCup {
    pub cup_id: String,
    /// Each raced round's finishing order: entrant ids, `None` for a place no entrant holds.
    pub rounds: Vec<Vec<Option<String>>>,
    pub session: CupSession,
}

/// `cupProgressOf`: the session's raced rounds in the saved shape. Place n is index n - 1; a round is as long as its
/// last place.
pub fn cup_progress_rounds(session: &CupSession) -> Vec<Vec<Option<String>>> {
    (session.rounds().iter())
        .map(|result| {
            let length = result.places.iter().map(|(_, place)| *place).max().unwrap_or(0);
            let mut order: Vec<Option<String>> = vec![None; length];
            for (id, place) in &result.places {
                order[place - 1] = Some(id.clone());
            }
            order
        })
        .collect()
}

/// A string as JavaScript's `JSON.stringify` writes it (serde_json escapes the same characters, in lower-case hex).
fn json_string(text: &str) -> String {
    serde_json::to_string(text).expect("a string serializes")
}

/// The text `saveCupProgress` stores for the session, byte for byte:
/// `JSON.stringify({ version: 1, cupId, rounds })`.
pub fn cup_progress_json(session: &CupSession) -> String {
    let rounds: Vec<String> = (cup_progress_rounds(session).iter())
        .map(|round| {
            let ids: Vec<String> = (round.iter())
                .map(|id| id.as_deref().map_or_else(|| "null".to_owned(), json_string))
                .collect();
            format!("[{}]", ids.join(","))
        })
        .collect();
    format!(
        "{{\"version\":{CUP_PROGRESS_VERSION},\"cupId\":{},\"rounds\":[{}]}}",
        json_string(&session.definition.id),
        rounds.join(",")
    )
}

/// `parseCupProgress`: a saved value checked against the cups CMPSL offers. Anything wrong (JSON that does not parse,
/// an unknown version, a cup that is missing or locked, no round raced or none left, a round that is not a list of
/// ids and nulls, an id outside the cup's field, an entrant placed twice, more places than the field) gives `None`.
///
/// The JSON is read by serde_json, which agrees with `JSON.parse` on everything either build writes. It is stricter
/// in three corners neither build produces: a lone UTF-16 surrogate escape, a number beyond the double range, and
/// nesting deeper than 128 levels are refused anywhere in the text, so such a save is ignored (and removed).
pub fn parse_cup_progress(text: Option<&str>, cups: &[MenuCup]) -> Option<RestoredCup> {
    let text = text.filter(|t| !t.is_empty())?;
    let value: Value = serde_json::from_str(text).ok()?;
    let fields = value.as_object()?;
    // `version !== 1`: the number 1, however it is written (1.0, 1e0).
    if fields.get("version").and_then(Value::as_f64) != Some(f64::from(CUP_PROGRESS_VERSION)) {
        return None;
    }
    let cup_id = fields.get("cupId")?.as_str()?;
    let rounds = fields.get("rounds")?.as_array()?;
    let cup = cups.iter().find(|c| c.definition.id == cup_id)?;
    if !cup.playable {
        return None;
    }
    // A save is only written between rounds: at least one raced, at least one left.
    if rounds.is_empty() || rounds.len() >= cup.definition.rounds.len() {
        return None;
    }
    let mut saved: Vec<Vec<Option<String>>> = Vec::with_capacity(rounds.len());
    for round in rounds {
        let ids = (round.as_array()?.iter())
            .map(|id| match id {
                Value::Null => Some(None),
                Value::String(id) => Some(Some(id.clone())),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        saved.push(ids);
    }
    let session = CupSession::restore(cup.definition.clone(), &saved).ok()?;
    Some(RestoredCup {
        cup_id: cup_id.to_owned(),
        rounds: saved,
        session,
    })
}

/// Where the saved cup is kept: `getItem`, `setItem` and `removeItem` of a `Storage`. Any of them may fail (storage
/// blocked, full, or a directory that cannot be written); the functions below then carry on without the save.
pub trait CupStore {
    /// The value under `key`, `None` without one.
    fn get(&mut self, key: &str) -> Result<Option<String>, String>;
    fn set(&mut self, key: &str, value: &str) -> Result<(), String>;
    /// Removes `key`; a key that is not there is no error.
    fn remove(&mut self, key: &str) -> Result<(), String>;
}

/// `loadCupProgress`: the saved cup, if there is a valid one. A value that does not check out is removed; a store
/// that fails to read leaves the menus as they are without saves.
pub fn load_cup_progress(store: &mut dyn CupStore, cups: &[MenuCup]) -> Option<RestoredCup> {
    let text = store.get(CUP_PROGRESS_KEY).ok()?;
    let restored = parse_cup_progress(text.as_deref(), cups);
    if restored.is_none() && text.is_some_and(|t| !t.is_empty()) {
        clear_cup_progress(store);
    }
    restored
}

/// `saveCupProgress`: writes the session's rounds. `false` (and any older save removed, since it would be stale) when
/// the store refuses.
pub fn save_cup_progress(store: &mut dyn CupStore, session: &CupSession) -> bool {
    match store.set(CUP_PROGRESS_KEY, &cup_progress_json(session)) {
        Ok(()) => true,
        Err(_) => {
            clear_cup_progress(store);
            false
        }
    }
}

/// `clearCupProgress`: removes the save. A failure is ignored: an unreadable save is ignored on the next load.
pub fn clear_cup_progress(store: &mut dyn CupStore) {
    let _ = store.remove(CUP_PROGRESS_KEY);
}

/// A store in memory, for tests. Clones share the same map, so a test can keep one and hand the menus another.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    pub items: Rc<RefCell<BTreeMap<String, String>>>,
}

impl MemoryStore {
    pub fn get_item(&self, key: &str) -> Option<String> {
        self.items.borrow().get(key).cloned()
    }

    pub fn set_item(&self, key: &str, value: &str) {
        self.items.borrow_mut().insert(key.to_owned(), value.to_owned());
    }
}

impl CupStore for MemoryStore {
    fn get(&mut self, key: &str) -> Result<Option<String>, String> {
        Ok(self.get_item(key))
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.set_item(key, value);
        Ok(())
    }

    fn remove(&mut self, key: &str) -> Result<(), String> {
        self.items.borrow_mut().remove(key);
        Ok(())
    }
}

/// The per-user directory native builds save in: `$XDG_DATA_HOME/fr3-play`, else `~/.local/share/fr3-play`, on
/// Linux and the other Unixes; `~/Library/Application Support/fr3-play` on macOS; `%APPDATA%\fr3-play` on Windows.
/// `None` when the environment names no home.
#[cfg(not(target_arch = "wasm32"))]
pub fn default_save_dir() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = if cfg!(windows) {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|home| home.join(".local/share")))
    };
    base.map(|dir| dir.join("fr3-play"))
}

/// A store of one file per key in a directory (natively): [`CUP_PROGRESS_KEY`] is [`CUP_PROGRESS_FILE`]. A write goes
/// to a temporary file that is then renamed over the save, so a crash cannot leave half of one. The first failure is
/// logged once; the menus then go on with the cup in memory.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct FileStore {
    dir: std::path::PathBuf,
    warned: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileStore {
    /// A store in `dir`, which is created at the first write.
    pub fn new(dir: impl Into<std::path::PathBuf>) -> FileStore {
        FileStore {
            dir: dir.into(),
            warned: false,
        }
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// The file `key` is kept in.
    pub fn path(&self, key: &str) -> std::path::PathBuf {
        let name = if key == CUP_PROGRESS_KEY {
            CUP_PROGRESS_FILE.to_owned()
        } else {
            let safe: String = (key.chars())
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            format!("{safe}.json")
        };
        self.dir.join(name)
    }

    fn failed(&mut self, what: &str, path: &std::path::Path, error: std::io::Error) -> String {
        let message = format!("{what} {}: {error}", path.display());
        if !self.warned {
            self.warned = true;
            log::warn!("cup progress: {message}; the cup is kept in memory only");
        }
        message
    }

    fn write(&self, path: &std::path::Path, value: &str) -> std::io::Result<()> {
        use std::io::Write;
        std::fs::create_dir_all(&self.dir)?;
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = std::path::PathBuf::from(temporary);
        let written = (|| {
            let mut file = std::fs::File::create(&temporary)?;
            file.write_all(value.as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&temporary, path)
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        written
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl CupStore for FileStore {
    fn get(&mut self, key: &str) -> Result<Option<String>, String> {
        let path = self.path(key);
        match std::fs::read(&path) {
            // Bytes that are not UTF-8 read as text that will not parse, so the save is removed.
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(self.failed("cannot read", &path, error)),
        }
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let path = self.path(key);
        self.write(&path, value)
            .map_err(|error| self.failed("cannot write", &path, error))
    }

    fn remove(&mut self, key: &str) -> Result<(), String> {
        let path = self.path(key);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(self.failed("cannot remove", &path, error)),
        }
    }
}

/// `window.localStorage` (in the browser). Storage that is missing or blocked gives no store ([`LocalStorage::open`]);
/// one that throws (full, or blocked later) fails the call, quietly: nothing reaches the console.
#[cfg(target_arch = "wasm32")]
pub struct LocalStorage {
    storage: web_sys::Storage,
}

#[cfg(target_arch = "wasm32")]
impl LocalStorage {
    /// The page's `localStorage`, `None` when there is none or reading it throws (a sandboxed or privacy-blocked page).
    pub fn open() -> Option<LocalStorage> {
        let storage = web_sys::window()?.local_storage().ok()??;
        Some(LocalStorage { storage })
    }
}

#[cfg(target_arch = "wasm32")]
impl CupStore for LocalStorage {
    fn get(&mut self, key: &str) -> Result<Option<String>, String> {
        self.storage.get_item(key).map_err(|e| format!("{e:?}"))
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.storage.set_item(key, value).map_err(|e| format!("{e:?}"))
    }

    fn remove(&mut self, key: &str) -> Result<(), String> {
        self.storage.remove_item(key).map_err(|e| format!("{e:?}"))
    }
}

/// The store a run of the game saves in: `localStorage` in the browser; natively `dir` (`--save-dir`), else
/// [`default_save_dir`]. `None` (the cup in memory only) when there is none.
pub fn default_store(#[allow(unused_variables)] dir: Option<std::path::PathBuf>) -> Option<Box<dyn CupStore>> {
    #[cfg(target_arch = "wasm32")]
    {
        LocalStorage::open().map(|store| Box::new(store) as Box<dyn CupStore>)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        match dir.or_else(default_save_dir) {
            Some(dir) => Some(Box::new(FileStore::new(dir))),
            None => {
                log::warn!("cup progress: no home directory to save in; the cup is kept in memory only");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use fr3_formats::databases::DifficultyLevel;

    use super::*;
    use crate::cup::{CupDefinition, CupFinisher, CupRound};

    fn cup(id: &str, rounds: usize) -> CupDefinition {
        CupDefinition {
            id: id.to_owned(),
            number: 7,
            title_key: "TXT_COMPETITION_TITLE_7".to_owned(),
            icon: None,
            cup: None,
            difficulty: DifficultyLevel::Medium,
            player_car_id: "P".to_owned(),
            opponent_car_ids: ["A", "B", "C", "D", "E"].map(str::to_owned).to_vec(),
            rounds: (0..rounds)
                .map(|_| CupRound {
                    track_id: "ENGAF".to_owned(),
                    laps: 2.0,
                    gameplay_id: "RACING".to_owned(),
                })
                .collect(),
        }
    }

    fn cups() -> Vec<MenuCup> {
        vec![
            MenuCup {
                definition: cup("COMPETITION7", 3),
                playable: true,
            },
            MenuCup {
                definition: cup("COMPETITION8", 3),
                playable: false,
            },
        ]
    }

    fn rows(cars: &[&str]) -> Vec<CupFinisher> {
        (cars.iter())
            .map(|car| CupFinisher {
                car_id: (*car).to_owned(),
                is_player: false,
            })
            .collect()
    }

    #[test]
    fn the_writer_writes_what_json_stringify_does_and_the_parser_reads_it_back() {
        let mut session = CupSession::new(cup("COMPETITION7", 3)).unwrap();
        session.record_round(&rows(&["B", "P", "NOPE", "A"])).unwrap();
        let text = cup_progress_json(&session);
        assert_eq!(
            text,
            r#"{"version":1,"cupId":"COMPETITION7","rounds":[["B","player",null,"A"]]}"#
        );
        let restored = parse_cup_progress(Some(&text), &cups()).unwrap();
        assert_eq!(restored.cup_id, "COMPETITION7");
        assert_eq!(restored.session.round_index(), 1);
        assert_eq!(restored.session.standings(), session.standings());
        // A round nobody placed in is empty.
        session.record_round(&rows(&["X"])).unwrap();
        assert!(cup_progress_json(&session).ends_with(r#"["B","player",null,"A"],[]]}"#));
    }

    #[test]
    fn bad_saves_are_refused() {
        let ok = r#"{"version":1,"cupId":"COMPETITION7","rounds":[["player"]]}"#;
        assert!(parse_cup_progress(Some(ok), &cups()).is_some());
        assert!(
            parse_cup_progress(
                Some(r#"{"version":1.0,"cupId":"COMPETITION7","rounds":[[]],"x":2}"#),
                &cups()
            )
            .is_some()
        );
        for bad in [
            "",
            "{",
            "null",
            "[]",
            "1",
            r#"{"version":2,"cupId":"COMPETITION7","rounds":[["player"]]}"#,
            r#"{"version":"1","cupId":"COMPETITION7","rounds":[["player"]]}"#,
            r#"{"cupId":"COMPETITION7","rounds":[["player"]]}"#,
            r#"{"version":1,"cupId":7,"rounds":[["player"]]}"#,
            r#"{"version":1,"cupId":"COMPETITION9","rounds":[["player"]]}"#,
            r#"{"version":1,"cupId":"competition7","rounds":[["player"]]}"#,
            r#"{"version":1,"cupId":"COMPETITION8","rounds":[["player"]]}"#,
            r#"{"version":1,"cupId":"COMPETITION7","rounds":[]}"#,
            r#"{"version":1,"cupId":"COMPETITION7","rounds":[[],[],[]]}"#,
            r#"{"version":1,"cupId":"COMPETITION7","rounds":{}}"#,
            r#"{"version":1,"cupId":"COMPETITION7","rounds":["player"]}"#,
            r#"{"version":1,"cupId":"COMPETITION7","rounds":[[1]]}"#,
            r#"{"version":1,"cupId":"COMPETITION7","rounds":[["PLAYER"]]}"#,
            r#"{"version":1,"cupId":"COMPETITION7","rounds":[["A","A"]]}"#,
            r#"{"version":1,"cupId":"COMPETITION7","rounds":[[null,null,null,null,null,null,"A"]]}"#,
        ] {
            assert!(parse_cup_progress(Some(bad), &cups()).is_none(), "{bad}");
        }
        assert!(parse_cup_progress(None, &cups()).is_none());
        // The corners where serde_json is stricter than `JSON.parse`, which neither build writes.
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        for corner in [
            r#""x":"\ud800""#.to_owned(),
            r#""x":1e400"#.to_owned(),
            format!(r#""x":{deep}"#),
        ] {
            let text = ok.replacen('{', &format!("{{{corner},"), 1);
            assert!(parse_cup_progress(Some(&text), &cups()).is_none(), "{text}");
        }
    }

    struct Broken;

    impl CupStore for Broken {
        fn get(&mut self, _: &str) -> Result<Option<String>, String> {
            Err("blocked".to_owned())
        }
        fn set(&mut self, _: &str, _: &str) -> Result<(), String> {
            Err("full".to_owned())
        }
        fn remove(&mut self, _: &str) -> Result<(), String> {
            Err("blocked".to_owned())
        }
    }

    #[test]
    fn load_removes_an_invalid_save_and_save_tolerates_a_failing_store() {
        let mut store = MemoryStore::default();
        store.set_item(CUP_PROGRESS_KEY, "{");
        assert!(load_cup_progress(&mut store, &cups()).is_none());
        assert_eq!(store.get_item(CUP_PROGRESS_KEY), None, "the bad save is removed");
        let mut session = CupSession::new(cup("COMPETITION7", 3)).unwrap();
        session.record_round(&rows(&["P"])).unwrap();
        assert!(save_cup_progress(&mut store, &session));
        assert_eq!(
            load_cup_progress(&mut store, &cups()).map(|r| r.session.round_index()),
            Some(1)
        );
        assert!(!save_cup_progress(&mut Broken, &session));
        assert!(load_cup_progress(&mut Broken, &cups()).is_none());
        clear_cup_progress(&mut Broken);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_file_store_writes_one_file_and_falls_back_when_it_cannot() {
        let dir = std::env::temp_dir().join(format!("fr3-play-cup-progress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = FileStore::new(dir.join("nested"));
        assert_eq!(store.get(CUP_PROGRESS_KEY), Ok(None));
        store.set(CUP_PROGRESS_KEY, "saved").unwrap();
        let file = dir.join("nested").join(CUP_PROGRESS_FILE);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "saved");
        assert!(!dir.join("nested").join("cup-progress.json.tmp").exists());
        assert_eq!(store.get(CUP_PROGRESS_KEY), Ok(Some("saved".to_owned())));
        store.remove(CUP_PROGRESS_KEY).unwrap();
        store.remove(CUP_PROGRESS_KEY).unwrap();
        assert!(!file.exists());
        // A "directory" that is a file cannot be written: an error, logged once, and no panic.
        std::fs::write(dir.join("plain"), "").unwrap();
        let mut blocked = FileStore::new(dir.join("plain"));
        assert!(blocked.set(CUP_PROGRESS_KEY, "x").is_err());
        assert!(blocked.set(CUP_PROGRESS_KEY, "x").is_err());
        assert!(blocked.warned);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_save_directory_follows_the_platform() {
        let dir = default_save_dir();
        if std::env::var_os("HOME").is_some() || std::env::var_os("APPDATA").is_some() {
            assert!(dir.is_some_and(|d| d.ends_with("fr3-play")));
        }
    }
}
