//! The original's reader for tagged text files (`file_asc.c`, 0x42cfc0..0x42d950): every .DAT file and every .UI
//! script goes through it. A tag is a word that a loader asks for; its values follow in any layout. Colons, line ends
//! and indentation mean nothing.

use super::tags::{DATA_TAGS, GENERAL_TAGS, UI_TAGS};
use fr3_base::text::parse_f32;
use std::fmt;

/// Why a file cannot be loaded. The original stops the program at the same places (its assertions are on).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// The file.
    pub file: String,
    /// Line, from 1.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.message)
    }
}

impl std::error::Error for Error {}

/// `Result` of a loader.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What [`Scanner::tag`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    /// A tag of the file's list or of the general list (`TYPE`, `VALUE` ...), in the spelling of the list.
    Name(&'static str),
    /// The tag END, the end of the file, or an unknown word that begins with one of `[ ] = }`.
    End,
    /// A word that is no tag. The scanner stands before it.
    Word,
    /// A digit, `+` or `-`. The scanner stands before it.
    Number,
}

/// The words that are tags in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tags {
    /// Databases (list 2).
    Data,
    /// .UI scripts (list 5).
    Ui,
}

/// Position in a file.
#[derive(Clone, Debug)]
pub struct Scanner<'a> {
    file: &'a str,
    text: &'a [u8],
    at: usize,
    tags: Tags,
}

/// 0x42d040: ends a tag, a word and the whole part of a number. `)` does, `(` does not.
fn is_separator(c: u8) -> bool {
    matches!(
        c,
        b'\t' | b'\n' | b'\r' | b' ' | b')' | b',' | b'.' | b':' | b';' | b'[' | b']'
    )
}

