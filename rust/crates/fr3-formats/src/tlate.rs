//! The `LANGUAGE/TLATE_*.DAT` translation tables every menu and HUD label is looked up in. Ports
//! `engine/src/formats/tlate.ts`.
//!
//! A table is UTF-16LE text with an `FF FE` byte order mark and CRLF line endings. Each line is blank, a `//`
//! comment, or a key, a space and its value. Values keep the renderer's control characters (`~` a non-breaking space,
//! `|` a line break).
//!
//! Only for the older crates: the original (0x4f94a0) lets a key without a value take the next line, and the plugin adds
//! `ADDON.DAT`. `fr3_career::text` has both, with the text numbers.

use std::fmt;

use crate::js_map::JsMap;

/// A parsed translation table, like TypeScript's `TranslationTable`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslationTable {
    /// Values by key, in the order TypeScript's `Map` holds them: a repeated key keeps its first position and takes
    /// its last value.
    pub entries: JsMap<String, String>,
    /// Each key lowercased (JavaScript's `toLowerCase`, which is Unicode's full lowercase mapping), mapped to the key,
    /// with the same `Map` order.
    pub lower_index: JsMap<String, String>,
    /// Lines in the file, not counting the empty one after a final line break.
    pub line_count: usize,
    pub comment_lines: usize,
    pub blank_lines: usize,
}

/// Why a translation table could not be parsed. The message matches TypeScript's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Error {
    /// The file does not start with `FF FE`.
    MissingBom,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingBom => f.write_str("TLATE file missing UTF-16LE BOM (FF FE)"),
        }
    }
}

impl std::error::Error for Error {}

/// Decodes like WHATWG's `TextDecoder("utf-16le")`: one leading byte order mark is dropped, and each unpaired
/// surrogate, like an odd final byte, becomes U+FFFD (an unpaired lead surrogate followed only by an odd byte becomes
/// a single one).
fn decode_utf16le(bytes: &[u8]) -> String {
    let (units, odd) = bytes.as_chunks::<2>();
    let mut text: String = char::decode_utf16(units.iter().map(|unit| u16::from_le_bytes(*unit)))
        .map(|decoded| decoded.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    let ends_in_lead_surrogate = units
        .last()
        .is_some_and(|unit| (0xd800..0xdc00).contains(&u16::from_le_bytes(*unit)));
    if !odd.is_empty() && !ends_in_lead_surrogate {
        text.push(char::REPLACEMENT_CHARACTER);
    }
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    text
}

/// Parses a translation table, like `parseTranslationTable`.
///
/// Lines split on CRLF or LF (a lone CR stays in the line); leading spaces are trimmed; blank and `//` lines are
/// counted and skipped; the key runs to the first space and the value is the rest of the line.
pub fn parse_translation_table(bytes: &[u8]) -> Result<TranslationTable, Error> {
    let Some(text) = bytes.strip_prefix(&[0xff, 0xfe]) else {
        return Err(Error::MissingBom);
    };
    let text = decode_utf16le(text);
    let mut raw_lines: Vec<&str> = text.split('\n').collect();
    let last = raw_lines.len() - 1;
    // Every line but the last ended in LF, so a CR before it was part of a CRLF.
    for line in &mut raw_lines[..last] {
        *line = line.strip_suffix('\r').unwrap_or(line);
    }
    // A final line break leaves one empty line at the end, as `split` does.
    if raw_lines.last() == Some(&"") {
        raw_lines.pop();
    }

    let mut entries = JsMap::new();
    let mut lower_index = JsMap::new();
    let (mut comment_lines, mut blank_lines) = (0, 0);
    for line in &raw_lines {
        let trimmed = line.trim_start_matches(' ');
        if trimmed.is_empty() {
            blank_lines += 1;
            continue;
        }
        if trimmed.starts_with("//") {
            comment_lines += 1;
            continue;
        }
        let (key, value) = trimmed.split_once(' ').unwrap_or((trimmed, ""));
        entries.set(key.to_owned(), value.to_owned());
        lower_index.set(key.to_lowercase(), key.to_owned());
    }

    Ok(TranslationTable {
        entries,
        lower_index,
        line_count: raw_lines.len(),
        comment_lines,
        blank_lines,
    })
}

/// Looks a key up, like `lookupTranslation`: exactly, then case-insensitively. An empty key and `"0"` find nothing.
pub fn lookup_translation<'t>(table: &'t TranslationTable, key: &str) -> Option<&'t str> {
    if key.is_empty() || key == "0" {
        return None;
    }
    if let Some(value) = table.entries.get(key) {
        return Some(value);
    }
    let canonical = table.lower_index.get(&key.to_lowercase())?;
    table.entries.get(canonical).map(String::as_str)
}

#[cfg(test)]
mod tests;
