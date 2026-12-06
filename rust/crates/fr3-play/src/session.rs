//! A playable race: the player's car driven by keyboard input and five AI rivals, stepped frame by frame through the
//! same fr3-physics functions as the headless race sweep. A port of `FordRacing3App.loadRace` and `stepRace` from
//! `engine/src/app.ts`, without the audio and the menus.
//!
//! The race steps at a fixed 60 Hz (the sweep's and the oracles' step), however fast frames come, so a race plays
//! the same at any frame rate.

use fr3_formats::databases::{
    CameraDefinition, Database, GameSettings, RacingLine, SurfaceRecord, TrackRecord, VehicleDatabases,
    decode_database_text, load_vehicle_databases, parse_camera_database, parse_game_data, parse_racing_line,
    parse_surface_database, parse_track_database, resolve_car_config,
};
use fr3_formats::scene::{parse_3dobjdb, parse_bininfo};
use fr3_formats::xbx::{XbxVertexOptions, parse_xbx};
use fr3_physics::VehicleOptions;
use fr3_physics::ai::{AiDifficulty, AiDriver, AiDriverOptions, limits_road, measure_ai_car_limits};
use fr3_physics::race::{
    CarControl, RaceEntrant, RaceManager, RaceMode, RaceObservation, RaceOptions, RacePhase, RaceStanding,
    ai_power_multiplier,
};
use fr3_physics::race_step::{
    AI_GRID_HOLD_THROTTLE, RaceStepRacer, ai_control_to_driving_input, apply_overtake_recycle, drive_ai_racer,
    grid_hold_input, hold_on_grid, observe, resolve_racer_collisions, resolve_track_difficulty_scales, sample_racers,
    update_ai_recovery,
};
use fr3_physics::sim::DrivingInput;
use fr3_physics::sweep::{SWEEP_COUNTDOWN_STEP, SWEEP_DT, SWEEP_LINEUP, sweep_ground};
use fr3_physics::track_spatial::{TrackSpatial, TrackSpatialOptions};
use fr3_vfs::Vfs;

/// `BOOST_BURN_SECONDS`: a RACELINE burn lasts as long as the physics burns it.
const BOOST_BURN_SECONDS: f64 = 7.0;
/// Most fixed steps one frame may run, so a stalled tab doesn't spiral.
const MAX_STEPS_PER_FRAME: u32 = 6;

/// What to race.
#[derive(Clone, Debug)]
pub struct RaceSetup {
    pub track: String,
    pub car: String,
    /// The AI cars; empty picks the race sweep's lineup without the player's car.
    pub opponents: Vec<String>,
    pub laps: f64,
    /// RACING, RACING_BOOST or RACELINE.
    pub mode: RaceMode,
    /// 0 easy, 1 medium, 2 hard.
    pub difficulty: usize,
    pub automatic: bool,
    /// Let the AI drive the player's car too (for unattended runs and benchmarks).
    pub autopilot: bool,
}

impl Default for RaceSetup {
    fn default() -> Self {
        RaceSetup {
            track: "ENGAF".to_owned(),
            car: "FORD_GT".to_owned(),
            opponents: Vec::new(),
            laps: 3.0,
            mode: RaceMode::Racing,
            difficulty: 1,
            automatic: true,
            autopilot: false,
        }
    }
}

/// The databases a race reads.
pub struct Tables {
    pub vehicles: VehicleDatabases,
    pub tracks: Database<TrackRecord>,
    pub surfaces: Database<SurfaceRecord>,
    pub game: GameSettings,
    pub cameras: Vec<CameraDefinition>,
}

pub fn read_text(vfs: &dyn Vfs, path: &str) -> Result<String, String> {
    vfs.read_unpacked(path)
        .map(|bytes| decode_database_text(&bytes))
        .map_err(|error| format!("{path}: {error}"))
}

impl Tables {
    pub fn load(vfs: &dyn Vfs) -> Result<Tables, String> {
        let vehicles = load_vehicle_databases(|path: &str| vfs.read_unpacked(path).map(|b| decode_database_text(&b)))
            .map_err(|e| format!("vehicle databases: {e}"))?;
        let parse = |path: &str| read_text(vfs, path);
        Ok(Tables {
            vehicles,
            tracks: parse_track_database(&parse("DATA/ASCII/TRACKS.DAT")?).map_err(|e| format!("TRACKS.DAT: {e}"))?,
            surfaces: parse_surface_database(&parse("DATA/ASCII/SURFACE.DAT")?)
                .map_err(|e| format!("SURFACE.DAT: {e}"))?,
            game: parse_game_data(&parse("DATA/ASCII/GAMEDATA.DAT")?).map_err(|e| format!("GAMEDATA.DAT: {e}"))?,
            cameras: parse_camera_database(&parse("DATA/ASCII/CAMERAS/CAMERAS.DAT")?)
                .map_err(|e| format!("CAMERAS.DAT: {e}"))?,
        })
    }
}

