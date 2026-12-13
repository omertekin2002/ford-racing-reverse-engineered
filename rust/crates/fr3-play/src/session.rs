//! A playable race: the player's car driven by keyboard input and five AI rivals, stepped frame by frame through the
//! same fr3-physics functions as the headless race sweep. A port of `FordRacing3App.loadRace` and `stepRace` from
//! `engine/src/app.ts`, without the audio and the menus.
//!
//! The race steps at a fixed 60 Hz (the sweep's and the oracles' step), however fast frames come, so a race plays
//! the same at any frame rate.

use std::cell::RefCell;
use std::collections::HashMap;

use fr3_formats::databases::{
    CameraDefinition, Database, DraftingTables, GameSettings, RacingLine, ResolvedCarConfig, SurfaceRecord,
    TrackGroupValues, TrackRecord, VehicleDatabases, decode_database_text, load_drafting_tables,
    load_vehicle_databases, parse_camera_database, parse_game_data, parse_racing_line, parse_surface_database,
    parse_track_database, parse_track_group_values, resolve_car_config,
};
use fr3_formats::scene::{parse_3dobjdb, parse_bininfo};
use fr3_formats::xbx::{XbxVertexOptions, parse_xbx};
use fr3_physics::VehicleOptions;
use fr3_physics::ai::{AiCarLimits, AiDifficulty, AiDriver, AiDriverOptions, limits_road, measure_ai_car_limits};
use fr3_physics::race::{
    CarControl, DRAFTING_CARS, DRAFTING_LAPS, ELIMINATION_LAPS, OVERTAKE_LAPS, OvertakeRules, RaceEntrant, RaceManager,
    RaceMode, RaceObservation, RaceOptions, RacePhase, RaceStanding, ai_power_multiplier, drafting_rules, js_round,
    overtake_car_group,
};
use fr3_physics::race_step::{
    AI_GRID_HOLD_THROTTLE, RaceStepRacer, ai_control_to_driving_input, apply_overtake_recycle, drive_ai_racer,
    grid_hold_input, hold_on_grid, observe, overtake_top_speed, resolve_racer_collisions,
    resolve_track_difficulty_scales, sample_racers, update_ai_recovery,
};
use fr3_physics::sim::DrivingInput;
use fr3_physics::sweep::{SWEEP_COUNTDOWN_STEP, SWEEP_DT, SWEEP_LINEUP, sweep_ground};
use fr3_physics::track_spatial::{TrackSpatial, TrackSpatialOptions};
use fr3_vfs::Vfs;

/// `BOOST_BURN_SECONDS`: a RACELINE burn lasts as long as the physics burns it.
const BOOST_BURN_SECONDS: f64 = 7.0;
/// Most fixed steps one frame may run, so a stalled tab doesn't spiral.
const MAX_STEPS_PER_FRAME: u32 = 6;

/// The modes this build races: every [`RaceMode`], as the TypeScript build's `SUPPORTED_RACE_MODES`. The menus, quick
/// races, `?mode=`, `--mode` and the cups read this list; a mode left out of it (none now) keeps its CMODE button
/// hidden and locks every cup with a round of it.
pub const PLAYABLE_MODES: [RaceMode; 6] = [
    RaceMode::Racing,
    RaceMode::RacingBoost,
    RaceMode::Elimination,
    RaceMode::Raceline,
    RaceMode::Overtake,
    RaceMode::Drafting,
];

/// The mode a RULES.DAT name plays, if this build races it ([`PLAYABLE_MODES`]).
pub fn playable_mode(name: &str) -> Option<RaceMode> {
    RaceMode::parse(name).filter(|mode| PLAYABLE_MODES.contains(mode))
}

