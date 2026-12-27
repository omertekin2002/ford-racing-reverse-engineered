//! DRSEL.UI, the three drivers, and KEYBD.UI, the name of a new one (`ui-front.md` 2, 3).

use super::row;
use crate::engine::message::RIGHT;
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Animation, Buttons, Callback, Channel, Event, Handle, Object, Screen};
use crate::module::Value;
use fr3_api::input::RawInput;
use fr3_base::{Real, r};

/// Value: the slot (0x19).
const SLOT: i32 = 0x19;
/// Value: the typed name (0x17).
const NAME: i32 = 0x17;

/// 0x4f97f0: a text with a driver's name in the place of `(NAME)`.
fn with_name(h: &Handle, id: i32, name: &str) -> String {
    h.tree.texts.get(id).replace("(NAME)", name)
}

/// Module 0xc (0x4b2bb0 .. 0x4b31ff).
#[derive(Debug, Default)]
pub struct DriverSelect {
    rows: Vec<Object>,
}

impl DriverSelect {
    /// The slot with the focus.
    fn slot(h: &Handle) -> Option<usize> {
        let item = h.tree[h.focus()?].item;
        usize::try_from(item).ok().filter(|&i| i < 3)
    }

    /// 0x4b2e80: names of the slots, and what Enter and C do with the one that has the focus.
    fn refresh(&self, h: &mut Handle) {
        let slot = Self::slot(h);
        let names: Vec<_> = (h.cx.career.profiles.iter())
            .map(|p| p.is_used().then(|| p.name.to_string()))
            .collect();
        let used = slot.and_then(|i| names[i].as_deref());
        let accept = match used {
            Some(name) => with_name(h, 0x47f, name),
            None => h.tree.texts.get(0x480).to_owned(),
        };
        let text = h.tree.get("SELECT_TEXT");
        h.tree.set_text(text, accept);
        for (i, name) in names.iter().enumerate() {
            let name = name.as_deref().unwrap_or(h.tree.texts.get(0x14d));
            let line = format!("{}: {name}", i + 1);
            h.tree.set_text(self.rows[i], line);
        }
        let [icon, text] = ["DELETE_ICON", "DELETE_TEXT"].map(|id| h.tree.get(id));
        if let Some(name) = used {
            let overwrite = with_name(h, 0x481, name);
            h.tree.set_text(text, overwrite);
        }
        for o in [text, icon] {
            h.tree.set_drawable(o, used.is_some());
        }
    }

    fn done(h: &mut Handle, slot: i32) {
        h.put_number(SLOT, slot);
        h.done();
    }
}

impl Screen for DriverSelect {
    fn file(&self) -> &'static str {
        "UI/DRSEL.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let t = &mut *h.tree;
        let root = t.root();
        t[root].activate_mode = MODE_SHOW_AND_HIDE;
        // 0x4b30b0
        for i in 0..3 {
            let o = t.get(&format!("BUTTON{}", i + 1));
            t.set_drawable(o, true);
            row(t, o, i);
            self.rows.push(o);
        }
        // loading and saving by hand are for consoles
        for (id, item) in [("LOAD", 3), ("SAVE", -1)] {
            let o = t.get(id);
            t.set_drawable(o, false);
            row(t, o, item);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4b2c40
            Event::Show => {
                let slot = h.cx.career.current.unwrap_or(0);
                self.set_focus(self.rows[slot], h);
                h.show_standard(0x1a5, true, false);
                let icons = h.tree.assets.icons;
                for (id, icon) in [("SELECT_ICON", icons.enter), ("DELETE_ICON", icons.key_c)] {
                    let o = h.tree.get(id);
                    h.tree.set_texture(o, Some(icon));
                }
                self.refresh(h);
                h.ctl.handles_back = true;
            }
            // 0x4b2d10
            Event::Focus(o) => {
                self.refresh(h);
                h.value_row(o, false, false, false);
            }
            Event::Direction(o, _) => h.value_row(o, false, false, false),
            // 0x4b2d40
            Event::Activate(o) => Self::done(h, h.tree[o].item),
            // 0x4b2e30
            Event::Cheat(true) => {
                let profile = Self::slot(h).map(|i| &h.cx.career.profiles[i]);
                if let Some(p) = profile.filter(|p| p.is_used()) {
                    let question = with_name(h, 0x513, &p.name.to_string());
                    h.open_message(&question, Buttons::Two, true);
                }
            }
            // 0x4b2da0
            Event::Message(button) => {
                self.close_message(h);
                if let Some(slot) = Self::slot(h).filter(|_| button != RIGHT) {
                    h.cx.career.reset_profile(slot);
                    self.refresh(h);
                    Self::done(h, slot as i32);
                }
            }
            _ => {}
        }
    }
}

/// Module 9 (0x4b67e0 .. 0x4b7090) with the text box of the plugin (`addons-plugin.md` 8), which takes the place of three letter wheels. The
/// wheels are still there, without size and outside the window.
#[derive(Debug, Default)]
pub struct NameEntry {
    /// Letters in the box.
    typed: usize,
}

/// Longest name.
const LONGEST: usize = 12;

