//! Drawing of the queue (0x52d300, `hud.md` 9.1).

use super::Names;
use super::paint::Painter;
use fr3_api::ui2d::Argb;
use fr3_base::{Real, r};
use fr3_sim::World;
use fr3_sim::overlay::panel_scale;
use fr3_sim::world::overlay::{Step, StepContent};

/// Length of a fade, s.
const FADE: f32 = 0.1;
/// Font of the lines of a banner.
const BANNER_FONT: u8 = 2;

/// 0x52d2a0: first the pictures, then the texts, over all views.
pub(super) fn draw(p: &mut Painter, w: &World, names: &Names) {
    for step in w
        .overlay
        .pictures
        .iter()
        .chain(&w.overlay.texts)
        .filter_map(|i| i.front())
    {
        draw_step(p, w, names, step);
    }
}

fn draw_step(p: &mut Painter, w: &World, names: &Names, step: &Step) {
    let (inverse, gone) = (Real::ONE / step.duration, r(step.duration) - step.left);
    let progress = (gone * inverse).s();
    let rest = (inverse * step.left).s();
    let colour = tint(step, gone.s());
    let mut at = step.position;
    for (at, slide) in at.iter_mut().zip(step.slide) {
        if slide != 0.0 {
            *at = (r(rest) * slide + *at).s();
        }
    }
    let [x, dx, y, dy] = step.scale;
    let grown = |from: f32, change: f32| (r(change) * progress + from).s();
    match &step.content {
        StepContent::Picture(name) => {
            let fit = if step.behind.is_empty() {
                1.0
            } else {
                let width = |line| p.text_width(BANNER_FONT, &names.words(w, line));
                let widest = step.behind.iter().map(width).fold(0.0, f32::max);
                panel_scale(widest, p.size(name)[0])
            };
            // the original keeps start and change with the factor in them; the start and the change are 0, 1 or -1 when there is one
            let x = grown((r(x) * fit).s(), (r(dx) * fit).s());
            p.scaled_picture(name, at, step.alignment, colour, Some([x, grown(y, dy)]));
        }
        StepContent::Text { text, font } => {
            let scale = step.scaled.then(|| grown(x, dx).max(grown(y, dy)));
            p.draw_text(&names.words(w, text), at, *font, step.alignment, colour, scale);
        }
    }
}

/// Colour of a step that has run for `gone` seconds. A fade takes the alpha of the step's own colour, also while it flashes.
fn tint(step: &Step, gone: f32) -> Argb {
    let colour = match step.flash {
        Some([odd, even]) => {
            if (r(step.left) * 10.0f32).to_i32() % 2 != 0 {
                odd
            } else {
                even
            }
        }
        None => step.colour,
    };
    let part = if gone <= FADE && step.fade[0] {
        gone
    } else if step.left <= FADE && step.fade[1] {
        step.left
    } else {
        return colour;
    };
    let alpha = (Real::int((step.colour >> 24) as i32) * (r(part) / FADE)).s();
    colour & 0x00ff_ffff | (r(alpha).to_i32() as u32 & 0xff) << 24
}
