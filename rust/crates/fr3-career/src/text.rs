//! Text names, text ids and the texts of a language (`addons-plugin.md` 7).
//!
//! The exe has 1649 names; the plugin gives new ids, in this order, to `TXT_ADDON_MISSING_CAR`, its two class names and
//! every unknown name in the order in which the language file, `ADDON_xx.DAT`, `ADDON.DAT` and then the databases
//! (TRACKS, RULES, CARDATA, COMP) bring them (0x1000c300 of the plugin). **Ids above 1651 therefore depend on the language**: with the shipped files
//! `TBIRD_62` is text 1666 in English and another number in French. Lap records keep the car as such an id.

use crate::content::Files;
use std::collections::HashMap;

/// `CustomTracksName` of the shipped FR3AddOns.ini: the name of the location ARENA in every language.
pub const ARENA: &str = "TOTAL IMMERSION RACING";

/// Files by language number (0x592e48). There is no JP file.
pub const LANGUAGES: [&str; 7] = ["EN", "US", "FR", "GR", "IT", "SP", "JP"];

/// 0x40c1f0: the language at program start, from the number `Language` that the installer leaves in the registry
/// (`HKLM\Software\Empire Interactive\Ford Racing 3`, a Windows language number). English without one.
pub fn language_of_installation(number: Option<u32>) -> i32 {
    match number {
        Some(7) => 3,
        Some(10) => 5,
        Some(12) => 2,
        Some(16) => 4,
        _ => 0,
    }
}

/// Names with their ids and texts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Texts {
    names: Vec<String>,
    texts: Vec<Option<String>>,
    ids: HashMap<String, i32>,
}

impl Texts {
    /// Reads the language file and the add-on files. Fails without the language file.
    pub fn load(files: Files, language: i32) -> Result<Self, String> {
        let code = usize::try_from(language).ok().and_then(|i| LANGUAGES.get(i));
        let code = code.ok_or_else(|| format!("no language {language}"))?;
        let path = format!("LANGUAGE/TLATE_{code}.DAT");
        let table = files(&path).ok_or_else(|| format!("{path} is missing"))?;
        let mut t = Self::default();
        for name in include_str!("names/texts.txt").lines() {
            t.id(name);
        }
        let missing_car = t.id("TXT_ADDON_MISSING_CAR");
        t.id("TXT_CAR_THEME_HIGH_PERFORMANCE");
        t.id("TXT_CAR_THEME_RALLY");
        for (name, text) in language_entries(&utf16(&table)) {
            t.set(&name, text);
        }
        if let Some(f) = files(&format!("LANGUAGE/ADDON_{code}.DAT")) {
            for (name, text) in addon_entries(&utf16(&f)) {
                t.set(&name, text);
            }
        }
        let addon = files("LANGUAGE/ADDON.DAT").unwrap_or_default();
        let known: Vec<bool> = t.texts.iter().map(Option::is_some).collect();
        for (name, text) in addon_entries(&utf16(&addon)) {
            let id = t.id(&name) as usize;
            if !known.get(id).copied().unwrap_or(false) {
                t.texts[id] = Some(text);
            }
        }
        t.set("TXT_TRACKS_THEME_ARENA", ARENA.into());
        if t.texts[missing_car as usize].is_none() {
            t.texts[missing_car as usize] = Some("UNKNOWN CAR".into());
        }
        Ok(t)
    }

    fn set(&mut self, name: &str, text: String) {
        let id = self.id(name) as usize;
        self.texts[id] = Some(text);
    }

    /// The id of a name; an unknown one gets the next number.
    pub fn id(&mut self, name: &str) -> i32 {
        if let Some(&id) = self.ids.get(name) {
            return id;
        }
        let id = self.names.len() as i32;
        self.names.push(name.to_owned());
        self.texts.push(None);
        self.ids.insert(name.to_owned(), id);
        id
    }

    /// The id of a name that exists.
    pub fn find(&self, name: &str) -> Option<i32> {
        self.ids.get(name).copied()
    }

    /// 0x4f9630: the text of an id; a name without a text shows itself. Id 0 is empty.
    pub fn get(&self, id: i32) -> &str {
        match usize::try_from(id) {
            Ok(i) if i > 0 && i < self.names.len() => self.texts[i].as_deref().unwrap_or(&self.names[i]),
            _ => "",
        }
    }

    /// The text of an id; `None` for a name without one.
    pub fn text(&self, id: i32) -> Option<&str> {
        self.texts.get(usize::try_from(id).ok()?)?.as_deref()
    }

    /// The name of an id.
    pub fn name(&self, id: i32) -> Option<&str> {
        usize::try_from(id)
            .ok()
            .and_then(|i| self.names.get(i))
            .map(String::as_str)
    }

    /// Number of names.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether there are no names.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// Text units without the byte order mark.
fn utf16(file: &[u8]) -> Vec<u16> {
    let units = file.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b));
    let mut units: Vec<u16> = units.collect();
    if units.first() == Some(&0xfeff) {
        units.remove(0);
    }
    units
}

const LF: u16 = b'\n' as u16;
const CR: u16 = b'\r' as u16;
const SPACE: u16 = b' ' as u16;
const TAB: u16 = b'\t' as u16;
const SLASH: u16 = b'/' as u16;

/// 0x4f94a0, 0x42ea60: names and texts in turn. A name ends at a space, a text at the line's end; blank lines and
/// `//` lines do not count. A name with nothing behind it takes the next line as its text.
fn language_entries(units: &[u16]) -> Vec<(String, String)> {
    let mut at = 0;
    let mut next = |is_name: bool| {
        let mut out: Vec<u16> = Vec::new();
        let mut comment = false;
        while let Some(&c) = units.get(at) {
            if c == SPACE && !out.is_empty() && !is_name {
                out.push(c);
                at += 1;
            } else if matches!(c, LF | CR | SPACE) {
                if comment && c != SPACE {
                    comment = false;
                    out.clear();
                }
                at += 1;
                if units.get(at) == Some(&LF) {
                    at += 1;
                }
                if !out.is_empty() && !comment {
                    break;
                }
            } else {
                out.push(c);
                at += 1;
                comment |= out == [SLASH, SLASH];
            }
        }
        (!out.is_empty()).then(|| String::from_utf16_lossy(&out))
    };
    std::iter::from_fn(|| Some((next(true)?, next(false)?))).collect()
}

/// The plugin's reader (0x100031e0): a line is `NAME text`.
fn addon_entries(units: &[u16]) -> Vec<(String, String)> {
    let blank = |c: &u16| matches!(*c, SPACE | TAB | CR);
    let units = units.split(|&c| c == 0).next().unwrap_or(&[]);
    let line = |l: &[u16]| {
        let start = l.iter().position(|c| !matches!(*c, SPACE | TAB))?;
        let end = l.iter().rposition(|c| !blank(c))? + 1;
        let l = l.get(start..end).filter(|l| !l.starts_with(&[SLASH, SLASH]))?;
        let split = l.iter().position(|c| matches!(*c, SPACE | TAB)).unwrap_or(l.len());
        let text = l[split..].iter().position(|c| !matches!(*c, SPACE | TAB));
        let text = text.map_or(&[][..], |n| &l[split + n..]);
        Some((String::from_utf16_lossy(&l[..split]), String::from_utf16_lossy(text)))
    };
    units.split(|&c| c == LF).filter_map(line).collect()
}
