//! A driver who plays careers by a plan: he reads the port's page, presses keys, puts cars before the finishing line or ends races and has their result
//! changed. `examples/career_walk.rs` gives the running original the same keys and changes; `tests/career.rs` plays the plans again.
//!
//! A plan is one event in a line; `#` begins a remark. A page that is over is left with Return.
//!
//! | event | what |
//! |---|---|
//! | `cup 3 [car=Right,Down] 1 2 q f4` | the rounds of cup 3 that are left, with a result for each |
//! | `challenge CAR easy 1 q f1` | the challenge of a car, once for each result (RETRY between them) |
//! | `collection Right,Return,Return 1` | FORD COLLECTION: these keys, then Return until the race |
//! | `quick 1` | QUICK RACE |
//! | `split Return 1` | split screen, keys as for the collection |
//! | `details` | SUMMARY, the records and all trophies |
//! | `look 5` | the page of a cup's details without a race |
//! | `themes` | all themes of the challenges with their cars |
//! | `options Down,Return,..` | the options, these keys |
//! | `drivers Down,Return,..` | CHANGE PROFILE, these keys |
//! | `cheat` | the cheat on the main menu |
//! | `save` | SAVE GAME |
//!
//! Results: `1` .. `6`: that many cars minus one are put near the finish before the player's and the race runs to its end; `q`: END RACE of the
//! pause menu; `d`: he drives the whole race himself, with the arrow keys along the racing line, whatever place that gives; `f0`: END RACE, then lost; `f1` .. `f6`: END RACE, then finished in this place, 1 counts as won. Letters behind it: `v` VIEW REPLAY,
//! `s` SAVE GAME, `m` MAIN MENU and back into the cup, `l` MAIN MENU and the cup is left as it is, `x` RETIRE, `r` RESTART out of the pause menu first.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

use fr3_audio::original::Off;
use fr3_audio::original::device::Device;
use fr3_base::num::wrap01;
use fr3_career::challenge::{THEMES_ON_SCREEN, cars_of_theme};
use fr3_input::DeviceInfo;
use fr3_play::files::GameFiles;
use fr3_play::gameflow::pacing::COUNTS;
use fr3_play::gameflow::saves::SaveFile;
use fr3_play::gameflow::{Game, Options, Speakers};
use fr3_play::host::{Force, Host, Picture, Program, Time};
use fr3_play::keyboard::by_name;
use fr3_sim::World;
use fr3_sim::track::line;
use fr3_sim::world::race::race_state;
use fr3_ui::Module;

/// How a race ends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Finish {
    /// 1..=6: driven to the end; 0: END RACE.
    place: usize,
    /// Driven with the arrow keys from the start to the end.
    drive: bool,
    /// What the results become after END RACE: place, 0 lost.
    forced: Option<i32>,
    replay: bool,
    save: bool,
    menu: bool,
    leave: bool,
    retire: bool,
    restart: bool,
}

impl Finish {
    fn read(word: &str) -> Result<Self, String> {
        let bad = || format!("{word} is no result");
        let mut out = Self::default();
        let mut letters = word.chars().peekable();
        let digit = |c: Option<char>| c.and_then(|c| c.to_digit(10)).ok_or_else(bad);
        match letters.next() {
            Some('q') => {}
            Some('d') => out.drive = true,
            Some('f') => out.forced = Some(digit(letters.next())? as i32),
            c => out.place = digit(c)? as usize,
        }
        for c in letters {
            match c {
                'v' => out.replay = true,
                's' => out.save = true,
                'm' => out.menu = true,
                'l' => (out.menu, out.leave) = (true, true),
                'x' => out.retire = true,
                'r' => out.restart = true,
                _ => return Err(bad()),
            }
        }
        Ok(out)
    }
}

/// An event of a plan.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Cup(i32),
    Challenge(String, i32),
    Collection,
    Quick,
    Split,
    Details,
    Look(i32),
    Themes,
    Options,
    Drivers,
    Cheat,
    Save,
}

#[derive(Clone, Debug)]
struct Event {
    line: String,
    kind: Kind,
    keys: VecDeque<u8>,
    results: VecDeque<Finish>,
}