/// The track a race runs on: its collision world and racing line, which the race and AI borrow for the rest of the
/// process (each loaded race keeps its track, a few megabytes).
pub struct TrackData {
    pub id: String,
    pub spatial: TrackSpatial,
    pub line: RacingLine,
    /// The track config's text, if it has one (`3DDATA/TRACKS/CONFIGS/<id>.cfg`).
    pub config: Option<String>,
}

impl TrackData {
    pub fn load(vfs: &dyn Vfs, tables: &Tables, id: &str) -> Result<TrackData, String> {
        let dir = format!("3DDATA/TRACKS/{id}");
        let read = |name: &str| {
            let path = format!("{dir}/{name}");
            vfs.read_unpacked(&path).map_err(|error| format!("{path}: {error}"))
        };
        let (objects, vertices, info, scene) = (
            read("3dobjs.xbx")?,
            read("3dobjsp.xbx")?,
            read("bininfo.bin")?,
            read("3dobjdb.bin")?,
        );
        let line = parse_racing_line(&read_text(vfs, &format!("DATA/ASCII/TRACKS/{id}.DAT"))?)
            .map_err(|e| format!("{id} racing line: {e}"))?;
        let model =
            parse_xbx(&objects, &vertices, XbxVertexOptions::default()).map_err(|e| format!("{id} XBX: {e}"))?;
        let info = parse_bininfo(&info).map_err(|e| format!("{id} bininfo: {e}"))?;
        let scene = parse_3dobjdb(&scene, Some(&info)).map_err(|e| format!("{id} 3dobjdb: {e}"))?;
        let default_surface = tables
            .tracks
            .get(&id.to_lowercase())
            .and_then(|record| record.fields.default_track_surface.clone())
            .unwrap_or_default();
        let options = TrackSpatialOptions {
            surfaces: Some(&tables.surfaces),
            default_surface_name: &default_surface,
            ..TrackSpatialOptions::default()
        };
        let spatial = TrackSpatial::new(&model, Some(&scene), &line, options);
        let config_path = format!("3DDATA/TRACKS/CONFIGS/{id}.cfg");
        let config = vfs
            .exists(&config_path)
            .then(|| read_text(vfs, &config_path))
            .transpose()?;
        Ok(TrackData {
            id: id.to_uppercase(),
            spatial,
            line,
            config,
        })
    }
}

/// One car in the race.
pub struct Racer {
    pub id: String,
    pub car_id: String,
    pub is_player: bool,
    /// `3DDATA/CARS/<shape>`.
    pub shape_folder: String,
    pub livery: Option<String>,
    pub step: RaceStepRacer,
    pub ai: AiDriver<'static>,
    last_lap: f64,
}

/// What the player presses this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerInput {
    pub throttle: f64,
    pub brake: f64,
    /// -1 (left) to 1 (right).
    pub steer: f64,
    pub handbrake: bool,
    pub boost: bool,
    pub gear_up: bool,
    pub gear_down: bool,
    pub reset: bool,
}

/// A race in progress.
pub struct RaceSession {
    pub track: &'static TrackData,
    pub race: RaceManager<'static>,
    pub racers: Vec<Racer>,
    pub setup: RaceSetup,
    /// Seconds of real time not yet stepped.
    accumulator: f64,
    /// Fixed steps run so far.
    pub steps: u64,
    /// Edge-triggered presses wait for the next fixed step.
    pending: PlayerInput,
}

