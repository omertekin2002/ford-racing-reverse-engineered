//! The playable race: the session, its models on the GPU, the camera and the HUD, with keyboard input. The same
//! code runs natively and in the browser; only the window, the event loop and file access differ (see `app`).

use std::collections::HashMap;

use fr3_formats::dxt::parse_textures_dxt;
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

pub struct Game {
    pub session: RaceSession,
    pub camera: CameraController,
    pub view: Option<CameraView>,
    track_model: ModelHandle,
    car_models: Vec<ModelHandle>,
    pub hud: Hud,
    fog: Fog,
    pub keys: Keys,
    pub show_fps: bool,
    pub frame_times: FrameTimes,
}

impl Game {
    /// Loads a race: tables, track, cars, models, fonts.
    pub fn load(vfs: &dyn Vfs, renderer: &mut Renderer, setup: RaceSetup) -> Result<Game, String> {
        let tables = Tables::load(vfs)?;
        let track_id = setup.track.to_uppercase();
        let track = TrackData::load(vfs, &tables, &track_id)?;
        let fog = track.config.as_deref().and_then(Fog::parse_config).unwrap_or_default();
        let session = RaceSession::new(&tables, track, setup)?;
        let track_model = load_model(vfs, renderer, &format!("3DDATA/TRACKS/{track_id}"), None, true)?;
        let mut cache: HashMap<(String, Option<String>), ModelHandle> = HashMap::new();
        let mut car_models = Vec::new();
        for racer in &session.racers {
            let key = (racer.shape_folder.to_lowercase(), racer.livery.clone());
            let model = match cache.get(&key) {
                Some(model) => *model,
                None => {
                    let model = load_model(vfs, renderer, &racer.shape_folder, racer.livery.as_deref(), false)?;
                    cache.insert(key, model);
                    model
                }
            };
            car_models.push(model);
        }
        let hud = Hud::new(vfs, renderer)?;
        Ok(Game {
            camera: CameraController::new(&tables.cameras),
            session,
            view: None,
            track_model,
            car_models,
            hud,
            fog,
            keys: Keys::default(),
            show_fps: false,
            frame_times: FrameTimes::default(),
        })
    }

    pub fn key(&mut self, key: KeyCode, down: bool) {
        if down && !self.keys.down.contains(&key) {
            match key {
                KeyCode::KeyC | KeyCode::Enter => self.camera.next_mode(),
                KeyCode::KeyH => self.hud.show_help = !self.hud.show_help,
                KeyCode::KeyF => self.show_fps = !self.show_fps,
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
            .filter(|(r, _)| show_player || !r.is_player)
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
    pub fn render(&mut self, renderer: &mut Renderer, target: &fr3_render::wgpu::TextureView, width: u32, height: u32) {
        let Some(view) = self.view else {
            return;
        };
        let cars = self.car_instances();
        let fps = self.show_fps.then_some(self.frame_times.fps);
        self.hud.build(&self.session, width, height, fps);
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
            &self.hud.quads,
        );
    }

    pub fn finished(&self) -> bool {
        self.session.race.phase() == RacePhase::Finished
    }
}
