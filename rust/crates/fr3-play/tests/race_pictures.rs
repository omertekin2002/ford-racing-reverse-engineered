//! Whole races with everything on, picture by picture, against the running original (`scripts/reference/probes/pictures-standard_live.py`): the race is made from
//! the files, takes the generators and the pools of the effects from the image of the loaded race, is driven with the same controls, and every step is drawn as the
//! game does it, HUD included. At the pictures of the original the whole world and the pixels are compared. The original's pictures come from Mesa's software
//! rasteriser; the test runs only on one.
//!
//! With `FR3_RACE_PICTURES=DIR` it takes the scenes of that folder (`FR3_RACE=a,b` only some), and writes what it has drawn as `NAME_TICK.port.png`;
//! with `FR3_RACE_BLIND` it only compares the numbers.
#![cfg(not(target_arch = "wasm32"))]

#[path = "../../fr3-render/tests/common/mod.rs"]
mod common;
#[path = "../../fr3-sim/tests/race/drive.rs"]
mod drive;
#[path = "../../fr3-sim/tests/race/files.rs"]
mod files;
#[path = "../../fr3-sim/tests/race/mod.rs"]
mod race;
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;
#[path = "../../fr3-sim/tests/race/whole.rs"]
mod whole;

use std::path::{Path, PathBuf};

use drive::{Controls, happen};
use fr3_api::ui2d::{DrawList, Layer, Prim};
use fr3_base::mem::Image;
use fr3_career::Career;
use fr3_play::gameflow::race::Live;
use fr3_render::pipeline::OriginalRenderer;
use fr3_sim::camera::free::FreeCamera;
use fr3_sim::create::create_undrawn;
use fr3_sim::world::CarId;
use fr3_sim::world::car::control;
use fr3_sim::world::modes::mode;
use fr3_sim::{World, camera, replay, session};
use fr3_ui::hud::{Hud, HudSettings};
use serde_json::Value;

fn read_png(path: &Path) -> Vec<[u8; 3]> {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut out = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut out).unwrap();
    out.as_chunks::<3>().0.to_vec()
}

fn write_png(path: &Path, size: [u32; 2], pixels: &[[u8; 4]]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    let rgb: Vec<u8> = pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    writer.write_image_data(&rgb).unwrap();
}

/// A picture of the port beside that of the original.
struct Compared {
    tick: i64,
    /// Numbers of the world that differ.
    numbers: Vec<String>,
    /// Parts of the pixels that are equal, and that differ by at most 2 and 8 of 255.
    pixels: [f64; 3],
}

/// A scene of the probe, driven by the port.
struct Player {
    spec: Value,
    states: Vec<(String, Image)>,
    /// The race and its pictures as the program has them.
    live: Live,
    camera: FreeCamera,
    settings: HudSettings,
    renderer: Option<OriginalRenderer>,
    size: [u32; 2],
    target: wgpu::Texture,
    held: Vec<Option<Controls>>,
    keys: Vec<[bool; 2]>,
    row: i32,
    /// A tick has been made since the last picture.
    new_step: bool,
    /// The pass is that of the exe's own loop.
    exe: bool,
}