impl RaceSession {
    /// `loadRace`: the player and the AI on the grid. The track is kept for the rest of the process.
    pub fn new(tables: &Tables, track: TrackData, setup: RaceSetup) -> Result<RaceSession, String> {
        let track: &'static TrackData = Box::leak(Box::new(track));
        let spatial = &track.spatial;
        if !matches!(
            setup.mode,
            RaceMode::Racing | RaceMode::RacingBoost | RaceMode::Raceline
        ) {
            return Err(format!(
                "{} races are not playable in the Rust build yet",
                setup.mode.name()
            ));
        }
        let player = resolve_car_config(&tables.vehicles, &setup.car).map_err(|e| e.to_string())?;
        let opponents: Vec<String> = if setup.opponents.is_empty() {
            SWEEP_LINEUP
                .iter()
                .filter(|id| !id.eq_ignore_ascii_case(&player.car.id))
                .take(5)
                .map(|id| (*id).to_owned())
                .collect()
        } else {
            setup.opponents.clone()
        };
        let mut lineup = vec![player];
        for id in &opponents {
            lineup.push(resolve_car_config(&tables.vehicles, id).map_err(|e| e.to_string())?);
        }
        let entrants: Vec<RaceEntrant> = lineup
            .iter()
            .enumerate()
            .map(|(index, config)| RaceEntrant {
                id: if index == 0 {
                    "player".to_owned()
                } else {
                    format!("ai-{index}")
                },
                car_id: config.car.id.clone(),
                is_player: index == 0,
                top_speed: None,
            })
            .collect();
        let mut options = RaceOptions::new(track.line.clone(), entrants.clone(), setup.laps, setup.mode);
        options.ground = Some(Box::new(move |x, z| sweep_ground(spatial, x, z)));
        options.start_u = Some(0.02);
        options.intro_seconds = Some(1.4);
        options.countdown_step_seconds = Some(SWEEP_COUNTDOWN_STEP);
        if setup.mode == RaceMode::Raceline {
            options.boost_duration = Some(BOOST_BURN_SECONDS);
        }
        let race = RaceManager::new(options).map_err(|e| e.to_string())?;

        let level = setup.difficulty.min(2);
        let fields = &tables.game.difficulty[level];
        let difficulty = AiDifficulty::from(fields);
        let track_record = tables.tracks.get(&track.id.to_lowercase());
        let track_scales = resolve_track_difficulty_scales(track_record.map(|r| r.difficulty[level]));
        let ai_power = ai_power_multiplier(
            setup.mode,
            fields.ai_raceline_power_boost.unwrap_or(f64::NAN),
            fields.ai_overtake_power_modifier.unwrap_or(f64::NAN),
        );
        let line_heights = spatial.line_heights();
        let road = limits_road();
        let mut racers = Vec::with_capacity(lineup.len());
        for (index, config) in lineup.iter().enumerate() {
            let slot = &race.grid()[index];
            let is_player = index == 0;
            let mut physics = fr3_physics::sim::Vehicle::new(
                config,
                VehicleOptions {
                    automatic: Some(if is_player { setup.automatic } else { true }),
                    power_multiplier: (!is_player).then_some(ai_power),
                    ..VehicleOptions::default()
                },
                spatial,
                [slot.position[0], slot.position[1] + 0.05, slot.position[2]],
                fr3_physics::jsmath::atan2(slot.forward[0], slot.forward[2]),
            )
            .map_err(|e| format!("{}: {e:?}", config.car.id))?;
            // RACELINE's only boost is the player's line energy: no car starts with the physics' two charges.
            if setup.mode == RaceMode::Raceline {
                physics.state.boost_charges = 0.0;
            }
            let limits = measure_ai_car_limits(config, &road).map_err(|e| format!("{}: {e:?}", config.car.id))?;
            let ai = AiDriver::new(
                &track.line,
                AiDriverOptions {
                    track_scales: Some(track_scales),
                    mode: Some(setup.mode),
                    pack_slot: (!is_player).then(|| ((index as f64 - 1.0) / 4.0) * 2.0 - 1.0),
                    car_limits: limits,
                    line_heights: Some(line_heights.clone()),
                    power_multiplier: (!is_player).then_some(ai_power),
                    ..AiDriverOptions::new(difficulty)
                },
            )
            .map_err(|e| e.to_string())?;
            let liveries = &config.car.liveries;
            let livery = if is_player {
                liveries.first()
            } else {
                liveries.get(index % liveries.len().max(1))
            };
            racers.push(Racer {
                id: entrants[index].id.clone(),
                car_id: config.car.id.clone(),
                is_player,
                shape_folder: config.shape_folder.clone(),
                livery: livery.map(|l| l.livery_type.clone()),
                step: RaceStepRacer::new(physics),
                ai,
                last_lap: 1.0,
            });
        }
        Ok(RaceSession {
            track,
            race,
            racers,
            setup,
            accumulator: 0.0,
            steps: 0,
            pending: PlayerInput::default(),
        })
    }

    pub fn player(&self) -> &Racer {
        &self.racers[0]
    }

    pub fn player_standing(&self) -> Option<RaceStanding> {
        self.race.standings().into_iter().find(|s| s.entrant.is_player)
    }

    /// Advances real time by `elapsed` seconds, running as many fixed steps as are due. Returns the steps run.
    pub fn advance(&mut self, elapsed: f64, input: PlayerInput) -> u32 {
        self.pending.gear_up |= input.gear_up;
        self.pending.gear_down |= input.gear_down;
        self.pending.reset |= input.reset;
        self.accumulator = (self.accumulator + elapsed.max(0.0)).min(SWEEP_DT * f64::from(MAX_STEPS_PER_FRAME));
        let mut steps = 0;
        while self.accumulator >= SWEEP_DT {
            self.accumulator -= SWEEP_DT;
            let edges = std::mem::take(&mut self.pending);
            self.step(PlayerInput {
                gear_up: edges.gear_up,
                gear_down: edges.gear_down,
                reset: edges.reset,
                ..input
            });
            steps += 1;
        }
        steps
    }

