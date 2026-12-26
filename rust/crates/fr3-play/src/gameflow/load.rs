//! From the choices of the menus to a race that can start: files are read and given to simulation, renderer and sound (0x49f610).

use std::sync::Arc;

use fr3_career::Career;
use fr3_career::race_setup::{Entrant, Flow, Race};
use fr3_formats::data::cars::Databases;
use fr3_formats::data::tracks::{self, Track};
use fr3_formats::data::{cameras, races, rules};
use fr3_formats::{dxt, scene, xbx};
use fr3_sim::collision::props;
use fr3_sim::create::{Gate, ModeShapes, Setup};
use fr3_sim::data::{CameraRecord, CameraSet, CarModel, EffectSet, PropModel, records, track_line};
use fr3_sim::effects::Before;
use fr3_sim::effects::files::{car_model, effect_set};
use fr3_sim::modes::tokens;
use fr3_sim::replay::Recording;
use fr3_sim::track::grid;
use fr3_sim::track::ground::{Geometry, SURFACE_NAMES, TrackFiles};
use fr3_sim::world::modes::mode;
use fr3_sim::world::race::{Difficulty, Participant, PlayerSettings, RaceRecord};
use fr3_sim::world::{CarRecordId, Generators, Records, TrackLine};

use crate::files::Files;

/// The five files of a set of models.
const SET: [&str; 5] = [
    "BININFO.BIN",
    "3DOBJDB.BIN",
    "3DOBJS.XBX",
    "3DOBJSP.XBX",
    "TEXTURES.DXT",
];

/// The tables that are the same for every race. The original reads them at its start (0x4f9c90).
struct Tables {
    records: Records,
    databases: Databases,
    tracks: Vec<Track>,
    game: rules::GameData,
    cameras: Vec<cameras::Camera>,
    viewports: [cameras::ViewportSet; 3],
    shapes: ModeShapes,
    car_cameras: Vec<CameraRecord>,
    generic_box: [fr3_base::Vec3; 2],
}

/// The track that was loaded last. A race on it that is made again uses it as it is.
struct LoadedTrack {
    name: String,
    /// Place in [`Tables::tracks`].
    number: usize,
    geometry: Arc<Geometry>,
    line: TrackLine,
    props: Vec<PropModel>,
    effects: EffectSet,
    cameras: Vec<CameraRecord>,
}

/// Reads what races need.
pub struct Loader {
    files: Files,
    tables: Option<Tables>,
    track: Option<LoadedTrack>,
}

/// What a race takes from the program around it.
pub struct Around {
    /// Kind of game and of single player game.
    pub flow: (i32, i32),
    /// See [`Setup::settings`].
    pub settings: [PlayerSettings; 2],
    /// See [`Setup::menu_liveries`].
    pub menu_liveries: [i32; 2],
    /// See [`Setup::rng`].
    pub rng: Generators,
    /// See [`Setup::game_time`].
    pub game_time: f32,
    /// See [`Setup::refresh_rate`].
    pub refresh_rate: i32,
    /// See [`Setup::segment_limits`].
    pub segment_limits: [f32; 10],
    /// See [`Setup::window`].
    pub window: [u32; 2],
    /// See [`Setup::tick_dt`].
    pub tick_dt: f32,
    /// See [`Setup::demo`].
    pub demo: bool,
    /// See [`Setup::before`].
    pub before: Option<Before>,
    /// See [`Setup::replay`].
    pub replay: Option<Recording>,
}

/// Hands the parsed files of a folder of `3DDATA` to `f`.
fn with_set<T>(files: &Files, folder: &str, f: impl FnOnce(&TrackFiles, &[u8]) -> T) -> Result<T, String> {
    let mut read = Vec::new();
    for name in SET {
        let path = format!("3DDATA/{folder}/{name}");
        read.push(files(&path).ok_or_else(|| format!("{path} is missing"))?);
    }
    let error = |e: &dyn std::fmt::Display| format!("3DDATA/{folder}: {e}");
    let info = scene::parse_bininfo(&read[0]).map_err(|e| error(&e))?;
    let database = scene::parse_3dobjdb(&read[1], Some(&info)).map_err(|e| error(&e))?;
    let options = xbx::XbxVertexOptions {
        apply_slot_offsets: false,
    };
    let meshes = xbx::parse_xbx(&read[2], &read[3], options).map_err(|e| error(&e))?;
    let archive = dxt::parse_textures_dxt(&read[4]).map_err(|e| error(&e))?;
    let textures: Vec<&str> = archive.textures.iter().map(|t| t.name()).collect();
    let set = TrackFiles {
        name: folder.rsplit('/').next().unwrap_or(folder),
        info: &info,
        scene: &database,
        meshes: &meshes,
        textures: &textures,
    };
    Ok(f(&set, &read[4]))
}

