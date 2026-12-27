//! Finished pictures of the race setup pages, pages and renderer together, against the back buffer of the running original
//! (`scripts/reference/probes/ui-race-setup_pictures.py`), which gets the same keys and passes. The original's pictures come from Mesa's software
//! rasteriser; the test runs only on one.
//!
//! With `FR3_SETUP_PICTURES=DIR` it takes what that probe has written there instead, and writes what it has drawn as `DIR/NAME.port.png`.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fr3_api::input::{Action, InputEvent, Phase, RawInput, Source};
use fr3_api::ui2d::{DrawList, Prim};
use fr3_career::Career;
use fr3_career::profile::Profile;
use fr3_career::unlock::Item;
use fr3_input::Devices;
use fr3_render::pipeline::OriginalRenderer;
use fr3_ui::{Context, FlowView, Module, Outcome, Ui};

fn game(path: &str) -> Option<Vec<u8>> {
    use fr3_vfs::Vfs;
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    fr3_vfs::DirVfs::open(game).ok()?.read(path).ok()
}

/// The word behind another one.
fn after<'a>(line: &'a str, word: &str) -> &'a str {
    line.split(' ').skip_while(|w| *w != word).nth(1).unwrap()
}

fn number(line: &str, word: &str) -> i32 {
    after(line, word).parse().unwrap()
}

struct Player {
    ui: Ui,
    career: Career,
    input: fr3_input::Input,
    flow: FlowView,
    module: Module,
    window: [u32; 2],
    records: Vec<String>,
    open: bool,
}

impl Player {
    /// The head line of a page: `= TITLE | STATE | LOCKS | WIDTH HEIGHT`.
    fn head(&mut self, line: &str) {
        let parts: Vec<&str> = line.split(" | ").collect();
        let state = parts[1];
        self.window = parts[3]
            .split(' ')
            .map(|v| v.parse().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        self.career.current = Some(0);
        // the liveries stay from page to page, as in the original
        let profile = self.career.profiles[0].clone();
        let mut profile = if self.open {
            profile
        } else {
            Profile::new(&self.career.content)
        };
        profile.level = number(state, "level");
        profile.catch_up = u8::from(number(state, "catch") != 0);
        profile.help_seen = [number(state, "help"); 5];
        for line in &self.records {
            if let Some(name) = line.strip_prefix("name ") {
                profile.high_score_name.set(name);
                continue;
            }
            let f: Vec<&str> = line.split(' ').collect();
            let int = |i: usize| f[i].parse::<i32>().unwrap();
            let row = &mut self.career.records[0].places[(int(1) * 8 + int(2)) as usize][int(3) as usize];
            (row.used, row.time, row.car) = (1, int(4), int(5));
            row.name.set(f[6]);
        }
        self.career.profiles[0] = profile;
        let cars = self.career.content.cars.len();
        for (item, count) in [
            (Item::Car, cars),
            (Item::Liveries, cars),
            (Item::Track, self.career.content.tracks.len()),
            (Item::GameMode, 12),
        ] {
            (0..count).for_each(|i| self.career.unlocks.set(0, item, i, true));
        }
        for lock in parts[2].split(' ').filter(|l| !l.is_empty()) {
            let (kind, list) = lock.split_once(':').unwrap();
            let item = Item::from_number(kind.parse().unwrap()).unwrap();
            for i in list.split(',') {
                self.career.unlocks.set(0, item, i.parse().unwrap(), false);
            }
        }
        let mut cars = after(state, "cars").split(',').map(|c| c.parse::<usize>().unwrap());
        let cars: [Option<usize>; 2] = std::array::from_fn(|_| cars.next().unwrap().checked_sub(1));
        self.career.cups[0].car = cars[0].unwrap_or(0) as i32;
        self.flow = FlowView {
            flow: number(state, "flow"),
            single_type: 3,
            cars,
            network_class: number(state, "net"),
            ..FlowView::default()
        };
        self.flow.race.mode = number(state, "mode");
        for p in 0..1 + i32::from(self.flow.flow == 3) {
            self.flow.race.add_player(p, 0, 0);
        }
        self.module = match state.split(' ').nth(1).unwrap() {
            "3" => Module::CollectionMode,
            "1" => Module::CarSelect,
            "5" => Module::CompetitionCarSelect,
            "29" => Module::NetCarSelect,
            "63" => Module::TrackSelect,
            "57" => Module::RaceOptions,
            "26" => Module::LoadingRace,
            other => panic!("{other}"),
        };
    }

    fn with<T>(&mut self, dt: f32, f: impl FnOnce(&mut Ui, &mut Context) -> T) -> T {
        let mut cx = Context {
            career: &mut self.career,
            world: None,
            flow: &self.flow,
            input: &mut self.input,
            window: self.window,
            dt,
        };
        f(&mut self.ui, &mut cx)
    }

    fn pass<'a>(&mut self, dt: f32, keys: impl Iterator<Item = &'a str>) {
        let (mut events, mut raw, mut devices) = (Vec::new(), Vec::new(), Devices::default());
        for key in keys {
            let action = match key {
                "up" => Action::Up,
                "down" => Action::Down,
                "left" => Action::Left,
                "right" => Action::Right,
                "enter" => Action::Select,
                "back" => Action::Back,
                "c" => Action::Cheat,
                "pgup" | "pgdn" => {
                    devices.keys[if key == "pgup" { 0xc9 } else { 0xd1 }] = true;
                    continue;
                }
                "wheelup" | "wheeldown" => {
                    raw.push(RawInput::MouseWheel(if key == "wheelup" { 1.0 } else { -1.0 }));
                    continue;
                }
                other => panic!("{other}"),
            };
            events.push(InputEvent {
                player: 0,
                action,
                phase: Phase::Pressed,
                value: 1.0,
                source: Source::Keyboard,
                control: 0,
            });
        }
        if !self.open {
            return;
        }
        self.input.poll(&devices, None, dt);
        self.with(dt, |ui, cx| {
            ui.input(&events, &raw, cx);
            if ui.outcome() == Outcome::Open {
                ui.frame(cx, &mut Vec::new());
            }
            // of the next pass: the probe stops the game behind it
            ui.load_files();
        });
    }

