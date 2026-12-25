//! START.UI, the title (0x4c35f0 .. 0x4c37d0, `ui-front.md` 1).

use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Animation, Callback, Channel, Event, Handle, InputMode, Look, Screen, rgba};
use fr3_api::sound::UiSound;
use fr3_input::Context;

/// `UI_MAIN_WELCOME`.
const WELCOME: u16 = 0x56;

/// Module 0x3e.
#[derive(Debug, Default)]
pub struct Start {
    /// 0x591f70: said at the first visit only.
    welcomed: bool,
}

impl Screen for Start {
    fn file(&self) -> &'static str {
        "UI/START.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
        let button = h.tree.get("BUTTON1");
        h.tree.set_text_id(button, 0x243);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        let button = h.tree.get("BUTTON1");
        match event {
            // 0x4c3680: this page has no enter animation
            Event::Show => {
                let t = &mut *h.tree;
                t.set_length(button, 1.0);
                t.clock_mut(button, Channel::Colour).animation = Animation::PingPong;
                t.set_look_font_colour_start(button, Look::Highlighted, rgba(98, 96, 86, 0));
                t.set_look_font_colour_end(button, Look::Highlighted, rgba(98, 96, 86, 255));
                t.clock_mut(button, Channel::Position).end = Callback::Screen;
                t.restart(button);
                self.set_focus(button, h);
                if !std::mem::replace(&mut self.welcomed, true) {
                    h.speech(WELCOME);
                }
                h.ctl.input = InputMode::EnterOnly;
                h.cx.input.set_context(Context::Title, None);
            }
            // 0x4c37a0, after the first second
            Event::AnimationEnd(..) => {
                h.tree.clock_mut(button, Channel::Position).end = Callback::None;
                h.tree
                    .set_look_font_colour_start(button, Look::Highlighted, rgba(98, 96, 86, 100));
            }
            // 0x4c3780
            Event::Activate(_) => {
                h.sound(UiSound::Accept);
                h.done();
            }
            _ => {}
        }
    }
}
