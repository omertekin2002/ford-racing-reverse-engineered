//! SINGLE PLAYER (`FORD.UI`), DRIVER DETAILS (`DRDET.UI`) and SUMMARY (`STATS.UI`).

use crate::engine::tree::{Callback, Object};
use crate::engine::{Event, Handle, Screen};
use fr3_base::{Real, r};

/// Module 0x3d (0x4b3bd0 .. 0x4b3e00): the kinds of game for one player, DRIVER DETAILS and SAVE GAME.
#[derive(Default)]
pub struct SinglePlayer;

/// Texts of BUTTON1 .. BUTTON5 (0x591c80).
const GAMES: [i32; 5] = [0xc0, 0xb5, 0xb6, 0xb7, 0xbd];

impl Screen for SinglePlayer {
    fn file(&self) -> &'static str {
        "UI/FORD.UI"
    }

    /// 0x4b3c10.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        for (i, text) in GAMES.into_iter().enumerate() {
            let o = h.tree.get(&format!("BUTTON{}", i + 1));
            h.tree[o].item = i as i32 + 1;
            h.hook_button(o);
            h.tree.set_text_id(o, text);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4b3ce0
            Event::Show => {
                let last = match (h.cx.flow.flow, h.cx.flow.single_type) {
                    (2, n @ 1..=5) => n,
                    _ => 1,
                };
                let o = h.tree.get(&format!("BUTTON{last}"));
                self.set_focus(o, h);
                h.show_standard(0x1bb, true, true);
            }
            // 0x4b3d40
            Event::Focus(o) => {
                let bar = h.tree.get("MENUBAR");
                h.move_bar(bar, o);
            }
            // 0x4b3e00. A page whose help box comes speaks for itself.
            Event::Activate(o) => {
                let game = h.tree[o].item;
                h.put_number(0x1a, game);
                h.accept_transition();
                let seen = |page: usize| h.cx.career.profile().is_some_and(|p| p.help_seen[page] != 0);
                let speech = match game {
                    1 => seen(3).then_some(0x9b),
                    2 => seen(1).then_some(0x81),
                    3 => seen(2).then_some(0x8a),
                    4 => Some(0xb5),
                    _ => None,
                };
                if let Some(line) = speech {
                    h.speech(line);
                }
            }
            _ => {}
        }
    }
}

/// Module 8 (0x4b2610 .. 0x4b2800).
#[derive(Default)]
pub struct DriverDetails {
    /// 0x591c58: the row with the focus; it stays for the whole session.
    last: usize,
}

/// Buttons, value and announcement (0x4b25f0, 0x4b2600).
const DETAILS: [(&str, i32, u16); 3] = [
    ("GAME_SUMMARY_BUTTON", 1, 0xc7),
    ("RECORDS_BUTTON", 4, 0xc3),
    ("TROPHY_CABINET_BUTTON", 5, 0xc8),
];

impl Screen for DriverDetails {
    fn file(&self) -> &'static str {
        "UI/DRDET.UI"
    }

    /// 0x4b2610.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        for (id, value, _) in DETAILS {
            let o = h.tree.get(id);
            h.hook_button(o);
            h.tree[o].item = value;
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        let index = |h: &Handle, o: Object| DETAILS.iter().position(|d| h.tree.get(d.0) == o).unwrap_or(0);
        match event {
            // 0x4b2660
            Event::Show => {
                let o = h.tree.get(DETAILS[self.last].0);
                self.set_focus(o, h);
                h.show_standard(0x1a0, true, true);
                self.set_focus(o, h);
            }
            // 0x4b26c0
            Event::Focus(o) | Event::Direction(o, _) => {
                self.last = index(h, o);
                h.bar_to(o);
            }
            // 0x4b26f0
            Event::Activate(o) => {
                let (_, value, speech) = DETAILS[index(h, o)];
                h.put_number(0x16, value);
                h.accept_transition();
                h.speech(speech);
            }
            _ => {}
        }
    }
}

/// Module 0xe (0x4c3c00 .. 0x4c40e0). There is nothing to choose: BACK_ICON has the focus.
#[derive(Default)]
pub struct Summary {
    /// 0x8da900: the number that runs up to the percentage.
    percent: f32,
}

impl Summary {
    /// 0x4c3d60.
    fn fill(h: &mut Handle) {
        let s = h.cx.career.statistics();
        let name = h.cx.career.profile().map_or(String::new(), |p| p.name.to_string());
        let set = |h: &mut Handle, id: &str, text: String| {
            let o = h.tree.get(id);
            h.tree.set_text(o, text);
        };
        let label = |h: &mut Handle, id: &str, text: i32| {
            let text = format!("{}:", h.tree.texts.get(text));
            set(h, id, text);
        };
        label(h, "DRIVER_STAT_TYPE_PLAYER_TXT", 0x48e);
        set(h, "DRIVER_STAT_TYPE_PLAYER_VALUE", name);
        label(h, "DRIVER_STAT_TYPE_RATING_TXT", super::text::RATING);
        let rating = h.tree.get("DRIVER_STAT_TYPE_RATING_VALUE");
        h.tree.set_text_id(rating, s.rating);
        for (kind, [have, all]) in [
            ("RACE_TYPES", s.race_types),
            ("TRACKS", s.tracks),
            ("TROPHIES", s.trophies),
            ("VEHICLES", s.vehicles),
        ] {
            set(h, &format!("DRIVER_STAT_TYPE_{kind}_VALUE"), format!("{have}/{all}"));
        }
    }

    /// 0x4c3dd0: all of it in 0.7 s, whatever it is.
    fn count(&mut self, h: &mut Handle) {
        let all = Real::int(h.cx.career.profile().map_or(0, |p| p.percent_complete()));
        self.percent = (all * h.tick_dt() * 1.428_571_5 + self.percent).s();
        if r(self.percent) >= all {
            self.percent = all.s();
        }
        let number = h.tree.get("DRIVER_STAT_TYPE_PERCENTAGE_COMPLETE_VALUE");
        h.tree.set_text(number, format!("{:3}", r(self.percent).to_i32()));
        let [width, _] = h.text_size(number);
        let sign = h.tree.get("PERCENTAGE_SIGN");
        h.tree.set_text(sign, "%");
        let x = (r(h.tree.start_fraction(number, 0)) + width).s();
        h.tree.set_x_start(sign, x);
        h.tree.set_x_end(sign, x);
    }
}

impl Screen for Summary {
    fn file(&self) -> &'static str {
        "UI/STATS.UI"
    }

    /// 0x4c3c00.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        let root = h.tree.root();
        h.tree[root].on_draw = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4c3cf0
            Event::Show => {
                self.percent = 0.0;
                let o = h.tree.get("BACK_ICON");
                self.set_focus(o, h);
                h.show_standard(0x1a2, false, true);
                Self::fill(h);
            }
            Event::Draw(_) => self.count(h),
            _ => {}
        }
    }
}
