//! The 2D layer against the original's code: random pictures, texts, fills and lines at eight window sizes, in a menu, in the HUD and outside the 2D mode,
//! with the plugin's rule for wide screens (`scripts/reference/probes/render-effects-2d_draws.py flat`). Every corner that Direct3D 9 got is compared.

mod common;

use std::collections::BTreeMap;

use fr3_api::ui2d::{Blend, Corner, DrawList, Layer, Picture, Prim, Rect};
use fr3_base::mem::Image;
use fr3_render::pipeline::gpu::{self, Cull, Factor};

const MISC: &str = "3DDATA/MISC";

fn numbers(words: &[&str]) -> Vec<f32> {
    words.iter().map(|w| w.parse().unwrap()).collect()
}

fn argb(word: &str) -> u32 {
    u32::from_str_radix(word, 16).unwrap()
}

/// The primitive of a line of the test data.
fn primitive(line: &str) -> Prim {
    let w: Vec<&str> = line.split(' ').collect();
    let quad = |picture, colour, n: Vec<f32>| {
        const UV: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        Prim::Picture {
            picture,
            corners: std::array::from_fn(|i| Corner {
                x: n[2 * i],
                y: n[2 * i + 1],
                u: UV[i][0],
                v: UV[i][1],
            }),
            colour,
            blend: Blend::Alpha,
        }
    };
    let points = |n: &[f32]| n.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    match w[0] {
        "picture" => quad(Picture::Pcg(w[1].into(), w[2].into()), argb(w[3]), numbers(&w[4..])),
        "dot" => quad(
            Picture::Model(MISC.into(), "MAP_DOT".into()),
            argb(w[1]),
            numbers(&w[2..]),
        ),
        "text" => {
            let n = numbers(&w[4..9]);
            let units: Vec<u16> = (w[9].as_bytes().chunks_exact(4))
                .map(|c| u16::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
                .collect();
            Prim::Text {
                text: String::from_utf16(&units).unwrap(),
                x: n[0],
                y: n[1],
                font: w[1].parse().unwrap(),
                style: w[2].parse().unwrap(),
                colour: argb(w[3]),
                scale: n[2],
                about: [n[3], n[4]],
            }
        }
        "fill" => {
            let n = numbers(&w[2..]);
            Prim::Fill {
                rect: Rect {
                    x0: n[0],
                    y0: n[1],
                    x1: n[2],
                    y1: n[3],
                },
                colour: argb(w[1]),
            }
        }
        "strip" | "line" => {
            let n = numbers(&w[2..]);
            Prim::Line {
                points: points(&n[1..]),
                width: n[0],
                colour: argb(w[1]),
                picture: (w[0] == "strip").then(|| Picture::Model(MISC.into(), "MAP_TRACK".into())),
            }
        }
        _ => panic!("{line}"),
    }
}

/// `cull - blend sampler` as the probe writes them. Lines and dots of the map take over the addresses of the picture drawn before them, and it is always one
/// that is clamped.
fn state(draw: &gpu::Draw, kind: &str) -> String {
    let cull = match draw.state.cull {
        Cull::None => 1,
        Cull::Clockwise => 2,
        Cull::CounterClockwise => 3,
    };
    let blend = match draw.state.blend {
        None => "o",
        Some((Factor::SrcAlpha, Factor::OneMinusSrcAlpha)) => "5/6",
        _ => "?",
    };
    let s = draw.textures[0].1;
    let address = |clamp| if clamp { 'c' } else { 'w' };
    let sampler = match kind {
        "fill" | "line" => "-".to_owned(),
        "dot" | "strip" => "  2".to_owned(),
        _ => format!(
            "{}{}{}",
            address(s.clamp_u),
            address(s.clamp_v),
            if s.linear { 2 } else { 1 }
        ),
    };
    assert!(!draw.state.z && draw.constants.0[18][0] < 0.0 && !s.mips);
    format!("{cull}-{blend} {sampler}")
}

/// States, corners (x, y, u, v) and colours of a draw of the original.
type Drawn = (String, Vec<[f32; 4]>, Vec<u32>);

/// Largest differences.
#[derive(Debug, Default)]
struct Worst {
    pixels: f32,
    texture: f32,
}

fn same(got: &[(gpu::Draw, Vec<gpu::Corner>)], want: &[Drawn], kind: &str, worst: &mut Worst) -> Result<(), String> {
    if got.len() != want.len() {
        return Err(format!("{} draws instead of {}", got.len(), want.len()));
    }
    for ((draw, corners), (head, points, colours)) in got.iter().zip(want) {
        let state = state(draw, kind);
        if state != *head || corners.len() != points.len() {
            return Err(format!("{state} {} instead of {head} {}", corners.len(), points.len()));
        }
        let mine: Vec<[f32; 4]> = (corners.iter())
            .map(|c| [c.position[0], c.position[1], c.uv[0], c.uv[1]])
            .collect();
        for (i, (g, w)) in mine.chunks(3).zip(points.chunks(3)).enumerate() {
            // Where a triangle begins makes no difference, but the way round does.
            let far = |t: usize, a: std::ops::Range<usize>| {
                let one = |k: usize| a.clone().map(move |a| (g[(k + t) % 3][a] - w[k][a]).abs());
                (0..3).flat_map(one).fold(0.0, f32::max)
            };
            let turn = (0..3).min_by(|&a, &b| far(a, 0..2).total_cmp(&far(b, 0..2))).unwrap();
            let (pixels, texture) = (far(turn, 0..2), far(turn, 2..4));
            if pixels > 1e-3 || texture > 1e-5 || corners[i * 3].colour != colours[i * 3] {
                let colours = [corners[i * 3].colour, colours[i * 3]];
                return Err(format!("triangle {i}: {g:?}\ninstead of {w:?} {colours:08x?}"));
            }
            worst.pixels = worst.pixels.max(pixels);
            worst.texture = worst.texture.max(texture);
        }
    }
    Ok(())
}

#[test]
fn random_calls() {
    let Some(mut renderer) = common::renderer() else { return };
    let file = match std::env::var_os("FR3_FLAT") {
        Some(path) => std::fs::read(path).unwrap(),
        None => include_bytes!("data/render-effects-2d_flat.bin").to_vec(),
    };
    let image = Image::state(&file, "calls").unwrap();
    let len = u32::from_le_bytes(image.bytes(0, 4).unwrap().try_into().unwrap());
    let text = std::str::from_utf8(image.bytes(4, len).unwrap()).unwrap();
    let mut lines = text.lines().peekable();
    let mut seen = BTreeMap::<(String, String), [usize; 2]>::new();
    let (mut worst, mut problems) = (Worst::default(), Vec::new());
    while let Some(head) = lines.next() {
        // size W H LAYER clip x0 y0 x1 y1
        let w: Vec<&str> = head.split(' ').collect();
        let size = [w[1].parse().unwrap(), w[2].parse().unwrap()];
        let layer = match w[3] {
            "menu" => Layer::Menu,
            "hud" => Layer::Hud,
            _ => Layer::Raw,
        };
        let c = numbers(&w[5..]);
        let line = lines.next().unwrap();
        let kind = line.split(' ').next().unwrap();
        let mut want: Vec<Drawn> = Vec::new();
        while let Some(line) = lines.next_if(|l| l.starts_with("draw ")) {
            let w: Vec<&str> = line.split(' ').collect();
            let s: Vec<&str> = w[1].split('-').collect();
            let sampler = match kind {
                "dot" | "strip" => format!("  {}", &w[2][2..]),
                _ => w[2].to_owned(),
            };
            assert_eq!((&s[0][..1], s[3], s[4]), (".", "n", "n"), "{line}");
            let mut draw = (format!("{}-{} {sampler}", s[1], s[2]), Vec::new(), Vec::new());
            for corner in lines.by_ref().take(w[3].parse().unwrap()) {
                let v: Vec<&str> = corner.split(' ').collect();
                let n = |i: usize| v[i].parse::<f32>().unwrap();
                // Fills have no texture coordinates; what stands there is left over.
                let uv = if w[2] == "-" { [0.0; 2] } else { [n(4), n(5)] };
                draw.1.push([n(1), n(2), uv[0], uv[1]]);
                draw.2.push(argb(v[3]));
            }
            want.push(draw);
        }
        let mut list = DrawList::default();
        let clip = Rect {
            x0: c[0],
            y0: c[1],
            x1: c[2],
            y1: c[3],
        };
        list.push(layer, Prim::Clip(Some(clip)));
        list.push(layer, primitive(line));
        let got = renderer.record_list(size, &list);
        let count = seen.entry((kind.to_owned(), w[3].to_owned())).or_default();
        count[0] += 1;
        count[1] += got.iter().map(|(_, corners)| corners.len() / 3).sum::<usize>();
        if let Err(problem) = same(&got, &want, kind, &mut worst) {
            problems.push(format!("{head}\n{line}\n{problem}"));
        }
    }
    println!("calls and triangles {seen:?}, largest differences {worst:?}");
    println!(
        "{}",
        problems
            .iter()
            .take(8)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n\n")
    );
    assert_eq!(problems.len(), 0);
}
