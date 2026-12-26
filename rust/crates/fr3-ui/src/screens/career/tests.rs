//! Every screen of the group against the original's own code (`scripts/reference/probes/ui-career_port.py`): random careers, keys and
//! frame times; after each key and each pass all sounds, values, primitives and all words of all objects are compared.

use crate::engine::tests::common;
use crate::engine::{Assets, InputMode, Object, Texture, Tree};
use crate::{Context, Direction, Module, Outcome, Ui};
use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::{Picture, Prim};
use fr3_base::r;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[path = "../../../tests/ui-career_state/mod.rs"]
mod career_state;
use career_state::{State, drivers, float, number};

fn module(number: i32) -> Module {
    use Module::*;
    let all = [
        ChallengeSelect,
        CompetitionDescription,
        CompetitionSelect,
        DriverDetails,
        DriverRating,
        DriverStats,
        HighScoreTable,
        Instructions,
        PauseInstructions,
        PauseOptionsPlayer1,
        PauseOptionsPlayer2,
        RaceEnd,
        RaceResults,
        Rewards,
        SingleplayerMode,
        TrophyCollection,
        RoundResults,
        CompetitionStatus,
        CompetitionResults,
        NetPositions,
        EndOfRound,
        EndOfCompetitionSequence,
        DriverpHighScores,
        CompetitionIntro,
        RoundIntro,
    ];
    all.into_iter().find(|m| *m as i32 == number).unwrap()
}

fn bits(v: impl IntoIterator<Item = f32>) -> String {
    let words: Vec<_> = v.into_iter().map(|v| format!("{:08x}", v.to_bits())).collect();
    words.join(" ")
}

fn texture(assets: &Assets, t: Texture) -> String {
    match t {
        t if t == assets.icons.enter => "enter".into(),
        t if t == assets.icons.escape => "escape".into(),
        t if t == assets.icons.key_c => "c".into(),
        t if assets.textures.by_index(i32::from(t.0)).is_some() => t.0.to_string(),
        t => assets.textures.info(t).name.clone(),
    }
}

/// Python's way to write a text; the common one leaves out the case of both kinds of quotes.
fn repr(text: &str, some: bool) -> String {
    if text.contains('\'') && text.contains('"') {
        return format!("'{}'", text.replace('\'', "\\'"));
    }
    common::repr(some.then_some(text))
}

/// The objects in drawing order with their words, like `Career.changes` of the probe.
fn objects(tree: &Tree, assets: &Assets) -> BTreeMap<usize, BTreeMap<String, String>> {
    let list = tree.below(tree.root());
    let place = |o: Object| list.iter().position(|&x| x == o).map_or("?".into(), |i| i.to_string());
    let one = |&o: &Object| {
        let line = common::line(tree, o, &place, &|t| texture(assets, t).replace(' ', "_"));
        let n = &tree[o];
        let text = match n.kind {
            crate::engine::Kind::Basic | crate::engine::Kind::Graphic => None,
            _ => n.text.as_deref(),
        };
        let (text, shown) = (common::repr(text), repr(text.unwrap_or_default(), text.is_some()));
        let head = line.rfind(&format!("{text} ")).unwrap() + text.len();
        let mut words: BTreeMap<String, String> = line[head..]
            .split_whitespace()
            .map(|w| w.split_once('=').unwrap())
            .filter(|(k, _)| !["100", "b0", "b4"].contains(k))
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        words.insert("text".into(), shown);
        let id = n.id.as_deref().unwrap_or("None");
        words.insert("id".into(), format!("{id}:{}", n.kind as u8));
        words
    };
    list.iter().map(one).enumerate().collect()
}

struct Player {
    ui: Ui,
    state: State,
    input: fr3_input::Input,
    seen: BTreeMap<usize, BTreeMap<String, String>>,
    window: [u32; 2],
    module: Module,
    /// Numbers of the pictures.
    numbers: std::cell::OnceCell<HashMap<String, i32>>,
}

impl Player {
    fn new(window: [u32; 2], input: fr3_input::Input, state: State) -> Self {
        Self {
            ui: Ui::new(common::files()),
            state,
            input,
            seen: BTreeMap::new(),
            window,
            module: Module::SingleplayerMode,
            numbers: Default::default(),
        }
    }