impl Event {
    fn read(line: &str) -> Result<Self, String> {
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or_default();
        let mut next = || words.next().ok_or_else(|| format!("{line}: a word is missing"));
        let number = |w: &str| w.parse::<i32>().map_err(|_| format!("{w}: no number"));
        let mut keys = String::new();
        let kind = match first {
            "cup" => Kind::Cup(number(next()?)?),
            "challenge" => {
                let car = next()?.to_owned();
                let level = next()?;
                let level = ["easy", "medium", "hard"].iter().position(|l| *l == level);
                Kind::Challenge(car, level.ok_or("no level")? as i32 + 1)
            }
            "collection" | "split" | "options" | "drivers" => {
                keys = next()?.to_owned();
                match first {
                    "collection" => Kind::Collection,
                    "split" => Kind::Split,
                    "options" => Kind::Options,
                    _ => Kind::Drivers,
                }
            }
            "quick" => Kind::Quick,
            "details" => Kind::Details,
            "look" => Kind::Look(number(next()?)?),
            "themes" => Kind::Themes,
            "cheat" => Kind::Cheat,
            "save" => Kind::Save,
            _ => return Err(format!("no event {line}")),
        };
        let mut results = VecDeque::new();
        for word in words {
            match word.strip_prefix("car=") {
                Some(list) => keys = list.to_owned(),
                None => results.push_back(Finish::read(word)?),
            }
        }
        let names = keys.split(',').filter(|k| !k.is_empty() && *k != "-");
        let keys = names.map(|k| by_name(k).map(|k| k.0).ok_or(format!("no key {k}")));
        Ok(Self {
            line: line.to_owned(),
            kind,
            keys: keys.collect::<Result<_, _>>()?,
            results,
        })
    }

    /// The page below SINGLE PLAYER or the main menu that belongs to the event, and its row there.
    fn door(&self) -> (Module, &'static str) {
        match self.kind {
            Kind::Cup(_) | Kind::Look(_) => (Module::SingleplayerMode, "BUTTON1"),
            Kind::Challenge(..) | Kind::Themes => (Module::SingleplayerMode, "BUTTON2"),
            Kind::Collection => (Module::SingleplayerMode, "BUTTON3"),
            Kind::Details => (Module::SingleplayerMode, "BUTTON4"),
            Kind::Save => (Module::SingleplayerMode, "BUTTON5"),
            Kind::Quick => (Module::GameFlow, "BUTTON1"),
            Kind::Split => (Module::GameFlow, "BUTTON3"),
            Kind::Options => (Module::GameFlow, "BUTTON4"),
            Kind::Drivers => (Module::GameFlow, "BUTTON5"),
            Kind::Cheat => (Module::GameFlow, ""),
        }
    }
}

/// What he does in a pass.
#[derive(Clone, Debug, Default)]
pub struct Acts {
    /// Keys that go down or up.
    pub keys: Vec<(u8, bool)>,
    /// Changes of the race.
    pub forces: Vec<Force>,
    /// The picture of these passes is to be looked at; its name.
    pub look: Option<String>,
    /// An event is over.
    pub done: Option<String>,
}

mod key {
    pub const ESCAPE: u8 = 0x01;
    pub const RETURN: u8 = 0x1c;
    pub const C: u8 = 0x2e;
    pub const UP: u8 = 0xc8;
    pub const LEFT: u8 = 0xcb;
    pub const RIGHT: u8 = 0xcd;
    pub const DOWN: u8 = 0xd0;
}

/// Where the arrow keys lead on the map of the cups, cups counted from 1 (0x4af1b0 .. 0x4af288): down, left, right, up.
const MAP: [[i32; 4]; 14] = [
    [0, 0, 2, 0],
    [3, 1, 5, 0],
    [0, 1, 5, 2],
    [5, 2, 7, 0],
    [6, 2, 7, 4],
    [0, 3, 8, 5],
    [8, 5, 10, 0],
    [0, 5, 10, 7],
    [10, 7, 12, 0],
    [11, 7, 12, 9],
    [0, 8, 13, 10],
    [13, 10, 14, 0],
    [0, 10, 14, 12],
    [0, 12, 0, 0],
];
const MAP_KEYS: [u8; 4] = [key::DOWN, key::LEFT, key::RIGHT, key::UP];

/// The first key on the shortest way from one cup to another, and where it leads.
fn step_on_map(from: i32, to: i32) -> (u8, i32) {
    let mut seen = vec![from];
    let mut ways: VecDeque<(i32, Option<(u8, i32)>)> = VecDeque::from([(from, None)]);
    while let Some((at, first)) = ways.pop_front() {
        if at == to {
            return first.expect("another cup");
        }
        for (i, &next) in MAP[at as usize - 1].iter().enumerate() {
            if next != 0 && !seen.contains(&next) {
                seen.push(next);
                ways.push_back((next, first.or(Some((MAP_KEYS[i], next)))));
            }
        }
    }
    panic!("no way to cup {to}")
}

