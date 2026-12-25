//! NTGLI.UI, module 0x28 (0x4ce540 .. 0x4cf1bf): the sessions that LAN SEARCH has found.

use super::text;
use crate::engine::{Animation, Callback, Channel, Event, Handle, Object, Screen, rgba};
use crate::{Module, NetAction};
use fr3_base::r;

const ROWS: usize = 10;
/// Codes of the directions.
const DOWN: u8 = 1;
const UP: u8 = 4;
/// Length of the blink of the ring, s.
const RING: f32 = f32::from_bits(0x3e88_8894);

/// Module 0x28.
#[derive(Debug, Default)]
pub struct MatchList {
    rows: Vec<Object>,
    /// 0x8db5c8: lines between the parts, pixels.
    edges: Vec<f32>,
    /// 0x8db604.
    row: usize,
}

impl MatchList {
    /// 0x4ce800: the four lines of details below each other, on one ground.
    fn place_details(&mut self, h: &mut Handle) {
        let status = h.tree.get("STATUS_INFO");
        let top = h.tree.start_fraction(status, 1);
        h.tree.set_clear(status, true);
        let (mut y, edge) = h.net_edge(top, status);
        self.edges.push(edge);
        let [track, laps, class, collisions] =
            ["TRACK_INFO", "LAPS_INFO", "VEHICLE_CLASS_INFO", "COLLISIONS_INFO"].map(|id| h.tree.get(id));
        for o in [track, laps] {
            h.tree.set_y(o, y);
            h.tree.set_clear(o, true);
        }
        let edge;
        (y, edge) = h.net_edge(y, laps);
        self.edges.push(edge);
        for o in [class, collisions] {
            h.tree.set_y(o, y);
            h.tree.set_clear(o, true);
        }
        let ground = h.tree.get("INFO_BAR_BG");
        self.ground(h, ground, top, collisions);
    }

    /// Stretches a ground from `top` to the lower edge of `last`.
    fn ground(&self, h: &mut Handle, ground: Object, top: f32, last: Object) {
        let start = h.tree.start_fraction(last, 1);
        let height = (r(h.tree.size_fraction(last, 1)) + start - top).s();
        h.tree.set_clear(ground, false);
        h.tree.set_y(ground, top);
        h.tree.set_height(ground, height);
    }

    /// 0x4ce9c0: ten rows below each other.
    fn place_rows(&mut self, h: &mut Handle) {
        let mut y = 0.0;
        for i in 0..ROWS {
            let o = h.tree.get(&format!("MATCH_INFO_{}", i + 1));
            self.rows.push(o);
            if i == 0 {
                y = h.tree.end_fraction(o, 1);
            }
            let (next, edge) = h.net_edge(y, o);
            h.tree.set_y(o, y);
            if i + 1 < ROWS {
                self.edges.push(edge);
            }
            h.tree.set_colour(o, rgba(255, 0, 0, 255));
            y = next;
        }
        let ground = h.tree.get("MATCH_INFO_BG");
        let top = h.tree.start_fraction(self.rows[0], 1);
        self.ground(h, ground, top, self.rows[ROWS - 1]);
    }

    fn ring(h: &mut Handle) -> Object {
        let ring = h.tree.get("BAR_PULSE");
        let c = h.tree.clock_mut(ring, Channel::Colour);
        (c.animation, c.length, c.end) = (Animation::from_number(2), RING, Callback::RingBlink);
        ring
    }

    fn part(h: &Handle, row: Object, id: &str) -> Object {
        h.tree.find_from(row, id).expect("part of a row")
    }

    /// 0x4cec10.
    fn write(&self, h: &mut Handle) {
        let flow = h.cx.flow;
        let found = flow.online.search.as_ref().map(|s| &s.found[..]);
        for (i, &row) in self.rows.iter().enumerate() {
            h.tree[row].item = 0;
            // without a search the old texts stay
            let Some(found) = found else { continue };
            let (mut name, mut places) = (String::new(), String::new());
            if let Some(f) = found.get(i) {
                h.tree[row].item = i as i32 + 1;
                name.clone_from(&f.name);
                let [free, taken, free_private, taken_private] = f.places;
                let taken = taken + taken_private;
                places = format!("{taken} / {}", free + free_private + taken);
            }
            for (id, text) in [("HOST_NAME", name), ("PLAYER_NUMBERS", places)] {
                let o = Self::part(h, row, id);
                h.tree.set_text(o, text);
            }
        }
    }

