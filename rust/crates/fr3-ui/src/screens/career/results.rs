//! RACE RESULTS (`RCRES.UI`, module 0x3a, 0x4bdaf0 .. 0x4c03f0): the emblem with how it ended, then a table, then everything
//! leaves. Enter goes on at any time.

use super::model::Motion;
use super::{EMBLEM, level_text, mode_picture, suffix, time_text};
use crate::NetworkPlace;
use crate::engine::tree::{Callback, Channel, Look, Object, State, rgba};
use crate::engine::{Event, Handle, Screen, colours};
use fr3_api::ui2d::Argb;
use fr3_base::mem::Field;
use fr3_base::r;
use fr3_sim::world::race::Results as Record;

/// The three pages (0x591eac).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Emblem,
    Table,
    Leaving,
}

/// The screen.
#[derive(Default)]
pub struct Results {
    page: Page,
    network: Vec<NetworkPlace>,
}

/// Kinds of game (gameflow +0xb90).
const SINGLE_PLAYER: i32 = 2;
const SPLIT_SCREEN: i32 = 3;
const NETWORK: i32 = 6;

mod word {
    pub const WON: i32 = 0x216;
    pub const LOST: i32 = 0x215;
    pub const DNF: i32 = 0x21a;
    pub const BEST_LAP: i32 = 0x1fc;
    pub const TIME_REMAINING: i32 = 0x21e;
}

/// 0xff at alpha 102.
const VEIL: Argb = rgba(255, 255, 255, 102);
const DARK: Argb = rgba(0, 0, 0, 102);
const CLEAR: Argb = rgba(0, 0, 0, 0);

fn motion(from: [f64; 4], to: [f64; 4], delay: f64, length: f64) -> Motion {
    Motion {
        from,
        to,
        delay: Some(delay),
        length,
    }
}

/// Alpha 0 of a colour.
fn faded(c: Argb) -> Argb {
    c & 0x00ff_ffff
}

/// What the table and the emblem read.
struct Game {
    flow: i32,
    cup: bool,
    challenge: bool,
    /// Mode of the race, for the rows.
    mode: i32,
    /// Mode of picture and title: outside quick races and challenges what was chosen last (0x4bdcf6, 0x4bddf9).
    title: i32,
    results: Record,
}

impl Game {
    fn new(h: &Handle) -> Self {
        let flow = h.cx.flow;
        let single = if flow.flow == SINGLE_PLAYER {
            flow.single_type
        } else {
            0
        };
        Self {
            flow: flow.flow,
            cup: single == 1,
            challenge: single == 2,
            mode: flow.race.mode,
            title: if flow.flow == 1 || single == 2 {
                flow.race.mode
            } else {
                flow.current.mode
            },
            results: h.cx.world.map(|w| w.flow.results.clone()).unwrap_or_else(Record::zero),
        }
    }
}

impl Results {
    /// Moves an object and sets it going.
    fn go(h: &mut Handle, id: &str, m: &Motion) -> Object {
        let o = h.tree.get(id);
        h.move_box(o, m);
        o
    }

    fn tint(h: &mut Handle, o: Object, from: Argb, to: Argb) {
        h.tree.set_colour_start(o, from);
        h.tree.set_colour_end(o, to);
    }

    /// The two lines of text on dark bands. BUTTON1 has the focus: its highlighted look shows. Its band does not fade, because the attributes
    /// for start and end of that colour, 0x2f and 0x30, set those of the text (0x47f6a4, 0x47f6f2).
    fn band(h: &mut Handle, id: &str, m: &Motion, fades: [bool; 2]) {
        let o = Self::go(h, id, m);
        let (look, text) = if id == "BUTTON1" {
            (Look::Highlighted, colours::FLASH)
        } else {
            (Look::Normal, colours::LIGHT_FOCUS)
        };
        let end = |c: Argb, fade: bool| if fade { faded(c) } else { c };
        if look == Look::Normal || fades == [false; 2] {
            h.tree.set_look_colour_start(o, look, end(DARK, fades[0]));
            h.tree.set_look_colour_end(o, look, end(DARK, fades[1]));
        }
        h.tree.set_look_font_colour_start(o, look, end(text, fades[0]));
        h.tree.set_look_font_colour_end(o, look, end(text, fades[1]));
        h.tree.restart(o);
    }