    /// One fixed step of the whole race (`stepRace`).
    pub fn step(&mut self, input: PlayerInput) {
        let dt = SWEEP_DT;
        let spatial = &self.track.spatial;
        let line = &self.track.line;
        let mobile = self.race.can_move();
        let phase = self.race.phase();
        let phase_elapsed = self.race.phase_elapsed();
        let standings = self.race.standings();
        let player_progress = standings
            .iter()
            .find(|s| s.entrant.is_player)
            .map_or(0.0, |s| s.progress);
        let samples = sample_racers(spatial, line, self.racers.iter().map(|r| &r.step));
        let mode = self.setup.mode;
        let driving = DrivingInput {
            throttle: input.throttle,
            brake: input.brake,
            steer: input.steer,
            handbrake: input.handbrake,
            // `playerDrivingInput`: boost only where the mode has one.
            boost: input.boost && matches!(mode, RaceMode::RacingBoost | RaceMode::Raceline),
            gear_up_pressed: input.gear_up,
            gear_down_pressed: input.gear_down,
            reset_pressed: input.reset,
            is_analog_steer: false,
        };
        let mut observed = Vec::with_capacity(self.racers.len());
        for i in 0..self.racers.len() {
            let autopilot = self.setup.autopilot;
            let r = &mut self.racers[i];
            let mut raceline_ready = false;
            let control = if !mobile {
                grid_hold_input(if r.is_player && !autopilot {
                    input.throttle
                } else {
                    AI_GRID_HOLD_THROTTLE
                })
            } else if r.is_player && !autopilot && phase != RacePhase::Finished {
                raceline_ready = mode == RaceMode::Raceline && self.race.can_start_boost(&r.id);
                driving
            } else {
                if !r.is_player {
                    update_ai_recovery(&mut r.step, spatial, dt, phase, phase_elapsed);
                }
                let standing = standings.iter().find(|s| s.entrant.id == r.id);
                let gap = (standing.map_or(0.0, |s| s.progress) - player_progress) * line.length;
                let ai = drive_ai_racer(&mut r.ai, &r.step, dt, &samples, i, Some(gap));
                let out = if r.is_player && !autopilot {
                    self.race.finish_control(
                        CarControl {
                            throttle: input.throttle,
                            brake: input.brake,
                            steer: input.steer,
                            handbrake: input.handbrake,
                            boost: false,
                            power_multiplier: 1.0,
                            drive_direction: 1.0,
                        },
                        ai,
                    )
                } else {
                    ai
                };
                let state = &r.step.physics.state;
                ai_control_to_driving_input(&out, state.gear, state.speed_mps)
            };
            // RACELINE: a full energy bar is the player's one physics charge; the press that burns it spends it.
            if r.is_player && mode == RaceMode::Raceline {
                r.step.physics.state.boost_charges = if raceline_ready { 1.0 } else { 0.0 };
            }
            r.step.physics.step(spatial, dt, &control);
            if raceline_ready && r.step.physics.state.boost_charges == 0.0 {
                self.race.try_boost(&r.id);
            }
            if !mobile {
                let slot = &self.race.grid()[i];
                hold_on_grid(&mut r.step.physics, spatial, slot.position, slot.forward);
            }
            let after = &r.step.physics.state;
            observed.push((after.forward, after.speed_mps, observe(spatial, line, after.position)));
        }
        if mobile {
            let mut bodies: Vec<_> = self.racers.iter_mut().map(|r| &mut r.step.physics).collect();
            resolve_racer_collisions(&mut bodies, |_, _, _| {});
        }
        let observations: Vec<RaceObservation<'_>> = observed
            .iter()
            .zip(&self.racers)
            .map(|(&(forward, speed, track), r)| RaceObservation {
                id: &r.id,
                forward,
                speed,
                track,
            })
            .collect();
        self.race.update(dt, &observations);
        for recycle in self.race.take_recycles() {
            if let Some(r) = self.racers.iter_mut().find(|r| r.id == recycle.id) {
                apply_overtake_recycle(&mut r.step, Some(&mut r.ai), spatial, &recycle);
            }
        }
        if mode == RaceMode::RacingBoost {
            for s in self.race.standings() {
                if let Some(r) = self.racers.iter_mut().find(|r| r.id == s.entrant.id)
                    && s.lap > r.last_lap
                {
                    r.last_lap = s.lap;
                    r.step.physics.replenish_boost(s.completed_laps, self.setup.laps);
                }
            }
        }
        self.steps += 1;
    }

    /// The ground height under a point (`ground`), for the camera.
    pub fn ground(&self, x: f64, z: f64) -> Option<f64> {
        sweep_ground(&self.track.spatial, x, z)
    }
}
