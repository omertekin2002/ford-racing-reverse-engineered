//! The original's Direct3D 9 renderer on wgpu (`render-world.md` 1, `render-cars.md` 1).
//!
//! | place | what | task |
//! |---|---|---|
//! | this file | order of a frame, [`Passes`] that the other parts implement | render-world |
//! | [`gpu`] | textures, targets, states, constant registers, the [`gpu::Frame`] that records draws | render-world |
//! | [`view`] | camera, projection, visibility tests, fog | render-world |
//! | [`model`], [`curve`] | model sets: meshes, textures, shapes, lights, paths, skeletons | render-world |
//! | [`object`] | draws objects with every kind of surface, opaque, faded and translucent | render-world |
//! | [`scene_file`] | a race picture as a text file, for comparisons with the original | render-world |
//! | [`world`] | track, sky, flares, bloom, depth of field | render-world |
//! | [`cars`] | cars, shadow pictures, lamps, liveries, menu models | render-cars |
//! | [`effects`], [`ui2d`] | particles, skids, sparks, snow, leaves, blur, streaks, markers; pictures, text, wide-screen rule | render-effects-2d |
//!
//! # How to plug in
//!
//! A part is a struct that implements [`Passes`] and is created in [`OriginalRenderer::new`] by its `passes` function.
//! The renderer calls the methods at the place that the pass has in 0x51a750. Cars are [`object::Object`]s with node
//! poses, a light and a livery: put them into the queue and the surfaces come out right, glass included. Everything
//! else fills [`gpu::Draw`]s.
//!
//! Vertex positions in the specs are Direct3D 9 positions: pixel centres at whole numbers. `screen_vs` of `common.wgsl`
//! and [`view::View::constants`] do the shift by half a pixel, nothing else must.

pub mod cars;
pub mod curve;
pub mod effects;
pub mod gpu;
pub mod math;
pub mod model;
pub mod object;
pub mod scene_file;
pub mod ui2d;
pub mod view;
pub mod world;

use std::sync::Arc;

use fr3_api::draw::RaceDraw;
use fr3_api::ui2d::{DrawList, Layer, Prim};

use gpu::{Draw, Frame, Gpu, Sampler, Stats, Target};
use math::M4;
use model::ModelSet;
use object::{Look, Object, ObjectQueue, Translucents};
use view::View;
use world::flares::{Flare, FlarePainter};
use world::grid::VisibleCell;
use world::post::{self, Post};
use world::{ModeProps, World};

/// Gives any file of the game directory, unpacked, by its upper-case path with `/`.
pub type Files = std::sync::Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// A player's view with its reflection picture and what is waiting to be drawn in them.
pub struct RaceView {
    /// Place in [`RaceDraw::views`].
    pub index: usize,
    /// Main view.
    pub main: View,
    /// The picture that this player's cars reflect. Each player has one (0x4431d0).
    pub reflection: View,
    /// Shaders and pictures for the cars and the translucent surfaces of the main view: [`Race::look`] with that picture.
    pub look: Look,
    /// Translucent surfaces of the main view.
    pub translucents: Translucents,
    /// Translucent surfaces of the reflection.
    pub reflected_translucents: Translucents,
    /// Visible cells of the main view.
    pub cells: Vec<VisibleCell>,
    /// Visible cells of the reflection.
    pub reflected_cells: Vec<VisibleCell>,
    /// Ground of the visible cells, as queued: car shadows are drawn on these again.
    pub sectors: Vec<Object>,
}

impl RaceView {
    fn new(index: usize, players: usize, main: View, reflection: Target, window: [u32; 2], look: Look) -> Self {
        Self {
            index,
            look,
            reflection: View::reflection(&main, players, reflection, window),
            main,
            translucents: Translucents::default(),
            reflected_translucents: Translucents::default(),
            cells: Vec::new(),
            reflected_cells: Vec::new(),
            sectors: Vec::new(),
        }
    }
}

/// What a pass can look at.
#[derive(Clone, Copy)]
pub struct Race<'a> {
    /// State of the race.
    pub draw: &'a RaceDraw,
    /// Track.
    pub world: &'a World,
    /// `3DDATA/MISC`.
    pub misc: &'a Arc<ModelSet>,
    /// Shaders and pictures for surfaces. Nothing is reflected with it; [`RaceView::look`] has the picture.
    pub look: &'a Look,
    /// Whether the simulation has made a step since the last frame.
    pub new_step: bool,
}

