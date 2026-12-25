//! CTRLS.UI: the controller of a player (0x4b08e0 .. 0x4b19b5, `ui-front.md` 7.5).

use super::{move_y, player, row, settings};
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Buttons, Channel, Event, Handle, Object, Screen};
use fr3_api::sound::UiSound;
use fr3_base::{Real, r};
use fr3_input::rebind;

/// Rows by their number less one (0x591bec).
const ROWS: [&str; 4] = ["DEVICE", "CONTROLTYPE", "MAPPING", "SETTINGS"];
const DEVICE: usize = 0;
const CONTROL_TYPE: usize = 1;
const MAPPING: usize = 2;
const SETTINGS: usize = 3;
/// Values: device, controller type, and which page comes next.
const VALUE_DEVICE: i32 = 0xb;
const VALUE_TYPE: i32 = 0x13;
const VALUE_MAPPING: i32 = 0xf;
const VALUE_SETTINGS: i32 = 0x12;
/// Longest name of a device, pixels.
const NAME_WIDTH: i32 = 490;
/// Place of the window with the rows, without and with the row for the type.
const KEYBOARD_Y: f32 = f32::from_bits(0xbb03_126f);
const PAD_Y: f32 = f32::from_bits(0x3d55_50ca);

/// Module 0x30.
#[derive(Debug, Default)]
pub struct ControlsDevice {
    rows: Vec<Object>,
    /// 0x591c04: place in the list of devices; `None` = keyboard.
    device: Option<usize>,
    /// 0x591c00: 1 keyboard, 2 joystick, 3 steering wheel.
    kind: i32,
    /// 0x591c24: row that had the focus last.
    last: usize,
    /// 0x591c18: row before, since the page opened.
    before: Option<Object>,
}

impl ControlsDevice {
    /// 0x4b1970: the device is the other player's.
    fn is_taken(&self, h: &Handle) -> bool {
        let device = self.device.and_then(|i| h.cx.input.devices().get(i));
        device.is_some_and(|d| rebind::is_taken(settings(h), player(h), d))
    }

    /// The box that keeps the player here. Returns whether it opened.
    fn refuse(&self, h: &mut Handle) -> bool {
        let taken = self.is_taken(h);
        if taken {
            let text = h.tree.texts.get(0x476).to_owned();
            h.open_message(&text, Buttons::One, false);
        }
        taken
    }

    fn put_choice(&self, h: &mut Handle) {
        h.put_number(VALUE_DEVICE, self.device.map_or(-1, |i| i as i32));
        h.put_number(VALUE_TYPE, self.kind);
    }

    /// The row CONTROLTYPE exists for pads only, the rows below it move.
    fn arrange(&self, h: &mut Handle) {
        let keyboard = self.kind == 1;
        let window = h.tree.get("CONTROL_WINDOW");
        let y = if keyboard { KEYBOARD_Y } else { PAD_Y };
        h.tree.set_y_start(window, y);
        h.tree.set_y_end(window, y);
        h.tree.set_drawable(self.rows[CONTROL_TYPE], !keyboard);
    }

    /// The name of the device, cut to the width of its row.
    fn device_name(&self, h: &Handle, value: Object) -> String {
        let devices = h.cx.input.devices();
        let Some((i, d)) = self.device.and_then(|i| Some((i, devices.get(i)?))) else {
            return h.tree.texts.get(0xf2).to_owned();
        };
        let whole: Vec<char> = format!("{}: {}", i + 1, d.name).chars().collect();
        let font = h.tree[value].font();
        let mut n = 0;
        loop {
            n += 1;
            let shown: String = whole[..n].iter().collect();
            let width = h.tree.assets.fonts.text_width(font, &shown, h.tree.screen);
            if n < whole.len() && r(width).to_i32() < NAME_WIDTH {
                continue;
            }
            return if n < whole.len() { shown + "..." } else { shown };
        }
    }

