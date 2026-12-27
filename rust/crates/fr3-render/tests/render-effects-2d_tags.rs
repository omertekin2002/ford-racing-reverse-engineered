//! The names over the cars of a network race against the triangles of the original's code (`scripts/reference/probes/render-effects-2d_draws.py tags`): the cars
//! of `render-effects-2d_japbf.bin`, whose other cars got names, seen by random cameras. No graphics hardware is needed.

mod common;

use fr3_base::Vec3;
use fr3_base::mem::Image;
use fr3_render::pipeline::gpu::{Corner, Cull, Factor};
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_sim::World;
use fr3_sim::draw::race_draw;

/// The original's draws: whether it shows backs and filters, and corners as x, y, u, v with the colour.
type Drawn = ([bool; 2], Vec<([f32; 4], u32)>);

fn wanted(text: &str) -> Vec<Drawn> {
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("draw ") else {
            continue;
        };
        let [state, filter, count] = rest.split(' ').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        let s: Vec<&str> = state.split('-').collect();
        assert_eq!((s[0], s[2], s[3], s[4]), ("..", "5/6", "n", "n"), "{line}");
        let corners = (lines.by_ref().take(count.parse().unwrap()))
            .map(|l| {
                let w: Vec<&str> = l.split(' ').collect();
                let n = |i: usize| w[i].parse().unwrap();
                ([n(1), n(2), n(4), n(5)], u32::from_str_radix(w[3], 16).unwrap())
            })
            .collect();
        out.push(([s[1] == "1", filter == "2"], corners));
    }
    out
}

#[test]
fn names_equal_those_of_the_original() {
    compare(
        "JAPBF",
        include_bytes!("data/render-effects-2d_japbf.bin"),
        include_bytes!("data/render-effects-2d_tags.bin"),
    );
}

/// Other recordings: `FR3_TAGS=NAME:TRACK` with `NAME.bin` (a state "0" of the race) and `NAME_tags.bin`.
#[test]
fn other_recordings() {
    let Ok(what) = std::env::var("FR3_TAGS") else { return };
    let (name, track) = what.rsplit_once(':').expect("NAME:TRACK");
    let read = |end: &str| std::fs::read(format!("{name}{end}.bin")).unwrap();
    compare(track, &read(""), &read("_tags"));
}

fn compare(track: &str, race: &[u8], file: &[u8]) {
    let Some(mut renderer) = common::renderer() else { return };
    let world = World::load(&Image::state(race, "0").unwrap()).unwrap();
    let cars: Vec<_> = (world.cars.iter())
        .map(|c| (world.db.cars[c.record.unwrap().i()].name.clone(), 0))
        .collect();
    renderer.load_race(track, 1, &cars).unwrap();
    let base = race_draw(&world);
    let (mut names, mut triangles) = (0, 0);
    let mut worst = [0.0f32; 2];
    Image::each(file, |state, texts| {
        let len = u32::from_le_bytes(texts.bytes(0, 4).unwrap().try_into().unwrap());
        let text = std::str::from_utf8(texts.bytes(4, len).unwrap()).unwrap();
        let mut draw = base.clone();
        draw.cars.iter_mut().for_each(|c| c.marker = None);
        let mut head = format!("track {track}\nplayers 1\n");
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("name ") {
                let (car, name) = rest.split_once(' ').unwrap();
                let car: u8 = car.parse().unwrap();
                let car = draw.cars.iter_mut().find(|c| c.car == car && !c.ghost).unwrap();
                car.name = Some(name.to_owned());
            } else if let Some(rest) = line.strip_prefix("car ") {
                let n: Vec<f32> = rest.split(' ').map(|w| w.parse().unwrap()).collect();
                let car = draw
                    .cars
                    .iter_mut()
                    .find(|c| f32::from(c.car) == n[0] && !c.ghost)
                    .unwrap();
                let row = |i| Vec3::new(n[i], n[i + 1], n[i + 2]);
                (car.matrix.right, car.matrix.up) = (row(1), row(4));
                (car.matrix.forward, car.matrix.pos) = (row(7), row(10));
            } else if let Some(shown) = line.strip_prefix("own ") {
                draw.views[0].hide_own_car = shown == "0";
            } else if line.starts_with("size ") || line.starts_with("view ") {
                head += line;
                head.push('\n');
            }
        }
        let scene = SceneFile::parse(&head).unwrap();
        let view = &mut draw.views[0];
        (view.camera, view.fov) = (scene.draw.views[0].camera, scene.draw.views[0].fov);
        let got: Vec<_> = (renderer.record_corners(scene.size, &draw).into_iter())
            .filter(|(pass, _, _, corners)| *pass == 13 && !corners.is_empty())
            .collect();
        let want = wanted(text);
        assert_eq!(got.len(), want.len(), "state {state}\n{text}");
        names += want.len() / 2;
        for ((_, _, draw, corners), (shown, points)) in got.iter().zip(&want) {
            let mine = [draw.state.cull == Cull::None, draw.textures[0].1.linear];
            assert_eq!(mine, *shown, "state {state}");
            assert_eq!(draw.state.blend, Some((Factor::SrcAlpha, Factor::OneMinusSrcAlpha)));
            assert_eq!(corners.len(), points.len(), "state {state}");
            triangles += corners.len() / 3;
            for (g, w) in corners.chunks(3).zip(points.chunks(3)) {
                // Where a triangle begins makes no difference.
                let far = |turn: usize, i: usize| {
                    let part = |c: &Corner| [c.position[0], c.position[1], c.uv[0], c.uv[1]][i];
                    (0..3)
                        .map(|k| (part(&g[(k + turn) % 3]) - w[k].0[i]).abs())
                        .fold(0.0, f32::max)
                };
                let place = |turn| far(turn, 0).max(far(turn, 1));
                let turn = (0..3).min_by(|&a, &b| place(a).total_cmp(&place(b))).unwrap();
                let texture = far(turn, 2).max(far(turn, 3));
                assert!(
                    place(turn) < 0.01 && texture < 1e-4 && g[0].colour == w[0].1,
                    "state {state} {:?}:\n{g:?}\n{w:x?}",
                    scene.size
                );
                worst = [worst[0].max(place(turn)), worst[1].max(texture)];
            }
        }
    })
    .unwrap();
    assert!(names > 10);
    println!(
        "{names} names, {triangles} triangles, largest differences: {} pixels, {} of the texture",
        worst[0], worst[1]
    );
}
