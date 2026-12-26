//! Recordings of the running original in step with the port: made by `examples/lockstep.rs`, repeated by `tests/lockstep.rs`.
#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;

use fr3_play::files::GameFiles;
use fr3_play::gameflow::Game;
use fr3_sim::World;
use fr3_vfs::{DirVfs, unpack_fr3_resource};
use serde_json::{Value, json};

/// The files of the game without its films, which cannot be shown under Wine: the original goes on at once.
pub fn files(game: &Path) -> GameFiles {
    let mut files = GameFiles::from_vfs(DirVfs::open(game).unwrap());
    let all = files.get.clone();
    files.get = Arc::new(move |path| if path.starts_with("ANIMS/") { None } else { all(path) });
    files
}

/// The numbers of the program that are compared, by name.
pub type Numbers = Vec<(&'static str, i64)>;

/// The same numbers as `of_original` in `examples/lockstep.rs`. `pictures`: since the first pass.
pub fn numbers(game: &Game, pictures: u64) -> Numbers {
    let state = game.host().state();
    let (s, flow) = (&state.status, game.flow());
    let rng = game.generators();
    let bits = |v: f32| i64::from(v.to_bits());
    let race_state = game.world().map_or(s.race_state, |w| w.flow.race_state);
    vec![
        ("stage", flow.stage as i64),
        ("module", flow.module.map_or(0, |m| m as i64)),
        ("depth", flow.depth() as i64),
        ("raceState", i64::from(race_state)),
        ("kind", i64::from(flow.kind)),
        ("single", i64::from(flow.single)),
        ("race", i64::from(game.world().is_some())),
        ("demo", i64::from(s.demo)),
        ("profile", s.profile.map_or(-1, |p| p as i64)),
        ("counts", (state.now() * 1e7).round() as i64),
        ("pictures", pictures as i64),
        ("gameTime", bits(game.game_time())),
        ("tickDt", bits(game.tick_dt())),
        ("frameDt", bits(game.pacing().frame_dt)),
        ("start", game.pacing().start()),
        ("rng.game", i64::from(rng.game.0)),
        ("rng.app", i64::from(rng.app.0)),
        ("rng.engine", i64::from(rng.engine.0)),
        ("rng.particles", i64::from(rng.particles.0)),
        ("messages", i64::from(digest_of_messages(&messages(game)))),
    ]
}

/// The banners and digits over the race, as they are drawn: x, y, seconds left, duration and slide of the step that is shown.
pub fn messages(game: &Game) -> Vec<[f32; 6]> {
    let Some(w) = game.world() else { return Vec::new() };
    let items = w.overlay.pictures.iter().chain(&w.overlay.texts);
    let steps = items.filter_map(|item| item.front());
    steps
        .map(|s| [s.position[0], s.position[1], s.left, s.duration, s.slide[0], s.slide[1]])
        .collect()
}

pub fn digest_of_messages(messages: &[[f32; 6]]) -> u32 {
    hash(|h| messages.iter().for_each(|m| h.floats(m)))
}

/// FNV-1a over 32-bit words.
struct Hash(u32);

impl Hash {
    fn word(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.0 = (self.0 ^ u32::from(b)).wrapping_mul(0x0100_0193);
        }
    }

    fn int(&mut self, v: impl Into<i64>) {
        self.word(v.into() as u32);
    }

    fn floats(&mut self, all: &[f32]) {
        all.iter().for_each(|v| self.word(v.to_bits()));
    }
}

fn hash(f: impl FnOnce(&mut Hash)) -> u32 {
    let mut h = Hash(0x811c_9dc5);
    f(&mut h);
    h.0
}

/// Axes and place of the free camera.
pub fn digest_of_camera(rows: &[f32; 12]) -> u32 {
    hash(|h| h.floats(rows))
}

/// The free camera of the port, when it films.
pub fn free_camera(game: &Game) -> Option<[f32; 12]> {
    let m = game.free_camera_state().matrix()?;
    let [r, u, f, p] = [m.right, m.up, m.forward, m.pos];
    Some([r.x, r.y, r.z, u.x, u.y, u.z, f.x, f.y, f.z, p.x, p.y, p.z])
}

pub fn digest_of_numbers(numbers: &Numbers) -> u32 {
    hash(|h| numbers.iter().for_each(|n| h.word(n.1 as u32)))
}

