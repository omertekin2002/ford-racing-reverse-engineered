//! NTGSE.UI, module 0x26 (0x4cde60 .. 0x4ce530): what LAN SEARCH looks for. The page answers itself when it opens, so it is seen for one picture.

use super::text;
use crate::engine::{Event, Handle, Screen};

/// The rows (0x592120), and whether the page has them.
const ROWS: [(&str, bool); 6] = [
    ("CARTYPE", true),
    ("TRACKTYPE", true),
    ("COLLISION", true),
    ("LAPS", false),
    ("PUBLICSLOTS", false),
    ("PRIVATESLOTS", false),
];
const START_Y: f32 = f32::from_bits(0x3f0a_c669);

/// Module 0x26.
#[derive(Debug)]
pub struct Filter;

impl Screen for Filter {
    fn file(&self) -> &'static str {
        "UI/NTGSE.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        for (id, _) in ROWS {
            h.net_button(id);
        }
        h.net_button("START_BUTTON");
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4ce0e0
            Event::Show => {
                let picture = h.tree.assets.textures.index("GRAPHICS\\GAME\\BKGNDS\\NET\\NTSEA.PSD");
                let root = h.tree.root();
                h.tree.set_texture_index(root, picture);
                for (id, shown) in ROWS {
                    let [row, value] = [id.to_owned(), format!("{id}NUMBER")].map(|id| h.tree.get(&id));
                    h.tree.set_drawable(row, shown);
                    h.tree.set_drawable(value, shown);
                    if shown {
                        let word = h.net_word(if id == "COLLISION" { 0xcc } else { text::ANY });
                        h.tree.set_text(value, word);
                        h.tree[value].item = -1;
                    }
                }
                let start = h.tree.get("START_BUTTON");
                h.tree.set_y_start(start, START_Y);
                h.tree.set_y_end(start, START_Y);
                h.tree.set_text_id(start, 0x377);
                h.show_standard(0x390, true, true);
                self.set_focus(start, h);
                // 0x4cdf60: every class, every track, collisions or not
                h.done();
            }
            // 0x4cdef0
            Event::Focus(o) => h.value_row(o, false, false, false),
            _ => {}
        }
    }
}
