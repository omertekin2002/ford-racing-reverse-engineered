//! The pages against the original's code in the emulator (`scripts/reference/probes/ui-race-setup_port.py`): after every pass what is drawn, the sounds,
//! the speech, the way out and every word of every object.

use super::turntable;
use crate::engine::tests::common;
use crate::engine::{Assets, InputMode, Kind, Node, Object, Texture, Tree};
use crate::{Context, FlowView, Module, Outcome, Ui, screens};
use fr3_api::input::{Action, InputEvent, Phase, RawInput, Source};
use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::{DrawList, Picture, Prim};
use fr3_career::Career;
use fr3_career::text::Texts;
use fr3_career::unlock::Item;
use fr3_input::Context as Keys;
use fr3_input::Devices;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn bits(v: impl IntoIterator<Item = f32>) -> String {
    let words: Vec<_> = v.into_iter().map(|v| format!("{:08x}", v.to_bits())).collect();
    words.join(" ")
}

fn texture(assets: &Assets, t: Texture) -> String {
    let registered = assets.textures.by_index(i32::from(t.0)).is_some();
    match t {
        t if t == assets.icons.enter => "enter".into(),
        t if t == assets.icons.escape => "escape".into(),
        t if t == assets.icons.key_c => "c".into(),
        Texture(n) if registered => n.to_string(),
        t => assets.textures.info(t).name.clone(),
    }
}

fn drawn(list: &DrawList, assets: &Assets, screen: [i32; 2], names: &mut HashMap<Picture, String>) -> Vec<String> {
    let mut clip = bits([0.0, 0.0, screen[0] as f32, screen[1] as f32]);
    let mut out = Vec::new();
    for (_, p) in &list.prims {
        out.push(match p {
            Prim::Clip(Some(c)) => {
                clip = bits([c.x0, c.y0, c.x1, c.y1]);
                continue;
            }
            Prim::Fill { rect, colour } => {
                let e = [rect.x0, rect.y0, rect.x1, rect.y1].map(|v| v as i32);
                format!("fill {} {} {} {} {colour:08x}", e[0], e[1], e[2], e[3])
            }
            Prim::Picture {
                picture,
                corners,
                colour,
                ..
            } => {
                let name = names.entry(picture.clone()).or_insert_with(|| {
                    let mut known = (1..).map(Texture);
                    let found = known.find(|&t| assets.textures.info(t).picture == *picture);
                    texture(assets, found.expect("a known picture"))
                });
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
                common::repr(Some(text)),
                bits([*x, *y]),
                bits(*about),
                bits([*scale])
            ),
            Prim::Model(m) => {
                let [x, y, z] = m.translation;
                format!("model {} {} {}", m.shape, m.livery, bits([m.turn, x, y, z]))
            }
            other => panic!("{other:?}"),
        });
    }
    out
}

/// The names of the objects as the probe writes them: rows of lists by their place, the message box apart.
fn names(t: &Tree, fixed: usize) -> BTreeMap<u32, String> {
    let mut out = BTreeMap::new();
    let mut boxed = 0;
    for o in t.objects() {
        let list = t.parent(o).filter(|&p| t[p].kind == Kind::ListBox);
        let name = match list {
            _ if (o.0 as usize) < fixed => o.0.to_string(),
            Some(list) => {
                let place = t[list].children.iter().position(|&c| c == o);
                format!("{}.{}", list.0, place.expect("a child of its parent"))
            }
            None => {
                boxed += 1;
                format!("box{}", boxed - 1)
            }
        };
        out.insert(o.0, name);
    }
    out
}

/// What the probe compares of an object: the words of its memory by offset, and what stands for its pointers.
#[derive(Clone, Default, PartialEq)]
struct Memory {
    words: Vec<(u32, u32)>,
    pointers: BTreeMap<String, String>,
}

