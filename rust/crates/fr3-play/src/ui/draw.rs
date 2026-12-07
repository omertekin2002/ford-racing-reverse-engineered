//! Paints a screen's draw items as overlay quads, as TypeScript's `drawUiDrawItems` and `UiBatchBuilder` do: in
//! paint order, the `CLEAR 0` fill, then the graphic (tinted, flipped, cropped), then the text laid out in its box,
//! everything cut to the item's clip rect with its UVs cut to match. The menus stretch the 640×480 layout over the
//! whole window (`MENU_VIEWPORT = "fullscreen"`).

use std::collections::HashMap;

use fr3_formats::fonts::{FontAtlas, build_font_atlas};
use fr3_formats::text::{layout_text, lookup_glyph};
use fr3_formats::ui_script::js_round;
use fr3_render::{OverlayImage, OverlayQuad, OverlayTexture, Renderer};

use super::assets::UiAssets;
use super::runtime::{DrawItem, UI_VIRTUAL_HEIGHT, UI_VIRTUAL_WIDTH, UiRect};

struct Graphic {
    image: OverlayImage,
    stored: (u32, u32),
    logical: (u32, u32),
}

/// Screen-sized graphics (≥ 1024²) stay on the GPU only while a screen shows them (`isLargeUiTexture`).
fn is_large(stored: (u32, u32)) -> bool {
    u64::from(stored.0) * u64::from(stored.1) >= 1024 * 1024
}

/// The front end's GPU images and the quads of the frame being built.
#[derive(Default)]
pub struct UiPainter {
    graphics: HashMap<String, Option<Graphic>>,
    fonts: HashMap<usize, Option<(OverlayImage, FontAtlas)>>,
    pub quads: Vec<OverlayQuad>,
    width: f64,
    height: f64,
    clip: Option<UiRect>,
    /// Graphics painted that are not in the files yet (a big background whose pack has not come), until taken.
    pub missing: Vec<String>,
}

impl UiPainter {
    /// Starts a frame for a `width`×`height` window.
    pub fn begin(&mut self, width: u32, height: u32) {
        self.quads.clear();
        self.width = f64::from(width);
        self.height = f64::from(height);
        self.clip = None;
    }