/// A number for the state of a race: cars, bodies, engines, cameras, props, messages, clocks, results, effects.
pub fn digest_of_world(w: &World) -> u32 {
    hash(|h| {
        for (i, c) in w.cars.iter().enumerate() {
            for v in [c.matrix.right, c.matrix.up, c.matrix.forward, c.matrix.pos, c.velocity] {
                h.floats(&[v.x, v.y, v.z]);
            }
            h.floats(&[c.progress, c.speed, c.rpm, c.steer_angle, c.race_time, c.brake_flare]);
            h.floats(&c.wheel_spin);
            h.floats(&c.camera_opacity);
            for v in [c.visible, c.control, c.place.into(), c.lap.into(), c.boosts.into()] {
                h.int(v);
            }
            let m = &w.models[i];
            h.word(m.input);
            h.int(m.gear);
            h.floats(&[m.throttle, m.brake, m.handbrake, m.clutch, m.steer, m.boost, m.torque]);
            if let Some(body) = &w.bodies[i] {
                for stage in [&body.state.position[0], &body.state.angular_velocity[0]] {
                    h.floats(&[stage.x, stage.y, stage.z]);
                }
            }
        }
        for d in &w.directors {
            if let Some(camera) = d.active.map(|c| &w.cameras[c.i()]) {
                let m = &camera.matrix;
                for v in [m.right, m.up, m.forward, m.pos] {
                    h.floats(&[v.x, v.y, v.z]);
                }
                h.floats(&[camera.fov]);
            }
        }
        for p in &w.props {
            h.floats(&[p.matrix.pos.x, p.matrix.pos.y, p.matrix.pos.z]);
        }
        h.floats(&[w.session.pre_race_timer, w.clock.game_time, w.clock.tick_dt]);
        h.int(w.session.flags);
        h.int(w.session.paused);
        let e = &w.effects;
        h.int(e.sparks.allowed);
        h.int(e.sparks.written);
        h.word(e.particles.free.len() as u32);
        for id in e.particles.groups.iter().flat_map(|g| g.particles.iter().flatten()) {
            h.word(e.particles.pool[id.i()].t.to_bits());
        }
        h.floats(&[e.blur_phase]);
    })
}

/// What the original did.
#[derive(Clone, Debug, Default)]
pub struct Recording {
    /// Refresh rate of the display.
    pub hz: u32,
    /// What its clock was when it seeded its generators.
    pub seed: u32,
    /// Keys: before which pass, DirectInput number, down.
    pub keys: Vec<(u32, u8, bool)>,
    /// [`digest_of_numbers`] at the start of each pass.
    pub passes: Vec<u32>,
    /// Pass and [`digest_of_world`] while a race is loaded.
    pub worlds: Vec<(u32, u32)>,
    /// Track, mode and cars with their liveries, for each race.
    pub races: Vec<String>,
    /// Before which pass the car of player 1 was put at a place of the track: laps since the start, m/s.
    pub ways: Vec<(u32, f32, f32)>,
    /// Pass and [`digest_of_camera`] while the free camera films.
    pub cameras: Vec<(u32, u32)>,
    /// Lines `# race ..` of the script: the races of QUICK RACE, when they are not those of the game (`tests/sounds/mod.rs`).
    pub quick: String,
    /// The save file at the end, zeros where the original has rubbish.
    pub save: Vec<u8>,
}

/// Where the save file of the original holds the address of a buffer and rubbish (`save-profile.md`).
pub const RUBBISH: std::ops::Range<usize> = 4..24;

/// The race in a line.
pub fn race_line(w: &World) -> String {
    let race = &w.flow.race;
    let cars = race.participants.iter().map(|p| {
        let letter = (b'A' + p.livery.clamp(0, 25) as u8) as char;
        format!(" {}:{}{letter}", p.grid_index, p.car_name)
    });
    format!(
        "{} mode {} laps {}{}",
        race.track,
        race.mode,
        race.laps,
        cars.collect::<String>()
    )
}

impl Recording {
    /// The bytes of a file: length of the text, its JSON, then all numbers and the save file.
    pub fn bytes(&self) -> Vec<u8> {
        let head = json!({
            "hz": self.hz, "seed": self.seed, "ways": self.ways, "cameras": self.cameras, "quick": self.quick, "races": self.races, "passes": self.passes.len(), "worlds": self.worlds.len(),
            "keys": self.keys.iter().map(|k| json!([k.0, k.1, k.2])).collect::<Vec<_>>(),
        })
        .to_string();
        let mut out = (head.len() as u32).to_le_bytes().to_vec();
        out.extend(head.as_bytes());
        let words = (self.passes.iter().copied()).chain(self.worlds.iter().flat_map(|w| [w.0, w.1]));
        out.extend(words.flat_map(u32::to_le_bytes));
        out.extend(&self.save);
        out
    }

    /// Reads a packed file.
    pub fn read(file: &[u8]) -> Self {
        let bytes = unpack_fr3_resource(file).unwrap();
        let (length, rest) = bytes.split_first_chunk::<4>().unwrap();
        let (head, rest) = rest.split_at(u32::from_le_bytes(*length) as usize);
        let head: Value = serde_json::from_slice(head).unwrap();
        let number = |v: &Value| v.as_u64().unwrap() as u32;
        let (passes, worlds) = (number(&head["passes"]) as usize, number(&head["worlds"]) as usize);
        let (numbers, save) = rest.split_at(4 * (passes + 2 * worlds));
        let words: Vec<u32> = numbers
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect();
        Self {
            hz: number(&head["hz"]),
            seed: number(&head["seed"]),
            keys: (head["keys"].as_array().unwrap().iter())
                .map(|k| (number(&k[0]), number(&k[1]) as u8, k[2] == true))
                .collect(),
            passes: words[..passes].to_vec(),
            worlds: words[passes..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|w| (w[0], w[1]))
                .collect(),
            ways: serde_json::from_value(head["ways"].clone()).unwrap_or_default(),
            cameras: serde_json::from_value(head["cameras"].clone()).unwrap_or_default(),
            quick: head["quick"].as_str().unwrap_or_default().to_owned(),
            races: serde_json::from_value(head["races"].clone()).unwrap(),
            save: save.to_vec(),
        }
    }
}
