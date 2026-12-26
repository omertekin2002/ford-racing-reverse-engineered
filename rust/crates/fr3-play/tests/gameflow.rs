//! The whole game against the original: the scripts of keys in `data/gameflow_*.json` were played in the original by
//! `scripts/reference/probes/gameflow_script.py run`, which wrote down every state of the program on the way, the state at some moments, and the
//! save file at the end (`gameflow_script.py golden` packs them). Here the same scripts go through the real application, with a graphics card that
//! draws nothing.
//!
//! Not compared: what a race does on its way, which depends on the time of the keys (the other crates compare races tick by tick), and the generator
//! of random numbers behind the first race, from which the cameras and sounds of that race draw.
#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{card, data, saved};
use fr3_api::ui2d::{Layer, Prim};
use fr3_audio::original::device::Device;
use fr3_play::capture::{self, Draw, Script};
use fr3_play::files::GameFiles;
use fr3_play::gameflow::saves::SaveFile;
use fr3_play::gameflow::{Options, Speakers};
use fr3_play::host::{Host, Picture, Program, State, Time};
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::wgpu;
use fr3_vfs::DirVfs;
use serde_json::Value;

/// The first bytes of a save file hold the address of a buffer and rubbish in the original (`save-profile.md`).
const RUBBISH: std::ops::Range<usize> = 4..24;

/// The states that stay for a while, as `gameflow_script.py` counts them.
fn way(out: &Path) -> Vec<Vec<i64>> {
    let text = std::fs::read_to_string(out.join("way.jsonl")).unwrap();
    let log: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let mut way: Vec<Vec<i64>> = Vec::new();
    for (i, s) in log.iter().enumerate() {
        let time = |s: &Value| s["time"].as_f64().unwrap();
        let short = log.get(i + 1).is_some_and(|after| time(after) - time(s) < 0.075);
        let race = s["stage"] == 15 && [3, 6].iter().any(|&r| s["raceState"] == r) && !short;
        let state: Vec<i64> = ["stage", "module", "raceState", "kind", "single", "paused", "demo"]
            .iter()
            .map(|&k| s[k].as_i64().unwrap_or_else(|| i64::from(s[k] == true)))
            .collect();
        if (s["stage"] == 24 || race) && way.last() != Some(&state) {
            way.push(state);
        }
    }
    way
}

/// The cars in the order of the grid: name, livery, player.
fn cars(state: &Value) -> Vec<(i64, String, i64, i64)> {
    let mut cars: Vec<_> = state["cars"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let number = |k: &str| c[k].as_i64().unwrap();
            (
                number("grid"),
                c["name"].as_str().unwrap().to_owned(),
                number("livery"),
                number("player"),
            )
        })
        .collect();
    cars.sort();
    cars
}

/// Plays a script in a folder of its own, beginning with a save file. `None` without the files of the game.
fn play(name: &str, script: &str, start: Option<&[u8]>) -> Option<PathBuf> {
    let game = common::game()?;
    // several runs of the tests may share the directory
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gameflow_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let save = out.join("autosave");
    if let Some(bytes) = start {
        std::fs::write(&save, bytes).unwrap();
    }
    let size = [640, 480];
    let script = Script {
        files: GameFiles::from_vfs(DirVfs::open(&game).unwrap()),
        saves: Box::new(SaveFile::at(&save)),
        text: script.to_owned(),
        out: out.clone(),
        size,
        refresh_rate: 60,
        intro: false,
        draw: Draw::None,
        sound_rate: 0,
        language: 0,
        online: Default::default(),
        live: false,
    };
    capture::run_on(card(size), script).unwrap();
    Some(out)
}

/// The state that the step `dump` wrote.
fn dumped(out: &Path, name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(out.join(format!("{name}.json"))).unwrap()).unwrap()
}