enum Act {
    Key(u8),
    /// Down for so many passes.
    Hold(u8, u32),
    Look(String),
    Wait(u32),
}

/// Passes from the opening of a page to the first key.
const OPENING: u32 = 45;
const PRESS: u32 = 3;
const GAP: u32 = 22;
/// Passes that the picture is watched.
const LOOK: u32 = 3;

/// The driver.
pub struct Walker {
    events: VecDeque<Event>,
    /// The event does what it is for (else he is on the way to its page).
    begun: bool,
    /// It is over: he goes back to the page of the next one.
    over: bool,
    way: [i32; 5],
    /// Things done on this page.
    done: u32,
    cool: u32,
    look: Option<(String, u32)>,
    held: Vec<(u8, u32)>,
    /// Up, down, left, right while he drives.
    wheel: [bool; 4],
    /// Passes without a move; from 90 to 200 he goes back.
    stuck: u32,
    /// The cup that has the focus on the map.
    cup: i32,
    /// The theme whose cars are shown.
    theme: usize,
    finish: Finish,
    /// To the end of so many laps the cars were put.
    put: u32,
    racing: u32,
    /// Keys of the cheat, pages of the details, themes that are done.
    visits: usize,
    /// The picture of what has the focus now was looked at.
    looked: bool,
    /// The next race has its result.
    armed: bool,
    pass: u32,
    /// No pictures wanted.
    pub blind: bool,
}

impl Walker {
    pub fn new(plan: &str) -> Result<Self, String> {
        let lines = plan.lines().map(|l| l.split('#').next().unwrap_or_default().trim());
        Ok(Self {
            events: lines
                .filter(|l| !l.is_empty())
                .map(Event::read)
                .collect::<Result<_, _>>()?,
            begun: false,
            over: false,
            way: [0; 5],
            done: 0,
            cool: 0,
            look: None,
            held: Vec::new(),
            wheel: [false; 4],
            stuck: 0,
            cup: 1,
            theme: 0,
            finish: Finish::default(),
            put: 0,
            racing: 0,
            visits: 0,
            looked: false,
            armed: false,
            pass: 0,
            blind: false,
        })
    }

    /// Nothing is left to do.
    pub fn ended(&self) -> bool {
        self.events.is_empty() && self.held.is_empty()
    }

    fn end_event(&mut self, acts: &mut Acts) {
        if let Some(e) = self.events.pop_front() {
            acts.done = Some(e.line);
        }
        (self.begun, self.over, self.visits, self.armed) = (false, false, 0, false);
    }

    /// To be asked at the start of each pass.
    pub fn pass(&mut self, game: &Game) -> Acts {
        let mut acts = Acts::default();
        self.pass += 1;
        self.held.retain_mut(|(key, left)| {
            *left -= 1;
            if *left == 0 {
                acts.keys.push((*key, false));
            }
            *left > 0
        });
        if self.events.is_empty() {
            return acts;
        }
        let flow = game.flow();
        let race = game.world().map_or(0, |w| w.flow.race_state);
        let way = [
            flow.stage as i32,
            flow.module.map_or(0, |m| m as i32),
            race,
            i32::from(game.ui().message_open()),
            flow.depth() as i32,
        ];
        if way != self.way {
            if self.way[..2] != way[..2] || self.way[3..] != way[3..] {
                self.done = 0;
            }
            self.looked = false;
            // the page of the save file is gone after a few passes
            self.over |= flow.module == Some(Module::FileSave) && self.events[0].kind == Kind::Save;
            self.way = way;
            self.cool = OPENING;
            self.look = None;
        }
        let racing = way[0] == 15 && race == race_state::RACING;
        if racing {
            self.race(game, &mut acts);
        } else {
            self.turn([false; 4], &mut acts);
            (self.put, self.racing, self.stuck) = (0, 0, 0);
            self.held
                .iter_mut()
                .filter(|h| h.0 == key::UP && h.1 > 30)
                .for_each(|h| h.1 = 1);
        }
        if flow.module == Some(Module::RaceResults) {
            self.force(&mut acts);
        }
        if let Some((name, left)) = &mut self.look {
            acts.look = Some(name.clone());
            *left -= 1;
            if *left == 0 {
                self.look = None;
            }
            return acts;
        }
        if self.cool > 0 {
            self.cool -= 1;
            return acts;
        }
        let act = if racing {
            self.in_race(game)
        } else {
            self.on_page(game, way, &mut acts)
        };
        match act {
            Act::Key(k) => self.press(k, PRESS, &mut acts),
            Act::Hold(k, passes) => self.press(k, passes, &mut acts),
            Act::Look(name) if !self.blind => self.look = Some((name, LOOK)),
            Act::Look(_) => self.cool = LOOK,
            Act::Wait(passes) => self.cool = passes,
        }
        self.done += 1;
        acts
    }

