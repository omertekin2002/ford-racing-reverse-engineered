//! The track: scene, visibility, materials, sky, animation, fog, flares, bloom, depth of field (`render-world.md`).
//!
//! | file | what |
//! |---|---|
//! | this file | loading (0x45e800), lights, configuration, sky, sectors, objects, props |
//! | [`grid`] | cells, wall lines that hide things, visible cells |
//! | [`animate`] | texture transforms, frame textures, moving objects, skeletons |
//! | [`flares`] | sun, lamp and car flares with their visibility |
//! | [`post`] | alpha clear, sun glint mask, bloom, depth of field |

pub mod animate;
pub mod flares;
pub mod grid;
pub mod post;

use std::sync::Arc;

use fr3_api::draw::{PropDraw, PropModel};
use fr3_base::{Real, r};

use super::Files;
use super::gpu::{Frame, Gpu, Sampler, TexId};
use super::math::{M4, vec3};
use super::model::{ModelSet, Placed};
use super::object::{Lighting, Look, Object, ObjectQueue, Scene, Translucents};
use super::view::{Fog, View, ViewKind};
use animate::Animations;
use flares::{Flare, FlareKind};
use grid::{Grid, VisibleCell};

/// Objects beyond this distance are not put into cells but always tested (0x44400000).
const ALWAYS: f32 = 768.0;
/// Distance at which the sun and its glint are placed.
const SUN_DISTANCE: f32 = 4000.0;

/// `3DDATA/TRACKS/CONFIGS/<track>.CFG` (0x462600).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// Fog.
    pub fog: Fog,
    /// Strength of the lamp flares and light pools of cars.
    pub headlights: f32,
    /// Size of the sun's flare as a part of the picture's height.
    pub sun_size: f32,
    /// Density of snow.
    pub snow: f32,
}

impl Config {
    /// Reads the file (`fr3_formats::data::tracks`); a missing one gives the default of every value.
    pub fn parse(text: &[u8]) -> Self {
        let file = fr3_formats::data::tracks::Config::parse(text);
        let [start, end] = fr3_formats::data::tracks::FOG_RANGE;
        let [r, g, b, a] = file.fog;
        Self {
            fog: Fog {
                colour: u32::from_be_bytes([a, r, g, b]),
                start,
                end,
            },
            headlights: file.headlights,
            sun_size: file.sun_flare,
            snow: file.snow,
        }
    }
}

/// Lights of a track (0x462170).
#[derive(Clone, Debug, PartialEq)]
pub struct Lights {
    /// `SUNLIGHT` of the objects shape: light on cars and props.
    pub sun: Lighting,
    /// Direction from the sun in the sky, and the colour of its flare (ARGB).
    pub flare: Option<([f32; 3], u32)>,
    /// Colour of the glint on the road, R, G, B, A.
    pub glint: [f32; 4],
    /// Areas with a light of their own (tunnels, tree shade): triangles in x, z.
    areas: Vec<(Lighting, Vec<[[f32; 2]; 3]>)>,
}

/// Colour as bytes, cut, and back.
fn bytes(c: [f32; 4]) -> [f32; 4] {
    c.map(|x| (r(f32::from((r(x) * 255.0).to_i32() as u8)) * (1.0f32 / 255.0)).s())
}

