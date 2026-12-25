//! NTCRE.UI: CREATE GAME SESSION, module 0x1e, and SETTINGS, module 0x1c (0x4b8d50 .. 0x4ba19c).

use super::text;
use crate::engine::{Event, Handle, Object, Screen};
use crate::{Module, NetAction, NetSettings};
use fr3_api::sound::UiSound;
use fr3_base::r;
use fr3_career::content::class_allowed_at;

/// The rows (0x591d84). The item of a row is its place, from 1.
const ROWS: [&str; 7] = [
    "CARTYPE",
    "TRACKTYPE",
    "COLLISION",
    "LAPS",
    "PUBLICSLOTS",
    "PRIVATESLOTS",
    "START",
];
const CLASS: usize = 0;
const TRACK: usize = 1;
const COLLISION: usize = 2;
const LAPS: usize = 3;
const PUBLIC: usize = 4;
const PRIVATE: usize = 5;
const START: usize = 6;

/// Classes that a session can have; it begins with the third.
const CLASSES: i32 = 5;
const FIRST: i32 = 3;
const MOST_LAPS: i32 = 9;
const START_Y: f32 = f32::from_bits(0x3f2f_0ab3);
/// Value: the settings were accepted, or a session was made.
const ACCEPTED: i32 = 0x2b;

/// Codes of LEFT and RIGHT.
const LEFT: u8 = 2;
const RIGHT: u8 = 3;

/// Modules 0x1c and 0x1e.
#[derive(Debug)]
pub struct Create {
    rows: Vec<Object>,
    /// The values of the rows.
    values: Vec<Object>,
    /// 0x591de0 .. 0x591db0.
    settings: NetSettings,
    /// 0x591dc4 is 2: the session is being made.
    waiting: bool,
}

impl Default for Create {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            values: Vec::new(),
            settings: NetSettings {
                collisions: true,
                ..NetSettings::default()
            },
            waiting: false,
        }
    }
}

impl Create {
    fn allowed(&self, h: &Handle) -> bool {
        let track = h.cx.career.content.tracks.get(self.settings.track);
        track.is_some_and(|t| class_allowed_at(self.settings.class, t.location))
    }

    /// 0x4b99b0, 0x4b99f0: the next track, or the one before, that has room for the class.
    fn other_track(&mut self, h: &Handle, back: bool) {
        let count = h.cx.career.content.tracks.len();
        for _ in 0..count {
            self.settings.track = (self.settings.track + if back { count - 1 } else { 1 }) % count;
            if self.allowed(h) {
                return;
            }
        }
    }

    /// 0x4b9a40, 0x4b9a80. A track that is not for the class gives way to the next one, both ways.
    fn other_class(&mut self, h: &Handle, back: bool) {
        let class = &mut self.settings.class;
        *class = (*class - 1 + if back { CLASSES - 1 } else { 1 }).rem_euclid(CLASSES) + 1;
        if !self.allowed(h) {
            self.other_track(h, false);
        }
    }

    /// 0x4b8f90.
    fn show(&mut self, h: &mut Handle) {
        self.waiting = false;
        for i in [PUBLIC, PRIVATE] {
            h.tree.set_drawable(self.rows[i], false);
            h.tree.set_drawable(self.values[i], false);
        }
        let new = h.module == Module::NetCreate;
        if new {
            if !(1..=CLASSES).contains(&self.settings.class) {
                self.settings.class = FIRST;
            }
            if !(1..=MOST_LAPS).contains(&self.settings.laps) {
                self.settings.laps = FIRST;
            }
        } else if let Some(session) = &h.cx.flow.online.session {
            self.settings = session.settings;
        }
        h.network(NetAction::Forget);
        h.tree.set_drawable(self.rows[LAPS], true);
        h.tree.set_drawable(self.values[LAPS], true);
        let start = self.rows[START];
        h.tree.set_y_start(start, START_Y);
        h.tree.set_y_end(start, START_Y);
        let picture = h.tree.assets.textures.index("GRAPHICS\\GAME\\BKGNDS\\NET\\NTCRE.PSD");
        let root = h.tree.root();
        h.tree.set_texture_index(root, picture);
        h.tree.set_text_id(start, if new { 0x376 } else { 0x2a6 });
        let guest = h.cx.flow.online.session.as_ref().is_some_and(|s| !s.host);
        for &o in &self.rows {
            h.tree.set_disabled(o, guest);
        }
        let first = if new { start } else { self.rows[CLASS] };
        self.set_focus(first, h);
        h.show_standard(0x391, false, true);
        self.set_focus(first, h);
    }

    /// 0x4ba010.
    fn write(&self, h: &mut Handle) {
        let s = self.settings;
        let track = h.net_track(s.track);
        h.tree.set_text_id(self.values[TRACK], track);
        let class = h.class_text(s.class);
        h.tree.set_text_id(self.values[CLASS], class);
        let on = if s.collisions { text::ON } else { text::OFF };
        h.tree.set_text_id(self.values[COLLISION], on);
        // the rows of the places are not shown, and nothing else changes them
        for (row, number) in [(LAPS, s.laps), (PUBLIC, 6), (PRIVATE, 0)] {
            h.tree.set_text(self.values[row], number.to_string());
        }
    }

