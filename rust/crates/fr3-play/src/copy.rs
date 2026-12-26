//! What the original has to do with Windows before and beside the game (0x408ec0, 0x409700): only one copy runs, and the screen stays on.

use std::fs::File;

/// The title of the window (0x5447a0).
pub const TITLE: &str = "FR3";

/// The only copy that runs, as long as this lives. The original has a mutex named `RAZORWORKS-FR3` for it.
#[derive(Debug)]
pub struct Only {
    _lock: Option<File>,
}

impl Only {
    /// `None` when another copy runs. Where no file can be made nobody knows of the others.
    pub fn claim(name: &str) -> Option<Self> {
        let path = std::env::temp_dir().join(name);
        let file = File::options().create(true).append(true).open(path).ok();
        match file.as_ref().map(File::try_lock) {
            Some(Err(std::fs::TryLockError::WouldBlock)) => None,
            _ => Some(Self { _lock: file }),
        }
    }
}

/// What the second copy says before it ends (0x409d00, table 0x583cac), by language number.
pub fn already_running(language: i32) -> String {
    let text = match language {
        2 => " est déjà ouvert.",
        3 => " wurde bereits gestartet.",
        4 => " è già in esecuzione.",
        5 => " ya se está ejecutando.",
        _ => " is already running.",
    };
    format!("{TITLE}{text}")
}

/// A box of Windows with an exclamation mark and OK, without a title; elsewhere a line on the console.
pub fn say(text: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONEXCLAMATION, MessageBoxW};
        let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: both texts end with 0 and outlive the call
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), [0].as_ptr(), MB_ICONEXCLAMATION) };
    }
    #[cfg(not(windows))]
    eprintln!("{text}");
}

/// Messages go to the console from which the program was started, if there is one: a program with windows does not get it by itself.
pub fn use_console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: takes a number
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}

/// Windows neither starts its screen saver nor switches the screen off while the game has the focus: the original swallows both messages
/// (0x409700: SC_SCREENSAVE, SC_MONITORPOWER). Called from the thread of the window.
pub fn keep_screen_on(on: bool) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState};
        // SAFETY: takes a number
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | if on { ES_DISPLAY_REQUIRED } else { 0 }) };
    }
    #[cfg(not(windows))]
    let _ = on;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_sees_the_first() {
        let name = format!("fr3-play-test-{}.lock", std::process::id());
        let first = Only::claim(&name);
        assert!(first.is_some());
        assert!(Only::claim(&name).is_none());
        drop(first);
        assert!(Only::claim(&name).is_some());
        let _ = std::fs::remove_file(std::env::temp_dir().join(name));
    }

    #[test]
    fn says_so_in_the_language_of_the_installation() {
        assert_eq!(already_running(0), "FR3 is already running.");
        assert_eq!(already_running(3), "FR3 wurde bereits gestartet.");
    }
}
