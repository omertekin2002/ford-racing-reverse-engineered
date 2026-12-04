//! The text grammar every database shares, and the readers the parsers are built from: `readDatabaseText`, the
//! `Directives` cursor and the row, number and field helpers at the top of `databases.ts`. They are public so the
//! later database slices and supplemental readers can use them.

use std::fmt;

use super::Error;
use crate::js_map::JsMap;
use crate::text::to_lower_case;

pub type Pair = [f64; 2];
pub type Vec3 = [f64; 3];
pub type Quad = [f64; 4];
/// Records by their lowercased identifier, in `Map` order. Records keep their original identifiers.
pub type Database<T> = JsMap<String, T>;

/// A line of tokens: a directive's inline values, or a row after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextRow {
    /// 1-based, counting every line of the file.
    pub line: usize,
    pub tokens: Vec<String>,
}

/// A `:TAG` directive (tag uppercased), its inline tokens and the rows up to the next directive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextDirective {
    pub tag: String,
    pub line: usize,
    pub tokens: Vec<String>,
    pub rows: Vec<TextRow>,
}

/// What `readDatabaseText` returns: the rows before the first directive, and the directives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatabaseText {
    pub preamble: Vec<TextRow>,
    pub directives: Vec<TextDirective>,
}

/// JavaScript's `WhiteSpace` and `LineTerminator`, what `trim()` removes and `\s` matches: unlike Rust's
/// `char::is_whitespace`, it includes U+FEFF and leaves out U+0085.
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// JavaScript's `LineTerminator`, which `.` does not match and multiline `^` and `$` match around.
pub fn is_js_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// JavaScript's `String.prototype.trim`.
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_whitespace)
}

/// The length of a `[A-Z_][A-Z0-9_]*` match (case-insensitive, ASCII-only) at the start of `text`, or 0.
fn tag_name_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    match bytes.first() {
        Some(first) if first.is_ascii_alphabetic() || *first == b'_' => {
            1 + bytes[1..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_')
                .count()
        }
        _ => 0,
    }
}

/// `/^:([A-Z_][A-Z0-9_]*)(?=\s|$)/i`, else `/^([A-Z_][A-Z0-9_]*):/i`: the whole match's length and the name.
fn directive_tag(raw: &str) -> Option<(usize, &str)> {
    if let Some(rest) = raw.strip_prefix(':') {
        let len = tag_name_len(rest);
        if len > 0 && rest[len..].chars().next().is_none_or(is_js_whitespace) {
            return Some((len + 1, &rest[..len]));
        }
    }
    let len = tag_name_len(raw);
    (len > 0 && raw[len..].starts_with(':')).then(|| (len + 1, &raw[..len]))
}

/// `/^(BEGIN|END):EFFECT(?:\s*\/\/.*)?$/i`: the directive name the marker stands for.
fn effect_marker(raw: &str) -> Option<&'static str> {
    let starts_with = |prefix: &str| {
        raw.as_bytes()
            .get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix.as_bytes()))
    };
    let (name, rest) = if starts_with("BEGIN:EFFECT") {
        ("BEGIN_EFFECT", &raw[12..])
    } else if starts_with("END:EFFECT") {
        ("END_EFFECT", &raw[10..])
    } else {
        return None;
    };
    if rest.is_empty() {
        return Some(name);
    }
    let comment = rest.trim_start_matches(is_js_whitespace).strip_prefix("//")?;
    (!comment.contains(is_js_line_terminator)).then_some(name)
}

fn is_separator(c: char) -> bool {
    c == ',' || is_js_whitespace(c)
}

/// The tokens of a payload, as the sticky `/[\s,]+|"[^"]*"|[^\s,"]+/y` loop reads them.
fn tokenize(payload: &str, line: usize) -> Result<Vec<String>, Error> {
    let mut tokens = Vec::new();
    let mut cursor = 0;
    while cursor < payload.len() && !payload[cursor..].starts_with("//") {
        let rest = &payload[cursor..];
        if rest.starts_with(is_separator) {
            cursor = payload.len() - rest.trim_start_matches(is_separator).len();
        } else if let Some(quoted) = rest.strip_prefix('"') {
            let Some(close) = quoted.find('"') else {
                return Err(Error::Parse(format!("Line {line}: unterminated quoted value")));
            };
            tokens.push(rest[..close + 2].to_owned());
            cursor += close + 2;
        } else {
            let len = rest.find(|c| is_separator(c) || c == '"').unwrap_or(rest.len());
            let value = &rest[..len];
            cursor += len;
            if let Some(comment) = value.find("//") {
                tokens.push(value[..comment].to_owned());
                break;
            }
            tokens.push(value.to_owned());
        }
    }
    Ok(tokens)
}

