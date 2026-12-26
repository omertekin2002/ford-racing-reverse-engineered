//! 3D models in an AREA (`ui_3d.c`, `ui-engine.md` 12). The engine only describes the view; the renderer loads and draws.

use super::handle::Handle;
use super::loader::{MODEL_SET, Request};
use super::tree::{Callback, Object, rgba};
use fr3_api::ui2d::{Argb, Layer, ModelView, Prim, Rect};
use fr3_base::{Real, r};

/// 0x3f91361e: 65 degrees.
pub(crate) const HFOV: f32 = f32::from_bits(0x3f91_361e);
/// Factor of the ambient colour of an area.
const AMBIENT: f32 = 0.7;

/// Model, pose and light of an area (0x4a6410, 0x180 bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct View3d {
    /// +0.
    pub area: Object,
    /// Directory of the model set, +c8.
    set: String,
    /// Shape name, +48. Empty: nothing is drawn.
    shape: String,
    /// The files of the set, +4; `None` for one that is always there (+15c).
    files: Option<Request>,
    /// +10: the object of the model.
    made: bool,
    /// Livery of a car, +148, +154.
    pub livery: Option<u8>,
    /// +18.
    pub translation: [f32; 3],
    /// Degrees, +24.
    pub rotation: [f32; 3],
    /// +30.
    pub camera: [f32; 3],
    /// Degrees, +3c.
    pub camera_rotation: [f32; 3],
    /// Ambient colour, +160; it counts 0.7.
    pub ambient: Argb,
    /// +164.
    pub light: Argb,
    /// Pitch, +174, and yaw, +178, of the light in degrees.
    pub light_direction: [f32; 2],
    /// 0..=255, +16c; counts only when `blended`, +168.
    pub opacity: u8,
    /// +168.
    pub blended: bool,
    /// Mirrored copy and shadow, +170.
    pub reflection: bool,
    /// +17c: the middle of the shape's box (x and z) stands at `translation`.
    pub centred: bool,
    /// +150: the screen gets [`super::Event::ViewDrawn`] after each drawing.
    pub notify: bool,
}

impl View3d {
    /// The defaults of 0x4a6410 and 0x4a6c30.
    pub fn new(area: Object) -> Self {
        Self {
            area,
            set: String::new(),
            shape: String::new(),
            files: None,
            made: false,
            livery: None,
            translation: [0.0; 3],
            rotation: [0.0; 3],
            camera: [0.0; 3],
            camera_rotation: [0.0; 3],
            ambient: rgba(0x80, 0x80, 0x8c, 0xff),
            light: rgba(0xc0, 0xc0, 0xc0, 0xff),
            light_direction: [85.0, 30.0],
            opacity: 255,
            blended: false,
            reflection: true,
            centred: true,
            notify: false,
        }
    }

    /// The name of the model that is there, for the tests.
    #[cfg(test)]
    pub(crate) fn model(&self) -> Option<&str> {
        self.made.then_some(&self.shape)
    }
}

impl Handle<'_, '_> {
    /// 0x4a6410: gives an area a view, or puts its view back to the defaults (0x4a6c30).
    pub fn attach_view(&mut self, area: Object) -> &mut View3d {
        let views = &mut self.ctl.views;
        let known = usize::try_from(self.tree[area].user - 1)
            .ok()
            .filter(|&i| i < views.len());
        let i = known.unwrap_or(views.len());
        if i == views.len() {
            views.push(View3d::new(area));
        } else {
            if let Some(files) = views[i].files {
                self.ctl.loader.cancel(files);
            }
            views[i] = View3d::new(area);
        }
        self.tree[area].user = i as i32 + 1;
        self.tree[area].on_draw = Callback::View3d;
        &mut views[i]
    }

    /// The view of an area.
    ///
    /// # Panics
    /// When the area has none.
    pub fn view(&mut self, area: Object) -> &mut View3d {
        &mut self.ctl.views[self.tree[area].user as usize - 1]
    }

    /// 0x4a6d70, 0x4a65a0: gives a view another model, whose files are read in the background. Returns whether it is another one.
    pub fn load_view(&mut self, area: Object, set: String, shape: &str) -> bool {
        if self.view(area).shape == shape {
            return false;
        }
        if let Some(files) = self.view(area).files {
            self.ctl.loader.cancel(files);
        }
        let files = Some(self.ctl.loader.request(MODEL_SET));
        let v = self.view(area);
        (v.set, v.shape, v.files, v.made) = (set, shape.into(), files, false);
        true
    }

    /// 0x4a6db8: a model of the set that is always there.
    pub fn show_view(&mut self, area: Object, set: &str, shape: &str) {
        let v = self.view(area);
        (v.set, v.shape, v.files) = (set.into(), shape.into(), None);
    }

    /// 0x4a6be0. The pass that finds the files makes the object; the next one draws it. Returns whether the screen wants to hear of the drawing
    /// (0x4a6bbf).
    pub(super) fn view_pass(&mut self, area: Object) -> bool {
        let v = self.view(area);
        if v.made {
            return self.draw_view(area);
        }
        let (named, files) = (!v.shape.is_empty(), v.files);
        self.view(area).made = named && files.is_none_or(|f| self.ctl.loader.is_loaded(f));
        false
    }

    /// 0x4a6830, 0x4a4190: asks the renderer for the picture of an area. x and y are limited to the window, the size is
    /// not.
    fn draw_view(&mut self, area: Object) -> bool {
        let v = self.view(area).clone();
        let at = [0, 1].map(|a| self.tree.start_fraction(area, a));
        let size = [0, 1].map(|a| self.tree.size_fraction(area, a));
        let far = [0, 1].map(|a| (r(at[a]) + size[a]).s());
        let near = at.map(|v| v.clamp(0.0, 1.0));
        let pixels = |v: f32, axis: usize| (Real::int(self.tree.screen[axis]) * v).s();
        let rect = Rect {
            x0: pixels(near[0], 0),
            y0: pixels(near[1], 1),
            x1: pixels(far[0], 0),
            y1: pixels(far[1], 1),
        };
        let view = ModelView {
            rect,
            set: v.set,
            shape: v.shape,
            livery: v.livery.unwrap_or(0),
            translation: v.translation,
            rotation: v.rotation,
            turn: 0.0,
            camera: v.camera,
            camera_rotation: v.camera_rotation,
            hfov: HFOV,
            light: [v.ambient, v.light],
            ambient_factor: AMBIENT,
            light_direction: v.light_direction,
            opacity: if v.blended { f32::from(v.opacity) / 255.0 } else { 1.0 },
            reflection: v.reflection,
            centred: v.centred,
        };
        self.out.push(Layer::Menu, Prim::Model(Box::new(view)));
        v.notify
    }
}