    /// 0x4b10e0.
    fn update(&self, h: &mut Handle) {
        let values = ["DEVICENUMBER", "CONTROLTYPENUMBER"].map(|id| h.tree.get(id));
        let kind = match self.kind {
            2 => 0xf1,
            3 => 0xf3,
            _ => 0xf2,
        };
        let texts = [self.device_name(h, values[DEVICE]), h.tree.texts.get(kind).to_owned()];
        h.tree.set_drawable(self.rows[SETTINGS], self.kind != 1);
        for ((value, text), &row) in values.into_iter().zip(texts).zip(&self.rows) {
            h.tree.set_text(value, text);
            h.copy_look(value, row);
        }
    }

    /// 0x4b14a0: bar and arrows go to a row. `opening`: they do not slide there.
    fn move_bar(&self, h: &mut Handle, row: Object, opening: bool) {
        let bar = h.tree.get("MENUBAR");
        let icons = ["MENUBAR_ICON", "MENUBAR_ICON2", "MENUBAR_PULSE", "MENUBAR_PULSE2"].map(|id| h.tree.get(id));
        let arrows = ["DEVICE_HIGHLIGHT_LEFT_ARROW", "DEVICE_HIGHLIGHT_RIGHT_ARROW"].map(|id| h.tree.get(id));
        // the device stands outside the window with the other rows
        let window = if row == self.rows[DEVICE] {
            0.0
        } else {
            let window = h.tree.get("CONTROL_WINDOW");
            h.tree.start_fraction(window, 1)
        };
        let value = match self.rows.iter().position(|&o| o == row) {
            Some(DEVICE) => "DEVICENUMBER",
            Some(CONTROL_TYPE) => "CONTROLTYPENUMBER",
            _ => {
                for o in arrows.into_iter().rev() {
                    h.tree.set_drawable(o, false);
                }
                for o in icons {
                    h.tree.set_drawable(o, true);
                }
                h.value_row(row, false, false, false);
                let y = (r(h.tree.start_fraction(row, 1)) + window).s();
                if opening {
                    h.tree.set_y_start(bar, y);
                }
                h.tree.set_y_end(bar, y);
                return;
            }
        };
        if h.tree[row].disabled {
            return;
        }
        let value = h.tree.get(value);
        let y = (r(h.tree.start_fraction(row, 1)) + window).s();
        let x = h.tree.start_fraction(value, 0);
        let [width, _] = h.text_size(value);
        // the bar is as wide as the window
        let end = (r(x) + width + -0.9375f32).s();
        let t = &mut *h.tree;
        let from_end = |t: &mut crate::engine::Tree, o: Object| {
            let x = t.end_fraction(o, 0);
            t.set_x_start(o, x);
            let y = t.end_fraction(o, 1);
            t.set_y_start(o, y);
        };
        from_end(t, bar);
        t.set_x_end(bar, end);
        t.set_y_end(bar, y);
        t.restart_channel(bar, Channel::Position);
        const NEAR: f32 = f32::from_bits(0xbc33_3db0);
        const BELOW: f32 = f32::from_bits(0x3c08_7a8d);
        let arrow = t.size_fraction(arrows[0], 0);
        let y = (r(y) + BELOW).s();
        let places = [(r(x) + NEAR - arrow).s(), (Real::ONE + end + NEAR - arrow).s()];
        let jump = opening || self.before == Some(self.rows[MAPPING]);
        for (o, x) in arrows.into_iter().zip(places) {
            if jump {
                t.set_x_start(o, x);
                t.set_y_start(o, y);
            } else {
                from_end(t, o);
                t.restart_channel(o, Channel::Position);
            }
            t.set_x_end(o, x);
            t.set_y_end(o, y);
        }
        for o in arrows {
            t.set_drawable(o, true);
        }
        for o in icons {
            t.set_drawable(o, false);
        }
    }

