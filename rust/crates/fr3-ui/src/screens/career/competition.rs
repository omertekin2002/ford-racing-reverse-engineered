//! The map of the cups (`CMPSL.UI`) and COMPETITION DETAILS (`CMPDS.UI`).

use super::{OWN_ROW, TABLE, cup_picture, level_text, ordinal, text};
use crate::engine::message::{LEFT, SINGLE};
use crate::engine::tree::{Animation, Callback, Object, rgba};
use crate::engine::{Buttons, Event, Handle, Screen};
use fr3_api::sound::{SoundEvent, UiSound};
use fr3_api::ui2d::Argb;
use fr3_base::{Real, r};
use fr3_career::cup::{Status, points_for};
use fr3_career::details::HelpPage;

/// Module 7 (0x4af010 .. 0x4afbd0).
#[derive(Default)]
pub struct Select {
    /// 0x591be4: the cup looked at last, from 0. **The page always opens with it**, also when another one is in progress.
    cup: usize,
}

const CUPS: usize = 14;

/// Where the arrow keys lead from each cup, cups counted from 1; 0 = nowhere (0x4af1b0 .. 0x4af288).
const TO_DOWN: [u8; CUPS] = [0, 3, 0, 5, 6, 0, 8, 0, 10, 11, 0, 13, 0, 0];
const TO_LEFT: [u8; CUPS] = [0, 1, 1, 2, 2, 3, 5, 5, 7, 7, 8, 10, 10, 12];
const TO_RIGHT: [u8; CUPS] = [2, 5, 5, 7, 7, 8, 10, 10, 12, 12, 13, 14, 14, 0];
const TO_UP: [u8; CUPS] = [0, 0, 2, 0, 4, 5, 0, 7, 0, 9, 10, 0, 12, 0];

/// The lines that leave each cup, cups counted from 1 (0x4aef9c).
const LINES: [&[usize]; CUPS] = [
    &[2, 3],
    &[4, 5],
    &[5, 6],
    &[7],
    &[7, 8],
    &[8],
    &[9, 10],
    &[10, 11],
    &[12],
    &[12, 13],
    &[13],
    &[14],
    &[14],
    &[],
];

/// Tints of a cup's picture (0x4af490).
const LOCKED: Argb = rgba(102, 102, 102, 255);
const PLAIN: Argb = rgba(126, 159, 171, 255);
const FIRST: Argb = rgba(255, 249, 135, 255);
const SECOND: Argb = rgba(165, 233, 239, 255);

impl Select {
    fn icon(h: &Handle, cup: usize) -> Object {
        h.tree.get(&format!("COMP_ICON_{}", cup + 1))
    }

    fn locked(h: &Handle, cup: usize) -> bool {
        h.cx.career.cup_status(cup as i32 + 1) == Status::Locked
    }

    /// 0x4af520.
    fn icons(h: &mut Handle) {
        for i in 0..CUPS {
            let o = Self::icon(h, i);
            let picture = h.texture(&cup_picture(&h.cx.career.content.cups[i].icon));
            h.tree.set_texture(o, Some(picture));
            let tint = match h.cx.career.cup_result(i as i32 + 1) {
                _ if Self::locked(h, i) => LOCKED,
                1 => FIRST,
                2 | 3 => SECOND,
                _ => PLAIN,
            };
            h.tree.set_colour(o, tint);
        }
    }

    /// 0x4af730: the ring stands two pixels outside the picture. It jumps.
    fn halo(&self, h: &mut Handle) {
        let icon = Self::icon(h, self.cup);
        let halo = h.tree.get("COMP_HALO");
        let [w, hh] = h.tree.screen.map(Real::int);
        let at = [0, 1].map(|a| h.tree.start_fraction(icon, a));
        let size = [0, 1].map(|a| h.tree.size_fraction(icon, a));
        h.tree.set_x(halo, (r(at[0]) - r(2.0) / w).s());
        h.tree.set_y(halo, (r(at[1]) - r(2.0) / hh).s());
        h.tree.set_width(halo, (r(4.0) / w + size[0]).s());
        h.tree.set_height(halo, (r(4.0) / hh + size[1]).s());
    }

    /// 0x4af860.
    fn texts(&self, h: &mut Handle) {
        let cup = &h.cx.career.content.cups[self.cup];
        let (title, level) = (cup.text, level_text(cup.level));
        let status = h.cx.career.cup_status(self.cup as i32 + 1).text();
        let button = h.tree.get("MAIN_COM_BUTTON");
        h.tree.set_text_id(button, title);
        let description = format!(
            "{}\n{}",
            h.labelled(text::COMPETITION_STATUS, h.tree.texts.get(status)),
            h.labelled(text::DIFFICULTY, h.tree.texts.get(level)),
        );
        let o = h.tree.get("COMP_DESC_TEXT");
        h.tree.set_text(o, description);
    }