/// What to race.
#[derive(Clone, Debug, PartialEq)]
pub struct RaceSetup {
    pub track: String,
    pub car: String,
    /// The player's livery; `None`, or one the car does not have, races its first.
    pub livery: Option<String>,
    /// The AI cars; empty picks the race sweep's lineup without the player's car.
    pub opponents: Vec<String>,
    pub laps: f64,
    pub mode: RaceMode,
    /// 0 easy, 1 medium, 2 hard.
    pub difficulty: usize,
    pub automatic: bool,
    /// Let the AI drive the player's car too (for unattended runs and benchmarks).
    pub autopilot: bool,
    /// How many of the lineup race when `opponents` is empty (ROPT.UI OPPONENTS, 0..=5); DRAFTING always races 5.
    pub opponent_count: usize,
    /// The AI's catch-up (ROPT.UI CATCH UP); OVERTAKE never has it.
    pub catch_up: bool,
}

impl Default for RaceSetup {
    fn default() -> Self {
        RaceSetup {
            track: "ENGAF".to_owned(),
            car: "FORD_GT".to_owned(),
            livery: None,
            opponents: Vec::new(),
            laps: 3.0,
            mode: RaceMode::Racing,
            difficulty: 1,
            automatic: true,
            autopilot: false,
            opponent_count: 5,
            catch_up: true,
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
    /// OVERTAKE's tuning tables (`DATA/ASCII/TUNING/OT_*.DAT`); a missing file is an empty table, as in TypeScript.
    pub overtake: OvertakeTables,
    /// DRAFTING's tuning tables (`DRTIME.DAT`, `DRMOD.DAT`); a missing file is an empty table, as in TypeScript.
    pub drafting: DraftingTables,
    /// The cars' AI limits: a pack set's [`AI_LIMITS`] table, and the cars measured since.
    pub ai_limits: AiLimits,
}

/// The file in a pack set's base pack with its cars' AI limits, measured when the packs were written (see
/// [`AiLimits`]).
pub const AI_LIMITS: &str = "AILIMITS.TXT";

/// Each car's AI braking and cornering limits by car id (`measureAiCarLimits`). Measuring drives the car on a test
/// road, 30 to 60 ms a car natively, for each of a race's six cars, so a pack set carries them measured (the same
/// function on the same data, bit for bit the same in WebAssembly), and a car not in the table is measured once and
/// kept for the races after.
#[derive(Default)]
pub struct AiLimits(RefCell<HashMap<String, Option<AiCarLimits>>>);

impl AiLimits {
    /// Reads [`AiLimits::write`]'s lines: `<CAR_ID> <braking> <cornering>` as the f64s' bits in hex, or
    /// `<CAR_ID> -` for a car with no limits. Lines it cannot read are skipped (those cars are measured).
    pub fn parse(text: &str) -> AiLimits {
        let bits = |word: &str| u64::from_str_radix(word, 16).ok().map(f64::from_bits);
        let mut map = HashMap::new();
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let limits = match words[..] {
                [_, "-"] => None,
                [_, braking, cornering] => match (bits(braking), bits(cornering)) {
                    (Some(braking), Some(cornering)) => Some(AiCarLimits { braking, cornering }),
                    _ => continue,
                },
                _ => continue,
            };
            map.insert(words[0].to_uppercase(), limits);
        }
        AiLimits(RefCell::new(map))
    }

    pub fn write(&self) -> String {
        let map = self.0.borrow();
        let mut ids: Vec<&String> = map.keys().collect();
        ids.sort();
        ids.iter()
            .map(|id| match map[*id] {
                Some(l) => format!("{id} {:016x} {:016x}\n", l.braking.to_bits(), l.cornering.to_bits()),
                None => format!("{id} -\n"),
            })
            .collect()
    }

    pub fn len(&self) -> usize {
        self.0.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }

    /// The car's limits, measured if they are not known yet.
    pub fn get(&self, config: &ResolvedCarConfig<'_>) -> Result<Option<AiCarLimits>, String> {
        let id = config.car.id.to_uppercase();
        if let Some(limits) = self.0.borrow().get(&id) {
            return Ok(*limits);
        }
        let limits = measure_ai_car_limits(config, &limits_road()).map_err(|e| format!("{}: {e:?}", config.car.id))?;
        self.0.borrow_mut().insert(id, limits);
        Ok(limits)
    }
}

/// `OvertakeTables`: OVERTAKE's time limit, target, spacings and AI blocking per track and car group.
#[derive(Default)]
pub struct OvertakeTables {
    pub time: Database<TrackGroupValues>,
    pub limit: Database<TrackGroupValues>,
    pub start_spacing: Database<TrackGroupValues>,
    pub race_spacing: Database<TrackGroupValues>,
    pub ai_mod: Database<TrackGroupValues>,
}

impl OvertakeTables {
    /// `OVERTAKE_TABLE_FILES`.
    pub const FILES: [&'static str; 5] = ["OT_TIME.DAT", "OTLIMIT.DAT", "OTSPC1.DAT", "OTSPC2.DAT", "OTMOD.DAT"];

    fn load(vfs: &dyn Vfs) -> Result<OvertakeTables, String> {
        let table = |file: &str| -> Result<Database<TrackGroupValues>, String> {
            let path = format!("DATA/ASCII/TUNING/{file}");
            if !vfs.exists(&path) {
                return Ok(Database::new());
            }
            parse_track_group_values(&read_text(vfs, &path)?).map_err(|e| format!("{path}: {e}"))
        };
        Ok(OvertakeTables {
            time: table(Self::FILES[0])?,
            limit: table(Self::FILES[1])?,
            start_spacing: table(Self::FILES[2])?,
            race_spacing: table(Self::FILES[3])?,
            ai_mod: table(Self::FILES[4])?,
        })
    }

    /// `overtakeRules`: the numbers for a track, the player car's `TIME_CAR_GROUP_TYPE` and a difficulty (0 to 2).
    pub fn rules(
        &self,
        track_id: &str,
        time_car_group: Option<&str>,
        difficulty: usize,
    ) -> Result<OvertakeRules, String> {
        let group = overtake_car_group(time_car_group);
        let slot = difficulty.min(2);
        let value = |name: &str, table: &Database<TrackGroupValues>| -> Result<f64, String> {
            table
                .get(&track_id.to_lowercase())
                .and_then(|row| row.car_groups.get(&group))
                .map(|v| v[slot])
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    format!(
                        "No OVERTAKE {name} value for track {track_id}, car group {}, difficulty {slot}",
                        if group.is_empty() { "(none)" } else { &group }
                    )
                })
        };
        Ok(OvertakeRules {
            time_limit: value("time", &self.time)?.max(1.0),
            required: js_round(value("limit", &self.limit)?).max(1.0),
            start_spacing: value("startSpacing", &self.start_spacing)?,
            race_spacing: value("raceSpacing", &self.race_spacing)?,
            ai_mod: value("aiMod", &self.ai_mod)?,
        })
    }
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
            overtake: OvertakeTables::load(vfs)?,
            drafting: load_drafting_tables(|path: &str| vfs.exists(path).then(|| read_text(vfs, path))).map_err(
                |e| match std::error::Error::source(&e) {
                    Some(cause) => format!("{e}: {cause}"),
                    None => e.to_string(),
                },
            )?,
            ai_limits: match vfs.read(AI_LIMITS) {
                Ok(bytes) => AiLimits::parse(&String::from_utf8_lossy(&bytes)),
                Err(_) => AiLimits::default(),
            },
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
    /// The engine's `TICKOVER_RPM` and the car's `CAR_SOUND_TYPE`, for the audio.
    pub tickover_rpm: Option<f64>,
    pub sound_type: Option<String>,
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
    events: Vec<SessionEvent>,
    /// ELIMINATION: the latest cut's HUD notice and the race seconds since it (`announceEliminations`).
    pub elimination_notice: Option<(String, f64)>,
    eliminations_seen: usize,
    /// DRAFTING: the latest catch's HUD callout (`announceCatches`).
    pub drafting_notice: Option<DraftingNotice>,
    catches_seen: usize,
    last_countdown: Option<&'static str>,
    last_gear: f64,
    last_boost_active: bool,
}

