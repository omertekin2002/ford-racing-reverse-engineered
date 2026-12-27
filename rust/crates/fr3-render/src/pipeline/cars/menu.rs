//! Models in menu pages (0x4a6830, 0x4ab480, 0x51a830; `render-cars.md` 13): a car or a trophy, on wish mirrored in the
//! floor with its shadow below it.

use std::sync::Arc;

use fr3_api::ui2d::{Argb, Layer, ModelView};

use super::model::CarModel;
use crate::pipeline::Files;
use crate::pipeline::gpu::{Frame, Gpu, Sampler, TexId};
use crate::pipeline::math::M4;
use crate::pipeline::model::ModelSet;
use crate::pipeline::object::{Lighting, Look, Object, ObjectQueue, Translucents};
use crate::pipeline::view::View;

/// Directory of the pictures that all models share.
const MISC: &str = "3DDATA/MISC";
/// Opacity of the mirrored model.
const MIRRORED: u8 = 0x20;
/// Models that stay loaded when others are shown.
const KEPT: usize = 4;

/// Loaded models and what is needed to draw them.
pub struct MenuModels {
    look: Look,
    misc: Option<Arc<ModelSet>>,
    /// LOD bias of the textures. A race changes it for good (0x51ac50), so models look sharper after the first one.
    lod_bias: f32,
    /// The one used last is at the end.
    models: Vec<Model>,
}

struct Model {
    set: String,
    shape: String,
    /// `None` when the files are missing.
    car: Option<CarModel>,
    shadow: Option<usize>,
    /// Its set is the `3DDATA/MISC` of the races, which stays.
    shared: bool,
}

impl Model {
    fn free(self, gpu: &mut Gpu) {
        if let (Some(car), false) = (self.car, self.shared) {
            free(gpu, &car.scene.set);
        }
    }
}

/// Releases the pictures and meshes of a set.
pub fn free(gpu: &mut Gpu, set: &ModelSet) {
    let ids: Vec<_> = set.textures.iter().filter_map(|t| t.id).collect();
    gpu.free_textures(&ids);
    gpu.free_mesh(set.buffers);
}

impl MenuModels {
    /// Compiles the shaders; models are loaded when they are drawn first.
    pub fn new(gpu: &mut Gpu) -> Self {
        Self {
            look: Look::new(gpu),
            misc: None,
            lod_bias: 0.0,
            models: Vec::new(),
        }
    }

    /// A race begins: releases all models and shares its set of pictures.
    pub fn race_begins(&mut self, gpu: &mut Gpu, misc: &Arc<ModelSet>) {
        self.misc = Some(misc.clone());
        self.lod_bias = -1.0;
        self.models.drain(..).for_each(|m| m.free(gpu));
    }

    /// The model of a view at the end of the list, loaded if it is not there yet.
    fn load(&mut self, gpu: &mut Gpu, files: &Files, view: &ModelView) {
        let known = |m: &Model| m.set == view.set && m.shape == view.shape;
        if let Some(at) = self.models.iter().position(known) {
            let model = self.models.remove(at);
            self.models.push(model);
            return;
        }
        while self.models.len() >= KEPT {
            self.models.remove(0).free(gpu);
        }
        let name = view.shape.to_ascii_uppercase();
        let directory = view.set.to_ascii_uppercase().replace('\\', "/");
        // The spray can belongs to the set that stays once a race has loaded it.
        let shared = directory == MISC && self.misc.is_some();
        let set = match &self.misc {
            Some(misc) if shared => Some(misc.clone()),
            _ => ModelSet::load(gpu, files, &directory).ok().map(Arc::new),
        };
        let shadow = set.as_ref().and_then(|s| s.shape(&format!("{name}_SHADOW")));
        let car = set.and_then(|set| {
            let shape = set.shape(&name)?;
            // 0x5b76b0: the pool of textures begins with those of MISC.
            let others = self.misc.as_ref().filter(|_| !shared).map_or(0, |m| m.textures.len());
            Some(CarModel::new(set, shape, Lighting::default(), (2 + others) % 8))
        });
        self.models.push(Model {
            set: view.set.clone(),
            shape: view.shape.clone(),
            car,
            shadow,
            shared,
        });
    }

