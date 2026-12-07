//! The playable race: the session, its models on the GPU, the camera and the HUD, with keyboard input. The same
//! code runs natively and in the browser; only the window, the event loop and file access differ (see `app`).

use std::collections::HashMap;

use fr3_formats::dxt::{TextureRecord, parse_textures_dxt};
use fr3_formats::scene::{parse_3dobjdb, parse_bininfo};
use fr3_formats::xbx::{XbxVertexOptions, parse_xbx};
use fr3_physics::race::RacePhase;
use fr3_physics::track::Track;
use fr3_render::math::from_quat_translation;
use fr3_render::{CarInstance, CompileOptions, Fog, ModelHandle, RenderTarget, Renderer, SceneView};
use fr3_vfs::Vfs;
use winit::keyboard::KeyCode;

use crate::camera::{CameraController, CameraFrame, CameraView, Subject};
use crate::hud::Hud;
use crate::session::{PlayerInput, RaceSession, RaceSetup, Tables, TrackData};

/// Reads, parses and uploads one `3DDATA` model folder.
pub fn load_model(
    vfs: &dyn Vfs,
    renderer: &mut Renderer,
    dir: &str,
    livery: Option<&str>,
    merge_static: bool,
) -> Result<ModelHandle, String> {
    let read = |name: &str| {
        let path = format!("{dir}/{name}");
        vfs.read_unpacked(&path).map_err(|error| format!("{path}: {error}"))
    };
    let (objects, vertices, textures, info, scene) = (
        read("3dobjs.xbx")?,
        read("3dobjsp.xbx")?,
        read("textures.dxt")?,
        read("bininfo.bin")?,
        read("3dobjdb.bin")?,
    );
    let model = parse_xbx(&objects, &vertices, XbxVertexOptions::default()).map_err(|e| format!("{dir}: {e}"))?;
    let archive = parse_textures_dxt(&textures).map_err(|e| format!("{dir}/textures.dxt: {e}"))?;
    let info = parse_bininfo(&info).map_err(|e| format!("{dir}/bininfo.bin: {e}"))?;
    let scene = parse_3dobjdb(&scene, Some(&info)).map_err(|e| format!("{dir}/3dobjdb.bin: {e}"))?;
    renderer
        .compile_model(
            &model,
            &archive,
            &info,
            &scene,
            &CompileOptions {
                livery,
                merge_static,
                ..CompileOptions::default()
            },
        )
        .map_err(|e| format!("{dir}: {e}"))
}

/// `hasLiveryTextureVariants`: whether any of a car's textures belongs to one livery (bits 24..31 of its flags). The
/// 16 GT/LMP bonus cars list 12 liveries but have no such texture, so all of them look the same. Unreadable textures
/// count as varying, and the model's own load reports them.
pub fn has_livery_variants(vfs: &dyn Vfs, dir: &str) -> bool {
    let Ok(bytes) = vfs.read_unpacked(&format!("{dir}/textures.dxt")) else {
        return true;
    };
    let Ok(archive) = parse_textures_dxt(&bytes) else {
        return true;
    };
    (archive.textures.iter()).any(|record| matches!(record, TextureRecord::Texture(texture) if texture.flags >> 24 > 0))
}

/// Which keys are down, and presses not yet consumed.
#[derive(Default)]
pub struct Keys {
    down: Vec<KeyCode>,
    pressed: Vec<KeyCode>,
}

impl Keys {
    pub fn set(&mut self, key: KeyCode, down: bool) {
        if down {
            if !self.down.contains(&key) {
                self.down.push(key);
                self.pressed.push(key);
            }
        } else {
            self.down.retain(|k| *k != key);
        }
    }

    fn held(&self, keys: &[KeyCode]) -> bool {
        keys.iter().any(|k| self.down.contains(k))
    }

    fn take(&mut self, keys: &[KeyCode]) -> bool {
        let hit = keys.iter().any(|k| self.pressed.contains(k));
        self.pressed.retain(|k| !keys.contains(k));
        hit
    }

    /// The default keyboard bindings of `inputManager.ts`.
    pub fn player_input(&mut self) -> PlayerInput {
        use KeyCode::*;
        let left = self.held(&[ArrowLeft, KeyA]);
        let right = self.held(&[ArrowRight, KeyD]);
        PlayerInput {
            throttle: if self.held(&[ArrowUp, KeyW]) { 1.0 } else { 0.0 },
            brake: if self.held(&[ArrowDown, KeyS]) { 1.0 } else { 0.0 },
            steer: f64::from(u8::from(right)) - f64::from(u8::from(left)),
            handbrake: self.held(&[Space]),
            boost: self.held(&[ControlRight, ShiftRight, ShiftLeft, KeyX]),
            gear_up: self.take(&[KeyE]),
            gear_down: self.take(&[KeyQ]),
            reset: self.take(&[KeyR]),
        }
    }

    pub fn clear(&mut self) {
        self.down.clear();
        self.pressed.clear();
    }
}