/// Reads the shared grammar, like TypeScript's `readDatabaseText`: lines split on `\r?\n` and trimmed, blank and `//`
/// lines skipped, `:TAG`, `TAG:` and `BEGIN:EFFECT`/`END:EFFECT` lines starting directives, other lines with tokens
/// becoming rows of the last directive (or the preamble). `TRACK_TOOL_SCENE_NAME` and `TRACK_TOOL_CREATION_DATE` keep
/// an unquoted payload as one raw token. An unterminated `"` is an error.
pub fn read_database_text(text: &str) -> Result<DatabaseText, Error> {
    let mut result = DatabaseText::default();
    let pieces: Vec<&str> = text.split('\n').collect();
    let last = pieces.len() - 1;
    for (index, &piece) in pieces.iter().enumerate() {
        let line = index + 1;
        let source = if index < last {
            piece.strip_suffix('\r').unwrap_or(piece)
        } else {
            piece
        };
        let raw = js_trim(source);
        if raw.is_empty() || raw.starts_with("//") {
            continue;
        }
        let tag = directive_tag(raw);
        let effect = effect_marker(raw);
        let name = match (effect, tag) {
            (Some(effect), _) => Some(effect.to_owned()),
            (None, Some((_, name))) => Some(name.to_ascii_uppercase()),
            (None, None) => None,
        };
        let payload = match (effect, tag) {
            (Some(_), _) => "",
            (None, Some((len, _))) => js_trim(&raw[len..]),
            (None, None) => raw,
        };
        let raw_description = matches!(
            name.as_deref(),
            Some("TRACK_TOOL_SCENE_NAME" | "TRACK_TOOL_CREATION_DATE")
        );
        let tokens = if raw_description && !payload.is_empty() && !payload.starts_with('"') {
            let description = if name.as_deref() == Some("TRACK_TOOL_SCENE_NAME") && payload.starts_with("//") {
                payload
            } else {
                let before = payload.split("//").next().unwrap_or_default();
                before.trim_end_matches(is_js_whitespace)
            };
            if description.is_empty() {
                Vec::new()
            } else {
                vec![description.to_owned()]
            }
        } else {
            tokenize(payload, line)?
        };
        if let Some(tag) = name {
            result.directives.push(TextDirective {
                tag,
                line,
                tokens,
                rows: Vec::new(),
            });
        } else if !tokens.is_empty() {
            let rows = match result.directives.last_mut() {
                Some(directive) => &mut directive.rows,
                None => &mut result.preamble,
            };
            rows.push(TextRow { line, tokens });
        }
    }
    Ok(result)
}

/// A row or directive the readers can check: TypeScript's `TextRow`, which a `TextDirective` extends.
pub trait Row {
    fn line(&self) -> usize;
    fn tokens(&self) -> &[String];
    /// The directive, when this row is one (TypeScript's `"rows" in row`).
    fn directive(&self) -> Option<&TextDirective> {
        None
    }
}

impl Row for TextRow {
    fn line(&self) -> usize {
        self.line
    }
    fn tokens(&self) -> &[String] {
        &self.tokens
    }
}

impl Row for TextDirective {
    fn line(&self) -> usize {
        self.line
    }
    fn tokens(&self) -> &[String] {
        &self.tokens
    }
    fn directive(&self) -> Option<&TextDirective> {
        Some(self)
    }
}

/// `Line N: <message>`, TypeScript's `fail`.
pub fn fail(row: &(impl Row + ?Sized), message: impl fmt::Display) -> Error {
    Error::Parse(format!("Line {}: {message}", row.line()))
}

/// A JavaScript integer as `String(value)` writes it, for the counts in messages (all below 10²¹, which `String`
/// writes without an exponent, as Rust's shortest round-trip `Display` does).
pub fn js_integer(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        format!("{value}")
    }
}

/// A cursor over the directives, TypeScript's `Directives` class.
#[derive(Clone, Debug)]
pub struct Directives<'a> {
    items: &'a [TextDirective],
    index: usize,
}