/// The AI cars `setup` races with `player`'s car: its `opponents`, or when none are given the race sweep's lineup
/// without the player's car, `opponent_count` of them.
pub fn race_opponents(setup: &RaceSetup, player: &str) -> Vec<String> {
    if setup.opponents.is_empty() {
        SWEEP_LINEUP
            .iter()
            .filter(|id| !id.eq_ignore_ascii_case(player))
            .take(if setup.mode == RaceMode::Drafting {
                DRAFTING_CARS - 1
            } else {
                setup.opponent_count.min(5)
            })
            .map(|id| (*id).to_owned())
            .collect()
    } else {
        setup.opponents.clone()
    }
}

/// DRAFTING: the latest catch's callout (`ActiveRace.draftingNotice`): the caught car's name, the race seconds since the
/// catch, and whether it extended the clock (every catch but the last).
#[derive(Clone, Debug, PartialEq)]
pub struct DraftingNotice {
    pub name: String,
    pub time: f64,
    pub extension: bool,
}

/// What the player hears happen during a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SessionEvent {
    /// A countdown step: 0 for "3", 1 for "2", 2 for "1", 3 for GO (`countdownStepSound`'s index).
    Countdown(i32),
    GearShift,
    Boost,
    /// An impact on the player's car, in N·s.
    Collision(f64),
}