    fn press(&mut self, key: u8, passes: u32, acts: &mut Acts) {
        acts.keys.push((key, true));
        self.held.push((key, passes));
        self.cool = passes.min(PRESS) + GAP;
    }

    /// Changes of the race that need no page.
    fn race(&mut self, game: &Game, acts: &mut Acts) {
        let Some(w) = game.world() else { return };
        if w.session.flags & 1 == 0 || w.session.paused != 0 || w.clock.replay_mode == 3 {
            return;
        }
        self.racing += 1;
        self.armed = false;
        if self.finish.drive && !self.finish.restart {
            self.drive(w, acts);
            return;
        }
        let own = w.session.players[0].map_or(0, |c| c.i());
        // the end of one lap after the other
        let lap = self.put as f32;
        let behind = self.put > 0 && w.cars[own].progress < lap;
        let waits = self.racing < 30 || self.put >= w.flow.race.laps.max(1) as u32 || behind;
        if self.finish.place == 0 || self.finish.restart || waits {
            return;
        }
        let mut left = self.finish.place - 1;
        for car in (0..w.flow.race.participants.len()).filter(|&c| c != own) {
            if left > 0 {
                left -= 1;
                acts.forces
                    .push(Force::Put(car, lap + 0.996 - 0.004 * left as f32, 40.0));
            }
        }
        acts.forces.push(Force::Put(own, lap + 0.976, 50.0));
        if self.put == 0 {
            acts.keys.push((key::UP, true));
            self.held.push((key::UP, 1500));
        }
        self.put += 1;
    }

    /// Presses and lets go the arrow keys.
    fn turn(&mut self, wheel: [bool; 4], acts: &mut Acts) {
        for (i, k) in [key::UP, key::DOWN, key::LEFT, key::RIGHT].into_iter().enumerate() {
            if self.wheel[i] != wheel[i] {
                acts.keys.push((k, wheel[i]));
            }
        }
        self.wheel = wheel;
    }

    /// Along the racing line: towards a point that lies the farther ahead the faster he is; slower when it lies aside, backwards when he is stuck.
    fn drive(&mut self, w: &World, acts: &mut Acts) {
        let Some(own) = w.session.players[0] else { return };
        let car = &w.cars[own.i()];
        let speed = car.speed.abs();
        let ahead = car.progress + (12.0 + 0.7 * speed) / w.line.length;
        let to = line::racing_line(&w.line, wrap01(ahead)).minus(car.matrix.pos);
        let (side, along) = (to.dot(car.matrix.right).s(), to.dot(car.matrix.forward).s());
        let aside = side.abs() / along.max(1.0);
        self.stuck = match self.stuck {
            n if n >= 90 => (n + 1) % 200,
            n if speed < 3.0 => n + 1,
            _ => 0,
        };
        let back = self.stuck >= 90;
        let slow = aside > 0.5 && speed > 20.0;
        let turn = aside > 0.03;
        let (left, right) = (turn && (side < 0.0) != back, turn && (side > 0.0) != back);
        self.turn([!slow && !back, slow || back, left, right], acts);
    }

    fn in_race(&mut self, game: &Game) -> Act {
        let replay = game.world().is_some_and(|w| w.clock.replay_mode == 3);
        // a race that does not come to its end by itself is ended
        let long = match self.finish {
            f if f.drive => 40_000,
            f if f.place != 0 => 2400,
            _ => 0,
        };
        if !self.finish.restart && !replay && self.racing < long {
            return Act::Wait(10);
        }
        if self.racing < if replay { 0 } else { 60 } {
            return Act::Wait(10);
        }
        Act::Key(key::ESCAPE)
    }

    fn force(&self, acts: &mut Acts) {
        if let Some(place) = self.finish.forced {
            acts.forces
                .extend([Force::Won(i32::from(place == 1)), Force::Finished(1)]);
            if place > 0 {
                acts.forces.push(Force::Place(place));
            }
        }
    }

    /// The picture once, then the key.
    fn look_then(&mut self, module: Module, key: u8) -> Act {
        self.looked = !self.looked;
        if self.looked {
            self.look_name(module)
        } else {
            Act::Key(key)
        }
    }