    fn changes(&mut self) -> Vec<String> {
        let top = *self.ui.stack.last().unwrap();
        let tree = &self.ui.loaded[top].tree;
        let now = objects(tree, &tree.assets);
        let mut out = Vec::new();
        for (place, words) in &now {
            let none = BTreeMap::new();
            let old = self.seen.get(place).unwrap_or(&none);
            if words == old {
                continue;
            }
            let changed = words.iter().filter(|(k, v)| old.get(*k) != Some(v));
            let mut new: Vec<_> = changed.map(|(k, v)| format!("{k}={v}")).collect();
            new.sort();
            let gone = old.keys().filter(|k| !words.contains_key(*k));
            new.extend(gone.map(|k| format!("-{k}")));
            out.push(format!("~ {place} {}", new.join(" ")));
        }
        let gone = self.seen.keys().filter(|k| !now.contains_key(k));
        out.extend(gone.map(|k| format!("~ {k} gone")));
        self.seen = now;
        out
    }

    fn drawn(&self, out: &mut Vec<String>) {
        let whole = bits([0.0, 0.0, self.window[0] as f32, self.window[1] as f32]);
        let mut clip = whole;
        let top = *self.ui.stack.last().unwrap();
        let assets = &self.ui.loaded[top].tree.assets;
        let before = out.len();
        let numbers = self.numbers.get_or_init(|| {
            let of = |i: i32| {
                Some((
                    format!("{:?}", assets.textures.info(assets.textures.by_index(i)?).picture),
                    i,
                ))
            };
            // the first of two numbers with one picture counts
            (1..2000).rev().filter_map(of).collect()
        });
        for (_, p) in &self.ui.list.prims {
            out.push(match p {
                Prim::Clip(c) => {
                    let c = c.expect("menus name the clip");
                    clip = bits([c.x0, c.y0, c.x1, c.y1]);
                    continue;
                }
                Prim::Fill { rect, colour } => {
                    let e = [rect.x0, rect.y0, rect.x1, rect.y1].map(|v| v as i32);
                    format!("fill {} {} {} {} {colour:08x}", e[0], e[1], e[2], e[3])
                }
                // the picture of the film, which the original's player draws; it covers the background of the page
                Prim::Picture {
                    picture: Picture::Movie,
                    corners,
                    ..
                } => {
                    let size = self.window.map(|v| v as f32);
                    assert_eq!([corners[0].x, corners[0].y, corners[2].x, corners[2].y], [0.0, 0.0, size[0], size[1]]);
                    out.truncate(before);
                    continue;
                }
                Prim::Picture {
                    picture,
                    corners,
                    colour,
                    ..
                } => {
                    let Picture::Pcg(dir, entry) = picture else {
                        panic!("{picture:?}")
                    };
                    let known = numbers.get(&format!("{picture:?}"));
                    let mut name = known.map_or(format!("{}\\{entry}.PSD", dir.replace('/', "\\")), |i| i.to_string());
                    for (special, t) in [
                        ("enter", assets.icons.enter),
                        ("escape", assets.icons.escape),
                        ("c", assets.icons.key_c),
                    ] {
                        if assets.textures.info(t).picture == *picture {
                            name = special.into();
                        }
                    }
                    let e = [corners[0].x, corners[0].y, corners[2].x, corners[2].y];
                    format!("picture {name} {} {colour:08x} clip {clip}", bits(e))
                }
                Prim::Text {
                    text,
                    x,
                    y,
                    font,
                    style,
                    colour,
                    scale,
                    about,
                } => format!(
                    "text {} {} font {font} {style} {colour:08x} about {} scale {} clip {clip}",
                    repr(text, true),
                    bits([*x, *y]),
                    bits(*about),
                    bits([*scale])
                ),
                Prim::Line {
                    points, width, colour, ..
                } => format!(
                    "line {} {colour:08x} {}",
                    bits(points.iter().flatten().copied()),
                    bits([(r(*width) * 0.5).s()])
                ),
                Prim::Model(m) => format!(
                    "model {} {} at {} turned {} camera {} turned {} colours {:08x} {:08x} light {} opacity {} mirror {} centred {}{}",
                    m.set,
                    m.shape,
                    bits(m.translation),
                    bits(m.rotation),
                    bits(m.camera),
                    bits(m.camera_rotation),
                    m.light[0],
                    m.light[1],
                    bits(m.light_direction),
                    (m.opacity * 255.0).round(),
                    u8::from(m.reflection),
                    u8::from(m.centred),
                    if m.set.contains("CARS") {
                        format!(" livery {}", m.livery)
                    } else {
                        String::new()
                    }
                ),
                other => panic!("{other:?}"),
            });
        }
    }

