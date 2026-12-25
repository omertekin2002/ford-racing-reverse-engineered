//! Keys of the window system as DirectInput numbers them, and their names in scripts.

use winit::keyboard::KeyCode;

/// The DirectInput number of a key by its place on the keyboard.
pub fn number(key: KeyCode) -> Option<u8> {
    use KeyCode::*;
    Some(match key {
        Escape => 0x01,
        Digit1 => 0x02,
        Digit2 => 0x03,
        Digit3 => 0x04,
        Digit4 => 0x05,
        Digit5 => 0x06,
        Digit6 => 0x07,
        Digit7 => 0x08,
        Digit8 => 0x09,
        Digit9 => 0x0a,
        Digit0 => 0x0b,
        Minus => 0x0c,
        Equal => 0x0d,
        Backspace => 0x0e,
        Tab => 0x0f,
        KeyQ => 0x10,
        KeyW => 0x11,
        KeyE => 0x12,
        KeyR => 0x13,
        KeyT => 0x14,
        KeyY => 0x15,
        KeyU => 0x16,
        KeyI => 0x17,
        KeyO => 0x18,
        KeyP => 0x19,
        BracketLeft => 0x1a,
        BracketRight => 0x1b,
        Enter => 0x1c,
        ControlLeft => 0x1d,
        KeyA => 0x1e,
        KeyS => 0x1f,
        KeyD => 0x20,
        KeyF => 0x21,
        KeyG => 0x22,
        KeyH => 0x23,
        KeyJ => 0x24,
        KeyK => 0x25,
        KeyL => 0x26,
        Semicolon => 0x27,
        Quote => 0x28,
        Backquote => 0x29,
        ShiftLeft => 0x2a,
        Backslash => 0x2b,
        KeyZ => 0x2c,
        KeyX => 0x2d,
        KeyC => 0x2e,
        KeyV => 0x2f,
        KeyB => 0x30,
        KeyN => 0x31,
        KeyM => 0x32,
        Comma => 0x33,
        Period => 0x34,
        Slash => 0x35,
        ShiftRight => 0x36,
        NumpadMultiply => 0x37,
        AltLeft => 0x38,
        Space => 0x39,
        CapsLock => 0x3a,
        F1 => 0x3b,
        F2 => 0x3c,
        F3 => 0x3d,
        F4 => 0x3e,
        F5 => 0x3f,
        F6 => 0x40,
        F7 => 0x41,
        F8 => 0x42,
        F9 => 0x43,
        F10 => 0x44,
        NumLock => 0x45,
        ScrollLock => 0x46,
        Numpad7 => 0x47,
        Numpad8 => 0x48,
        Numpad9 => 0x49,
        NumpadSubtract => 0x4a,
        Numpad4 => 0x4b,
        Numpad5 => 0x4c,
        Numpad6 => 0x4d,
        NumpadAdd => 0x4e,
        Numpad1 => 0x4f,
        Numpad2 => 0x50,
        Numpad3 => 0x51,
        Numpad0 => 0x52,
        NumpadDecimal => 0x53,
        IntlBackslash => 0x56,
        F11 => 0x57,
        F12 => 0x58,
        F13 => 0x64,
        F14 => 0x65,
        F15 => 0x66,
        KanaMode => 0x70,
        IntlRo => 0x73,
        Convert => 0x79,
        NonConvert => 0x7b,
        IntlYen => 0x7d,
        NumpadEqual => 0x8d,
        MediaTrackPrevious => 0x90,
        MediaTrackNext => 0x99,
        NumpadEnter => 0x9c,
        ControlRight => 0x9d,
        AudioVolumeMute => 0xa0,
        MediaPlayPause => 0xa2,
        MediaStop => 0xa4,
        AudioVolumeDown => 0xae,
        AudioVolumeUp => 0xb0,
        NumpadComma => 0xb3,
        NumpadDivide => 0xb5,
        PrintScreen => 0xb7,
        AltRight => 0xb8,
        Pause => 0xc5,
        Home => 0xc7,
        ArrowUp => 0xc8,
        PageUp => 0xc9,
        ArrowLeft => 0xcb,
        ArrowRight => 0xcd,
        End => 0xcf,
        ArrowDown => 0xd0,
        PageDown => 0xd1,
        Insert => 0xd2,
        Delete => 0xd3,
        SuperLeft => 0xdb,
        SuperRight => 0xdc,
        ContextMenu => 0xdd,
        _ => return None,
    })
}

/// Names of keys in scripts, as `fr3ref.py` takes them (those of X11).
const NAMES: [(&str, u8); 38] = [
    ("Escape", 0x01),
    ("BackSpace", 0x0e),
    ("Tab", 0x0f),
    ("Return", 0x1c),
    ("Control_L", 0x1d),
    ("Shift_L", 0x2a),
    ("Shift_R", 0x36),
    ("Alt_L", 0x38),
    ("space", 0x39),
    ("F1", 0x3b),
    ("F2", 0x3c),
    ("F3", 0x3d),
    ("F4", 0x3e),
    ("F5", 0x3f),
    ("F6", 0x40),
    ("F7", 0x41),
    ("F8", 0x42),
    ("F9", 0x43),
    ("F10", 0x44),
    ("F11", 0x57),
    ("F12", 0x58),
    ("Control_R", 0x9d),
    ("Alt_R", 0xb8),
    ("Up", 0xc8),
    ("Prior", 0xc9),
    ("Left", 0xcb),
    ("Right", 0xcd),
    ("Down", 0xd0),
    ("Next", 0xd1),
    ("minus", 0x0c),
    ("equal", 0x0d),
    ("bracketleft", 0x1a),
    ("bracketright", 0x1b),
    ("comma", 0x33),
    ("period", 0x34),
    ("slash", 0x35),
    ("Home", 0xc7),
    ("End", 0xcf),
];

/// Letters and digits by their DirectInput number.
const ROWS: [(&str, u8); 4] = [
    ("1234567890", 0x02),
    ("qwertyuiop", 0x10),
    ("asdfghjkl", 0x1e),
    ("zxcvbnm", 0x2c),
];

/// A key by its name in a script, and the character that it types.
pub fn by_name(name: &str) -> Option<(u8, Option<char>)> {
    if let Some(&(_, key)) = NAMES.iter().find(|n| n.0 == name) {
        let typed = match name {
            "BackSpace" => Some('\u{8}'),
            "Return" => Some('\r'),
            "space" => Some(' '),
            "minus" => Some('-'),
            "period" => Some('.'),
            _ => None,
        };
        return Some((key, typed));
    }
    let mut letters = name.chars();
    let (letter, None) = (letters.next()?, letters.next()) else {
        return None;
    };
    let low = letter.to_ascii_lowercase();
    let row = |(row, first): &(&str, u8)| row.find(low).map(|i| first + i as u8);
    ROWS.iter().find_map(row).map(|key| (key, Some(letter)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_places_agree() {
        for (name, code) in [
            ("Return", KeyCode::Enter),
            ("Up", KeyCode::ArrowUp),
            ("q", KeyCode::KeyQ),
            ("M", KeyCode::KeyM),
            ("0", KeyCode::Digit0),
        ] {
            assert_eq!(by_name(name).unwrap().0, number(code).unwrap(), "{name}");
        }
        assert!(by_name("nothing").is_none());
    }
}