/// The parts of a race frame that other modules draw. Every method does nothing unless a part implements it.
#[allow(unused_variables)]
pub trait Passes: Send {
    /// A race is loaded: CAR_TYPE and livery number by grid index.
    fn load_race(
        &mut self,
        gpu: &mut Gpu,
        files: &Files,
        world: &World,
        misc: &Arc<ModelSet>,
        cars: &[(String, u8)],
    ) -> Result<(), String> {
        Ok(())
    }

    /// The race is over: free what [`Passes::load_race`] made.
    fn unload_race(&mut self, gpu: &mut Gpu) {}

    /// Before anything is drawn (0x514ac0, 0x51a710): lights, lists of visible cars.
    fn begin(&mut self, race: Race<'_>, views: &[RaceView]) {}

    /// Pass 3, 0x51ab30: shadow pictures.
    fn shadow_pictures(&mut self, frame: &mut Frame<'_>, race: Race<'_>, views: &[RaceView]) {}

    /// Pass 4, 0x4492d0: car shadows on the ground, between its solid surfaces and the lit ones. Main views.
    fn ground_shadows(
        &mut self,
        frame: &mut Frame<'_>,
        race: Race<'_>,
        view: &View,
        player: usize,
        sectors: &[Object],
    ) {
    }

    /// Pass 4, 0x46f400: skid marks, and in main views the racing line. Called for the reflection too.
    fn ground_marks(&mut self, frame: &mut Frame<'_>, race: Race<'_>, view: &View, player: usize) {}

    /// Pass 8, 0x51b160: queues the cars of a main view.
    fn queue_cars(&mut self, race: Race<'_>, view: &View, player: usize, queue: &mut ObjectQueue) {}

    /// Pass 11, 0x515710: adds the lamps of cars. The first [`Flare::slot`] belongs to the sun.
    fn flares(&mut self, race: Race<'_>, view: &View, player: usize, flares: &mut Vec<Flare>) {}

    /// Pass 12, 0x51ba30: particles, snow, leaves, sparks.
    fn particles(&mut self, frame: &mut Frame<'_>, race: Race<'_>, view: &View, player: usize) {}

    /// Pass 13, 0x51bb20, 0x51bfd0: name tags and markers over cars.
    fn markers(&mut self, frame: &mut Frame<'_>, race: Race<'_>, view: &View, player: usize) {}

    /// Pass 15, 0x51b630, 0x51b740: speed streaks, boost blur.
    fn full_screen(&mut self, frame: &mut Frame<'_>, race: Race<'_>, view: &View, player: usize) {}

    /// A new list of 2D primitives begins: nothing of the last one, like its clip, holds any more.
    fn begin_list(&mut self) {}

    /// Another picture of the running film: size, and the pixels as R, G, B, A, the top row first. `None`: the film is over.
    fn movie(&mut self, gpu: &mut Gpu, picture: Option<([u32; 2], &[u8])>) {}

    /// A primitive of the 2D list, in window pixels of the original. The target is the main one, the clip the whole
    /// window. Returns whether this part has drawn it.
    fn primitive(&mut self, frame: &mut Frame<'_>, files: &Files, layer: Layer, prim: &Prim) -> bool {
        false
    }
}

struct Loaded {
    world: World,
    props: ModeProps,
    /// What it was loaded with.
    players: usize,
    cars: Vec<(String, u8)>,
}

/// The renderer: one per window.
pub struct OriginalRenderer {
    gpu: Gpu,
    files: Files,
    format: wgpu::TextureFormat,
    parts: Vec<Box<dyn Passes>>,
    look: Look,
    flares: FlarePainter,
    post: Post,
    reflections: [Target; 2],
    misc: Option<Arc<ModelSet>>,
    race: Option<Loaded>,
    /// Position of the sun for the view that was drawn last (0x894dec). There is one for both players, and on a track
    /// whose sky has no sun it keeps the value of the race before: the glint on the road follows it.
    sun: [f32; 3],
    /// Flares of the last frame.
    drawn_flares: Vec<Flare>,
    /// The next picture is drawn over the last one: without a race the original clears nothing (0x525960 with 8).
    pub keeps: bool,
}

impl OriginalRenderer {
    /// `format` is the format of the targets that [`OriginalRenderer::draw`] gets.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, files: Files) -> Self {
        let mut gpu = Gpu::new(device, queue);
        let look = Look::new(&mut gpu);
        let flares = FlarePainter::new(&mut gpu);
        let post = Post::new(&mut gpu);
        let reflections = [(); 2].map(|()| gpu.target("reflection", [256, 256], true));
        let parts = vec![
            cars::passes(&mut gpu, &files),
            effects::passes(&mut gpu, &files),
            ui2d::passes(&mut gpu, &files),
        ];
        Self {
            gpu,
            files,
            format,
            parts,
            look,
            flares,
            post,
            reflections,
            misc: None,
            race: None,
            sun: [0.0; 3],
            drawn_flares: Vec::new(),
            keeps: false,
        }
    }

    /// Loads a track and the cars of a race: track name, number of human players (one or two) and, by grid index, CAR_TYPE
    /// and livery number (0x45e800).
    pub fn load_race(&mut self, track: &str, players: usize, cars: &[(String, u8)]) -> Result<(), String> {
        self.unload_race();
        let misc = match &self.misc {
            Some(misc) => misc.clone(),
            None => {
                let misc = Arc::new(ModelSet::load(&mut self.gpu, &self.files, "3DDATA/MISC")?);
                self.misc.insert(misc).clone()
            }
        };
        let world = World::load(&mut self.gpu, &self.files, track, players)?;
        for part in &mut self.parts {
            part.load_race(&mut self.gpu, &self.files, &world, &misc, cars)?;
        }
        self.race = Some(Loaded {
            props: ModeProps::new(misc, &world),
            world,
            players,
            cars: cars.to_vec(),
        });
        Ok(())
    }

    /// The graphics card was lost and `self` is a renderer on the new one: loads what the old one had. Where the things that move on the track were goes on.
    pub fn take_over(&mut self, old: &Self) -> Result<(), String> {
        self.sun = old.sun;
        if let Some(race) = &old.race {
            self.load_race(&race.world.name, race.players, &race.cars)?;
            if let Some(new) = &mut self.race {
                new.world.animations.go_on_from(&race.world.animations);
            }
        }
        Ok(())
    }

    /// Makes the loaded race again (RESTART, RETRY, VIEW REPLAY; 0x461920): the track is not loaded anew, and what moves on it goes on from where it is. The cars
    /// are as in [`OriginalRenderer::load_race`].
    ///
    /// # Panics
    /// When no race is loaded.
    pub fn restart_race(&mut self, cars: &[(String, u8)]) -> Result<(), String> {
        let race = self.race.as_mut().expect("a race that was loaded");
        let misc = self.misc.as_ref().expect("loaded with the race");
        race.cars = cars.to_vec();
        race.world.animations.restart();
        race.props = ModeProps::new(misc.clone(), &race.world);
        for part in &mut self.parts {
            part.unload_race(&mut self.gpu);
            part.load_race(&mut self.gpu, &self.files, &race.world, misc, cars)?;
        }
        Ok(())
    }

    /// Releases the race.
    pub fn unload_race(&mut self) {
        if let Some(race) = self.race.take() {
            for part in &mut self.parts {
                part.unload_race(&mut self.gpu);
            }
            race.world.free(&mut self.gpu);
            // what has not been drawn yet waits in the queue with its pictures: races in a row that nobody looks at would pile up
            self.gpu.queue.submit([]);
            let _ = self.gpu.device.poll(wgpu::PollType::Poll);
        }
    }

    /// The loaded track, for tests and tools that set its animation state.
    pub fn world_mut(&mut self) -> Option<&mut World> {
        self.race.as_mut().map(|r| &mut r.world)
    }

    /// The objects of the track that move on paths, in file order: what each is (index of `fr3_formats::data::names::ANIMATED_OBJECTS`) and
    /// where the last picture has shown it. Their sounds come from there.
    pub fn moving_objects(&self) -> Vec<(i32, [f32; 3])> {
        let movers = self.race.iter().flat_map(|r| &r.world.animations.movers);
        movers.map(|m| (m.kind, m.object.matrix.position())).collect()
    }

    /// Where the sun of the race before stood: see the field. For tests that begin with a later race.
    pub fn set_sun(&mut self, sun: [f32; 3]) {
        self.sun = sun;
    }

    /// `3DDATA/MISC`, once a race was loaded.
    pub fn misc(&self) -> Option<&Arc<ModelSet>> {
        self.misc.as_ref()
    }

    /// Takes another picture of the running film for the `Movie` pictures of the list: size, and the pixels as R, G, B, A, the top row first.
    /// `None`: the film is over.
    pub fn movie(&mut self, picture: Option<([u32; 2], &[u8])>) {
        for part in &mut self.parts {
            part.movie(&mut self.gpu, picture);
        }
    }

    /// The device objects, for tools that read pictures back.
    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Draws the race views at the first `Scene` entry of the list, the menu models at its `Model` entries and all 2D
    /// primitives, in list order (0x51a750). `new_step` is false for a frame between two ticks: animations stand still.
    pub fn draw(
        &mut self,
        target: &wgpu::TextureView,
        size: [u32; 2],
        race: Option<&RaceDraw>,
        new_step: bool,
        list: &DrawList,
    ) -> Stats {
        let mut frame = Frame::new(&mut self.gpu, size);
        frame.target(Target::MAIN);
        frame.clear((!self.keeps).then_some([0.0; 4]), true);
        self.parts.iter_mut().for_each(|part| part.begin_list());
        let mut scene_drawn = false;
        for (layer, prim) in &list.prims {
            if let Prim::Scene(_) = prim {
                // All views are drawn in one go: bloom works on the whole window.
                if let (Some(draw), Some(loaded), false) = (race, &mut self.race, scene_drawn) {
                    let misc = self.misc.as_ref().expect("loaded with the race");
                    let mut parts = SceneParts {
                        parts: &mut self.parts,
                        flares: &self.flares,
                        post: &mut self.post,
                        reflections: self.reflections,
                        look: self.look,
                        sun: &mut self.sun,
                        drawn_flares: &mut self.drawn_flares,
                    };
                    parts.draw(&mut frame, loaded, misc, draw, new_step);
                    scene_drawn = true;
                }
                frame.target(Target::MAIN);
                continue;
            }
            for part in &mut self.parts {
                if part.primitive(&mut frame, &self.files, *layer, prim) {
                    break;
                }
            }
        }
        frame.finish(Some((target, self.format)))
    }
}

impl OriginalRenderer {
    /// All flares of the last frame, the sun first in each view. For tests.
    pub fn flares(&self) -> &[Flare] {
        &self.drawn_flares
    }

    /// The draws of the race views of one frame, in order, without submitting anything: pass, target, draw. For tests.
    pub fn record(&mut self, size: [u32; 2], draw: &RaceDraw) -> Vec<(u8, Target, Draw)> {
        let mut frame = Frame::new(&mut self.gpu, size);
        if let (Some(loaded), Some(misc)) = (&mut self.race, &self.misc) {
            let mut parts = SceneParts {
                parts: &mut self.parts,
                flares: &self.flares,
                post: &mut self.post,
                reflections: self.reflections,
                look: self.look,
                sun: &mut self.sun,
                drawn_flares: &mut self.drawn_flares,
            };
            parts.draw(&mut frame, loaded, misc, draw, false);
        }
        frame.recorded().collect()
    }
}

/// A recorded draw with the corners of its triangles.
pub type DrawnCorners = (u8, Target, Draw, Vec<gpu::Corner>);

impl OriginalRenderer {
    /// As [`OriginalRenderer::record`], with the corners of the draws that have vertices of the frame.
    pub fn record_corners(&mut self, size: [u32; 2], draw: &RaceDraw) -> Vec<DrawnCorners> {
        let mut frame = Frame::new(&mut self.gpu, size);
        if let (Some(loaded), Some(misc)) = (&mut self.race, &self.misc) {
            let mut parts = SceneParts {
                parts: &mut self.parts,
                flares: &self.flares,
                post: &mut self.post,
                reflections: self.reflections,
                look: self.look,
                sun: &mut self.sun,
                drawn_flares: &mut self.drawn_flares,
            };
            parts.draw(&mut frame, loaded, misc, draw, false);
        }
        let draws: Vec<_> = frame.recorded().collect();
        (draws.into_iter())
            .map(|(pass, target, draw)| {
                let corners = frame.corners(&draw);
                (pass, target, draw, corners)
            })
            .collect()
    }

    /// The draws of a list of 2D primitives, without a race, with the corners of their triangles. For tests.
    pub fn record_list(&mut self, size: [u32; 2], list: &DrawList) -> Vec<(Draw, Vec<gpu::Corner>)> {
        let mut frame = Frame::new(&mut self.gpu, size);
        frame.target(Target::MAIN);
        self.parts.iter_mut().for_each(|part| part.begin_list());
        for (layer, prim) in &list.prims {
            for part in &mut self.parts {
                if part.primitive(&mut frame, &self.files, *layer, prim) {
                    break;
                }
            }
        }
        let draws: Vec<_> = frame.recorded().map(|(_, _, draw)| draw).collect();
        (draws.into_iter())
            .map(|draw| {
                let corners = frame.corners(&draw);
                (draw, corners)
            })
            .collect()
    }
}

struct SceneParts<'a> {
    parts: &'a mut [Box<dyn Passes>],
    flares: &'a FlarePainter,
    post: &'a mut Post,
    reflections: [Target; 2],
    look: Look,
    sun: &'a mut [f32; 3],
    drawn_flares: &'a mut Vec<Flare>,
}

impl SceneParts<'_> {
    /// 0x51a750
    fn draw(
        &mut self,
        frame: &mut Frame<'_>,
        loaded: &mut Loaded,
        misc: &Arc<ModelSet>,
        draw: &RaceDraw,
        new_step: bool,
    ) {
        if draw.views.is_empty() {
            return;
        }
        let window = frame.gpu.target_size(Target::MAIN);
        let fog = loaded.world.config.fog;
        // 0x51a798: that of player 1, also when his view is off
        let eye = draw.first_eye.unwrap_or(draw.views[0].camera.pos);
        let dt = if new_step { draw.animation_dt } else { 0.0 };
        loaded.world.animate(dt, [eye.x, eye.y, eye.z]);
        loaded.props.place(&loaded.world, &draw.props);
        let Loaded { world, props, .. } = &*loaded;
        world.look(&mut self.look);
        // Ground and scenery reflect nothing: the picture is switched off for passes 2, 4 and 5 (0x442e90).
        let look = self.look;
        // The glint belongs to main views, and a picture cannot reflect itself.
        let plain = Look { glint: None, ..look };
        let free_camera = draw.views.iter().any(|v| v.free.is_some());
        let mut views: Vec<_> = draw
            .views
            .iter()
            .enumerate()
            .map(|(index, view)| {
                let mut main = View::main(view, window, fog, free_camera);
                if let Some(centre) = world.centres.get(index) {
                    main.centre = *centre;
                } else if let Some(car) = draw.cars.iter().find(|c| c.car == view.car && !c.ghost) {
                    main.centre = M4::from(&car.matrix).position();
                }
                let target = self.reflections[index.min(1)];
                let look = Look {
                    reflection: (frame.gpu.target_texture(target), Sampler::CLAMP),
                    ..look
                };
                RaceView::new(index, draw.views.len(), main, target, window, look)
            })
            .collect();
        let race = Race {
            draw,
            world,
            misc,
            look: &look,
            new_step,
        };
        for part in self.parts.iter_mut() {
            part.begin(race, &views);
        }

        // 2: sky
        frame.pass = 2;
        for v in &views {
            for (view, look) in [(&v.main, &look), (&v.reflection, &plain)] {
                view.begin(frame);
                if view.target != Target::MAIN {
                    frame.clear(Some([0.0; 4]), true);
                }
                world.draw_sky(frame, view, look);
                if let Some(sun) = world.sun_position(view) {
                    *self.sun = sun;
                }
            }
        }
        // 3: shadow pictures
        frame.pass = 3;
        for part in self.parts.iter_mut() {
            part.shadow_pictures(frame, race, &views);
        }
        // 4: ground
        frame.pass = 4;
        for v in &mut views {
            v.cells = world.visible_cells(&v.main);
            let mut queue = ObjectQueue::default();
            world.queue_sectors(&v.main, &v.cells, &mut queue);
            v.sectors = queue.objects().cloned().collect();
            v.main.begin(frame);
            post::clear_alpha(frame, &v.main);
            world.draw_glint_mask(frame, &v.main, *self.sun);
            let (main, sectors, player) = (&v.main, &v.sectors, v.index);
            queue.draw(frame, main, &look, &mut v.translucents, &mut |frame| {
                for part in self.parts.iter_mut() {
                    part.ground_shadows(frame, race, main, player, sectors);
                }
            });
            for part in self.parts.iter_mut() {
                part.ground_marks(frame, race, &v.main, v.index);
            }

            v.reflected_cells = world.visible_cells(&v.reflection);
            world.queue_sectors(&v.reflection, &v.reflected_cells, &mut queue);
            v.reflection.begin(frame);
            post::clear_alpha(frame, &v.reflection);
            queue.draw(frame, &v.reflection, &plain, &mut v.reflected_translucents, &mut |_| {});
            for part in self.parts.iter_mut() {
                part.ground_marks(frame, race, &v.reflection, v.index);
            }
        }
        // The switch of the glint is off after the last reflection (0x4419b0): objects never have one.
        let look = plain;
        views.iter_mut().for_each(|v| v.look.glint = None);
        // 5: objects
        frame.pass = 5;
        for v in &mut views {
            let mut queue = ObjectQueue::default();
            for (view, cells, translucents) in [
                (&v.main, &v.cells, &mut v.translucents),
                (&v.reflection, &v.reflected_cells, &mut v.reflected_translucents),
            ] {
                view.begin(frame);
                post::clear_alpha(frame, view);
                world.queue_objects(view, cells, &draw.props, &mut queue);
                queue.draw(frame, view, &look, translucents, &mut |_| {});
            }
        }
        // 6: cones and tokens; 8: cars
        frame.pass = 6;
        views.iter_mut().for_each(|v| v.main.after_scenery());
        // The picture that was set last, in the frame before: that of the last view.
        let last = views.last().map_or(look, |v| v.look);
        for v in &mut views {
            let mut queue = ObjectQueue::default();
            v.main.begin(frame);
            props.queue(&v.main, world, &draw.props, &mut queue);
            queue.draw(frame, &v.main, &last, &mut v.translucents, &mut |_| {});
        }
        frame.pass = 8;
        for v in &mut views {
            let mut queue = ObjectQueue::default();
            v.main.begin(frame);
            for part in self.parts.iter_mut() {
                part.queue_cars(race, &v.main, v.index, &mut queue);
            }
            queue.draw(frame, &v.main, &v.look, &mut v.translucents, &mut |_| {});
        }
        // 9: translucent surfaces, without fog from here on
        frame.pass = 9;
        for v in &mut views {
            v.main.fog_on = false;
            v.reflection.fog_on = false;
            v.main.begin(frame);
            v.translucents.draw(frame, &v.main, &v.look);
            v.reflection.begin(frame);
            v.reflected_translucents.draw(frame, &v.reflection, &plain);
        }
        // 10: bloom. 0x51b303: none while the view of player 1 is off (behind the pages after a race for two, or in its replay)
        frame.pass = 10;
        if draw.views[0].player == 0 {
            self.post.bloom(frame, world.lights.sun.diffuse);
        }
        // 11: flares
        frame.pass = 11;
        self.drawn_flares.clear();
        for v in &views {
            v.main.begin(frame);
            let mut flares: Vec<_> = world.sun(&v.main).into_iter().collect();
            for part in self.parts.iter_mut() {
                part.flares(race, &v.main, v.index, &mut flares);
            }
            let texture = |kind| world.flare_texture(kind);
            self.flares
                .draw(frame, &v.main, &flares, texture, world.lens_textures());
            self.drawn_flares.append(&mut flares);
            v.main.begin(frame);
            if let Some(texture) = world.lamp_texture() {
                let lamps = v
                    .cells
                    .iter()
                    .flat_map(|c| world.grid().cell(c.index).lamps.iter().copied());
                self.flares.draw_lamps(frame, &v.main, lamps, texture);
            }
        }
        // 12: particles; 13: markers
        frame.pass = 12;
        for v in &views {
            v.main.begin(frame);
            for part in self.parts.iter_mut() {
                part.particles(frame, race, &v.main, v.index);
            }
        }
        frame.pass = 13;
        for v in &views {
            v.main.begin(frame);
            for part in self.parts.iter_mut() {
                part.markers(frame, race, &v.main, v.index);
            }
        }
        // 14: depth of field, only with one view
        frame.pass = 14;
        if let [v] = views.as_slice()
            && draw.views[v.index].depth_of_field
        {
            self.post.depth_of_field(frame, &v.main);
        }
        // 15: streaks and blur
        frame.pass = 15;
        for v in &views {
            v.main.begin(frame);
            for part in self.parts.iter_mut() {
                part.full_screen(frame, race, &v.main, v.index);
            }
        }
    }
}
