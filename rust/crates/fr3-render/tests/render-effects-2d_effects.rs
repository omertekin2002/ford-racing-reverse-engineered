//! Every vertex of the effect passes against what the original gave to Direct3D 9 in the same state of the race, with cameras and effects made up at random
//! (`scripts/reference/probes/render-effects-2d_draws.py random`). No graphics hardware is needed.

mod common;
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;

use fr3_api::draw::View;
use fr3_base::mem::Image;
use fr3_render::pipeline::gpu::{Corner, Cull, Draw, Factor, State, Target, TexId, Write};
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_sim::World;
use fr3_sim::draw::race_draw;
use fr3_sim::modes::raceline::ribbon::Ribbon;
use std::sync::Arc;

/// Corners that follow each other with the same place, states and texture.
struct Run {
    head: String,
    corners: Vec<Corner>,
}

fn push(runs: &mut Vec<Run>, head: String, corners: impl IntoIterator<Item = Corner>) {
    match runs.last_mut() {
        Some(run) if run.head == head => run.corners.extend(corners),
        _ => runs.push(Run {
            head,
            corners: corners.into_iter().collect(),
        }),
    }
}

/// `Z test, Z write - cull - blend - alpha test` as the probe writes them. The write mask is left out: nothing reads the alpha channel after these passes.
fn state_word(state: &State, reference: f32) -> String {
    let factor = |f| match f {
        Factor::One => 2,
        Factor::SrcAlpha => 5,
        Factor::OneMinusSrcAlpha => 6,
        _ => 0,
    };
    format!(
        "{}{}-{}-{}-{}",
        if state.z { "Z" } else { "." },
        if state.z && state.z_write { "W" } else { "." },
        match state.cull {
            Cull::None => 1,
            Cull::Clockwise => 2,
            Cull::CounterClockwise => 3,
        },
        state
            .blend
            .map_or("o".to_owned(), |(a, b)| format!("{}/{}", factor(a), factor(b))),
        if reference < 0.0 {
            "n".to_owned()
        } else {
            format!("{:x}", (reference * 255.0).round() as u32)
        },
    )
}

fn sampler(draw: &Draw) -> String {
    let s = draw.textures[0].1;
    format!(
        "{}{}{}{}:{}",
        if s.clamp_u { 'c' } else { 'w' },
        if s.clamp_v { 'c' } else { 'w' },
        if s.linear { 2 } else { 1 },
        if s.mips { 2 } else { 0 },
        draw.constants.0[18][2]
    )
}

/// Adds the world matrix of a draw to its corners, as the probe does. It is that of the eye of a view, or none.
fn relative(corners: &mut [Corner], draw: &Draw, views: &[View]) {
    let c = &draw.constants.0;
    let offset: [f32; 3] = std::array::from_fn(|i| (7..10).map(|column| c[column][3] * c[column][i]).sum());
    let eye = views.iter().map(|v| v.camera.pos).find(|p| {
        let away = [p.x + offset[0], p.y + offset[1], p.z + offset[2]];
        away.iter().all(|x| x.abs() < 0.01)
    });
    match eye {
        Some(eye) => {
            for corner in corners {
                for (x, eye) in corner.position.iter_mut().zip([eye.x, eye.y, eye.z]) {
                    *x -= eye;
                }
            }
        }
        None => assert_eq!(offset, [0.0; 3]),
    }
}

/// Draws of the original: `draw PLACE TARGET STATE TEXTURE SAMPLER KIND N`, then N corners.
fn wanted(text: &str) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("draw ") else {
            continue;
        };
        let w: Vec<&str> = rest.split(' ').collect();
        let [place, target, state, texture, sampler, _kind, count] = w[..] else {
            panic!("{line}")
        };
        // Alpha reference with its function, fog and write mask behind the first four parts of the state.
        let s: Vec<&str> = state.split('-').collect();
        let reference = s[3].split(':').next().unwrap();
        assert_eq!(s[4], "n", "fog is on in {line}");
        // Between magnification and mip maps stands the minification filter: anisotropic with one sample, which is linear.
        let sampler = format!("{}{}", &sampler[..3], &sampler[4..]);
        let place = place.replace("thrown", "leaves").replace("boxes", "leaves");
        let head = format!(
            "{place} {target} {}-{}-{}-{reference} {texture} {sampler}",
            s[0], s[1], s[2]
        );
        let corners = lines.by_ref().take(count.parse().unwrap()).map(|l| {
            let v: Vec<&str> = l.split(' ').collect();
            let n = |i: usize| v[i].parse::<f32>().unwrap();
            Corner {
                position: [n(0), n(1), n(2), n(3)],
                colour: u32::from_str_radix(v[4], 16).unwrap(),
                uv: [n(5), n(6)],
            }
        });
        push(&mut runs, head, corners);
    }
    runs
}