    /// 0x4b94b0: a row gets the focus, or LEFT and RIGHT change its value.
    fn row(&mut self, h: &mut Handle, o: Object, code: Option<u8>) {
        if let Some(code) = code.filter(|c| matches!(*c, LEFT | RIGHT)) {
            let back = code == LEFT;
            match self.rows.iter().position(|&x| x == o) {
                Some(CLASS) => self.other_class(h, back),
                Some(TRACK) => self.other_track(h, back),
                Some(LAPS) => {
                    let laps = self.settings.laps + if back { -1 } else { 1 };
                    if (1..=MOST_LAPS).contains(&laps) {
                        self.settings.laps = laps;
                    }
                }
                _ => {}
            }
            // LAPS is silent
            if o == self.rows[CLASS] || o == self.rows[TRACK] {
                h.sound(UiSound::Horizontal);
            }
        }
        self.look(h);
        self.move_bar(h, o);
    }

    /// 0x4b9400: values in the colours of their rows; the arrows go to the one with the focus.
    fn look(&self, h: &mut Handle) {
        self.write(h);
        let [left, right] = ["LEFTARROW", "RIGHTARROW"].map(|id| h.tree.get(id));
        for (&o, &value) in self.rows.iter().zip(&self.values) {
            h.copy_look(value, o);
            if h.focus() == Some(o) {
                let from = h.tree.position_end(right, 0);
                h.arrows_at_label(value, left, right);
                h.tree.move_start(right, 0, from);
            }
        }
    }

    /// 0x4b9508: bar and arrows slide to a row.
    fn move_bar(&self, h: &mut Handle, o: Object) {
        use crate::engine::Channel;
        let start = o == self.rows[START];
        let t = &mut *h.tree;
        let [bar, icons, left, right] = ["MENUBAR", "MENUBAR_ICONS", "LEFTARROW", "RIGHTARROW"].map(|id| t.get(id));
        let icon = t.find_from(icons, "MENUBAR_ICON").expect("MENUBAR_ICON");
        let icon_x = t.start_fraction(icon, 0);
        let bar_height = t.size_fraction(bar, 1);
        let lower = ((r(bar_height) - t.size_fraction(left, 1)) * 0.5f32).s();
        for axis in 0..2 {
            let from = t.position_end(bar, axis);
            t.move_start(bar, axis, from);
        }
        for o in [left, right] {
            let from = (r(t.position_end(bar, 1)) + lower).s();
            t.move_start(o, 1, from);
        }
        let end = if start {
            t.position_end(o, 0)
        } else {
            let far = (r(t.position_end(right, 0))).s();
            ((r(t.size_end(right, 0)) + far) + -1.0f32).s()
        };
        for arrow in [left, right] {
            t.set_drawable(arrow, !start);
        }
        t.set_drawable(icons, start);
        if start {
            let x = t.start_fraction(left, 0);
            t.set_x(right, x);
        }
        t.move_end(bar, 0, (r(end) + icon_x).s());
        let y = t.position_end(o, 1);
        t.move_end(bar, 1, y);
        for arrow in [left, right] {
            t.move_end(arrow, 1, (r(y) + lower).s());
        }
        for o in [bar, left, right] {
            t.restart_channel(o, Channel::Position);
        }
    }

    /// 0x4b9ae0.
    fn activate(&mut self, h: &mut Handle, o: Object) {
        h.tree.release(o);
        if o != self.rows[START] {
            self.set_focus(self.rows[START], h);
            return;
        }
        if !self.allowed(h) {
            h.ctl.accept_sound = Some(UiSound::Locked);
            return;
        }
        if h.module == Module::NetAlterSettings {
            if let Some(session) = h.cx.flow.online.session.as_ref().filter(|s| s.host) {
                let now = session.settings;
                let other = (now.track, now.class) != (self.settings.track, self.settings.class);
                h.network(NetAction::Change(self.settings));
                h.put_number(ACCEPTED, other.into());
            }
            h.done();
        } else {
            h.network(NetAction::Create(self.settings));
            h.put_number(ACCEPTED, 0);
            self.waiting = true;
            let message = h.net_word(0x3dc);
            h.open_waiting_message(&message);
        }
        h.ctl.accept_sound = Some(UiSound::Accept);
    }
}

impl Screen for Create {
    fn file(&self) -> &'static str {
        "UI/NTCRE.UI"
    }

    /// 0x4b8d50.
    fn load(&mut self, h: &mut Handle) {
        h.net_hooks();
        for (i, id) in ROWS.into_iter().enumerate() {
            let o = h.net_button(id);
            h.tree[o].item = i as i32 + 1;
            self.rows.push(o);
            self.values.push(h.tree.get(&format!("{id}NUMBER")));
        }
        h.tree.set_drawable(self.rows[COLLISION], false);
        h.tree.set_drawable(self.values[COLLISION], false);
        // the rows below move up by one
        let mut y = h.tree.start_fraction(self.rows[COLLISION], 1);
        for i in [LAPS, PUBLIC, PRIVATE] {
            let own = h.tree.start_fraction(self.rows[i], 1);
            h.tree.set_y(self.rows[i], y);
            h.tree.set_y(self.values[i], y);
            y = own;
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Hide => {
                if h.message_open() {
                    self.close_message(h);
                }
            }
            Event::Focus(o) => self.row(h, o, None),
            Event::Direction(o, code) => self.row(h, o, Some(code)),
            Event::Activate(o) => self.activate(h, o),
            // 0x4b9ea0
            Event::Frame => {
                let connected = h.cx.flow.online.session.as_ref().is_some_and(|s| s.connected);
                if self.waiting && connected {
                    self.waiting = false;
                    h.done();
                }
            }
            _ => {}
        }
    }
}
