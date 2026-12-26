//! Reader of the .DAT databases with the original's rules for tags, words and numbers (0x42cfc0 .. 0x42d950).

use fr3_base::text;

/// Position in the text of a database.
pub(crate) struct Dat<'a> {
    file: &'a str,
    text: &'a [u8],
    at: usize,
}

/// 0x42d040: ends a tag, a word and the digits of a number. `)` does, `(` does not.
fn is_separator(c: u8) -> bool {
    matches!(
        c,
        b'.' | b',' | b')' | b':' | b';' | b'[' | b']' | b' ' | b'\t' | b'\n' | b'\r'
    )
}

impl<'a> Dat<'a> {
    pub fn new(file: &'a str, text: &'a [u8]) -> Self {
        Self { file, text, at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    /// 0x42cfc0: goes to the next value.
    fn skip(&mut self) {
        while let Some(b'\t' | b'\n' | b'\r' | b' ' | b'(' | b')' | b',' | b';' | b'{') = self.peek() {
            self.at += 1;
        }
    }

    /// Everything up to the next separator, which is not consumed.
    fn until_separator(&mut self) -> &'a [u8] {
        let start = self.at;
        while self.peek().is_some_and(|c| !is_separator(c)) {
            self.at += 1;
        }
        &self.text[start..self.at]
    }

    /// 0x42d0a0: the next tag without its colon; `None` at `:END` and at the end of the file.
    pub fn tag(&mut self) -> Option<&'a str> {
        let mut last = 0;
        while let Some(c) = self.peek() {
            if c == b'/' && last == b'/' {
                // A comment ends with the line, or after 255 characters.
                self.at += 1;
                let rest = &self.text[self.at..];
                let line = &rest[..rest.len().min(255)];
                self.at += line.iter().position(|&c| c == b'\n').map_or(line.len(), |n| n + 1);
            } else if (c.is_ascii_alphabetic() || c == b'!') && last != b'\\' {
                let tag = std::str::from_utf8(self.until_separator()).unwrap_or("");
                return (!tag.eq_ignore_ascii_case("END")).then_some(tag);
            } else {
                self.at += 1;
            }
            last = c;
        }
        None
    }

    /// 0x42d7b0: a word, or a text in quotes.
    pub fn word(&mut self) -> &'a str {
        self.skip();
        let word = if self.peek() == Some(b'"') {
            self.at += 1;
            let start = self.at;
            while self.peek().is_some_and(|c| c != b'"' && c != b'\n') {
                self.at += 1;
            }
            &self.text[start..self.at]
        } else {
            self.until_separator()
        };
        std::str::from_utf8(word).unwrap_or("")
    }

    /// 0x42d380.
    pub fn int(&mut self) -> i32 {
        self.skip();
        let word = self.until_separator();
        let (sign, digits) = match word {
            [b'-', rest @ ..] => (-1, rest),
            [b'+', rest @ ..] => (1, rest),
            _ => (1, word),
        };
        digits
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .fold(0i32, |v, c| v.wrapping_mul(10).wrapping_add(i32::from(c - b'0')))
            .wrapping_mul(sign)
    }

    /// 0x42d430. Finds the next number even behind words and comments.
    pub fn float(&mut self) -> f32 {
        while self.peek().is_some_and(|c| !c.is_ascii_digit() && c != b'-') {
            self.at += 1;
        }
        let start = self.at;
        self.until_separator();
        if self.peek() == Some(b'.') {
            self.at += 1;
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.at += 1;
            }
            let end = self.at;
            // The first character that is no digit is consumed: the `f` of `1.0f`.
            if self.peek().is_some_and(|c| !is_separator(c)) {
                self.at += 1;
            }
            return text::parse_f32(&self.text[start..end]);
        }
        text::parse_f32(&self.text[start..self.at])
    }

    /// 0x42d950: the number of a word in a list; its first entry has number 0.
    pub fn choice(&mut self, list: &[&str]) -> Result<i32, String> {
        let word = self.word();
        list.iter()
            .position(|n| n.eq_ignore_ascii_case(word))
            .map(|i| i as i32)
            .ok_or_else(|| self.error(&format!("unknown word {word}")))
    }

    /// A message with the file and line.
    pub fn error(&self, what: &str) -> String {
        let line = 1 + self.text[..self.at].iter().filter(|&&c| c == b'\n').count();
        format!("{}:{line}: {what}", self.file)
    }

    /// For a tag that the original does not know either.
    pub fn unknown<T>(&self, tag: &str) -> Result<T, String> {
        Err(self.error(&format!("unknown tag {tag}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_comments() {
        let mut d = Dat::new(
            "x",
            b"// :NOT 1\r\n:TRACK \"A B\"\r\n:ROW X 85.0f, 0.5f\n-3 // t\n:N 12 :END :Z",
        );
        assert_eq!(d.tag(), Some("TRACK"));
        assert_eq!(d.word(), "A B");
        assert_eq!(d.tag(), Some("ROW"));
        assert_eq!(d.word(), "X");
        assert_eq!((d.float(), d.float(), d.float()), (85.0, 0.5, -3.0));
        assert_eq!(d.tag(), Some("N"));
        assert_eq!(d.int(), 12);
        assert_eq!(d.tag(), None);
    }
}
