//! PCCON.UI: the controls of a player and their change (0x4c9b20 .. 0x4ca60b, `ui-front.md` 7.6).

use super::{player, row, settings};
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Buttons, Event, Handle, Object, Screen, colours, rgba};
use fr3_api::sound::UiSound;
use fr3_input::device::POV;
use fr3_input::keys::Label;
use fr3_input::{Captured, Context, rebind};

/// Rows by the numbers of their items less one (0x592070); [`rebind::ROWS`] has their actions.
const ROWS: [&str; 10] = [
    "ACCELERATE",
    "BOOST",
    "BRAKE",
    "STEERLEFT",
    "STEERRIGHT",
    "HANDBRAKE",
    "CHANGECAMERA",
    "REVERSECAMERA",
    "GEARUP",
    "GEARDOWN",
];
const BRAKE: usize = 2;
/// A row with the same control as a later one.
const CONFLICT: u32 = rgba(173, 44, 75, 255);

/// Module 0x2c.
#[derive(Debug, Default)]
pub struct Mapping {
    rows: Vec<Object>,
    values: Vec<Object>,
    /// 0x8db1a0: the row that waits for a control.
    waiting: usize,
    /// 0x59209c: something was bound since the page opened.
    bound: bool,
    /// 0x5920a0.
    conflict: bool,
}

impl Mapping {
    /// 0x4c9f50, 0x4ca100.
    fn update(&mut self, h: &mut Handle) {
        let player = player(h);
        let product = h.cx.input.product(player);
        for (i, (&row, &value)) in self.rows.iter().zip(&self.values).enumerate() {
            let action = rebind::ROWS[i];
            let label = rebind::text(settings(h), player, action, h.cx.input.database(), &product);
            let text = match label {
                Label::Literal(text) => text,
                Label::Text(id) => h.tree.texts.get(id.into()).to_owned(),
            };
            h.tree.set_text(value, text);
            h.tree.set_text_id(value, 0);
            h.copy_look(value, row);
        }
        // only the player's own mapping can have conflicts, and only its values lose the look of the focus
        if settings(h).mapping[player] != 6 {
            return;
        }
        let clashes = rebind::conflicts(settings(h), player);
        self.conflict = !clashes.is_empty();
        let controls = rebind::ROWS.map(|action| {
            let c = rebind::control(settings(h), player, action, h.cx.input.database(), &product)?;
            // only a direction of the POV has an angle that counts
            let angle = (c.control == POV).then_some(c.angle);
            Some((c.device, c.control, c.key, angle))
        });
        for (i, &value) in self.values.iter().enumerate() {
            // each row starts without red, also one that an earlier row has just painted: the last row with a control loses it again
            let red = clashes.contains(&rebind::ROWS[i]) && controls[i + 1..].contains(&controls[i]);
            h.tree
                .set_font_colour(value, if red { CONFLICT } else { colours::TEXT });
        }
    }

    /// 0x4c9da0: a control for the waiting row.
    fn capture(&mut self, control: &Captured, h: &mut Handle) {
        let player = player(h);
        let product = h.cx.input.product(player);
        let action = rebind::ROWS[self.waiting];
        let career = &mut *h.cx.career;
        let profile = career.profile_mut().expect("a profile is in use");
        let stored = rebind::store(profile, player, action, control, h.cx.input.database(), &product);
        career.changed = true;
        self.bound = true;
        if !stored {
            h.sound(UiSound::Locked);
        }
        self.close_message(h);
        self.update(h);
    }
}

impl Screen for Mapping {
    fn file(&self) -> &'static str {
        "UI/PCCON.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let t = &mut *h.tree;
        let root = t.root();
        t[root].activate_mode = MODE_SHOW_AND_HIDE;
        for (i, id) in ROWS.into_iter().enumerate() {
            let o = t.get(id);
            self.rows.push(o);
            row(t, o, i as i32 + 1);
            self.values.push(t.get(&format!("{id}VALUE")));
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4c9c00
            Event::Show => {
                self.bound = false;
                h.show_icons(true, true);
                self.set_focus(self.rows[BRAKE], h);
                h.show_standard(0x1b1, true, true);
                let player = player(h) as u8;
                h.cx.input.set_context(Context::Menu(player), None);
                h.ctl.handles_back = true;
            }
            // 0x4c9cd0
            Event::Focus(_) | Event::Direction(..) => self.update(h),
            // 0x4c9d10
            Event::Activate(o) => {
                h.tree.release(o);
                self.waiting = h.tree[o].item as usize - 1;
                let text = h.tree.texts.get(0x413).to_owned();
                h.open_message(&text, Buttons::None, false);
                let player = player(h);
                h.cx.input.begin_capture(player);
            }
            Event::Control(Some(control)) => self.capture(&control, h),
            // 0x4c9df2: to wait for a control is a change already
            Event::Control(None) => {
                h.cx.career.changed = true;
                if self.bound {
                    self.update(h);
                }
            }
            // 0x4c9ce0
            Event::Back => {
                if self.conflict && self.bound {
                    let text = h.tree.texts.get(0x472).to_owned();
                    h.open_message(&text, Buttons::One, false);
                } else {
                    h.done();
                }
            }
            _ => {}
        }
    }
}
