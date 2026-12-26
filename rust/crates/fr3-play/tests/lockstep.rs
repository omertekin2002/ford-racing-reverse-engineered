//! The whole game in step with the running original, pass by pass of the main loop: menus, loading, intro, countdown, driving by keys, pause, restart,
//! finish, results, the races after that, and the save file, at 60 and at 144 Hz. `examples/lockstep.rs` compared both live, with every bit
//! of the race; what it saw of the original is here as one number for each pass and one for the race in each pass.
#![cfg(not(target_arch = "wasm32"))]

#[path = "lockstep/mod.rs"]
mod lockstep;
#[path = "sounds/mod.rs"]
mod sounds;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use fr3_audio::original::Off;
use fr3_play::capture::{self, Draw, Script};
use fr3_play::gameflow::Game;
use fr3_play::gameflow::saves::SaveFile;
use fr3_play::host::Force;
use fr3_vfs::unpack_fr3_resource;
use lockstep::{Recording, digest_of_camera, digest_of_numbers, digest_of_world, numbers, race_line};

/// The save file with which the recordings begin.
const START: &[u8] = include_bytes!("data/lockstep_start.bin");

/// Repeats a recording and compares. Only the first difference is told: the others follow from it.
fn repeat(name: &str, file: &[u8]) {
    let Some(game) = sounds::game() else { return };
    let want = Recording::read(file);
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lockstep_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let save = out.join("autosave");
    std::fs::write(&save, unpack_fr3_resource(START).unwrap()).unwrap();
    let last = want.passes.len();
    let size = [640, 480];
    let mut files = lockstep::files(&game);
    if !want.quick.is_empty() {
        sounds::quick_race(&mut files, &want.quick);
    }
    let script = Script {
        files,
        saves: Box::new(SaveFile::at(&save)),
        text: format!("wait passes>={last} timeout=10000"),
        out: out.clone(),
        size,
        refresh_rate: want.hz,
        intro: false,
        draw: Draw::None,
        sound_rate: 0,
        language: 0,
        online: Default::default(),
        live: false,
    };
    let difference = Rc::new(RefCell::new(None));
    let found = difference.clone();
    let (seed, wanted_save) = (want.seed, want.save.clone());
    let (mut pass, mut races, mut raced, mut first_picture) = (0, 0, false, 0);
    let mut cameras = want.cameras.clone().into_iter().peekable();
    let (mut keys, mut ways, mut worlds) = (
        want.keys.clone().into_iter().peekable(),
        want.ways.clone().into_iter().peekable(),
        want.worlds.clone().into_iter().peekable(),
    );
    let watch = Box::new(move |game: &Game| {
        if pass == 0 {
            first_picture = game.host().state().pictures;
        }
        pass += 1;
        let differs = |what: String| {
            let mut found = found.borrow_mut();
            found.get_or_insert(format!("pass {pass}: {what}"));
        };
        if pass > last {
            return;
        }
        let numbers = numbers(game, game.host().state().pictures - first_picture);
        if pass > 1 && digest_of_numbers(&numbers) != want.passes[pass - 1] {
            differs(format!("the program: {numbers:?}"));
        }
        if let Some((_, digest)) = cameras.next_if(|c| c.0 as usize == pass)
            && lockstep::free_camera(game).map(|c| digest_of_camera(&c)) != Some(digest)
        {
            differs("the free camera".to_owned());
        }
        if let Some(world) = game.world() {
            if !raced {
                let line = race_line(world);
                if want.races.get(races) != Some(&line) {
                    differs(format!("race {races}: {line}, not {:?}", want.races.get(races)));
                }
                races += 1;
            }
            if let Some((_, digest)) = worlds.next_if(|w| w.0 as usize == pass)
                && digest != digest_of_world(world)
            {
                differs(format!("the race, tick {}", world.ticks));
            }
        }
        raced = game.world().is_some();
        while let Some((_, key, down)) = keys.next_if(|k| k.0 as usize == pass) {
            game.host().state_mut().key(key, down);
        }
        while let Some((_, laps, speed)) = ways.next_if(|w| w.0 as usize == pass) {
            game.host().state_mut().forced.push(Force::Way(laps, speed));
        }
    });
    let result = capture::run_watched(sounds::card(size), script, seed, Some(Off::Everything), Some(watch));
    let difference = difference.borrow_mut().take();
    assert!(difference.is_none(), "{name}: {}", difference.unwrap());
    result.unwrap();
    let mut saved = std::fs::read(&save).unwrap();
    saved[lockstep::RUBBISH].fill(0);
    let first = saved.iter().zip(&wanted_save).position(|(a, b)| a != b);
    assert!(saved == wanted_save, "{name}: the save file differs at {first:?}");
    let _ = std::fs::remove_dir_all(&out);
}

/// A quick race with countdown skipped, driving, pause, CONTINUE, END RACE, results with the save file, EXIT, and the next quick race with its opponents.
#[test]
fn quick_races_at_60_hz() {
    repeat("race60", include_bytes!("data/lockstep_race60.bin"));
}

/// The same with a display of 144 Hz: ticks of 0.0083 s, and one or two pictures between them.
#[test]
fn quick_races_at_144_hz() {
    repeat("race144", include_bytes!("data/lockstep_race144.bin"));
}

/// The free camera, a replay that is left from its pause menu, one that ends by itself, RETRY, at 75 Hz: ticks of 0.0133 s, now and then two in a picture.
#[test]
fn free_camera_and_replays_at_75_hz() {
    repeat("replay75", include_bytes!("data/lockstep_replay75.bin"));
}

/// DUEL over two finishing lines: cars leave and others come, and none of them smokes before the picture has shown it.
#[test]
fn a_duel_at_60_hz() {
    repeat("duel60", include_bytes!("data/lockstep_duel60.bin"));
}

/// A challenge and a round of a cup, both won: rewards, trophies, records, the round after that, and the save file with all of it.
#[test]
fn a_won_challenge_and_a_cup_at_60_hz() {
    repeat("won60", include_bytes!("data/lockstep_won60.bin"));
}
