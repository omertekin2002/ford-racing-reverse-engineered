//! The numbers of the text databases.

use crate::num::{Real, r};

/// 0x42d430: the characters at which a number's integer part ends (0x42d040).
fn is_separator(c: u8) -> bool {
    matches!(
        c,
        b'.' | b',' | b'(' | b')' | b':' | b';' | b'[' | b']' | b' ' | b'\t' | b'\n' | b'\r'
    )
}

/// The text-to-float conversion of all .DAT values (0x42d430), with its rounding errors: `1.75` gives 0x3fdfffff.
///
/// Characters before the first digit or `-` are skipped, including `.` and `+` (`.5` is 5). The integer part ends only
/// at a separator; any other character counts as the digit `c - 48` (`1e3` is 633, there is no exponent). The fraction
/// ends at the first non-digit; its divisor is a 32-bit integer that wraps after nine digits.
pub fn parse_f32(text: &[u8]) -> f32 {
    let mut i = text
        .iter()
        .position(|&c| c.is_ascii_digit() || c == b'-')
        .unwrap_or(text.len());
    let mut sign = 1.0f32;
    if text.get(i) == Some(&b'-') {
        sign = -1.0;
        i += 1;
    }
    let mut v = Real::ZERO;
    while let Some(&c) = text.get(i).filter(|&&c| !is_separator(c)) {
        v = v * 10.0 + Real::int(i32::from(c as i8) - 48);
        i += 1;
    }
    if text.get(i) == Some(&b'.') {
        let mut k = 1i32;
        for &c in text[i + 1..].iter().take_while(|c| c.is_ascii_digit()) {
            k = k.wrapping_mul(10);
            v = v + Real::int(i32::from(c) - 48) / Real::int(k);
        }
    }
    (r(sign) * v).s()
}