impl<'a> Directives<'a> {
    pub fn new(items: &'a [TextDirective]) -> Self {
        Self { items, index: 0 }
    }

    /// The next directive's tag.
    pub fn peek(&self) -> Option<&'a str> {
        self.items.get(self.index).map(|item| item.tag.as_str())
    }

    pub fn done(&self) -> bool {
        self.index == self.items.len()
    }

    /// The next directive, which must be `:expected` when given.
    pub fn take(&mut self, expected: Option<&str>) -> Result<&'a TextDirective, Error> {
        let Some(item) = self.items.get(self.index) else {
            let expected = expected.map(|tag| format!(" (expected :{tag})")).unwrap_or_default();
            return Err(Error::Parse(format!("Unexpected end of file{expected}")));
        };
        if let Some(expected) = expected
            && item.tag != expected
        {
            return Err(fail(item, format_args!("expected :{expected}, got :{}", item.tag)));
        }
        self.index += 1;
        Ok(item)
    }

    /// Takes the `:END` marker (when `terminator`), then requires the end of the directives.
    pub fn end(&mut self, terminator: bool) -> Result<(), Error> {
        if terminator {
            mark(self.take(Some("END"))?)?;
        }
        if !self.done() {
            return Err(fail(self.take(None)?, "unexpected directive after terminator"));
        }
        Ok(())
    }
}

/// Reads `text` and requires it to start with a directive, TypeScript's `tagged` (whose `Directives` the caller
/// makes with [`Directives::new`] over the result's directives).
pub fn tagged(text: &str) -> Result<DatabaseText, Error> {
    let read = read_database_text(text)?;
    if let Some(row) = read.preamble.first() {
        return Err(fail(row, "expected a directive"));
    }
    Ok(read)
}

/// Requires `count` tokens, and no rows when `row` is a directive.
pub fn arity(row: &(impl Row + ?Sized), count: usize) -> Result<(), Error> {
    if let Some(directive) = row.directive() {
        inline(directive)?;
    }
    token_arity(row, count)
}

pub fn token_arity(row: &(impl Row + ?Sized), count: usize) -> Result<(), Error> {
    let len = row.tokens().len();
    if len != count {
        return Err(fail(row, format_args!("expected {count} values, got {len}")));
    }
    Ok(())
}

/// Requires a directive to have no rows.
pub fn inline(row: &TextDirective) -> Result<&TextDirective, Error> {
    if let Some(first) = row.rows.first() {
        return Err(fail(first, format_args!("unexpected row after :{}", row.tag)));
    }
    Ok(row)
}

/// Requires a directive to have no rows and no tokens.
pub fn mark(row: &TextDirective) -> Result<(), Error> {
    arity(inline(row)?, 0)
}

fn token(row: &(impl Row + ?Sized), index: usize) -> &str {
    row.tokens().get(index).map_or("", String::as_str)
}

fn digits(text: &[u8]) -> usize {
    text.iter().take_while(|c| c.is_ascii_digit()).count()
}

/// `/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i`.
fn is_decimal(token: &str) -> bool {
    let bytes = token.as_bytes();
    let mut at = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let whole = digits(&bytes[at..]);
    at += whole;
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        let fraction = digits(&bytes[at..]);
        if whole == 0 && fraction == 0 {
            return false;
        }
        at += fraction;
    } else if whole == 0 {
        return false;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        at += usize::from(matches!(bytes.get(at), Some(b'+' | b'-')));
        let exponent = digits(&bytes[at..]);
        if exponent == 0 {
            return false;
        }
        at += exponent;
    }
    at == bytes.len()
}

/// A finite decimal token as `Number(token)` reads it.
pub fn real(row: &(impl Row + ?Sized), index: usize) -> Result<f64, Error> {
    let token = token(row, index);
    match is_decimal(token).then(|| token.parse::<f64>()) {
        Some(Ok(value)) if value.is_finite() => Ok(value),
        _ => Err(fail(row, format_args!("invalid real number \"{token}\""))),
    }
}

