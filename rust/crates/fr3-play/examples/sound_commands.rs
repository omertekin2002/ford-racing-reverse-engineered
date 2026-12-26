//! Plays a script of `fr3-play capture` and writes the calls to the sound buffers, for `scripts/reference/probes/audio-effects_mix.py`, which mixes them with
//! Windows' dsound.dll, and for the test `audio-effects_mix` of fr3-audio, which compares the port's sum with that.
//!
//! ```sh
//! sound_commands SCRIPT OUT [FROM [TO]]      # passes with these ticks of the race are kept, and the calls before them without their time
//! ```
//!
//! OUT: for each pass 255 and its time in seconds as f64, then its calls as `fr3_audio::original::remote` writes them.

use std::cell::RefCell;
use std::rc::Rc;

use fr3_audio::original::record::Call;
use fr3_audio::original::remote;
use fr3_play::capture::{self, Draw, Script};
use fr3_play::files::GameFiles;
use fr3_play::gameflow::Game;
use fr3_play::gameflow::saves::SaveFile;
use fr3_vfs::DirVfs;

#[path = "../tests/sounds/mod.rs"]
mod sounds;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [script, out, rest @ ..] = &a[..] else {
        eprintln!("sound_commands SCRIPT OUT [FROM [TO]]");
        std::process::exit(2);
    };
    let limit = |i: usize, otherwise| rest.get(i).map_or(otherwise, |t| t.parse::<u64>().expect("a number"));
    let (from, to) = (limit(0, 0), limit(1, u64::MAX));
    let text = std::fs::read_to_string(script).expect("the script");
    let folder = std::path::PathBuf::from(format!("{out}.d"));
    std::fs::create_dir_all(&folder).expect("a folder");
    let mut files = GameFiles::from_vfs(DirVfs::open("../game").expect("the game"));
    sounds::quick_race(&mut files, &text);
    let bytes = Rc::new(RefCell::new(Vec::new()));
    let kept = bytes.clone();
    let (mut begun, mut records) = (false, false);
    let watch = Box::new(move |game: &Game| {
        if !records {
            game.sound().record(true);
            records = true;
        }
        let mut bytes = kept.borrow_mut();
        let ticks = game.world().map_or(0, |w| w.ticks);
        let inside = game.world().is_some() && (from..to).contains(&ticks);
        if inside || !begun {
            if inside && !begun {
                begun = true;
                // what was before belongs to the first pass
                let before = std::mem::take(&mut *bytes);
                bytes.push(255);
                bytes.extend(game.host().now().to_le_bytes());
                bytes.extend(before);
            } else if begun {
                bytes.push(255);
                bytes.extend(game.host().now().to_le_bytes());
            }
            for call in game.sound().take_record() {
                let Call::Buffer(command) = call else { continue };
                if matches!(command, fr3_audio::original::device::Command::Clear) && !begun {
                    bytes.clear();
                }
                remote::write(&command, &mut bytes);
            }
        }
    });
    let script = Script {
        files,
        saves: Box::new(SaveFile::at(folder.join("autosave"))),
        text,
        out: folder,
        size: [640, 480],
        refresh_rate: 60,
        intro: false,
        draw: Draw::All,
        sound_rate: 48_000,
        language: 0,
        online: Default::default(),
        live: false,
    };
    capture::run_watched(sounds::card([640, 480]), script, 1, None, Some(watch)).expect("the script runs");
    std::fs::write(out, &*bytes.borrow()).expect("the file can be written");
}
