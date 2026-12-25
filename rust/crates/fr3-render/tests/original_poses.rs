//! Matrices of moving objects and skeletons against those of the running original at the same times: files, curves,
//! joints. The data comes from `scripts/reference/probes/render-world_poses.py`.

mod common;

use std::path::Path;

use fr3_render::pipeline::math::M4;
use fr3_render::pipeline::scene_file::SceneFile;

#[test]
fn moving_objects_and_skeletons_stand_as_in_the_original() {
    let Some(mut renderer) = common::renderer() else { return };
    for name in ["pacbf", "paccf", "jungc", "bayaf"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/render-world-poses_{name}.txt"));
        let text = std::fs::read_to_string(path).unwrap();
        let (mut poses, mut bones, mut worst) = (0, 0, 0.0f32);
        for (step, block) in text.split("end\n").filter(|b| !b.is_empty()).enumerate() {
            let is_result = |l: &&str| l.starts_with("pose ") || l.starts_with("bones ");
            let (results, scene): (Vec<&str>, Vec<&str>) = block.lines().partition(is_result);
            let scene = SceneFile::parse(&scene.join("\n")).unwrap();
            if step == 0 {
                renderer.load_race(&scene.track, scene.players, &[]).unwrap();
            }
            let world = renderer.world_mut().unwrap();
            scene.apply(world);
            for line in results {
                let words: Vec<&str> = line.split(' ').collect();
                let (matrix, numbers): (M4, &[&str]) = match words[..] {
                    ["pose", n, ..] => {
                        poses += 1;
                        (
                            world.animations.movers[n.parse::<usize>().unwrap()].object.matrix,
                            &words[2..],
                        )
                    }
                    ["bones", kind, n, place, ..] => {
                        bones += 1;
                        let n: usize = n.parse().unwrap();
                        let palette = match kind {
                            "mover" => world.animations.movers[n].object.palette.clone(),
                            _ => world.animations.palette(Some(n)),
                        };
                        (palette.unwrap()[place.parse::<usize>().unwrap()], &words[4..])
                    }
                    _ => unreachable!(),
                };
                assert_eq!(numbers.len(), 12);
                for (i, number) in numbers.iter().enumerate() {
                    let original: f32 = number.parse().unwrap();
                    let error = (matrix.0[i / 3][i % 3] - original).abs();
                    worst = worst.max(error);
                    assert!(
                        error <= 2e-5 * original.abs().max(1.0) + 1e-5,
                        "{name}: {} {} {}, number {i}: {} instead of {original}",
                        words[0],
                        words[1],
                        words[2],
                        matrix.0[i / 3][i % 3]
                    );
                }
            }
        }
        println!("{name}: {poses} objects, {bones} joints, largest error {worst}");
        assert!(poses + bones > 0);
    }
}