    fn look_name(&self, module: Module) -> Act {
        let line: String = (self.events.front().map_or("", |e| &e.line).chars())
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(24)
            .collect();
        Act::Look(format!("{}_{module:?}", line))
    }

    /// The key that brings the focus nearer to an object, `None` when it is there.
    fn towards(&self, game: &Game, id: &str, key: u8) -> Option<Act> {
        (game.ui().focus() != Some(id)).then_some(Act::Key(key))
    }

    fn on_page(&mut self, game: &Game, way: [i32; 5], acts: &mut Acts) -> Act {
        let flow = game.flow();
        let Some(module) = flow.module else { return Act::Wait(5) };
        let message = way[3] != 0;
        // the intro before a race
        if way[0] == 15 {
            return if way[2] == 6 {
                Act::Key(key::RETURN)
            } else {
                Act::Wait(10)
            };
        }
        if way[0] != 24 {
            return Act::Wait(5);
        }
        let Some(event) = self.events.front().cloned() else {
            return Act::Wait(5);
        };
        let step = self.done;
        if message {
            // YES of a question, OK of a help box, OK of the warning before another cup
            let questions = [
                Module::PauseOptionsPlayer1,
                Module::EndOfRound,
                Module::RaceEnd,
                Module::DriverSelect,
            ];
            return match step % 3 {
                _ if step == 0 => self.look_name(module),
                1 if questions.contains(&module)
                    || module == Module::CompetitionSelect && self.warned(game, &event) =>
                {
                    Act::Key(key::LEFT)
                }
                1 => Act::Wait(1),
                _ => Act::Key(key::RETURN),
            };
        }
        if step == 0 {
            return self.look_name(module);
        }
        // the pages of a race belong to its event, whatever else is wanted
        match module {
            Module::PauseOptionsPlayer1 => {
                let replay = game.world().is_some_and(|w| w.clock.replay_mode == 3);
                let row = match (replay, self.finish.restart) {
                    (true, _) => "EXITREPLAY",
                    (_, true) => "RESTART",
                    _ => "RETIRE",
                };
                if let Some(act) = self.towards(game, row, key::UP) {
                    return act;
                }
                if self.finish.restart {
                    self.finish.restart = false;
                }
                return Act::Key(key::RETURN);
            }
            Module::RaceEnd => return self.race_end(game, &event),
            Module::EndOfRound => return self.round_end(game, &event),
            // the model stands, the bars run
            Module::Rewards | Module::DriverRating if step < 5 => {
                return match (step, module) {
                    (1 | 3, _) => Act::Wait(110),
                    (4, Module::Rewards) => Act::Wait(1),
                    _ => self.look_name(module),
                };
            }
            _ => {}
        }
        let (door, row) = event.door();
        if self.over {
            if module == Module::SingleplayerMode || module == Module::GameFlow {
                self.end_event(acts);
                return Act::Wait(2);
            }
            // the next event may begin on this page
            let next = self.events.get(1).map(Event::door);
            let stays = matches!(
                module,
                Module::CompetitionSelect | Module::ChallengeSelect | Module::CollectionMode
            );
            if stays && next == Some((door, row)) {
                self.end_event(acts);
                self.begun = true;
                return Act::Wait(2);
            }
            return match module {
                m if m.allows_back() => Act::Key(key::ESCAPE),
                _ => Act::Key(key::RETURN),
            };
        }
        match module {
            Module::GameFlow if door == Module::GameFlow => {
                if event.kind == Kind::Cheat {
                    return self.type_cheat();
                }
                if let Some(act) = self.towards(game, row, key::DOWN) {
                    return act;
                }
                self.begin(&event);
                Act::Key(key::RETURN)
            }
            Module::GameFlow => (self.towards(game, "BUTTON2", key::DOWN)).unwrap_or(Act::Key(key::RETURN)),
            Module::SingleplayerMode if door == Module::SingleplayerMode => {
                if let Some(act) = self.towards(game, row, key::DOWN) {
                    return act;
                }
                self.begin(&event);
                Act::Key(key::RETURN)
            }
            Module::SingleplayerMode => Act::Key(key::ESCAPE),
            Module::CompetitionSelect => self.map_of_cups(game, &event),
            Module::CompetitionDescription => {
                let raced = game.career().cup().map_or(0, |c| c.rounds_raced);
                match (step, &event.kind) {
                    (1, _) if raced > 0 => Act::Key(key::C),
                    (2, _) if raced > 0 => self.look_name(module),
                    (_, Kind::Look(_)) => {
                        self.over = true;
                        Act::Key(key::ESCAPE)
                    }
                    _ => {
                        self.next_result();
                        Act::Key(key::RETURN)
                    }
                }
            }
            Module::ChallengeSelect => self.challenges(game, &event),
            Module::Instructions => {
                let Kind::Challenge(_, level) = event.kind else {
                    return Act::Key(key::RETURN);
                };
                let now = game.career().profile().map_or(1, |p| p.level);
                // the page starts with the profile's level and stores it when it closes
                match step {
                    1 => self.towards(game, "DIFF", key::UP).unwrap_or(Act::Wait(1)),
                    2..=3 if step as i32 - 2 < (level - now).rem_euclid(3) => Act::Key(key::RIGHT),
                    2..=3 => Act::Wait(1),
                    4 => self.look_name(module),
                    _ if game.ui().focus() != Some("RACE") => Act::Key(key::DOWN),
                    _ => {
                        self.next_result();
                        Act::Key(key::RETURN)
                    }
                }
            }
            Module::DriverDetails => {
                let rows = ["GAME_SUMMARY_BUTTON", "RECORDS_BUTTON", "TROPHY_CABINET_BUTTON"];
                let Some(row) = rows.get(self.visits) else {
                    self.over = true;
                    return Act::Key(key::ESCAPE);
                };
                if let Some(act) = self.towards(game, row, key::DOWN) {
                    return act;
                }
                self.visits += 1;
                Act::Key(key::RETURN)
            }
            Module::DriverStats => match step {
                1 => Act::Wait(60),
                2 => self.look_name(module),
                _ => Act::Key(key::ESCAPE),
            },
            Module::DriverpHighScores => match step {
                1..=6 => Act::Key(if step % 2 == 1 { key::RIGHT } else { key::DOWN }),
                7 => self.look_name(module),
                _ => Act::Key(key::ESCAPE),
            },
            Module::TrophyCollection => {
                // into each of the four rows, some of its trophies, out again
                let (row, at) = ((step - 1) / 9, (step - 1) % 9);
                match at {
                    _ if row > 3 => Act::Key(key::ESCAPE),
                    0 => Act::Key(key::RETURN),
                    1 | 5 => Act::Wait(40),
                    2 | 6 => self.look_name(module),
                    3 | 4 => Act::Key(key::RIGHT),
                    7 => Act::Key(key::ESCAPE),
                    _ => Act::Key(key::DOWN),
                }
            }
            _ if matches!(
                event.kind,
                Kind::Collection | Kind::Split | Kind::Options | Kind::Drivers
            ) && self.begun =>
            {
                let keys = &mut self.events[0].keys;
                match keys.pop_front() {
                    Some(k) => {
                        if keys.is_empty() && matches!(event.kind, Kind::Options | Kind::Drivers) {
                            self.over = true;
                        }
                        Act::Key(k)
                    }
                    None => {
                        if module == Module::RaceOptions {
                            self.next_result();
                        }
                        // a class that the mode does not allow
                        let refused = module == Module::CarSelect && step > 8 && step.is_multiple_of(4);
                        Act::Key(if refused { key::DOWN } else { key::RETURN })
                    }
                }
            }
            Module::CompetitionCarSelect => match self.events[0].keys.pop_front() {
                Some(k) => Act::Key(k),
                None => self.look_then(module, key::RETURN),
            },
            _ => Act::Key(key::RETURN),
        }
    }