    fn step(&mut self, op: &str) -> Vec<String> {
        let (name, rest) = op.split_once(' ').unwrap_or((op, ""));
        if name == "state" {
            self.state.read(rest);
            return Vec::new();
        }
        if name == "network" {
            self.state.flow.network = drivers(rest);
            return Vec::new();
        }
        if name == "load" {
            self.ui.load_files();
            return Vec::new();
        }
        // `pass DT`, or `pass DT TICK`
        let (rest, tick) = rest.split_once(' ').filter(|_| name == "pass").unwrap_or((rest, ""));
        self.state.flow.tick_dt = (!tick.is_empty()).then(|| float(tick));
        let s = &mut self.state;
        let mut cx = Context {
            career: &mut s.career,
            world: Some(&s.world),
            flow: &s.flow,
            input: &mut self.input,
            window: self.window,
            dt: if name == "pass" { float(rest) } else { 0.0 },
        };
        let cx = &mut cx;
        let ui = &mut self.ui;
        ui.list.prims.clear();
        ui.ctl.after_poll();
        let mut out = Vec::new();
        let mut sounds = Vec::new();
        let mut outcome = Outcome::Open;
        match name {
            "open" => {
                self.module = module(number(rest));
                ui.open(self.module, cx, false);
            }
            "pass" => {
                outcome = ui.frame(cx, &mut sounds);
                // of the next pass, whose keys come before its `pass`
                ui.load_files();
            }
            "film" => ui.film_ended(cx),
            "key" => {
                assert_eq!(ui.ctl.input, InputMode::Menu, "the input is off");
                let top = *ui.stack.last().unwrap();
                ui.run(top, cx, |r| match rest {
                    "up" => r.direction(Direction::Up),
                    "down" => r.direction(Direction::Down),
                    "left" => r.direction(Direction::Left),
                    "right" => r.direction(Direction::Right),
                    "select" => r.select(),
                    "back" => r.back(),
                    "cheat" => r.screen.event(crate::engine::Event::Cheat(true), &mut r.h),
                    other => panic!("{other}"),
                });
            }
            other => panic!("{other}"),
        }
        sounds.append(&mut ui.sounds);
        if outcome == Outcome::Open {
            // Ui::outcome lets go of the pressed object as well, which the original's gameflow does later
            outcome = std::mem::replace(&mut ui.outcome, Outcome::Open);
        }
        for sound in sounds {
            out.push(match sound {
                SoundEvent::Ui(s) => format!("sound {}", s as i32),
                SoundEvent::UiLoop(s, on) => format!("loop {} {}", s as i32, if on { "on" } else { "off" }),
                SoundEvent::PauseAll => "sounds pause".into(),
                SoundEvent::ResumeAll => "sounds resume".into(),
                SoundEvent::SpeechStop => "speech stop".into(),
                SoundEvent::Speech { line, in_race, .. } => {
                    format!("speech {}{}", line.0, if in_race { " race" } else { "" })
                }
                other => panic!("{other:?}"),
            });
        }
        match outcome {
            Outcome::Open => {}
            Outcome::Quit => panic!("a career screen ends the game"),
            Outcome::Back => out.push("module 1".into()),
            Outcome::Done(values) => {
                out.extend(values.iter().map(|v| format!("value {} {}", v.kind, v.number)));
                out.push("module 2".into());
            }
        }
        if name == "pass" {
            self.drawn(&mut out);
        }
        // the original makes no pass of the menus while a film runs: its objects stay as the first show made them
        let film = matches!(self.module, Module::CompetitionIntro | Module::RoundIntro);
        if !film || self.seen.is_empty() {
            out.extend(self.changes());
        }
        out
    }
}

