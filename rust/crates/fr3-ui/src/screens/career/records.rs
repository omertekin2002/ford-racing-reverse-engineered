//! DRIVER RECORDS (`DHSC.UI`, module 0x4a, 0x4cf1d0 .. 0x4cfeb0): the best skills of the driver and the lap records by track and class.

use super::text;
use crate::engine::tree::{Callback, Object, State, rgba};
use crate::engine::{Event, Handle, Screen};
use fr3_base::{Real, r};

/// The screen.
#[derive(Default)]
pub struct Records {
    /// Track in the order of the database, and class 1..=7. Both begin anew with each visit.
    track: usize,
    class: i32,
    /// Lower edges of the rows of both tables in pixels (0x8db620, 0x8db658).
    skill_edges: Vec<f32>,
    lap_edges: Vec<f32>,
}

const SKILLS: [&str; 3] = ["BIG_AIR_INFO", "DRIFT_INFO", "WHEEL_SPIN_INFO"];
const COLUMNS: [&str; 4] = ["NUMBER", "DRIVER_NAME", "VEHICLE_NAME", "RECORD_VALUE"];
const PLACES: usize = 5;
const CLASSES: i32 = 7;
/// `TRACK_TERRAIN_TYPE` of a track where only one class races.
const OFFROAD: i32 = 1;
const OFFROAD_CLASS: i32 = 3;

impl Records {
    fn place(h: &Handle, i: usize) -> Object {
        h.tree.get(&format!("HSCORE_POS_{}", i + 1))
    }

    fn part(h: &Handle, of: Object, id: &str) -> Object {
        h.tree.find_from(of, id).expect("a column")
    }

    /// 0x4cf450: the rows stand one below the other, and the box behind them has their height.
    fn stack(h: &mut Handle, rows: &[Object], behind: &str) -> Vec<f32> {
        let edges = h.stack(rows);
        let (first, last) = (rows[0], rows[rows.len() - 1]);
        let x = h.tree.end_fraction(first, 0);
        let y = h.tree.end_fraction(first, 1);
        let end = h.tree.end_fraction(last, 1);
        let height = (r(h.tree.size_fraction(last, 1)) + end - y).s();
        let width = h.tree.size_fraction(first, 0);
        let o = h.tree.get(behind);
        h.tree.set_x(o, x);
        h.tree.set_y(o, y);
        h.tree.set_width(o, width);
        h.tree.set_height(o, height);
        edges
    }

    /// 0x4cf960: a track off the road brings its class with it. Another one can be chosen all the same; its table is empty.
    fn write_track(&mut self, h: &mut Handle) {
        let track = &h.cx.career.content.tracks[self.track];
        let (name, terrain) = (track.text, track.terrain);
        let value = h.tree.get("TRACK_TYPE_VALUE");
        h.tree.set_text_id(value, name);
        if terrain == OFFROAD {
            self.class = OFFROAD_CLASS;
            self.write_class(h);
        }
        let row = h.tree.get("CAR_TYPE_BUTTON");
        h.tree.set_disabled(row, false);
        h.standard_text_colours(row);
        let value = h.tree.get("CAR_TYPE_VALUE");
        h.copy_look(value, row);
    }

    fn write_class(&self, h: &mut Handle) {
        let text = h.class_text(self.class);
        let value = h.tree.get("CAR_TYPE_VALUE");
        h.tree.set_text_id(value, text);
    }

    /// 0x4cfa60: the five records.
    fn write_laps(&self, h: &mut Handle) {
        for i in 0..PLACES {
            for id in COLUMNS {
                let o = Self::part(h, Self::place(h, i), id);
                h.tree.set_text(o, "");
            }
        }
        let rows = h.records(self.track, self.class as usize);
        for (i, row) in rows.into_iter().enumerate().take_while(|(_, row)| row.used != 0) {
            let texts = [(i + 1).to_string(), row.driver, row.car, row.time];
            for (id, text) in COLUMNS.into_iter().zip(texts) {
                let o = Self::part(h, Self::place(h, i), id);
                h.tree.set_text(o, text);
            }
        }
    }

    /// 0x4cf6e0.
    fn write_skills(h: &mut Handle) {
        let Some(p) = h.cx.career.profile() else { return };
        // 0x4a1e80: 1 km/h, 2 mph
        let distance = |metres: f32| {
            let (length, unit) = if p.units == 1 {
                (r(metres).get(), 0x307)
            } else {
                ((r(metres) * 3.2808f32).get(), 0x302)
            };
            format!("{} {}", decimal(length, 0), h.tree.texts.get(unit))
        };
        let spin = decimal(r(p.best_wheelspin).get(), 1);
        let spin = format!("{spin} {}", h.tree.texts.get(0x30f));
        let values = [distance(p.best_air), distance(p.best_drift), spin];
        let bar = h.tree.get("INFO_BAR_TYPE_1");
        for (id, text) in [("RECORD_NAME", 0x1dd), ("RECORD_VALUE", 0x2a9)] {
            let text = h.word(text);
            let o = Self::part(h, bar, id);
            h.tree.set_text(o, text);
        }
        for ((id, name), value) in SKILLS.into_iter().zip([0x2fa, 0x2fb, 0x2f9]).zip(values) {
            let row = h.tree.get(id);
            let name = h.word(name);
            let o = Self::part(h, row, "RECORD_NAME");
            h.tree.set_text(o, name);
            let o = Self::part(h, row, "RECORD_VALUE");
            h.tree.set_text(o, value);
        }
    }

