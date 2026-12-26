//! Whole ways through the menus as the running original shows them: pages, moves of the focus, openings and closings, message boxes, cars, pages over a
//! race. `examples/menu_walk.rs` compared every pass of them live, every pixel; what is kept of some
//! (every so many, and the first ones of each page) are the mean colours of 32 x 24 boxes.
#![cfg(not(target_arch = "wasm32"))]

#[path = "menus/mod.rs"]
mod menus;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use fr3_play::gameflow::Game;
use fr3_vfs::unpack_fr3_resource;
use menus::{Card, Recording};

/// Two pixels of 400 that are black here and white there make a difference of 1.3 in their box: edges of models that fall on another side.
const MOST: f32 = 1.5;
/// Pictures that are drawn before one that is compared: the light of sun and lamps goes by the picture before.
const BEFORE: u32 = 2;
/// Where the page changes: while the rewards begin, up to so many pictures lie over each other.
const BEFORE_CHANGE: u32 = 10;

fn repeat(name: &str, file: &[u8]) {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    let want = Recording::read(&unpack_fr3_resource(file).unwrap());
    let [hz, seed, language, width, height] = want.head;
    let size = [width, height];
    let card = Card::open(size);
    if !game.is_dir() || card.is_err() {
        let ci = std::env::var_os("CI").is_some();
        assert!(!ci, "this test needs game/ and a graphics card in CI");
        return;
    }
    let save = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("menus_{name}_{}", std::process::id()));
    let _ = std::fs::remove_file(&save);
    if !want.save.is_empty() {
        std::fs::write(&save, &want.save).unwrap();
    }
    let (pass, compared) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let wrong = Rc::new(RefCell::new(Vec::new()));
    let (now, count, found) = (pass.clone(), compared.clone(), wrong.clone());
    let mut events = want.events.clone().into_iter().peekable();
    let mut pictures = want.pictures.clone().into_iter().peekable();
    let number = want.pictures.len();
    let watch = move |game: &Game, picture: &[u8]| {
        now.set(now.get() + 1);
        let pass = now.get();
        if let Some((_, module, boxes)) = pictures.next_if(|p| p.0 == pass) {
            count.set(count.get() + 1);
            let is = game.host().state().status.module;
            let have = menus::boxes(picture, size, [0, 1, 2]);
            let distance = |(a, b): (&f32, &u8)| (a - f32::from(*b)).abs();
            let worst = have.iter().zip(&boxes).map(distance).fold(0.0, f32::max);
            if is != module as i32 || worst > MOST {
                found
                    .borrow_mut()
                    .push(format!("pass {pass}: page {is} for {module}, a box differs by {worst}"));
            }
        }
        while let Some([_, kind, value]) = events.next_if(|e| e[0] == pass) {
            menus::event(&mut game.host().state_mut(), kind, value);
        }
        pictures.peek().is_some()
    };
    let head = [hz, seed, language];
    let kept: std::collections::BTreeSet<u32> = want
        .pictures
        .iter()
        .flat_map(|p| {
            let regular = p.0.is_multiple_of(menus::EVERY);
            p.0.saturating_sub(if regular { BEFORE } else { BEFORE_CHANGE })..=p.0
        })
        .collect();
    // the picture of a pass is looked at in the next one
    let wanted = || kept.contains(&(pass.get() + 1));
    menus::play(&card.unwrap(), &game, &save, head, wanted, watch).unwrap();
    let _ = std::fs::remove_file(&save);
    assert_eq!(compared.get(), number);
    let wrong = wrong.borrow();
    assert!(
        wrong.is_empty(),
        "{} of {number} pictures: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(20)]
    );
}

/// A race of the collection chosen page by page: help box, modes, classes, cars with their models and liveries, locations, tracks, options.
#[test]
fn setup() {
    repeat("setup", include_bytes!("data/menus_setup.bin"));
}

/// The same for two players.
#[test]
fn split_screen() {
    repeat("split", include_bytes!("data/menus_split.bin"));
}

/// A quick race that is given up: pause menu, RACE RESULTS, the autosave over the race, RACE END.
#[test]
fn results() {
    repeat("results", include_bytes!("data/menus_results.bin"));
}

/// The last round of a cup is won: finishing positions, standings, track records, end of the round and of the cup, DRIVER RATING, REWARDS.
#[test]
fn cup() {
    repeat("cup", include_bytes!("data/menus_cup.bin"));
}

/// All pages of the options with every setting changed, controls assigned for keyboard and pad.
#[test]
fn options() {
    repeat("options", include_bytes!("data/menus_options.bin"));
}

/// Drivers, message boxes, modes, options and controls in Italian.
#[test]
fn italian() {
    repeat("italian", include_bytes!("data/menus_italian.bin"));
}

/// A race whose window loses the focus: five times in the countdown, whose HUD then stands still, on the way, and over the pause menu.
#[test]
fn focus() {
    repeat("focus", include_bytes!("data/menus_focus.bin"));
}

/// TIMEATTACK of the collection, driven along the racing line: the car brakes behind the line, and the ghost of the attempt before drives on.
#[test]
fn ghost() {
    repeat("ghost", include_bytes!("data/menus_ghost.bin"));
}

/// A race on snow from its intro to its replay: looks behind, all views, three finishes, the pages over the race that goes on, TV cameras.
#[test]
fn race() {
    repeat("race", include_bytes!("data/menus_race.bin"));
}

/// A race for two: LOADING, the pause menu over both views (no sign over the other car while the options are open), RACE RESULTS over the view of
/// player 2 alone, which has no bloom.
#[test]
fn split_race() {
    repeat("split_race", include_bytes!("data/menus_split_race.bin"));
}

/// The replay of a race for two: its first picture stands in the upper half, F1 shows the view of either player, F2 another camera.
#[test]
fn split_replay() {
    repeat("split_replay", include_bytes!("data/menus_split_replay.bin"));
}

/// RESTART: when the race is taken down the menu comes once more over its last picture, then LOADING.
#[test]
fn restart() {
    repeat("restart", include_bytes!("data/menus_restart.bin"));
}

/// The network game: an address where nobody is, until it is given up.
#[test]
#[cfg(target_os = "linux")]
fn connect() {
    repeat("connect", include_bytes!("data/menus_connect.bin"));
}

/// The network game: a session with its lobby, car page and settings.
#[test]
#[cfg(target_os = "linux")]
fn lobby() {
    repeat("lobby", include_bytes!("data/menus_lobby.bin"));
}