/// Plays a script of the original, beginning with a save file. `cars_until`: the number of dumps whose cars are compared; behind that the
/// liveries are drawn from the generator that a race has used.
fn compare(name: &str, start: Option<&[u8]>, cars_until: usize) {
    let wanted = data(name);
    let Some(out) = play(name, wanted["script"].as_str().unwrap(), start) else {
        return;
    };

    // each state of the port is one of the original, in this order; the original also shows some for the moment in which it loads
    let original: Vec<Vec<i64>> = serde_json::from_value(wanted["way"].clone()).unwrap();
    let mut rest = original.iter();
    for state in way(&out) {
        assert!(
            rest.any(|s| *s == state),
            "{name}: {state:?} is not on the way of the original"
        );
    }
    for (i, dump) in wanted["dumps"].as_array().unwrap().iter().enumerate() {
        let moment = dump["name"].as_str().unwrap();
        let state = dumped(&out, moment);
        for (key, value) in dump.as_object().unwrap() {
            match key.as_str() {
                "name" => {}
                "cars" if i < cars_until => assert_eq!(cars(&state), cars(dump), "{name} {moment}"),
                "cars" => {}
                // no driver is chosen
                "profile" if state["profile"].is_null() => assert_eq!(*value, -1, "{name} {moment}"),
                _ => assert_eq!(state[key], *value, "{name} {moment}: {key}"),
            }
        }
    }
    let (ours, theirs) = (std::fs::read(out.join("autosave")).unwrap(), saved(&wanted));
    assert_eq!(ours.len(), theirs.len(), "{name}: length of the save file");
    let differs = |i: &usize| !RUBBISH.contains(i) && ours[*i] != theirs[*i];
    assert_eq!((0..ours.len()).find(differs), None, "{name}: a byte of the save file");
    std::fs::remove_dir_all(&out).unwrap();
}

/// A new driver, a quick race with pause, end, results, once more, replay.
#[test]
fn quick_race() {
    compare("quick", None, usize::MAX);
}

/// The first qualifying cup: three rounds, places, points, the prize.
#[test]
fn cup() {
    compare("cup", Some(&saved(&data("quick"))), 1);
}

/// A challenge, lost and won.
#[test]
fn challenge() {
    compare("chall", Some(&saved(&data("quick"))), 1);
}

/// A race on the split screen.
#[test]
fn split_screen() {
    compare("split", Some(&saved(&data("quick"))), 1);
}

/// Every page of the options with changes, and those of the driver's details. No race: the generator is compared to the end.
#[test]
fn options() {
    compare("options", Some(&saved(&data("quick"))), usize::MAX);
}

/// The pause menu: rules, options with changes, RESTART refused and wanted, END RACE; then the next quick race.
#[test]
fn pause_menu() {
    compare("pause", Some(&saved(&data("quick"))), 8);
}

/// A cup with a car of one's own choice: a round as a replay, SAVE GAME, MAIN MENU, taken up again, given up.
#[test]
fn cup_left() {
    compare("cup_left", Some(&saved(&data("quick"))), 6);
}

/// A second driver, the way back to the title, pages that refuse Escape.
#[test]
fn drivers() {
    compare("drivers", Some(&saved(&data("quick"))), usize::MAX);
}

/// The window loses and gets the focus in every state: what the running original was after each step of `gameflow_focus.py`.
#[test]
fn focus() {
    let wanted: Vec<Value> = serde_json::from_str(include_str!("data/gameflow_focus.json")).unwrap();
    const LOSE: &str = "focus off; sleep .3; dump N; sleep 1; dump N; focus on; sleep .5; dump N;";
    let script = format!(
        "wait module=62; sleep 1; key Return; wait module=12; sleep 1.5; key Return; wait module=19; sleep 2; dump N; {LOSE}
        key Up; sleep .6; key Return; wait raceState=6; sleep 1; dump N; {LOSE}
        wait raceState=3; sleep 1; dump N; {LOSE} key Return; sleep .8; dump N
        key Escape; sleep .8; dump N; {LOSE} key Down; sleep .5; key Return; sleep 1; key Left; sleep .5; key Return
        sleep 1; wait raceState=6; sleep .4; key Return; sleep 1; dump N; {LOSE}
        wait raceState=3; key Escape; sleep .8; key Up; sleep .5; key Return; sleep 1; key Left; sleep .5; key Return
        wait module=58; sleep 1; dump N; {LOSE}"
    );
    // the dumps are numbered
    let mut parts = script.split("dump N").enumerate();
    let mut text = parts.next().unwrap().1.to_owned();
    parts.for_each(|(i, part)| text += &format!("dump {i}{part}"));
    let Some(out) = play("focus", &text, Some(&saved(&data("quick")))) else {
        return;
    };
    let mut times = Vec::new();
    for (i, state) in wanted.iter().enumerate() {
        let ours = dumped(&out, &(i + 1).to_string());
        for (key, value) in state.as_object().unwrap().iter().filter(|(key, _)| *key != "what") {
            assert_eq!(ours[key], *value, "step {}, {}: {key}", i + 1, state["what"]);
        }
        times.push((&state["what"], ours["gameTime"].as_f64().unwrap(), ours["race"] == true));
    }
    // a race stands still without the focus
    for pair in times.windows(2).filter(|p| p[0].0 == "off" && p[0].2) {
        assert_eq!(pair[0].1, pair[1].1);
    }
    std::fs::remove_dir_all(&out).unwrap();
}

