//! Finished pictures of the career pages, pages and renderer together, against the back buffer of the running original
//! (`scripts/reference/probes/ui-career_pictures.py`), which gets the same careers, keys and passes. The original's pictures come from Mesa's
//! software rasteriser; the test runs only on one.
//!
//! With `FR3_CAREER_PICTURES=DIR` it takes what that probe has written there instead, and writes what it has drawn as `DIR/NAME.port.png`.

#[path = "../../fr3-ui/tests/ui-career_state/mod.rs"]
mod career_state;
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use career_state::{State, float};
use fr3_api::input::{Action, InputEvent, Phase, Source};
use fr3_api::ui2d::{DrawList, Prim};
use fr3_render::pipeline::OriginalRenderer;
use fr3_ui::{Context, Module, Ui};

fn game(path: &str) -> Option<Vec<u8>> {
    use fr3_vfs::Vfs;
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    fr3_vfs::DirVfs::open(game).ok()?.read(path).ok()
}

fn module(number: &str) -> Module {
    use Module::*;
    let pages = [
        SingleplayerMode,
        DriverDetails,
        DriverStats,
        CompetitionSelect,
        CompetitionDescription,
        ChallengeSelect,
        Instructions,
        DriverpHighScores,
        TrophyCollection,
        Rewards,
        EndOfRound,
        PauseOptionsPlayer1,
        RaceEnd,
        RaceResults,
        RoundResults,
        CompetitionIntro,
        RoundIntro,
    ];
    let number = number.parse().unwrap();
    pages.into_iter().find(|m| *m as i32 == number).unwrap()
}

struct Player {
    ui: Ui,
    state: State,
    input: fr3_input::Input,
    window: [u32; 2],
}

impl Player {
    fn with<T>(&mut self, dt: f32, f: impl FnOnce(&mut Ui, &mut Context) -> T) -> T {
        let mut cx = Context {
            career: &mut self.state.career,
            world: Some(&self.state.world),
            flow: &self.state.flow,
            input: &mut self.input,
            window: self.window,
            dt,
        };
        f(&mut self.ui, &mut cx)
    }

    fn key(&mut self, key: &str) {
        let action = match key {
            "up" => Action::Up,
            "down" => Action::Down,
            "left" => Action::Left,
            "right" => Action::Right,
            "select" => Action::Select,
            "back" => Action::Back,
            other => panic!("{other}"),
        };
        let event = InputEvent {
            player: 0,
            action,
            phase: Phase::Pressed,
            value: 1.0,
            source: Source::Keyboard,
            control: 0,
        };
        self.with(0.0, |ui, cx| ui.input(&[event], &[], cx));
    }

    /// The last picture. Each model must stand at the place and the angle that the original's had, after the passes that its files took.
    fn picture(&mut self, models: &[&str]) -> DrawList {
        let mut list = DrawList::default();
        self.with(0.0, |ui, cx| ui.draw(cx, &mut list));
        let mut at = models.iter();
        for (_, prim) in &list.prims {
            if let Prim::Model(m) = prim {
                let (x, yaw) = at.next().unwrap().split_once(',').unwrap();
                assert_eq!([m.translation[0], m.rotation[0]], [float(x), float(yaw)], "{}", m.shape);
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
    let given = std::env::var_os("FR3_CAREER_PICTURES").map(PathBuf::from);
    let write = given.is_some();
    let dir = given.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ui-career_pictures"));
    let script = std::fs::read_to_string(dir.join("script.txt")).unwrap();
    let mut renderer = OriginalRenderer::new(&device, &queue, common::FORMAT, files.clone());
    let mut player = Player {
        ui: Ui::new(Arc::new(move |p: &str| files(p))),
        state: State::new(&game, 0),
        input: fr3_input::Input::new(&game).unwrap(),
        window: [0; 2],
    };
    let (mut shots, mut failed) = (0, Vec::new());
    for line in script.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        match (f[0], f[1]) {
            ("=", _) => {
                let size = line.split_once(" | ").unwrap().1;
                let size: Vec<u32> = size.split(' ').map(|v| v.parse().unwrap()).collect();
                player.window = [size[0], size[1]];
            }
            (">", "state") => player.state.read(line.strip_prefix("> state ").unwrap()),
            (">", "open") => player.with(0.0, |ui, cx| ui.open(module(f[2]), cx, false)),
            (">", "key") => player.key(f[2]),
            (">", "pass") => {
                player.state.flow.tick_dt = Some(float(f[3]));
                player.with(float(f[2]), |ui, cx| {
                    ui.input(&[], &[], cx);
                    ui.frame(cx, &mut Vec::new());
                    // of the next pass: the probe stops the game behind it
                    ui.load_files();
                });
            }
            ("shot", name) => {
                let list = player.picture(&f[2..]);
                let target = common::picture_of(&device, player.window);
                let view = target.create_view(&Default::default());
                renderer.draw(&view, player.window, None, false, &list);
                let port = common::pixels(&device, &queue, &target);
                if write {
                    write_png(&dir.join(format!("{name}.port.png")), player.window, &port);
                }
                let original = read_png(&dir.join(format!("{name}.png")));
                assert_eq!(port.len(), original.len(), "{name}");
                let far = |a: &[u8; 4], b: &[u8; 3]| (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
                let differences = || port.iter().zip(&original).map(|(a, b)| far(a, b));
                let (worst, more) = (differences().max().unwrap(), differences().filter(|&d| d > 2).count());
                println!("{name}: {more} pixels differ by more than 2, at most by {worst}");
                // where the edge of a triangle goes through the middle of a pixel, Mesa's OpenGL behind the original and its Vulkan here can decide
                // differently: one pixel in one of these pictures (`instr3`)
                if more > 2 {
                    failed.push(name.to_owned());
                }
                shots += 1;
            }
            _ => panic!("{line}"),
        }
    }
    assert!(shots > 0 && failed.is_empty(), "{failed:?}");
}