    /// The picture of a pass without time, with the car at a place and an angle.
    fn shot(&mut self, x: f32, angle: f32) -> DrawList {
        self.pass(0.0, std::iter::empty());
        let mut list = DrawList::default();
        self.with(0.0, |ui, cx| ui.draw(cx, &mut list));
        for (_, prim) in &mut list.prims {
            if let Prim::Model(m) = prim {
                (m.translation[0], m.turn) = (x, angle);
            }
        }
        list
    }
}

fn read_png(path: &Path) -> Vec<[u8; 3]> {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().unwrap();
    let mut out = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut out).unwrap();
    match info.color_type {
        png::ColorType::Rgb => out.as_chunks::<3>().0.to_vec(),
        png::ColorType::Grayscale => out.iter().map(|&v| [v; 3]).collect(),
        other => panic!("{other:?}"),
    }
}

fn write_png(path: &Path, size: [u32; 2], pixels: &[[u8; 4]]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels.as_flattened()).unwrap();
}

#[test]
fn pages_look_like_the_original() {
    let Some(files) = common::files() else { return };
    let Some((device, queue, true)) = common::device() else {
        return;
    };
    let given = std::env::var_os("FR3_SETUP_PICTURES").map(PathBuf::from);
    let write = given.is_some();
    let dir = given.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ui-race-setup_pictures"));
    let script = std::fs::read_to_string(dir.join("script.txt")).unwrap();
    let mut renderer = OriginalRenderer::new(&device, &queue, common::FORMAT, files.clone());
    let language = script.lines().find_map(|l| l.strip_prefix("language ")).unwrap_or("EN");
    // the original read another language file in the place of the English one
    let translated = |path: &str| game(&path.replace("TLATE_EN", &format!("TLATE_{language}")));
    let mut player = Player {
        ui: Ui::new(Arc::new(move |p: &str| files(p))),
        career: Career::new(&translated, 0).unwrap(),
        input: fr3_input::Input::new(&game).unwrap(),
        flow: FlowView::default(),
        module: Module::Start,
        window: [0; 2],
        records: Vec::new(),
        open: false,
    };
    let (mut shots, mut failed) = (0, Vec::new());
    for line in script.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        match f[0] {
            "=" => player.head(line),
            ">" if f[1] == "open" => {
                player.flow.from_back = f[2] == "1";
                player.open = true;
                let module = player.module;
                player.with(0.0, |ui, cx| ui.open(module, cx, false));
            }
            ">" => {
                let dt = f32::from_bits(u32::from_str_radix(f[2], 16).unwrap());
                player.pass(dt, f[3..].iter().copied());
            }
            "shot" => {
                let place = |i: usize| f[i].parse().unwrap();
                let list = player.shot(place(2), place(3));
                let target = common::picture_of(&device, player.window);
                let view = target.create_view(&Default::default());
                renderer.draw(&view, player.window, None, false, &list);
                let port = common::pixels(&device, &queue, &target);
                if write {
                    write_png(&dir.join(format!("{}.port.png", f[1])), player.window, &port);
                }
                let original = read_png(&dir.join(format!("{}.png", f[1])));
                assert_eq!(port.len(), original.len(), "{}", f[1]);
                let far = |a: &[u8; 4], b: &[u8; 3]| (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
                let differences = || port.iter().zip(&original).map(|(a, b)| far(a, b));
                let (worst, more) = (differences().max().unwrap(), differences().filter(|&d| d > 1).count());
                println!("{}: {more} pixels differ by more than 1, at most by {worst}", f[1]);
                // where the edge of a triangle of the car runs through the middle of a pixel, the last bit of a corner decides
                if more > 20 {
                    failed.push(f[1]);
                }
                shots += 1;
            }
            "language" => {}
            _ => player.records.push(line.into()),
        }
    }
    assert!(shots > 0 && failed.is_empty(), "{failed:?}");
}