fn far(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

fn place(pass: u8, texture: &str) -> Option<&'static str> {
    Some(match (pass, texture) {
        (4, "TYRE_SKID" | "TYRE_DENT") => "skid",
        (4, "RACELINE") => "line",
        (12, "SNOW_FLAKE") => "snow",
        (12, "LEAFS") => "leaves",
        (12, "SPARK-") => "sparks",
        (12, _) => "particles",
        (13, _) => "markers",
        (15, "SPEED_STREAK") => "streaks",
        (15, _) => "blur",
        _ => return None,
    })
}

/// Largest differences seen: pixels or metres, depth, texture. Colours are equal.
#[derive(Debug, Default)]
struct Worst {
    place: f32,
    depth: f32,
    uv: f32,
    corners: usize,
}

/// `drawn_cars`: the original drew cars and their shadows in these states. Skid marks take over the sampler of the draw before them.
fn compare(name: &str, image: &[u8], draws: &[u8], drawn_cars: bool) {
    let Some(mut renderer) = common::renderer() else { return };
    let mut worst = Worst::default();
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    let mut geometry = None;
    Image::each(draws, |state, texts| {
        let len = u32::from_le_bytes(texts.bytes(0, 4).unwrap().try_into().unwrap());
        let text = std::str::from_utf8(texts.bytes(4, len).unwrap()).unwrap();
        let (_, scene): (Vec<&str>, Vec<&str>) = text
            .lines()
            .partition(|l| l.starts_with("draw ") || l.starts_with(|c: char| c == '-' || c.is_ascii_digit()));
        let (phase, scene): (Vec<&str>, Vec<&str>) = scene.into_iter().partition(|l| l.starts_with("phase "));
        let scene = SceneFile::parse(&scene.join("\n")).unwrap();
        let mut world = World::load(&Image::state(image, state).unwrap()).unwrap();
        let known = geometry.is_some();
        // The cells of the track, to which skid marks belong, are not in an image.
        world.geometry = geometry.get_or_insert_with(|| track::geometry(&scene.track, 0)).clone();
        world.ribbon = Arc::new(Ribbon::new(&world.line, &world.geometry));
        let mut draw = race_draw(&world);
        assert_eq!(draw.views.len(), scene.draw.views.len());
        for (view, seen) in draw.views.iter_mut().zip(&scene.draw.views) {
            (view.camera, view.fov) = (seen.camera, seen.fov);
        }
        // An image does not hold the clock of the markers.
        let phase: f32 = phase[0][6..].parse().unwrap();
        (draw.cars.iter_mut().filter_map(|c| c.marker.as_mut())).for_each(|m| m.phase = phase);
        if !known {
            let cars: Vec<_> = (0..world.cars.len())
                .map(|i| {
                    let record = world.cars[i].record.expect("a car of the database");
                    (world.db.cars[record.i()].name.clone(), 0)
                })
                .collect();
            renderer.load_race(&scene.track, scene.players, &cars).unwrap();
        }
        scene.apply(renderer.world_mut().unwrap());
        // The copy of the frame before must be there.
        let mut before = draw.clone();
        before.views.iter_mut().for_each(|v| v.boost_blur = 1.0);
        renderer.record(scene.size, &before);
        let set = renderer.world_mut().unwrap().scene().set.clone();
        let misc = renderer.misc().unwrap().clone();
        let texture = |id: TexId| {
            let of = |list: &[fr3_render::pipeline::model::SetTexture], mark: &str| {
                let t = list.iter().find(|t| t.id == Some(id))?;
                Some(format!("{mark}{}", t.name))
            };
            of(&misc.textures, "0:").or_else(|| of(&set.textures, ""))
        };
        let mut got = Vec::new();
        for (pass, target, d, mut corners) in renderer.record_corners(scene.size, &draw) {
            if d.shader.vs == "world_vs" {
                relative(&mut corners, &d, &draw.views);
            }
            if corners.is_empty() {
                continue;
            }
            let texture = texture(d.textures[0].0).unwrap_or("COPY".to_owned());
            let short = texture.trim_start_matches("0:");
            let short = if texture == "0:SPARK" { "SPARK-" } else { short };
            let (Some(place), true) = (place(pass, short), d.shader.vs != "flare_vs") else {
                continue;
            };
            if place == "blur" && target != Target::MAIN {
                continue;
            }
            let target = if target == Target::MAIN { "main" } else { "reflection" };
            let state = state_word(&d.state, d.constants.0[18][0]);
            assert!(d.constants.0[18][1] == 0.0, "fog in {place}");
            assert!(d.state.write.contains(Write::COLOR));
            push(
                &mut got,
                format!("{place} {target} {state} {texture} {}", sampler(&d)),
                corners,
            );
        }
        let mut want = wanted(text);
        // The original draws the streaks of both players before the blur of the first; they lie in different halves of the window.
        for runs in [&mut got, &mut want] {
            runs.sort_by_key(|r| r.head.starts_with("blur"));
        }
        let heads = |runs: &[Run]| {
            let row = |r: &Run| {
                let shown = if drawn_cars || !r.head.starts_with("skid main") {
                    &r.head
                } else {
                    r.head.rsplit_once(' ').unwrap().0
                };
                format!("{shown} {}", r.corners.len())
            };
            runs.iter().map(row).collect::<Vec<String>>()
        };
        let (g, w) = (heads(&got), heads(&want));
        let first = (0..g.len().max(w.len())).find(|&i| g.get(i) != w.get(i));
        if let (Some(i), true) = (first, std::env::var_os("SHOW").is_some()) {
            for (name, runs) in [("got", &got), ("want", &want)] {
                for run in runs.iter().skip(i.saturating_sub(3)).take(8) {
                    println!("{name} {}", run.head);
                    for c in run.corners.iter().step_by(6) {
                        println!("    {:?} {:08x}", c.position, c.colour);
                    }
                }
            }
        }
        assert!(
            first.is_none(),
            "{name} state {state}: {:?} instead of {:?}",
            first.map(|i| g.get(i)),
            first.map(|i| w.get(i))
        );
        for (got, want) in got.iter().zip(&want) {
            *seen.entry(want.head.split(' ').next().unwrap().to_owned()).or_default() += want.corners.len() / 3;
            for (i, (g, w)) in got.corners.chunks(3).zip(want.corners.chunks(3)).enumerate() {
                // Where a triangle begins and which way round it goes makes no difference: nothing is culled.
                const TURNS: [[usize; 3]; 6] = [[0, 1, 2], [1, 2, 0], [2, 0, 1], [0, 2, 1], [2, 1, 0], [1, 0, 2]];
                let turned = |turn: [usize; 3]| (0..3).map(move |k| (&g[turn[k]], &w[k]));
                let error = |turn| {
                    let one = |(g, w): (&Corner, &Corner)| far(&g.position, &w.position) + far(&g.uv, &w.uv);
                    turned(turn).map(one).fold(0.0, f32::max)
                };
                let turn = TURNS
                    .into_iter()
                    .min_by(|&a, &b| error(a).total_cmp(&error(b)))
                    .unwrap();
                for (g, w) in turned(turn) {
                    let at = format!("{name} state {state}, {}, triangle {i}:\n{g:?}\n{w:?}", want.head);
                    // Pixels come from sums with half the size of the picture.
                    let least = if w.position[3] == 1.0 { 1.0 } else { 240.0 };
                    let size = w.position[0].abs().max(w.position[1].abs()).max(least);
                    let place = far(&g.position[..2], &w.position[..2]) / size;
                    let depth = far(&g.position[2..], &w.position[2..]) / size;
                    let uv = far(&g.uv, &w.uv);
                    assert!(
                        place <= 2e-6 && depth <= 2e-6 && uv <= 2e-6 && g.colour == w.colour,
                        "{at}"
                    );
                    worst.place = worst.place.max(place);
                    worst.depth = worst.depth.max(depth);
                    worst.uv = worst.uv.max(uv);
                    worst.corners += 1;
                }
            }
        }
    })
    .unwrap();
    println!("{name}: triangles {seen:?}, largest differences {worst:?}");
}

