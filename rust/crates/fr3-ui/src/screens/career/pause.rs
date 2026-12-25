//! The menus over a race: pause (`PAUSE.UI`), RACE END (`RCEND.UI`) and END OF ROUND (`ERND.UI`).

use super::model::Motion;
use crate::Module;
use crate::engine::message::RIGHT;
use crate::engine::tree::Object;
use crate::engine::{Event, Handle, Screen};
use fr3_api::sound::SoundEvent;
use fr3_base::{Real, r};
use fr3_input::Context;
use fr3_sim::replay::mode::PLAYING;

/// Modules 0x35 and 0x36, the same menu for player 1 and 2 (0x4bc8a0 .. 0x4bd3b0).
#[derive(Default)]
pub struct Pause {
    /// 0x8da7d8: the row with the focus; coming back from RACE RULES or OPTIONS finds it again.
    last: usize,
    /// 0x8da7a8: where the file puts the rows.
    places: [[f32; 2]; 6],
}

/// Rows and their values, from top to bottom (0x591e50, 0x4bc884).
const ROWS: [(&str, i32); 6] = [
    ("RESUME", 1),
    ("RESTART", 2),
    ("EXITREPLAY", 5),
    ("RULES", 3),
    ("OPTIONS", 4),
    ("RETIRE", 5),
];
const RESTART: usize = 1;
const EXIT_REPLAY: usize = 2;
const RULES: usize = 3;

/// 0x4bca20, 0x4bcf00, 0x4bcf90: the picture falls, overshoots and settles.
const BOUNCE: [Motion; 3] = [
    Motion {
        from: [0.417, -0.425, 0.166, 0.404],
        to: [0.417, 0.204, 0.166, 0.15],
        delay: None,
        length: 0.166_667,
    },
    Motion {
        from: [0.417, 0.204, 0.166, 0.15],
        to: [0.417, 0.031, 0.166, 0.256],
        delay: None,
        length: 0.066_667,
    },
    Motion {
        from: [0.417, 0.031, 0.166, 0.256],
        to: [0.417, 0.121, 0.166, 0.219],
        delay: None,
        length: 0.066_667,
    },
];

impl Pause {
    fn row(h: &Handle, i: usize) -> Object {
        h.tree.get(ROWS[i].0)
    }

    /// 0x4bd290: a cup's race cannot be started again.
    fn without_restart(h: &Handle) -> bool {
        (h.cx.flow.flow, h.cx.flow.single_type) == (2, 1) || h.cx.flow.online.session.is_some()
    }

    fn in_replay(h: &Handle) -> bool {
        h.cx.world.is_some_and(|w| w.clock.replay_mode == PLAYING)
    }

    /// 0x4bd180: rows below a missing one take the height of the row before them; each keeps its own x.
    fn place_rows(&self, h: &mut Handle) {
        for (i, [x, y]) in self.places.into_iter().enumerate() {
            let o = Self::row(h, i);
            h.tree.set_x(o, x);
            h.tree.set_y(o, y);
        }
        let close_up = |h: &mut Handle, missing: usize| {
            let mut y = h.tree.start_fraction(Self::row(h, missing), 1);
            for i in missing + 1..ROWS.len() {
                let o = Self::row(h, i);
                let own = h.tree.start_fraction(o, 1);
                h.tree.set_y(o, y);
                y = own;
            }
        };
        if Self::without_restart(h) {
            let o = Self::row(h, RESTART);
            h.tree.set_drawable(o, false);
            close_up(h, RESTART);
        }
        if h.cx.flow.flow == 6 {
            close_up(h, RULES);
        }
    }

    /// 0x4bd020.
    fn choose_rows(h: &mut Handle) {
        let replay = Self::in_replay(h);
        for (i, (id, _)) in ROWS.iter().enumerate() {
            let on = match i {
                0 => continue,
                EXIT_REPLAY => replay,
                RESTART => !replay && !Self::without_restart(h),
                RULES => !replay && h.cx.flow.flow != 6,
                _ => !replay,
            };
            h.show_ids(&[id], on);
        }
    }

    /// 0x4bd2d0: the dark box reaches twelve pixels over the first and the last row.
    fn fit_box(h: &mut Handle) {
        let shown = (0..ROWS.len()).filter(|&i| h.tree.is_drawable(Self::row(h, i)));
        let rows: Vec<usize> = shown.collect();
        let (first, last) = (Self::row(h, rows[0]), Self::row(h, rows[rows.len() - 1]));
        let height = Real::int(h.tree.screen[1]);
        let top = (r(h.tree.start_fraction(first, 1)) - r(12.0) / height).s();
        let y = h.tree.start_fraction(last, 1);
        let bottom = (r(h.tree.size_fraction(last, 1)) + y).s();
        let full = (r(12.0) / height + (r(bottom) - top)).s();
        let o = h.tree.get("DARKBKG");
        h.tree.set_y(o, top);
        h.tree.set_height(o, full);
    }