    /// Draws a model over what is there. Depth is cleared before each of its parts, so each covers the one before.
    pub fn draw(&mut self, frame: &mut Frame<'_>, files: &Files, layer: Layer, model: &ModelView) {
        if self.misc.is_none() {
            self.misc = ModelSet::load(frame.gpu, files, MISC).ok().map(Arc::new);
        }
        self.load(frame.gpu, files, model);
        let environment = self.misc.as_ref().and_then(|m| m.texture("ENVIRO_3"));
        self.look.reflection = environment.unwrap_or((TexId::BLACK, Sampler::WRAP));
        let Some(Model {
            car: Some(car), shadow, ..
        }) = self.models.last()
        else {
            return;
        };
        let size = frame.size();
        let radians = |a: [f32; 3]| a.map(f32::to_radians);
        let [a, b, c] = radians(model.camera_rotation);
        let camera = M4::from_angles(a, b, c, model.camera);
        let view = View::menu(narrowed(layer, model, size), camera, model.hfov, self.lod_bias, size);

        let [a, b, c] = radians(model.rotation);
        let mut matrix = M4::from_angles(a + model.turn, b, c, model.translation);
        if model.centred {
            let [x0, x1, _, _, z0, z1] = car.scene.set.shapes[car.shape].first_box;
            let middle = [-(x0 + x1) * 0.5, 0.0, -(z0 + z1) * 0.5];
            matrix = M4::IDENTITY.at(middle).then(&matrix);
        }
        let light = light(model);
        let mut object = Object::new(&car.scene, car.shape, matrix);
        object.textures = car.livery(model.livery);
        object.nodes = Some(car.parts.still().into());
        object.light = Some(light);

        if model.reflection {
            let mut mirrored = object.clone();
            mirrored.matrix.0[1] = matrix.0[1].map(|x| -x);
            mirrored.mirrored = true;
            mirrored.opacity = Some(MIRRORED);
            self.draw_object(frame, &view, mirrored);
            if let Some(shadow) = *shadow {
                let mut below = Object::new(&car.scene, shadow, matrix);
                below.light = Some(Lighting {
                    direction: light.direction,
                    diffuse: [0.0, 0.0, 0.0, 1.0],
                    ambient: [0.0; 4],
                });
                self.draw_object(frame, &view, below);
            }
        }
        if model.opacity < 1.0 {
            object.opacity = Some((model.opacity * 255.0).round() as u8);
        }
        self.draw_object(frame, &view, object);
        frame.target(view.target);
    }

    /// 0x51a830
    fn draw_object(&self, frame: &mut Frame<'_>, view: &View, object: Object) {
        frame.target(view.target);
        frame.clear(None, true);
        view.begin(frame);
        let (mut queue, mut glass) = (ObjectQueue::default(), Translucents::default());
        queue.add(view, object);
        queue.draw(frame, view, &self.look, &mut glass, &mut |_| {});
        glass.draw(frame, view, &self.look);
    }
}

/// 0x436070, 0x436180: colours count by their bytes, alpha too: of the ambient colour it is the strength of reflections, of
/// the light the strength of highlights.
fn light(model: &ModelView) -> Lighting {
    let colour = |c: Argb, factor: f32| {
        let [a, r, g, b] = c.to_be_bytes().map(|x| f32::from(x) * (factor * (1.0 / 255.0)));
        [r, g, b, a]
    };
    let [ambient, diffuse] = model.light;
    let diffuse = colour(diffuse, 1.0);
    let [pitch, yaw] = model.light_direction.map(|a| -a.to_radians());
    let [x, y, z, _] = M4::from_angles(yaw, pitch, 0.0, [0.0; 3]).0[2];
    Lighting {
        direction: [x, y, z, diffuse[3]],
        diffuse,
        ambient: colour(ambient, model.ambient_factor),
    }
}

/// The area in pixels. On wide windows the plugin moves it to where it lies in a 4:3 picture (`addons-plugin.md` 2.1).
fn narrowed(layer: Layer, model: &ModelView, size: [u32; 2]) -> [f32; 4] {
    let [w, h] = size.map(|x| x as f32);
    let factor = 4.0 * h / (3.0 * w);
    let across = |x: f32| {
        if layer != Layer::Raw && factor < 0.999 {
            (x - w * 0.5) * factor + w * 0.5
        } else {
            x
        }
    };
    let r = model.rect;
    [across(r.x0), r.y0, across(r.x1), r.y1]
}
