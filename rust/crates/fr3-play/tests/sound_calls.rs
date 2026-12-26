//! Every call that has to do with sound, against the running original: menus, countdown, races of all modes, pause, results, replay, split screen.
//!
//! `scripts/reference/probes/sound_calls.py` played the scripts in the original and wrote down a hash of the calls of each pass of its main loop:
//! which of the buffers play, stop, change volume, side, frequency and reverb, one-shots and their places, interface sounds, lines of the
//! announcer, music, volumes, balances and pauses, in their order. Here the port plays the same scripts and must call the same in every pass.
#![cfg(not(target_arch = "wasm32"))]

mod sounds;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use fr3_play::capture::{self, Draw, Script};
use fr3_play::files::GameFiles;
use fr3_play::gameflow::Game;
use fr3_play::gameflow::saves::SaveFile;
use fr3_vfs::DirVfs;
use serde_json::Value;

fn data(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/{name}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// Plays a script with the driver of the script `quick` of the gameflow tests.
fn compare(name: &str) {
    let Some(game) = sounds::game() else { return };
    let wanted = data(&format!("sounds_{name}"));
    let text = wanted["script"].as_str().unwrap();
    let passes: Vec<u16> = (wanted["passes"].as_str().unwrap().as_bytes())
        .chunks(4)
        .map(|h| u16::from_str_radix(std::str::from_utf8(h).unwrap(), 16).unwrap())
        .collect();
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sounds_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("autosave"), sounds::saved(&data("gameflow_quick"))).unwrap();
    let mut files = GameFiles::from_vfs(DirVfs::open(&game).unwrap());
    sounds::quick_race(&mut files, text);
    let size = [640, 480];
    let script = Script {
        files,
        saves: Box::new(SaveFile::at(out.join("autosave"))),
        text: text.to_owned(),
        out: out.clone(),
        size,
        refresh_rate: 60,
        intro: false,
        draw: Draw::All,
        sound_rate: 48_000,
        language: 0,
        online: Default::default(),
        live: false,
    };
    let compared = Rc::new(RefCell::new(0));
    let count = compared.clone();
    let total = passes.len();
    let mut port = sounds::Port::default();
    let mut names = HashMap::new();
    let of = name.to_owned();
    let watch = Box::new(move |game: &Game| {
        let mut n = count.borrow_mut();
        if *n == 0 {
            game.sound().record(true);
        }
        let old = std::mem::replace(&mut names, sounds::names(game, |_| None));
        let lines = port.calls(&game.sound().take_record(), &old, &names);
        if let Some(&want) = passes.get(*n) {
            let tick = game.world().map_or(0, |w| w.ticks);
            assert_eq!(
                sounds::hash(&lines),
                want,
                "{of}: pass {n}, tick {tick}, {:?}, the port calls {lines:#?}",
                game.host().state().status.way()
            );
        }
        *n += 1;
    });
    capture::run_watched(sounds::card(size), script, 1, None, Some(watch)).unwrap();
    assert!(
        compared.borrow().abs_diff(total) <= 1,
        "{compared:?} passes instead of {total}"
    );
    std::fs::remove_dir_all(&out).unwrap();
}

#[test]
fn demo_race_after_the_title_was_left_alone() {
    compare("demo");
}

#[test]
fn pause_its_options_and_a_new_start() {
    compare("pause");
}

#[test]
fn two_players_and_their_results() {
    compare("split");
}

#[test]
fn options_and_every_page_of_them() {
    compare("options");
}

#[test]
fn a_challenge_and_its_rewards() {
    compare("chall");
}

#[test]
fn two_players_who_drive() {
    compare("two");
}