    /// 0x4af9d0. The lines do not fade with the page.
    fn lines(h: &mut Handle) {
        let screen = h.tree.screen;
        let half = (Real::int(screen[1]) * 0.004_882).s();
        let middle = |h: &Handle, cup: usize| {
            let o = Self::icon(h, cup);
            [0, 1].map(|a| {
                let half = (r(h.tree.size_fraction(o, a)) * 0.5).s();
                let at = (r(h.tree.start_fraction(o, a)) + half).s();
                (Real::int(screen[a]) * at).s()
            })
        };
        for (from, targets) in LINES.iter().enumerate() {
            for to in targets.iter().map(|&n| n - 1) {
                let colour = if Self::locked(h, to) {
                    LOCKED
                } else {
                    rgba(51, 51, 51, 255)
                };
                let ends = (middle(h, from), middle(h, to));
                h.line(ends.0, ends.1, half, colour);
            }
        }
    }

    /// The cup is chosen.
    fn choose(&self, h: &mut Handle) {
        h.put_number(7, self.cup as i32 + 1);
        h.accept_transition();
        let speech = h.cx.career.content.cups[self.cup].speech;
        h.speech(speech as u16);
    }

    /// 0x4af3a0.
    fn enter(&self, h: &mut Handle, button: Object) {
        if Self::locked(h, self.cup) {
            h.tree.release(button);
            h.ctl.accept_sound = Some(UiSound::Locked);
            return;
        }
        let Some(lost) = h.cx.career.cup_lost_by(self.cup as i32 + 1) else {
            return self.choose(h);
        };
        let title = h.cx.career.content.cups[lost as usize - 1].text;
        let question = h.word(0x512).replacen("(NAME)", h.tree.texts.get(title), 1);
        h.open_message(&question, Buttons::Two, true);
        let (ok, cancel) = (h.word(text::OK), h.word(text::CANCEL));
        h.message_buttons(&ok, &cancel);
    }
}

impl Screen for Select {
    fn file(&self) -> &'static str {
        "UI/CMPSL.UI"
    }

    /// 0x4af010.
    fn load(&mut self, h: &mut Handle) {
        let button = h.tree.get("MAIN_COM_BUTTON");
        h.hook_button(button);
        let lines = h.tree.get("LINE_PLOTER");
        h.tree[lines].on_draw = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4af0a0
            Event::Show => {
                h.show_standard(0x1be, true, true);
                Self::icons(h);
                let button = h.tree.get("MAIN_COM_BUTTON");
                self.set_focus(button, h);
                h.bar_to(button);
                self.halo(h);
                self.texts(h);
                if !h.cx.flow.from_back && h.cx.career.needs_help(HelpPage::Competition) {
                    h.help_box(HelpPage::Competition);
                }
            }
            // 0x4af290. A key that leads nowhere is silent.
            Event::Direction(_, code) => {
                let table = match code {
                    1 => &TO_DOWN,
                    2 => &TO_LEFT,
                    3 => &TO_RIGHT,
                    _ => &TO_UP,
                };
                if let Some(next) = usize::from(table[self.cup]).checked_sub(1) {
                    self.cup = next;
                    h.sound(UiSound::Horizontal);
                }
                self.halo(h);
                self.texts(h);
            }
            Event::Draw(_) => Self::lines(h),
            Event::Activate(o) => self.enter(h, o),
            Event::Message(item) => {
                if item == SINGLE {
                    h.sounds.push(SoundEvent::SpeechStop); // 0x51d650
                }
                self.close_message(h);
                // 0x4afbd0
                if item == LEFT {
                    self.choose(h);
                }
            }
            _ => {}
        }
    }
}

/// Which table COMPETITION DETAILS shows (0x591bd8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Rounds,
    Leaderboard,
}

/// Module 6 (0x4adec0 .. 0x4aef60).
#[derive(Default)]
pub struct Details {
    page: Page,
}

/// The lists of the table (0x591bbc) without `_LIST_BOX`, and its headers without `_HEADER_TEXT`.
const PLACES: &str = "COMPETITION_TABLE_COLUMN_TYPE_PLACE";
const POINTS: &str = "COMPETITION_TABLE_COLUMN_TYPE_POINTS";
const NAMES: &str = "COMPETITION_TABLE_COLUMN_TYPE_ROUND_NAME";
const NUMBERS: &str = "COMPETITION_TABLE_COLUMN_TYPE_ROUND_NUMBER";

