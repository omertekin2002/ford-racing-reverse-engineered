//! The network pages against the original's code (`scripts/reference/probes/multiplayer_screens.py`): after every key and every pass the sounds, the end of
//! the page with its values, what it wants from the network, everything drawn and every word of every object.

use crate::engine::tests::{common, fields, shifted, texture};
use crate::engine::textures::Texture;
use crate::engine::{Assets, Kind, Object, Tree};
use crate::{
    Context, FlowView, Module, NetAction, NetDriver, NetFound, NetSearch, NetSession, NetSettings, Outcome, Ui,
};
use fr3_api::input::{Action, InputEvent, Phase, RawInput, Source};
use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::{Blend, Prim};
use fr3_career::Career;
use fr3_input::Input;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

const MODULES: [Module; 10] = [
    Module::NetMenu,
    Module::NetCreate,
    Module::NetAlterSettings,
    Module::NetLobby,
    Module::NetQuickSearch,
    Module::NetOptiSearchSettings,
    Module::NetOptiSearch,
    Module::NetOptiMatchList,
    Module::NetConnectingToServer,
    Module::EnterGameServer,
];

fn bits(v: impl IntoIterator<Item = f32>) -> String {
    let v: Vec<_> = v.into_iter().map(|v| format!("{:08x}", v.to_bits())).collect();
    v.join(" ")
}

fn float(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

fn numbers(s: &str) -> Vec<i32> {
    s.split(',').map(|v| v.parse().unwrap()).collect()
}

/// Pictures that have no number in the scripts go by their name.
fn picture(assets: &Assets, t: Texture) -> String {
    let name = texture(assets, t);
    match name.parse::<i32>() {
        Ok(n) if assets.textures.by_index(n).is_none() => assets.textures.info(t).name.replace(' ', "_"),
        _ => name,
    }
}

fn settings(v: &[i32]) -> NetSettings {
    NetSettings {
        track: v[0] as usize,
        class: v[1],
        collisions: v[2] != 0,
        laps: v[3],
    }
}

fn session(text: &str) -> Option<NetSession> {
    let mut parts = text.split(';');
    let v = numbers(parts.next().filter(|p| *p != "-")?);
    let driver = |d: &str| {
        let (name, rest) = d.split_once(',').unwrap();
        let v = numbers(rest);
        NetDriver {
            name: name.into(),
            status: v[0],
            car: usize::try_from(v[1]).ok().map(|car| (car, v[2] as u8)),
        }
    };
    Some(NetSession {
        host: v[0] != 0,
        connected: v[1] != 0,
        settings: settings(&v[2..]),
        places: std::array::from_fn(|i| v[6 + i]),
        drivers: parts.map(driver).collect(),
    })
}

fn search(text: &str) -> Option<NetSearch> {
    let mut parts = text.split(';');
    let done = parts.next().filter(|p| *p != "-")? == "1";
    let found = |f: &str| {
        let (name, rest) = f.split_once(',').unwrap();
        let v = numbers(rest);
        NetFound {
            name: name.into(),
            settings: settings(&v),
            running: v[4] != 0,
            places: std::array::from_fn(|i| v[5 + i]),
        }
    };
    Some(NetSearch {
        done,
        found: parts.map(found).collect(),
    })
}

struct Player<'a> {
    ui: Ui,
    career: Career,
    input: &'a mut Input,
    flow: FlowView,
    window: [u32; 2],
    seen: BTreeMap<usize, BTreeMap<String, String>>,
    ended: bool,
}

