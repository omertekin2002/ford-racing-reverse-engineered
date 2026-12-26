//! Quads of lamp flares against the corners and colours that the original's 0x445c10 made in the emulator
//! (`docs/original/render-world.md` 10). Without a graphics device the test does nothing.

mod common;

use common::{FORMAT, SIZE};
use fr3_render::pipeline::gpu::{
    Constants, Draw, Frame, Gpu, Module, Sampler, ScreenVertex, Shader, State, TexId, Write,
};
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_render::pipeline::view::{Fog, View};
use fr3_render::pipeline::world::flares::{Flare, FlareKind, FlarePainter};

/// Draws a flare in a picture of its own, twice, since how visible it is shows in the next frame, with the left half of the picture hidden or not.
fn draw(
    gpu: &mut Gpu,
    painter: &FlarePainter,
    target: &wgpu::TextureView,
    view: &View,
    size: [u32; 2],
    flare: Flare,
    half_hidden: bool,
) {
    let [w, h] = size.map(|x| x as f32);
    for _ in 0..2 {
        let mut frame = Frame::new(gpu, size);
        view.begin(&mut frame);
        frame.clear(Some([0.0; 4]), true);
        if half_hidden {
            let vertex = |x: f32, y: f32| ScreenVertex {
                position: [x, y, 0.5, 1.0],
                colour: 0xffff_ffff,
                uv: [0.0; 2],
            };
            let geometry = frame.quads(&[
                vertex(0.0, 0.0),
                vertex(w * 0.5, 0.0),
                vertex(w * 0.5, h),
                vertex(0.0, h),
            ]);
            let mut constants = Constants::default();
            constants.no_alpha_test();
            frame.draw(&Draw {
                shader: Shader {
                    module: Module::COMMON,
                    vs: "screen_vs",
                    fs: "texture_fs",
                },
                state: State {
                    z: true,
                    z_write: true,
                    ..State::SCREEN.write(Write::empty())
                },
                constants,
                textures: [(TexId::WHITE, Sampler::CLAMP); 3],
                geometry,
            });
        }
        painter.draw(
            &mut frame,
            view,
            &[flare],
            |_| Some((TexId::WHITE, Sampler::CLAMP)),
            [None; 2],
        );
        frame.finish(Some((target, FORMAT)));
    }
}

/// How bright the sun is in windows of many sizes, wholly visible and half hidden: the original counts the pixels of a quad that grows with the window
/// (`scripts/reference/probes/render-world_flares.py`).
#[test]
fn sun_in_large_windows() {
    let Some((device, queue, _)) = common::device() else {
        return;
    };
    let mut gpu = Gpu::new(&device, &queue);
    let painter = FlarePainter::new(&mut gpu);
    let mut compared = 0;
    for line in include_str!("data/flare-quads.txt").lines() {
        let n: Vec<f32> = line.split(' ').map(|w| w.parse().unwrap()).collect();
        let [w, h, kind, x, _, left, top, right, bottom, total] = n[..] else {
            panic!("{line}")
        };
        let size = [w as u32, h as u32];
        // the lamps have a brightness of their own, and the picture is read back in rows of 256 bytes
        if kind != 8.0 || h < 480.0 || size[0].max(size[1]) > device.limits().max_texture_dimension_2d || w * h > 2e7 {
            continue;
        }
        let texture = common::picture_of(&device, size);
        let target = texture.create_view(&Default::default());
        let scene = SceneFile::parse("players 1\nsize 640 480\nview 70 0 1 0 0 0 1 0 0 0 1 0 0 0").unwrap();
        let view = View::main(&scene.draw.views[0], 1, size, Fog::default(), false);
        let flare = Flare {
            kind: FlareKind::Sun,
            position: [0.0, 0.0, 3000.0],
            direction: [0.0; 3],
            colour: 0xffff_ffff,
            size: 0.05,
            slot: 0,
        };
        for half_hidden in [false, true] {
            draw(&mut gpu, &painter, &target, &view, size, flare, half_hidden);
            let from = if half_hidden { x } else { left };
            let counted = (right.ceil() - from.ceil()) * (bottom.ceil() - top.ceil());
            let expected = (255.0 * (counted / total).min(1.0)) as u8;
            let pixel = common::pixels(&device, &queue, &texture)[(size[1] / 2 * size[0] + size[0] / 2) as usize];
            assert_eq!(pixel[..3], [expected; 3], "{w}x{h}, half hidden {half_hidden}");
            compared += 1;
        }
    }
    assert!(compared >= 8, "{compared}");
}