    /// 0x4bf1b0.
    fn show_emblem(h: &mut Handle) {
        let o = Self::go(
            h,
            "REEF",
            &motion([-0.1, -0.1, 1.2, 1.2], [0.337, 0.177, 0.33, 0.379], 0.0, 0.233_333_1),
        );
        Self::tint(h, o, faded(EMBLEM), EMBLEM);
        h.on_all_ends(o, true);
        h.tree.restart(o);
        let size = [0.156, 0.365];
        let m = motion(
            [0.423, -0.365, size[0], size[1]],
            [0.423, 0.0, size[0], size[1]],
            0.0,
            0.166_666_5,
        );
        let o = Self::go(h, "MODEICONBKG", &m);
        Self::tint(h, o, VEIL, VEIL);
        h.tree.restart(o);
        let m = motion(
            [0.437, -0.4, 0.13, 0.092],
            [0.437, 0.4, 0.13, 0.092],
            0.399_999_6,
            0.199_999_8,
        );
        let o = Self::go(h, "MODEICON", &m);
        Self::tint(h, o, EMBLEM, EMBLEM);
        h.on_all_ends(o, true);
        h.tree.restart(o);
        let m = motion(
            [0.292, -0.458, 0.42, 0.175],
            [0.292, 0.458, 0.42, 0.175],
            0.399_999_6,
            0.199_999_8,
        );
        let o = Self::go(h, "FLAGS", &m);
        h.tree.restart(o);
        let m = motion([0.5, 0.6, 0.0, 0.042], [0.0, 0.6, 1.0, 0.042], 0.399_999_6, 0.199_999_8);
        Self::band(h, "MODETITLE", &m, [true, false]);
        let m = motion(
            [0.5, 0.652, 0.0, 0.042],
            [0.0, 0.652, 1.0, 0.042],
            0.833_332_5,
            0.166_666_5,
        );
        Self::band(h, "BUTTON1", &m, [true, false]);
        h.show_ids(&["LISTBOX1", "LISTBOX2", "LISTBOXBKG", "MENUBAR"], false);
    }

    /// 0x4bf5e0: the laurel swells.
    fn swell(h: &mut Handle) {
        let m = motion(
            [0.337, 0.177, 0.33, 0.379],
            [0.309, 0.145, 0.384, 0.438],
            0.0,
            0.066_666_6,
        );
        let o = Self::go(h, "REEF", &m);
        Self::tint(h, o, EMBLEM, EMBLEM);
        h.on_all_ends(o, false);
        h.tree.restart(o);
    }

    /// 0x4bf6a0 and 0x4bf7e0: icon and flags bounce.
    fn bounce(h: &mut Handle, first: bool) {
        let (icon, flags) = if first {
            (
                motion([0.437, 0.4, 0.13, 0.092], [0.437, -0.07, 0.13, 0.23], 0.0, 0.066_666_6),
                motion(
                    [0.292, 0.458, 0.42, 0.175],
                    [0.292, 0.088, 0.42, 0.408],
                    0.0,
                    0.066_666_6,
                ),
            )
        } else {
            (
                motion(
                    [0.437, -0.07, 0.13, 0.23],
                    [0.437, 0.168, 0.13, 0.169],
                    0.0,
                    0.099_999_9,
                ),
                motion(
                    [0.292, 0.088, 0.42, 0.408],
                    [0.292, 0.279, 0.42, 0.31],
                    0.0,
                    0.099_999_9,
                ),
            )
        };
        let o = Self::go(h, "MODEICON", &icon);
        Self::tint(h, o, EMBLEM, EMBLEM);
        h.on_all_ends(o, first);
        h.tree.restart(o);
        let o = Self::go(h, "FLAGS", &flags);
        h.tree.restart(o);
        if !first {
            h.show_ids(&["MENUBAR"], true);
        }
    }