impl Lights {
    fn new(set: &ModelSet, objects: Option<usize>, sky: Option<usize>) -> Self {
        let purple = f32::from(0x80u8) / 255.0;
        let mut sun = Lighting {
            direction: [0.0, -1.0, 0.0, 0.0],
            diffuse: [purple, 0.0, purple, 0.0],
            ambient: [purple, 0.0, purple, purple],
        };
        if let Some(light) = objects.and_then(|o| set.light(o, "SUNLIGHT")) {
            sun = Lighting {
                direction: light.direction,
                diffuse: bytes(light.colour),
                ambient: bytes(light.ambient),
            };
        }
        let flare = sky.and_then(|s| set.light(s, "SUNLIGHT")).map(|light| {
            let direction = super::math::unit_fast(light.position.map(|x| -x));
            let [red, green, blue, _] = light.colour.map(|x| (r(x) * 255.0).to_i32() as u8);
            (direction, u32::from_be_bytes([255, red, green, blue]))
        });
        let glint = sky
            .and_then(|s| set.light(s, "SPECULAR_REFLECTION"))
            .map_or(sun.diffuse, |light| bytes(light.colour));
        // 0x461c30: every light of the objects shape that names a group of triangles.
        let areas = objects
            .map_or(&[][..], |o| &set.shapes[o].lights)
            .iter()
            .filter_map(|light| {
                let triangles = set.areas.get(usize::try_from(light.area).ok()?)?;
                let own = Lighting {
                    direction: light.direction,
                    diffuse: light.colour,
                    ambient: light.ambient,
                };
                Some((own, triangles.clone()))
            })
            .collect();
        Self {
            sun,
            flare,
            glint,
            areas,
        }
    }
}

/// 0x461c30, 0x461f20: a cell knows a triangle whose corners all lie in it, or one of whose sides crosses one of its own. A triangle around the whole cell is
/// forgotten: there the track's light holds, in the middle of an area.
fn known_to(t: &[[f32; 2]; 3], low: [f32; 2], high: [f32; 2]) -> bool {
    let outside = t.map(|p| [p[0] < low[0], p[1] < low[1], p[0] > high[0], p[1] > high[1]]);
    if (0..4).any(|side| outside.iter().all(|o| o[side])) {
        return false;
    }
    if !outside.iter().flatten().any(|&o| o) {
        return true;
    }
    let corners = [low, [high[0], low[1]], high, [low[0], high[1]]];
    let crosses = |a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]| {
        let along = |p: [f32; 2], q: [f32; 2]| [f64::from(q[0] - p[0]), f64::from(q[1] - p[1])];
        let cross = |p: [f64; 2], q: [f64; 2]| p[1] * q[0] - p[0] * q[1];
        let (side, border, gap) = (along(a, b), along(c, d), along(c, a));
        let k = cross(border, side);
        let within = 0.0..=1.0;
        k != 0.0 && within.contains(&(cross(gap, border) / k)) && within.contains(&(cross(gap, side) / k))
    };
    (0..3).any(|i| (0..4).any(|j| crosses(t[i], t[(i + 1) % 3], corners[j], corners[(j + 1) % 4])))
}

/// A placed object.
#[derive(Clone, Debug)]
pub struct Scenery {
    /// Ready to queue.
    pub object: Object,
    /// Drawn in the reflection too (no shipped track has one).
    pub reflected: bool,
    /// Number of its skeleton in [`Animations::skeletons`].
    pub skeleton: Option<usize>,
}

/// A track that is loaded.
pub struct World {
    /// Name.
    pub name: String,
    scene: Arc<Scene>,
    /// Configuration.
    pub config: Config,
    /// Lights.
    pub lights: Lights,
    grid: Grid,
    /// Scenery that belongs to no cell.
    always: Vec<Scenery>,
    sky: Option<usize>,
    small_sky: Option<usize>,
    /// Movements.
    pub animations: Animations,
    /// Middle of the shown cells of each view for tests, in place of the car's position.
    pub centres: Vec<[f32; 3]>,
    objects_shape: Option<usize>,
    glint_mask: Option<(TexId, Sampler)>,
    glint: Option<(TexId, Sampler)>,
    windows: Option<TexId>,
    flare_textures: [Option<(TexId, Sampler)>; 5],
    lamp_texture: Option<(TexId, Sampler)>,
    lens_textures: [Option<(TexId, Sampler)>; 2],
}