impl Memory {
    fn of(t: &Tree, o: Object, names: &BTreeMap<u32, String>, assets: &Assets) -> Self {
        let n = &t[o];
        let mut pointers = BTreeMap::new();
        let pictures: [u32; 3] = match n.kind {
            Kind::Graphic => [0x128, 0x130, 0x12c],
            _ => [0x164, 0x16c, 0x168],
        };
        for (at, p) in pictures.iter().zip(n.textures) {
            if let Some(p) = p {
                pointers.insert(format!("{at:x}"), format!("@{}", texture(assets, p)));
            }
        }
        for (at, l) in (0x1a4..).step_by(4).zip(&n.links) {
            if let Some(l) = l {
                pointers.insert(format!("{at:x}"), format!("#{}", names[&l.0]));
            }
        }
        let text = match n.kind {
            Kind::Basic | Kind::Graphic => None,
            _ => n.text.as_deref(),
        };
        pointers.insert("text".into(), common::repr(text));
        let kids: Vec<_> = n.children.iter().map(|c| names[&c.0].as_str()).collect();
        pointers.insert("kids".into(), kids.join(","));
        let words = common::words(n);
        Self { words, pointers }
    }

    /// What differs from an earlier state, as the probe writes it. A word that is that of a new object of the kind is not written.
    fn changes(&self, old: Option<&Self>, template: &[(u32, u32)]) -> String {
        let (mut new, mut gone) = (Vec::new(), Vec::new());
        for (i, (&(at, v), usual)) in self.words.iter().zip(template).enumerate() {
            let before = old.map_or(usual.1, |o| o.words[i].1);
            if v == before {
                continue;
            }
            if v == usual.1 {
                gone.push(format!("-{at:x}"));
            } else {
                new.push(format!("{at:x}={v:x}"));
            }
        }
        let before = |k: &str| old.and_then(|o| o.pointers.get(k));
        for (k, v) in &self.pointers {
            if before(k) != Some(v) {
                new.push(format!("{k}={v}"));
            }
        }
        for k in old.iter().flat_map(|o| o.pointers.keys()) {
            if !self.pointers.contains_key(k) {
                gone.push(format!("-{k}"));
            }
        }
        new.sort();
        gone.sort();
        new.append(&mut gone);
        new.join(" ")
    }
}

/// The words of a new object, which has no colour clock of its own yet.
fn template(kind: Kind, screen: [i32; 2]) -> Vec<(u32, u32)> {
    let mut words = common::words(&Node::new(kind, screen));
    if kind != Kind::Text
        && let Some(w) = words.iter_mut().find(|w| w.0 == 0xa8)
    {
        w.1 = 0x100;
    }
    words
}

/// FNV-1a.
fn hash(text: &str) -> String {
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{h:016x}")
}

