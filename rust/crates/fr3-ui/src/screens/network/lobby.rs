//! NTLOB.UI, module 0x20 (0x4ba730 .. 0x4bb3cb).

use super::text;
use crate::engine::message::RIGHT;
use crate::engine::{Buttons, Callback, Event, Handle, Object, Screen, rgba};
use crate::{Module, NetAction, NetDriver, NetSession};

/// Rows for drivers.
const ROWS: usize = 6;
/// Values: SELECT CAR, SETTINGS, START MATCH.
const VALUES: [(&str, i32); 3] = [
    ("SELECT_CAR_BUTTON", 0x26),
    ("SETTINGS_BUTTON", 0x25),
    ("START_MATCH_BUTTON", 0x2a),
];
/// Where START MATCH is for the host and, in the place of SETTINGS, for the others.
const LOWER: f32 = f32::from_bits(0x3f4c_cc9a);
const UPPER: f32 = f32::from_bits(0x3f3f_ffde);

/// Module 0x20.
#[derive(Debug, Default)]
pub struct Lobby {
    rows: Vec<Object>,
    /// 0x8da690: lower edges of the information and of all rows but the last, pixels.
    edges: Vec<f32>,
    buttons: Vec<Object>,
    /// 0x591df4: the page follows the session.
    follows: bool,
    /// Places of the session: their numbers stay when it is gone.
    places: usize,
}

impl Lobby {
    fn part(&self, h: &Handle, row: usize, id: &str) -> Object {
        h.tree.find_from(self.rows[row], id).expect("part of a row")
    }

    /// 0x4ba870.
    fn show(&mut self, h: &mut Handle) {
        let Some(session) = &h.cx.flow.online.session else {
            h.force(Module::NetMenu);
            self.follow(h, false);
            return;
        };
        let host = session.host;
        let [_, settings, start] = self.buttons[..] else { return };
        h.tree.set_drawable(settings, host);
        if host {
            h.tree.set_y(settings, UPPER);
        }
        h.tree.set_y(start, if host { LOWER } else { UPPER });
        self.set_focus(start, h);
        h.show_standard(0x387, true, true);
        self.set_focus(start, h);
        self.follow(h, true);
    }

    /// While the page follows the session it asks before it is left.
    fn follow(&mut self, h: &mut Handle, on: bool) {
        self.follows = on;
        h.ctl.handles_back = on;
    }

    /// 0x4badc0.
    fn write(&mut self, h: &mut Handle) {
        for id in ["INFO_BAR", "HOST_COMBO_INFO"] {
            let o = h.tree.get(id);
            h.tree.set_text(o, "");
        }
        let flow = h.cx.flow;
        match &flow.online.session {
            Some(session) => Self::write_settings(h, session),
            None => {
                h.force(Module::NetMenu);
                self.follow(h, false);
            }
        }
        for row in 0..ROWS {
            self.clear_row(h, row);
        }
        if let Some(session) = &flow.online.session {
            self.places = session.places.iter().sum::<i32>().clamp(0, ROWS as i32) as usize;
        }
        for row in 0..self.places {
            let o = self.part(h, row, "NUMBER");
            h.tree.set_drawable(o, true);
        }
        let Some(session) = &flow.online.session else { return };
        for (row, driver) in session.drivers.iter().take(ROWS).enumerate() {
            self.write_row(h, row, driver);
        }
    }

    /// 0x4baea0.
    fn write_settings(h: &mut Handle, session: &NetSession) {
        let s = session.settings;
        let word = |id| h.net_word(id);
        let lines = [
            ("INFO_BAR", h.net_line(text::TRACK, &word(h.net_track(s.track)))),
            ("INFO_BAR2", h.net_line(text::LAPS, &s.laps.to_string())),
            ("HOST_COMBO_INFO", h.net_line(text::CLASS, &word(h.class_text(s.class)))),
            (
                "HOST_COMBO_INFO2",
                h.net_line(text::COLLISIONS, &word(if s.collisions { text::ON } else { text::OFF })),
            ),
        ];
        for (id, line) in lines {
            let o = h.tree.get(id);
            h.tree.set_text(o, line);
        }
    }

    /// 0x4bb080.
    fn clear_row(&self, h: &mut Handle, row: usize) {
        let [number, icon] = ["NUMBER", "CAR_ICON"].map(|id| self.part(h, row, id));
        h.tree.set_drawable(number, false);
        for id in ["NAME", "CAR_TEXT", "STATUS"] {
            let o = self.part(h, row, id);
            h.tree.set_text(o, "");
        }
        h.tree.set_texture(icon, None);
        h.tree.set_drawable(icon, false);
    }