    /// 0x4bca20.
    fn show(&mut self, h: &mut Handle) {
        self.place_rows(h);
        if h.cx.flow.flow == 6 {
            self.last = 0;
        }
        Self::choose_rows(h);
        let row = if h.cx.flow.from_back { self.last } else { 0 };
        let o = Self::row(h, row);
        self.set_focus(o, h);
        h.show_overlay();
        h.show_ids(&["BUTTONSWINDOW"], false);
        let dark = h.tree.get("DARKBKG");
        h.on_arrival(dark, true);
        let root = h.tree.root();
        h.tree.restart(root);
        let icon = h.tree.get("PAUSEICON");
        h.move_box(icon, &BOUNCE[0]);
        h.on_all_ends(icon, true);
        h.tree.restart(icon);
        for (i, (_, value)) in ROWS.into_iter().enumerate() {
            // player 2 has neither the rules nor the options
            let enabled = h.module == Module::PauseOptionsPlayer1 || !matches!(value, 3 | 4);
            let o = Self::row(h, i);
            h.light_row(o, enabled);
        }
        if h.module == Module::PauseOptionsPlayer2 {
            // 0x4bcbdb with 0x4a53b0: who stopped the race has the menu, with his own pad
            h.cx.input.set_context(Context::Menu(1), None);
        }
        h.ctl.handles_back = true;
        Self::fit_box(h);
    }
}

impl Screen for Pause {
    fn file(&self) -> &'static str {
        "UI/PAUSE.UI"
    }

    /// 0x4bc8a0.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        for (i, (id, value)) in ROWS.into_iter().enumerate() {
            let o = h.tree.get(id);
            h.tree[o].item = value;
            h.hook_button(o);
            self.places[i] = [0, 1].map(|axis| h.tree.start_fraction(o, axis));
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            // 0x4bcc7a
            Event::Hide => {
                if h.message_open() {
                    self.close_message(h);
                }
                h.ctl.handles_back = false;
            }
            // 0x4bccb0
            Event::Focus(o) => {
                self.last = (0..ROWS.len()).find(|&i| Self::row(h, i) == o).unwrap_or(self.last);
                let bar = h.tree.get("MENUBAR");
                h.move_bar(bar, o);
            }
            // 0x4bcd90
            Event::Activate(o) => {
                let value = h.tree[o].item;
                let question = match value {
                    2 => 0x2a3,
                    5 => 0x2a2,
                    _ => 0,
                };
                if question == 0 || Self::in_replay(h) {
                    h.put_number(0x31, value);
                    h.done();
                } else {
                    let root = h.tree.root();
                    h.tree.release(root);
                    h.ask(question);
                }
            }
            // 0x4bce40, 0x4bce90
            Event::Message(item) => {
                self.close_message(h);
                if item != RIGHT {
                    let value = ROWS[self.last].1;
                    h.put_number(0x31, value);
                    h.done();
                }
            }
            Event::AnimationEnd(o, _) => {
                if h.tree.get("DARKBKG") == o {
                    // 0x4bcee0
                    h.on_arrival(o, false);
                    h.show_ids(&["BUTTONSWINDOW"], true);
                    return;
                }
                // the picture: which step ended shows in where it went to
                let went_to = |m: &Motion| h.tree.position_end(o, 1) == super::cut(m.to[1]);
                let step = BOUNCE.iter().position(went_to).unwrap_or(0) + 1;
                h.move_box(o, &BOUNCE[step]);
                h.on_all_ends(o, step == 1);
                h.tree.restart(o);
            }
            _ => {}
        }
    }
}

/// A menu whose last questions silence the race: 0x4bda20, 0x4bda70, 0x4cc6c0, 0x4cc740.
fn answer<S: Screen>(screen: &mut S, h: &mut Handle, item: i32, kind: i32, value: i32) {
    screen.close_message(h);
    if item == RIGHT {
        h.sounds.push(SoundEvent::ResumeAll);
    } else {
        h.put_number(kind, value);
        h.done();
    }
}

/// Module 0x38 (0x4bd5f0 .. 0x4bdac0).
#[derive(Default)]
pub struct RaceEnd {
    asked: i32,
}