/// `Number.MAX_SAFE_INTEGER`.
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// A `[+-]?\d+` token whose `Number` is a safe integer (`-0` included).
pub fn integer(row: &(impl Row + ?Sized), index: usize) -> Result<f64, Error> {
    let token = token(row, index);
    let unsigned = token.strip_prefix(['+', '-']).unwrap_or(token);
    let valid = !unsigned.is_empty() && unsigned.bytes().all(|c| c.is_ascii_digit());
    match valid.then(|| token.parse::<f64>()) {
        Some(Ok(value)) if value.abs() <= MAX_SAFE_INTEGER => Ok(value),
        _ => Err(fail(row, format_args!("invalid integer \"{token}\""))),
    }
}

/// A row's single non-negative integer, TypeScript's `countValue`.
pub fn count_value(row: &(impl Row + ?Sized)) -> Result<f64, Error> {
    token_arity(row, 1)?;
    let count = integer(row, 0)?;
    if count < 0.0 {
        return Err(fail(row, "negative count"));
    }
    Ok(count)
}

/// A `/^[\w.-]+$/` token (ASCII).
pub fn identifier(row: &(impl Row + ?Sized), index: usize) -> Result<String, Error> {
    let value = token(row, index);
    if value.is_empty()
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
    {
        return Err(fail(row, format_args!("invalid identifier \"{value}\"")));
    }
    Ok(value.to_owned())
}

/// A `"`-quoted token, without its quotes.
pub fn quoted(row: &(impl Row + ?Sized), index: usize) -> Result<String, Error> {
    match row.tokens().get(index) {
        Some(value) if value.starts_with('"') => Ok(value
            .get(1..value.len().saturating_sub(1))
            .unwrap_or_default()
            .to_owned()),
        _ => Err(fail(row, "expected a quoted value")),
    }
}

/// An integer that must be 0 or 1.
pub fn flag(row: &(impl Row + ?Sized), index: usize) -> Result<bool, Error> {
    let value = integer(row, index)?;
    if value != 0.0 && value != 1.0 {
        return Err(fail(row, "expected flag 0 or 1"));
    }
    Ok(value == 1.0)
}

/// A real number that may end in one `f` or `F`, as C writes floats (TypeScript's `suffixedReal`).
pub fn suffixed_real(row: &(impl Row + ?Sized), index: usize) -> Result<f64, Error> {
    let token = token(row, index);
    let value = token.strip_suffix(['f', 'F']).unwrap_or(token);
    real(
        &TextRow {
            line: row.line(),
            tokens: vec![value.to_owned()],
        },
        0,
    )
}

/// One real number (TypeScript's `scalar`).
pub fn scalar(row: &(impl Row + ?Sized)) -> Result<f64, Error> {
    arity(row, 1)?;
    real(row, 0)
}

/// One integer (TypeScript's `whole`).
pub fn whole(row: &(impl Row + ?Sized)) -> Result<f64, Error> {
    arity(row, 1)?;
    integer(row, 0)
}

/// One identifier.
pub fn id(row: &(impl Row + ?Sized)) -> Result<String, Error> {
    arity(row, 1)?;
    identifier(row, 0)
}

/// One quoted value.
pub fn label(row: &(impl Row + ?Sized)) -> Result<String, Error> {
    arity(row, 1)?;
    quoted(row, 0)
}

/// One flag (TypeScript's `bool`).
pub fn boolean(row: &(impl Row + ?Sized)) -> Result<bool, Error> {
    arity(row, 1)?;
    flag(row, 0)
}

pub fn pair(row: &(impl Row + ?Sized)) -> Result<Pair, Error> {
    arity(row, 2)?;
    Ok([real(row, 0)?, real(row, 1)?])
}

pub fn vec3(row: &(impl Row + ?Sized)) -> Result<Vec3, Error> {
    arity(row, 3)?;
    Ok([real(row, 0)?, real(row, 1)?, real(row, 2)?])
}

pub fn quad(row: &(impl Row + ?Sized)) -> Result<Quad, Error> {
    arity(row, 4)?;
    Ok([real(row, 0)?, real(row, 1)?, real(row, 2)?, real(row, 3)?])
}

/// Requires `count` rows after the directive and parses each.
pub fn rows<T>(
    directive: &TextDirective,
    count: f64,
    parse: impl FnMut(&TextRow) -> Result<T, Error>,
) -> Result<Vec<T>, Error> {
    let len = directive.rows.len();
    if len as f64 != count {
        let message = format!(":{} expected {} rows, got {len}", directive.tag, js_integer(count));
        return Err(fail(directive, message));
    }
    directive.rows.iter().map(parse).collect()
}