    /// 0x4bf930: all moves up, and the table opens.
    fn show_table(h: &mut Handle) {
        const LENGTH: f64 = 0.199_999_8;
        let o = Self::go(
            h,
            "REEF",
            &motion([0.309, 0.145, 0.384, 0.438], [0.367, 0.099, 0.266, 0.302], 0.0, LENGTH),
        );
        Self::tint(h, o, EMBLEM, EMBLEM);
        h.on_all_ends(o, false);
        h.tree.restart(o);
        let o = Self::go(
            h,
            "MODEICONBKG",
            &motion([0.423, 0.0, 0.156, 0.365], [0.447, 0.0, 0.108, 0.25], 0.0, LENGTH),
        );
        Self::tint(h, o, VEIL, VEIL);
        h.tree.restart(o);
        let o = Self::go(
            h,
            "MODEICON",
            &motion([0.437, 0.168, 0.13, 0.169], [0.458, 0.117, 0.084, 0.115], 0.0, LENGTH),
        );
        Self::tint(h, o, EMBLEM, EMBLEM);
        h.on_all_ends(o, false);
        h.tree.restart(o);
        let o = Self::go(
            h,
            "FLAGS",
            &motion([0.292, 0.279, 0.42, 0.31], [0.358, 0.19, 0.288, 0.213], 0.0, LENGTH),
        );
        h.tree.restart(o);
        let m = motion([0.0, 0.6, 1.0, 0.042], [0.0, 0.419, 1.0, 0.042], 0.0, LENGTH);
        Self::band(h, "MODETITLE", &m, [false, false]);
        let m = motion([0.0, 0.652, 1.0, 0.042], [0.0, 0.47, 1.0, 0.042], 0.0, LENGTH);
        Self::band(h, "BUTTON1", &m, [false, false]);
        h.show_ids(&["LISTBOX1", "LISTBOX2", "LISTBOXBKG"], true);
        let m = motion(
            [0.5, 0.516_665, 0.0, 0.281_252],
            [0.0, 0.516_665, 1.0, 0.281_252],
            0.0,
            LENGTH,
        );
        let o = Self::go(h, "LISTBOXBKG", &m);
        Self::tint(h, o, CLEAR, DARK);
        h.tree.restart(o);
        h.show_ids(&["MENUBAR"], true);
    }

    /// 0x4bfdc0.
    fn leave(h: &mut Handle) {
        const DELAY: f64 = 0.133_333_2;
        const LENGTH: f64 = 0.166_666_5;
        let place = [0.367, 0.099, 0.266, 0.302];
        let o = Self::go(h, "REEF", &motion(place, place, DELAY, LENGTH));
        Self::tint(h, o, EMBLEM, faded(EMBLEM));
        h.tree.clock_mut(o, Channel::Colour).end = Callback::Screen;
        h.tree.restart(o);
        let o = Self::go(
            h,
            "MODEICONBKG",
            &motion([0.447, 0.0, 0.108, 0.25], [0.447, -0.25, 0.108, 0.25], DELAY, LENGTH),
        );
        Self::tint(h, o, VEIL, VEIL);
        h.tree.restart(o);
        let o = Self::go(
            h,
            "MODEICON",
            &motion(
                [0.458, 0.117, 0.084, 0.115],
                [0.458, 0.214, 0.084, 0.083],
                0.0,
                0.099_999_9,
            ),
        );
        Self::tint(h, o, EMBLEM, EMBLEM);
        h.on_all_ends(o, true);
        h.tree.restart(o);
        let o = Self::go(
            h,
            "FLAGS",
            &motion(
                [0.358, 0.19, 0.288, 0.213],
                [0.358, 0.27, 0.288, 0.154],
                0.0,
                0.099_999_9,
            ),
        );
        h.tree.restart(o);
        let m = motion([0.0, 0.419, 1.0, 0.042], [0.5, 0.419, 0.0, 0.042], DELAY, LENGTH);
        Self::band(h, "MODETITLE", &m, [false, true]);
        let m = motion([0.0, 0.47, 1.0, 0.042], [0.5, 0.47, 0.0, 0.042], DELAY, LENGTH);
        Self::band(h, "BUTTON1", &m, [false, true]);
        h.show_ids(&["LISTBOX1", "LISTBOX2"], false);
        let m = motion(
            [0.0, 0.516_665, 1.0, 0.281_252],
            [0.5, 0.516_665, 1.0, 0.281_252],
            DELAY,
            LENGTH,
        );
        let o = Self::go(h, "LISTBOXBKG", &m);
        Self::tint(h, o, DARK, CLEAR);
        h.tree.restart(o);
    }