impl Player {
    /// The race of a scene as it was when the probe began. With `seen` it is drawn, else only the simulation runs.
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path, name: &str, seen: bool) -> Self {
        let spec: Value = serde_json::from_slice(&std::fs::read(dir.join(format!("{name}.json"))).unwrap()).unwrap();
        let states = Image::parse(&std::fs::read(dir.join(format!("{name}.bin"))).unwrap()).unwrap();
        let int = |key: &str| spec[key].as_i64().unwrap();
        let size = [0, 1].map(|i| spec["size"][i].as_u64().unwrap() as u32);
        let mut original = World::load(&states[0].1).unwrap();
        let demo = spec["race"]["demo"] == true;
        let mut setup = match demo {
            true => race::setup(&original),
            false => files::setup(&spec["race"], spec["race"]["difficulty"].as_i64().unwrap() as i32),
        };
        (setup.settings, setup.window) = (original.settings, size);
        setup.settings.iter_mut().for_each(|s| s.camera = int("camera") as i32);
        if let Some(ends) = spec["segments"].as_array() {
            let ends = ends.iter().map(|v| f32::from_bits(v.as_u64().unwrap() as u32));
            setup.segment_limits = ends.collect::<Vec<_>>().try_into().unwrap();
        }
        if let Some(letters) = spec["menu_liveries"].as_array() {
            setup.menu_liveries = [0, 1].map(|i| letters[i].as_i64().unwrap() as i32);
        }
        // a replay begins with the race that it shows, driven once more
        setup.replay = spec["replay_of"].as_str().map(|race| {
            let mut player = Self::new(device, queue, dir, race, false);
            for tick in 0..player.int("last") {
                player.act(tick);
                player.draw(false);
                player.happen(tick);
                player.tick();
            }
            replay::stop_recording(&mut player.live.world);
            player.live.world.recording
        });
        // drawn from the generator that chose for the races before
        for p in &mut setup.race.participants {
            let mut theirs = original.flow.race.participants.iter();
            let theirs = theirs.find(|o| o.grid_index == p.grid_index).unwrap();
            assert_eq!(theirs.car_name, p.car_name, "grid");
            p.livery = theirs.livery;
        }
        race::renumber(&mut original, &setup.db);
        let world = create_undrawn(setup);

        let get = common::files().unwrap();
        let renderer = seen.then(|| {
            let mut renderer = OriginalRenderer::new(device, queue, common::FORMAT, get.clone());
            let mut cars = vec![Default::default(); world.cars.len()];
            for p in &world.flow.race.participants {
                cars[p.grid_index as usize] = (p.car_name.clone(), p.livery as u8);
            }
            let race = &world.flow.race;
            let players = race.humans.max(1) as usize;
            renderer.load_race(&race.track, players, &cars).unwrap();
            renderer
        });
        let career = Career::new(&*get, 0).unwrap();
        let hud = Hud::new(&get, &career.content, &world);
        let mut player = Self {
            settings: HudSettings {
                units: int("units") as i32,
                track_map: true,
            },
            renderer,
            size,
            target: common::picture_of(device, size),
            held: vec![None; world.cars.len()],
            keys: vec![[false; 2]; world.cars.len()],
            row: 13,
            new_step: false,
            exe: false,
            live: Live::new(world, hud),
            camera: FreeCamera::default(),
            states,
            spec,
        };
        // the live game had already run a few ticks when it was stopped, each with a picture behind it
        for _ in 0..player.int("age") {
            player.tick();
            player.draw(true);
        }
        // the plugin counts the time from its last picture, or its first one, on
        let dt = std::mem::replace(&mut player.live.world.clock.tick_dt, 0.0);
        whole::adopt(&mut player.live.world, &original);
        player.live.world.clock.tick_dt = dt;
        if original.mode() != mode::RACELINE {
            // what a race with boost has left behind (`fr3_sim::create::carry_on`)
            player.live.world.boost_keys = original.boost_keys;
            player.live.world.modes.raceline = original.modes.raceline.clone();
        }
        player.row = player.int("row") as i32;
        if let (Some(renderer), Some(sun)) = (&mut player.renderer, player.spec["sun"].as_array()) {
            // on a track without a sun it is that of the race before
            renderer.set_sun([0, 1, 2].map(|i| sun[i].as_f64().unwrap() as f32));
        }
        if let (Some(renderer), Some(kinds), Some(_)) = (
            &mut player.renderer,
            player.spec["kinds"].as_array(),
            player.spec["replay_of"].as_str(),
        ) {
            // what moves on the track has gone on since the race that is shown (`OriginalRenderer::restart_race`)
            for (kind, phase) in kinds.iter().zip(player.spec["phases"]["start"].as_array().unwrap()) {
                for (motion, now) in renderer.world_mut().unwrap().animations.motions.iter_mut().flatten() {
                    if *motion as u64 + 1 == kind.as_u64().unwrap() {
                        *now = phase.as_f64().unwrap() as f32;
                    }
                }
            }
        }
        if player.spec["intro"] == false && player.spec["replay_of"].is_null() && !demo {
            session::skip_intro(&mut player.live.world);
        }
        player
    }

    fn int(&self, key: &str) -> i64 {
        self.spec[key].as_i64().unwrap()
    }

    /// Keys and events of a tick.
    fn act(&mut self, tick: i64) {
        let tick = tick - self.int("go");
        if tick < 0 {
            return;
        }
        let list = |name: &str| self.spec[name].as_array().cloned().unwrap_or_default();
        let w = &mut self.live.world;
        for e in list("events").iter().filter(|e| e[0] == tick) {
            let player = |i: usize| e[i].as_u64().unwrap_or(0) as usize;
            match e[1].as_str().unwrap() {
                "view" => camera::request_next_view(w, player(2)),
                "behind" => camera::request_look_behind(w, player(3), e[2] == 1),
                _ => {}
            }
        }
        for d in list("drives").iter().filter(|d| d[0] == tick) {
            let v = |i: usize| d[i].as_f64().unwrap() as f32;
            self.held[d[1].as_u64().unwrap() as usize] = Some(Controls {
                throttle: v(2),
                brake: v(3),
                steer: v(4),
                boost: v(5) != 0.0,
                handbrake: v(6) != 0.0,
                gears: [false; 2],
            });
        }
        for (car, controls) in self.held.iter().enumerate() {
            if let (Some(c), control::PLAYER_ACTIVE) = (controls, w.cars[car].control) {
                c.apply(w, CarId::new(car), &mut self.keys[car]);
            }
        }
    }

    /// What no player can do, behind the picture of a tick.
    fn happen(&mut self, tick: i64) {
        let events = self.spec["events"].as_array().cloned().unwrap_or_default();
        let now = tick - self.int("go");
        for e in events.iter().filter(|e| e[0] == now) {
            if e[1] != "view" && e[1] != "behind" {
                happen(&mut self.live.world, e, &mut self.row);
            }
        }
    }

    /// The numbers of the world that differ from the image of a tick, if the original has a picture of it.
    fn compare(&self, tick: i64) -> Option<Vec<String>> {
        let (_, image) = self.states.iter().find(|s| s.0 == tick.to_string())?;
        let mut want = World::load(image).unwrap();
        race::renumber(&mut want, &self.live.world.db);
        let mut d = whole::compare(&self.live.world, &want);
        d.retain(|d| !d.starts_with("clock.rate_index") && !d.starts_with("clock.replay_rate_index"));
        Some(d)
    }

    /// The picture of the present state. Without `filled` nothing is drawn, for speed.
    fn draw(&mut self, filled: bool) {
        // the plugin counts the time from its first tick or picture on
        let dt = if std::mem::take(&mut self.new_step) {
            self.live.world.clock.tick_dt
        } else {
            0.0
        };
        // units of 0.1 ms in a tick of this row
        let between = self.spec["part"].as_f64().map(|part| (part as f32, 165));
        let draw = self.live.picture(between, &mut self.camera, dt);
        let mut list = DrawList::default();
        for view in 0..draw.views.len() as u8 {
            list.push(Layer::Raw, Prim::Scene(view));
        }
        self.live.draw_hud(self.settings, dt, &mut list);
        if let Some(renderer) = self.renderer.as_mut().filter(|_| !filled) {
            // only what goes on from picture to picture
            let eye = draw.views[0].camera.pos;
            let dt = if dt > 0.0 { draw.animation_dt } else { 0.0 };
            renderer.world_mut().unwrap().animate(dt, [eye.x, eye.y, eye.z]);
        } else if let Some(renderer) = &mut self.renderer {
            let view = self.target.create_view(&Default::default());
            renderer.draw(&view, self.size, Some(&draw), dt > 0.0, &list);
        }
    }

    /// Phases of the texture transforms.
    fn phases(&mut self) -> Vec<Option<f32>> {
        let world = self.renderer.as_mut().and_then(|r| r.world_mut());
        let motions = world.map(|w| w.animations.motions.iter().map(|m| m.map(|m| m.1)).collect());
        motions.unwrap_or_default()
    }

    fn tick(&mut self) {
        self.live.world.clock.rate_index = self.row;
        self.live.tick(|_| ());
        // when the plugin takes over with the first tick of a race that the probe stopped before it, the second picture gets no time
        let counted = self.spec["counted"].as_bool().unwrap_or(self.int("age") > 0);
        self.new_step = (self.live.world.ticks > 1 || counted) && !self.exe;
        self.live.world.output = fr3_sim::world::Output::default();
    }
}

