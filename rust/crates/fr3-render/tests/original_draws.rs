//! The draw calls of the track passes against those that the original gave to Direct3D 9 for the same frame. The data
//! files come from `scripts/reference/probes/render-world_draws.py`: a scene file followed by one line for each draw.
//! No graphics hardware is needed: the device of these tests accepts everything and draws nothing.

mod common;

use std::path::Path;

use fr3_api::draw::{PropDraw, PropModel};
use fr3_base::Vec3;
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::pipeline::gpu::{Cull, Draw, Factor, Geometry, Target, TexId, Write};
use fr3_render::pipeline::scene_file::SceneFile;

/// A draw in comparable form.
#[derive(Clone, Debug, PartialEq)]
struct Call {
    text: String,
    /// Registers 3 to 6: columns of the matrix to clip space.
    matrix: Vec<f32>,
    /// Shader, samplers and the other registers of the surface; only the files of `render-world_random.py` have them.
    more: Option<(String, Vec<f32>)>,
    /// The original's numbers have all their digits (`--exact`).
    exact: bool,
}

/// The samplers of the textures in use, as the probe writes them: addresses, mag and mip filter, LOD bias.
fn samplers(draw: &Draw, used: impl Fn(TexId) -> bool) -> String {
    let mut out = Vec::new();
    for (stage, (id, s)) in draw.textures.iter().enumerate().filter(|(_, (id, _))| used(*id)) {
        let _ = id;
        out.push(format!(
            "{}{}{}{}:{}",
            if s.clamp_u { 'c' } else { 'w' },
            if s.clamp_v { 'c' } else { 'w' },
            if s.linear { 2 } else { 1 },
            if s.mips { 2 } else { 0 },
            if stage == 0 { draw.constants.0[18][2] } else { 0.0 }
        ));
    }
    out.join(" ")
}

/// Shaders that compute the same in the original, by the entry point of the port, and the registers they read.
fn shader(name: &str) -> (&'static str, &'static [usize]) {
    match name {
        "t1.vso" | "t2.vso" | "t3.vso" | "t3nodark.vso" => ("prelit", &[2]),
        "t1_tt.vso" => ("prelit", &[2, 24, 25]),
        "refl.vso" | "spec1.vso" => ("plain", &[2, 16]),
        "luminous.vso" => ("luminous", &[2, 14]),
        "tt_lum.vso" => ("luminous", &[2, 14, 24, 25]),
        "tt_base.vso" => ("lit", &[2, 11, 12, 14, 16, 24, 25]),
        "basic.vso" | "base.vso" => ("lit", &[2, 11, 12, 14, 16]),
        "aspecenv.vso" => ("lit", &[2, 11, 12, 13, 14, 15, 16, 17]),
        _ => ("?", &[]),
    }
}

/// Names of the textures in use. The port has fixed places for the second picture and the shadows, the original fills up.
fn names<'a>(all: impl Iterator<Item = &'a str>) -> String {
    // The probe reads 40 letters of a name.
    let used: Vec<&str> = all.filter(|n| *n != "-").map(|n| &n[..n.len().min(40)]).collect();
    if used.is_empty() {
        "-".to_owned()
    } else {
        used.join("+")
    }
}

/// `Z test, Z write, cull - blend - alpha reference - fog - write mask`, as the probe writes it.
fn state(draw: &Draw) -> String {
    let s = &draw.state;
    let factor = |f| match f {
        Factor::Zero => 1,
        Factor::One => 2,
        Factor::SrcAlpha => 5,
        Factor::OneMinusSrcAlpha => 6,
        Factor::DstAlpha => 7,
        _ => 0,
    };
    let test = draw.constants.0[18];
    format!(
        "{}{}-{}-{}-{}-{}-{:x}",
        if s.z { "Z" } else { "." },
        if s.z && s.z_write { "W" } else { "." },
        match s.cull {
            Cull::None => 1,
            Cull::Clockwise => 2,
            Cull::CounterClockwise => 3,
        },
        s.blend
            .map_or("o".to_owned(), |(a, b)| format!("{}/{}", factor(a), factor(b))),
        if test[0] < 0.0 {
            "n".to_owned()
        } else {
            format!("{:x}", (test[0] * 255.0).round() as u32)
        },
        if test[1] == 0.0 { "n" } else { "f" },
        if s.write == Write::ALL { 0xf } else { s.write.bits() },
    )
}

/// A draw that leaves only depth behind (blending ZERO, ONE): neither texture nor colour matter.
fn depth_only(state: &str) -> bool {
    state.contains("-1/2-")
}

