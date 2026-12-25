//! WHEEL.UI: force feedback and the axes of a controller (0x4c7eb0 .. 0x4c9b10, `ui-front.md` 7.7).

use super::audio::steps;
use super::slider::Slider;
use super::{player, row, settings};
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Channel, Event, Handle, Object, Screen, colours, rgba};
use crate::module::Value;
use fr3_api::sound::UiSound;
use fr3_base::{Real, r};

/// Rows by their number less one (0x592018).
const ROWS: [&str; 7] = [
    "VIBRATION",
    "PRESSURE",
    "FFENABLED",
    "FFSTRENGTH",
    "DEADZONE",
    "LINEARITY",
    "CALIBRATE",
];
const VIBRATION: usize = 0;
const PRESSURE: usize = 1;
const ENABLED: usize = 2;
const STRENGTH: usize = 3;
const DEAD_ZONE: usize = 4;
const LINEARITY: usize = 5;
const CALIBRATE: usize = 6;
/// Values: the first three as numbers, the others as fractions, and the next page.
const NUMBERS: [(i32, usize); 3] = [(0x14, VIBRATION), (0x10, PRESSURE), (0xc, ENABLED)];
const FRACTIONS: [(i32, usize); 3] = [(0xd, STRENGTH), (0xe, LINEARITY), (0xa, DEAD_ZONE)];
const VALUE_CALIBRATE: i32 = 8;

/// Bar, its icons and rings, and the arrows.
#[derive(Clone, Copy, Debug)]
struct Parts {
    bar: Object,
    /// Of the left end and of the right end.
    icons: [Object; 2],
    rings: [Object; 2],
    left: Object,
    right: Object,
}

/// Module 0x2f.
#[derive(Debug, Default)]
pub struct ControllerSetup {
    parts: Option<Parts>,
    rows: Vec<Object>,
    /// Of STRENGTH, DEAD ZONE and LINEARITY.
    sliders: Vec<Slider>,
    /// 0x8daca4: 0, 1 or 0..=10.
    values: [i32; 7],
}

/// End of the way becomes its start.
fn from_end(h: &mut Handle, o: Object, axis: usize) {
    let v = h.tree.end_fraction(o, axis);
    if axis == 0 {
        h.tree.set_x_start(o, v);
    } else {
        h.tree.set_y_start(o, v);
    }
}

impl ControllerSetup {
    fn parts(&self) -> Parts {
        self.parts.expect("the page is loaded")
    }

    /// 0x4c9500: the slider of a row.
    fn slider(&self, item: usize) -> Option<Slider> {
        self.sliders.get(item.checked_sub(STRENGTH)?).copied()
    }

    fn item(h: &Handle, o: Object) -> usize {
        h.tree[o].item as usize - 1
    }

    /// 0x4c9600: the button of the slider with the focus is yellow.
    fn colour_markers(&self, h: &mut Handle) {
        for (i, slider) in self.sliders.iter().enumerate() {
            let focus = h.focus() == Some(self.rows[STRENGTH + i]);
            let colour = if focus {
                rgba(255, 255, 124, 255)
            } else {
                rgba(204, 204, 204, 255)
            };
            h.tree.set_colour(slider.marker, colour);
        }
    }

    /// 0x4c8690.
    fn update(&self, h: &mut Handle) {
        let [enabled, vibration, pressure] =
            ["FFENABLED_VALUE", "VIBRATION_VALUE", "PRESSURE_VALUE"].map(|id| h.tree.get(id));
        h.tree.set_drawable(enabled, true);
        for o in [self.rows[VIBRATION], self.rows[PRESSURE], vibration, pressure] {
            h.tree.set_drawable(o, false);
        }
        for (i, o) in [vibration, pressure, enabled].into_iter().enumerate() {
            let text = if self.values[i] == 0 { 0x2b8 } else { 0x2ba };
            h.tree.set_text_id(o, text);
        }
        let on = self.values[ENABLED] != 0;
        let strength = self.rows[STRENGTH];
        for o in [self.sliders[0].level, self.sliders[0].marker] {
            h.tree.set_drawable(o, on);
        }
        h.tree.set_disabled(strength, !on);
        if on {
            h.tree.set_font_colour(strength, colours::TEXT);
            h.tree.set_highlighted_font_colour(strength, colours::TEXT);
        } else {
            h.tree.set_font_colour(strength, colours::DISABLED);
        }
        if let Some(o) = h.focus()
            && self.slider(Self::item(h, o)).is_none()
        {
            self.arrows(h, Self::item(h, o));
            self.move_bar(h, o);
        }
    }