/// Drives a scene.
///
/// Without `write` the original's pictures are the kept ones, with the upper 5 bits of each colour.
fn play(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path, name: &str, write: bool) -> Vec<Compared> {
    let mut player = Player::new(device, queue, dir, name, std::env::var_os("FR3_RACE_BLIND").is_none());
    let mut out = Vec::new();
    for tick in 0..player.int("last") {
        player.act(tick);
        // the pictures between two ticks come from the plugin itself, before the place where the probe stops the game; it has made the one of the first place before the
        // probe came. When it takes over only now, the first pass is the exe's own, with a picture and a tick, and the next has only a tick
        let drawn = !player.spec["part"].is_null();
        let takes_over = drawn && player.spec["paced"] == 0;
        player.exe = takes_over && tick == 0;
        player.new_step |= player.exe;
        let after = drawn && !player.exe;
        let mut numbers = (!after).then(|| player.compare(tick)).flatten();
        if player.exe {
            let w = &mut player.live.world;
            w.clock.set_tick(replay::coming_tick(w, player.row));
        }
        // flares and blur look back at the pictures before
        const WARM: i64 = 10;
        let soon = |t: i64| player.states.iter().any(|s| s.0 == t.to_string());
        let whole = tick == 0 || player.spec["whole"] == true;
        let filled = whole || (tick..tick + WARM).any(soon);
        if !after || tick > i64::from(takes_over) {
            player.draw(filled);
        }
        if after {
            numbers = player.compare(tick);
        }
        let phases = player.phases();
        player.happen(tick);
        player.tick();
        let Some(mut numbers) = numbers else { continue };
        // where water and signs are goes on with the pictures; the original has another order
        if let Some(theirs) = player.spec["phases"][tick.to_string()].as_array() {
            let mut theirs: Vec<_> = theirs.iter().map(|v| v.as_f64().unwrap() as f32).collect();
            let mut ours: Vec<_> = phases.iter().flatten().copied().collect();
            theirs.sort_by(f32::total_cmp);
            ours.sort_by(f32::total_cmp);
            if player.renderer.is_some() && ours != theirs {
                numbers.push(format!("phases: {ours:?} {theirs:?}"));
            }
        }
        if player.renderer.is_none() {
            println!(
                "{name} {tick} (GO {:+}): {} numbers differ",
                tick - player.int("go"),
                numbers.len()
            );
            numbers.iter().take(40).for_each(|l| println!("   {l}"));
            continue;
        }
        let path = dir.join(format!("{name}_{tick}.png"));
        let port = common::pixels(device, queue, &player.target);
        if write {
            write_png(&path.with_extension("port.png"), player.size, &port);
        }
        let mut counts = [0u32; 3];
        for (a, b) in port.iter().zip(read_png(&path)) {
            let of = |c: usize| match write {
                true => a[c].abs_diff(b[c]),
                // from the nearest colour with these bits
                false => a[c].abs_diff(a[c].clamp(b[c] << 3, b[c] << 3 | 7)),
            };
            let difference = (0..3).map(of).max().unwrap();
            for (count, limit) in counts.iter_mut().zip([0, 2, 8]) {
                *count += u32::from(difference <= limit);
            }
        }
        let c = Compared {
            tick,
            numbers,
            pixels: counts.map(|n| f64::from(n) / port.len() as f64),
        };
        let [equal, near, far] = c.pixels.map(|p| p * 100.0);
        println!(
            "{name} {tick} (GO {:+}): {} numbers differ, pixels {equal:.2} % equal, {near:.3} % within 2, {far:.3} % within 8",
            tick - player.int("go"),
            c.numbers.len()
        );
        c.numbers.iter().take(12).for_each(|l| println!("   {l}"));
        out.push(c);
    }
    out
}