impl Player<'_> {
    fn run<T>(&mut self, dt: f32, f: impl FnOnce(&mut Ui, &mut Context) -> T) -> T {
        let mut cx = Context {
            career: &mut self.career,
            world: None,
            flow: &self.flow,
            input: self.input,
            window: self.window,
            dt,
        };
        f(&mut self.ui, &mut cx)
    }

    fn step(&mut self, op: &str) -> Vec<String> {
        let f: Vec<&str> = op.split(' ').collect();
        let mut sounds = Vec::new();
        let mut outcome = Outcome::Open;
        self.ui.list.prims.clear();
        match f[0] {
            "open" => {
                let number: u8 = f[1].parse().unwrap();
                let module = MODULES.into_iter().find(|m| *m as u8 == number).unwrap();
                self.ended = false;
                self.seen.clear();
                self.run(0.0, |ui, cx| ui.open(module, cx, false));
                outcome = self.ui.outcome();
            }
            "key" => {
                let action = match f[1] {
                    "up" => Action::Up,
                    "down" => Action::Down,
                    "left" => Action::Left,
                    "right" => Action::Right,
                    "select" => Action::Select,
                    "back" => Action::Back,
                    other => panic!("{other}"),
                };
                let event = InputEvent {
                    action,
                    phase: if f[2] == "1" { Phase::Pressed } else { Phase::Held },
                    player: 0,
                    value: 1.0,
                    source: Source::Keyboard,
                    control: 0,
                };
                if !self.ended {
                    self.run(float(f[3]), |ui, cx| ui.input(&[event], &[], cx));
                    outcome = self.ui.outcome();
                }
            }
            "char" if !self.ended => {
                let c = char::from_u32(f[1].parse().unwrap()).unwrap();
                self.run(0.0, |ui, cx| ui.input(&[], &[RawInput::Char(c)], cx));
                outcome = self.ui.outcome();
            }
            "char" => {}
            "pass" => outcome = self.run(float(f[1]), |ui, cx| ui.frame(cx, &mut sounds)),
            "session" => self.flow.online.session = session(f[1]),
            "search" => self.flow.online.search = search(f[1]),
            other => panic!("{other}"),
        }
        sounds.append(&mut self.ui.take_sounds());
        let mut out: Vec<String> = sounds
            .iter()
            .map(|s| match s {
                SoundEvent::Ui(s) => format!("sound {}", *s as i32),
                other => format!("sound {other:?}"),
            })
            .collect();
        self.end(outcome, &mut out);
        for a in self.ui.take_network_actions() {
            out.push(asked(&a));
            if let (NetAction::Change(new), Some(session)) = (a, &mut self.flow.online.session) {
                session.settings = new;
            }
        }
        if let Some(&top) = self.ui.stack.last() {
            let assets = self.ui.loaded[top].tree.assets.clone();
            self.drawn(&assets, &mut out);
            out.extend(self.changes(top, &assets));
        }
        out
    }

    fn end(&mut self, outcome: Outcome, out: &mut Vec<String>) {
        let line = match outcome {
            Outcome::Open => return,
            Outcome::Back => "ended back".into(),
            Outcome::Done(values) => {
                let values: Vec<_> = values.iter().map(|v| format!("{}=i{}", v.kind, v.number)).collect();
                let forced = self.ui.take_forced();
                let forced = forced.map(|m| format!(" forced {}", m as u8)).unwrap_or_default();
                format!("ended done {}{forced}", values.join("|"))
            }
            Outcome::Quit => panic!("quit"),
        };
        if !std::mem::replace(&mut self.ended, true) {
            out.push(line);
        }
    }

    fn drawn(&self, assets: &Assets, out: &mut Vec<String>) {
        let mut clip = bits([0.0, 0.0, self.window[0] as f32, self.window[1] as f32]);
        for (_, p) in &self.ui.list.prims {
            match p {
                Prim::Clip(Some(c)) => clip = bits([c.x0, c.y0, c.x1, c.y1]),
                Prim::Fill { rect, colour } => {
                    let e = [rect.x0, rect.y0, rect.x1, rect.y1].map(|v| v as i32);
                    out.push(format!("fill {} {} {} {} {colour:08x}", e[0], e[1], e[2], e[3]));
                }
                Prim::Picture {
                    picture: shown,
                    corners,
                    colour,
                    blend,
                } => {
                    let mut all = (1..).map(Texture);
                    let t = all.find(|&t| assets.textures.info(t).picture == *shown).unwrap();
                    let e = bits([corners[0].x, corners[0].y, corners[2].x, corners[2].y]);
                    let above = match blend {
                        Blend::Above(a) => format!(" above {a}"),
                        _ => String::new(),
                    };
                    let name = picture(assets, t);
                    out.push(format!("picture {name} {e} {colour:08x} clip {clip}{above}"));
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
                } => out.push(format!(
                    "text {} {} font {font} {style} {colour:08x} about {} scale {} clip {clip}",
                    common::repr(Some(text)),
                    bits([*x, *y]),
                    bits(*about),
                    bits([*scale])
                )),
                Prim::Line {
                    points, width, colour, ..
                } => {
                    let half = width / 2.0;
                    let ends = bits(points.iter().flatten().copied());
                    out.push(format!("line {ends} {} {colour:08x} clip {clip}", bits([half])));
                }
                other => panic!("{other:?}"),
            }
        }
    }

    fn changes(&mut self, top: usize, assets: &Assets) -> Vec<String> {
        let tree: &Tree = &self.ui.loaded[top].tree;
        let order = tree.below(tree.root());
        let places: BTreeMap<u32, usize> = order.iter().enumerate().map(|(i, o)| (o.0, i)).collect();
        let number = |o: Object| places.get(&o.0).map_or("?".into(), usize::to_string);
        let (mut out, mut now) = (Vec::new(), BTreeMap::new());
        for (i, &o) in order.iter().enumerate() {
            let mut words = fields(tree, o, assets, &number);
            if tree[o].kind == Kind::Screen {
                words.remove("100");
            }
            // pictures by name
            for (at, t) in ["164", "128"].into_iter().zip([tree[o].textures[0]; 2]) {
                if let (Some(word), Some(t)) = (words.get_mut(at).filter(|w| w.starts_with('@')), t) {
                    *word = format!("@{}", picture(assets, t));
                }
            }
            let old = self.seen.remove(&i).unwrap_or_default();
            let mut new: Vec<_> = words
                .iter()
                .filter(|(k, v)| old.get(*k) != Some(v))
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            new.sort();
            let mut gone: Vec<_> = old
                .keys()
                .filter(|k| !words.contains_key(*k))
                .map(|k| format!("-{k}"))
                .collect();
            gone.sort();
            new.extend(gone);
            if !new.is_empty() {
                out.push(format!("~ #{i} {}", new.join(" ")));
            }
            now.insert(i, words);
        }
        self.seen = now;
        out
    }
}