struct Player {
    ui: Ui,
    career: Career,
    input: fr3_input::Input,
    flow: FlowView,
    module: Module,
    assets: Option<Arc<Assets>>,
    pictures: HashMap<Picture, String>,
    screen: [i32; 2],
    fixed: usize,
    seen: BTreeMap<String, Memory>,
    templates: HashMap<Kind, Vec<(u32, u32)>>,
    over: bool,
    mode: (bool, &'static str),
}

/// What all pages share, by the size of the window.
type Known = HashMap<[i32; 2], (Arc<Assets>, Arc<Texts>)>;

/// Number behind a word of the head line.
fn number(head: &str, word: &str) -> usize {
    let mut words = head.split(' ').skip_while(|w| *w != word).skip(1);
    words.next().unwrap().parse().unwrap()
}

impl Player {
    fn new(line: &str, records: &[&str], input: &fr3_input::Input, career: &Career, known: &mut Known) -> Self {
        let parts: Vec<&str> = line.split(" | ").collect();
        let head = parts[1];
        let mut career = career.clone();
        career.current = Some(0);
        let mut profile = fr3_career::profile::Profile::new(&career.content);
        profile.level = number(head, "level") as i32;
        profile.catch_up = number(head, "catch") != 0;
        profile.help_seen = [number(head, "help") as i32; 5];
        for line in records {
            if let Some(name) = line.strip_prefix("name ") {
                profile.high_score_name.set(name);
                continue;
            }
            let f: Vec<&str> = line.split(' ').collect();
            let int = |i: usize| f[i].parse::<i32>().unwrap();
            let row = &mut career.records[0].places[(int(1) * 8 + int(2)) as usize][int(3) as usize];
            (row.used, row.time, row.car) = (true, int(4), int(5));
            row.name.set(f[6]);
        }
        career.profiles[0] = profile;
        let sizes = [
            (Item::Car, career.content.cars.len()),
            (Item::Liveries, career.content.cars.len()),
            (Item::Track, career.content.tracks.len()),
            (Item::GameMode, 12),
        ];
        for (item, count) in sizes {
            (0..count).for_each(|i| career.unlocks.set(0, item, i, true));
        }
        for lock in parts[2].split(' ').filter(|l| !l.is_empty()) {
            let (kind, list) = lock.split_once(':').unwrap();
            let item = Item::from_number(kind.parse().unwrap()).unwrap();
            for i in list.split(',') {
                career.unlocks.set(0, item, i.parse().unwrap(), false);
            }
        }
        let cars = head.split(' ').skip_while(|w| *w != "cars").nth(1).unwrap();
        let cars: Vec<usize> = cars.split(',').map(|c| c.parse().unwrap()).collect();
        let cars = [cars[0].checked_sub(1), cars[1].checked_sub(1)];
        career.cups[0].car = cars[0].unwrap_or(0) as i32;
        let mut flow = FlowView {
            flow: number(head, "flow") as i32,
            single_type: 3,
            cars,
            network_class: number(head, "net") as i32,
            ..FlowView::default()
        };
        flow.race.mode = number(head, "mode") as i32;
        for p in 0..1 + i32::from(flow.flow == 3) {
            flow.race.add_player(p, 0, 0);
        }
        let module = match head.split(' ').nth(1).unwrap() {
            "3" => Module::CollectionMode,
            "1" => Module::CarSelect,
            "5" => Module::CompetitionCarSelect,
            "29" => Module::NetCarSelect,
            "63" => Module::TrackSelect,
            "57" => Module::RaceOptions,
            "26" => Module::LoadingRace,
            other => panic!("{other}"),
        };
        let size: Vec<i32> = parts[3].split(' ').map(|v| v.parse().unwrap()).collect();
        let mut player = Self {
            ui: Ui::new(common::files()),
            career,
            input: input.clone(),
            flow,
            module,
            assets: None,
            pictures: HashMap::new(),
            screen: [size[0], size[1]],
            fixed: 0,
            seen: BTreeMap::new(),
            templates: HashMap::new(),
            over: false,
            mode: (false, "-"),
        };
        // fonts and names of pictures are read once for a size, as the box is made
        let screen = player.screen;
        let (assets, texts) = known.entry(screen).or_insert_with(|| {
            let texts = Arc::new(player.career.content.texts.clone());
            (common::assets(&texts, screen), texts)
        });
        player.ui.ctl.message.build(assets, texts, screen);
        player.ui.shared = Some((assets.clone(), texts.clone()));
        let last = number(head, "last").checked_sub(1);
        player.with(|ui, cx| {
            let screen = match module {
                // the page keeps the last track from visit to visit
                Module::TrackSelect => Box::new(super::track::TrackSelect::with_last(last)),
                _ => screens::screen(module),
            };
            ui.screen(screen, cx);
        });
        player.assets = player.ui.shared.clone().map(|s| s.0);
        player.fixed = player.ui.loaded[0].tree.objects().count();
        player
    }

    fn with<T>(&mut self, f: impl FnOnce(&mut Ui, &mut Context) -> T) -> T {
        self.with_dt(0.0, f)
    }

    fn with_dt<T>(&mut self, dt: f32, f: impl FnOnce(&mut Ui, &mut Context) -> T) -> T {
        let mut cx = Context {
            career: &mut self.career,
            world: None,
            flow: &self.flow,
            input: &mut self.input,
            window: self.screen.map(|v| v as u32),
            dt,
        };
        f(&mut self.ui, &mut cx)
    }

