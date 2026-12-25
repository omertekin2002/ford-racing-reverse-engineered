//! Cars: moving parts, liveries, light, opacity, detail levels, shadows, lamps; the models of the menu pages
//! (`render-cars.md`). The surfaces themselves are drawn by [`super::object`].
//!
//! | file | what |
//! |---|---|
//! | this file | cars of a race: lists of the views (0x5154c0), detail levels (0x515390), opacity (0x5152f0) |
//! | [`parts`] | nodes that move: hubs, wheels, suspension, lamps, flames, spoiler |
//! | [`model`] | a car model and its liveries |
//! | [`shadow`] | shadow pictures and their drawing on the ground |
//! | [`lamps`] | flares of lamps |
//! | [`menu`] | models in menu pages, with their reflection in the floor |

pub mod lamps;
pub mod menu;
pub mod model;
pub mod parts;
pub mod shadow;

use std::sync::Arc;

use fr3_api::draw::{CarDraw, CarLight};
use fr3_api::ui2d::{Layer, Prim};
use fr3_formats::data;

use super::gpu::{Frame, Gpu, TexId};
use super::math::M4;
use super::model::ModelSet;
use super::object::{Lighting, Object, ObjectQueue};
use super::view::View;
use super::world::World;
use super::world::flares::Flare;
use super::{Files, Passes, Race, RaceView};
use lamps::Lamps;
use menu::MenuModels;
use model::CarModel;
use parts::Axles;
use shadow::{Caster, Shadows};

/// Cars that get detail level 0, 1, 2, 3 in a main view, nearest first (view +0x228).
const BUDGET: [usize; 4] = [2, 2, 2, 6];

/// The passes of this part.
pub struct Cars {
    shadows: Shadows,
    menus: MenuModels,
    race: Option<Loaded>,
}

/// Creates the part, see [`super::OriginalRenderer::new`].
pub fn passes(gpu: &mut Gpu, _files: &Files) -> Box<dyn Passes> {
    Box::new(Cars {
        shadows: Shadows::new(gpu),
        menus: MenuModels::new(gpu),
        race: None,
    })
}

/// A car of the race, by grid index.
struct Entrant {
    /// Its model in [`Loaded::models`].
    model: usize,
    axles: Axles,
}

struct Loaded {
    models: Vec<(CarModel, Lamps)>,
    entrants: Vec<Entrant>,
    /// CAR_HEADLIGHTS_REQUIRED_FLAG of the track.
    headlights: bool,
    /// `SHADOW` of `3DDATA/MISC`.
    blob: Option<TexId>,
    /// The cars of this frame.
    cars: Vec<Slot>,
    /// The list of each view.
    views: Vec<Vec<Listed>>,
}

/// A car in the picture (0x8f4680).
struct Slot {
    /// Ready to queue, but for the opacity and the detail level.
    object: Object,
    light: Lighting,
    /// Opacity byte in each view.
    opacity: [Option<u8>; 2],
    height: f32,
    /// Its shadow picture (+0x128).
    picture: Option<usize>,
    /// Model and brake light of a car; a ghost has no flares.
    lamps: Option<(usize, u8, f32)>,
}

/// A car in the list of a view.
struct Listed {
    slot: usize,
    level: usize,
}

/// 0x515592: where a car goes into a list that runs from near to far. The search begins at the car that came last, so equal depths can stand in
/// either order.
fn place(list: &[(f32, usize)], last: usize, z: f32) -> usize {
    match list.get(last) {
        Some((other, _)) if z <= *other => list[..last]
            .iter()
            .rposition(|(near, _)| *near < z)
            .map_or(0, |i| i + 1),
        _ => {
            let farther = list.iter().skip(last + 1).position(|(far, _)| z < *far);
            farther.map_or(list.len(), |i| last + 1 + i)
        }
    }
}

/// 0x5152f0: the opacity byte; `None` for a solid car.
fn opacity_byte(opacity: f32) -> Option<u8> {
    (opacity < 1.0).then(|| (f64::from(opacity) * 255.0) as u8)
}

fn lighting(light: &CarLight) -> Lighting {
    let four = |v: &fr3_base::Vec4| [v.x, v.y, v.z, v.w];
    Lighting {
        direction: four(&light.direction),
        diffuse: four(&light.diffuse),
        ambient: four(&light.ambient),
    }
}