/// Intro and countdown: 6.2583 s of game time from the loaded race to GO, for a race and for its RESTART: one tick of 0.0333 s, as the pass before counts
/// as 1/30 s, then 375 of 0.0166 s (`lockstep.py`).
#[test]
fn start_of_a_race() {
    let script = "wait module=62; sleep 1; key Return; wait module=12; sleep 1.5; key Return; wait module=19; sleep 2
        key Up; sleep .6; key Return; wait raceState=3; dump go; key Escape; sleep .8; key Down; sleep .5; key Return; sleep 1; key Left; sleep .5
        key Return; sleep 1; wait raceState=6; wait raceState=3; dump again";
    let Some(out) = play("start", script, Some(&saved(&data("quick")))) else {
        return;
    };
    let text = std::fs::read_to_string(out.join("way.jsonl")).unwrap();
    let log: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let time = |s: &Value| s["gameTime"].as_f64().unwrap();
    for name in ["go", "again"] {
        let go = dumped(&out, name);
        let loaded = log.iter().rfind(|s| s["stage"] == 10 && time(s) < time(&go)).unwrap();
        let seconds = time(&go) - time(loaded);
        // the pass that loads the race has a tick of the menus, but not after a pause
        let seconds = if name == "go" { seconds - 0.0166 } else { seconds };
        assert!((seconds - (0.0333 + 375.0 * 0.0166)).abs() < 0.001, "{name}: {seconds}");
        assert_eq!(go["ticks"], 376, "{name}");
    }
    std::fs::remove_dir_all(&out).unwrap();
}

/// The replay of a race on the split screen, with both players steering and a pause, gives the same race to the last bit, 904 ticks behind GO.
/// `race-flow.md` 9 shows it for the original with one player.
#[test]
fn split_screen_replay() {
    let script = "wait module=62; sleep 1.5; key Return
        wait module=12; sleep 1.5; key Return
        wait module=19; sleep 2
        key Down; sleep .4; key Return
        wait module=20; sleep 1.5; key Return
        wait module=27; sleep 2.5; press Return 2.5 until module=1
        wait module=1; sleep 2; press Return 3 until module=63
        wait module=63; sleep 2; press Return 3 until module=57
        wait module=57; sleep 2; press Return 1.5 until raceState=6
        wait raceState=6; sleep .5; key Return
        wait raceState=3; dump go1; down Up; down q; sleep 2; key Left:.4; key z:.5 x:.3; sleep 1; key Right:.6; sleep 1; sleep .2; up Up; sleep .1; key Escape; sleep 1; key Return; sleep .1; down Up; sleep 2; key Left:.3 Right:.5 z:.6
        wait ticks>=1098; dump race; up Up; up q; sleep .2
        key Escape; wait module=53; sleep 1; key Up; sleep .4; key Return; sleep 1; key Left; key Return
        wait module=58; sleep 1.5; press Return 3 until module=56
        wait module=56; sleep 1.5; key Up; sleep .3; key Up; sleep .4; key Return
        wait raceState=3; dump go2; wait ticks>=1098; dump replay; wait module=56; dump end";
    let Some(out) = play("replay", script, Some(&saved(&data("quick")))) else {
        return;
    };
    let [race, replay, go, go_again] = ["race", "replay", "go1", "go2"].map(|name| dumped(&out, name));
    let after = |s: &Value, go: &Value| s["ticks"].as_i64().unwrap() - go["ticks"].as_i64().unwrap();
    assert_eq!(after(&race, &go), after(&replay, &go_again));
    assert_eq!((&race["replay"], &replay["replay"]), (&2.into(), &3.into()));
    for (a, b) in std::iter::zip(race["cars"].as_array().unwrap(), replay["cars"].as_array().unwrap()) {
        for key in ["name", "place", "speed", "rpm", "progress", "position"] {
            assert_eq!(a[key], b[key], "{}: {key}", a["name"]);
        }
    }
    let own = |s: &Value, i: usize| s["cars"][i]["progress"].as_f64().unwrap();
    for player in [4, 5] {
        assert!(own(&race, player) > own(&go, player) + 0.01, "nobody drove");
    }
    std::fs::remove_dir_all(&out).unwrap();
}

