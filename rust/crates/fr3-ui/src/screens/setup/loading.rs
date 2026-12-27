//! The loading screen (0x4b7330 .. 0x4b76f6, `ui-race-setup.md` 8): modules 0x19 before the demo and 0x1a before a race.

use crate::engine::tree::Callback;
use crate::engine::{Event, Handle, Screen, rgba};
use fr3_api::ui2d::{Layer, Prim, UNSCALED};
use fr3_base::{Real, r};

/// Edges of the text, fractions of the window.
const RIGHT: f32 = f32::from_bits(0x3f72_ccc4);
const TOP: f32 = f32::from_bits(0x3f5b_22d1);
/// Font of the text.
const FONT: i32 = 2;

/// Modules 0x19 and 0x1a.
#[derive(Debug, Default)]
pub struct Loading;

impl Loading {
    /// 0x4b7400. It also draws nine parts of a bar behind the picture's own ones; their colours are such that no pixel changes.
    fn draw(h: &mut Handle) {
        let picture = h.texture("GRAPHICS\\LOADING\\LOAD.PSD");
        let [w, height] = h.tree.screen.map(|v| v as f32);
        h.picture(picture, [0.0, 0.0, w, height], rgba(255, 255, 255, 255));
        let screen = h.tree.screen;
        let text = h.tree.texts.get(0x2b3).to_owned();
        let width = r(h.tree.assets.fonts.text_width(FONT, &text, screen)) / Real::int(screen[0]);
        let x = (r((r(RIGHT) - width).s()) * Real::int(screen[0])).s();
        let y = (r(TOP) * Real::int(screen[1])).s();
        // 0x41f1b8: unlike the text of an object, which has a scale, this one starts at a whole pixel
        let [x, y] = [x, y].map(|v| r(v).to_i32() as f32);
        h.send_clip();
        h.out.push(
            Layer::Menu,
            Prim::Text {
                text,
                x,
                y,
                font: FONT as u8,
                style: 0,
                colour: rgba(98, 96, 86, 255),
                scale: 1.0,
                about: UNSCALED,
            },
        );
    }
}

impl Screen for Loading {
    fn file(&self) -> &'static str {
        ""
    }

    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].on_draw = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        if let Event::Draw(_) = event {
            Self::draw(h);
        }
    }
}