/// Compares one file; returns the differences.
fn compare(renderer: &mut OriginalRenderer, path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let (draws, scene): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| l.starts_with("draw "));
    let (homes, scene): (Vec<&str>, Vec<&str>) = scene.into_iter().partition(|l| l.starts_with("home "));
    let scene = SceneFile::parse(&scene.join("\n")).unwrap();
    renderer.load_race(&scene.track, scene.players, &[]).unwrap();
    scene.apply(renderer.world_mut().unwrap());
    if !homes.is_empty() {
        // A race begins with the objects of the mode in their places; only then cars throw them about.
        let mut start = scene.draw.clone();
        let own = |p: &&mut PropDraw| !matches!(p.model, PropModel::Track(_) | PropModel::TrackPart(..));
        for (prop, home) in start.props.iter_mut().filter(own).zip(homes) {
            let n: Vec<f32> = home.split(' ').skip(1).map(|x| x.parse().unwrap()).collect();
            prop.matrix.pos = Vec3::new(n[0], n[1], n[2]);
        }
        renderer.record(scene.size, &start);
    }
    let recorded = renderer.record(scene.size, &scene.draw);
    let set = renderer.world_mut().unwrap().scene().set.clone();
    let misc = renderer.misc().unwrap().clone();
    let texture = |id: TexId| {
        let all = set.textures.iter().chain(&misc.textures);
        all.filter(|t| t.id == Some(id))
            .map(|t| t.name.as_str())
            .next()
            .unwrap_or("-")
    };
    // The pictures that surfaces can reflect, by the order of the players.
    let mut pictures: Vec<TexId> = Vec::new();
    for (_, target, _) in recorded.iter().filter(|(_, target, _)| *target != Target::MAIN) {
        let id = renderer.gpu().target_texture(*target);
        if !pictures.contains(&id) && renderer.gpu().texture_size(id) == [256, 256] {
            pictures.push(id);
        }
    }
    let environment = |d: &Draw| match (d.shader.fs.contains("reflection"), d.textures[2].0) {
        (false, _) => String::new(),
        (true, TexId::BLACK) => " env:BLACK".to_owned(),
        (true, id) => format!(" env:PLAYER{}", pictures.iter().position(|p| *p == id).unwrap()),
    };
    let mine: Vec<Call> = recorded
        .iter()
        .filter(|(pass, _, d)| matches!(pass, 2 | 4 | 5 | 6 | 9) && d.shader.vs != "screen_vs")
        .map(|(pass, target, d)| {
            let count = match d.geometry {
                Geometry::Mesh { count, .. } | Geometry::Vertices { count, .. } | Geometry::Indexed { count, .. } => {
                    count / 3
                }
            };
            let main = *target == Target::MAIN;
            let state = state(d);
            let depth_only = depth_only(&state);
            let names = if depth_only {
                "*".to_owned()
            } else {
                names(d.textures.iter().map(|t| texture(t.0)))
            };
            let c = &d.constants.0;
            let matrix = c[3..7].as_flattened().to_vec();
            Call {
                text: format!(
                    "{pass} {} {} {count} {}",
                    if main { "main" } else { "reflection" },
                    names,
                    state
                ),
                matrix,
                more: (!depth_only).then(|| {
                    (
                        format!(
                            "{} {}{}",
                            d.shader.vs.trim_end_matches("_alpha_vs").trim_end_matches("_vs"),
                            samplers(d, |id| texture(id) != "-"),
                            environment(d)
                        )
                        // a surface without a picture
                        .replace("  ", " "),
                        c.iter().flatten().copied().collect(),
                    )
                }),
                exact: false,
            }
        })
        .collect();
    let exact = path.to_str().unwrap().contains("_exact-");
    let original: Vec<Call> = draws
        .iter()
        .map(|line| {
            let mut parts = line.split(" | ");
            let words: Vec<&str> = parts.next().unwrap().split(' ').collect();
            (words, parts.next(), parts.next())
        })
        // Cars, their untextured glass and their shadows belong to other tests.
        .filter(|(w, ..)| w[3] != "shad_1t.vso" && (w[1] == "6" || !w[4].contains(':')))
        .map(|(w, stages, registers)| {
            let (family, used) = shader(w[3]);
            let depth_only = depth_only(w[8]);
            let more = stages
                .zip(registers)
                .filter(|_| !depth_only)
                .map(|(stages, registers)| {
                    let on: Vec<&str> = stages.split(' ').filter(|s| *s != "-").collect();
                    let mut all = vec![f32::NAN; 128];
                    let values: Vec<f32> = registers.split(' ').map(|x| x.parse().unwrap()).collect();
                    for (register, four) in used.iter().zip(values.as_chunks::<4>().0) {
                        all[register * 4..register * 4 + 4].copy_from_slice(four);
                    }
                    // The third number of the fog is not set, and texture coordinates have no fourth.
                    (format!("{family} {}", on.join(" ")), all)
                });
            Call {
                text: format!(
                    "{} {} {} {} {}",
                    w[1],
                    w[2],
                    if depth_only {
                        "*".to_owned()
                    } else {
                        names(w[4..7].iter().map(|n| n.split(':').next_back().unwrap()))
                    },
                    w[7],
                    // Without the Z test Direct3D does not write Z either.
                    w[8].replace(".W", "..")
                ),
                matrix: w[9..].iter().map(|x| x.parse().unwrap()).collect(),
                more,
                exact,
            }
        })
        .collect();
    // Glass of cars has no texture. Some tracks have such surfaces too: those have a partner here.
    let glass = |c: &Call| c.text.starts_with("9 main - ") && c.matrix.len() == 16;
    let original: Vec<Call> = original
        .into_iter()
        .filter(|c| !glass(c) || mine.iter().any(|m| near(c, m)))
        .collect();
    differences(&original, &mine)
}