    /// 0x4cfc50, 0x4cfcb0: headers and rows of the lap records.
    fn show_laps(h: &mut Handle, on: bool) {
        let header = h.tree.get("INFO_BAR_TYPE_2");
        for id in &COLUMNS[1..] {
            let o = Self::part(h, header, id);
            h.tree.set_drawable(o, on);
        }
        for i in 0..PLACES {
            for id in COLUMNS {
                let o = Self::part(h, Self::place(h, i), id);
                h.tree.set_drawable(o, on);
            }
        }
    }

    /// 0x4cf2c0.
    fn show(&mut self, h: &mut Handle) {
        (self.track, self.class) = (0, 1);
        self.write_class(h);
        self.write_track(h);
        self.write_laps(h);
        let track = h.tree.get("TRACK_TYPE_BUTTON");
        self.set_focus(track, h);
        h.show_standard(0x12e, true, true);
        self.set_focus(track, h);
        Self::write_skills(h);
        let header = h.tree.get("INFO_BAR_TYPE_2");
        h.on_arrival(header, true);
        Self::show_laps(h, false);
        for (id, text) in COLUMNS[1..].iter().zip([text::DRIVER, text::VEHICLE, text::LAP_TIME]) {
            let text = h.word(text);
            let o = Self::part(h, header, id);
            h.tree.set_text(o, text);
        }
    }

    /// 0x4cf390, 0x4cf860, 0x4cf8e0.
    fn row(&mut self, h: &mut Handle, row: Object, code: Option<u8>) {
        for (value, row) in [
            ("CAR_TYPE_VALUE", "CAR_TYPE_BUTTON"),
            ("TRACK_TYPE_VALUE", "TRACK_TYPE_BUTTON"),
        ] {
            let (value, row) = (h.tree.get(value), h.tree.get(row));
            h.copy_look(value, row);
        }
        let of_class = h.tree.get("CAR_TYPE_BUTTON") == row;
        if let Some(code @ (2 | 3)) = code {
            if of_class {
                let next = self.class + if code == 3 { 1 } else { -1 };
                self.class = (next - 1).rem_euclid(CLASSES) + 1;
                self.write_class(h);
            } else {
                let tracks = h.cx.career.content.tracks.len();
                self.track = (self.track + if code == 3 { 1 } else { tracks - 1 }) % tracks;
                self.write_track(h);
            }
            self.write_laps(h);
        }
        let value = h.tree.get(if of_class { "CAR_TYPE_VALUE" } else { "TRACK_TYPE_VALUE" });
        h.value_row(value, true, true, true);
    }

    /// 0x4cfda0: lines between the rows. Their ends come from the present width, their heights from the file.
    fn lines(&self, h: &mut Handle) {
        let half = (Real::int(h.tree.screen[1]) * 0.001_041f32).s();
        let first_skill = h.tree.get(SKILLS[0]);
        let first_place = Self::place(h, 0);
        for (row, edges) in [(first_skill, &self.skill_edges), (first_place, &self.lap_edges)] {
            let width = h.tree.size(row)[0];
            let end = h.tree.end_fraction(row, 0);
            let right = (Real::int(h.tree.screen[0]) * end + width).s();
            let left = h.tree.position(row)[0];
            for &y in &edges[..edges.len() - 1] {
                h.line([left, y], [right, y], half, rgba(0, 0, 0, 50));
            }
        }
    }
}

/// `%0.<places>f` of the original's C library: halves go up, where Rust takes the even digit.
pub(super) fn decimal(value: f64, places: usize) -> String {
    let exact = format!("{value:.200}");
    let rest = exact.split('.').nth(1).map_or("", |digits| &digits[places..]);
    let half = rest.starts_with('5') && rest[1..].bytes().all(|b| b == b'0');
    let value = if half { value.next_up() } else { value };
    format!("{value:.places$}")
}

impl Screen for Records {
    fn file(&self) -> &'static str {
        "UI/DHSC.UI"
    }

    /// 0x4cf1d0.
    fn load(&mut self, h: &mut Handle) {
        let skills = SKILLS.map(|id| h.tree.get(id));
        self.skill_edges = Self::stack(h, &skills, "SKILL_BAR_BACKGROUND");
        let places: Vec<_> = (0..PLACES).map(|i| Self::place(h, i)).collect();
        self.lap_edges = Self::stack(h, &places, "HSC_TABLE_BACKGROUND");
        let lines = h.tree.get("LINE_PLOTER");
        h.tree[lines].on_draw = Callback::Screen;
        for id in ["CAR_TYPE_BUTTON", "TRACK_TYPE_BUTTON"] {
            let o = h.tree.get(id);
            h.hook_button(o);
        }
        let header = h.tree.get("INFO_BAR_TYPE_2");
        let number = Self::part(h, header, COLUMNS[0]);
        h.tree.set_drawable(number, false);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Focus(o) => self.row(h, o, None),
            Event::Direction(o, code) => self.row(h, o, Some(code)),
            // 0x4cf440
            Event::Activate(o) => h.tree.set_state(o, State::Normal),
            // 0x4cfd30
            Event::AnimationEnd(o, _) => {
                h.on_arrival(o, false);
                Self::show_laps(h, true);
            }
            Event::Draw(_) => self.lines(h),
            _ => {}
        }
    }
}
