//! The 2D layer against the original's code: random pictures, texts, fills and lines at eight window sizes, in a menu, in the HUD and outside the 2D mode,
//! with the plugin's rule for wide screens (`scripts/reference/probes/render-effects-2d_draws.py flat`), alone and up to twelve after each other, since the
//! original gathers what follows each other in buffers. Every corner that Direct3D 9 got is compared.

mod common;
#[path = "render-effects-2d_lines/mod.rs"]
mod lines;

use std::collections::BTreeMap;

use fr3_api::ui2d::{DrawList, Prim, Rect};
use fr3_base::mem::Image;
use fr3_render::pipeline::gpu::{self, Cull, Factor};
use lines::{argb, layer, numbers, primitive};

/// A triangle: states, corners (x, y, u, v) and colour.
type Triangle = (String, [[f32; 4]; 3], u32);

/// `cull - blend sampler` as the probe writes them. A film sets no blending and no culling: it covers what is behind it whatever was set before.
fn state(draw: &gpu::Draw, film: bool) -> String {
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
    let filter = if s.linear { 2 } else { 1 };
    let sampler = match draw.shader.fs {
        "colour_fs" => "-".to_owned(),
        _ => format!("{}{}{filter}", address(s.clamp_u), address(s.clamp_v)),
    };
    assert!(!draw.state.z && !s.mips);
    // The port lets pass what has at least half a step more than the reference.
    let tested = match draw.constants.0[18][0] * 255.0 {
        below if below < 0.0 => "n".to_owned(),
        least => format!("{:x}:5", (least - 0.5) as u32),
    };
    if film {
        format!("film {sampler}")
    } else {
        format!("{cull}-{blend}-{tested} {sampler}")
    }
}

/// Largest differences.
#[derive(Debug, Default)]
struct Worst {
    pixels: f32,
    texture: f32,
}

/// `addresses`: they are compared, too. Lines and dots of the map take over those of the picture drawn before them, and that is always one that is clamped.
fn same(got: &[Triangle], want: &[Triangle], addresses: bool, worst: &mut Worst) -> Result<(), String> {
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        let states = [g, w].map(|t| match t.0.rsplit_once(' ') {
            Some((head, sampler)) if !addresses && sampler != "-" => format!("{head} {}", &sampler[2..]),
            _ => t.0.clone(),
        });
        // Where a triangle begins makes no difference, but the way round does.
        let far = |t: usize, a: std::ops::Range<usize>| {
            let one = |k: usize| a.clone().map(move |a| (g.1[(k + t) % 3][a] - w.1[k][a]).abs());
            (0..3).flat_map(one).fold(0.0, f32::max)
        };
        let turn = (0..3).min_by(|&a, &b| far(a, 0..2).total_cmp(&far(b, 0..2))).unwrap();
        let (pixels, texture) = (far(turn, 0..2), far(turn, 2..4));
        if states[0] != states[1] || pixels > 1e-3 || texture > 1e-5 || g.2 != w.2 {
            return Err(format!("triangle {i}: {g:x?}\ninstead of {w:x?}"));
        }
        worst.pixels = worst.pixels.max(pixels);
        worst.texture = worst.texture.max(texture);
    }
    if got.len() != want.len() {
        return Err(format!("{} triangles instead of {}", got.len(), want.len()));
    }
    Ok(())
}

/// Takes the draws of a group.
fn wanted<'a>(lines: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>, film: bool) -> Vec<Triangle> {
    let mut out = Vec::new();
    while let Some(line) = lines.next_if(|l| l.starts_with("draw ")) {
        let (head, count) = line.rsplit_once(' ').unwrap();
        let (state, sampler) = head[5..].split_once(' ').unwrap();
        let s: Vec<&str> = state.split('-').collect();
        assert_eq!((&s[0][..1], s[4]), (".", "n"), "{line}");
        let state = if film {
            format!("film {sampler}")
        } else {
            format!("{}-{}-{} {sampler}", s[1], s[2], s[3])
        };
        let corners: Vec<([f32; 4], u32)> = (lines.by_ref().take(count.parse().unwrap()))
            .map(|corner| {
                let v: Vec<&str> = corner.split(' ').collect();
                let n = |i: usize| v[i].parse::<f32>().unwrap();
                // Fills have no texture coordinates; what stands there is left over.
                let uv = if sampler == "-" { [0.0; 2] } else { [n(4), n(5)] };
                ([n(1), n(2), uv[0], uv[1]], argb(v[3]))
            })
            .collect();
        out.extend((corners.chunks(3)).map(|t| (state.clone(), [t[0].0, t[1].0, t[2].0], t[0].1)));
    }
    out
}