    /// 0x4c02b0: icon and flags fly up.
    fn fly(h: &mut Handle) {
        const LENGTH: f64 = 0.166_666_5;
        let o = Self::go(
            h,
            "MODEICON",
            &motion([0.458, 0.214, 0.084, 0.083], [0.458, -0.214, 0.084, 0.108], 0.0, LENGTH),
        );
        Self::tint(h, o, EMBLEM, EMBLEM);
        h.on_all_ends(o, false);
        h.tree.restart(o);
        let o = Self::go(
            h,
            "FLAGS",
            &motion([0.358, 0.27, 0.288, 0.154], [0.358, -0.27, 0.288, 0.213], 0.0, LENGTH),
        );
        h.tree.restart(o);
    }

    /// How it ended (0x4bdd59 .. 0x4bdfb0), and what the announcer says to it.
    fn verdict(h: &Handle, game: &Game) -> (String, Option<u16>) {
        let res = &game.results;
        let word = |id: i32| h.word(id);
        let result = word(if res.won != 0 { word::WON } else { word::LOST });
        match game.flow {
            1 | SINGLE_PLAYER => {
                if res.finished[0] == 0 {
                    return (word(word::DNF), None);
                }
                let text = if game.cup {
                    place_text(h, res.position[0])
                } else {
                    result
                };
                let taken_out = matches!(game.mode, 3 | 5) && res.won == 0;
                (text, Some(if taken_out { 0x52 } else { 0x53 }))
            }
            SPLIT_SCREEN => {
                let text = if res.finished.contains(&0) {
                    word::DNF
                } else if res.won == 0 {
                    0x207
                } else if res.winner == 1 {
                    0x20d
                } else {
                    0x20c
                };
                (word(text), None)
            }
            _ => (result, None),
        }
    }

    /// 0x4bdc50.
    fn show(&mut self, h: &mut Handle) {
        self.page = Page::Emblem;
        let game = Game::new(h);
        let icon = h.tree.get("MENUBAR_ICON");
        let enter = h.tree.assets.icons.enter;
        h.tree.set_texture(icon, Some(enter));
        let button = h.tree.get("BUTTON1");
        self.set_focus(button, h);
        h.show_overlay();
        Self::show_emblem(h);
        Self::clear(h);
        let mode = h.cx.career.content.mode(game.title).clone();
        let icon = h.tree.get("MODEICON");
        let picture = h.tree.assets.textures.index(&mode_picture(&mode.icon));
        h.tree.set_texture_index(icon, picture);
        let title = h.tree.get("MODETITLE");
        h.tree.set_text_id(title, mode.text);
        let (text, speech) = Self::verdict(h, &game);
        h.tree.set_text(button, text);
        if let Some(line) = speech {
            h.speech(line);
        }
        Table { h, game: &game }.fill();
        self.network.clone_from(&h.cx.flow.network);
        let root = h.tree.root();
        // 0x4be080 is called again when another driver arrives
        h.tree[root].on_draw = if game.flow == NETWORK {
            Callback::Screen
        } else {
            Callback::None
        };
        h.tree.restart(root);
        h.ctl.handles_back = true;
    }

    fn clear(h: &mut Handle) {
        for id in ["LISTBOX1", "LISTBOX2"] {
            let o = h.tree.get(id);
            h.tree.list_clear(o);
        }
    }

