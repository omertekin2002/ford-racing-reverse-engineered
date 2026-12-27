//! SERVR.UI, module 0x4b (0x4d12f0 .. 0x4d15fc): INTERNET, the address of the host.

use crate::engine::{Event, Handle, Object, Screen};
use crate::{Module, NetAction};
use fr3_api::input::RawInput;

/// Module 0x4b.
#[derive(Debug, Default)]
pub struct Address {
    /// Address row, CONNECT and the box: 0x8db6e4, 0x8db6e8, 0x8db6e0.
    parts: Option<[Object; 3]>,
    /// 0x592168: the row that had the focus last.
    last: Option<Object>,
    /// 0x59216c: keys go to the box.
    typing: bool,
}

impl Address {
    /// 0x4d1440.
    fn activate(&mut self, h: &mut Handle, o: Object) {
        let Some([address, connect, text]) = self.parts else {
            return;
        };
        if o == text {
            // 0x4d1560
            if let Some(last) = self.last {
                self.set_focus(last, h);
            }
            self.typing = false;
            h.ctl.handles_back = false;
            return;
        }
        self.last = Some(o);
        if o == address {
            self.set_focus(text, h);
            self.typing = true;
            h.ctl.handles_back = true;
        } else if o == connect {
            self.typing = false;
            // 0x4a7a80: without the caret
            let typed = h
                .tree
                .find_from(text, "TEXT_OBJECT")
                .and_then(|o| h.tree[o].text.clone());
            let mut typed = typed.unwrap_or_default();
            typed.pop();
            if typed.is_empty() {
                h.tree.release(o);
            } else {
                h.network(NetAction::Address(typed));
                h.force(Module::NetQuickSearch);
            }
        }
    }
}

impl Screen for Address {
    fn file(&self) -> &'static str {
        "UI/SERVR.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let [address, connect] = ["SERVER_ADDRESS_BUTTON", "CONNECT_BUTTON"].map(|id| h.net_button(id));
        let text = h.tree.get("SERVER_ADDRESS_TEXTBOX");
        h.tree[text].on_activate = crate::engine::Callback::Screen;
        h.text_box_open(text);
        self.parts = Some([address, connect, text]);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4d13c0
            Event::Show => {
                let Some([address, ..]) = self.parts else { return };
                let o = *self.last.get_or_insert(address);
                self.set_focus(o, h);
                h.show_standard(0x477, true, true);
                self.set_focus(o, h);
                self.typing = false;
            }
            // 0x4d1420
            Event::Focus(o) | Event::Direction(o, _) => h.value_row(o, false, false, false),
            Event::Activate(o) => self.activate(h, o),
            // 0x4d15a0
            Event::Raw(RawInput::Char(c)) if self.typing => {
                let Some([.., text]) = self.parts else { return };
                match c {
                    '\u{8}' => h.text_box_delete(text),
                    '\r' | '\u{1b}' => {}
                    c => h.text_box_type(text, c.encode_utf8(&mut [0; 4])),
                }
            }
            _ => {}
        }
    }
}