/// The cameras that a shape brings.
fn stored_cameras(set: &TrackFiles, shape: &str) -> Vec<CameraRecord> {
    let list = set.scene.stored_cameras(set.info, shape);
    list.into_iter()
        .map(|c| CameraRecord {
            role: c.role.to_owned(),
            words: c.words,
            curves: c.curves,
            volume: c.volume,
        })
        .collect()
}

/// The colour word of each texture.
fn colours(textures: &[u8]) -> Vec<u32> {
    let colour = |t: &dxt::TextureRecord| match t {
        dxt::TextureRecord::Texture(t) => t.color_metadata,
        dxt::TextureRecord::Reference { .. } => u32::MAX,
    };
    let archive = dxt::parse_textures_dxt(textures);
    archive.map_or(Vec::new(), |a| a.textures.iter().map(colour).collect())
}

fn difficulties(data: &rules::GameData) -> [Difficulty; 3] {
    data.levels.each_ref().map(|l| Difficulty {
        additional_start_power: l.additional_start_power,
        subtractive_start_power: l.subtractive_start_power,
        additional_power: l.additional_power,
        subtractive_power: l.subtractive_power,
        range_ahead: l.range_ahead,
        range_behind: l.range_behind,
        start_fadeout: l.start_fadeout,
        stop_fadeout: l.stop_fadeout,
        pack: [l.pack_spread, l.pack_shift, l.pack_rate_per_lap],
        line_variation: l.line_variation,
        overtake_clearance: l.overtake_clearance,
        base_level: l.car_base_level,
        level_spread: l.car_level_spread,
        overtake_power: l.overtake_power,
        drafting_power: l.drafting_power,
        raceline_power: l.raceline_power,
    })
}

impl Tables {
    fn read(files: &Files) -> Result<Self, String> {
        let get = &**files;
        let text = |e: &dyn std::fmt::Display| e.to_string();
        let shape = |set: &TrackFiles, name: &str| props::cone(set, name).ok_or_else(|| format!("no shape {name}"));
        let (shapes, car_cameras, generic) = with_set(files, "MISC", |set, _| {
            let shapes = ModeShapes {
                marker_cone: shape(set, "MARKER_CONE")?,
                token: shape(set, tokens::MODEL)?,
            };
            let generic = shape(set, "GENERIC_CAR")?;
            Ok::<_, String>((shapes, stored_cameras(set, "GENERIC_CAR"), generic))
        })??;
        Ok(Self {
            records: records(get)?,
            databases: Databases::load(get).map_err(|e| text(&e))?,
            tracks: tracks::tracks(get).map_err(|e| text(&e))?,
            game: rules::game_data(get).map_err(|e| text(&e))?,
            cameras: cameras::cameras(get).map_err(|e| text(&e))?,
            viewports: cameras::viewports(get).map_err(|e| text(&e))?,
            shapes,
            car_cameras,
            generic_box: generic.bounds,
        })
    }
}

impl LoadedTrack {
    /// 0x45e800, 0x5283c0 and what else is made of the files of a track.
    fn read(files: &Files, tables: &Tables, name: &str) -> Result<Self, String> {
        let number = tables.tracks.iter().position(|t| t.name.eq_ignore_ascii_case(name));
        let number = number.ok_or_else(|| format!("no track {name}"))?;
        let surface = tables.tracks[number].surface as u8;
        with_set(files, &format!("TRACKS/{name}"), |set, textures| {
            let geometry = Arc::new(Geometry::new(set, &SURFACE_NAMES, surface).map_err(|e| e.to_string())?);
            Ok(Self {
                name: name.to_owned(),
                number,
                line: track_line(&**files, name, &geometry)?,
                geometry,
                props: props::models(set),
                effects: effect_set(&**files, set, colours(textures))?,
                cameras: stored_cameras(set, &format!("{name}_OBJECTS")),
            })
        })?
    }
}

impl Loader {
    /// Reads nothing yet.
    pub fn new(files: Files) -> Self {
        Self {
            files,
            tables: None,
            track: None,
        }
    }

    /// The tables, read once.
    pub fn read_tables(&mut self) -> Result<(), String> {
        if self.tables.is_none() {
            self.tables = Some(Tables::read(&self.files)?);
        }
        Ok(())
    }

    /// The files that a race reads and that are not in the base pack: one of each folder is enough to name it.
    pub fn wanted(career: &Career, race: &Race) -> Vec<String> {
        let content = &career.content;
        let mut paths = vec![format!("3DDATA/TRACKS/{}/{}", content.tracks[race.track].name, SET[0])];
        for e in &race.entrants {
            let folder = content.cars[e.car].model.replace('\\', "/").to_uppercase();
            let folder = folder.rsplit('/').next().unwrap_or_default();
            paths.push(format!("3DDATA/CARS/{folder}/{}", SET[0]));
        }
        paths
    }