#[test]
fn lamp_flares() {
    let Some((device, queue, _)) = common::device() else {
        return;
    };
    let mut gpu = Gpu::new(&device, &queue);
    let painter = FlarePainter::new(&mut gpu);
    let texture = common::picture(&device);
    let target = texture.create_view(&Default::default());
    let scene = SceneFile::parse("players 1\nsize 640 480\nview 70 0 1 0 0 0 1 0 0 0 1 0 0 0").unwrap();
    let view = View::main(&scene.draw.views[0], 1, SIZE, Fog::default(), false);
    // The vectors have z_ndc 0.99 at z 10; here the depth follows from z, so size and z grow by the same factor.
    let mut z = 10.0;
    while view.depth(z - 1.5) < 0.99 {
        z += 0.001;
    }
    for (facing, half_hidden, corners, level) in [
        (-0.9f32, false, [[367.1046f32, 220.7533f32], [339.2467, 287.1046]], 0x3a),
        (-0.9, true, [[367.1046, 220.7533], [339.2467, 287.1046]], 0x0e),
        (-1.0, true, [[382.0312, 286.553], [273.447, 302.0312]], 0x16),
    ] {
        let flare = Flare {
            kind: FlareKind::Headlight,
            position: [0.0, 0.0, z],
            direction: [(1.0 - facing * facing).sqrt(), 0.0, facing],
            colour: 0xffff_ffff,
            size: 1.2 * z / 10.0,
            slot: 2,
        };
        draw(&mut gpu, &painter, &target, &view, SIZE, flare, half_hidden);
        let picture = common::pixels(&device, &queue, &texture);
        // The two other corners lie opposite.
        let [a, b] = corners.map(|[x, y]| [x - 320.0, y - 240.0]);
        let corners = [a, b, [-a[0], -a[1]], [-b[0], -b[1]]];
        let mut inside = 0;
        for (i, pixel) in picture.iter().enumerate() {
            let p = [(i as u32 % SIZE[0]) as f32 - 320.0, (i as u32 / SIZE[0]) as f32 - 240.0];
            let distance = (0..4)
                .map(|k| {
                    let ([x0, y0], [x1, y1]) = (corners[k], corners[(k + 1) % 4]);
                    let (dx, dy) = (x1 - x0, y1 - y0);
                    ((p[1] - y0) * dx - (p[0] - x0) * dy) / dx.hypot(dy)
                })
                .fold(f32::MAX, f32::min);
            if distance.abs() < 0.02 {
                continue;
            }
            let expected = if distance > 0.0 { level } else { 0 };
            inside += u32::from(distance > 0.0);
            assert_eq!(
                pixel[..3],
                [expected; 3],
                "facing {facing}, half hidden {half_hidden}, at {p:?}"
            );
        }
        assert!(inside > 1000);
    }
}

/// Every corner of the lamps of cars, the sun and its rings, bit for bit (`scripts/reference/probes/render-world_flare_corners.py`). With `FLARE_CORNERS=DIR` the files
/// of a directory.
#[test]
fn corners_of_flares() {
    let Some(mut renderer) = common::renderer() else { return };
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let dir = std::env::var_os("FLARE_CORNERS").map_or(data, std::path::PathBuf::from);
    let (mut compared, mut wrong) = (0, 0);
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if !name.starts_with("flare-corners_") || !name.ends_with(".txt") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let (theirs, scene): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| l.starts_with("corner "));
        let scene = SceneFile::parse(&scene.join("\n")).unwrap();
        renderer.load_race(&scene.track, scene.players, &scene.cars).unwrap();
        scene.apply(renderer.world_mut().unwrap());
        let drawn = renderer.record_corners(scene.size, &scene.draw);
        let mine: Vec<[f32; 4]> = (drawn.iter().filter(|(_, _, draw, _)| draw.shader.vs == "flare_vs"))
            .flat_map(|(.., corners)| corners.iter().map(|c| c.position))
            .collect();
        let theirs: Vec<[f32; 4]> = (theirs.iter())
            .map(|line| {
                let mut numbers = line.split(' ').skip(1).map(|x| x.parse().unwrap());
                std::array::from_fn(|_| numbers.next().unwrap())
            })
            .collect();
        let differ: Vec<_> = theirs.iter().zip(&mine).filter(|(a, b)| a != b).collect();
        println!(
            "{name}: {} corners, {} of the port, {} differ",
            theirs.len(),
            mine.len(),
            differ.len()
        );
        differ.iter().take(4).for_each(|(a, b)| println!("  {a:?} {b:?}"));
        compared += theirs.len();
        wrong += usize::from(theirs.len() != mine.len() || !differ.is_empty());
    }
    assert!(compared > 100 && wrong == 0);
}