impl World {
    /// 0x45e800. With two players objects with flag bit 0 are left out.
    pub fn load(gpu: &mut Gpu, files: &Files, track: &str, players: usize) -> Result<Self, String> {
        let track = track.to_ascii_uppercase();
        let set = Arc::new(ModelSet::load(gpu, files, &format!("3DDATA/TRACKS/{track}"))?);
        let config = files(&format!("3DDATA/TRACKS/CONFIGS/{track}.CFG")).unwrap_or_default();
        let sky = set.shape("SKYDOME");
        let ground = set
            .shape(&format!("{track}_CUT_UP"))
            .ok_or(format!("{track} has no ground"))?;
        let objects_shape = set.shape(&format!("{track}_OBJECTS"));
        let lights = Lights::new(&set, objects_shape, sky);
        let mut scene = Scene::new(set.clone());
        scene.light = lights.sun;
        let scene = Arc::new(scene);

        let mut grid = Grid::new(&scene, ground);
        let mut always = Vec::new();
        for placed in objects_shape
            .map(|o| set.shapes[o].placed.as_slice())
            .unwrap_or_default()
        {
            // Movable kinds come with the state of the race.
            if (placed.flags & 1 != 0 && players > 1) || placed.link < 0xfffc {
                continue;
            }
            let mut object = Object::new(&scene, placed.shape, placed.matrix());
            object.two_sided = placed.link == 0xfffc;
            object.billboard = matches!(placed.link, 0xfffd | 0xfffe);
            object.detail = placed.link == 0xfffe;
            let scenery = Scenery {
                object,
                reflected: placed.flags & 2 != 0,
                skeleton: None,
            };
            let far = set.shapes[placed.shape].last_distance();
            let cell = grid.cell_mut(placed.position);
            match (placed.link, cell) {
                (0xfffe, Some(cell)) => cell.details.push(scenery),
                (0xfffe, None) => {}
                _ if far == 0.0 || far > ALWAYS => always.push(scenery),
                (_, Some(cell)) => cell.objects.push(scenery),
                (_, None) => {}
            }
        }
        if let Some(lamps) = set.shape(&format!("{track}_LIGHT_FLARES")) {
            for lamp in &set.shapes[lamps].placed {
                if let Some(cell) = grid.cell_mut(lamp.position) {
                    cell.lamps.push((lamp.position, lamp.angles[0]));
                }
            }
        }
        grid.finish(&set);
        let animations = Animations::new(
            &scene,
            set.shape(&format!("{track}_ANIMATIONS")),
            &mut grid,
            &mut always,
        );
        let texture = |name: &str| set.texture(name);
        Ok(Self {
            config: Config::parse(&config),
            lights,
            grid,
            always,
            sky,
            small_sky: set.shape("MINI_SKYDOME"),
            animations,
            centres: Vec::new(),
            objects_shape,
            glint_mask: texture("SPECULAR_SPRITE"),
            glint: texture("TRACK_SPECULAR"),
            windows: texture("TRACK_REFLECTION").map(|t| t.0),
            flare_textures: [
                texture("SUN_FLARE"),
                None,
                texture("HEADLIGHT_FLARE"),
                texture("REARLIGHT_FLARE"),
                texture("CAMERA_FLARE"),
            ],
            lamp_texture: texture("TRACK_LIGHT_FLARE"),
            lens_textures: [texture("LENSE_REFLECTION"), texture("LENSE_REFLECTION2")],
            name: track,
            scene,
        })
    }

    /// Gives the device objects back.
    pub fn free(self, gpu: &mut Gpu) {
        let ids: Vec<_> = self.scene.set.textures.iter().filter_map(|t| t.id).collect();
        gpu.free_textures(&ids);
        gpu.free_mesh(self.scene.set.buffers);
    }

    /// The models of the track with the state of their animations.
    pub fn scene(&self) -> &Arc<Scene> {
        &self.scene
    }

    /// Cells and walls.
    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    /// Texture of a kind of flare.
    pub fn flare_texture(&self, kind: FlareKind) -> Option<(TexId, Sampler)> {
        self.flare_textures[kind as usize]
    }

    /// Textures of the reflections in the lens. Only some tracks have them.
    pub fn lens_textures(&self) -> [Option<(TexId, Sampler)>; 2] {
        self.lens_textures
    }

