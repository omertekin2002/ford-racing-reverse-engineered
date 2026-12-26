//! Whole races with everything on, picture by picture, against the running original (`scripts/reference/probes/pictures-standard_live.py`): the race is made from
//! the files, takes the generators and the pools of the effects from the image of the loaded race, is driven with the same controls, and every step is drawn as the
//! game does it, HUD included. At the pictures of the original the whole world and the pixels are compared. The original's pictures come from Mesa's software
//! rasteriser; the test runs only on one.
//!
//! With `FR3_RACE_PICTURES=DIR` it takes the scenes of that folder (`FR3_RACE=a,b` only some), and writes what it has drawn as `NAME_TICK.port.png`.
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
use fr3_render::pipeline::OriginalRenderer;
use fr3_sim::create::create_race;
use fr3_sim::draw::race_draw;
use fr3_sim::tick::game_tick;
use fr3_sim::world::CarId;
use fr3_sim::world::car::control;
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
    world: World,
    hud: Hud,
    settings: HudSettings,
    renderer: Option<OriginalRenderer>,
    size: [u32; 2],
    target: wgpu::Texture,
    held: Vec<Option<Controls>>,
    keys: Vec<[bool; 2]>,
    row: i32,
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
        // a replay begins with the race that it shows, driven once more
        setup.replay = spec["replay_of"].as_str().map(|race| {
            let mut player = Self::new(device, queue, dir, race, false);
            for tick in 0..player.int("last") {
                player.act(tick);
                player.step();
            }
            replay::stop_recording(&mut player.world);
            player.world.recording
        });
        // drawn from the generator that chose for the races before
        for p in &mut setup.race.participants {
            let theirs = original.flow.race.participants.iter();
            let theirs = theirs.filter(|o| o.grid_index == p.grid_index).next_back().unwrap();
            assert_eq!(theirs.car_name, p.car_name, "grid");
            p.livery = theirs.livery;
        }
        race::renumber(&mut original, &setup.db);
        let world = create_race(setup);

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
        let mut player = Self {
            hud: Hud::new(&get, &career.content, &world),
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
            world,
            states,
            spec,
        };
        // the live game had already run a few ticks when it was stopped
        for _ in 0..player.int("age") {
            player.step();
        }
        whole::adopt(&mut player.world, &original);
        player.row = player.int("row") as i32;
        if player.spec["intro"] == false && player.spec["replay_of"].is_null() && !demo {
            session::skip_intro(&mut player.world);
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
        let w = &mut self.world;
        for e in list("events").iter().filter(|e| e[0] == tick) {
            let player = |i: usize| e[i].as_u64().unwrap_or(0) as usize;
            match e[1].as_str().unwrap() {
                "view" => camera::request_next_view(w, player(2)),
                "behind" => camera::request_look_behind(w, player(3), e[2] == 1),
                _ => happen(w, e, &mut self.row),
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

    /// The numbers of the world that differ from the image of a tick, if the original has a picture of it.
    fn compare(&self, tick: i64) -> Option<Vec<String>> {
        let (_, image) = self.states.iter().find(|s| s.0 == tick.to_string())?;
        let mut want = World::load(image).unwrap();
        race::renumber(&mut want, &self.world.db);
        let mut d = whole::compare(&self.world, &want);
        // the image was taken before the picture, which moves the parts of the cars
        const DRAWN: [&str; 7] = [
            ".hubs[",
            ".wheel_spin[",
            ".spoiler",
            ".brake_flare",
            ".visible",
            "car_lights",
            "clock.rate_index",
        ];
        d.retain(|d| !DRAWN.iter().any(|b| d.contains(b)));
        Some(d)
    }

    /// The picture of the present state, then a tick.
    fn step(&mut self) {
        let w = &mut self.world;
        let mut list = DrawList::default();
        let draw = race_draw(w);
        for view in 0..draw.views.len() as u8 {
            list.push(Layer::Raw, Prim::Scene(view));
        }
        self.hud.draw(w, self.settings, w.clock.tick_dt, &mut list);
        if let Some(renderer) = &mut self.renderer {
            let view = self.target.create_view(&Default::default());
            renderer.draw(&view, self.size, Some(&draw), true, &list);
        }
        w.clock.rate_index = self.row;
        game_tick(w);
        w.output = fr3_sim::world::Output::default();
    }
}

/// Drives a scene.
fn play(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path, name: &str, write: bool) -> Vec<Compared> {
    let mut player = Player::new(device, queue, dir, name, true);
    let mut out = Vec::new();
    for tick in 0..player.int("last") {
        player.act(tick);
        let numbers = player.compare(tick);
        player.step();
        let Some(numbers) = numbers else { continue };
        let path = dir.join(format!("{name}_{tick}.png"));
        let port = common::pixels(device, queue, &player.target);
        if write {
            write_png(&path.with_extension("port.png"), player.size, &port);
        }
        let mut counts = [0u32; 3];
        for (a, b) in port.iter().zip(read_png(&path)) {
            let difference = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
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
