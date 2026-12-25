//! Pages whose rows lead to other pages: GAMEF.UI, MULTI.UI, OPTS.UI and PLAYR.UI (`ui-front.md` 5, 6, 7, 7.4).

use super::{in_race, row};
use crate::engine::message::RIGHT;
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Animation, Buttons, Channel, Event, Handle, InputMode, Object, Screen, colours, rgba};
use fr3_api::sound::{Speech, UiSound};
use fr3_base::Real;
use fr3_career::cheat::{self, Cheat};
use fr3_career::details::HelpPage;
use fr3_input::Context;

/// Value: what was chosen on the main menu or the multiplayer page.
const FLOW: i32 = 0x1b;
/// Value: the page of the options.
const OPTION: i32 = 0x30;
/// Value: the player whose controls are to be changed.
const PLAYER: i32 = 0x11;

/// The page `UI/OPTS.UI` stays the same object over a race.
fn keep_hooks(h: &mut Handle) {
    let root = h.tree.root();
    h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
}

/// The row that had the focus last, by its place.
fn bar_to(h: &mut Handle, o: Object) {
    let bar = h.tree.get("MENUBAR");
    h.move_bar(bar, o);
}

/// Module 0x13 (0x4b42d0 .. 0x4b46cf).
#[derive(Debug)]
pub struct MainMenu {
    /// 0x591cc0: the row that had the focus last.
    last: usize,
    rows: Vec<Object>,
    cheat: Cheat,
}

impl Default for MainMenu {
    fn default() -> Self {
        Self {
            last: 1,
            rows: Vec::new(),
            cheat: Cheat::default(),
        }
    }
}

/// Item, text and speech of each row (0x591ca0, 0x4b4568).
const MAIN_ROWS: [(i32, i32, u16); 6] = [
    (1, 0xbc, 0xc2),
    (2, 0xbe, 0xc4),
    (3, 0xba, 0xba),
    (4, 0xbb, 0xbd),
    (5, 0x123, 0xae),
    (7, 0xb8, 0xb6),
];
const EXIT: i32 = 7;

impl Screen for MainMenu {
    fn file(&self) -> &'static str {
        "UI/GAMEF.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        keep_hooks(h);
        let version = h.tree.get("GAME_VERSION_INFO");
        h.tree.set_drawable(version, false);
        for (i, (item, text, _)) in MAIN_ROWS.into_iter().enumerate() {
            let t = &mut *h.tree;
            let o = t.get(&format!("BUTTON{}", i + 1));
            t.clock_mut(o, Channel::Colour).animation = Animation::PingPong;
            t.set_drawable(o, true);
            row(t, o, item);
            t.set_text_id(o, text);
            self.rows.push(o);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4b4430
            Event::Show => {
                self.set_focus(self.rows[self.last], h);
                h.show_standard(0x1aa, true, true);
                let all_there = match h.cx.career.current {
                    Some(i) => h.cx.input.attach_profile(&mut h.cx.career.profiles[i]),
                    None => true,
                };
                if !all_there {
                    let text = h.tree.texts.get(0x46d).to_owned();
                    h.open_message(&text, Buttons::One, false);
                }
            }
            // 0x4b44b0
            Event::Focus(o) => {
                self.last = self.rows.iter().position(|&x| x == o).unwrap_or(self.last);
                bar_to(h, o);
            }
            // 0x4b4590
            Event::Activate(o) => {
                let item = h.tree[o].item;
                if item == EXIT {
                    let root = h.tree.root();
                    h.tree.release(root);
                    let [question, ok, cancel] = [0xb9, 0x2b9, 0x2aa].map(|id| h.tree.texts.get(id).to_owned());
                    h.open_message(&question, Buttons::Two, true);
                    h.message_buttons(&ok, &cancel);
                } else {
                    h.put_number(FLOW, item);
                    h.accept_transition();
                }
                if let Some(r) = MAIN_ROWS.iter().find(|r| r.0 == item) {
                    h.speech(r.2);
                }
            }
            // 0x4b46a0
            Event::Message(button) => {
                self.close_message(h);
                if button != RIGHT {
                    h.quit();
                }
            }
            // 0x49ff10
            Event::Cheat(true) => {
                self.cheat.begin(true);
                h.ctl.input = InputMode::CheatCode;
                h.cx.input.set_context(Context::CheatCode, None);
            }
            // 0x49ff80
            Event::Cheat(false) => {
                if h.ctl.input == InputMode::CheatCode {
                    self.cheat.end();
                    h.ctl.input = InputMode::Menu;
                    h.cx.input.open_menu();
                }
            }
            // 0x4a0100, 0x4a0250
            Event::Arrow(arrow) => {
                if !self.cheat.key(arrow) {
                    return;
                }
                h.cx.career.unlock_everything();
                h.sound(UiSound::Positive);
                h.speech(cheat::SPEECH as u16);
            }
            _ => {}
        }
    }
}