    /// 0x4bb1a0.
    fn write_row(&self, h: &mut Handle, row: usize, driver: &NetDriver) {
        let part = |h: &Handle, id| self.part(h, row, id);
        let o = part(h, "NUMBER");
        h.tree.set_drawable(o, true);
        let o = part(h, "NAME");
        h.tree.set_text(o, driver.name.as_str());
        let icon = part(h, "CAR_ICON");
        // 0x4bb2e0
        let picture = driver.car.and_then(|(car, livery)| {
            let car = h.cx.career.content.cars.get(car)?;
            let livery = car.liveries.iter().rfind(|l| l.letter == livery)?;
            Some(h.texture(&format!("GRAPHICS\\GAME\\MATRIX\\{}.PSD", livery.picture)))
        });
        h.tree.set_texture(icon, picture);
        h.tree.set_drawable(icon, picture.is_some());
        if picture.is_some() {
            let o = part(h, "CAR_TEXT");
            h.tree.set_text(o, "");
            h.tree.set_drawable(o, false);
        }
        // 0x4bb360
        let status = h.net_word(match driver.status {
            1 => 0x38b,
            2 => 0x3f2,
            3 => 0x38a,
            4 => 0x389,
            _ => 0x3f1,
        });
        let o = part(h, "STATUS");
        h.tree.set_text(o, status);
    }
}

impl Screen for Lobby {
    fn file(&self) -> &'static str {
        "UI/NTLOB.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        h.net_hooks();
        // 0x4bac20
        let info = h.tree.get("INFO_BAR");
        let (y, edge) = h.net_edge(h.tree.end_fraction(info, 1), info);
        self.edges.push(edge);
        for id in ["HOST_COMBO_INFO", "HOST_COMBO_INFO2"] {
            let o = h.tree.get(id);
            h.tree.set_y(o, y);
        }
        // 0x4bacb0
        let mut y = h.tree.end_fraction(h.tree.get("PLAYER_INFO_BAR_1"), 1);
        for i in 0..ROWS {
            let o = h.tree.get(&format!("PLAYER_INFO_BAR_{}", i + 1));
            h.tree.set_y(o, y);
            let edge;
            (y, edge) = h.net_edge(y, o);
            if i + 1 < ROWS {
                self.edges.push(edge);
            }
            self.rows.push(o);
            let number = self.part(h, i, "NUMBER");
            h.tree.set_text(number, (i + 1).to_string());
        }
        for i in 0..ROWS {
            let o = self.part(h, i, "COMMUNICATOR_ICON");
            h.tree.set_drawable(o, false);
        }
        self.buttons = VALUES.iter().map(|(id, _)| h.net_button(id)).collect();
        let lines = h.tree.get("LINE_PLOTER");
        h.tree[lines].on_draw = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Hide => {
                if h.message_open() {
                    self.close_message(h);
                }
            }
            Event::Frame if self.follows => self.write(h),
            // 0x4baa50
            Event::Focus(o) | Event::Direction(o, _) => h.value_row(o, false, false, false),
            // 0x4ba9d0
            Event::Activate(o) => {
                if let Some(i) = self.buttons.iter().position(|&b| b == o) {
                    h.put_number(VALUES[i].1, 1);
                    h.done();
                }
            }
            // 0x4baa70
            Event::Back => {
                let host = h.cx.flow.online.session.as_ref().is_some_and(|s| s.host);
                let question = h.net_word(if host { 0x40a } else { 0x56c });
                h.open_message(&question, Buttons::Two, true);
                self.follow(h, false);
            }
            // 0x4baab0
            Event::Message(button) => {
                let host = h.cx.flow.online.session.as_ref().is_some_and(|s| s.host);
                self.close_message(h);
                if button == RIGHT {
                    self.follow(h, true);
                    return;
                }
                h.network(NetAction::Leave);
                self.follow(h, false);
                let helper = h.tree.get("DESTROY_SESSION_HELPER_OBJECT");
                h.tree[helper].on_draw = Callback::Screen;
                let message = h.net_word(if host { 0x58a } else { 0x58b });
                h.open_waiting_message(&message);
            }
            Event::Draw(o) if h.tree[o].id.as_deref() == Some("LINE_PLOTER") => {
                h.net_lines(&self.edges, rgba(0, 0, 0, 50));
            }
            // 0x4bab50
            Event::Draw(o) if h.cx.flow.online.session.is_none() => {
                self.close_message(h);
                h.force(Module::GameFlow);
                h.tree[o].on_draw = Callback::None;
            }
            _ => {}
        }
    }
}