/// Frame-time statistics over a window of recent frames.
#[derive(Default)]
pub struct FrameTimes {
    samples: Vec<f64>,
    pub fps: f64,
}

impl FrameTimes {
    pub fn push(&mut self, seconds: f64) {
        if seconds > 0.0 {
            self.fps += (1.0 / seconds - self.fps) * (seconds * 6.0).min(1.0);
        }
        self.samples.push(seconds);
        if self.samples.len() > 600 {
            self.samples.drain(..300);
        }
    }

    /// Mean, 50th, 95th and 99th percentile frame times in milliseconds.
    pub fn summary(&self) -> Option<[f64; 4]> {
        if self.samples.is_empty() {
            return None;
        }
        let mut sorted = self.samples.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |q: f64| sorted[((sorted.len() - 1) as f64 * q).round() as usize] * 1000.0;
        let mean = sorted.iter().sum::<f64>() / sorted.len() as f64 * 1000.0;
        Some([mean, at(0.5), at(0.95), at(0.99)])
    }
}

/// What every race shares and keeps loaded: the databases, each track loaded so far (its collision world, racing
/// line and model), each car model, and the HUD's fonts.
pub struct Library {
    pub tables: Tables,
    tracks: HashMap<String, (&'static TrackData, ModelHandle)>,
    models: HashMap<(String, Option<String>), ModelHandle>,
    pub hud: Hud,
}

impl Library {
    pub fn load(vfs: &dyn Vfs, renderer: &mut Renderer) -> Result<Library, String> {
        Ok(Library {
            tables: Tables::load(vfs)?,
            tracks: HashMap::new(),
            models: HashMap::new(),
            hud: Hud::new(vfs, renderer)?,
        })
    }

    /// A car model folder and livery loaded so far (by a race or the car-select turntable).
    pub fn car_model(&self, folder: &str, livery: Option<&str>) -> Option<ModelHandle> {
        self.models
            .get(&(folder.to_lowercase(), livery.map(str::to_owned)))
            .copied()
    }

    /// Loads a car model folder and livery, kept for the races and the turntable after.
    pub fn load_car_model(
        &mut self,
        vfs: &dyn Vfs,
        renderer: &mut Renderer,
        folder: &str,
        livery: Option<&str>,
    ) -> Result<ModelHandle, String> {
        if let Some(model) = self.car_model(folder, livery) {
            return Ok(model);
        }
        let model = load_model(vfs, renderer, folder, livery, false)?;
        self.models
            .insert((folder.to_lowercase(), livery.map(str::to_owned)), model);
        Ok(model)
    }
}

pub struct Game {
    pub session: RaceSession,
    pub camera: CameraController,
    pub view: Option<CameraView>,
    track_model: ModelHandle,
    car_models: Vec<ModelHandle>,
    fog: Fog,
    pub keys: Keys,
    pub show_help: bool,
}

/// A race loading one step at a time: the track's collision world and racing line, its model, the session on the
/// grid, then each car model it has not loaded yet. The front end runs a few steps a frame, so the page keeps drawing
/// the loading screen and no frame stalls for the whole load.
pub struct RaceLoad {
    pub setup: RaceSetup,
    track_id: String,
    track: Option<&'static TrackData>,
    track_model: Option<ModelHandle>,
    session: Option<RaceSession>,
    car_models: Vec<ModelHandle>,
}

impl RaceLoad {
    pub fn new(setup: RaceSetup) -> RaceLoad {
        RaceLoad {
            track_id: setup.track.to_uppercase(),
            setup,
            track: None,
            track_model: None,
            session: None,
            car_models: Vec::new(),
        }
    }

    /// Runs the next step of the load, or as many as cost nothing (what `library` already holds); the game once
    /// there is nothing left to load.
    pub fn step(
        &mut self,
        vfs: &dyn Vfs,
        renderer: &mut Renderer,
        library: &mut Library,
    ) -> Result<Option<Game>, String> {
        if self.track.is_none()
            && let Some((track, model)) = library.tracks.get(&self.track_id)
        {
            self.track = Some(*track);
            self.track_model = Some(*model);
        }
        let Some(track) = self.track else {
            let track = TrackData::load(vfs, &library.tables, &self.track_id)?;
            self.track = Some(Box::leak(Box::new(track)));
            return Ok(None);
        };
        let Some(track_model) = self.track_model else {
            let model = load_model(vfs, renderer, &format!("3DDATA/TRACKS/{}", self.track_id), None, true)?;
            library.tracks.insert(self.track_id.clone(), (track, model));
            self.track_model = Some(model);
            return Ok(None);
        };
        let Some(session) = &self.session else {
            self.session = Some(RaceSession::on_track(&library.tables, track, self.setup.clone())?);
            return Ok(None);
        };
        while let Some(racer) = session.racers.get(self.car_models.len()) {
            let key = (racer.shape_folder.to_lowercase(), racer.livery.clone());
            if let Some(model) = library.models.get(&key) {
                self.car_models.push(*model);
                continue;
            }
            let model = load_model(vfs, renderer, &racer.shape_folder, racer.livery.as_deref(), false)?;
            library.models.insert(key, model);
            self.car_models.push(model);
            return Ok(None);
        }
        let session = self.session.take().ok_or("race already loaded")?;
        Ok(Some(Game {
            camera: CameraController::new(&library.tables.cameras),
            session,
            view: None,
            track_model,
            car_models: std::mem::take(&mut self.car_models),
            fog: track.config.as_deref().and_then(Fog::parse_config).unwrap_or_default(),
            keys: Keys::default(),
            show_help: true,
        }))
    }
}

impl Game {
    /// Loads a race into `library` at once: the track and cars it has not loaded yet, then the session on the grid.
    pub fn load(
        vfs: &dyn Vfs,
        renderer: &mut Renderer,
        library: &mut Library,
        setup: RaceSetup,
    ) -> Result<Game, String> {
        let mut load = RaceLoad::new(setup);
        loop {
            if let Some(game) = load.step(vfs, renderer, library)? {
                return Ok(game);
            }
        }
    }