impl RaceSession {
    /// `loadRace`: the player and the AI on the grid. The track is kept for the rest of the process.
    pub fn new(tables: &Tables, track: TrackData, setup: RaceSetup) -> Result<RaceSession, String> {
        RaceSession::on_track(tables, Box::leak(Box::new(track)), setup)
    }

    /// `loadRace` on a track already loaded (the menus keep each track they load).
    pub fn on_track(tables: &Tables, track: &'static TrackData, setup: RaceSetup) -> Result<RaceSession, String> {
        let spatial = &track.spatial;
        let player = resolve_car_config(&tables.vehicles, &setup.car).map_err(|e| e.to_string())?;
        let opponents = race_opponents(&setup, &player.car.id);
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
                top_speed: if setup.mode == RaceMode::Overtake {
                    overtake_top_speed(config)
                } else {
                    None
                },
            })
            .collect();
        let laps = match setup.mode {
            RaceMode::Elimination => ELIMINATION_LAPS,
            RaceMode::Overtake => OVERTAKE_LAPS,
            RaceMode::Drafting => DRAFTING_LAPS,
            _ => setup.laps,
        };
        let mut options = RaceOptions::new(track.line.clone(), entrants.clone(), laps, setup.mode);
        if setup.mode == RaceMode::Overtake {
            // The time limit, target and spacings for this track, the player car's group and the difficulty.
            let group = lineup[0].car.fields.time_car_group_type.as_deref();
            options.overtake = Some(tables.overtake.rules(&track.id, group, setup.difficulty)?);
        }
        let level = setup.difficulty.min(2);
        let fields = &tables.game.difficulty[level];
        if setup.mode == RaceMode::Drafting {
            // The clock (DRTIME) and the rivals' power (DRMOD, else GAMEDATA) for the same track, group and level.
            let group = lineup[0].car.fields.time_car_group_type.as_deref();
            options.drafting = Some(drafting_rules(
                &tables.drafting,
                &track.id,
                group,
                level,
                fields.ai_drafting_power_modifier.unwrap_or(f64::NAN),
            ));
        }
        options.ground = Some(Box::new(move |x, z| sweep_ground(spatial, x, z)));
        options.start_u = Some(0.02);
        options.intro_seconds = Some(1.4);
        options.countdown_step_seconds = Some(SWEEP_COUNTDOWN_STEP);
        if setup.mode == RaceMode::Raceline {
            options.boost_duration = Some(BOOST_BURN_SECONDS);
        }
        let overtake_block = options.overtake.map(|rules| rules.ai_mod);
        let race = RaceManager::new(options).map_err(|e| e.to_string())?;

        let difficulty = AiDifficulty::from(fields);
        let track_record = tables.tracks.get(&track.id.to_lowercase());
        let track_scales = resolve_track_difficulty_scales(track_record.map(|r| r.difficulty[level]));
        // DRAFTING's rivals race at the track's DRMOD power, else GAMEDATA's (`race.draftingRules?.aiPower`).
        let ai_power = race.drafting_rules().map_or_else(
            || {
                ai_power_multiplier(
                    setup.mode,
                    fields.ai_raceline_power_boost.unwrap_or(f64::NAN),
                    fields.ai_overtake_power_modifier.unwrap_or(f64::NAN),
                    fields.ai_drafting_power_modifier.unwrap_or(f64::NAN),
                )
            },
            |rules| rules.ai_power,
        );
        let line_heights = spatial.line_heights();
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
            let limits = tables.ai_limits.get(config)?;
            let ai = AiDriver::new(
                &track.line,
                AiDriverOptions {
                    track_scales: Some(track_scales),
                    mode: Some(setup.mode),
                    pack_slot: (!is_player).then(|| ((index as f64 - 1.0) / 4.0) * 2.0 - 1.0),
                    car_limits: limits,
                    line_heights: Some(line_heights.clone()),
                    power_multiplier: (!is_player).then_some(ai_power),
                    // OVERTAKE: the rivals block the player with the track's OTMOD strength.
                    overtake_block: overtake_block.filter(|_| !is_player),
                    ..AiDriverOptions::new(difficulty)
                },
            )
            .map_err(|e| e.to_string())?;
            let liveries = &config.car.liveries;
            let livery = if is_player {
                (setup.livery.as_ref())
                    .and_then(|picked| liveries.iter().find(|l| &l.livery_type == picked))
                    .or(liveries.first())
            } else {
                liveries.get(index % liveries.len().max(1))
            };
            racers.push(Racer {
                id: entrants[index].id.clone(),
                car_id: config.car.id.clone(),
                is_player,
                shape_folder: config.shape_folder.clone(),
                livery: livery.map(|l| l.livery_type.clone()),
                tickover_rpm: config.engine.fields.tickover_rpm,
                sound_type: config.car.fields.car_sound_type.clone(),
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
            events: Vec::new(),
            elimination_notice: None,
            eliminations_seen: 0,
            drafting_notice: None,
            catches_seen: 0,
            last_countdown: None,
            last_gear: 0.0,
            last_boost_active: false,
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
        // Cars an ELIMINATION cut knocked out leave the race: no stepping, collisions, AI traffic or rendering
        // (`racersStillRacing`).
        let racing: Vec<usize> = (0..self.racers.len())
            .filter(|&i| self.racers[i].is_player || !self.race.is_eliminated(&self.racers[i].id))
            .collect();
        let samples = sample_racers(spatial, line, racing.iter().map(|&i| &self.racers[i].step));
        let mode = self.setup.mode;
        let catch_up = self.setup.catch_up;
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
        let player_sample = racing.iter().position(|&i| self.racers[i].is_player);
        let mut observed = Vec::with_capacity(racing.len());
        for (k, &i) in racing.iter().enumerate() {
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
                // `aiReferenceGap`: OVERTAKE has no catch-up (it would hold the rivals around the player).
                let gap = (mode != RaceMode::Overtake && catch_up).then_some(gap);
                let ai = drive_ai_racer(&mut r.ai, &r.step, dt, &samples, k, gap, player_sample);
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
            observed.push((
                i,
                after.forward,
                after.speed_mps,
                observe(spatial, line, after.position),
            ));
        }
        if mobile {
            let events = &mut self.events;
            let race = &mut self.race;
            let player_index = racing.iter().position(|&i| self.racers[i].is_player);
            let ids: Vec<String> = racing.iter().map(|&i| self.racers[i].id.clone()).collect();
            let mut bodies: Vec<_> = self
                .racers
                .iter_mut()
                .enumerate()
                .filter(|(i, _)| racing.contains(i))
                .map(|(_, r)| &mut r.step.physics)
                .collect();
            resolve_racer_collisions(&mut bodies, |a, b, impulse| {
                if impulse > 150.0 && (Some(a) == player_index || Some(b) == player_index) {
                    events.push(SessionEvent::Collision(impulse));
                }
                // DRAFTING: a hit refills the rival's bar (the race ignores it in other modes).
                race.report_contact(&ids[a], &ids[b], impulse);
            });
        }
        let observations: Vec<RaceObservation<'_>> = observed
            .iter()
            .map(|&(i, forward, speed, track)| RaceObservation {
                id: &self.racers[i].id,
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
        if let Some((_, time)) = &mut self.elimination_notice {
            *time += dt;
        }
        let cuts = self.race.eliminations();
        if cuts.len() > self.eliminations_seen {
            let new = &cuts[self.eliminations_seen..];
            let text = if new.iter().any(|e| e.is_player) {
                "YOU ARE ELIMINATED".to_owned()
            } else {
                let names: Vec<String> = new
                    .iter()
                    .filter_map(|e| self.racers.iter().find(|r| r.id == e.id))
                    .map(|r| display_name(&r.car_id))
                    .collect();
                format!("{} ELIMINATED", names.join(", "))
            };
            self.eliminations_seen = cuts.len();
            self.elimination_notice = Some((text, 0.0));
        }
        self.announce_catches(dt);
        // The player's sounds (`stepRace`): countdown steps, gear changes, boost starts and impacts.
        let label = self.race.countdown_label();
        if label != self.last_countdown {
            if let Some(label) = label {
                self.events.push(SessionEvent::Countdown(match label {
                    "3" => 0,
                    "2" => 1,
                    "1" => 2,
                    _ => 3,
                }));
            }
            self.last_countdown = label;
        }
        let state = &self.racers[0].step.physics.state;
        if state.gear != self.last_gear && mobile {
            self.events.push(SessionEvent::GearShift);
        }
        self.last_gear = state.gear;
        if state.boost_active && !self.last_boost_active {
            self.events.push(SessionEvent::Boost);
        }
        self.last_boost_active = state.boost_active;
        if state.last_impact_impulse > 150.0 {
            self.events.push(SessionEvent::Collision(state.last_impact_impulse));
        }
        self.steps += 1;
    }

    /// DRAFTING: the callout for a new catch (`announceCatches`): the caught car's name, and TIME EXTENSION! unless it
    /// was the last.
    fn announce_catches(&mut self, dt: f64) {
        if let Some(notice) = &mut self.drafting_notice {
            notice.time += dt;
        }
        let Some(status) = self.race.drafting() else { return };
        if status.catches.len() == self.catches_seen {
            return;
        }
        let latest = &status.catches[status.catches.len() - 1];
        self.catches_seen = status.catches.len();
        self.drafting_notice = Some(DraftingNotice {
            name: self
                .racers
                .iter()
                .find(|r| r.id == latest.id)
                .map_or_else(|| latest.id.clone(), |r| display_name(&r.car_id)),
            time: 0.0,
            extension: status.caught < status.rivals,
        });
    }

    /// Takes the sound events of the steps run since the last call.
    pub fn take_events(&mut self) -> Vec<SessionEvent> {
        std::mem::take(&mut self.events)
    }

    /// Whether a car is still in the race (not knocked out of an ELIMINATION race).
    pub fn is_racing(&self, index: usize) -> bool {
        let r = &self.racers[index];
        r.is_player || !self.race.is_eliminated(&r.id)
    }

    /// The ground height under a point (`ground`), for the camera.
    pub fn ground(&self, x: f64, z: f64) -> Option<f64> {
        sweep_ground(&self.track.spatial, x, z)
    }
}

/// A record id as the menus and HUD show it: `FORD_GT` reads `FORD GT`.
pub fn display_name(id: &str) -> String {
    id.replace('_', " ").to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_limits_tables_round_trip_and_skip_what_they_cannot_read() {
        let text = "FORD_GT 4024000000000000 bff0000000000000\nmodel_t -\nBROKEN zz 1\nSHORT\n";
        let table = AiLimits::parse(text);
        assert_eq!(table.len(), 2);
        let map = table.0.borrow();
        assert_eq!(
            map["FORD_GT"],
            Some(AiCarLimits {
                braking: 10.0,
                cornering: -1.0
            })
        );
        assert_eq!(map["MODEL_T"], None);
        drop(map);
        assert_eq!(table.write(), "FORD_GT 4024000000000000 bff0000000000000\nMODEL_T -\n");
    }
}