    /// 0x4cee30.
    fn light(h: &mut Handle, row: Object, on: bool) {
        let (ground, ink) = if on {
            (rgba(255, 249, 135, 77), rgba(0, 0, 0, 255))
        } else {
            (rgba(0, 0, 0, 0), rgba(206, 206, 206, 255))
        };
        h.tree.set_colour(row, ground);
        for id in ["HOST_NAME", "PLAYER_NUMBERS"] {
            let o = Self::part(h, row, id);
            h.tree.set_font_colour(o, ink);
        }
    }

    /// 0x4ceee0: the details of the row's session.
    fn write_details(&self, h: &mut Handle) {
        let flow = h.cx.flow;
        let found = flow.online.search.as_ref().and_then(|s| s.found.get(self.row));
        let Some(f) = found.filter(|_| h.tree[self.rows[self.row]].item != 0) else {
            return;
        };
        let s = f.settings;
        let word = |id| h.net_word(id);
        let line = |id, value: String| format!("{}: {value}", h.net_word(id));
        let lines = [
            ("STATUS_INFO", line(0x3eb, word(if f.running { 0x3f2 } else { 0x3f1 }))),
            ("TRACK_INFO", line(text::TRACK, word(h.net_track(s.track)))),
            ("LAPS_INFO", line(text::LAPS, s.laps.to_string())),
            ("VEHICLE_CLASS_INFO", line(text::CLASS, word(h.class_text(s.class)))),
            (
                "COLLISIONS_INFO",
                line(text::COLLISIONS, word(if s.collisions { text::ON } else { text::OFF })),
            ),
        ];
        for (id, text) in lines {
            let o = h.tree.get(id);
            h.tree.set_text(o, text);
        }
    }

    /// 0x4cf170: the ring goes to the row.
    fn move_ring(&self, h: &mut Handle) {
        let ring = h.tree.get("BAR_PULSE");
        let y = h.tree.start_fraction(self.rows[self.row], 1);
        h.tree.set_y(ring, (r(y) + ABOVE).s());
    }

    /// 0x4ced40.
    fn step(&mut self, h: &mut Handle, code: u8) {
        let before = self.row;
        if code == UP {
            self.row = self.row.checked_sub(1).unwrap_or(ROWS - 1);
        }
        if code == DOWN {
            self.row = (self.row + 1) % ROWS;
        }
        if h.tree[self.rows[self.row]].item == 0 {
            self.row = before;
        }
        self.write_details(h);
        let row = self.rows[self.row];
        Self::light(h, row, true);
        let [_, _, up, down] = h.tree[row].links;
        for o in [up, down].into_iter().flatten() {
            Self::light(h, o, false);
        }
        self.move_ring(h);
    }
}

/// The ring begins a little above its row (0x55b748).
const ABOVE: f32 = f32::from_bits(0xbc08_8723);

impl Screen for MatchList {
    fn file(&self) -> &'static str {
        "UI/NTGLI.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        self.place_details(h);
        self.place_rows(h);
        // 0x4ceb50
        let ring = Self::ring(h);
        let icon = Self::part(h, ring, "SELECT_ICON");
        h.tree.set_texture(icon, Some(h.tree.assets.icons.enter));
        h.net_button("STATUS_INFO");
        let plug = h.tree.get("PLUG_ICON");
        h.tree.set_clear(plug, true);
        h.tree.set_drawable(plug, false);
        let lines = h.tree.get("LINE_PLOTER");
        h.tree[lines].on_draw = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4ce670
            Event::Show => {
                h.show_plain(false);
                let title = h.tree.get("TITLE");
                h.tree.set_text_id(title, 0x375);
                Self::ring(h);
                self.write(h);
                for &row in &self.rows {
                    Self::light(h, row, false);
                }
                self.row = 0;
                Self::light(h, self.rows[0], true);
                self.write_details(h);
                self.move_ring(h);
                let o = h.tree.get("STATUS_INFO");
                self.set_focus(o, h);
                h.ctl.handles_back = true;
            }
            Event::Direction(_, code) => self.step(h, code),
            // 0x4ce730
            Event::Activate(_) => {
                if h.tree[self.rows[self.row]].item != 0 {
                    h.network(NetAction::Join(self.row));
                }
                h.done();
            }
            // 0x4ce760
            Event::Back => {
                h.ctl.handles_back = false;
                h.force(Module::NetMenu);
            }
            Event::Draw(_) => h.net_lines(&self.edges, rgba(0, 0, 0, 255)),
            _ => {}
        }
    }
}