/// The page that loads at the start: without a save file it shows no picture of its own and does not wait (`gameflow_file_page.py`).
#[test]
fn the_page_of_the_save_file() {
    let calls = include_str!("data/gameflow_file_page.txt");
    let save = saved(&data("quick"));
    for (name, there) in [("no_file", None), ("file", Some(&save[..]))] {
        let head = format!("17 {} ", u8::from(there.is_some()));
        let calls = calls.lines().find_map(|l| l.strip_prefix(&head)).unwrap();
        let script = "wait module=62; sleep 0.5; key Return; wait module=12; sleep 0.1";
        let Some(out) = play(name, script, there) else { return };
        let text = std::fs::read_to_string(out.join("way.jsonl")).unwrap();
        let log: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let at = |module: i64| {
            let state = log.iter().find(|s| s["stage"] == 24 && s["module"] == module);
            state.unwrap()["time"].as_f64().unwrap()
        };
        let own = calls.split(", ").filter(|&c| c == "present").count();
        let sleeps = calls.split(", ").filter_map(|c| c.strip_prefix("sleep "));
        let sleep: u32 = sleeps.map(|t| t.parse::<u32>().unwrap()).sum();
        let shown = at(12) - at(17);
        println!("{name}: {shown:.4} s");
        // two passes of 1/60 s, one between the choice of the page and its opening and one in which it stands (`ui-front.md` 12)
        let passes = |n: usize| n as f64 / 60.0;
        if calls == "state 2" {
            assert!((shown - passes(2)).abs() < 0.002, "{name}: {shown}");
        } else {
            // and the pacing makes a long pass longer still (`save-profile.md`: 0.47 s for a file that is written)
            let least = f64::from(sleep) / 1000.0 + passes(own + 2);
            assert!(own == 1 && sleep == 200 && shown > least - 0.002, "{name}: {shown}");
        }
        std::fs::remove_dir_all(&out).unwrap();
    }
}

/// The whole program without a graphics card, picture by picture, with a clock that stands still in between.
struct Player {
    host: Host,
    program: Program,
    save: PathBuf,
}

impl Player {
    /// `None` without the files of the game.
    fn new(name: &str) -> Option<Self> {
        let game = common::game()?;
        let (device, queue) = common::no_device();
        let files = GameFiles::from_vfs(DirVfs::open(&game).unwrap());
        let save = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}_{}", std::process::id()));
        std::fs::write(&save, saved(&data("quick"))).unwrap();
        let renderer = OriginalRenderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, files.get.clone());
        let host = Host::new(renderer, [640, 480], Time::Virtual(0.0), 60);
        let options = Options {
            files,
            saves: Box::new(SaveFile::at(&save)),
            speakers: Speakers::Here(Arc::new(Mutex::new(Device::new(48_000)))),
            language: 0,
            off: None,
            particles: true,
            skip_intro: true,
            seed: 1,
            devices: Vec::new(),
            online: Default::default(),
        };
        let program = Program::new(host.clone(), options);
        Some(Self { host, program, save })
    }

    /// The next picture.
    fn show(&mut self) -> Picture {
        loop {
            assert!(self.program.poll().is_none());
            let next = match self.host.take_picture() {
                Some(picture) => {
                    let next = self.host.now() + if picture.at_once { 0.0001 } else { 1.0 / 60.0 };
                    self.host.state_mut().time = Time::Virtual(next);
                    return picture;
                }
                None => self.host.wake().max(self.host.now()),
            };
            self.host.state_mut().time = Time::Virtual(next);
        }
    }

    /// What lies over the race in the next picture.
    fn picture(&mut self) -> Vec<(Layer, Prim)> {
        let prims = self.show().list.prims.into_iter();
        prims.filter(|(_, p)| !matches!(p, Prim::Scene(_))).collect()
    }

    /// Waits for each page, or state of the race, and presses the key a while later.
    fn go(&mut self, way: &[(i32, i32, u8)]) {
        for &(module, race, key) in way {
            let mut passes = 0;
            let there = |s: &State| s.status.module == module || race != 0 && s.status.race_state == race;
            while !there(&self.host.state()) {
                self.show();
                passes += 1;
                assert!(passes < 5000, "page {module} does not come");
            }
            (0..90).for_each(|_| _ = self.show());
            self.host.state_mut().key(key, true);
            (0..5).for_each(|_| _ = self.show());
            self.host.state_mut().key(key, false);
        }
    }
}