    /// Everything that a race is made from. `race` has been through `race_setup::prepare`, or `restart` when it is made again.
    pub fn setup(&mut self, career: &Career, race: &Race, flow: Flow, around: Around) -> Result<Setup, String> {
        self.read_tables()?;
        let tables = self.tables.as_ref().expect("read above");
        let name = career.content.tracks[race.track].name.to_uppercase();
        if self.track.as_ref().is_none_or(|t| t.name != name) {
            self.track = None;
            self.track = Some(LoadedTrack::read(&self.files, tables, &name)?);
        }
        let track = self.track.as_ref().expect("read above");
        let info = &tables.tracks[track.number];
        let record = record(career, race, flow, &track.line, &tables.records);

        let mut own = races::Race {
            track: name.clone(),
            ..races::Race::default()
        };
        // 0x49f590: gates and tokens lie in files of their own
        let extra = match race.mode {
            mode::DRIVING_SKILLS => Some(format!("GATE/MAIN/{name}")),
            mode::SECONDS_OUT => Some(format!("BONUS/{name}")),
            _ => None,
        };
        if let Some(file) = extra {
            own.add(&*self.files, &file).map_err(|e| e.to_string())?;
        }
        let mut models = vec![CarModel::default(); record.participants.len()];
        for p in &record.participants {
            let car = p.car.ok_or_else(|| format!("no car {}", p.car_name))?;
            let folder = tables.databases.shape(&tables.databases.cars[car.i()]).to_uppercase();
            let model = with_set(&self.files, &format!("CARS/{folder}"), |set, _| car_model(set))?;
            models[p.grid_index as usize] = model.ok_or_else(|| format!("no shape of the car {folder}"))?;
        }
        let game = &tables.game;
        let gate = |t: &races::Trigger| Gate {
            kind: t.kind,
            offset: t.offset,
            radius: t.radius,
            u: t.u,
        };
        Ok(Setup {
            race: record,
            default_surface: info.surface as u8,
            location: info.location,
            terrain: info.terrain,
            db: tables.records.clone(),
            line: track.line.clone(),
            geometry: track.geometry.clone(),
            models,
            gates: own.triggers.iter().map(gate).collect(),
            tokens: own.bonuses.iter().map(|b| (b.kind, b.u, b.offset)).collect(),
            shapes: tables.shapes,
            props: track.props.clone(),
            segment_limits: around.segment_limits,
            cameras: CameraSet {
                database: tables.cameras.clone(),
                viewports: tables.viewports,
                track: track.cameras.clone(),
                car: tables.car_cameras.clone(),
                generic_box: tables.generic_box,
            },
            effects: track.effects.clone(),
            difficulty: difficulties(game),
            catch_up: [game.leader_power, game.loser_power, game.min_range, game.max_range],
            level: race.level,
            tuning: race.tuning,
            targets: race.targets.clone(),
            settings: around.settings,
            flow: around.flow,
            menu_liveries: around.menu_liveries,
            rng: around.rng,
            game_time: around.game_time,
            refresh_rate: around.refresh_rate,
            window: around.window,
            tick_dt: around.tick_dt,
            demo: around.demo,
            before: around.before,
            replay: around.replay,
        })
    }
}

/// The race record of the simulation.
fn record(career: &Career, race: &Race, flow: Flow, line: &TrackLine, records: &Records) -> RaceRecord {
    let content = &career.content;
    let participant = |e: &Entrant| {
        let car_name = content.cars[e.car].name.clone();
        let car = records.cars.iter().position(|c| c.name == car_name);
        Participant {
            car: car.map(CarRecordId::new),
            car_name,
            net_id: e.net_slot.unwrap_or(0),
            player: e.player,
            control: e.control,
            livery: i32::from(e.livery),
            team: e.team,
            grid_index: e.grid_index,
            start_progress: grid::start_progress(line, e.start[0]),
            lateral: e.start[1],
        }
    };
    RaceRecord {
        track: content.tracks[race.track].name.to_uppercase(),
        laps: race.laps,
        cones: 0,
        gates: 0,
        bonuses: 0,
        humans: race.humans(),
        triggers: 0,
        cars: race.entrants.len() as i32,
        mode: race.mode,
        // only the rounds of a cup write their level here
        difficulty: if flow == Flow::Cup { race.level } else { 0 },
        participants: race.entrants.iter().map(participant).collect(),
    }
}

/// CAR_TYPE and livery of each car by its place in the grid, for the renderer.
pub fn drawn_cars(career: &Career, race: &Race) -> Vec<(String, u8)> {
    by_grid(race, |e| (career.content.cars[e.car].name.clone(), e.livery))
}

/// The entrants by their place in the grid.
pub fn by_grid<T: Clone + Default>(race: &Race, f: impl Fn(&Entrant) -> T) -> Vec<T> {
    let mut cars = vec![T::default(); race.entrants.len()];
    for e in &race.entrants {
        if let Some(place) = cars.get_mut(e.grid_index as usize) {
            *place = f(e);
        }
    }
    cars
}
