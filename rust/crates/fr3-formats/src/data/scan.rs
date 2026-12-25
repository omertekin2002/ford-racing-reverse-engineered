//! What the original reads with the C library's `sscanf`: configurations and effect files.

/// The lines of a file as 0x4019b0 gives them with room for 255 characters, without their ends.
pub(crate) fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split(|&c| c == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l))
}

fn skip_blanks(text: &[u8]) -> &[u8] {
    let n = text.iter().take_while(|c| matches!(c, b' ' | b'\t'..=b'\r')).count();
    &text[n..]
}

/// `%f`: a number after blanks and what follows it. Unlike the databases' own reader it rounds to the nearest `f32`.
pub(crate) fn scan_f32(text: &[u8]) -> Option<(f32, &[u8])> {
    let text = skip_blanks(text);
    let digits = |from: usize| text[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut n = usize::from(matches!(text.first(), Some(b'-' | b'+')));
    let whole = digits(n);
    n += whole;
    let mut part = 0;
    if text.get(n) == Some(&b'.') {
        part = digits(n + 1);
        n += 1 + part;
    }
    if whole + part == 0 {
        return None;
    }
    if matches!(text.get(n), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(text.get(n + 1), Some(b'-' | b'+')));
        let exponent = digits(n + 1 + sign);
        if exponent > 0 {
            n += 1 + sign + exponent;
        }
    }
    let x: f32 = std::str::from_utf8(&text[..n]).ok()?.parse().ok()?;
    Some((x, &text[n..]))
}

/// `%d`.
pub(crate) fn scan_i32(text: &[u8]) -> Option<(i32, &[u8])> {
    let text = skip_blanks(text);
    let sign = usize::from(matches!(text.first(), Some(b'-' | b'+')));
    let n = sign + text[sign..].iter().take_while(|c| c.is_ascii_digit()).count();
    let v = std::str::from_utf8(&text[..n]).ok()?.parse().ok()?;
    Some((v, &text[n..]))
}