#[test]
fn random_calls() {
    let given = std::env::var_os("FR3_FLAT").map(|path| std::fs::read(path).unwrap());
    compare(&given.unwrap_or_else(|| include_bytes!("data/render-effects-2d_flat.bin").to_vec()));
}

/// Pictures with an alpha test (0x421600), as the bar of the network pages has them, between ordinary ones and texts (`.. flat .. --seed 2 --kinds
/// picture,tested,tested,text`): they are not blended.
#[test]
fn pictures_with_an_alpha_test() {
    compare(include_bytes!("data/render-effects-2d_tested.bin"));
}

fn compare(file: &[u8]) {
    let Some(mut renderer) = common::renderer() else { return };
    let image = Image::state(file, "calls").unwrap();
    let len = u32::from_le_bytes(image.bytes(0, 4).unwrap().try_into().unwrap());
    let text = std::str::from_utf8(image.bytes(4, len).unwrap()).unwrap();
    let mut lines = text.lines().peekable();
    let mut seen = BTreeMap::<(String, String), usize>::new();
    let (mut worst, mut problems, mut triangles) = (Worst::default(), Vec::new(), 0);
    while let Some(head) = lines.next() {
        // size W H LAYER
        let w: Vec<&str> = head.split(' ').collect();
        let size = [w[1].parse().unwrap(), w[2].parse().unwrap()];
        let mut list = DrawList::default();
        let mut calls = String::new();
        let (mut film, mut addresses) = (false, true);
        while let Some(line) = lines.next_if(|l| !l.starts_with("draw ") && !l.starts_with("size ")) {
            let (kind, rest) = line.split_once(' ').unwrap();
            let n: Vec<&str> = rest.split(' ').collect();
            if kind == "clip" {
                let [x0, y0, x1, y1] = numbers(&n)[..].try_into().unwrap();
                list.push(layer(w[3]), Prim::Clip(Some(Rect { x0, y0, x1, y1 })));
            } else {
                list.push(layer(w[3]), primitive(line));
            }
            if kind == "movie" {
                let film = [0, 1].map(|i| n[i].parse().unwrap());
                renderer.movie(Some((film, &vec![255; (film[0] * film[1] * 4) as usize])));
            }
            film |= kind == "movie";
            addresses &= !matches!(kind, "dot" | "strip");
            *seen.entry((kind.to_owned(), w[3].to_owned())).or_default() += 1;
            calls += &format!("{}\n", &line[..line.len().min(200)]);
        }
        let want = wanted(&mut lines, film);
        let mut got: Vec<Triangle> = Vec::new();
        for (draw, corners) in renderer.record_list(size, &list) {
            let corner = |c: &gpu::Corner| [c.position[0], c.position[1], c.uv[0], c.uv[1]];
            let state = state(&draw, film);
            got.extend((corners.chunks(3)).map(|t| {
                let at = [corner(&t[0]), corner(&t[1]), corner(&t[2])];
                (state.clone(), at, t[0].colour)
            }));
        }
        triangles += want.len();
        if let Err(problem) = same(&got, &want, addresses, &mut worst) {
            problems.push(format!("{head}\n{calls}{problem}"));
        }
    }
    println!("calls {seen:?}, {triangles} triangles, largest differences {worst:?}");
    for problem in problems.iter().take(6) {
        println!("{problem}\n");
    }
    assert_eq!(problems.len(), 0);
}