    /// Texture of street lamps.
    pub fn lamp_texture(&self) -> Option<(TexId, Sampler)> {
        self.lamp_texture
    }

    /// Sets the pictures that the surfaces of this track need.
    pub fn look(&self, look: &mut Look) {
        look.windows = self.windows;
        look.glint = self.glint.map(|(id, sampler)| (id, sampler, self.lights.glint));
    }

    /// Advances all animations (0x464260) and starts those whose box the camera of player 1 has entered (0x464910).
    pub fn animate(&mut self, dt: f32, camera: [f32; 3]) {
        self.animations.advance(dt, camera, &self.scene.set);
        self.animations.apply(&mut self.scene);
    }

    /// Brings the shown textures and transforms in line with the animation state, after it was set from outside.
    pub fn refresh(&mut self) {
        self.animations.apply(&mut self.scene);
    }

    /// The light of the area at a position, if there is one (0x465550). It lights movable objects at once; cars blend
    /// into it (`render-cars.md` 6).
    pub fn light_at(&self, position: [f32; 3]) -> Option<Lighting> {
        // Only cells with ground know the areas.
        let cell = self.grid.cell_at(position)?;
        self.grid.cell(cell).sector.as_ref()?;
        let low = [0, 1].map(|i| (r(cell[i] as f32) * self.grid.size + self.grid.origin[i]).s());
        let high = low.map(|x| x + self.grid.size);
        let [px, _, pz] = position.map(f64::from);
        let inside = |t: &[[f32; 2]; 3]| {
            let [[x0, z0], [x1, z1], [x2, z2]] = t.map(|p| p.map(f64::from));
            (x1 - px) * (z0 - z1) - (z1 - pz) * (x0 - x1) >= 0.0
                && (x0 - px) * (z2 - z0) - (z0 - pz) * (x2 - x0) >= 0.0
                && (x2 - px) * (z1 - z2) - (z2 - pz) * (x1 - x2) >= 0.0
        };
        let holds = |t: &[[f32; 2]; 3]| inside(t) && known_to(t, low, high);
        let area = self.lights.areas.iter().find(|(_, t)| t.iter().any(holds));
        area.map(|(light, _)| *light)
    }

    /// The sky dome of a view: the camera turns in it but never moves (0x51a8c0, 0x437300). First its solid part
    /// without Z, then the clouds, which test Z but do not write it.
    pub fn draw_sky(&self, frame: &mut Frame<'_>, view: &View, look: &Look) {
        let sky = match view.kind {
            ViewKind::Main => self.sky,
            ViewKind::Reflection => self.small_sky,
        };
        let Some(shape) = sky else { return };
        let (mut queue, mut clouds) = (ObjectQueue::default(), Translucents::default());
        queue.force(view, Object::new(&self.scene, shape, M4::IDENTITY.at(view.eye())));
        queue.draw(frame, view, &Look { z: false, ..*look }, &mut clouds, &mut |_| {});
        clouds.draw(frame, view, look);
    }

    /// The cells that a view shows (0x465d10).
    pub fn visible_cells(&self, view: &View) -> Vec<VisibleCell> {
        self.grid.visible(view)
    }

    /// Queues the ground of the visible cells.
    pub fn queue_sectors(&self, view: &View, cells: &[VisibleCell], queue: &mut ObjectQueue) {
        let walls = self.grid.walls(view);
        for cell in cells {
            if let Some(sector) = &self.grid.cell(cell.index).sector {
                let radius = self.scene.set.shapes[sector.shape].radius;
                if !walls.hide(sector.matrix.position(), radius) {
                    queue.add(view, sector.clone());
                }
            }
        }
    }