    fn begin(&mut self, event: &Event) {
        self.begun = true;
        if event.kind == Kind::Quick {
            self.next_result();
        }
    }

    /// The result of the race that is about to begin.
    fn next_result(&mut self) {
        // a page that is asked twice before it closes takes only one
        if let Some(e) = self.events.front_mut().filter(|_| !self.armed) {
            self.finish = e.results.pop_front().unwrap_or(self.finish);
            self.armed = true;
        }
    }

    fn warned(&self, game: &Game, event: &Event) -> bool {
        match event.kind {
            Kind::Cup(cup) | Kind::Look(cup) => game.career().cup_lost_by(cup).is_some(),
            _ => false,
        }
    }

    fn map_of_cups(&mut self, _: &Game, event: &Event) -> Act {
        let (Kind::Cup(cup) | Kind::Look(cup)) = event.kind else {
            return Act::Key(key::ESCAPE);
        };
        if self.cup != cup {
            let (key, to) = step_on_map(self.cup, cup);
            self.cup = to;
            return Act::Key(key);
        }
        self.look_then(Module::CompetitionSelect, key::RETURN)
    }

    fn challenges(&mut self, game: &Game, event: &Event) -> Act {
        const THEMES: [&str; 7] = [
            "THUNDERBIRDS_BUTTON",
            "MUSTANGS_BUTTON",
            "GENERATIONS_BUTTON",
            "CONCEPTS_BUTTON",
            "GT_BUTTON",
            "TRUCKS_BUTTON",
            "SVT_BUTTON",
        ];
        let content = &game.career().content;
        let focus = game.ui().focus().unwrap_or_default();
        let shown = THEMES.iter().position(|t| *t == focus);
        let Kind::Challenge(name, _) = &event.kind else {
            // every theme, and the cars of each
            return match shown {
                Some(theme) if theme != self.visits => Act::Key(key::DOWN),
                Some(_) => self.look_then(Module::ChallengeSelect, key::RETURN),
                None => {
                    if self.looked {
                        self.visits += 1;
                        self.over = self.visits == 7;
                    }
                    self.look_then(Module::ChallengeSelect, key::ESCAPE)
                }
            };
        };
        let car = content.car_by_name(name).unwrap_or_else(|| panic!("no car {name}"));
        let place = |t: usize| {
            cars_of_theme(content, THEMES_ON_SCREEN[t])
                .iter()
                .position(|&c| c == car)
        };
        let (theme, column) = (0..7).find_map(|t| place(t).map(|c| (t, c))).expect("a theme");
        match shown {
            Some(t) if t != theme => Act::Key(if t < theme { key::DOWN } else { key::UP }),
            Some(t) => {
                self.theme = t;
                Act::Key(key::RETURN)
            }
            None if self.theme != theme => Act::Key(key::ESCAPE),
            None => {
                let wanted = format!("CAR_ICON_{}", column + 1);
                if focus == wanted {
                    return self.look_then(Module::ChallengeSelect, key::RETURN);
                }
                Act::Key(key::RIGHT)
            }
        }
    }

