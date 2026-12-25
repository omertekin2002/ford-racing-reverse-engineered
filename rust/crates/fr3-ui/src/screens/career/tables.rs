//! The tables between the rounds of a cup (`CMPR.UI`) and TRACK RECORDS after a race (`HIGH.UI`).

use super::{GREY, OWN_ROW, TABLE, text};
use crate::Module;
use crate::engine::tree::{Callback, Look, Object};
use crate::engine::{Event, Handle, Screen};
use fr3_base::r;

/// Modules 0x44 FINISHING POSITIONS, 0x45 COMPETITION STATUS, and two that nothing opens (0x4cb2f0 .. 0x4cba00): 0x46, and 0x24 for a network
/// game, which writes nothing (0x4cb880) and shows the empty table with six numbers.
#[derive(Default)]
pub struct Positions;

const LISTS: [&str; 3] = ["POSITION_LIST", "CAR_NAME_LIST", "POINTS_LIST"];
const HEADERS: [&str; 5] = [
    "TITLE",
    "RESULT_DESC",
    "TABLE_HEADER_POSITION_TXT",
    "TABLE_HEADER_CAR_TEXT",
    "TABLE_HEADER_POINTS_TXT",
];

impl Positions {
    /// 0x4cb5c0, 0x4cb730.
    fn rows(h: &mut Handle, round: bool) {
        for id in LISTS {
            let o = h.tree.get(id);
            h.tree.list_clear(o);
        }
        let career = &*h.cx.career;
        let Some(cup) = career.cup() else { return };
        let table = if round { cup.round_table() } else { cup.standings() };
        let rows = table.map(|(entrant, points)| {
            let car = cup.entrant_car(&career.content, entrant);
            let name = car.map_or(0, |car| career.content.cars[car].short_text);
            (entrant, h.tree.texts.get(name).to_owned(), points)
        });
        for (i, (entrant, name, points)) in rows.into_iter().enumerate() {
            let colour = if entrant == 0 { OWN_ROW } else { GREY };
            for (id, text) in LISTS.into_iter().zip([(i + 1).to_string(), name, points.to_string()]) {
                let o = h.tree.get(id);
                h.tree.list_add(o, &text, 0, 2, colour);
            }
        }
    }

    /// 0x4cb400.
    fn fill(h: &mut Handle) {
        // the round that was just raced counts from COMPETITION STATUS on
        let raced = h.cx.career.cup().map_or(0, |c| c.rounds_raced);
        let (title, round) = match h.module {
            Module::RoundResults => (0x227, Some(raced + 1)),
            Module::CompetitionStatus => (text::COMPETITION_STATUS, Some(raced)),
            Module::CompetitionResults => (0x226, None),
            _ => return,
        };
        let o = h.tree.get("TITLE");
        h.tree.set_text_id(o, title);
        Self::rows(h, h.module == Module::RoundResults);
        if let Some(n) = round {
            let line = h.labelled(text::ROUND, &n.to_string());
            let o = h.tree.get("RESULT_DESC");
            h.tree.set_text(o, line);
        }
    }

    /// 0x4cb960.
    fn show_table(h: &mut Handle, on: bool) {
        h.show_ids(&HEADERS, on);
        h.show_ids(&LISTS, on);
    }
}

impl Screen for Positions {
    fn file(&self) -> &'static str {
        "UI/CMPR.UI"
    }

    /// 0x4cb2f0, 0x4cb570.
    fn load(&mut self, h: &mut Handle) {
        h.show_plain(false);
        let list = h.tree.get(LISTS[0]);
        let font = i32::from(h.tree[list].fonts[Look::Normal as usize]);
        for place in 1..=6 {
            let colour = h.tree[list].font_colour();
            h.tree.list_add(list, &place.to_string(), 0, font, colour);
        }
        let bar = h.tree.get("MENUBAR");
        h.tree[bar].on_activate = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4cb350
            Event::Show => {
                h.show_overlay();
                Self::fill(h);
                let bar = h.tree.get("MENUBAR");
                self.set_focus(bar, h);
                Self::show_table(h, false);
                let panel = h.tree.get("SCREEN_BG_PANEL");
                h.on_arrival(panel, true);
                h.ctl.handles_back = true;
            }
            Event::Hide => {
                let root = h.tree.root();
                h.on_arrival(root, false);
                h.ctl.handles_back = false;
            }
            // 0x4cb940
            Event::AnimationEnd(o, _) => {
                h.on_arrival(o, false);
                Self::show_table(h, true);
            }
            // 0x4cb3e0: the rows stay and are squeezed with their table
            Event::Activate(_) => {
                h.show_ids(&LISTS, true);
                let _ = h.quick_exit(true);
            }
            _ => {}
        }
    }
}