    /// Queues scenery, movable objects of the track and moving objects (0x466220).
    pub fn queue_objects(&self, view: &View, cells: &[VisibleCell], props: &[PropDraw], queue: &mut ObjectQueue) {
        let set = &self.scene.set;
        let main = view.kind == ViewKind::Main;
        let walls = self.grid.walls(view);
        // The list of a cell has the object that came last at its head.
        let props: Vec<_> = (props.iter().rev().filter(|p| p.visible))
            .filter_map(|p| Some((p, self.prop_home(&p.model)?)))
            .collect();
        let detail_range = (self.grid.detail_far + self.grid.size) / view.distance_factor.abs();
        for visible in cells {
            let cell = self.grid.cell(visible.index);
            for scenery in cell.objects.iter().filter(|s| main || s.reflected) {
                let radius = set.shapes[scenery.object.shape].radius;
                if cell.touches_wall && walls.hide(scenery.object.matrix.position(), radius) {
                    continue;
                }
                queue.add(view, self.present(scenery));
            }
            if main && visible.distance_squared < detail_range * detail_range {
                for scenery in &cell.details {
                    queue.add(view, self.present(scenery));
                }
            }
            for (prop, home) in &props {
                if self.grid.cell_at(*home) == Some(visible.index)
                    && let Some(shape) = self.prop_shape(&prop.model)
                {
                    let mut object = Object::new(&self.scene, shape, M4::from(&prop.matrix));
                    object.light = self.light_at(*home);
                    queue.add(view, object);
                }
            }
        }
        for scenery in &self.always {
            queue.add(view, self.present(scenery));
        }
        if main {
            for object in self.animations.objects(&self.scene) {
                queue.add(view, object);
            }
        }
    }

    /// The object with the present textures, transforms and skeleton.
    fn present(&self, scenery: &Scenery) -> Object {
        Object {
            scene: self.scene.clone(),
            palette: self.animations.palette(scenery.skeleton),
            ..scenery.object.clone()
        }
    }

    /// Shape of a movable object that belongs to the track file.
    fn prop_shape(&self, model: &PropModel) -> Option<usize> {
        let set = &self.scene.set;
        let record = |n: &u32| set.shapes[self.objects_shape?].placed.get(*n as usize);
        match model {
            PropModel::Track(n) => Some(record(n)?.shape),
            PropModel::TrackPart(n, part) => Some(self.fragment(record(n)?.shape, *part)?.shape),
            _ => None,
        }
    }

    /// Where a movable object of the track file stands when the race begins (0x464040). Its cell (0x4641b0) and its light (0x464a00) are those of this place, wherever
    /// a car has thrown it.
    fn prop_home(&self, model: &PropModel) -> Option<[f32; 3]> {
        let placed = |n: &u32| self.scene.set.shapes[self.objects_shape?].placed.get(*n as usize);
        match model {
            PropModel::Track(n) => Some(placed(n)?.position),
            PropModel::TrackPart(n, part) => {
                let whole = placed(n)?;
                Some(whole.matrix().transform(self.fragment(whole.shape, *part)?.position))
            }
            _ => None,
        }
    }

    /// A part of an object of several parts, which are placed objects of the kind `FRAGMENT` in its shape (0x465140, 0x465240).
    fn fragment(&self, shape: usize, part: u8) -> Option<&Placed> {
        let set = &self.scene.set;
        let kind = set.links.iter().position(|l| l == "FRAGMENT")?;
        let mut parts = set.shapes[shape].placed.iter().filter(|p| usize::from(p.link) == kind);
        parts.nth(usize::from(part))
    }

    /// Where the sun stands for the camera of a view, if the sky has one (0x465440).
    pub fn sun_position(&self, view: &View) -> Option<[f32; 3]> {
        let (direction, _) = self.lights.flare?;
        let eye = view.eye();
        Some(std::array::from_fn(|i| {
            (r(eye[i]) - (r(direction[i]) * SUN_DISTANCE).s()).s()
        }))
    }

    /// The sun's flare for a main view (0x465440).
    pub fn sun(&self, view: &View) -> Option<Flare> {
        let (_, colour) = self.lights.flare?;
        Some(Flare {
            kind: FlareKind::Sun,
            position: self.sun_position(view)?,
            direction: [0.0; 3],
            colour,
            size: self.config.sun_size,
            slot: flares::SUN_SLOT,
        })
    }