/// The directive's tokens followed by its rows' tokens, as one row on the directive's line.
pub fn flattened(directive: &TextDirective) -> TextRow {
    let rows = directive.rows.iter().flat_map(|row| row.tokens.iter());
    TextRow {
        line: directive.line,
        tokens: directive.tokens.iter().chain(rows).cloned().collect(),
    }
}

/// A decoded field, for describing records generically.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldValue<'a> {
    /// A real number or an integer.
    Number(f64),
    Identifier(&'a str),
    Flag(bool),
    /// A pair, vector or colour.
    Numbers(&'a [f64]),
    Curve(&'a [Pair]),
}

/// A TypeScript `FieldSchema` and the partial record it fills: one optional field per tag.
pub trait Schema: Default {
    /// The tags, in the schema's key order (the order `Missing :TAG` checks them in).
    const TAGS: &'static [&'static str];
    /// Decodes `directive` into its field, or fails with `unexpected :TAG` (TypeScript's `field`).
    fn set(&mut self, directive: &TextDirective) -> Result<(), Error>;
    /// Whether the field for `tag` is set.
    fn has(&self, tag: &str) -> bool;
    /// Each tag with its value, in [`Schema::TAGS`] order.
    fn values(&self) -> Vec<(&'static str, Option<FieldValue<'_>>)>;
}

/// Reads fields until a directive in `until` (or the end), rejecting duplicates, then requires every field not in
/// `optional`: TypeScript's `fields`.
pub fn fields<S: Schema>(input: &mut Directives<'_>, until: &[&str], optional: &[&str]) -> Result<S, Error> {
    let mut result = S::default();
    while let Some(tag) = input.peek().filter(|tag| !until.contains(tag)) {
        let directive = input.take(None)?;
        if result.has(tag) {
            return Err(fail(directive, format_args!("duplicate :{tag}")));
        }
        result.set(directive)?;
    }
    if let Some(key) = S::TAGS.iter().find(|key| !optional.contains(key) && !result.has(key)) {
        return Err(Error::Parse(format!("Missing :{key}")));
    }
    Ok(result)
}

/// Reads records opened by `:opener <name>` (the name read by `name_reader`) up to `:END` and the end of the file,
/// keyed by the name as JavaScript's `toLowerCase` lowers it. A repeated name is an error unless `allow_duplicate`,
/// which keeps the first record (after still parsing the later one). `parse` gets the name, the records so far (for
/// parents) and the cursor.
pub fn records_with<T>(
    input: &mut Directives<'_>,
    opener: &str,
    name_reader: impl Fn(&TextDirective) -> Result<String, Error>,
    allow_duplicate: bool,
    mut parse: impl FnMut(&str, &Database<T>, &mut Directives<'_>) -> Result<T, Error>,
) -> Result<Database<T>, Error> {
    let mut result = Database::new();
    while input.peek() != Some("END") {
        let start = input.take(Some(opener))?;
        let name = name_reader(inline(start)?)?;
        // Identifiers are ASCII, but `TRACKS.DAT` names its records with quoted labels, which need not be.
        let key = to_lower_case(&name);
        if !allow_duplicate && result.contains_key(&key) {
            return Err(fail(start, format_args!("duplicate record \"{name}\"")));
        }
        let parsed = parse(&name, &result, input)?;
        if !result.contains_key(&key) {
            result.set(key, parsed);
        }
    }
    input.end(true)?;
    Ok(result)
}

/// [`records_with`] with each record named by an identifier, TypeScript's `records` with its default reader.
pub fn records<T>(
    input: &mut Directives<'_>,
    opener: &str,
    allow_duplicate: bool,
    parse: impl FnMut(&str, &Database<T>, &mut Directives<'_>) -> Result<T, Error>,
) -> Result<Database<T>, Error> {
    records_with(input, opener, id, allow_duplicate, parse)
}

/// The record a directive's identifier names among those declared earlier, TypeScript's `parent`.
pub fn parent<'a, T>(directive: &TextDirective, previous: &'a Database<T>) -> Result<&'a T, Error> {
    let name = id(inline(directive)?)?;
    previous
        .get(&name.to_ascii_lowercase())
        .ok_or_else(|| fail(directive, format_args!("parent \"{name}\" must be declared earlier")))
}