/// The parts that slide when the page is turned.
const TABLE_PARTS: [&str; 3] = [
    "TABLE_HEADER_TEXT_AREA",
    "TABLE_LIST_BOX_AREA",
    "TABLE_FOOTER_TEXT_AREA",
];
const LAUREL: [&str; 2] = ["TABLE_BODY_GRAPHIC", "TABLE_BODY_GRAPHIC_CENTRE"];

impl Details {
    fn list(h: &Handle, column: &str) -> Object {
        h.tree.get(&format!("{column}_LIST_BOX"))
    }

    /// 0x4ae140.
    fn clear(h: &mut Handle) {
        for column in [PLACES, POINTS, NAMES, NUMBERS] {
            let list = Self::list(h, column);
            h.tree.list_clear(list);
        }
    }

    fn row(h: &mut Handle, column: &str, text: &str, colour: Argb) {
        let list = Self::list(h, column);
        h.tree.list_add(list, text, 0, 2, colour);
    }

    /// 0x4ae720, 0x4ae8a0: headers; no text hides the column's.
    fn headers(h: &mut Handle, texts: [Option<i32>; 3]) {
        for (column, text) in [NAMES, PLACES, POINTS].into_iter().zip(texts) {
            let o = h.tree.get(&format!("{column}_HEADER_TEXT"));
            if let Some(text) = text {
                h.tree.set_text_id(o, text);
            }
            h.tree.set_drawable(o, text.is_some());
        }
    }

    /// 0x4ae4c0.
    fn rounds(h: &mut Handle, cup: usize) {
        let career = &*h.cx.career;
        let content = &career.content;
        let raced = career.cup().map_or(0, |c| c.rounds_raced);
        let rows: Vec<_> = content.cups[cup]
            .rounds
            .iter()
            .enumerate()
            .map(|(i, round)| {
                let place = match career.cup() {
                    Some(c) if (i as i32) < raced => c.places[0][i],
                    _ => 0,
                };
                (h.tree.texts.get(content.tracks[round.track].text).to_owned(), place)
            })
            .collect();
        for (i, (track, place)) in rows.into_iter().enumerate() {
            Self::row(h, NUMBERS, &format!("{}:", i + 1), TABLE);
            Self::row(h, NAMES, &track, TABLE);
            let written = ordinal(&h.tree.texts, place);
            Self::row(h, PLACES, &written, TABLE);
            Self::row(h, POINTS, &points_for(place).to_string(), TABLE);
        }
        Self::headers(h, [Some(0x2dd), Some(0x30a), Some(0x2df)]);
    }

    /// 0x4ae620.
    fn leaderboard(h: &mut Handle) {
        let career = &*h.cx.career;
        let Some(now) = career.cup() else { return };
        let rows = now.standings().map(|(entrant, points)| {
            let car = now.entrant_car(&career.content, entrant);
            let name = car.map_or(0, |car| career.content.cars[car].short_text);
            (entrant, h.tree.texts.get(name).to_owned(), points)
        });
        for (i, (entrant, name, points)) in rows.into_iter().enumerate() {
            let colour = if entrant == 0 { OWN_ROW } else { TABLE };
            Self::row(h, NUMBERS, &format!("{}:", i + 1), colour);
            Self::row(h, NAMES, &name, colour);
            Self::row(h, POINTS, &points.to_string(), colour);
        }
        Self::headers(h, [Some(text::DRIVER), None, Some(0x2df)]);
    }

    /// 0x4ae330.
    fn fill(&self, h: &mut Handle) {
        Self::clear(h);
        let number = h.cx.flow.current.cup;
        let index = number as usize - 1;
        let cup = h.cx.career.content.cups[index].clone();
        let set = |h: &mut Handle, id: &str, text: String| {
            let o = h.tree.get(id);
            h.tree.set_text(o, text);
        };
        let title = h.word(cup.text);
        set(h, "ACCEPT", title);
        let picture = h.texture(&cup_picture(&cup.icon));
        let centre = h.tree.get("TABLE_BODY_GRAPHIC_CENTRE");
        h.tree.set_texture(centre, Some(picture));
        // 0x4ae920
        let rewards = h.cx.career.cup_rewards_text(number);
        set(h, "COMPETITION_DETAIL_TYPE_AVAILABLE_TO_WIN_TEXT", rewards);
        let class = h.cx.career.content.cars[cup.car].class;
        let class = h.word(h.class_text(class));
        set(h, "COMPETITION_DETAIL_TYPE_VEHICLE_TEXT", class);
        match self.page {
            Page::Rounds => Self::rounds(h, index),
            Page::Leaderboard => Self::leaderboard(h),
        }
        // 0x4ae7c0
        let points = h.cx.career.cup().map_or(0, |c| c.points(0));
        let total = h.tree.get("TABLE_FOOTER_TOTAL_POINTS_TEXT");
        h.tree.set_drawable(total, true);
        let line = format!("{}: {points}", h.tree.texts.get(0x2e3));
        h.tree.set_text(total, line);
        let level = h.word(level_text(cup.level));
        set(h, "TABLE_DIFFICULTY", level);
    }

