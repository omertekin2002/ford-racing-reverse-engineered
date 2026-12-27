//! The sliders of WHEEL.UI and CALIB.UI, which draw their scale themselves (0x4c9130 .. 0x4c9582, 0x4a91d0 .. 0x4a95a6).

use crate::engine::{Callback, Handle, Look, Object};
use fr3_base::{Real, r};

const SCALE: &str = "GRAPHICS\\GAME\\OPTIONS\\VOLBAR.PSD";
const BUTTON: &str = "GRAPHICS\\GAME\\OPTIONS\\VOLSLIDE.PSD";
/// 1/640 and 1/480 as the original's f32.
const PER_PIXEL: [f32; 2] = [f32::from_bits(0x3acc_cccd), f32::from_bits(0x3b08_8889)];

/// The parts of a slider.
#[derive(Clone, Copy, Debug)]
pub struct Slider {
    /// The whole scale.
    pub scale: Object,
    /// Its filled part.
    pub level: Object,
    /// The button.
    pub marker: Object,
}

/// 0x4c9450, 0x4c9490: width of a picture as a fraction of the window.
fn width(h: &Handle, name: &str) -> Real {
    let texture = h.texture(name);
    let size = h.tree.assets.textures.info(texture).size.unwrap_or_default();
    let screen = Real::int(h.tree.screen[0]).s();
    Real::int(size[0]) / screen * (r(screen) * PER_PIXEL[0])
}

impl Slider {
    /// The slider of a row, by the row's name.
    pub fn find(h: &mut Handle, name: &str) -> Self {
        let [scale, level, marker] =
            ["BACKGROUND", "LEVEL_BACKGROUND", "MARKER"].map(|part| h.tree.get(&format!("SLIDER_{part}_{name}")));
        for o in [scale, level] {
            h.tree[o].on_draw = Callback::Screen;
        }
        Self { scale, level, marker }
    }

    /// Width of a scale as a fraction of the window.
    pub fn scale_width(h: &Handle) -> Real {
        width(h, SCALE)
    }

    /// 0x4c9590, 0x4a9540: shows a value of 0..=10.
    pub fn set(&self, h: &mut Handle, value: i32) {
        let x = h.tree.start_fraction(self.scale, 0);
        let full = Self::scale_width(h).s();
        let half = width(h, BUTTON) * 0.5;
        let end = (Real::int(value) * (r(full) / 10.0) + x).s();
        let at = (r(end) - half).s();
        h.tree.set_x(self.marker, at);
        let start = h.tree.start_fraction(self.level, 0);
        h.tree.set_width(self.level, (r(at) - start).s());
    }

    /// 0x4c9320, 0x4a93d0: the picture of the scale in its own size. The object cuts it.
    pub fn draw(h: &mut Handle, o: Object) {
        let texture = h.texture(SCALE);
        let size = h.tree.assets.textures.info(texture).size.unwrap_or_default();
        let [x, y] = h.tree.position(o);
        let size = [0, 1].map(|a| (Real::int(h.tree.screen[a]) * PER_PIXEL[a] * Real::int(size[a])).s());
        let colour = h.tree[o].colour(Look::Normal);
        h.picture(texture, [x, y, (r(x) + size[0]).s(), (r(y) + size[1]).s()], colour);
    }
}