    pub fn key(&mut self, key: KeyCode, down: bool) {
        if down && !self.keys.down.contains(&key) {
            match key {
                KeyCode::KeyC | KeyCode::Enter => self.camera.next_mode(),
                KeyCode::KeyH => self.show_help = !self.show_help,
                _ => {}
            }
        }
        self.keys.set(key, down);
    }

    /// Advances the race by `elapsed` real seconds and moves the camera.
    pub fn update(&mut self, elapsed: f64, aspect: f64) {
        let input = self.keys.player_input();
        let look_back = self.keys.held(&[KeyCode::KeyB, KeyCode::KeyV]);
        self.session.advance(elapsed, input);
        let state = &self.session.player().step.physics.state;
        let subject = Subject {
            position: state.position,
            forward: state.forward,
            rotation: state.orientation,
            speed: state.speed_mps,
        };
        let session = &self.session;
        let race = &session.race;
        self.view = Some(self.camera.update(
            elapsed.min(0.05),
            &CameraFrame {
                car: subject,
                aspect,
                phase: race.phase(),
                phase_elapsed: race.phase_elapsed(),
                look_back,
            },
            |x, z| session.ground(x, z),
        ));
    }

    /// The cars as the renderer draws them (`renderRace3d`).
    pub fn car_instances(&self) -> Vec<CarInstance> {
        let show_player = self.view.is_none_or(|v| v.show_player_car);
        let spatial = &self.session.track.spatial;
        self.session
            .racers
            .iter()
            .zip(&self.car_models)
            .enumerate()
            .filter(|(i, (r, _))| (show_player || !r.is_player) && self.session.is_racing(*i))
            .map(|(_, pair)| pair)
            .map(|(r, model)| {
                let st = &r.step.physics.state;
                let ground = spatial.ground(st.position[0], st.position[1] + 1.5, st.position[2]);
                let spin = st.wheels.iter().map(|w| w.spin_angle).sum::<f64>() * 0.25;
                let speed = st.wheels.iter().map(|w| w.angular_vel.abs()).fold(0.0, f64::max);
                CarInstance {
                    model: *model,
                    transform: from_quat_translation(st.orientation, st.position),
                    wheel_speed: speed as f32,
                    wheel_spin: spin as f32,
                    steering: st.steer_angle_rad as f32,
                    headlights: false,
                    braking: st.brake > 0.1,
                    reversing: st.gear < 0.0,
                    exhaust: st.boost_active,
                    paint_tint: [1.0; 3],
                    ground_y: if ground.hit {
                        ground.height as f32
                    } else {
                        (st.position[1] - 0.3) as f32
                    },
                }
            })
            .collect()
    }

    /// Draws the frame into `target`.
    pub fn render(
        &mut self,
        renderer: &mut Renderer,
        hud: &mut Hud,
        target: &fr3_render::wgpu::TextureView,
        width: u32,
        height: u32,
        fps: Option<f64>,
    ) {
        hud.show_help = self.show_help;
        hud.build(&self.session, width, height, fps);
        self.render_with(renderer, &hud.quads, target, width, height);
    }

    /// Draws the race with `overlay` in place of the HUD (a menu screen over the race).
    pub fn render_with(
        &mut self,
        renderer: &mut Renderer,
        overlay: &[fr3_render::OverlayQuad],
        target: &fr3_render::wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let Some(view) = self.view else {
            return;
        };
        let cars = self.car_instances();
        renderer.render(
            &RenderTarget {
                view: target,
                width,
                height,
            },
            &SceneView {
                view: view.view,
                projection: view.projection,
                fog: self.fog,
            },
            Some(self.track_model),
            &cars,
            overlay,
        );
    }

    pub fn finished(&self) -> bool {
        self.session.race.phase() == RacePhase::Finished
    }
}