    /// One line of the script and what came of it.
    fn step(&mut self, op: &str) -> Vec<String> {
        let mut f = op.split(' ');
        let mut out = Vec::new();
        let mut outcome = Outcome::Open;
        let mut sounds = Vec::new();
        let mut draws = false;
        match f.next().unwrap() {
            "load" => {}
            // what the gameflow has noted between two visits
            "set" => {
                self.flow.race.mode = f.next().unwrap().parse().unwrap();
                let mut cars = f.next().unwrap().split(',').map(|c| c.parse::<usize>().unwrap());
                self.flow.cars = std::array::from_fn(|_| cars.next().unwrap().checked_sub(1));
            }
            "open" => {
                self.flow.from_back = f.next() == Some("1");
                self.over = false;
                // random keys can leave a page in its exit animation, which the game never does; the probe clears 0x5918cc then
                self.ui.ctl.deferred = false;
                let module = self.module;
                self.with(|ui, cx| ui.open(module, cx, false));
                sounds = std::mem::take(&mut self.ui.sounds);
            }
            "pass" => {
                let dt = f32::from_bits(u32::from_str_radix(f.next().unwrap(), 16).unwrap());
                let (events, raw, devices) = keys(f);
                // only for the keys that a page asks for itself
                self.input.poll(&devices, None, dt);
                let over = self.over;
                (outcome, sounds, draws) = self.with_dt(dt, |ui, cx| {
                    let mut sounds = Vec::new();
                    if over {
                        return (Outcome::Open, sounds, false);
                    }
                    ui.input(&events, &raw, cx);
                    match ui.outcome() {
                        Outcome::Open => (ui.frame(cx, &mut sounds), sounds, true),
                        end => (end, std::mem::take(&mut ui.sounds), false),
                    }
                });
                // of the next pass
                self.ui.load_files();
            }
            other => panic!("{other}"),
        }
        for s in sounds {
            out.push(match s {
                SoundEvent::Ui(s) => format!("sound {}", s as i32),
                SoundEvent::Speech { line, .. } => format!("speech {}", line.0),
                SoundEvent::SpeechStop => "speech stop".into(),
                other => panic!("{other:?}"),
            });
        }
        match outcome {
            Outcome::Open => {}
            Outcome::Back => out.push("module 1".into()),
            Outcome::Quit => panic!("no page of the setup ends the game"),
            Outcome::Done(values) => {
                out.extend(values.iter().map(|v| format!("value {} {}", v.kind, v.number)));
                out.push("module 2".into());
            }
        }
        self.over |= out.iter().any(|l| l.starts_with("module "));
        let keys = match self.input.context() {
            Keys::CarPage => "car",
            Keys::TrackPage => "track",
            _ => "-",
        };
        let mode = (self.ui.ctl.input == InputMode::Ignored, keys);
        if mode != self.mode {
            self.mode = mode;
            out.push(format!("= input {} keys {keys}", if mode.0 { "off" } else { "on" }));
        }
        let assets = self.assets.clone().unwrap();
        if draws {
            out.extend(drawn(&self.ui.list, &assets, self.screen, &mut self.pictures));
        }
        let mut changes = self.changes(&assets);
        changes.sort();
        out.append(&mut changes);
        out
    }

    fn changes(&mut self, assets: &Assets) -> Vec<String> {
        let tree = &self.ui.loaded[0].tree;
        let names = names(tree, self.fixed);
        let mut now = BTreeMap::new();
        let mut out = Vec::new();
        for o in tree.objects() {
            let name = &names[&o.0];
            let memory = Memory::of(tree, o, &names, assets);
            let old = self.seen.get(name);
            if old != Some(&memory) {
                let kind = tree[o].kind;
                let template = self
                    .templates
                    .entry(kind)
                    .or_insert_with(|| template(kind, self.screen));
                out.push(format!("~ #{name} {}", memory.changes(old, template)));
            }
            now.insert(name.clone(), memory);
        }
        self.seen = now;
        out
    }
}

/// Keys of a pass as the poll gives them.
fn keys<'a>(names: impl Iterator<Item = &'a str>) -> (Vec<InputEvent>, Vec<RawInput>, Devices) {
    let (mut events, mut raw, mut devices) = (Vec::new(), Vec::new(), Devices::default());
    for name in names {
        let action = match name {
            "up" => Action::Up,
            "down" => Action::Down,
            "left" => Action::Left,
            "right" => Action::Right,
            "enter" => Action::Select,
            "back" => Action::Back,
            "c" => Action::Cheat,
            _ => {
                match name {
                    "pgup" => devices.keys[0xc9] = true,
                    "pgdn" => devices.keys[0xd1] = true,
                    "[" => devices.keys[0x1a] = true,
                    "]" => devices.keys[0x1b] = true,
                    "wheelup" => raw.push(RawInput::MouseWheel(1.0)),
                    "wheeldown" => raw.push(RawInput::MouseWheel(-1.0)),
                    other => panic!("{other}"),
                }
                continue;
            }
        };
        events.push(InputEvent {
            player: 0,
            action,
            phase: Phase::Pressed,
            value: 1.0,
            source: Source::Keyboard,
            control: 0,
        });
    }
    (events, raw, devices)
}

