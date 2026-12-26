//! ROPT.UI: laps, opponents, field, difficulty and catch-up (0x4c27d0 .. 0x4c32c1, `ui-race-setup.md` 6).

use super::{FIELD, LAPS, LEVEL, OPPONENTS, SPLIT_SCREEN};
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Callback, Event, Handle, Look, Object, Screen, colours, rgba};
use fr3_api::sound::UiSound;
use fr3_career::race_setup::opponent_range;

/// Rows with values, in the order of their numbers 1..=5 (0x591f44).
const ROWS: [&str; 5] = ["LAPS", "OPPS", "FIELD", "DIFF", "CATCH_UP_BUTTON"];
/// Text `N/A`.
const NOT_AVAILABLE: i32 = 0x2b7;

/// Module 0x39.
#[derive(Debug)]
pub struct RaceOptions {
    /// 0x591f68: the mode of the last visit; a new one brings the usual laps and opponents back.
    mode: i32,
    /// 0x8da898
    laps: i32,
    /// 0x8da8a8
    opponents: i32,
    /// 0x8da8ac, 0x8da894
    range: [i32; 2],
    /// 0x8da89c: 1 MIX, 2 MATCH. It stays as long as the program runs.
    field: i32,
    /// 0x8da8a4: 1..=3.
    level: i32,
    /// 0x8da8a0
    catch_up: bool,
}

impl Default for RaceOptions {
    fn default() -> Self {
        Self {
            mode: 0,
            laps: 0,
            opponents: 0,
            range: [0; 2],
            field: 1,
            level: 0,
            catch_up: false,
        }
    }
}

impl RaceOptions {
    /// Label and value of a row.
    fn row(h: &Handle, i: usize) -> [Object; 2] {
        [h.tree.get(ROWS[i]), h.tree.get(&format!("{}NUMBER", ROWS[i]))]
    }

    fn split_screen(h: &Handle) -> bool {
        h.cx.flow.flow == SPLIT_SCREEN
    }

    /// 0x4c2980
    fn show(&mut self, h: &mut Handle) {
        let mode = h.cx.flow.race.mode;
        if mode != self.mode {
            (self.mode, self.laps, self.opponents) = (mode, 3, 5);
        }
        let split_screen = Self::split_screen(h);
        self.level = h.cx.career.profile().map_or(0, |p| p.level);
        let rules = h.cx.career.content.mode(mode);
        let max_laps = rules.max_laps;
        self.range = opponent_range(rules, h.cx.flow.race.humans(), split_screen);
        self.limit_opponents();
        if mode == 8 {
            self.opponents = if split_screen { 0 } else { 3 };
        }
        self.limit_laps(max_laps);
        let start = h.tree.get("RACE");
        self.set_focus(start, h);
        h.show_standard(0x1ba, true, true);
        self.catch_up = h.cx.career.profile().is_some_and(|p| p.catch_up != 0);
        for o in Self::row(h, 4) {
            h.tree.set_drawable(o, split_screen);
        }
        self.refresh(h);
    }

    fn limit_laps(&mut self, max: i32) {
        self.laps = if self.laps < 1 { 1 } else { self.laps.min(max) };
    }

    fn limit_opponents(&mut self) {
        let [min, max] = self.range;
        self.opponents = if self.opponents < min {
            min
        } else {
            self.opponents.min(max)
        };
    }

    /// 0x4c2b90: text of a value, and whether it can be changed.
    fn value(&self, row: usize, h: &Handle) -> (String, bool) {
        let mode = h.cx.flow.race.mode;
        let split_screen = Self::split_screen(h);
        let text = |id| h.tree.texts.get(id).to_owned();
        match row {
            0 => match mode {
                4 | 6 => (text(NOT_AVAILABLE), false),
                _ => (self.laps.to_string(), matches!(mode, 1 | 2 | 7 | 11)),
            },
            1 => match mode {
                4 | 9 | 10 | 11 => (text(NOT_AVAILABLE), false),
                // the player meets them one by one
                5 => ("6".into(), false),
                _ => (self.opponents.to_string(), matches!(mode, 1 | 2)),
            },
            2 if self.opponents == 0 || mode >= 9 => (text(NOT_AVAILABLE), false),
            2 => (text(if self.field == 1 { 0x192 } else { 0x193 }), true),
            3 if self.opponents == 0 && mode == 1 || split_screen && mode == 8 => (text(NOT_AVAILABLE), false),
            3 => {
                let id = match self.level {
                    1 => 0x10d,
                    2 => 0x10f,
                    _ => 0x10e,
                };
                (text(id), true)
            }
            _ => (text(if self.catch_up { 0x2ba } else { 0x2b8 }), true),
        }
    }