/// Module 0x14 (0x4b8a70 .. 0x4b8d3c).
#[derive(Debug, Default)]
pub struct Multiplayer {
    /// 0x591d7c: NETWORK had the focus last.
    network: bool,
}

const SPLIT_SCREEN: i32 = 3;
const NETWORK: i32 = 6;

impl Screen for Multiplayer {
    fn file(&self) -> &'static str {
        "UI/MULTI.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        keep_hooks(h);
        for (id, item) in [("BUTTON1", SPLIT_SCREEN), ("BUTTON2", NETWORK)] {
            let o = h.tree.get(id);
            row(h.tree, o, item);
        }
        let network = h.tree.get("BUTTON2");
        h.tree.set_text_id(network, 0xc3);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4b8b80
            Event::Show => {
                let o = h.tree.get(if self.network { "BUTTON2" } else { "BUTTON1" });
                self.set_focus(o, h);
                h.show_standard(0x1aa, true, true);
            }
            Event::Hide => {
                if h.message_open() {
                    self.close_message(h);
                }
            }
            // 0x4b8c00
            Event::Focus(o) => {
                self.network = h.tree[o].item == NETWORK;
                bar_to(h, o);
            }
            // 0x4b8cc0: the help box of the next page speaks for itself
            Event::Activate(o) => {
                let item = h.tree[o].item;
                h.put_number(FLOW, item);
                h.accept_transition();
                if item == NETWORK {
                    h.speech(0xbc);
                } else if !h.cx.career.needs_help(HelpPage::SplitScreen) {
                    h.speech(0xc5);
                }
            }
            _ => {}
        }
    }
}

/// Module 0x2a (0x4bbf80 .. 0x4bc874), from the main menu and over a paused race.
#[derive(Debug, Default)]
pub struct Options {
    /// 0x591e48: row with the focus, 0 GAME .. 4 CREDITS.
    last: usize,
    rows: Vec<Object>,
    /// 0x8da770: places of AUDIO and DISPLAY in the file, x and y.
    places: [[f32; 2]; 2],
}

/// Item and speech of GAME, AUDIO, DISPLAY, CONTROLS, CREDITS (0x4bbf60, 0x4bc27c).
const OPTION_ROWS: [(i32, u16); 5] = [(6, 0xb8), (1, 0xac), (5, 0xb4), (3, 0xb2), (4, 0xb3)];
const AUDIO: usize = 1;
const DISPLAY: usize = 2;
/// Places of AUDIO and DISPLAY over a race (0x8da760).
const PLACES_IN_RACE: [[f32; 2]; 2] = [
    [0.390_625, f32::from_bits(0x3eea_a002)],
    [f32::from_bits(0x3eb3_400c), f32::from_bits(0x3f03_2ffd)],
];

/// Moves BACK and gives it a colour.
pub(super) fn place_back(h: &mut Handle, icon: f32, text: f32, colour: u32) {
    super::move_y(h.tree, "BACK_ICON", icon);
    super::move_y(h.tree, "BACK_TEXT", text);
    let o = h.tree.get("BACK_TEXT");
    h.tree.set_font_colour(o, colour);
}

/// Background, title and dark strip: over a race there is no picture and no title.
pub(super) fn set_scene(h: &mut Handle, picture: &str, over_race: bool) {
    let t = &mut *h.tree;
    let root = t.root();
    let picture = if over_race { 0 } else { t.assets.textures.index(picture) };
    t.set_clear(root, over_race);
    t.set_texture_index(root, picture);
    let [title, strip] = ["TITLE", "IN_GAME_DARK_STRIP"].map(|id| t.get(id));
    t.set_drawable(title, !over_race);
    t.set_drawable(strip, over_race);
}

/// Text of BACK over a race.
pub(super) const BACK_IN_RACE: u32 = rgba(204, 204, 204, 255);

impl Options {
    fn place(&self, h: &mut Handle, places: [[f32; 2]; 2]) {
        for (o, [x, y]) in self.rows[AUDIO..=DISPLAY].iter().zip(places) {
            h.tree.set_x_start(*o, (Real::ONE + x).s());
            h.tree.set_x_end(*o, x);
            h.tree.set_y(*o, y);
        }
    }