    fn race_end(&mut self, game: &Game, event: &Event) -> Act {
        let more = self.armed || !event.results.is_empty();
        let row = if self.finish.replay {
            "REPLAY"
        } else if more
            && matches!(
                event.kind,
                Kind::Challenge(..) | Kind::Collection | Kind::Quick | Kind::Split
            )
        {
            "RETRY"
        } else {
            "EXIT"
        };
        if let Some(act) = self.towards(game, row, key::UP) {
            return act;
        }
        match row {
            "REPLAY" => self.finish.replay = false,
            "RETRY" => self.next_result(),
            _ => self.over = true,
        }
        Act::Key(key::RETURN)
    }

    fn round_end(&mut self, game: &Game, _: &Event) -> Act {
        let left = game.career().cup_rounds_left();
        let f = self.finish;
        let row = match f {
            _ if f.replay => "VIEW_REPLAY_BUTTON",
            _ if f.save && left => "SAVE_GAME_BUTTON",
            _ if f.menu && left => "MAIN_MENU_BUTTON",
            _ if f.retire && left => "RETIRE_COMP_BUTTON",
            _ => "NEXT_ROUND_BUTTON",
        };
        if let Some(act) = self.towards(
            game,
            row,
            if self.done.is_multiple_of(7) {
                key::RIGHT
            } else {
                key::DOWN
            },
        ) {
            return act;
        }
        match row {
            "VIEW_REPLAY_BUTTON" => self.finish.replay = false,
            "SAVE_GAME_BUTTON" => self.finish.save = false,
            "NEXT_ROUND_BUTTON" if left => self.next_result(),
            "NEXT_ROUND_BUTTON" => self.over = true,
            "RETIRE_COMP_BUTTON" => self.finish.retire = false,
            _ => {
                self.finish.menu = false;
                self.over = self.finish.leave;
            }
        }
        Act::Key(key::RETURN)
    }

    fn type_cheat(&mut self) -> Act {
        const KEYS: [u8; 10] = [
            key::UP,
            key::DOWN,
            key::LEFT,
            key::RIGHT,
            key::LEFT,
            key::DOWN,
            key::UP,
            key::RIGHT,
            key::DOWN,
            key::UP,
        ];
        let at = self.visits;
        self.visits += 1;
        match at {
            0 => Act::Hold(key::C, 12 * (PRESS + GAP + 2)),
            1..=10 => Act::Key(KEYS[at - 1]),
            11 => Act::Wait(60),
            _ => {
                (self.visits, self.over) = (0, true);
                Act::Wait(5)
            }
        }
    }
}

