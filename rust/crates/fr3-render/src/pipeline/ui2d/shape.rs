//! Polygons of the 2D layer: cutting to the clip rectangle (0x41a940, 0x40f730) and the plugin's rule for screens wider than 4:3
//! (`addons-plugin.md` 2.2).

use fr3_api::ui2d::{Corner, Layer, Rect};
use fr3_base::r;

/// Below this ratio of a 4:3 picture's width to that of the window the plugin squeezes.
const NARROW: f32 = 0.999;

/// The window of the original and how much narrower the 2D layer is.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    /// Width and height in pixels.
    pub size: [f32; 2],
    /// Width of a 4:3 picture of this height as a part of the window's; 1 when nothing is squeezed.
    pub squeeze: f32,
}

impl Window {
    /// Of this size.
    pub fn new(size: [u32; 2]) -> Self {
        let [w, h] = size.map(|x| x as f32);
        let ratio = h * 4.0 / (w * 3.0);
        Self {
            size: [w, h],
            squeeze: if ratio < NARROW { ratio } else { 1.0 },
        }
    }

    /// Rule C: toward the middle of the window.
    pub fn squeezed(&self, x: f32) -> f32 {
        let middle = self.size[0] * 0.5;
        (x - middle) * self.squeeze + middle
    }

    /// Moves the corners of a polygon by the rule of its layer (P:cff0).
    pub fn fit(&self, layer: Layer, corners: &mut [Corner]) {
        if self.squeeze == 1.0 || layer == Layer::Raw || corners.is_empty() {
            return;
        }
        let [w, h] = self.size;
        let low = |f: fn(&Corner) -> f32| corners.iter().map(f).fold(f32::INFINITY, f32::min);
        let high = |f: fn(&Corner) -> f32| corners.iter().map(f).fold(f32::NEG_INFINITY, f32::max);
        let (left, right) = (low(|c| c.x), high(|c| c.x));
        let (top, bottom) = (low(|c| c.y), high(|c| c.y));
        let wide = left <= w * 0.005 && right >= w * 0.995;
        let tall = top <= h * 0.005 && bottom >= h * 0.995;
        // What fills the window is stretched; so is a bar of the HUD that goes from side to side.
        if wide && (tall || layer == Layer::Hud) {
            return;
        }
        if layer == Layer::Menu && (left < 0.0 || right > w) {
            cut_to_window(corners, [left, right], w);
        }
        for c in corners {
            c.x = self.squeezed(c.x);
        }
    }
}

/// An upright quad that reaches past the window is cut to it before it is squeezed; one that lies outside has no width left.
fn cut_to_window(corners: &mut [Corner], [left, right]: [f32; 2], w: f32) {
    let outside = right <= 0.0 || left >= w;
    let upright = left < right && corners.iter().all(|c| c.x == left || c.x == right);
    if !outside && !upright {
        return;
    }
    let u_at = |x: f32| corners.iter().rev().find(|c| c.x == x).map_or(0.0, |c| c.u);
    let (from, to) = (u_at(left), u_at(right));
    for c in corners {
        c.x = if outside { w * 0.5 } else { c.x.clamp(0.0, w) };
        if left < right {
            c.u = (c.x - left) * (to - from) / (right - left) + from;
        }
    }
}

/// Cuts a convex polygon to a rectangle: left, right, top, bottom, one after the other (0x40f730).
pub fn cut(corners: &[Corner], clip: Rect) -> Vec<Corner> {
    let mut polygon = corners.to_vec();
    for (axis, border, sign) in [
        (0, clip.x0, 1.0),
        (0, clip.x1, -1.0),
        (1, clip.y0, 1.0),
        (1, clip.y1, -1.0),
    ] {
        let at = |c: &Corner| if axis == 0 { c.x } else { c.y };
        let outside = |c: &Corner| ((r(at(c)) - border) * sign).s() < 0.0;
        if !polygon.iter().any(outside) {
            continue;
        }
        let mut kept = Vec::with_capacity(polygon.len() + 1);
        for (i, c) in polygon.iter().enumerate() {
            if !outside(c) {
                kept.push(*c);
            }
            let next = &polygon[(i + 1) % polygon.len()];
            if outside(c) != outside(next) {
                kept.push(crossing(c, next, axis, border));
            }
        }
        polygon = kept;
    }
    polygon
}

/// Where the line between two corners meets a border (0x40fb00 .. 0x40fe00). It is reckoned from the corner that lies farther along the border.
fn crossing(a: &Corner, b: &Corner, axis: usize, border: f32) -> Corner {
    let across = |c: &Corner| if axis == 0 { c.x } else { c.y };
    let along = |c: &Corner| if axis == 0 { c.y } else { c.x };
    let (from, to) = if along(a) > along(b) { (a, b) } else { (b, a) };
    let t = (r(border) - across(from)) / (r(across(from)) - across(to));
    let there = ((r(along(from)) - along(to)) * t + along(from)).s();
    let (x, y) = if axis == 0 { (border, there) } else { (there, border) };
    let t = r(t.s());
    let mix = |f: fn(&Corner) -> f32| ((r(f(from)) - f(to)) * t + f(from)).s();
    Corner {
        x,
        y,
        u: mix(|c| c.u),
        v: mix(|c| c.v),
    }
}
