//! Whole careers against the running original: from a new profile through all cups and challenges to 100 percent, with races driven to the line and ended,
//! results of every kind, retries, replays, cups left, resumed, retired and replaced, and the pages of the details in between. `career_walk.py` played the
//! plans in the original beside the port and compared both pass by pass; what it saw at the end of each event is here: number of passes, one number for the gameflow,
//! the clocks and the generators of all passes, one for all that the save file holds, and the races with their cars and liveries.
#![cfg(not(target_arch = "wasm32"))]

#[path = "career/mod.rs"]
mod career;
mod common;
#[path = "lockstep/mod.rs"]
mod lockstep;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use career::{Story, Walker, career_bytes, options, play};
use fr3_play::gameflow::Game;
use fr3_play::host::{Host, Time};
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::wgpu;
use fr3_vfs::unpack_fr3_resource;

/// Plays a story again, with the save file from which it began; tells the first event that is not as in the original.
fn again(name: &str, text: &str, start: Option<&[u8]>) {
    let Some(game) = common::game() else { return };
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("career_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let save = &out.join("autosave");
    if let Some(packed) = start {
        std::fs::write(save, unpack_fr3_resource(packed).unwrap()).unwrap();
    }
    let want = Story::read(text);
    let files = lockstep::files(&game);
    let (device, queue) = common::no_device();
    let renderer = OriginalRenderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, files.get.clone());
    let host = Host::new(renderer, [640, 480], Time::Virtual(0.0), 60);
    let mut walker = Walker::new(&want.plan).unwrap();
    walker.blind = true;
    let seed = want.seed;
    let state = Rc::new(RefCell::new((
        walker,
        Story::new(want.plan.clone(), seed),
        None::<String>,
    )));
    let watching = state.clone();
    let (mut raced, mut first) = (false, None);
    host.state_mut().watch = Some(Box::new(move |game: &Game| {
        let (walker, story, wrong) = &mut *watching.borrow_mut();
        let pictures = game.host().state().pictures;
        let mut numbers = lockstep::numbers(game, pictures - *first.get_or_insert(pictures));
        numbers.retain(|n| n.0 != "messages");
        if let Some(world) = game.world().filter(|_| !raced) {
            let line = lockstep::race_line(world);
            let i = story.races.len();
            if want.races.get(i) != Some(&line) {
                wrong.get_or_insert(format!("race {i}: {line}, not {:?}", want.races.get(i)));
            }
            story.races.push(line);
        }
        raced = game.world().is_some();
        story.pass(&numbers);
        let acts = walker.pass(game);
        if let Some(event) = acts.done {
            story.end(&event, &career_bytes(game));
            let i = story.chapters.len() - 1;
            if want.chapters.get(i) != story.chapters.last() {
                wrong.get_or_insert(format!(
                    "event {i}: {:?}, not {:?}",
                    story.chapters[i],
                    want.chapters.get(i)
                ));
            }
        }
        let mut state = game.host().state_mut();
        state.forced.extend(acts.forces);
        for (key, down) in acts.keys {
            state.key(key, down);
        }
    }));
    let goes_on = || {
        let (walker, _, wrong) = &*state.borrow();
        !walker.ended() && wrong.is_none()
    };
    play(&host, options(files, save, seed), &goes_on, &mut |_| Ok(())).unwrap();
    let (_, story, wrong) = &*state.borrow();
    assert!(wrong.is_none(), "{}", wrong.as_ref().unwrap());
    assert_eq!(story.chapters.len(), Story::read(text).chapters.len());
    let _ = std::fs::remove_dir_all(&out);
}

/// A new driver: cups raced, left, resumed, retired and replaced, a replay, challenges lost and won again on a harder level.
#[test]
fn a_new_driver() {
    again("new", include_str!("data/career_new.json"), None);
}

/// The last cup and the last challenge of a whole career: cup, token, shield, three trophies, 100 percent.
#[test]
fn the_last_trophies() {
    let start = include_bytes!("data/career_end_start.bin");
    again("end", include_str!("data/career_end.json"), Some(start));
}

/// The car page after a quick race and after a race of the collection: only a car that was chosen counts.
#[test]
fn the_chosen_car() {
    again("choice", include_str!("data/career_choice.json"), None);
}

/// Three drivers in one save file: the cheat, a challenge and a cup that count after it, another driver, one replaced by a new one, who types the cheat too.
#[test]
fn other_drivers_and_the_cheat() {
    let start = include_bytes!("data/career_cheated_start.bin");
    again("cheated", include_str!("data/career_cheated.json"), Some(start));
}

/// Races that are driven with the arrow keys from the start to the end: a duel lost in place 3, and DRIVING SKILLS until the clock has run out.
#[test]
fn driven_races() {
    again("drive", include_str!("data/career_drive1.json"), None);
}