/// Module 0x16 (0x4b5060 .. 0x4b5c20). The same file has buttons for track and class; they belong to a page that nothing opens.
///
/// The original asks for four lines between the rows, but its test for a line without length also throws away every level one
/// (0x4b5987 .. 0x4b5991 compares y with itself), so none is drawn.
#[derive(Default)]
pub struct TrackRecords {
    /// 0x8da504: the class of the last visit, which the hidden button of the class still names; 1 before the first.
    class: Option<i32>,
}

const PLACES: &str = "HIGH_SCORE_TABLE_COLUMN_TYPE_POSITION_LIST_BOX";
const DRIVERS: &str = "HIGH_SCORE_TABLE_COLUMN_TYPE_DRIVER_INITIALS_LIST_BOX";
const CARS: &str = "HIGH_SCORE_TABLE_COLUMN_TYPE_CAR_LIST_BOX";
const TIMES: &str = "HIGH_SCORE_TABLE_COLUMN_TYPE_LAP_TIME_LIST_BOX";
const COLUMNS: [&str; 4] = [CARS, DRIVERS, TIMES, PLACES];
/// The buttons, and each time its arrows (0x591cec).
const FACTORS: [&str; 2] = [
    "HIGH_SCORE_TABLE_DISPLAY_FACTOR_TYPE_CAR_GROUP",
    "HIGH_SCORE_TABLE_DISPLAY_FACTOR_TYPE_TRACK",
];

impl TrackRecords {
    /// 0x4b5a10.
    fn show_names(h: &mut Handle, on: bool) {
        h.show_ids(&["TRACK_NAME_TEXT", "VEHICLE_NAME_TEXT"], on);
    }

    /// 0x4b5a50.
    fn show_rows(h: &mut Handle, on: bool) {
        let headers = [
            "TABLE_HEADER_DRIVER_TEXT",
            "TABLE_HEADER_CAR_TEXT",
            "TABLE_HEADER_LAP_TIME_TEXT",
        ];
        h.show_ids(&headers, on);
        h.show_ids(&COLUMNS, on);
    }

    /// 0x4b5bb0.
    fn show_boxes(h: &mut Handle, on: bool) {
        let boxes = [
            "TRACK_RECORDS_TITLE_BACKGROUND",
            "TRACK_RECORDS_BACKGROUND",
            "TABLE_BACKGROUND",
        ];
        h.show_ids(&boxes, on);
    }

    /// Class of player 1's car (0x4b5b60).
    fn class(h: &Handle) -> i32 {
        let car = h.cx.world.and_then(|w| {
            let car = w.session.players[0]?;
            Some(w.db.cars[w.cars[car.i()].record?.i()].class)
        });
        car.unwrap_or_else(|| h.cx.career.content.cars[h.cx.flow.current.car].class)
    }

    /// 0x4b5570: names, and the five rows of the class on the track.
    fn fill(&mut self, h: &mut Handle) {
        let class = Self::class(h);
        let old_class = self.class.replace(class).unwrap_or(1);
        let track = h.cx.flow.race.track;
        let track_text = h.cx.career.content.tracks[track].text;
        let class_text = h.class_text(class);
        for (id, text) in FACTORS.into_iter().zip([h.class_text(old_class), track_text]) {
            let button = h.tree.get(&format!("{id}_BUTTON"));
            let arrows = ["LEFT", "RIGHT"].map(|side| h.tree.get(&format!("{id}_{side}_ARROW")));
            h.tree.set_text_id(button, text);
            for arrow in arrows {
                h.copy_look(arrow, button);
            }
            h.arrows_at_label(button, arrows[0], arrows[1]);
        }
        Self::clear(h);
        for (id, label, value) in [
            ("TRACK_NAME_TEXT", text::TRACK, track_text),
            ("VEHICLE_NAME_TEXT", text::VEHICLE_CLASS, class_text),
        ] {
            let line = h.labelled(label, h.tree.texts.get(value));
            let o = h.tree.get(id);
            h.tree.set_text(o, line);
        }
        for (i, row) in h.records(track, class as usize).into_iter().enumerate() {
            let colour = if row.new { OWN_ROW } else { TABLE };
            Self::add(h, PLACES, &(i + 1).to_string(), colour);
            if row.used {
                Self::add(h, DRIVERS, &row.driver, colour);
                Self::add(h, CARS, &row.car, colour);
                Self::add(h, TIMES, &row.time, colour);
            }
        }
    }