/// All that the save file holds, without its header.
pub fn career_bytes(game: &Game) -> Vec<u8> {
    fr3_career::save::save(game.career())[28..].to_vec()
}

fn fnv(mut h: u32, bytes: impl IntoIterator<Item = u8>) -> u32 {
    for b in bytes {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    h
}

/// What was seen at the end of an event.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub event: String,
    pub passes: u32,
    /// Of the gameflow, clocks and generators in all passes so far.
    pub way: u32,
    /// Of [`career_bytes`].
    pub career: u32,
    /// Races so far.
    pub races: usize,
}

/// A plan as it was played.
#[derive(Clone, Debug, Default)]
pub struct Story {
    pub plan: String,
    /// The clock with which the original seeded its generators.
    pub seed: u32,
    pub chapters: Vec<Chapter>,
    pub races: Vec<String>,
    passes: u32,
    way: u32,
}

impl Story {
    pub fn new(plan: String, seed: u32) -> Self {
        Self {
            plan,
            seed,
            ..Self::default()
        }
    }

    /// The numbers of a pass.
    pub fn pass(&mut self, numbers: &[(&'static str, i64)]) {
        self.passes += 1;
        // the first pass begins with what stood in the clocks before
        if self.passes > 1 {
            self.way = fnv(self.way, numbers.iter().flat_map(|n| n.1.to_le_bytes()));
        }
    }

    pub fn end(&mut self, event: &str, career: &[u8]) {
        self.chapters.push(Chapter {
            event: event.to_owned(),
            passes: self.passes,
            way: self.way,
            career: fnv(0x811c_9dc5, career.iter().copied()),
            races: self.races.len(),
        });
    }

    pub fn read(text: &str) -> Self {
        let all: serde_json::Value = serde_json::from_str(text).unwrap();
        let number = |v: &serde_json::Value| v.as_u64().unwrap() as u32;
        let chapters = all["chapters"].as_array().unwrap().iter().map(|c| Chapter {
            event: c[0].as_str().unwrap().to_owned(),
            passes: number(&c[1]),
            way: number(&c[2]),
            career: number(&c[3]),
            races: number(&c[4]) as usize,
        });
        Self {
            chapters: chapters.collect(),
            races: serde_json::from_value(all["races"].clone()).unwrap(),
            ..Self::new(all["plan"].as_str().unwrap().to_owned(), number(&all["seed"]))
        }
    }

    pub fn json(&self) -> String {
        let chapters = self
            .chapters
            .iter()
            .map(|c| serde_json::json!([c.event, c.passes, c.way, c.career, c.races]));
        let all = serde_json::json!({
            "plan": self.plan, "seed": self.seed, "races": self.races, "chapters": chapters.collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&all).unwrap()
    }
}

/// The game as the original runs here: no films, no sound device, a pad.
pub fn options(files: GameFiles, save: &Path, seed: u32) -> Options {
    Options {
        files,
        saves: Box::new(SaveFile::at(save)),
        speakers: Speakers::Here(Arc::new(Mutex::new(Device::new(48_000)))),
        language: 0,
        off: Some(Off::Everything),
        particles: true,
        skip_intro: true,
        seed,
        devices: vec![DeviceInfo::xinput(0)],
        online: Default::default(),
    }
}

/// Runs the game with the clock of `capture`, at 60 Hz: a picture takes a tenth of a millisecond and lasts until the next beat of the display.
pub fn play(
    host: &Host,
    options: Options,
    goes_on: &dyn Fn() -> bool,
    draw: &mut dyn FnMut(&Picture) -> Result<(), String>,
) -> Result<(), String> {
    let mut program = Program::new(host.clone(), options);
    while goes_on() {
        if let Some(end) = program.poll() {
            return end.map(|_| ());
        }
        let now = host.now();
        let next = match host.take_picture() {
            Some(picture) => {
                draw(&picture)?;
                let counts = (now * COUNTS as f64).round() as i64 + COUNTS / 10_000;
                if picture.at_once {
                    counts as f64 / COUNTS as f64
                } else {
                    let beat = |n: i64| n * COUNTS / 60;
                    let mut n = counts * 60 / COUNTS;
                    while beat(n) <= counts {
                        n += 1;
                    }
                    beat(n) as f64 / COUNTS as f64
                }
            }
            None => host.wake().max(now),
        };
        host.state_mut().time = Time::Virtual(next);
    }
    Ok(())
}
