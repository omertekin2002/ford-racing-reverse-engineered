//! Numbers that the original's code gave in the emulator (`docs/original/render-world.md` 10).

use fr3_render::pipeline::gpu::Target;
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_render::pipeline::view::{Fog, View};
use fr3_render::pipeline::world::Config;
use fr3_render::pipeline::world::animate::{FrameTexture, Motion};

fn main_view(size: [u32; 2], fov: f32) -> View {
    let text = format!(
        "players 1\nsize {} {}\nview {fov} 0 1 0 0 0 1 0 0 0 1 0 0 0",
        size[0], size[1]
    );
    let view = SceneFile::parse(&text).unwrap().draw.views[0];
    View::main(&view, 1, size, japbf_fog(), false)
}

fn japbf_fog() -> Fog {
    Config::parse(b"FOG: 0.25 128 180 209\r\n").fog
}

#[test]
fn fog_factor() {
    let view = main_view([640, 480], 70.0);
    let [slope, offset, _, floor] = view.fog.constants();
    for (z, expected) in [
        (10.0, 1.0),
        (45.0, 1.0),
        (45.726, 1.0),
        (100.0, 0.973_443),
        (200.0, 0.924_511),
        (300.0, 0.875_580),
        (550.0, 0.753_251),
        (551.0, 0.752_941),
        (1000.0, 0.752_941),
    ] {
        // The shader takes the projected z.
        let z_clip = view.depth(z) * z;
        let factor = (z_clip * slope + offset).max(floor).min(1.0);
        assert!((factor - expected).abs() < 2e-6, "{z} m: {factor}, original {expected}");
    }
}

#[test]
fn fog_of_the_configuration_files() {
    for (line, expected) in [
        ("FOG: 0.05 225 230 255", 0x0ce1_e6ff),
        ("FOG: 0.20 255 255 179", 0x33ff_ffb3),
        ("FOG: 0.25 128 180 209", 0x3f80_b4d1),
    ] {
        assert_eq!(Config::parse(line.as_bytes()).fog.colour, expected, "{line}");
    }
}

/// 0x4359b0 in the emulator with the angles of the race camera, methods 3 and 4.
#[test]
fn draw_distance_factor() {
    let main = main_view([640, 480], 70.0);
    assert_eq!(main.angles, [1.221_730_4, 0.967_137_9]);
    assert_eq!(main.range[0], 0.734_441_16);
    assert_eq!(main.distance_factor, 0.999_999_76);
    let reflection = View::reflection(&main, 1, Target::MAIN, [640, 480]);
    assert_eq!(reflection.distance_factor, 3.404_000_8);
    assert_eq!((main.ring, reflection.ring), (12, 4));
    assert_eq!(View::reflection(&main, 2, Target::MAIN, [640, 480]).ring, 3);
}

/// Angles seen live with the free camera at 100 degrees and 1280x720 (`docs/original/addons-plugin.md` 11).
#[test]
fn free_camera() {
    let text = "players 1\nsize 1280 720\nview 70 0 1 0 0 0 1 0 0 0 1 0 0 0";
    let mut view = SceneFile::parse(text).unwrap().draw.views[0];
    let race = View::main(&view, 1, [1280, 720], japbf_fog(), false);
    view.free = Some(100.0);
    let mut main = View::main(&view, 1, [1280, 720], japbf_fog(), true);
    assert!((main.angles[0] - 1.745_33).abs() < 1e-6 && (main.angles[1] - 1.181_112_9).abs() < 1e-6);
    assert_eq!(
        (main.range, main.distance_factor),
        ([race.range[0], 30_000.0], race.distance_factor)
    );
    // Props and cars: the factor seen live at 90 and 80 degrees and 640x480.
    main.after_scenery();
    assert!((main.distance_factor - 1.7020).abs() < 1e-4);
    for (degrees, factor) in [(90.0, 1.4281), (80.0, 1.1984)] {
        view.free = Some(degrees);
        let mut main = View::main(&view, 1, [640, 480], japbf_fog(), true);
        main.after_scenery();
        assert!(
            (main.distance_factor - factor).abs() < 1e-4,
            "{degrees}: {}",
            main.distance_factor
        );
    }
    let reflection = View::reflection(&main, 1, Target::MAIN, [1280, 720]);
    assert_eq!((main.ring, reflection.ring, reflection.range[1]), (48, 16, 30_000.0));
    // what is reflected is seen from the game's camera
    view.mirrored = Some(view.camera);
    view.camera.pos.x += 5.0;
    let main = View::main(&view, 1, [1280, 720], japbf_fog(), true);
    let reflection = View::reflection(&main, 1, Target::MAIN, [1280, 720]);
    assert_eq!((main.eye()[0], reflection.eye()[0]), (5.0, 0.0));
}

#[test]
fn texture_transforms_after_31_steps() {
    for (motion, phase, u, v) in [
        (
            Motion::Waterfall,
            -0.308_759_9,
            [1.0, 0.0, 0.0],
            [0.0, 1.0, -0.298_799_9],
        ),
        (Motion::Water, -0.154_379_9, [1.0, 0.0, 0.0], [0.0, 1.0, -0.149_399_9]),
        (Motion::ArrowsLeft, 0.514_599_7, [1.0, 0.0, 0.25], [0.0, 1.0, 0.0]),
        (
            Motion::Rotor,
            0.572_998_8,
            [-0.998_026_3, 0.062_797_59, 0.967_614_3],
            [-0.062_797_59, -0.998_026_3, 1.030_412],
        ),
        (Motion::Surf, 0.085_766_59, [1.0, 0.0, 0.0], [0.0, 1.0, -0.112_363_9]),
        (Motion::Waves, -0.167_244_9, [1.0, 0.0, 0.0], [0.0, 1.0, -0.161_849_9]),
        (
            Motion::Waves2,
            -0.028_302_99,
            [1.0, 0.0, 0.0],
            [0.0, 1.0, -0.027_389_99],
        ),
    ] {
        let (mut p, mut rows) = (0.0, motion.rows(0.0));
        for _ in 0..31 {
            rows = motion.rows(p);
            p = motion.step(p, 0.0166);
        }
        assert!((p - phase).abs() < 1e-7, "{motion:?}: phase {p}, original {phase}");
        for (row, expected) in rows.iter().zip([u, v]) {
            for (x, y) in row.iter().zip(expected) {
                assert!((x - y).abs() < 6e-7, "{motion:?}: {rows:?}, original {u:?} {v:?}");
            }
        }
    }
}

#[test]
fn frames_of_an_animated_texture() {
    let mut texture = FrameTexture {
        texture: 0,
        frames: vec![Some(1), Some(2), Some(3)],
        period: 0.25,
        timer: 0.0,
        index: 0,
        shown: 0,
    };
    let shown: Vec<usize> = (0..9)
        .map(|_| {
            texture.step(0.1);
            texture.shown
        })
        .collect();
    assert_eq!(shown, [0, 0, 2, 2, 2, 3, 3, 1, 1]);
}