impl NameEntry {
    /// 0x4b7060: the arrows of the wheels, none of which ever has the focus.
    fn wheel_pictures(h: &mut Handle) {
        let picture = h.tree.assets.textures.index("GRAPHICS\\GAME\\COMMON\\SMARRUP2.PSD");
        for i in 1..=3 {
            let [up, down] = ["UPARROW", "DOWNARROW"].map(|id| h.tree.get(&format!("{id}{i}")));
            h.tree.set_texture_index(up, picture);
            h.tree.set_texture_index(down, picture);
        }
    }

    /// The name without blanks at its ends.
    fn name(h: &Handle) -> String {
        let text = h.tree.find_from(h.tree.get("PROFILE_NAME_TEXTBOX"), "TEXT_OBJECT");
        let text = text.and_then(|o| h.tree[o].text.as_deref()).unwrap_or("");
        let mut letters = text.chars();
        // the caret
        letters.next_back();
        letters.as_str().trim_matches([' ', '\t']).to_owned()
    }
}

impl Screen for NameEntry {
    fn file(&self) -> &'static str {
        "UI/KEYBD.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
        for (id, item) in [("BUTTON1", 0), ("BUTTON2", 1), ("BUTTON3", 2), ("OK", 3)] {
            let o = h.tree.get(id);
            row(h.tree, o, item);
        }
        // 0x4b6f50
        for i in 1..=3 {
            let [wheel, up, down] = ["BUTTON", "UPARROW", "DOWNARROW"].map(|id| h.tree.get(&format!("{id}{i}")));
            h.centre_on(up, wheel);
            h.centre_on(down, wheel);
            let t = &mut *h.tree;
            let height = t.size_fraction(wheel, 1);
            let y = t.start_fraction(wheel, 1);
            let above = (r(y) - t.size_fraction(up, 1)).s();
            t.set_y(up, above);
            t.set_y(down, (r(y) + height).s());
        }
        Self::wheel_pictures(h);
        let bar = h.tree.get("OK_SELECT_BAR");
        let icon = h.tree.find_from(bar, "BAR_ICON").expect("BAR_ICON");
        let enter = h.tree.assets.icons.enter;
        h.tree.set_texture(icon, Some(enter));
        let ring = h.tree.find_from(bar, "BAR_PULSE").expect("BAR_PULSE");
        let t = &mut *h.tree;
        // P:a1d0: a constant of 27 pixels that the plugin fits to the window, in its own plain arithmetic
        let pixels = t.screen[0] as f32 * 27.0 / 640.0;
        let width = (r(pixels) / t.size(bar)[0]).s();
        t.set_width(ring, width);
        t.set_animation(ring, Animation::Loop);
        let x = (Real::ONE - t.size_fraction(ring, 0)).s();
        t.set_x(ring, x);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        let text_box = h.tree.get("PROFILE_NAME_TEXTBOX");
        let ok = h.tree.get("OK");
        match event {
            // 0x4b6a00
            Event::Show => {
                let bar = h.tree.get("OK_SELECT_BAR");
                let ring = h.tree.find_from(bar, "BAR_PULSE").expect("BAR_PULSE");
                let c = h.tree.clock_mut(ring, Channel::Colour);
                (c.animation, c.length, c.end) = (Animation::Loop, f32::from_bits(0x3e88_8894), Callback::RingBlink);
                self.set_focus(ok, h);
                h.show_standard(0x1a7, true, false);
                h.tree.set_font(ok, 2);
                h.tree.set_highlighted_font(ok, 2);
                h.ctl.handles_back = true;
                // P:c7b0
                h.text_box_open(text_box);
                h.tree.set_highlighted(text_box, true);
                self.typed = 0;
                let [_, _, up, down] = h.tree[ok].links;
                h.tree[ok].links = [None, None, up, down];
            }
            // 0x4b6b10: only OK can have the focus
            Event::Focus(_) | Event::Direction(..) => {
                for id in ["BUTTON1", "BUTTON2", "BUTTON3"] {
                    let wheel = h.tree.get(id);
                    h.tree.set_text(wheel, "A");
                }
                Self::wheel_pictures(h);
                for (id, on) in [("LETER_HIGHLIGHT", false), ("OK_SELECT_BAR", true)] {
                    let o = h.tree.get(id);
                    h.tree.set_drawable(o, on);
                }
            }
            // P:c6e0
            Event::Raw(RawInput::Char('\u{8}')) => {
                if self.typed > 0 {
                    h.text_box_delete(text_box);
                    self.typed -= 1;
                }
            }
            Event::Raw(RawInput::Char(c)) => {
                let good = c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '.' | '_');
                if good && self.typed < LONGEST {
                    h.text_box_type(text_box, c.encode_utf8(&mut [0; 4]));
                    self.typed += 1;
                }
            }
            // P:c5a0; without a name 0x4b6d80 takes the wheels
            Event::Activate(_) => {
                let name = Self::name(h);
                h.put(Value {
                    text: if name.is_empty() { "AAA".into() } else { name },
                    ..Value::number(NAME, 0)
                });
                h.done();
            }
            _ => {}
        }
    }
}