/// 0x42e890: binary search without case.
fn find(list: &[&'static str], word: &[u8]) -> Option<&'static str> {
    let lower = |s: &[u8]| s.to_ascii_lowercase();
    let word = lower(word);
    list.binary_search_by(|t| lower(t.as_bytes()).cmp(&word))
        .ok()
        .map(|i| list[i])
}

impl<'a> Scanner<'a> {
    /// A scanner at the start of a file. `file` is its name for messages.
    pub fn new(file: &'a str, text: &'a [u8], tags: Tags) -> Self {
        Self {
            file,
            text,
            at: 0,
            tags,
        }
    }

    /// An error at the present place.
    pub fn error(&self, message: impl fmt::Display) -> Error {
        let read = &self.text[..self.at.min(self.text.len())];
        Error {
            file: self.file.to_string(),
            line: 1 + read.iter().filter(|&&c| c == b'\n').count(),
            message: message.to_string(),
        }
    }

    /// Number of characters read.
    pub fn position(&self) -> usize {
        self.at
    }

    /// For a tag the loader does not know: the original stops with the same complaint.
    pub fn unexpected<T>(&self, tag: Tag) -> Result<T> {
        Err(self.error(format_args!("unknown tag {tag:?}")))
    }

    /// 0x4019b0 with room for one character: a line end of one or two characters (also `\n\n`) counts as one `\n`, a
    /// single `\r` as itself.
    fn next(&mut self) -> Option<u8> {
        let c = *self.text.get(self.at)?;
        self.at += 1;
        if matches!(c, b'\n' | b'\r') && self.text.get(self.at) == Some(&b'\n') {
            self.at += 1;
            return Some(b'\n');
        }
        Some(c)
    }

    /// 0x401940: one character back.
    fn back(&mut self) {
        self.at = self.at.saturating_sub(1);
    }

    /// 0x4019b0: a line with its end, at most `max` characters.
    pub(crate) fn line(&mut self, max: usize) -> Vec<u8> {
        let mut line = Vec::new();
        while line.len() < max {
            match self.next() {
                Some(c) => {
                    line.push(c);
                    if matches!(c, b'\n' | b'\r') {
                        break;
                    }
                }
                None => break,
            }
        }
        line
    }

    /// 0x42cfc0: goes to the next value. At the end of the file it steps back onto the last character.
    fn skip(&mut self) {
        while let Some(b'\t' | b'\n' | b'\r' | b' ' | b'(' | b')' | b',' | b';' | b'{') = self.next() {}
        self.back();
    }

    /// Characters up to a separator, which is left. The original hangs at the end of the file.
    fn until_separator(&mut self) -> Result<Vec<u8>> {
        let mut word = Vec::new();
        loop {
            match self.next() {
                Some(c) if is_separator(c) => {
                    self.back();
                    return Ok(word);
                }
                Some(c) => word.push(c),
                None => return Err(self.error("the file ends within a value")),
            }
        }
    }

    /// 0x42d0a0: the next tag. Everything before the first letter or number is skipped, `//` comments too.
    pub fn tag(&mut self) -> Tag {
        self.skip();
        let mut last = 0;
        let mut start = None;
        let first = loop {
            let Some(c) = self.next() else {
                return Tag::End;
            };
            if c == b'/' && last == b'/' {
                self.line(255);
            } else if (c.is_ascii_alphabetic() || c == b'!') && last != b'\\' {
                start = Some(self.at - 1);
                break c;
            } else if (c.is_ascii_digit() || matches!(c, b'-' | b'+')) && last != b'\\' {
                self.back();
                return Tag::Number;
            } else if matches!(c, b'[' | b'=' | b'}' | b']') {
                break c;
            }
            last = c;
        };
        let mut word = vec![first];
        if !is_separator(first) {
            loop {
                match self.next() {
                    Some(c) if is_separator(c) => break,
                    Some(c) => word.push(c),
                    // A tag that is cut off by the end of the file does not count.
                    None => return Tag::End,
                }
            }
        }
        let list: &[&str] = match self.tags {
            Tags::Data => &DATA_TAGS,
            Tags::Ui => &UI_TAGS,
        };
        match (find(list, &word).or_else(|| find(&GENERAL_TAGS, &word)), start) {
            (Some("END"), _) | (None, None) => Tag::End,
            (Some(name), _) => Tag::Name(name),
            (None, Some(start)) => {
                self.at = start;
                Tag::Word
            }
        }
    }

    /// 0x42e5a0: goes behind the next tag of this name that has a colon before it (0x42d2a0). Everything else is skipped.
    /// False when END or the end of the file comes first.
    pub fn seek(&mut self, name: &str) -> bool {
        loop {
            self.skip();
            while !matches!(self.next(), Some(b':') | None) {}
            self.back();
            match self.tag() {
                Tag::Name(n) if n == name => return true,
                Tag::End => return false,
                _ => {}
            }
        }
    }

    /// 0x42d350: the next tag, without moving.
    pub fn peek_tag(&self) -> Tag {
        self.clone().tag()
    }

    /// Reads a tag that must be there. (The original does not look which one it is.)
    pub fn skip_tag(&mut self) {
        self.tag();
    }

    /// 0x42d380: a whole number. What is no digit ends it; a word is 0.
    pub fn int(&mut self) -> Result<i32> {
        self.skip();
        let word = self.until_separator()?;
        Ok(atoi(&word))
    }

    /// 0x42d380, as the truth value of a flag.
    pub fn flag(&mut self) -> Result<bool> {
        self.int().map(|v| v != 0)
    }

    /// 0x42d430: a number with the original's rounding errors. It is searched from here, even behind other words.
    pub fn float(&mut self) -> Result<f32> {
        self.skip();
        let ends = |s: &Self| s.error("the file ends within a number");
        loop {
            match self.next() {
                Some(c) if c.is_ascii_digit() || c == b'-' => break,
                Some(_) => {}
                None => return Err(ends(self)),
            }
        }
        self.back();
        let start = self.at;
        self.until_separator()?;
        if self.text.get(self.at) == Some(&b'.') {
            self.at += 1;
            if self.at == self.text.len() {
                return Err(ends(self));
            }
            loop {
                match self.next() {
                    Some(c) if c.is_ascii_digit() => {}
                    // A separator is left for the next value, any other character is lost: the `f` of `1.0f`.
                    Some(c) if is_separator(c) => {
                        self.back();
                        break;
                    }
                    Some(_) | None => break,
                }
            }
        }
        Ok(parse_f32(&self.text[start..self.at]))
    }

    /// `N` numbers in a row.
    pub fn floats<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut v = [0.0; N];
        for x in &mut v {
            *x = self.float()?;
        }
        Ok(v)
    }

    /// 0x42d7b0: a word of at most `max` characters, or a text in quotes, which may not contain a line end. The end of the
    /// file ends a word too, but not a text in quotes.
    pub fn word(&mut self, max: usize) -> Result<String> {
        self.skip();
        let mut c = self.next().unwrap_or(0);
        let mut word = Vec::new();
        let quoted = c == b'"';
        if quoted {
            c = self.next().ok_or_else(|| self.error("unfinished string"))?;
        }
        while word.len() < max {
            word.push(c);
            c = self.next().unwrap_or(0);
            if quoted && matches!(c, b'\n' | 0) {
                return Err(self.error("unfinished string"));
            }
            if (quoted && c == b'"') || (!quoted && is_separator(c)) {
                self.back();
                break;
            }
        }
        Ok(text_of(&word))
    }

    /// 0x42d650: the rest of the line, or a text in quotes. `size` is the original's buffer, one more than the longest text.
    pub fn text(&mut self, size: usize) -> Result<String> {
        self.skip();
        match self.next() {
            Some(b'"') => {
                let mut word = Vec::new();
                loop {
                    match self.next() {
                        Some(b'"') => return Ok(text_of(&word)),
                        Some(b'\n' | 0) | None => return Err(self.error("unfinished string")),
                        Some(c) => word.push(c),
                    }
                }
            }
            _ => {
                self.back();
                let mut line = self.line(size - 2);
                if let Some(end) = line.iter().position(|c| matches!(c, b'\n' | b'\r')) {
                    line.truncate(end);
                }
                Ok(text_of(&line))
            }
        }
    }

    /// 0x42d950: the place of a word in a list, without regard to case.
    pub fn choice(&mut self, list: &[&str]) -> Result<i32> {
        self.skip();
        let word = text_of(&self.until_separator()?);
        list.iter()
            .position(|n| !word.is_empty() && n.eq_ignore_ascii_case(&word))
            .map(|i| i as i32)
            .ok_or_else(|| self.error(format_args!("unrecognised word {word:?}")))
    }
}

/// 0x533e60: the C library's `atoi`.
fn atoi(word: &[u8]) -> i32 {
    let (negative, digits) = match word {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, word),
    };
    let v = digits
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .fold(0i32, |v, c| v.wrapping_mul(10).wrapping_add(i32::from(c - b'0')));
    if negative { v.wrapping_neg() } else { v }
}