    /// 0x4be000.
    fn enter(&mut self, h: &mut Handle, button: Object) {
        h.tree.set_state(button, State::Normal);
        match self.page {
            Page::Emblem => {
                Self::show_table(h);
                self.page = Page::Table;
                let game = Game::new(h);
                if matches!(game.flow, 1 | SINGLE_PLAYER | NETWORK) {
                    if game.results.won != 0 {
                        h.speech(0x55);
                    } else if !game.cup {
                        h.speech(0x54);
                    }
                }
            }
            Page::Table => {
                Self::leave(h);
                self.page = Page::Leaving;
            }
            Page::Leaving => {}
        }
    }
}

/// `1ST` for a place of the results; the place of modes without one is 0 and reads `0TH`.
fn place_text(h: &Handle, place: i32) -> String {
    format!("{place}{}", h.tree.texts.get(suffix(place)))
}

/// The rows of the table (0x4be240).
struct Table<'t, 'a, 'b> {
    h: &'t mut Handle<'a, 'b>,
    game: &'t Game,
}

impl Table<'_, '_, '_> {
    /// 0x4bf160: a row that fades in.
    fn add(&mut self, list: &str, text: &str) -> Object {
        let list = self.h.tree.get(list);
        let row = self.h.tree.list_add(list, text, 0, 2, colours::LIGHT_FOCUS);
        self.h
            .tree
            .set_look_font_colour_start(row, Look::Normal, faded(colours::LIGHT_FOCUS));
        row
    }

    /// The labels are put together in a buffer of 32 (0x401b80), which cuts off the end of a longer one: in Spanish one is.
    fn row(&mut self, label: &str, value: &str) -> Object {
        let label: Vec<u16> = label.encode_utf16().take(31).collect();
        self.add("LISTBOX1", &String::from_utf16_lossy(&label));
        self.add("LISTBOX2", value)
    }

    /// `LABEL:` and a value.
    fn line(&mut self, label: i32, value: &str) -> Object {
        let label = format!("{}:", self.h.tree.texts.get(label));
        self.row(&label, value)
    }

    fn target_position(&mut self) {
        let first = self.h.word(0x218);
        self.line(0x217, &first);
    }

    fn position(&mut self, player: usize, note: &str) {
        let res = &self.game.results;
        let text = if res.finished[player] == 0 {
            self.h.word(word::DNF)
        } else {
            place_text(self.h, res.position[player]) + note
        };
        self.line(0x203, &text);
    }

    fn best_lap(&mut self, player: usize) {
        let time = self.game.results.best_lap[player];
        if time > 0.0 {
            self.line(word::BEST_LAP, &time_text(time));
        }
    }

    fn time_remaining(&mut self) {
        let time = time_text(self.game.results.time_left);
        self.line(word::TIME_REMAINING, &time);
    }

    /// The rows of a player by mode (0x4be210).
    fn player(&mut self, player: usize) {
        let game = self.game;
        let res = &game.results;
        let split = game.flow == SPLIT_SCREEN;
        if split {
            let name = self.h.word(0x2bc + player as i32);
            self.row(&name, "");
        }
        match game.mode {
            mode @ (1 | 2 | 3 | 7 | 8) => {
                // RELAY shows all its rows in a cup too, RACELINE the target in split screen too
                if !game.cup || mode == 8 {
                    if !split || mode == 7 {
                        self.target_position();
                    }
                    let out = mode == 3 && res.position[player] > 1;
                    let note = if out {
                        format!(" - {}", self.h.tree.texts.get(0x20e))
                    } else {
                        String::new()
                    };
                    self.position(player, &note);
                }
                self.best_lap(player);
            }
            4 => {
                self.row("REQUIRED NUMBER OF OVERTAKES:", &res.needed.to_string());
                self.row("NUMBER OF OVERTAKES:", &res.done.to_string());
                self.line(0x202, &time_text(res.time_left));
            }
            5 => {
                self.line(0x1ff, &format!("{} / 6", res.gates_passed));
                self.best_lap(player);
            }
            6 => {
                self.time_remaining();
                self.line(0x209, &format!("{} / {}", res.done, res.needed));
            }
            9 => {
                self.time_remaining();
                self.line(0x206, &res.gates_passed.to_string());
                self.line(0x204, &res.gates_hit.to_string());
                self.line(0x205, &res.gates_missed.to_string());
                let label = self.h.word(0x562);
                self.row(&label, &res.combos.to_string());
            }
            10 => {
                self.time_remaining();
                self.line(0x565, &res.gates_passed.to_string());
                self.line(0x485, &res.gates_missed.to_string());
            }
            11 => {
                self.line(0x219, &time_text(res.time_limit));
                self.line(word::BEST_LAP, &time_text(res.best_lap[player]));
            }
            _ => {}
        }
        if split {
            self.row("", "");
        }
    }

    fn fill(&mut self) {
        let game = self.game;
        let won = game.results.won != 0;
        if game.challenge {
            let word = self.h.word(if won { 0x20a } else { 0x200 });
            self.line(0x1fe, &word);
        } else if game.flow == NETWORK {
            self.network();
        } else if game.flow != SPLIT_SCREEN && !game.cup {
            let word = self.h.word(if won { word::WON } else { word::LOST });
            self.line(0x212, &word);
        }
        if !matches!(game.flow, SPLIT_SCREEN | NETWORK) {
            let level = self.h.level();
            let label = if game.challenge { 0x1d8 } else { 0x194 };
            let name = self.h.word(level_text(level));
            let row = self.line(label, &name);
            let colour = [colours::GREEN, colours::AMBER, colours::RED][(level - 1).clamp(0, 2) as usize];
            self.h.tree.set_look_font_colour_start(row, Look::Normal, faded(colour));
            self.h.tree.set_look_font_colour_end(row, Look::Normal, colour);
        }
        for player in 0..game.results.humans.clamp(0, 2) as usize {
            self.player(player);
        }
        self.centre();
    }

    /// 0x4be593: both lists stand in the middle of the box as the file has it.
    fn centre(&mut self) {
        let tree = &mut self.h.tree;
        let list = tree.get("LISTBOX1");
        let share = (r(tree.rows_height(list)) / tree.size(list)[1]).s();
        let y = if share < 1.0 {
            let rest = (r(1.0) - share).s();
            (r(rest) * 0.5).s()
        } else {
            0.0
        };
        for id in ["LISTBOX1", "LISTBOX2"] {
            let o = tree.get(id);
            tree.place(o, 1, y);
        }
    }

    /// 0x4be080: the places of a network race that are known, each behind its number.
    fn network(&mut self) {
        let result = if self.game.results.won != 0 {
            word::WON
        } else {
            word::LOST
        };
        let text = self.h.word(result);
        let button = self.h.tree.get("BUTTON1");
        self.h.tree.set_text(button, text);
        let drivers = self.h.cx.flow.network.clone();
        for place in 1..=6 {
            if let Some(d) = drivers.iter().find(|d| d.place == place) {
                let number = if d.time == 0.0 {
                    "- ".to_owned()
                } else {
                    format!("{place} ")
                };
                self.row(&number, &d.name);
            }
        }
    }
}

impl Screen for Results {
    fn file(&self) -> &'static str {
        "UI/RCRES.UI"
    }

    /// 0x4bdaf0.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        let button = h.tree.get("BUTTON1");
        h.hook_button(button);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Hide => {
                Self::clear(h);
                h.ctl.handles_back = false;
            }
            Event::Activate(o) => self.enter(h, o),
            Event::Draw(_) if self.network != h.cx.flow.network => {
                self.network.clone_from(&h.cx.flow.network);
                Self::clear(h);
                let game = Game::new(h);
                Table { h, game: &game }.network();
            }
            Event::AnimationEnd(o, _) => {
                if h.tree.get("REEF") == o {
                    if self.page == Page::Leaving {
                        // 0x4c0290
                        h.tree.clock_mut(o, Channel::Colour).end = Callback::None;
                        h.done();
                    } else {
                        Self::swell(h);
                    }
                    return;
                }
                match self.page {
                    // the first bounce starts at y 0.4 and goes to -0.07
                    Page::Emblem => {
                        let first = h.tree.position_end(o, 1) == super::cut(0.4);
                        Self::bounce(h, first);
                    }
                    Page::Table | Page::Leaving => Self::fly(h),
                }
            }
            _ => {}
        }
    }
}