/// Other recordings: `FR3_EFFECTS=DIR` with files `NAME.bin` and `NAME_draws.bin` for each name, which ends with `_bare` when the original drew no cars.
#[test]
fn other_recordings() {
    let Some(folder) = std::env::var_os("FR3_EFFECTS") else {
        return;
    };
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if let Some(name) = name.strip_suffix("_draws.bin") {
            let image = std::fs::read(path.with_file_name(format!("{name}.bin"))).unwrap();
            compare(name, &image, &std::fs::read(&path).unwrap(), !name.ends_with("_bare"));
        }
    }
}

macro_rules! states {
    ($($(#[$doc:meta])* $name:ident, $drawn_cars:literal;)*) => {$(
        $(#[$doc])*
        #[test]
        fn $name() {
            compare(
                stringify!($name),
                include_bytes!(concat!("data/render-effects-2d_", stringify!($name), ".bin")),
                include_bytes!(concat!("data/render-effects-2d_", stringify!($name), "_draws.bin")),
                $drawn_cars,
            );
        }
    )*};
}
states! {
    /// Skid marks of a real slide, everything else made up.
    japbf, true;
    /// Boxes of falling leaves.
    engaf, false;
    /// DRAFTING: the marker over the target, speed streaks.
    oval, false;
    /// RACELINE.
    japaf, false;
    /// Two players.
    split, false;
}
