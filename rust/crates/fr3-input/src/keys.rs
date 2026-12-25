//! DirectInput key numbers and the names that the mapping page shows for them.

/// Escape.
pub const ESCAPE: u8 = 0x01;
/// Backspace.
pub const BACKSPACE: u8 = 0x0e;
/// Return.
pub const RETURN: u8 = 0x1c;
/// Left Ctrl, one of the three keys that mute all others.
pub const LEFT_CTRL: u8 = 0x1d;
/// Left Shift.
pub const LEFT_SHIFT: u8 = 0x2a;
/// C.
pub const C: u8 = 0x2e;
/// B.
pub const B: u8 = 0x30;
/// Left Alt.
pub const LEFT_ALT: u8 = 0x38;
/// F1.
pub const F1: u8 = 0x3b;
/// F2.
pub const F2: u8 = 0x3c;
/// Cursor up.
pub const UP: u8 = 0xc8;
/// Cursor left.
pub const LEFT: u8 = 0xcb;
/// Cursor right.
pub const RIGHT: u8 = 0xcd;
/// Cursor down.
pub const DOWN: u8 = 0xd0;

/// What the mapping page writes for a control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Label {
    /// The same in every language.
    Literal(String),
    /// A text of the language file, by number.
    Text(u16),
}

fn literal(s: &str) -> Label {
    Label::Literal(s.into())
}

/// 0x4ca610: name of a key. `(`, `)`, `/` and `\` for the keys `[`, `]`, `\` and `/` are the original's mistakes, and `???` is Escape.
pub fn key_name(key: i32) -> Label {
    const ROWS: [(i32, &str); 4] = [
        (0x02, "1234567890-="),
        (0x10, "QWERTYUIOP()"),
        (0x1e, "ASDFGHJKL;'`"),
        (0x2b, "/ZXCVBNM,.\\"),
    ];
    for (first, row) in ROWS {
        if let Some(c) = usize::try_from(key - first).ok().and_then(|i| row.get(i..=i)) {
            return literal(c);
        }
    }
    let name = match key {
        0x01 => "???",
        0x0e => return Label::Text(0x416),
        0x0f => return Label::Text(0x426),
        0x1c => return Label::Text(0x422),
        0x1d => return Label::Text(0x41e),
        0x2a => return Label::Text(0x41f),
        0x36 => return Label::Text(0x424),
        0x37 => "*",
        0x38 => return Label::Text(0x414),
        0x39 => return Label::Text(0x425),
        0x3a => return Label::Text(0x417),
        0x3b..=0x44 => return Label::Literal(format!("F{}", key - 0x3a)),
        0x45 => "Numlock",
        0x46 => "Scroll",
        0x47 => "Numpad7",
        0x48 => "Numpad8",
        0x49 => "Numpad9",
        0x4a => "-",
        0x4b => "Numpad4",
        0x4c => "Numpad5",
        0x4d => "Numpad6",
        0x4e => "+",
        0x4f => "Numpad1",
        0x50 => "Numpad2",
        0x51 => "Numpad3",
        0x52 => "Numpad0",
        0x53 => "DECIMAL",
        0x56 => "OEM_102",
        0x57 => "F11",
        0x58 => "F12",
        0x64 => "F13",
        0x65 => "F14",
        0x66 => "F15",
        0x70 => "KANA",
        0x73 => "ABNT_C1",
        0x79 => "CONVERT",
        0x7b => "NOCONVERT",
        0x7d => "YEN",
        0x7e => "ABNT_C2",
        0x91 => "@",
        0x92 => ":",
        0x93 => "_",
        0x94 => "KANJI",
        0x95 => "STOP",
        0x96 => "AX",
        0x97 => "UNLABELED",
        0x9c => "NUMPADENTER",
        0x9d => return Label::Text(0x423),
        0xb3 => "NUMPADCOMMA",
        0xb5 => "DIVIDE",
        0xb8 => return Label::Text(0x415),
        0xc7 => return Label::Text(0x41b),
        0xc8 => return Label::Text(0x42a),
        0xc9 => return Label::Text(0x421),
        0xcb => return Label::Text(0x42c),
        0xcd => return Label::Text(0x42d),
        0xcf => return Label::Text(0x419),
        0xd0 => return Label::Text(0x42b),
        0xd1 => return Label::Text(0x420),
        0xd2 => return Label::Text(0x41c),
        0xd3 => return Label::Text(0x418),
        0xdb => "LWIN",
        0xdc => "RWIN",
        0xdd => "APPS",
        _ => "?",
    };
    literal(name)
}

/// 0x4cb150: name of a control of a pad. `value`: the angle of a POV.
pub fn pad_name(control: i32, number: i32, value: f32) -> Label {
    match control {
        0..=5 => Label::Text(0xd2 + control as u16),
        6 | 7 => Label::Text(0x473 + (control - 6) as u16),
        8 => Label::Literal(format!("POV {}", fr3_base::r(value).to_i32())),
        _ => Label::Literal(format!("BUTTON {}", number + 1)),
    }
}
