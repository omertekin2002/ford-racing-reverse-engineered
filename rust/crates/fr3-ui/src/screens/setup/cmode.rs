//! CMODE.UI: the race type, for one player and for split screen (0x4ad890 .. 0x4adeba, `ui-race-setup.md` 2).

use super::{MODE, SPLIT_SCREEN, unlocked};
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Buttons, Callback, Event, Handle, Object, Screen, colours, rgba};
use fr3_api::sound::{SoundEvent, UiSound};
use fr3_base::r;
use fr3_career::unlock::Item;

/// Left edge from which the steps count.
const LEFT: f32 = f32::from_bits(0x3e1b_4cc2);
/// Left edge of the first button and upper edge of the upper row.
const EDGE: f32 = f32::from_bits(0x3e1b_bba5);
/// Upper edge of the lower row.
const LOWER: f32 = f32::from_bits(0x3e95_5561);

/// Modules 3 and 0x1b.
#[derive(Debug, Default)]
pub struct ModeSelect {
    /// 0x591bb4: the mode looked at last, 0 before the first visit.
    mode: i32,
}

impl ModeSelect {
    fn button(h: &Handle, number: usize) -> Object {
        h.tree.get(&format!("BUTTON{number}"))
    }

    /// 0x4add30: two rows in turn, or in split screen one that runs off the screen.
    fn lay_out(h: &mut Handle, split_screen: bool) {
        let first = Self::button(h, 1);
        // the height of a button, used as its width
        let side = h.tree.size_fraction(first, 1);
        let gap = ((r(f32::from_bits(0x3f4c_012e)) - r(side) * 6.0) * f32::from_bits(0x3e2a_aaab)).s();
        h.tree.set_x(first, LEFT);
        h.tree.set_x(first, EDGE);
        let mut last = LEFT;
        let half = (r(gap) * 0.5).s();
        let half_side = (r(side) * 0.5).s();
        for i in 2..=11 {
            let button = Self::button(h, i);
            if split_screen {
                last = (r(side) + last + gap).s();
                h.tree.set_x(button, last);
                h.tree.set_y(button, EDGE);
                continue;
            }
            let edge = (r(last) + side).s();
            if i % 2 == 1 {
                last = (r(edge) + gap).s();
                h.tree.set_x(button, last);
                h.tree.set_y(button, EDGE);
            } else {
                h.tree.set_x(button, (r(edge) + half - half_side).s());
                h.tree.set_y(button, LOWER);
            }
        }
    }

    /// 0x4ad950
    fn show(&mut self, h: &mut Handle) {
        let split_screen = h.cx.flow.flow == SPLIT_SCREEN;
        Self::lay_out(h, split_screen);
        let modes = h.cx.career.content.modes.clone();
        let mut chosen = false;
        let mut count = 0;
        for mode in modes.iter().filter(|m| m.multiplayer || !split_screen) {
            count += 1;
            let button = Self::button(h, count);
            h.tree.set_drawable(button, true);
            h.tree[button].item = mode.id;
            h.tree[button].on_activate = Callback::Screen;
            h.tree[button].on_event = Callback::Screen;
            let picture = format!("GRAPHICS\\GAME\\COMMON\\MODEICON\\{}.PSD", mode.icon);
            let picture = h.tree.assets.textures.index(&picture);
            h.tree.set_texture_index(button, picture);
            let open = unlocked(h, Item::GameMode, mode.id as usize);
            if mode.id == self.mode || self.mode == 0 && open {
                self.set_focus(button, h);
                self.mode = mode.id;
                chosen = true;
            }
            let (normal, focused) = if open {
                (rgba(199, 255, 255, 255), rgba(255, 255, 124, 255))
            } else {
                (colours::DISABLED, rgba(128, 128, 64, 255))
            };
            h.tree.set_colour(button, normal);
            h.tree.set_highlighted_colour(button, focused);
        }
        if !chosen {
            let button = Self::button(h, 1);
            self.set_focus(button, h);
        }
        for i in count + 1..=11 {
            let button = Self::button(h, i);
            h.tree.set_drawable(button, false);
        }
        h.show_standard(0x1b9, true, true);
        if h.cx.flow.from_back {
            return;
        }
        let (flag, text, speech) = if split_screen {
            (4, 0x1c4, 0xbb)
        } else {
            (2, 0x1c3, 0xb0)
        };
        if h.cx.career.profile().is_none_or(|p| p.help_seen[flag] == 0) {
            let text = h.tree.texts.get(text).to_owned();
            h.open_message(&text, Buttons::One, true);
            h.speech(speech);
        }
    }

    /// 0x4adc40
    fn focus(&mut self, button: Object, h: &mut Handle) {
        let id = h.tree[button].item;
        let mode = h.cx.career.content.mode(id);
        let text = if unlocked(h, Item::GameMode, id as usize) {
            mode.description
        } else {
            mode.howto
        };
        let title = mode.text;
        for (name, text) in [("MODENAME", title), ("MODEDESC", text)] {
            let o = h.tree.get(name);
            h.tree.set_text_id(o, text);
        }
        self.mode = id;
        for name in ["MODENAME", "MODEDESC"] {
            let o = h.tree.get(name);
            h.tree.restart(o);
        }
    }

    /// 0x4adcd0
    fn accept(button: Object, h: &mut Handle) {
        h.tree.release(button);
        let id = h.tree[button].item;
        if !unlocked(h, Item::GameMode, id as usize) {
            h.ctl.accept_sound = Some(UiSound::Locked);
            return;
        }
        h.put_number(MODE, id);
        h.accept_transition();
        let speech = h.cx.career.content.mode(id).speech;
        h.speech(speech as u16);
    }
}

impl Screen for ModeSelect {
    fn file(&self) -> &'static str {
        "UI/CMODE.UI"
    }

    /// 0x4ad890
    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
        let (name, bar) = (h.tree.get("MODENAME"), h.tree.get("MENUBAR"));
        let x = h.tree.position_end(name, 0);
        h.tree.set_x(bar, x);
        let y = h.tree.position_end(name, 1);
        h.tree.set_y(bar, y);
        Self::lay_out(h, false);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Focus(o) => self.focus(o, h),
            Event::Activate(o) => Self::accept(o, h),
            // 0x51d650: the help box
            Event::Message(_) => {
                h.sounds.push(SoundEvent::SpeechStop);
                self.close_message(h);
            }
            _ => {}
        }
    }
}