    /// 0x4b0e5c, 0x4b0fd9: LEFT (2) and RIGHT (3).
    fn step(&mut self, h: &mut Handle, item: usize, code: u8) {
        let step = matches!(code, 2 | 3);
        if step && item <= CONTROL_TYPE {
            h.sound(UiSound::Horizontal);
        }
        let count = h.cx.input.devices().len();
        match item {
            DEVICE => {
                // the keyboard comes before the first and behind the last
                self.device = match (code, self.device) {
                    (3, None) => Some(0),
                    (3, Some(i)) => Some(i + 1),
                    (2, None) => count.checked_sub(1),
                    (2, Some(i)) => i.checked_sub(1),
                    (_, d) => d,
                }
                .filter(|&i| i < count);
                let device = self.device.map(|i| &h.cx.input.devices()[i]);
                self.kind = device.map_or(1, |d| d.controller_type());
                self.arrange(h);
            }
            CONTROL_TYPE if self.device.is_none_or(|i| i >= count) => self.kind = 1,
            // the keyboard is left out
            CONTROL_TYPE if step => self.kind = if self.kind == 2 { 3 } else { 2 },
            _ => {}
        }
    }
}

impl Screen for ControlsDevice {
    fn file(&self) -> &'static str {
        "UI/CTRLS.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let t = &mut *h.tree;
        let root = t.root();
        t[root].activate_mode = MODE_SHOW_AND_HIDE;
        for id in ["DEVICE_HIGHLIGHT_LEFT_ARROW", "DEVICE_HIGHLIGHT_RIGHT_ARROW"] {
            let o = t.get(id);
            t.set_drawable(o, false);
        }
        // vibration is for consoles
        for id in ["VIBRATION", "VIBRATION_VALUE"] {
            let o = t.get(id);
            t.set_disabled(o, true);
            t.set_drawable(o, false);
        }
        for (i, id) in ROWS.into_iter().enumerate() {
            let o = t.get(id);
            self.rows.push(o);
            row(t, o, i as i32 + 1);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4b0ac0
            Event::Show => {
                self.before = None;
                let (p, player) = (settings(h), player(h));
                self.kind = p.controller[player];
                self.device = if self.kind == 1 {
                    None
                } else {
                    let guid = p.device[player];
                    h.cx.input.devices().iter().position(|d| d.guid == guid)
                };
                move_y(h.tree, "MOVINGWINDOW", 0.065);
                move_y(h.tree, "CONTROL_WINDOW", PAD_Y);
                let row = self.rows[self.last];
                self.set_focus(row, h);
                if h.tree[row].disabled || !h.tree[row].drawable {
                    self.set_focus(self.rows[DEVICE], h);
                }
                self.arrange(h);
                move_y(h.tree, "MOVINGWINDOW", -0.01);
                h.show_standard(0x1b0, true, true);
                h.ctl.handles_back = true;
                let t = &mut *h.tree;
                let [left, right] = ["DEVICE_HIGHLIGHT_LEFT_ARROW", "DEVICE_HIGHLIGHT_RIGHT_ARROW"].map(|id| t.get(id));
                let [x, y] = [0, 1].map(|a| t.end_fraction(left, a));
                t.set_x_start(left, x);
                t.set_y_start(left, y);
                let [x, y] = [0, 1].map(|a| t.end_fraction(right, a));
                t.set_x_end(right, x);
                t.set_y_end(right, y);
                self.update(h);
                if let Some(focus) = h.focus() {
                    self.move_bar(h, focus, true);
                }
            }
            // 0x4b0d70
            Event::Focus(o) | Event::Direction(o, _) => {
                let item = h.tree[o].item as usize - 1;
                self.last = item;
                h.show_icons(matches!(item, MAPPING | SETTINGS), true);
                if let Event::Direction(_, code) = event {
                    self.step(h, item, code);
                }
                self.update(h);
                self.move_bar(h, o, false);
                self.before = Some(o);
            }
            // 0x4b1320
            Event::Activate(o) => {
                if self.refuse(h) {
                    return;
                }
                let item = h.tree[o].item as usize - 1;
                h.tree.release(o);
                if !matches!(item, MAPPING | SETTINGS) {
                    h.ctl.accept_sound = Some(UiSound::Locked);
                    return;
                }
                if item == MAPPING {
                    self.put_choice(h);
                    h.put_number(VALUE_MAPPING, 0);
                } else {
                    h.put_number(VALUE_SETTINGS, 1);
                }
                self.put_choice(h);
                h.accept_transition();
            }
            // 0x4b1440
            Event::Back => {
                if self.refuse(h) {
                    return;
                }
                self.put_choice(h);
                h.done();
            }
            _ => {}
        }
    }
}