fn asked(a: &NetAction) -> String {
    let settings = |s: &NetSettings| format!("{} {} {} {}", s.track, s.class, u8::from(s.collisions), s.laps);
    match a {
        NetAction::Create(s) => format!("net create {}", settings(s)),
        NetAction::Change(s) => format!("net change {}", settings(s)),
        NetAction::Leave => "net leave 1".into(),
        NetAction::Search => "net search".into(),
        NetAction::Forget => "net forget".into(),
        NetAction::Address(a) => format!("net address {a}"),
        NetAction::Join(i) => format!("net join {i}"),
    }
}

/// The order counts within each group.
fn group(l: &str) -> usize {
    let groups: [&[&str]; 4] = [&["sound "], &["ended "], &["net "], &["~ "]];
    let of = |g: &&[&str]| g.iter().any(|p| l.starts_with(p));
    groups.iter().position(of).unwrap_or(groups.len())
}

/// One sequence, up to its first difference: steps and lines compared, and whether all were equal.
fn play_one(golden: &[&str], career: Career, input: &Input) -> (usize, usize, bool) {
    let mut lines = golden[1..].iter().copied().peekable();
    let (title, size) = golden[0].strip_prefix("= ").unwrap().split_once(" | ").unwrap();
    let (w, h) = size.split_once(' ').unwrap();
    let mut p = Player {
        ui: Ui::new(common::files()),
        career,
        input: &mut input.clone(),
        flow: FlowView::default(),
        window: [w, h].map(|v| v.parse().unwrap()),
        seen: BTreeMap::new(),
        ended: true,
    };
    let (mut steps, mut compared) = (0, 0);
    while let Some(op) = lines.next() {
        let mut original = Vec::new();
        while let Some(l) = lines.next_if(|l| !l.starts_with("> ")) {
            original.push(shifted(l));
        }
        original.retain(|l| !l.starts_with("profile ") && !l.starts_with("slot "));
        let mut ours = p.step(&op[2..]);
        ours.sort_by_key(|l| group(l));
        original.sort_by_key(|l| group(l));
        steps += 1;
        compared += original.len();
        if ours != original {
            println!("{title} {size:?}, step {steps}: {op}");
            let only = |who: &str, a: &[String], b: &[String]| {
                let different = a.iter().filter(|l| !b.contains(l)).take(6);
                different.for_each(|l| println!("  {who} {}", l.chars().take(600).collect::<String>()));
            };
            only("port    ", &ours, &original);
            only("original", &original, &ours);
            return (steps, compared, false);
        }
    }
    (steps, compared, true)
}

fn play(golden: &str) -> (usize, usize) {
    let career = Career::new(&common::game, 0).unwrap();
    let input = Input::new(&*common::files()).unwrap();
    let lines: Vec<&str> = golden.lines().collect();
    let sequences: Vec<&[&str]> = lines.chunk_by(|_, next| !next.starts_with("= ")).collect();
    let next = AtomicUsize::new(0);
    let results: Vec<_> = std::thread::scope(|scope| {
        let work = || {
            let mut results = Vec::new();
            while let Some(s) = sequences.get(next.fetch_add(1, Ordering::Relaxed)) {
                results.push(play_one(s, career.clone(), &input));
            }
            results
        };
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    let steps = results.iter().map(|r| r.0).sum();
    let compared = results.iter().map(|r| r.1).sum();
    let bad = results.iter().filter(|r| !r.2).count();
    println!(
        "{steps} steps, {compared} lines, {bad} of {} sequences with differences",
        results.len()
    );
    assert_eq!(bad, 0, "sequences with differences");
    (steps, compared)
}

/// Every page with every key.
#[test]
fn pages_like_the_original() {
    let (steps, lines) = play(&common::data("multiplayer_pages.bin"));
    assert!(steps > 1000 && lines > 20_000, "{steps} {lines}");
}

/// Random keys, pages and states of the network.
#[test]
fn walks_like_the_original() {
    let (steps, lines) = play(&common::data("multiplayer_random.bin"));
    assert!(steps > 1000 && lines > 20_000, "{steps} {lines}");
}

/// Longer runs of the probe, which are not kept: `FR3_UI_NETWORK` names their files.
#[test]
fn further_runs() {
    for file in std::env::var("FR3_UI_NETWORK").unwrap_or_default().split_whitespace() {
        play(&std::fs::read_to_string(file).unwrap());
    }
}