fn same(a: &Call, b: &Call) -> bool {
    if a.exact || b.exact {
        return a.text == b.text && a.matrix == b.matrix && more_differences(a, b).is_empty();
    }
    // Constants of the probe have six digits; positions reach 4000 m, and what remains of them has their rounding.
    let far = a.matrix[15].abs();
    a.text == b.text
        && a.matrix.iter().zip(&b.matrix).enumerate().all(|(i, (x, y))| {
            let size = if i % 4 == 3 { far.max(x.abs()) } else { x.abs() };
            (x - y).abs() <= 2e-5 * size.max(1.0) + 1e-5
        })
        && more_differences(a, b).is_empty()
}

/// The same surface at the same place, whatever its other registers say.
fn near(a: &Call, b: &Call) -> bool {
    let close = |(x, y): (&f32, &f32)| (x - y).abs() < 1e-3 * x.abs().max(1.0);
    a.text == b.text && a.matrix.iter().zip(&b.matrix).all(close)
}

/// What the additional parts of two draws disagree about.
fn more_differences(a: &Call, b: &Call) -> String {
    let (Some((text, registers)), Some((other_text, other))) = (&a.more, &b.more) else {
        return String::new();
    };
    let mut out = String::new();
    // A state from before the snapshot is not known; a picture that reflects itself is not defined by Direct3D.
    let known = |t: &str| !t.contains("env:?") && !a.text.contains(" reflection ");
    if text != other_text && known(text) && known(other_text) {
        out = format!("{text} | {other_text}");
    }
    for (i, (x, y)) in registers.iter().zip(other).enumerate() {
        // Which of the two is the original has the gaps.
        let fog_off = a.text.rsplit('-').nth(1) == Some("n");
        let unused = i == 10 || matches!(i, 99 | 103) || (fog_off && (8..12).contains(&i));
        let free = x.is_nan() || y.is_nan() || unused;
        let limit = if a.exact || b.exact {
            0.0
        } else {
            2e-5 * x.abs().max(1.0) + 1e-5
        };
        if !free && (x - y).abs() > limit {
            out += &format!(" c{}.{} {x} {y}", i / 4, i % 4);
        }
    }
    out
}

fn differences(original: &[Call], mine: &[Call]) -> Vec<String> {
    let mut out = Vec::new();
    if original.len() != mine.len() {
        out.push(format!("{} draws, original {}", mine.len(), original.len()));
    }
    let missing = |a: &[Call], b: &[Call]| -> Vec<Call> {
        let mut rest = b.to_vec();
        a.iter()
            .filter(|x| match rest.iter().position(|y| same(x, y)) {
                Some(at) => {
                    rest.remove(at);
                    false
                }
                None => true,
            })
            .cloned()
            .collect()
    };
    let lost = missing(original, mine);
    let extra = missing(mine, original);
    out.extend(lost.iter().map(|c| {
        // Is there one that differs only in the additional parts?
        let near = mine.iter().find(|m| near(m, c));
        let detail = near.map(|m| more_differences(c, m)).unwrap_or_default();
        format!(
            "missing: {} {:?} {detail} {}",
            c.text,
            c.matrix,
            c.more.as_ref().map_or("", |m| &m.0)
        )
    }));
    out.extend(extra.iter().map(|c| {
        format!(
            "too much: {} {:?} {}",
            c.text,
            c.matrix,
            c.more.as_ref().map_or("", |m| &m.0)
        )
    }));
    if out.is_empty() {
        let first = original.iter().zip(mine).position(|(a, b)| !same(a, b));
        if let Some(i) = first {
            out.push(format!("order from draw {i}: {} | {}", original[i].text, mine[i].text));
        }
    }
    out
}

/// Files with `_exact-` in their name (`render-world_random.py --exact`) are compared bit for bit. In those with `props` the movable objects lie about as if cars had
/// hit them (`--props`): they keep the cell and the light of their first place (0x4641b0, 0x464a00, 0x515fa0).
///
/// All files of `tests/data`, or those of the directory in `RENDER_WORLD_DRAWS` for longer comparisons.
#[test]
fn track_passes_give_the_same_draws_as_the_original() {
    let Some(mut renderer) = common::renderer() else { return };
    let data = std::env::var_os("RENDER_WORLD_DRAWS").map_or(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data"),
        std::path::PathBuf::from,
    );
    let mut failed = false;
    let mut paths: Vec<_> = std::fs::read_dir(data).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().unwrap().to_str().unwrap();
        if !name.starts_with("render-world_") || !name.ends_with(".txt") {
            continue;
        }
        let differences = compare(&mut renderer, &path);
        failed |= !differences.is_empty();
        println!("{name}: {} differences", differences.len());
        for line in differences
            .iter()
            .take(std::env::var("LINES_OF_FILE").map_or(25, |n| n.parse().unwrap()))
        {
            println!("  {line}");
        }
    }
    assert!(!failed);
}