impl Loaded {
    fn new(
        gpu: &mut Gpu,
        files: &Files,
        world: &World,
        misc: &Arc<ModelSet>,
        cars: &[(String, u8)],
    ) -> Result<Self, String> {
        let text = |path: &str| files(path);
        let databases = data::cars::Databases::load(&text).map_err(|e| e.to_string())?;
        let tracks = data::tracks::tracks(&text).map_err(|e| e.to_string())?;
        let track = tracks.iter().find(|t| t.name.eq_ignore_ascii_case(&world.name));
        let mut entrants = Vec::new();
        let mut folders: Vec<String> = Vec::new();
        let mut wanted = Vec::new();
        for (name, _) in cars {
            let car = databases.car(name).ok_or_else(|| format!("no car {name}"))?;
            let setup = car.setup.map(|s| &databases.setups[s.i()]);
            let axles = Axles {
                spacing: setup.map_or([0.0; 2], |s| s.wheel_spacing),
                radius: car.tyres.map(|t| t.map_or(0.0, |t| databases.tyres[t.i()].radius)),
            };
            let folder = databases.shape(car).to_ascii_uppercase();
            if !folders.contains(&folder) {
                folders.push(folder.clone());
            }
            wanted.push((folder, axles));
        }
        // Each model is loaded once, in the order of the names; this decides which texture lies where in the pool.
        folders.sort();
        let mut first_slot = world.scene().first_slot + world.scene().set.textures.len();
        let mut models = Vec::new();
        for folder in &folders {
            let set = Arc::new(ModelSet::load(gpu, files, &format!("3DDATA/CARS/{folder}"))?);
            let shape = set.shape(folder).ok_or_else(|| format!("{folder} has no main shape"))?;
            let lamps = Lamps::new(&set, shape);
            let textures = set.textures.len();
            let model = CarModel::new(set, shape, world.lights.sun, first_slot % 8);
            models.push((model, lamps));
            first_slot += textures;
        }
        for (folder, axles) in wanted {
            let model = folders.iter().position(|f| *f == folder).expect("pushed above");
            entrants.push(Entrant { model, axles });
        }
        Ok(Self {
            models,
            entrants,
            headlights: track.is_some_and(|t| t.headlights != 0),
            blob: misc.texture("SHADOW").map(|t| t.0),
            cars: Vec::new(),
            views: Vec::new(),
        })
    }

    fn slot(&self, race: &Race<'_>, draw: &CarDraw) -> Option<Slot> {
        let entrant = self.entrants.get(usize::from(draw.car))?;
        let (model, _) = &self.models[entrant.model];
        let effects = &race.draw.effects;
        let light = if draw.ghost {
            let own = effects.ghost_lights.iter().find(|(car, _)| *car == draw.car);
            own.and_then(|(_, light)| light.as_ref())
        } else {
            effects.car_lights.get(usize::from(draw.car)).and_then(Option::as_ref)
        };
        let light = light.map(lighting);
        let mut object = Object::new(&model.scene, model.shape, M4::from(&draw.matrix));
        object.light = light;
        object.textures = model.livery(draw.livery);
        object.nodes = Some(model.parts.pose(draw, &entrant.axles, self.headlights).into());
        Some(Slot {
            object,
            light: light.unwrap_or(race.world.lights.sun),
            opacity: draw.opacity.map(opacity_byte),
            height: draw.height,
            picture: None,
            lamps: (!draw.ghost).then_some((entrant.model, draw.car, draw.brake_flare)),
        })
    }

    /// 0x5154c0 and 0x515390: the cars that a view shows, its own first, then by depth; and their detail levels.
    fn list(&self, race: &Race<'_>, view: &RaceView) -> Vec<Listed> {
        let state = &race.draw.views[view.index];
        let mut own = None;
        let mut others: Vec<(f32, usize)> = Vec::new();
        let mut last = 0;
        for (slot, (car, draw)) in self.cars.iter().zip(&race.draw.cars).enumerate() {
            let mine = !draw.ghost && draw.car == state.car;
            if mine && state.hide_own_car {
                continue;
            }
            let centre = view.main.to_view(car.object.matrix.position());
            let shape = &car.object.scene.set.shapes[car.object.shape];
            if !view.main.sees(centre, shape.radius) {
                continue;
            }
            if mine {
                own = Some(slot);
            } else {
                last = place(&others, last, centre[2]);
                others.insert(last, (centre[2], slot));
            }
        }
        let mut budget = BUDGET;
        own.into_iter()
            .chain(others.into_iter().map(|(_, slot)| slot))
            .map(|slot| {
                let level = budget.iter().position(|left| *left > 0);
                if let Some(level) = level {
                    budget[level] -= 1;
                }
                let level = level.unwrap_or(0);
                Listed { slot, level }
            })
            .collect()
    }

