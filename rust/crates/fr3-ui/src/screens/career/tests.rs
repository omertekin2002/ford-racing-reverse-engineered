//! Every screen of the group against the original's own code (`scripts/reference/probes/ui-career_port.py`): random careers, keys and
//! frame times; after each key and each pass all sounds, values, primitives and all words of all objects are compared.

use crate::engine::tests::common;
use crate::engine::{Assets, InputMode, Object, Texture, Tree};
use crate::{Context, Direction, FlowView, Module, Outcome, Ui};
use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::{Picture, Prim};
use fr3_base::r;
use fr3_career::Career;
use fr3_career::rewards::Reward;
use fr3_career::unlock::Item;
use fr3_sim::World;
use std::collections::{BTreeMap, HashMap};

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

fn number(s: &str) -> i32 {
    s.parse().unwrap_or_else(|_| panic!("{s}"))
}

fn numbers(s: &str) -> Vec<i32> {
    s.split(',').map(number).collect()
}

fn float(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

/// `kind:index`, or `-`.
fn reward(s: &str) -> Option<Reward> {
    let (kind, index) = s.split_once(':')?;
    let kind = Item::from_number(number(kind))?;
    Some(Reward {
        kind,
        index: number(index) as usize,
    })
}

/// The state that a `state` line describes.
#[derive(Clone)]
struct State {
    career: Career,
    flow: FlowView,
    world: World,
    in_race: bool,
}

impl State {
    fn new() -> Self {
        let image = concat!(env!("CARGO_MANIFEST_DIR"), "/../fr3-sim/tests/data/japbf_racing.bin");
        let image = std::fs::read(image).unwrap();
        Self {
            career: Career::new(&common::game, 0).unwrap(),
            flow: FlowView::default(),
            world: World::load(&fr3_base::mem::Image::state(&image, "start").unwrap()).unwrap(),
            in_race: false,
        }
    }

    fn read(&mut self, line: &str) {
        const SLOT: usize = 1;
        let v: BTreeMap<&str, &str> = line.split(' ').filter_map(|w| w.split_once('=')).collect();
        let int = |k: &str| number(v[k]);
        let c = &mut self.career;
        c.current = Some(SLOT);
        let p = &mut c.profiles[SLOT];
        p.level = int("level");
        p.help_seen[1..].copy_from_slice(&numbers(v["help"]));
        p.units = int("units");
        let skills: Vec<f32> = v["skills"].split(',').map(float).collect();
        [p.best_drift, p.best_wheelspin, p.best_air] = skills.try_into().unwrap();
        let name = v["name"].replace('_', " ");
        p.name.set(&name);
        p.high_score_name.set(&name);
        p.cup_results[1..].copy_from_slice(&numbers(v["cups"]));
        p.challenge_results.fill(0);
        for w in v["challenges"].split(',') {
            let (i, x) = w.split_once(':').unwrap();
            p.challenge_results[number(i) as usize] = number(x);
        }
        for (row, text) in p.liveries.iter_mut().zip(v["liveries"].split('/')) {
            *row = numbers(text).into_iter().map(|l| l as u8).collect();
        }
        p.update_rating();
        let n = numbers(v["progress"]);
        let cup = &mut c.cups[SLOT];
        cup.active = n[0] != 0;
        [cup.car, cup.cup, cup.rounds_raced, cup.livery] = [n[1], n[2], n[3], n[4]];
        for (row, places) in cup.places.iter_mut().zip(n[5..].chunks(6)) {
            row.copy_from_slice(places);
        }
        for t in 1..13 {
            let digits = v[format!("open{t}").as_str()].as_bytes();
            let bit = |i: usize| {
                let digit = digits.len().checked_sub(1 + i / 4).map_or(b'0', |at| digits[at]);
                (digit as char).to_digit(16).unwrap() >> (i % 4) & 1
            };
            for (i, b) in c.unlocks.lists[t].iter_mut().enumerate() {
                *b = *b & !(1 << SLOT) | (bit(i) as u8) << SLOT;
            }
        }
        for row in c.records[SLOT].places.iter_mut().flatten() {
            *row = Default::default();
        }
        for w in v["records"].split(',') {
            let f: Vec<&str> = w.split(':').collect();
            let place = number(f[0]) as usize * 8 + number(f[1]) as usize;
            let row = &mut c.records[SLOT].places[place][number(f[2]) as usize];
            (row.used, row.player, row.new) = (f[3] == "1", f[4] == "1", f[5] == "1");
            row.time = number(f[6]);
            row.car = c.content.cars[number(f[7]) as usize].text;
            row.name.set(&f[8].replace('_', " "));
        }
        let f = &mut self.flow;
        (f.flow, f.single_type) = (int("flow"), int("kind"));
        f.from_back = int("back") == 1;
        f.replay_valid = int("replay") == 1;
        (f.reward, f.other_reward) = (reward(v["reward"]), reward(v["other"]));
        f.race.mode = int("mode");
        f.race.track = int("track") as usize;
        f.current.car = int("car") as usize;
        f.current.cup = int("cup");
        f.current.mode = int("mode");
        f.current.track = f.race.track;
        let driver = |w: &str| {
            let f: Vec<&str> = w.split(':').collect();
            crate::NetworkPlace {
                name: f[0].replace('_', " "),
                place: number(f[1]),
                time: float(f[2]),
            }
        };
        f.network = v["network"].split('/').filter(|w| *w != "-").map(driver).collect();
        let raw = v["results"].as_bytes();
        let word = |i: usize| {
            let byte = |j: usize| std::str::from_utf8(&raw[8 * i + 2 * j..8 * i + 2 * j + 2]).unwrap();
            i32::from_le_bytes(std::array::from_fn(|j| u8::from_str_radix(byte(j), 16).unwrap()))
        };
        let real = |i: usize| f32::from_bits(word(i) as u32);
        let w = &mut self.world;
        let res = &mut w.flow.results;
        res.won = word(0);
        res.finished = [word(1), word(2)];
        [res.needed, res.done, res.humans] = [word(3), word(4), word(5)];
        [res.gates_hit, res.gates_missed, res.gates_passed, res.combos] = [word(6), word(7), word(8), word(9)];
        res.position = [word(10), word(11)];
        [res.time_left, res.time_limit] = [real(12), real(13)];
        res.best_lap = [real(15), real(16)];
        res.winner = word(18);
        self.in_race = int("race") == 1;
        w.flow.race_state = if self.in_race { 3 } else { 4 };
        w.clock.replay_mode = if v["playing"] == "1" { 3 } else { 1 };
        let car = w.session.players[0].unwrap();
        let record = w.cars[car.i()].record.unwrap();
        w.db.cars[record.i()].class = c.content.cars[f.current.car].class;
    }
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
            "pass" => outcome = ui.frame(cx, &mut sounds),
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
    let state = State::new();
    let (mut steps, mut compared, mut bad) = (0, 0, Vec::new());
    let mut running: Option<(String, Player)> = None;
    while let Some(head) = lines.next() {
        let (title, size) = head.strip_prefix("= ").unwrap().split_once(" | ").unwrap();
        let size: Vec<u32> = size.split(' ').map(|v| v.parse().unwrap()).collect();
        // `live0`, `live1` ..: a run of the game shows many pages, with one message box for all of them
        let live = title.starts_with("live");
        let run = title.split(' ').next().unwrap().to_owned();
        let same = running.take().filter(|(of, _)| *of == run);
        let mut p = same.map_or_else(
            || Player::new([size[0], size[1]], input.clone(), state.clone()),
            |(_, p)| p,
        );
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
