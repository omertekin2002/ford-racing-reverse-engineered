//! What the original reads with the C library's `sscanf`: configurations and effect files.

use super::{Scanner, Tags};

/// The lines of a file as 0x4019b0 gives them with room for 255 characters, without their ends. A longer line comes in pieces,
/// and of two line ends in a row only one counts.
pub(crate) fn lines(text: &[u8]) -> impl Iterator<Item = Vec<u8>> {
    let mut s = Scanner::new("", text, Tags::Data);
    std::iter::from_fn(move || {
        let mut line = s.line(255);
        if line.is_empty() {
            return None;
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        Some(line)
    })
}

fn skip_blanks(text: &[u8]) -> &[u8] {
    let n = text.iter().take_while(|c| matches!(c, b' ' | b'\t'..=b'\r')).count();
    &text[n..]
}

/// `%f` (0x534578): a number after blanks and what follows it. Unlike the databases' own reader it rounds to the nearest
/// `f32`, a half away from zero; zeros have no sign and what is too small for a normal number is 0.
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
    let exact: f64 = std::str::from_utf8(&text[..n]).ok()?.parse().ok()?;
    let size = exact.abs();
    let mut x = size as f32;
    if f64::from(x) < size && f64::from(x.next_up()) - size == size - f64::from(x) {
        x = x.next_up();
    }
    if x < f32::MIN_POSITIVE {
        x = 0.0;
    } else if exact < 0.0 {
        x = -x;
    }
    Some((x, &text[n..]))
}

/// `%d`.
pub(crate) fn scan_i32(text: &[u8]) -> Option<(i32, &[u8])> {
    let text = skip_blanks(text);
    let sign = usize::from(matches!(text.first(), Some(b'-' | b'+')));
    let digits = &text[sign..];
    let n = digits.iter().take_while(|c| c.is_ascii_digit()).count();
    let v = (digits[..n].iter()).fold(0i32, |v, c| v.wrapping_mul(10).wrapping_add(i32::from(c - b'0')));
    let v = if text.first() == Some(&b'-') {
        v.wrapping_neg()
    } else {
        v
    };
    (n > 0).then_some((v, &digits[n..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bits that 0x534578 stored for these texts.
    #[test]
    fn numbers_of_the_c_library() {
        for (text, bits) in [
            ("-0.0", 0),
            ("+3.5", 0x4060_0000),
            ("1.5e-2", 0x3c75_c28f),
            ("16777217", 0x4b80_0001),
            ("16777219", 0x4b80_0002),
            ("33554434.0000001", 0x4c00_0001),
            ("-.5", 0xbf00_0000),
            ("5.", 0x40a0_0000),
            ("1e+", 0x3f80_0000),
            ("1.17549e-39", 0),
            ("3.5e38", 0x7f80_0000),
            ("0x10", 0),
            ("  7", 0x40e0_0000),
            ("32882849", 0x4bfa_e051),
            ("41088002", 0x4c1c_bd01),
        ] {
            assert_eq!(scan_f32(text.as_bytes()).unwrap().0.to_bits(), bits, "{text}");
        }
        for text in ["-", "abc", "inf", "nan", ""] {
            assert_eq!(scan_f32(text.as_bytes()), None);
        }
    }
}