/// Corners of pictures are half a pixel up and left of the edges that the original's function gets.
fn shifted(line: &str) -> String {
    let Some(rest) = line.strip_prefix("picture ") else {
        return line.to_owned();
    };
    let mut f: Vec<String> = rest.split(' ').map(String::from).collect();
    for v in &mut f[1..5] {
        *v = bits([(r(float(v)) + -0.5).s()]);
    }
    format!("picture {}", f.join(" "))
}

/// The order counts within each group.
fn group(l: &str) -> usize {
    let groups: [&[&str]; 4] = [
        &["sound", "loop ", "speech "],
        &["value ", "module "],
        &["fill ", "picture ", "text ", "line ", "model "],
        &["~ "],
    ];
    let of = |g: &&[&str]| g.iter().any(|p| l.starts_with(p));
    groups.iter().position(of).unwrap_or(9)
}

/// A picture without a number has no name in the running game.
fn nameless(line: &str) -> String {
    let word = |w: &str| match w.split_once("=@") {
        Some((k, name)) if name.contains('\\') || name.starts_with('?') => format!("{k}=@?"),
        _ => w.to_owned(),
    };
    line.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// Steps, lines, and the names of the sequences with differences. The files of the running game (`ui-career_live_pages.py`, titles with `live`)
/// have only the objects.
fn play(golden: &str) -> (usize, usize, Vec<String>) {
    let mut lines = golden.lines().peekable();
    let input = fr3_input::Input::new(&*common::files()).unwrap();
    let mut states: BTreeMap<i32, State> = BTreeMap::new();
    let (mut steps, mut compared, mut bad) = (0, 0, Vec::new());
    let mut running: Option<(String, Player)> = None;
    // pictures, fonts and texts by window and language: reading them takes longer than most sequences
    let mut read: HashMap<[i32; 3], _> = HashMap::new();
    while let Some(head) = lines.next() {
        let (title, size) = head.strip_prefix("= ").unwrap().split_once(" | ").unwrap();
        let size: Vec<u32> = size.split(' ').map(|v| v.parse().unwrap()).collect();
        // width, height and, if not English, the language
        let language = size.get(2).map_or(0, |&l| l as i32);
        let state = states
            .entry(language)
            .or_insert_with(|| State::new(&common::game, language));
        // `live0`, `live1` ..: a run of the game shows many pages, with one message box for all of them
        let live = title.starts_with("live");
        let run = title.split(' ').next().unwrap().to_owned();
        let same = running.take().filter(|(of, _)| *of == run);
        let mut p = same.map_or_else(
            || Player::new([size[0], size[1]], input.clone(), state.clone()),
            |(_, p)| p,
        );
        let key = [size[0] as i32, size[1] as i32, language];
        match read.get(&key) {
            Some((assets, texts)) if p.ui.shared.is_none() => {
                p.ui.ctl.message.build(assets, texts, [key[0], key[1]]);
                p.ui.shared = Some((Arc::clone(assets), Arc::clone(texts)));
            }
            _ => {}
        }
        p.seen.clear();
        let mut n = 0;
        while let Some(op) = lines.next_if(|l| l.starts_with("> ")) {
            let mut original = Vec::new();
            while let Some(l) = lines.next_if(|l| !l.starts_with("> ") && !l.starts_with("= ")) {
                original.push(shifted(l));
            }
            let mut ours = p.step(&op[2..]);
            if live {
                ours = ours
                    .iter()
                    .filter(|l| l.starts_with('~'))
                    .map(|l| nameless(l))
                    .collect();
                original = original
                    .iter()
                    .filter(|l| l.starts_with('~'))
                    .map(|l| nameless(l))
                    .collect();
            }
            // The place of each clock of the message box (its time is compared) is brought up to date by the original once more when the box
            // closes and the page then moves its bar; the next pass does it anyway before the box is drawn again.
            let box_at = p
                .seen
                .iter()
                .find(|(_, w)| w["id"].starts_with("MSGBOX_BG"))
                .map(|(at, _)| *at);
            for l in ours.iter_mut().chain(&mut original) {
                let place = |l: &str| l.strip_prefix("~ ")?.split(' ').next()?.parse::<usize>().ok();
                if box_at.is_some() && place(l) >= box_at {
                    let kept = |w: &&str| !["bc=", "c0=", "c4=", "c8="].iter().any(|t| w.starts_with(t));
                    *l = l.split(' ').filter(kept).collect::<Vec<_>>().join(" ");
                }
            }
            if language != 0 {
                // the numbers of the add-on's texts depend on the language, and the probe has those of English
                for l in ours.iter_mut().chain(&mut original).filter(|l| l.starts_with('~')) {
                    let kept = |w: &&str| !w.starts_with("150=") && !w.starts_with("160=");
                    *l = l.split(' ').filter(kept).collect::<Vec<_>>().join(" ");
                }
            }
            let empty = |l: &String| l.starts_with('~') && l.split(' ').count() == 2;
            ours.retain(|l| !empty(l));
            original.retain(|l| !empty(l));
            original.sort_by_key(|l| group(l));
            ours.sort_by_key(|l| group(l));
            n += 1;
            steps += 1;
            compared += original.len();
            if ours != original {
                println!("{title}, step {n}: {}", &op[..op.len().min(200)]);
                let only = |who: &str, a: &[String], b: &[String]| {
                    let different = a.iter().filter(|l| !b.contains(l)).take(60);
                    different.for_each(|l| println!("  {who} {l}"));
                };
                only("port    ", &ours, &original);
                only("original", &original, &ours);
                bad.push(title.to_owned());
                while lines.next_if(|l| !l.starts_with("= ")).is_some() {}
                break;
            }
        }
        if let Some(shared) = &p.ui.shared {
            read.insert(key, shared.clone());
        }
        if live {
            running = Some((run, p));
        }
    }
    println!("{steps} steps, {compared} lines");
    (steps, compared, bad)
}

fn like_the_original(file: &str, threads: usize, least: [usize; 2]) {
    let golden = common::data(file);
    let mut parts = vec![String::new(); threads];
    for (i, sequence) in golden.split("\n= ").enumerate() {
        let mark = if i == 0 { "" } else { "= " };
        parts[i % threads] += &format!("{mark}{sequence}\n");
    }
    let results = std::thread::scope(|s| {
        let runs: Vec<_> = parts.iter().map(|part| s.spawn(|| play(part))).collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect::<Vec<_>>()
    });
    let steps: usize = results.iter().map(|r| r.0).sum();
    let lines: usize = results.iter().map(|r| r.1).sum();
    let bad: Vec<_> = results.into_iter().flat_map(|r| r.2).collect();
    assert!(bad.is_empty(), "differences in {bad:?}");
    assert!(steps >= least[0] && lines >= least[1], "{steps} {lines}");
}

/// The other languages, other windows, choices that differ from the race that runs, few results, odd times, a clock beside the frame time, ESC on
/// every page, drivers who arrive late (`ui-career_more.py`).
#[test]
fn more_states_like_the_original() {
    like_the_original("ui-career_more.bin", 4, [2000, 50_000]);
}

/// DRIVER RATING until its bars have drained and grown, a new rating too, and REWARDS until the pictures of tracks and challenges have come (`ui-career_long.py`).
#[test]
fn pages_that_stand_for_a_while() {
    like_the_original("ui-career_long.bin", 4, [1000, 40_000]);
}

/// `FR3_UI_CAREER` names further files of the probes.
#[test]
fn screens_like_the_original() {
    if let Ok(files) = std::env::var("FR3_UI_CAREER") {
        let play = |file| play(&std::fs::read_to_string(file).unwrap()).2;
        let bad: Vec<_> = files.split_whitespace().flat_map(play).collect();
        assert!(bad.is_empty(), "differences in {bad:?}");
        return;
    }
    like_the_original("ui-career_screens.bin", 4, [3000, 100_000]);
}

/// 20 pages of the running game with its own files, loader and main loop.
#[test]
fn screens_like_the_running_game() {
    like_the_original("ui-career_live.bin", 1, [600, 14_000]);
}

/// INSTRUCTIONS, TROPHY COLLECTION and REWARDS one after the other in the running game with its own files (`ui_loader_live_pages.py`): after each pass
/// the models that are there, where they stand, how far they are turned, and the files that are still waiting. `FR3_UI_MODELS` names another file.
#[test]
fn models_like_the_running_game() {
    let golden = std::env::var("FR3_UI_MODELS").map_or_else(
        |_| common::data("ui_loader_live_pages.bin"),
        |f| std::fs::read_to_string(f).unwrap(),
    );
    let input = fr3_input::Input::new(&*common::files()).unwrap();
    let mut p = Player::new([640, 480], input, State::new(&common::game, 0));
    let (mut title, mut op, mut passes, mut models, mut waits) = ("", "", 0, 0, 0);
    let mut bad: Vec<&str> = Vec::new();
    for line in golden.lines() {
        if let Some(head) = line.strip_prefix("= ") {
            title = head;
        } else if let Some(step) = line.strip_prefix("> ") {
            op = step;
            p.step(step);
        } else if let Some(original) = line.strip_prefix("models ") {
            let mut ours = vec![p.ui.ctl.loader.waiting().to_string()];
            let views = p.ui.ctl.views.iter().filter_map(|v| {
                let name = v.model()?.to_uppercase();
                Some(format!("{name}:{}:{}", bits([v.translation[0]]), bits([v.rotation[0]])))
            });
            ours.extend(views);
            let mut original: Vec<_> = original.split(' ').collect();
            original[1..].sort_unstable();
            ours[1..].sort_unstable();
            passes += 1;
            models += original.len() - 1;
            waits += usize::from(original[0] != "0");
            if ours != original && !bad.contains(&title) {
                println!("{title}, line {passes}, {op}: port {ours:?}, original {original:?}");
                bad.push(title);
            }
        }
    }
    println!("{passes} passes, {models} models, {waits} passes with files that wait");
    assert!(bad.is_empty(), "differences in {bad:?}");
    assert!(
        passes > 1000 && models > 1000 && waits > 300,
        "{passes} {models} {waits}"
    );
}

/// 0x4bcbcf: module 0x36 pushes 0x4a53b0, which asks for the menu set of player 2 ([0x5918e8] = 1); 0x4a53d0 makes it player 1's again with the
/// next page.
#[test]
fn player_2_has_his_own_pause_menu() {
    use fr3_input::Context::Menu;
    let input = fr3_input::Input::new(&*common::files()).unwrap();
    let mut p = Player::new([640, 480], input, State::new(&common::game, 0));
    (p.state.flow.race.mode, p.state.flow.current.mode) = (1, 1);
    for (page, keys) in [
        (Module::PauseOptionsPlayer1, Menu(0)),
        (Module::PauseOptionsPlayer2, Menu(1)),
        (Module::RaceResults, Menu(0)),
    ] {
        p.step(&format!("open {}", page as i32));
        assert_eq!(p.input.context(), keys, "{page:?}");
    }
}

/// What the running game's 0x401b80 writes for `%0.0f` and `%0.1f`; the only cases of 508 where Rust's own rounding differs are the halves.
#[test]
fn decimals_like_the_running_game() {
    for (value, places, text) in [
        (0.5, 0, "1"),
        (1.5, 0, "2"),
        (2.5, 0, "3"),
        (128.5, 0, "129"),
        (180.5, 0, "181"),
        (99.95, 0, "100"),
        (0.25, 1, "0.3"),
        (0.75, 1, "0.8"),
        (0.05, 1, "0.1"),
        (0.35, 1, "0.3"),
        (12.25, 1, "12.3"),
        (497.25, 1, "497.3"),
        (0.0, 1, "0.0"),
    ] {
        assert_eq!(
            super::records::decimal(f64::from(value as f32), places),
            text,
            "{value}"
        );
    }
}