    /// 0x4c2b90
    fn refresh(&self, h: &mut Handle) {
        for i in 0..ROWS.len() {
            let [label, value] = Self::row(h, i);
            let (text, open) = self.value(i, h);
            h.tree.set_text(value, text);
            h.tree
                .set_font_colour(label, if open { colours::TEXT } else { colours::DISABLED });
            h.tree.set_disabled(label, !open);
            h.copy_look(value, label);
            if h.focus() == Some(label) {
                let (left, right) = (h.tree.get("LEFTARROW"), h.tree.get("RIGHTARROW"));
                let x = h.tree.position_end(right, 0);
                h.arrows_at_label(value, left, right);
                h.tree.move_start(right, 0, x);
            }
        }
    }

    /// 0x4c2f50: LEFT or RIGHT on a row.
    fn change(&mut self, row: usize, right: bool, h: &mut Handle) {
        let step = if right { 1 } else { -1 };
        let mut moved = true;
        match row {
            0 => {
                let max = h.cx.career.content.mode(self.mode).max_laps;
                moved = if right { self.laps < max } else { self.laps > 1 };
                self.laps += step;
                self.limit_laps(max);
            }
            1 => {
                let [min, max] = self.range;
                moved = if right {
                    max > self.opponents
                } else {
                    min < self.opponents
                };
                self.opponents += step;
                self.limit_opponents();
            }
            2 => self.field = (self.field + step - 1).rem_euclid(2) + 1,
            3 => self.level = (self.level + step - 1).rem_euclid(3) + 1,
            _ => self.catch_up = !self.catch_up,
        }
        if moved {
            h.sound(UiSound::Horizontal);
        }
    }

    /// The end of 0x4c2f50: the bar goes to the row, the arrows beside its value.
    fn row_event(&self, o: Object, h: &mut Handle) {
        self.refresh(h);
        match ROWS.iter().position(|id| h.tree[o].id.as_deref() == Some(*id)) {
            Some(i) => {
                let [_, value] = Self::row(h, i);
                h.value_row(value, true, true, true);
            }
            None => h.value_row(o, false, false, false),
        }
    }

    /// 0x4c3210
    fn accept(&mut self, o: Object, h: &mut Handle) {
        let start = h.tree.get("RACE");
        if o != start {
            h.tree.release(o);
            h.ctl.accept_sound = Some(UiSound::Vertical);
            self.set_focus(start, h);
            return;
        }
        if Self::split_screen(h) {
            let on = self.catch_up;
            if let Some(p) = h.cx.career.profile_mut() {
                p.catch_up = u8::from(on);
            }
        }
        h.put_number(LAPS, self.laps);
        h.put_number(OPPONENTS, self.opponents);
        h.put_number(FIELD, self.field);
        h.put_number(LEVEL, self.level);
        h.speech(0xca);
        h.accept_transition();
    }
}

impl Screen for RaceOptions {
    fn file(&self) -> &'static str {
        "UI/ROPT.UI"
    }

    /// 0x4c27d0
    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
        let start = h.tree.get("RACE");
        let gold = rgba(0xd8, 0xea, 0xf2, 0);
        h.tree
            .set_look_font_colour_start(start, Look::Normal, gold | 0xa4 << 24);
        h.tree.set_look_font_colour_end(start, Look::Normal, gold | 0xff << 24);
        for i in 0..ROWS.len() {
            let [label, _] = Self::row(h, i);
            h.tree[label].item = i as i32 + 1;
        }
        for o in (0..ROWS.len())
            .map(|i| Self::row(h, i)[0])
            .chain([start])
            .collect::<Vec<_>>()
        {
            (h.tree[o].on_activate, h.tree[o].on_event) = (Callback::Screen, Callback::Screen);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Focus(o) => self.row_event(o, h),
            Event::Direction(o, code) => {
                let row = usize::try_from(h.tree[o].item - 1).ok().filter(|&i| i < ROWS.len());
                if let (Some(row), 2 | 3) = (row.filter(|_| h.tree.find("RACE") != Some(o)), code) {
                    self.change(row, code == 3, h);
                }
                self.row_event(o, h);
            }
            Event::Activate(o) => self.accept(o, h),
            _ => {}
        }
    }
}
