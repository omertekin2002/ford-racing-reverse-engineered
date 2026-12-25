//! NTMEN.UI, module 0x21 (0x4bb3e0 .. 0x4bb80a).

use crate::Module;
use crate::engine::{Event, Handle, Object, Screen};

/// Item and text of BUTTON1 to BUTTON3 (0x4bb4a2).
const ROWS: [(i32, i32); 3] = [(0x29, 0x5af), (0x28, 0x5b0), (0x27, 0x376)];
const LAST: usize = ROWS.len() - 1;

/// Module 0x21.
#[derive(Debug)]
pub struct NetMenu {
    /// 0x591e00: the row that had the focus last.
    last: usize,
    rows: Vec<Object>,
}

impl Default for NetMenu {
    fn default() -> Self {
        Self {
            last: LAST,
            rows: Vec::new(),
        }
    }
}

impl Screen for NetMenu {
    fn file(&self) -> &'static str {
        "UI/NTMEN.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        h.net_hooks();
        for (i, (item, text)) in ROWS.into_iter().enumerate() {
            let o = h.net_button(&format!("BUTTON{}", i + 1));
            h.tree[o].item = item;
            h.tree.set_text_id(o, text);
            h.tree.set_drawable(o, true);
            self.rows.push(o);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4bb5d0
            Event::Show => {
                if std::mem::take(&mut h.ctl.network_menu_again) {
                    self.last = LAST;
                }
                self.set_focus(self.rows[self.last], h);
                h.show_standard(0xc3, true, true);
                h.ctl.handles_back = true;
            }
            Event::Hide => {
                if h.message_open() {
                    self.close_message(h);
                }
                h.ctl.handles_back = false;
            }
            // 0x4bb670
            Event::Focus(o) => {
                self.last = self.rows.iter().position(|&x| x == o).unwrap_or(self.last);
                let bar = h.tree.get("MENUBAR");
                h.move_bar(bar, o);
            }
            // 0x4bb7b0
            Event::Activate(o) => {
                let item = h.tree[o].item;
                h.put_number(item, item);
                h.done();
            }
            // 0x4bb7e0
            Event::Back => {
                h.force(Module::GameFlowMultiplayer);
                h.ctl.handles_back = false;
            }
            _ => {}
        }
    }
}