    /// 0x4c8c10: the arrows stand beside ON or OFF; CALIBRATE has the Enter icon instead.
    fn arrows(&self, h: &mut Handle, item: usize) {
        let p = self.parts();
        if item == CALIBRATE {
            for o in [p.left, p.right] {
                h.tree.set_drawable(o, false);
            }
            let [x, y] = [0, 1].map(|a| h.tree.start_fraction(p.rings[1], a));
            h.tree.set_x(p.icons[1], x);
            h.tree.set_y(p.icons[1], y);
            for (o, on) in [
                (p.icons[0], false),
                (p.icons[1], true),
                (p.rings[0], false),
                (p.rings[1], true),
            ] {
                h.tree.set_drawable(o, on);
            }
            return;
        }
        for o in [p.icons[0], p.icons[1], p.rings[0], p.rings[1]] {
            h.tree.set_drawable(o, false);
        }
        for o in [p.left, p.right] {
            h.tree.set_drawable(o, true);
        }
        let Some(value) = h.tree.find(&format!("{}_VALUE", ROWS[item])) else {
            return;
        };
        let [width, _] = h.text_size(value);
        let x = h.tree.end_fraction(value, 0);
        let x = (r(width) + f32::from_bits(0x3c4c_cccd) + x).s();
        let y = h.tree.end_fraction(self.rows[item], 1);
        let y = (r(h.tree.size_fraction(p.bar, 1)) * f32::from_bits(0x3e17_b41c) + y).s();
        from_end(h, p.right, 0);
        h.tree.set_x_end(p.right, x);
        from_end(h, p.right, 1);
        from_end(h, p.left, 1);
        for o in [p.right, p.left] {
            h.tree.set_y_end(o, y);
        }
        for o in [p.right, p.left] {
            h.tree.restart_channel(o, Channel::Position);
        }
    }

    /// 0x4c8f30: the bar slides to a row without a slider.
    fn move_bar(&self, h: &mut Handle, row: Object) {
        let p = self.parts();
        let y = h.tree.start_fraction(row, 1);
        from_end(h, p.bar, 0);
        let t = &mut *h.tree;
        let x = if row == self.rows[CALIBRATE] {
            let x = t.end_fraction(row, 0);
            let x = (r(t.size_fraction(row, 0)) + x).s();
            t.set_x_start(p.right, x);
            t.set_y_start(p.right, y);
            t.set_x_end(p.right, x);
            t.set_y_end(p.right, y);
            t.set_y_start(p.left, y);
            t.set_y_end(p.left, y);
            (r(x) + Real::new(-0.95)).s()
        } else {
            let x = t.end_fraction(p.right, 0);
            (r(t.size_fraction(p.right, 0)) + x + f32::from_bits(0x3bcc_cccd) + -1.0).s()
        };
        t.set_x_end(p.bar, x);
        from_end(h, p.bar, 1);
        h.tree.set_y_end(p.bar, y);
        h.tree.restart_channel(p.bar, Channel::Position);
    }

    /// 0x4c9690: bar and arrows at a slider. `opening`: the bar does not slide there.
    fn bar_to_slider(&self, h: &mut Handle, row: Object, opening: bool) {
        let Some(slider) = self.slider(Self::item(h, row)) else {
            return;
        };
        let p = self.parts();
        // 0x4c9730
        let y = h.tree.start_fraction(row, 1);
        let scale_x = h.tree.start_fraction(slider.scale, 0);
        let x = (Slider::scale_width(h) + scale_x + Real::new(-0.955)).s();
        if opening {
            h.tree.set_x_start(p.bar, x);
            h.tree.set_x_end(p.bar, x);
        } else {
            from_end(h, p.bar, 0);
            from_end(h, p.bar, 1);
            h.tree.set_x_end(p.bar, x);
            h.tree.set_y_end(p.bar, y);
            h.tree.restart_channel(p.bar, Channel::Position);
        }
        // 0x4c9810
        let t = &mut *h.tree;
        let bar_x = (Real::ONE - (r(t.start_fraction(p.bar, 0)) + Real::ONE)).s();
        let x = (r(bar_x) + f32::from_bits(0xbd0f_861a) + scale_x).s();
        const Y: f32 = 0.16;
        for (icon, x) in p.icons.into_iter().zip([x, f32::from_bits(0x3f77_079e)]) {
            t.set_x_start(icon, x);
            t.set_x_end(icon, x);
            t.set_y_start(icon, Y);
            t.set_y_end(icon, Y);
        }
        // 0x4c9900: the arrows go where the icons are
        t.set_drawable(p.left, true);
        t.set_drawable(p.right, true);
        let part = [0, 1].map(|a| (Real::ONE / Real::int(t.screen[a]).s()).s());
        let y = (r(t.position(p.icons[0])[1]) * part[1]).s();
        from_end(h, p.left, 1);
        h.tree.set_y_end(p.left, y);
        h.tree.restart_channel(p.left, Channel::Position);
        let [x, y] = h.tree.position(p.icons[1]);
        let (x, y) = ((r(x) * part[0]).s(), (r(y) * part[1]).s());
        from_end(h, p.right, 0);
        h.tree.set_x_end(p.right, x);
        h.tree.restart_channel(p.right, Channel::Position);
        from_end(h, p.right, 1);
        h.tree.set_y_end(p.right, y);
        h.tree.restart_channel(p.right, Channel::Position);
        for o in [p.icons[0], p.icons[1], p.rings[0], p.rings[1]] {
            h.tree.set_drawable(o, false);
        }
    }