    /// Draws the mask of the sun glint into the alpha of the picture (0x446ea0). `sun` is the position that
    /// [`World::sun_position`] gave last, whatever the view or even the track.
    pub fn draw_glint_mask(&self, frame: &mut Frame<'_>, view: &View, sun: [f32; 3]) {
        if let Some(texture) = self.glint_mask {
            post::glint_mask(frame, view, texture, sun);
        }
    }
}

/// Models that modes put on the track: cones and tokens (0x516170). They come from `3DDATA/MISC`.
pub struct ModeProps {
    scene: Arc<Scene>,
    /// The cell in which each prop stood when the race began (0x515fa0), and the light there (0x464a00). It keeps them when a car knocks it away.
    homes: Vec<(Option<grid::CellIndex>, Option<Lighting>)>,
}

impl ModeProps {
    /// `misc` is the set `3DDATA/MISC`.
    pub fn new(misc: Arc<ModelSet>, world: &World) -> Self {
        let mut scene = Scene::new(misc);
        scene.light = world.lights.sun;
        scene.first_slot = 2;
        Self {
            scene: Arc::new(scene),
            homes: Vec::new(),
        }
    }

    /// 0x515fa0, 0x4d9670: gives the props their cells and lights when they are seen for the first time.
    pub fn place(&mut self, world: &World, props: &[PropDraw]) {
        if self.homes.len() != props.len() {
            let home = |p: &PropDraw| {
                let place = M4::from(&p.matrix).position();
                (world.grid.cell_at(place), world.light_at(place))
            };
            self.homes = props.iter().map(home).collect();
        }
    }

    /// Queues them for a main view, cell by cell: opaque up to 100 m, gone at 150 m, and only in the cells about the
    /// middle of the view.
    pub fn queue(&self, view: &View, world: &World, props: &[PropDraw], queue: &mut ObjectQueue) {
        let eye = view.eye();
        let Some(here) = world.grid.cell_at(view.centre) else {
            return;
        };
        let ring = view.ring as usize / 4;
        let mut near: Vec<_> = props
            .iter()
            .zip(&self.homes)
            .filter_map(|(prop, (cell, light))| Some((prop, (*cell)?, *light)))
            .filter(|(prop, cell, _)| prop.visible && (0..2).all(|i| cell[i].abs_diff(here[i]) <= ring))
            .collect();
        near.sort_by_key(|(_, [column, row], _)| (*row, *column));
        for (prop, _, light) in near {
            let (name, light) = match &prop.model {
                PropModel::Cone(name) => (name.as_str(), light),
                PropModel::Token => ("TIMER5", Some(token_light([0.0, 1.0, 0.0]))),
                PropModel::BadToken => ("TIMER5", Some(token_light([1.0, 0.0, 0.0]))),
                PropModel::Track(_) | PropModel::TrackPart(..) => continue,
            };
            let Some(shape) = self.scene.set.shape(name) else {
                continue;
            };
            let matrix = M4::from(&prop.matrix);
            let square = vec3(eye).distance_squared(vec3(matrix.position()));
            if square >= 22500.0 {
                continue;
            }
            let distance = square.sqrt().s();
            let mut object = Object::new(&self.scene, shape, matrix);
            object.light = light;
            if distance >= 100.0 {
                object.opacity = {
                    let share = ((r(distance) - 100.0) * Real::new(0.02)).s();
                    Some(255 - (r(share) * 255.0).to_i32() as u8)
                };
            }
            queue.add(view, object);
        }
    }
}

/// Light that gives the tokens of SECONDS OUT their colour (0x4ecd30).
fn token_light([r, g, b]: [f32; 3]) -> Lighting {
    let m = M4::from_angles(30f32.to_radians(), 15f32.to_radians(), 0.0, [0.0; 3]);
    Lighting {
        direction: [m.0[2][0], m.0[2][1], m.0[2][2], 0.0],
        diffuse: [r, g, b, 0.0],
        ambient: [r * 0.5, g * 0.5, b * 0.5, 1.0],
    }
}