/// Text of the files: one byte is one character; a zero byte ends it.
fn text_of(bytes: &[u8]) -> String {
    bytes.iter().take_while(|&&c| c != 0).map(|&c| c as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(text: &str) -> Scanner<'_> {
        Scanner::new("test", text.as_bytes(), Tags::Data)
    }

    #[test]
    fn the_lists_are_sorted_for_the_search() {
        for list in [&DATA_TAGS[..], &UI_TAGS[..], &GENERAL_TAGS[..]] {
            for tag in list {
                assert_eq!(find(list, tag.as_bytes()), Some(*tag));
            }
        }
    }

    #[test]
    fn tags_need_no_colon_and_no_line() {
        let mut s = data("// :CAR no\r\n:car Ford_1 TRACK\t\"A b\" foo 12 :VALUE :END");
        assert_eq!(s.tag(), Tag::Name("CAR"));
        assert_eq!(s.word(64).unwrap(), "Ford_1");
        assert_eq!(s.tag(), Tag::Name("TRACK"));
        assert_eq!(s.word(64).unwrap(), "A b");
        assert_eq!(s.tag(), Tag::Word);
        assert_eq!(s.word(64).unwrap(), "foo");
        assert_eq!(s.tag(), Tag::Number);
        assert_eq!(s.int().unwrap(), 12);
        assert_eq!(s.tag(), Tag::Name("VALUE"));
        assert_eq!(s.tag(), Tag::End);
    }

    #[test]
    fn numbers() {
        let mut s = data("85.0f, .5 -1.75 (x 3) 7/2 ");
        assert_eq!(s.floats::<2>().unwrap(), [85.0, 5.0]);
        assert_eq!(s.float().unwrap().to_bits(), 0xbfdf_ffff);
        assert_eq!(s.float().unwrap(), 3.0);
        assert_eq!(s.int().unwrap(), 7);
        assert!(s.float().is_err());
    }
}