/// A race on snow, the attract demo, OVERTAKE of two players and RACELINE between the ticks, from their first pictures on; more scenes, and what they gave, are in
/// `docs/original/render-world.md` 11.
#[test]
fn races_look_like_those_of_the_original() {
    let Some(_) = common::files() else { return };
    let Some((device, queue, true)) = common::device() else {
        return;
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/race_pictures");
    for (name, pictures) in [("snow", 2), ("demo", 2), ("ot_split", 1), ("rl_half", 1)] {
        let compared = play(&device, &queue, &dir, name, false);
        assert_eq!(compared.len(), pictures, "{name}");
        for c in compared {
            assert!(c.numbers.is_empty(), "{name}, tick {}: {:?}", c.tick, c.numbers);
            assert!(
                c.pixels[1] > 0.9998 && c.pixels[2] > 0.9999,
                "{name}, tick {}: {:?}",
                c.tick,
                c.pixels
            );
        }
    }
}

/// The scenes of the folder that `FR3_RACE_PICTURES` names.
#[test]
fn by_hand() {
    let Some(dir) = std::env::var_os("FR3_RACE_PICTURES").map(PathBuf::from) else {
        return;
    };
    let (device, queue, _) = common::device().unwrap();
    let only = std::env::var("FR3_RACE").unwrap_or_default();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(".json")?.to_owned()))
        .filter(|n| only.is_empty() || only.split(',').any(|o| o == n))
        .collect();
    names.sort();
    for name in names {
        play(&device, &queue, &dir, &name, true);
    }
}