/// Rows and their values (0x591e8c).
const ENDS: [(&str, i32); 3] = [("REPLAY", 1), ("RETRY", 2), ("EXIT", 4)];

impl Screen for RaceEnd {
    fn file(&self) -> &'static str {
        "UI/RCEND.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        for (id, value) in ENDS {
            let o = h.tree.get(id);
            h.tree[o].item = value;
            h.hook_button(o);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4bd710
            Event::Show => {
                let exit = h.tree.get("EXIT");
                self.set_focus(exit, h);
                h.show_overlay();
                let root = h.tree.root();
                h.tree.restart(root);
                for (id, value) in ENDS {
                    let o = h.tree.get(id);
                    h.light_row(o, value != 1 || h.cx.flow.replay_valid);
                    h.tree.set_drawable(o, true);
                }
                h.show_ids(&["BUTTONSWINDOW"], false);
                let white = h.tree.get("WHITEBKG");
                h.on_arrival(white, true);
                h.ctl.handles_back = true;
            }
            // 0x4bd8d0
            Event::Focus(o) => {
                let bar = h.tree.get("MENUBAR");
                h.move_bar(bar, o);
            }
            // 0x4bd980
            Event::Activate(o) => {
                let value = h.tree[o].item;
                let question = match value {
                    2 => 0x1fb,
                    4 => 0x1f8,
                    _ => {
                        h.put_number(0x33, value);
                        return h.done();
                    }
                };
                h.sounds.push(SoundEvent::PauseAll);
                h.tree.release(o);
                h.ask(question);
                self.asked = value;
            }
            Event::Message(item) => answer(self, h, item, 0x33, self.asked),
            // 0x4bdac0
            Event::AnimationEnd(o, _) => {
                h.on_arrival(o, false);
                h.show_ids(&["BUTTONSWINDOW"], true);
            }
            _ => {}
        }
    }
}

/// Module 0x47 (0x4cc3b0 .. 0x4cc780).
#[derive(Default)]
pub struct EndOfRound {
    asked: i32,
}

/// Buttons and the kinds of value that they leave (0x5920c4, 0x5920dc).
const ROUND_ENDS: [(&str, i32); 5] = [
    ("MAIN_MENU_BUTTON", MAIN_MENU),
    ("VIEW_REPLAY_BUTTON", 0x46),
    ("NEXT_ROUND_BUTTON", 0x2e),
    ("SAVE_GAME_BUTTON", 0x2f),
    ("RETIRE_COMP_BUTTON", RETIRE_FROM_CUP),
];
const MAIN_MENU: i32 = 0x2d;
const RETIRE_FROM_CUP: i32 = 0x37;

impl Screen for EndOfRound {
    fn file(&self) -> &'static str {
        "UI/ERND.UI"
    }

    /// 0x4cc3b0.
    fn load(&mut self, h: &mut Handle) {
        h.show_plain(false);
        for (id, value) in ROUND_ENDS {
            let o = h.tree.get(id);
            h.hook_button(o);
            h.tree[o].item = value;
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4cc450
            Event::Show => {
                for (id, _) in ROUND_ENDS {
                    let o = h.tree.get(id);
                    h.tree.set_font(o, 2);
                    h.tree.set_highlighted_font(o, 2);
                }
                let next = h.tree.get("NEXT_ROUND_BUTTON");
                self.set_focus(next, h);
                let more = h.cx.career.cup_rounds_left();
                let ids = ["MAIN_MENU_BUTTON", "SAVE_GAME_BUTTON", "RETIRE_COMP_BUTTON"];
                h.show_ids(&ids, more);
                h.tree.set_text_id(next, if more { 0x2e8 } else { 0x240 });
                let replay = h.tree.get("VIEW_REPLAY_BUTTON");
                h.light_row(replay, h.cx.flow.replay_valid);
                h.ctl.handles_back = true;
            }
            Event::Hide => h.ctl.handles_back = false,
            // 0x4cc710
            Event::Focus(o) | Event::Direction(o, _) => h.bar_to(o),
            // 0x4cc630
            Event::Activate(o) => {
                let kind = h.tree[o].item;
                let question = match kind {
                    MAIN_MENU => 0x595,
                    RETIRE_FROM_CUP => 0x594,
                    _ => {
                        h.put_number(kind, 0);
                        return h.done();
                    }
                };
                h.sounds.push(SoundEvent::PauseAll);
                h.ask(question);
                self.asked = kind;
            }
            Event::Message(item) => answer(self, h, item, self.asked, 0),
            _ => {}
        }
    }
}