/// A head line and what follows it.
struct Scenario<'a> {
    head: &'a str,
    lines: Vec<&'a str>,
}

/// Lines of a file of the probe: the profile, then the scenarios, which run side by side. Returns steps and scenarios played.
fn play(text: &str) -> (usize, usize) {
    let input = fr3_input::Input::new(&*common::files()).unwrap();
    let only = std::env::var("FR3_SETUP_ONLY").unwrap_or_default();
    let (mut records, mut scenarios) = (Vec::new(), Vec::<Scenario>::new());
    let mut language = "EN";
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("language ") {
            language = name;
        } else if line.starts_with("= ") && line.contains(" | ") {
            let lines = Vec::new();
            scenarios.push(Scenario { head: line, lines });
        } else if let Some(s) = scenarios.last_mut() {
            s.lines.push(line);
        } else {
            records.push(line);
        }
    }
    // the original read another language file in the place of the English one
    let game = |path: &str| common::game(&path.replace("TLATE_EN", &format!("TLATE_{language}")));
    let career = Career::new(&game, 0).unwrap();
    scenarios.retain(|s| s.head.contains(&only));
    let next = AtomicUsize::new(0);
    let (records, scenarios) = (&records, &scenarios);
    let results: Vec<(usize, usize)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let (career, input, next) = (career.clone(), input.clone(), &next);
                scope.spawn(move || {
                    let (mut steps, mut bad, mut known) = (0, 0, Known::new());
                    while let Some(s) = scenarios.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let (n, same) = play_one(s, records, &input, &career, &mut known);
                        steps += n;
                        bad += usize::from(!same);
                    }
                    (steps, bad)
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let (steps, bad) = results.into_iter().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!("{} scenarios, {steps} steps", scenarios.len());
    assert_eq!(bad, 0, "scenarios with differences");
    (steps, scenarios.len())
}

/// Plays a scenario to its end or to the first difference. Returns the steps and whether all was the same.
fn play_one(
    scenario: &Scenario,
    records: &[&str],
    input: &fr3_input::Input,
    career: &Career,
    known: &mut Known,
) -> (usize, bool) {
    let head = scenario.head;
    let mut player = Player::new(head, records, input, career, known);
    let mut lines = scenario.lines.iter().copied().peekable();
    let mut steps = 0;
    while lines.peek().is_some() {
        // in the text itself what the file and the init function have made stands before the first step
        let op = lines.next_if(|l| l.starts_with("> ")).unwrap_or("> load");
        let (op, hashed) = op.split_once(" | ").map_or((op, None), |(op, h)| (op, Some(h)));
        let op = &op[2..];
        let mut original = Vec::new();
        while let Some(l) = lines.next_if(|l| !l.starts_with("> ")) {
            original.push(l);
        }
        let mut ours = player.step(op);
        if head.starts_with("= live ") {
            // the running game was asked for its objects only
            ours.retain(|l| l.starts_with("~ "));
        } else if head.starts_with("= draws ") {
            ours.retain(|l| group(l) == 4);
        }
        steps += 1;
        let same = match hashed {
            Some(h) => hash(&ours.join("\n")) == h,
            None => {
                original.sort_by_key(|l| group(l));
                let from = original
                    .iter()
                    .position(|l| l.starts_with("~ "))
                    .unwrap_or(original.len());
                original[from..].sort_unstable();
                ours == original
            }
        };
        if same {
            continue;
        }
        let mut report = format!("{head}\n  step {steps}: {op}\n");
        if hashed.is_none() {
            let mut pick = |who: &str, a: &[&str], b: &[&str]| {
                for l in a.iter().filter(|l| !b.contains(l)).take(6) {
                    report += &format!("  {who} {l}\n");
                }
            };
            let ours: Vec<&str> = ours.iter().map(String::as_str).collect();
            pick("port    ", &ours, &original);
            pick("original", &original, &ours);
        }
        print!("{report}");
        return (steps, false);
    }
    (steps, true)
}

fn group(l: &str) -> usize {
    let groups: [&[&str]; 6] = [
        &["sound ", "speech "],
        &["value "],
        &["module "],
        &["= input"],
        &["fill ", "picture ", "text ", "model "],
        &["~ "],
    ];
    let has = |g: &&[&str]| g.iter().any(|p| l.starts_with(p));
    groups.iter().position(has).expect("a known line")
}