    /// Frees the large graphics the current screen no longer shows.
    pub fn release_unused(&mut self, renderer: &mut Renderer, keep: &[String]) {
        let stale: Vec<String> = self
            .graphics
            .iter()
            .filter(|(key, g)| g.as_ref().is_some_and(|g| is_large(g.stored)) && !keep.contains(key))
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            if let Some(Some(g)) = self.graphics.remove(&key) {
                renderer.release_overlay_image(g.image);
            }
        }
    }

    /// Uploads every graphic in `keys` that is not on the GPU yet (before a screen's first frame).
    pub fn preload(&mut self, renderer: &mut Renderer, assets: &UiAssets, keys: &[String]) {
        for key in keys {
            self.graphic(renderer, assets, key);
        }
    }

    /// Forgets the graphics that were missing, so that they are looked up again (their pack has come).
    pub fn forget_missing(&mut self) {
        self.graphics.retain(|_, g| g.is_some());
    }

    fn graphic(&mut self, renderer: &mut Renderer, assets: &UiAssets, key: &str) -> Option<&Graphic> {
        if self.graphics.get(key).is_some_and(Option::is_none) && !self.missing.iter().any(|m| m == key) {
            self.missing.push(key.to_owned());
        }
        if !self.graphics.contains_key(key) {
            let graphic = assets.decode(key).map(|d| Graphic {
                image: renderer.upload_overlay_image(d.stored_width, d.stored_height, &d.rgba, false),
                stored: (d.stored_width, d.stored_height),
                logical: (d.logical_width, d.logical_height),
            });
            if graphic.is_none() && !self.missing.iter().any(|m| m == key) {
                self.missing.push(key.to_owned());
            }
            self.graphics.insert(key.to_owned(), graphic);
        }
        self.graphics.get(key).and_then(Option::as_ref)
    }

    fn font(&mut self, renderer: &mut Renderer, assets: &UiAssets, slot: usize) -> Option<(OverlayImage, &FontAtlas)> {
        self.fonts.entry(slot).or_insert_with(|| {
            let atlas = assets.fonts.get(slot).and_then(|f| build_font_atlas(f).ok());

            atlas.map(|a| (renderer.upload_overlay_image(a.width, a.height, &a.rgba, true), a))
        });
        self.fonts.get(&slot).and_then(Option::as_ref).map(|(i, a)| (*i, a))
    }

    /// The keys of large graphics painted since [`UiPainter::begin`]... kept across frames for `release_unused`.
    pub fn large_keys_in(&self, items: &[DrawItem]) -> Vec<String> {
        items
            .iter()
            .filter_map(|i| i.texture.as_ref())
            .map(|t| t.registered_key.clone())
            .filter(|k| {
                self.graphics
                    .get(k)
                    .and_then(Option::as_ref)
                    .is_some_and(|g| is_large(g.stored))
            })
            .collect()
    }

    /// One quad in normalized coordinates, cut to the clip with its UVs cut to match (`UiBatchBuilder.rect`).
    fn rect(&mut self, rect: UiRect, uv: [f64; 4], colour: [f64; 4], texture: OverlayTexture) {
        let UiRect { x, y, width, height } = rect;
        if !(width > 0.0 && height > 0.0) {
            return;
        }
        let (mut left, mut top, mut right, mut bottom) = (x, y, x + width, y + height);
        let mut uv = uv;
        if let Some(clip) = self.clip {
            left = x.max(clip.x);
            top = y.max(clip.y);
            right = (x + width).min(clip.x + clip.width);
            bottom = (y + height).min(clip.y + clip.height);
            if !(right > left && bottom > top) {
                return;
            }
            if left > x || top > y || right < x + width || bottom < y + height {
                let (s0, s1) = ((left - x) / width, (right - x) / width);
                let (t0, t1) = ((top - y) / height, (bottom - y) / height);
                let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
                let [u0, v0, u1, v1] = uv;
                uv = [lerp(u0, u1, s0), lerp(v0, v1, t0), lerp(u0, u1, s1), lerp(v0, v1, t1)];
            } else {
                (left, top, right, bottom) = (x, y, x + width, y + height);
            }
        }
        // Normalized coordinates go through f32 as TypeScript's vertex buffer does.
        let px = |v: f64, size: f64| f64::from(v as f32) * size;
        let (x0, y0) = (px(left, self.width), px(top, self.height));
        let (x1, y1) = (px(right, self.width), px(bottom, self.height));
        self.quads.push(OverlayQuad {
            x: x0 as f32,
            y: y0 as f32,
            width: (x1 - x0) as f32,
            height: (y1 - y0) as f32,
            uv: uv.map(|v| v as f32),
            colour: colour.map(|c| c as f32),
            texture,
        });
    }

    /// Paints draw items (`drawUiDrawItems`), each cut to its clip rect.
    pub fn paint(&mut self, renderer: &mut Renderer, assets: &UiAssets, items: &[DrawItem]) {
        for item in items {
            let clip = item.clip_rect;
            if !(clip.width > 0.0 && clip.height > 0.0) {
                continue;
            }
            self.clip = Some(clip);
            let colour = item.color.map(|c| c / 255.0);
            if item.fill {
                self.rect(item.rect, [0.0, 0.0, 1.0, 1.0], colour, OverlayTexture::None);
            }
            if let Some(target) = &item.texture
                && let Some(g) = self.graphic(renderer, assets, &target.registered_key)
            {
                let (image, stored, logical) = (g.image, g.stored, g.logical);
                let su = f64::from(logical.0) / f64::from(stored.0.max(1));
                let sv = f64::from(logical.1) / f64::from(stored.1.max(1));
                let [c0, d0, c1, d1] = item.uv_rect.unwrap_or([0.0, 0.0, 1.0, 1.0]);
                let [flip_x, flip_y] = item.flip;
                let uv = [
                    if flip_x { c1 } else { c0 } * su,
                    if flip_y { d1 } else { d0 } * sv,
                    if flip_x { c0 } else { c1 } * su,
                    if flip_y { d0 } else { d1 } * sv,
                ];
                self.rect(item.graphic_rect, uv, colour, OverlayTexture::Image(image));
            }
            if let Some(text) = &item.text {
                self.text(
                    renderer,
                    assets,
                    item.text_rect,
                    item.font,
                    text,
                    item.text_justify,
                    item.word_wrap,
                    item.text_color.map(|c| c / 255.0),
                );
            }
        }
        self.clip = None;
    }

    /// Text in a box (`UiBatchBuilder.text`, scale 1, no shadow): each glyph's top left snapped to the window's pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        renderer: &mut Renderer,
        assets: &UiAssets,
        rect: UiRect,
        slot: usize,
        content: &str,
        justify: f64,
        word_wrap: bool,
        colour: [f64; 4],
    ) {
        if self.width <= 0.0 || self.height <= 0.0 {
            return;
        }
        let Some(font) = assets.fonts.get(slot) else { return };
        let (canvas_w, canvas_h) = (self.width, self.height);
        let Some((image, atlas)) = self.font(renderer, assets, slot) else {
            return;
        };
        let units: Vec<u16> = content.replace("\r\n", "|").replace('\n', "|").encode_utf16().collect();
        let lines = layout_text(
            font,
            &units,
            rect.width * UI_VIRTUAL_WIDTH,
            rect.height * UI_VIRTUAL_HEIGHT,
            justify,
            word_wrap,
            1.0,
        );
        let mut glyphs: Vec<(UiRect, [f64; 4])> = Vec::new();
        for line in &lines {
            let mut x = line.x;
            let mut previous: Option<u32> = None;
            for &unit in &line.text {
                let code = if unit == 0x7e { 0x20 } else { unit };
                let Some(glyph) = lookup_glyph(font, code) else {
                    continue;
                };
                if let Some(p) = previous {
                    let key = ((p << 16) | glyph.code_point) as i32;
                    x += f64::from(font.kerning_map.get(&key).copied().unwrap_or(0));
                }
                if let Some(m) = atlas.glyphs.get(&glyph.code_point)
                    && !glyph.coverage.is_empty()
                    && glyph.width > 0
                    && glyph.height > 0
                {
                    let left = rect.x + (x + f64::from(glyph.left_bearing)) / UI_VIRTUAL_WIDTH;
                    let top = rect.y + line.y / UI_VIRTUAL_HEIGHT;
                    glyphs.push((
                        UiRect {
                            x: js_round(left * canvas_w) / canvas_w,
                            y: js_round(top * canvas_h) / canvas_h,
                            width: f64::from(glyph.width) / UI_VIRTUAL_WIDTH,
                            height: f64::from(glyph.height) / UI_VIRTUAL_HEIGHT,
                        },
                        [m.u0, m.v0, m.u1, m.v1],
                    ));
                }
                x += glyph.advance as f64;
                previous = Some(glyph.code_point);
            }
        }
        for (r, uv) in glyphs {
            self.rect(r, uv, colour, OverlayTexture::Image(image));
        }
    }
}