    fn add(h: &mut Handle, list: &str, text: &str, colour: u32) {
        let o = h.tree.get(list);
        h.tree.list_add(o, text, 0, 2, colour);
    }

    /// 0x4b52b0.
    fn clear(h: &mut Handle) {
        for id in COLUMNS {
            let o = h.tree.get(id);
            h.tree.list_clear(o);
        }
    }
}

/// A row of the record tables as the pages write it.
pub(super) struct RecordRow {
    pub used: bool,
    pub new: bool,
    pub driver: String,
    pub car: String,
    pub time: String,
}

impl Handle<'_, '_> {
    /// The five places of a class on a track.
    pub(super) fn records(&self, track: usize, class: usize) -> [RecordRow; 5] {
        let career = &*self.cx.career;
        let table = career.records[career.current.unwrap_or(0)].table(track, class);
        std::array::from_fn(|i| {
            let record = &table[i];
            let (driver, _) = career.record_texts(record);
            RecordRow {
                used: record.used,
                new: record.new,
                driver,
                car: self.tree.texts.get(record.car).to_owned(),
                time: lap_text(record.time),
            }
        })
    }
}

/// 0x4b56e0, 0x4f7950: `m:ss.cc` of a time in milliseconds.
fn lap_text(milliseconds: i32) -> String {
    let time = (fr3_base::Real::int(milliseconds) * 0.001f32).s();
    let n = (r(time) * 100.0f32).to_i32();
    format!("{}:{:02}.{:02}", n / 6000, n % 6000 / 100, n % 100)
}

impl Screen for TrackRecords {
    fn file(&self) -> &'static str {
        "UI/HIGH.UI"
    }

    /// 0x4b5060.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        Self::show_rows(h, false);
        Self::show_names(h, false);
        for id in COLUMNS {
            let o = h.tree.get(id);
            h.tree[o].row_gap = 4.3;
        }
        for (i, id) in FACTORS.into_iter().enumerate() {
            let o = h.tree.get(&format!("{id}_BUTTON"));
            h.tree[o].item = i as i32 + 1;
            h.hook_button(o);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        let arrives = |h: &mut Handle, id: &str, on: bool| {
            let o = h.tree.get(id);
            h.on_arrival(o, on);
        };
        match event {
            // 0x4b52d0
            Event::Show => {
                let button: Object = h.tree.get(&format!("{}_BUTTON", FACTORS[0]));
                self.set_focus(button, h);
                h.show_plain(false);
                let root = h.tree.root();
                h.tree.set_clear(root, true);
                arrives(h, "TABLE_BACKGROUND", true);
                Self::show_boxes(h, false);
                arrives(h, "SCREEN_BG_PANEL", true);
                Self::show_names(h, false);
                Self::show_rows(h, false);
                for id in FACTORS {
                    for part in ["BUTTON", "LEFT_ARROW", "RIGHT_ARROW"] {
                        h.show_ids(&[&format!("{id}_{part}")], false);
                    }
                }
                self.fill(h);
                h.ctl.handles_back = true;
            }
            Event::Hide => {
                arrives(h, "SCREEN_BG_PANEL", false);
                arrives(h, "TABLE_BACKGROUND", false);
                Self::clear(h);
                h.ctl.handles_back = false;
            }
            Event::AnimationEnd(o, _) => {
                h.on_arrival(o, false);
                if h.tree.get("SCREEN_BG_PANEL") == o {
                    // 0x4b5c10
                    Self::show_boxes(h, true);
                } else {
                    // 0x4b53e0
                    Self::show_names(h, true);
                    Self::show_rows(h, true);
                }
            }
            // 0x4b5540
            Event::Activate(_) => {
                Self::show_names(h, false);
                Self::show_rows(h, false);
                Self::show_boxes(h, false);
                let _ = h.quick_exit(true);
            }
            _ => {}
        }
    }
}
