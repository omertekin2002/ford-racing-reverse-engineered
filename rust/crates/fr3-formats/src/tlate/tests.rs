//! Synthetic tables: the BOM check, line splitting and counting, `Map` order for repeated keys, lookups, and
//! decoding malformed UTF-16 the way `TextDecoder` does.

use super::*;

/// A table with a BOM, from UTF-16 code units (which may be unpaired surrogates).
fn table_units(units: &[u16]) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xfe];
    bytes.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    bytes
}

fn table(text: &str) -> Vec<u8> {
    table_units(&text.encode_utf16().collect::<Vec<_>>())
}

fn entries(table: &TranslationTable) -> Vec<(&str, &str)> {
    table
        .entries
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect()
}

#[test]
fn tables_without_a_utf16le_bom_are_rejected() {
    for bytes in [&[][..], &[0xff], &[0xfe, 0xff, 0x41, 0], &[0xef, 0xbb, 0xbf, 0x41]] {
        assert_eq!(
            parse_translation_table(bytes).unwrap_err().to_string(),
            "TLATE file missing UTF-16LE BOM (FF FE)"
        );
    }
    let empty = parse_translation_table(&[0xff, 0xfe]).unwrap();
    assert_eq!((empty.line_count, empty.entries.len()), (0, 0));
}

#[test]
fn lines_are_counted_and_split_into_keys_and_values() {
    let text = "// header\r\n\r\n   \r\nTITLE Ford~Racing|3\r\n  INDENTED  two  spaces\r\nNOVALUE\r\nEMPTY \r\n";
    let parsed = parse_translation_table(&table(text)).unwrap();
    assert_eq!((parsed.line_count, parsed.comment_lines, parsed.blank_lines), (7, 1, 2));
    assert_eq!(
        entries(&parsed),
        [
            ("TITLE", "Ford~Racing|3"),
            ("INDENTED", " two  spaces"),
            ("NOVALUE", ""),
            ("EMPTY", ""),
        ]
    );
}

#[test]
fn lf_only_endings_split_too_and_a_lone_cr_stays_in_its_line() {
    let parsed = parse_translation_table(&table("A one\nB two\r\nC three\rstill C\n\nD four\r")).unwrap();
    assert_eq!(
        entries(&parsed),
        [("A", "one"), ("B", "two"), ("C", "three\rstill C"), ("D", "four\r")]
    );
    // Only one trailing empty line is dropped.
    let parsed = parse_translation_table(&table("A one\n\n")).unwrap();
    assert_eq!((parsed.line_count, parsed.blank_lines), (2, 1));
}

#[test]
fn a_repeated_key_keeps_its_first_position_and_takes_its_last_value() {
    let parsed = parse_translation_table(&table("Go first\r\nStop halt\r\nGO second\r\nGo third\r\n")).unwrap();
    assert_eq!(entries(&parsed), [("Go", "third"), ("Stop", "halt"), ("GO", "second")]);
    let lower: Vec<_> = parsed
        .lower_index
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    // `go` first came from `Go`, but `GO` and then `Go` replaced it.
    assert_eq!(lower, [("go", "Go"), ("stop", "Stop")]);
}

#[test]
fn lookups_try_the_exact_key_then_its_lowercase_and_ignore_empty_and_zero() {
    let parsed = parse_translation_table(&table("Start Go\r\nÉTAPE stage\r\n0 zero\r\nΟΔΟΣ road\r\n")).unwrap();
    assert_eq!(lookup_translation(&parsed, "Start"), Some("Go"));
    assert_eq!(lookup_translation(&parsed, "START"), Some("Go"));
    assert_eq!(lookup_translation(&parsed, "étape"), Some("stage"));
    // Lowercasing a final sigma follows Unicode's context rule, as `toLowerCase` does.
    assert_eq!(parsed.lower_index.get("οδος").map(String::as_str), Some("ΟΔΟΣ"));
    assert_eq!(lookup_translation(&parsed, "οδοσ"), None);
    assert_eq!(lookup_translation(&parsed, "0"), None);
    assert_eq!(lookup_translation(&parsed, ""), None);
    assert_eq!(lookup_translation(&parsed, "missing"), None);
}

#[test]
fn malformed_utf16_decodes_like_textdecoder() {
    // A lone lead surrogate, a lone trail surrogate, and a lead surrogate before a valid pair.
    let units = [
        0x41, 0x20, 0xd800, 0x42, 0x0a, 0x43, 0x20, 0xdc00, 0x0a, 0x44, 0x20, 0xd800, 0xd83d, 0xde00,
    ];
    let parsed = parse_translation_table(&table_units(&units)).unwrap();
    assert_eq!(
        entries(&parsed),
        [("A", "\u{fffd}B"), ("C", "\u{fffd}"), ("D", "\u{fffd}\u{1f600}")]
    );

    // An odd final byte is one more U+FFFD, unless it follows an unpaired lead surrogate.
    let mut odd = table("E x");
    odd.push(0x41);
    assert_eq!(entries(&parse_translation_table(&odd).unwrap()), [("E", "x\u{fffd}")]);
    let mut odd = table_units(&[0x46, 0x20, 0xd800]);
    odd.push(0x41);
    assert_eq!(entries(&parse_translation_table(&odd).unwrap()), [("F", "\u{fffd}")]);

    // `TextDecoder` drops a second byte order mark right after the first, but not a third.
    let parsed = parse_translation_table(&table("\u{feff}\u{feff}G y")).unwrap();
    assert_eq!(entries(&parsed), [("\u{feff}G", "y")]);
}
