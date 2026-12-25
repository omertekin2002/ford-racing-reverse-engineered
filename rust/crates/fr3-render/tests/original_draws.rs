//! The draw calls of the track passes against those that the original gave to Direct3D 9 for the same frame. The data
//! files come from `scripts/reference/probes/render-world_draws.py`: a scene file followed by one line for each draw.
//! No graphics hardware is needed: the device of these tests accepts everything and draws nothing.

use std::path::Path;
use std::sync::Arc;

use fr3_render::pipeline::gpu::{Cull, Draw, Factor, Geometry, Target, TexId, Write};
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_render::pipeline::{Files, OriginalRenderer};
use fr3_vfs::{DirVfs, Vfs};

fn renderer() -> Option<OriginalRenderer> {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "these tests need game/ in CI");
        return None;
    }
    let vfs = DirVfs::open(game).unwrap();
    let files: Files = Arc::new(move |path: &str| vfs.read_unpacked(path).ok());
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::NOOP,
        backend_options: wgpu::BackendOptions {
            noop: wgpu::NoopBackendOptions {
                enable: true,
                ..Default::default()
            },
            ..Default::default()
        },
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    Some(OriginalRenderer::new(
        &device,
        &queue,
        wgpu::TextureFormat::Rgba8Unorm,
        files,
    ))
}

/// A draw in comparable form.
#[derive(Clone, Debug, PartialEq)]
struct Call {
    text: String,
    /// Registers 3 to 6: columns of the matrix to clip space.
    matrix: Vec<f32>,
}

/// Names of the textures in use. The port has fixed places for the second picture and the shadows, the original fills up.
fn names<'a>(all: impl Iterator<Item = &'a str>) -> String {
    let used: Vec<&str> = all.filter(|n| *n != "-").collect();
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

/// Compares one file; returns the differences.
fn compare(renderer: &mut OriginalRenderer, name: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/render-world_{name}.txt"));
    let text = std::fs::read_to_string(path).unwrap();
    let (draws, scene): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| l.starts_with("draw "));
    let scene = SceneFile::parse(&scene.join("\n")).unwrap();
    renderer.load_race(&scene.track, scene.players, &[]).unwrap();
    scene.apply(renderer.world_mut().unwrap());
    let recorded = renderer.record(scene.size, &scene.draw);
    let set = renderer.world_mut().unwrap().scene().set.clone();
    let texture = |id: TexId| {
        set.textures
            .iter()
            .find(|t| t.id == Some(id))
            .map_or("-", |t| t.name.as_str())
    };
    let [w, h] = scene.size.map(|x| x as f32);
    let mine: Vec<Call> = recorded
        .iter()
        .filter(|(pass, _, d)| matches!(pass, 2 | 4 | 5 | 9) && d.shader.vs != "screen_vs")
        .map(|(pass, target, d)| {
            let count = match d.geometry {
                Geometry::Mesh { count, .. } | Geometry::Vertices { count, .. } | Geometry::Indexed { count, .. } => {
                    count / 3
                }
            };
            let main = *target == Target::MAIN;
            let names = names(d.textures.iter().map(|t| texture(t.0)));
            // The original keeps the pixel centres at whole numbers; take the half pixel out again.
            let c = &d.constants.0;
            let [w, h] = if main { [w, h] } else { [256.0, 256.0] };
            let matrix = (0..4)
                .map(|i| c[3][i] - c[6][i] / w)
                .chain((0..4).map(|i| c[4][i] + c[6][i] / h))
                .chain(c[5])
                .chain(c[6])
                .collect();
            Call {
                text: format!(
                    "{pass} {} {} {count} {}",
                    if main { "main" } else { "reflection" },
                    names,
                    state(d)
                ),
                matrix,
            }
        })
        .collect();
    let original: Vec<Call> = draws
        .iter()
        .map(|line| line.split(' ').collect::<Vec<_>>())
        // Cars, their untextured glass and their shadows belong to other tests.
        .filter(|w| w[3] != "shad_1t.vso" && !w[4].contains(':') && !(w[1] == "9" && w[4] == "-"))
        .map(|w| {
            Call {
                text: format!(
                    "{} {} {} {} {}",
                    w[1],
                    w[2],
                    names(w[4..7].iter().copied()),
                    w[7],
                    // Without the Z test Direct3D does not write Z either.
                    w[8].replace(".W", "..")
                ),
                matrix: w[9..].iter().map(|x| x.parse().unwrap()).collect(),
            }
        })
        .collect();
    differences(&original, &mine)
}

fn same(a: &Call, b: &Call) -> bool {
    // Constants of the probe have six digits; positions reach 4000 m.
    a.text == b.text
        && a.matrix
            .iter()
            .zip(&b.matrix)
            .all(|(x, y)| (x - y).abs() <= 2e-5 * x.abs().max(1.0) + 1e-5)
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
    out.extend(
        lost.iter()
            .map(|c| format!("missing: {} {:?}", c.text, &c.matrix[12..])),
    );
    out.extend(
        extra
            .iter()
            .map(|c| format!("too much: {} {:?}", c.text, &c.matrix[12..])),
    );
    if out.is_empty() {
        let first = original.iter().zip(mine).position(|(a, b)| !same(a, b));
        if let Some(i) = first {
            out.push(format!("order from draw {i}: {} | {}", original[i].text, mine[i].text));
        }
    }
    out
}

#[test]
fn track_passes_give_the_same_draws_as_the_original() {
    let Some(mut renderer) = renderer() else { return };
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut failed = false;
    for entry in std::fs::read_dir(data).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let Some(name) = name.strip_prefix("render-world_").and_then(|n| n.strip_suffix(".txt")) else {
            continue;
        };
        let differences = compare(&mut renderer, name);
        failed |= !differences.is_empty();
        println!("{name}: {} differences", differences.len());
        for line in differences.iter().take(400) {
            println!("  {line}");
        }
    }
    assert!(!failed);
}