    /// 0x51ab30: gives the first cars of each view a shadow picture.
    fn assign_pictures(&mut self) {
        let each = if self.views.len() < 2 { 4 } else { 2 };
        let mut first = 0;
        for list in &self.views {
            let mut next = first;
            for listed in list {
                if next >= first + each {
                    break;
                }
                let picture = &mut self.cars[listed.slot].picture;
                if picture.is_none() {
                    *picture = Some(next);
                    next += 1;
                }
            }
            first = next;
        }
    }
}

impl Slot {
    /// 0x515c50 gives the objects the opacity for player 1's view and then for player 2's, even if there is none. The
    /// shadows of all views are drawn with that.
    fn caster(&self) -> Caster<'_> {
        Caster {
            object: &self.object,
            light: self.light,
            fade: shadow::fade(self.height, self.opacity[1]),
            picture: self.picture,
        }
    }
}

impl Passes for Cars {
    fn load_race(
        &mut self,
        gpu: &mut Gpu,
        files: &Files,
        world: &World,
        misc: &Arc<ModelSet>,
        cars: &[(String, u8)],
    ) -> Result<(), String> {
        self.menus.race_begins(gpu, misc);
        self.race = Some(Loaded::new(gpu, files, world, misc, cars)?);
        Ok(())
    }

    fn unload_race(&mut self, gpu: &mut Gpu) {
        for (model, _) in self.race.take().into_iter().flat_map(|r| r.models) {
            menu::free(gpu, &model.scene.set);
        }
    }

    fn begin(&mut self, race: Race<'_>, views: &[RaceView]) {
        let Some(loaded) = &mut self.race else { return };
        let cars = &race.draw.cars;
        // A car whose model was not loaded would shift the others.
        loaded.cars = cars.iter().filter_map(|car| loaded.slot(&race, car)).collect();
        if loaded.cars.len() != cars.len() {
            loaded.cars.clear();
        }
        loaded.views = views.iter().map(|v| loaded.list(&race, v)).collect();
        loaded.assign_pictures();
    }

    fn shadow_pictures(&mut self, frame: &mut Frame<'_>, race: Race<'_>, _views: &[RaceView]) {
        let Some(loaded) = &self.race else { return };
        let [x, y, z, _] = race.world.lights.sun.direction;
        for car in &loaded.cars {
            self.shadows.draw_picture(frame, &car.caster(), [x, y, z]);
        }
    }

    fn ground_shadows(
        &mut self,
        frame: &mut Frame<'_>,
        race: Race<'_>,
        view: &View,
        player: usize,
        sectors: &[Object],
    ) {
        let Some(loaded) = &self.race else { return };
        let Some(list) = loaded.views.get(player) else { return };
        let casters: Vec<_> = list.iter().map(|l| loaded.cars[l.slot].caster()).collect();
        let grid = race.world.grid();
        self.shadows
            .draw_ground(frame, view, grid, sectors, &casters, loaded.blob);
    }

    fn queue_cars(&mut self, _race: Race<'_>, view: &View, player: usize, queue: &mut ObjectQueue) {
        let Some(loaded) = &self.race else { return };
        for listed in loaded.views.get(player).into_iter().flatten() {
            let slot = &loaded.cars[listed.slot];
            let mut object = slot.object.clone();
            object.level = listed.level;
            object.opacity = slot.opacity[player.min(1)];
            queue.add(view, object);
        }
    }

    fn flares(&mut self, race: Race<'_>, _view: &View, player: usize, flares: &mut Vec<Flare>) {
        let Some(loaded) = &self.race else { return };
        let mut shown: Vec<_> = loaded.views.get(player).into_iter().flatten().map(|l| l.slot).collect();
        shown.sort_unstable();
        for slot in shown {
            let slot = &loaded.cars[slot];
            if let Some((model, car, brake)) = slot.lamps {
                let lamps = &loaded.models[model].1;
                let strength = race.world.config.headlights;
                let first = lamps::first_slot(usize::from(car));
                let opacity = slot.opacity[player.min(1)];
                lamps.add(&slot.object.matrix, strength, brake, opacity, first, flares);
            }
        }
    }

    fn primitive(&mut self, frame: &mut Frame<'_>, files: &Files, layer: Layer, prim: &Prim) -> bool {
        let Prim::Model(model) = prim else { return false };
        self.menus.draw(frame, files, layer, model);
        true
    }
}
