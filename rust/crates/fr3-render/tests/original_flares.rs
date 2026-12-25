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
        // How visible a flare is shows in the next frame.
        for _ in 0..2 {
            let mut frame = Frame::new(&mut gpu, SIZE);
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
                    vertex(320.0, 0.0),
                    vertex(320.0, 480.0),
                    vertex(0.0, 480.0),
                ]);
                let mut constants = Constants::default();
                constants.0[20] = [640.0, 480.0, 0.0, 0.0];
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
                &view,
                &[flare],
                |_| Some((TexId::WHITE, Sampler::CLAMP)),
                [None; 2],
            );
            frame.finish(Some((&target, FORMAT)));
        }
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