/// Every page with keys that reach every state. `FR3_SETUP_TRACE` names a file with the text itself, which shows what differs.
#[test]
fn pages_like_the_original() {
    if let Ok(file) = std::env::var("FR3_SETUP_TRACE") {
        play(&std::fs::read_to_string(file).unwrap());
        return;
    }
    let (steps, scenarios) = play(&common::data("ui-race-setup_pages.bin"));
    assert!(steps > 10_000 && scenarios > 50, "{steps} {scenarios}");
}

/// The running game: the words of all objects of the four pages after every pass, also for a cup and a network game (`ui-race-setup_live_pages.py`).
#[test]
fn pages_like_the_running_original() {
    let (steps, scenarios) = play(&common::data("ui-race-setup_live.bin"));
    assert!(steps > 5000 && scenarios == 22, "{steps} {scenarios}");
}

/// Keys at random from random states, with things that are locked (`ui-race-setup_port.py ui-race-setup_walks.bin walks 1 12`).
#[test]
fn random_keys_like_the_original() {
    let (steps, scenarios) = play(&common::data("ui-race-setup_walks.bin"));
    assert!(steps > 5000 && scenarios > 20, "{steps} {scenarios}");
}

/// Nothing unlocked, a cup with one car and other corners, then visit after visit with other choices in between, at more sizes of the window
/// (`ui-race-setup_port.py ui-race-setup_more.bin more 4 3`).
#[test]
fn corners_and_long_walks_like_the_original() {
    let (steps, scenarios) = play(&common::data("ui-race-setup_more.bin"));
    assert!(steps > 5000 && scenarios == 16, "{steps} {scenarios}");
}

/// Length of every car, from the running game: what 0x43e360 finds and where the page puts it.
#[test]
fn cars_stand_where_the_running_original_puts_them() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ui-race-setup_cars.txt");
    let golden = std::fs::read_to_string(path).unwrap();
    let mut cars = 0;
    for line in golden.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let depth = turntable::depth(&common::files(), f[1]).unwrap();
        assert_eq!(bits(depth), format!("{} {}", f[2], f[3]), "{line}");
        cars += 1;
    }
    assert_eq!(cars, 148);
}

#[test]
fn times_of_records_like_the_original() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ui-race-setup_times.txt");
    let golden = std::fs::read_to_string(path).unwrap();
    for line in golden.lines() {
        let (seconds, text) = line.split_once(' ').unwrap();
        let seconds = f32::from_bits(u32::from_str_radix(seconds, 16).unwrap());
        assert_eq!(super::track::time(seconds), text, "{line}");
    }
}

/// The running game with its own files: in which pass a car stands on the table, and where, with keys that come while it still loads
/// (`ui_loader_live.py`).
#[test]
fn cars_come_in_the_pass_of_the_running_original() {
    let text = include_str!("../../../tests/data/ui_loader_live.txt");
    let mut lines = text.lines();
    let input = fr3_input::Input::new(&*common::files()).unwrap();
    let career = Career::new(&common::game, 0).unwrap();
    let mut player = Player::new(lines.next().unwrap(), &[], &input, &career, &mut Known::new());
    let (mut passes, mut empty, mut before) = (0, 0, "-");
    for line in lines {
        if let Some(op) = line.strip_prefix("> ") {
            player.step(op);
        } else if let Some(original) = line.strip_prefix("table ") {
            passes += 1;
            let mut models = player.ui.list.prims.iter().filter_map(|(_, p)| match p {
                Prim::Model(m) => Some(bits([m.translation[0]])),
                _ => None,
            });
            // the picture shows the place of the pass before; the pass that makes the model does not draw it
            let ours = models.next_back().unwrap_or("-".into());
            let wanted = if original == "-" { "-" } else { before };
            assert_eq!(ours, wanted, "pass {passes}");
            before = original;
            empty += u32::from(original == "-");
        } else if let Some(n) = line.strip_prefix("trophy ") {
            // the pass that reads the last file finds the model in its drawing
            assert_eq!(n, "10");
        }
    }
    assert!(passes == 279 && empty > 100, "{passes} {empty}");
}