    /// 0x4bc350.
    fn layout(&mut self, h: &mut Handle, over_race: bool) {
        h.show_standard(0x1ae, true, true);
        set_scene(h, "GRAPHICS\\GAME\\BKGNDS\\49.PSD", over_race);
        if !over_race {
            for &o in &self.rows {
                h.tree.set_font_colour(o, colours::TEXT);
                h.tree.set_highlighted_font_colour(o, colours::FOCUS);
                h.tree.set_disabled(o, false);
                h.tree.set_drawable(o, true);
            }
            self.place(h, self.places);
            place_back(h, 0.87083, 0.847_917, colours::FOCUS);
            return;
        }
        for (i, &o) in self.rows.iter().enumerate() {
            if matches!(i, AUDIO | DISPLAY) {
                h.tree.set_font_colour(o, colours::LIGHT);
                h.tree.set_highlighted_font_colour(o, colours::LIGHT_FOCUS);
            } else {
                h.tree.set_disabled(o, true);
                h.tree.set_drawable(o, false);
            }
        }
        self.place(h, PLACES_IN_RACE);
        if !matches!(self.last, AUDIO | DISPLAY) {
            self.last = AUDIO;
        }
        // 0x49c5c0
        if h.cx.world.is_some_and(|w| w.flow.race.humans > 1) {
            let display = self.rows[DISPLAY];
            h.tree.set_font_colour(display, colours::DISABLED);
            h.tree.set_disabled(display, true);
            self.last = AUDIO;
        }
        place_back(h, 0.681_263, 0.664_565, BACK_IN_RACE);
    }
}

impl Screen for Options {
    fn file(&self) -> &'static str {
        "UI/OPTS.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        keep_hooks(h);
        for (i, (item, _)) in OPTION_ROWS.into_iter().enumerate() {
            let o = h.tree.get(&format!("BUTTON{}", i + 1));
            h.tree.set_drawable(o, true);
            row(h.tree, o, item);
            self.rows.push(o);
        }
        // 0x4bc7f0
        self.places = [AUDIO, DISPLAY].map(|i| {
            let o = self.rows[i];
            [h.tree.end_fraction(o, 0), h.tree.start_fraction(o, 1)]
        });
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4bc130
            Event::Show => {
                let over_race = in_race(h);
                self.layout(h, over_race);
                self.set_focus(self.rows[self.last], h);
                if !over_race {
                    h.show_standard(0x1ae, true, true);
                }
                self.set_focus(self.rows[self.last], h);
            }
            // 0x4bc1a0
            Event::Focus(o) => {
                self.last = self.rows.iter().position(|&x| x == o).unwrap_or(self.last);
                bar_to(h, o);
            }
            // 0x4bc2a0
            Event::Activate(o) => {
                let item = h.tree[o].item;
                h.put_number(OPTION, item);
                if in_race(h) {
                    h.done();
                } else {
                    h.accept_transition();
                }
                if let Some(r) = OPTION_ROWS.iter().find(|r| r.0 == item) {
                    h.speech(r.1);
                }
            }
            _ => {}
        }
    }
}

/// Module 0x2e (0x4bd3c0 .. 0x4bd5e0).
#[derive(Debug, Default)]
pub struct ControlsPlayer {
    /// 0x591e80.
    last: usize,
}

const PLAYERS: [&str; 2] = ["PLAYER1", "PLAYER2"];
/// `UI_MAIN_PLAYER_1`, `UI_MAIN_PLAYER_2`.
const PLAYER_SPEECH: [Speech; 2] = [Speech(0xbf), Speech(0xc0)];

impl Screen for ControlsPlayer {
    fn file(&self) -> &'static str {
        "UI/PLAYR.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        keep_hooks(h);
        for (i, id) in PLAYERS.into_iter().enumerate() {
            let o = h.tree.get(id);
            row(h.tree, o, i as i32);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4bd4a0
            Event::Show => {
                let o = h.tree.get(PLAYERS[self.last]);
                self.set_focus(o, h);
                h.show_standard(0x1b0, true, true);
            }
            // 0x4bd510
            Event::Focus(o) => {
                self.last = h.tree[o].item as usize;
                h.value_row(o, false, false, false);
            }
            // 0x4bd590
            Event::Activate(o) => {
                let player = h.tree[o].item;
                h.put_number(PLAYER, player);
                h.speech(PLAYER_SPEECH[player as usize].0);
                h.accept_transition();
            }
            _ => {}
        }
    }
}
