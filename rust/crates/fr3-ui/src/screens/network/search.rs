//! NTSER.UI: a page that waits for the search, modules 0x25 and 0x27, or until the host has let this computer in, 0x29 (0x4cd1d0 .. 0x4cd7cc).

use crate::engine::{Animation, Buttons, Channel, Event, Handle, Screen, rgba};
use crate::{Module, NetAction};

/// CONNECTING TO GAME SESSION.
const CONNECTING: i32 = 0x553;

/// What it waits for (the SCREEN's draw callback).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Wait {
    #[default]
    None,
    /// 0x4cd690.
    Search,
    /// 0x4cd760.
    Host,
}

/// Modules 0x25, 0x27 and 0x29.
#[derive(Debug, Default)]
pub struct Search {
    wait: Wait,
}

impl Search {
    fn end(&mut self, h: &mut Handle) {
        h.ctl.handles_back = false;
        h.done();
    }

    fn say(&mut self, h: &mut Handle, text: i32) {
        self.wait = Wait::None;
        let text = h.net_word(text);
        h.open_message(&text, Buttons::One, true);
    }
}

impl Screen for Search {
    fn file(&self) -> &'static str {
        "UI/NTSER.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        h.net_hooks();
        h.net_button("SIGHN_GRAPHIC");
        let o = h.tree.get("SIGHN_GRAPHIC");
        h.tree[o].on_event = crate::engine::Callback::None;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4cd2b0
            Event::Show => {
                let search = h.module != Module::NetConnectingToServer;
                if search && h.cx.flow.online.search.is_some() {
                    h.network(NetAction::Search);
                }
                let text = if h.module == Module::NetOptiSearch {
                    0x3dd
                } else {
                    CONNECTING
                };
                let text = h.net_word(text);
                let o = h.tree.get("SEARCHING_TXT");
                h.tree.set_text(o, text);
                self.wait = if search { Wait::Search } else { Wait::Host };
                h.tree
                    .set_look_font_colour_end(o, crate::engine::Look::Normal, rgba(255, 249, 135, 255));
                h.tree.clock_mut(o, Channel::Colour).animation = Animation::from_number(2);
                let root = h.tree.root();
                h.tree.restart(root);
                // ESC does nothing: 0x4cd2a0
                h.ctl.handles_back = true;
                let sign = h.tree.get("SIGHN_GRAPHIC");
                self.set_focus(sign, h);
            }
            Event::Hide => {
                h.ctl.handles_back = false;
                if h.message_open() {
                    self.close_message(h);
                }
            }
            Event::Activate(_) => h.ctl.accept_sound = None,
            Event::Frame => match self.wait {
                Wait::None => {}
                Wait::Search => {
                    let found = match &h.cx.flow.online.search {
                        None => {
                            self.wait = Wait::None;
                            self.end(h);
                            return;
                        }
                        Some(s) => s.done.then_some(s.found.len()),
                    };
                    match found {
                        None => {}
                        Some(0) => self.say(h, 0x3df),
                        Some(_) => {
                            self.wait = Wait::None;
                            self.end(h);
                        }
                    }
                    h.loading_bar();
                }
                Wait::Host => {
                    let session = h.cx.flow.online.session.as_ref();
                    let (there, connected) = (session.is_some(), session.is_some_and(|s| s.connected));
                    if connected {
                        self.wait = Wait::None;
                        self.end(h);
                    }
                    if !there {
                        self.say(h, 0x590);
                    }
                    h.loading_bar();
                }
            },
            // 0x4cd740
            Event::Message(_) => {
                self.close_message(h);
                h.ctl.network_menu_again = true;
                self.end(h);
            }
            _ => {}
        }
    }
}