    /// 0x4c8a70, 0x4c8b40.
    fn put_values(&self, h: &mut Handle) {
        for (kind, i) in NUMBERS {
            h.put_number(kind, self.values[i]);
        }
        for (kind, i) in FRACTIONS {
            let real = (Real::int(self.values[i]) * 0.1f32).s();
            h.put(Value {
                real,
                ..Value::number(kind, 0)
            });
        }
    }

    /// 0x4c8498 .. 0x4c863f.
    fn step(&mut self, h: &mut Handle, item: usize, code: u8) {
        let by = match code {
            2 => -1,
            3 => 1,
            _ => return,
        };
        let v = &mut self.values[item];
        match item {
            VIBRATION | PRESSURE | ENABLED => {
                *v = i32::from(*v == 0);
                h.sound(UiSound::Horizontal);
            }
            STRENGTH | DEAD_ZONE | LINEARITY => {
                if (0..=10).contains(&(*v + by)) {
                    h.sound(UiSound::Horizontal);
                }
                *v = (*v + by).clamp(0, 10);
            }
            _ => {}
        }
    }
}

impl Screen for ControllerSetup {
    fn file(&self) -> &'static str {
        "UI/WHEEL.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let t = &mut *h.tree;
        let root = t.root();
        t[root].activate_mode = MODE_SHOW_AND_HIDE;
        self.parts = Some(Parts {
            bar: t.get("MENUBAR"),
            icons: ["MENUBAR_ICON", "MENUBAR_ICON2"].map(|id| t.get(id)),
            rings: ["MENUBAR_PULSE", "MENUBAR_PULSE2"].map(|id| t.get(id)),
            left: t.get("LEFT_ARROW"),
            right: t.get("RIGHT_ARROW"),
        });
        for (i, id) in ROWS.into_iter().enumerate() {
            let o = t.get(id);
            self.rows.push(o);
            row(t, o, i as i32 + 1);
        }
        for id in &ROWS[STRENGTH..=LINEARITY] {
            let slider = Slider::find(h, id);
            slider.set(h, 0);
            self.sliders.push(slider);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4c7fa0
            Event::Show => {
                let (p, i) = (settings(h), player(h));
                let wheel = p.controller[i] == 3;
                let axes = if wheel {
                    [p.wheel_dead_zone[i], p.wheel_linearity[i]]
                } else {
                    [p.stick_dead_zone[i], p.stick_linearity[i]]
                };
                self.values = [
                    p.vibration[i],
                    p.pressure_buttons[i],
                    p.force_feedback[i],
                    steps(p.feedback_strength[i]),
                    steps(axes[0]),
                    steps(axes[1]),
                    0,
                ];
                for (item, &row) in self.rows.iter().enumerate() {
                    let area = h.tree.find(&format!("{}AREA", ROWS[item]));
                    let shown = item >= ENABLED;
                    if let Some(area) = area.filter(|_| self.slider(item).is_some()) {
                        h.tree.set_drawable(area, true);
                    }
                    h.tree.set_drawable(row, shown);
                    if let Some(slider) = self.slider(item) {
                        slider.set(h, self.values[item]);
                    }
                }
                self.set_focus(self.rows[ENABLED], h);
                let works = h.cx.input.device(i).is_some_and(|d| d.force_feedback);
                // both ways of the original write 0, whatever the profile holds
                self.values[ENABLED] = 0;
                let text = h.tree.get("FFENABLED_VALUE");
                let colour = if works { colours::TEXT } else { colours::DISABLED };
                h.tree.set_disabled(self.rows[ENABLED], !works);
                h.tree.set_font_colour(self.rows[ENABLED], colour);
                h.tree.set_font_colour(text, colour);
                if !works {
                    self.set_focus(self.rows[DEAD_ZONE], h);
                }
                h.show_standard(0x1b4, true, true);
                self.update(h);
                let focus = if works { ENABLED } else { DEAD_ZONE };
                self.bar_to_slider(h, self.rows[focus], true);
                self.colour_markers(h);
                if let Some(slider) = self.slider(focus) {
                    slider.set(h, self.values[focus]);
                    self.bar_to_slider(h, self.rows[focus], true);
                }
                self.update(h);
                h.ctl.handles_back = true;
            }
            // 0x4c8450
            Event::Focus(o) | Event::Direction(o, _) => {
                let item = Self::item(h, o);
                self.colour_markers(h);
                if let Event::Direction(_, code) = event {
                    self.step(h, item, code);
                }
                if let Some(slider) = self.slider(item) {
                    if matches!(event, Event::Direction(..)) {
                        slider.set(h, self.values[item]);
                    }
                    self.bar_to_slider(h, o, false);
                }
                self.update(h);
            }
            // 0x4c89f0
            Event::Activate(o) => {
                h.tree.release(o);
                if Self::item(h, o) == CALIBRATE {
                    h.put_number(VALUE_CALIBRATE, 1);
                    self.put_values(h);
                    h.accept_transition();
                } else {
                    h.ctl.accept_sound = Some(UiSound::Locked);
                }
            }
            Event::Draw(o) => Slider::draw(h, o),
            // 0x4c8b40
            Event::Back => {
                self.put_values(h);
                h.done();
            }
            _ => {}
        }
    }
}