const ESCAPE: u8 = 0x01;
const ENTER: u8 = 0x1c;
const UP: u8 = 0xc8;
const LEFT: u8 = 0xcb;
/// Return on the title, the drivers and the main menu, there after Up, and to skip the intro of a quick race.
const TO_A_RACE: [(i32, i32, u8); 5] = [
    (62, 0, ENTER),
    (12, 0, ENTER),
    (19, 0, UP),
    (19, 0, ENTER),
    (0, 6, ENTER),
];

/// The TV cameras of a replay blur what is far away in its first picture already, which still has the camera of the race (0x4e3a00 asks the director).
#[test]
fn first_picture_of_a_replay() {
    let Some(mut game) = Player::new("replay_view") else {
        return;
    };
    game.go(&TO_A_RACE);
    game.go(&[
        (0, 3, ESCAPE),
        (53, 0, UP),
        (53, 0, ENTER),
        (53, 0, LEFT),
        (53, 0, ENTER),
    ]);
    game.go(&[(58, 0, ENTER), (58, 0, ENTER), (56, 0, UP), (56, 0, UP)]);
    game.host.state_mut().key(ENTER, true);
    let first = loop {
        let picture = game.show();
        if game.host.state().status.race_state == 6 && picture.race.is_some() {
            break picture;
        }
    };
    let views = first.race.unwrap().views;
    // 0xf: the cameras beside the track, which come with the first tick
    assert!(views[0].group < 0xf && views[0].depth_of_field);
    let views = [game.show(), game.show()].map(|p| p.race.unwrap().views);
    assert!(views[1][0].group == 0xf && views[1][0].depth_of_field);
    std::fs::remove_file(&game.save).unwrap();
}

/// Without the focus of the window a countdown stands still, and so does the HUD over it: its lines, digits and faders read the length of the tick, which
/// is 0 there (0x499eb0). With the focus both go on from where they were.
#[test]
fn hud_of_a_countdown_without_the_focus() {
    let Some(mut game) = Player::new("countdown") else {
        return;
    };
    game.go(&TO_A_RACE);
    let host = game.host.clone();
    let save = game.save.clone();
    let mut picture = || game.picture();
    // the three numbers of the countdown and GO are pictures of their own; look at several moments on the way
    let mut moments = 0;
    while host.state().status.race_state == 6 {
        let moving = [picture(), picture()];
        host.state_mut().focus(false);
        picture();
        let time = host.state().status.game_time;
        let still = picture();
        assert!(!still.is_empty(), "the HUD is there");
        for n in 0..50 {
            assert!(
                picture() == still,
                "the HUD moves in picture {n} without the focus, {time} s"
            );
        }
        assert_eq!(host.state().status.game_time, time);
        host.state_mut().focus(true);
        let after: Vec<_> = (0..30).map(|_| picture()).collect();
        assert!(host.state().status.game_time > time);
        moments += usize::from(moving[0] != moving[1] && after[28] != after[29]);
    }
    assert!(moments >= 3, "the HUD moved with the focus at {moments} moments only");
    // B shows the frame of the safe area over the race and takes it away again (0x4978c0), once for each press
    let mut border = |frames: usize| {
        let list = picture();
        let frame = list
            .iter()
            .filter(|(_, p)| matches!(p, Prim::Fill { colour, .. } if *colour == 0x80ff_00ff));
        assert_eq!(frame.count(), frames);
    };
    for frames in [4, 0] {
        host.state_mut().key(0x30, true);
        (0..10).for_each(|_| border(frames));
        host.state_mut().key(0x30, false);
        (0..10).for_each(|_| border(frames));
    }
    std::fs::remove_file(&save).unwrap();
}