    /// 0x4aeef0: the table slides out to the right, or in again.
    fn slide(h: &mut Handle, way: Animation) {
        for id in TABLE_PARTS {
            let o = h.tree.get(id);
            h.tree.set_animation(o, way);
            h.tree.restart_object(o);
        }
    }

    /// 0x4adf80.
    fn hide_parts(h: &mut Handle) {
        h.show_ids(&TABLE_PARTS, false);
        h.show_ids(&LAUREL, false);
    }

    /// 0x4ae160.
    fn show(&mut self, h: &mut Handle) {
        for (id, text) in [("VEHICLE_CLASS_TXT", text::VEHICLE_CLASS), ("REWARDS_TITLE_TXT", 0x2e4)] {
            let line = format!("{}:", h.tree.texts.get(text));
            let o = h.tree.get(id);
            h.tree.set_text(o, line);
        }
        let raced = h.cx.career.cup().is_some_and(|c| c.rounds_raced != 0);
        h.show_ids(&["VIEW_LEADER_BOARD_TEXT", "VIEW_LEADER_BOARD_ICON"], raced);
        self.page = Page::Rounds;
        let label = h.tree.get("VIEW_LEADER_BOARD_TEXT");
        h.tree.set_text_id(label, 0x2e0);
        h.show_standard(0x2dc, true, true);
        let accept = h.tree.get("ACCEPT");
        h.hook_button(accept);
        self.set_focus(accept, h);
        Self::hide_parts(h);
        let table = h.tree.get("TABLE_BACKGROUND");
        h.on_arrival(table, true);
        self.fill(h);
    }

    /// 0x4aee60: the C key. It is only bound when a round was raced.
    fn turn(&mut self, h: &mut Handle) {
        if h.cx.career.cup().is_none_or(|c| c.rounds_raced == 0) {
            return;
        }
        let label = h.tree.get("VIEW_LEADER_BOARD_TEXT");
        let text = match self.page {
            Page::Rounds => 0x499,
            Page::Leaderboard => 0x2e0,
        };
        self.page = match self.page {
            Page::Rounds => Page::Leaderboard,
            Page::Leaderboard => Page::Rounds,
        };
        h.tree.set_text_id(label, text);
        Self::slide(h, Animation::Backward);
        let header = h.tree.get("TABLE_HEADER_TEXT_AREA");
        h.on_arrival(header, true);
    }
}

impl Screen for Details {
    fn file(&self) -> &'static str {
        "UI/CMPDS.UI"
    }

    /// 0x4adec0.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        for column in [PLACES, POINTS, NAMES, NUMBERS] {
            let list = Self::list(h, column);
            h.tree[list].row_gap = 1.7;
        }
        let icon = h.tree.get("VIEW_LEADER_BOARD_ICON");
        let key = h.tree.assets.icons.key_c;
        h.tree.set_texture(icon, Some(key));
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Hide => Self::clear(h),
            // 0x4ae310: the bar's end moves, and the page is filled; so it is after a key that leads nowhere
            Event::Focus(o) | Event::Direction(o, _) => {
                let bar = h.tree.get("MENUBAR");
                for axis in 0..2 {
                    let to = h.tree.position_end(o, axis);
                    h.tree.move_end(bar, axis, to);
                }
                self.fill(h);
            }
            // 0x4ae320
            Event::Activate(_) => {
                Self::hide_parts(h);
                h.accept_transition();
            }
            Event::Cheat(true) => self.turn(h),
            Event::AnimationEnd(o, _) => {
                h.on_arrival(o, false);
                if o == h.tree.get("TABLE_BACKGROUND") {
                    // 0x4aeca0
                    for id in TABLE_PARTS {
                        let part = h.tree.get(id);
                        h.tree.set_drawable(part, true);
                        h.tree.restart(part);
                    }
                    h.show_ids(&LAUREL, true);
                } else {
                    // 0x4aef60
                    Self::slide(h, Animation::Forward);
                    self.fill(h);
                }
            }
            _ => {}
        }
    }
}
