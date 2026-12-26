//! The draw calls for cars against those that the original gave to Direct3D 9: shadow pictures, shadows on the ground,
//! cars, glass, and the lamps that it handed to its flare list. The data come from
//! `scripts/reference/probes/render-cars_draws.py`: cars in random poses, lights and opacities with random cameras.
//! Those with `_exact-` in their name (`--exact`) are compared bit for bit.
//! The files `render-cars_race-*` are pictures in the course of a race; there the port's own simulation says what is drawn, from the state of the original's.
//! No graphics hardware is needed.

mod common;

use std::path::{Path, PathBuf};

use fr3_api::draw::RaceDraw;
use fr3_api::ui2d::{DrawList, Prim};
use fr3_base::mem::Image;
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::pipeline::gpu::{Cull, Draw, Factor, Geometry, Target, TexId, Write};
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_render::pipeline::world::flares::FlareKind;
use fr3_sim::World;
use fr3_sim::camera::fade_near_cars;
use fr3_sim::draw::race_draw;

/// A draw in comparable form.
#[derive(Clone, Debug)]
struct Call {
    text: String,
    /// The original's numbers have all their digits (`--exact`): they are compared bit for bit.
    exact: bool,
    /// Registers 3 to 6, then those of the shader. NaN where the original's are not known or not used.
    numbers: Vec<f32>,
}

/// Registers that the probe writes for each shader of the original, and what the port calls its entry points.
fn shader(name: &str) -> (&'static str, &'static [usize]) {
    match name {
        "shadow.vso" => ("caster", &[2, 7, 8, 9, 10, 12, 14]),
        "shad_1t.vso" => ("ground", &[2, 14, 24, 25, 26]),
        "luminous.vso" => ("luminous", &[2, 14]),
        "base.vso" | "basic.vso" => ("lit", &[2, 11, 12, 14, 16]),
        "tt_base.vso" => ("lit", &[2, 11, 12, 14, 16, 24, 25]),
        "tt_lum.vso" => ("luminous", &[2, 14, 24, 25]),
        "aspecenv.vso" => ("lit", &[2, 11, 12, 13, 14, 15, 16, 17]),
        "t1.vso" | "t2.vso" | "t3.vso" | "t3nodark.vso" => ("prelit", &[2]),
        "t1_tt.vso" => ("prelit", &[2, 24, 25]),
        other => panic!("{other}"),
    }
}

fn state(draw: &Draw) -> String {
    let s = &draw.state;
    let factor = |f| match f {
        Factor::Zero => 1,
        Factor::One => 2,
        Factor::SrcAlpha => 5,
        Factor::OneMinusSrcAlpha => 6,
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

/// A draw of the port in comparable form.
fn call(renderer: &OriginalRenderer, pass: u8, d: &Draw, scene: &SceneFile, pictures: &[TexId]) -> Call {
    // Pictures of cars by directory and number, others by name.
    let name = |id: TexId| match renderer.gpu().texture_label(id).split_once(' ') {
        Some((place, name)) => match place.strip_prefix("3DDATA/CARS/").or(place.strip_prefix("3DDATA/UI/")) {
            Some(number) => number.to_owned(),
            None => name.to_owned(),
        },
        None => renderer.gpu().texture_label(id).to_owned(),
    };
    let (Geometry::Mesh { count, .. } | Geometry::Vertices { count, .. } | Geometry::Indexed { count, .. }) =
        d.geometry;
    let c = &d.constants.0;
    let depth_only = matches!(d.state.blend, Some((Factor::Zero, Factor::One)));
    let texture = match d.textures[0].0 {
        TexId::WHITE => "-".to_owned(),
        TexId::BLACK if d.shader.fs.contains("reflection") => "-".to_owned(),
        id => name(id),
    };
    let environment = match d.textures[2].0 {
        _ if !d.shader.fs.contains("reflection") => String::new(),
        TexId::BLACK => " BLACK".to_owned(),
        id => match pictures.iter().position(|p| *p == id) {
            Some(player) => format!(" PLAYER{player}"),
            None if name(id) == "ENVIRO_3" => " ?".to_owned(),
            None => panic!("{} is reflected", name(id)),
        },
    };
    let s = d.textures[0].1;
    let sampler = format!(
        "{}{}{}{}:{}",
        if s.clamp_u { 'c' } else { 'w' },
        if s.clamp_v { 'c' } else { 'w' },
        if s.linear { 2 } else { 1 },
        if s.mips { 2 } else { 0 },
        // It has no meaning without mip maps.
        if s.mips { c[18][2] } else { 0.0 },
    );
    let family = d.shader.vs.trim_end_matches("_vs").trim_end_matches("_alpha");
    // Scale and shift of clip space, x and y. The probe has reckoned the area of a menu page into its matrices, which the port has beside them, with the half pixel of
    // Direct3D 9.
    let [w, h] = scene.size.map(|x| x as f32);
    let (scale, shift) = match (pass, c[22]) {
        (1, [sx, sy, tx, ty]) => ([sx, sy], [tx - 1.0 / w, ty + 1.0 / h]),
        _ => ([1.0; 2], [0.0; 2]),
    };
    let mut numbers: Vec<f32> = (0..8)
        .map(|n| c[3 + n / 4][n % 4] * scale[n / 4] + c[6][n % 4] * shift[n / 4])
        .collect();
    numbers.extend(c[5].iter().chain(&c[6]));
    numbers.extend(c.iter().flatten());
    Call {
        exact: false,
        text: if depth_only {
            format!("{pass} * {} {}", count / 3, state(d))
        } else {
            let sampler = if texture == "-" { "-" } else { &sampler };
            format!(
                "{pass} {family} {texture} {} {} {sampler}{environment}",
                count / 3,
                state(d)
            )
        },
        numbers: if depth_only { numbers[..16].to_vec() } else { numbers },
    }
}

/// The race as the simulation of the port hands it over, from the state that the probe `render-cars_race.py` has written beside the draws of
/// `NAME-TICK.txt`; `None` for other files. The movable objects and the animations of the track stay those of the scene file.
fn simulated(path: &Path, scene: &SceneFile) -> Option<RaceDraw> {
    let (name, tick) = path.to_str()?.strip_suffix(".txt")?.rsplit_once('-')?;
    let image = std::fs::read(format!("{name}.bin")).ok()?;
    let mut world = World::load(&Image::state(&image, tick).unwrap()).unwrap();
    // The opacity in the views is not a part of the image, but what it comes from is.
    fade_near_cars(&mut world);
    let mut draw = race_draw(&world);
    draw.props.clone_from(&scene.draw.props);
    Some(draw)
}

/// The draws of the port for cars, or for the models of a menu page.
fn port(renderer: &mut OriginalRenderer, scene: &SceneFile, draw: &RaceDraw) -> Vec<Call> {
    if !scene.models.is_empty() {
        let mut list = DrawList::default();
        for (layer, model) in &scene.models {
            list.push(*layer, Prim::Model(Box::new(model.clone())));
        }
        let recorded = renderer.record_list(scene.size, &list);
        return recorded.iter().map(|(d, _)| call(renderer, 1, d, scene, &[])).collect();
    }
    let recorded = renderer.record(scene.size, draw);
    let mut pictures: Vec<TexId> = Vec::new();
    for (pass, target, _) in &recorded {
        let id = renderer.gpu().target_texture(*target);
        if *pass == 2 && *target != Target::MAIN && !pictures.contains(&id) {
            pictures.push(id);
        }
    }
    recorded
        .iter()
        .filter(|(pass, target, d)| {
            matches!(pass, 3 | 4 | 8 | 9)
                && !d.shader.vs.starts_with("screen")
                && d.shader.vs != "blur_vs"
                && (*pass != 4 || d.shader.vs == "ground_vs")
                && (*pass == 3 || *target == Target::MAIN)
        })
        .map(|(pass, _, d)| call(renderer, *pass, d, scene, &pictures))
        .collect()
}

/// A draw of the original.
fn original(line: &str, exact: bool) -> Option<Call> {
    let mut parts = line.split(" | ");
    let words: Vec<&str> = parts.next()?.split(' ').collect();
    let (samplers, registers) = (parts.next()?, parts.next()?);
    let [_, pass, target, vs, texture, _, _, count, state, matrix @ ..] = words.as_slice() else {
        return None;
    };
    if *pass != "3" && *target != "main" {
        return None;
    }
    let depth_only = state.contains("-1/2-");
    let (family, used) = shader(vs);
    let texture = texture.split_once(':').map_or(*texture, |(_, name)| name);
    let samplers: Vec<&str> = samplers.split(' ').collect();
    let environment = samplers.iter().find_map(|s| s.strip_prefix("env:"));
    let numbers = |text: &[&str]| -> Vec<f32> { text.iter().map(|x| x.parse().unwrap()).collect() };
    let mut all = numbers(matrix);
    if !depth_only {
        let mut c = vec![f32::NAN; 128];
        let values = numbers(&registers.split(' ').collect::<Vec<_>>());
        for (register, four) in used.iter().zip(values.as_chunks::<4>().0) {
            c[register * 4..register * 4 + 4].copy_from_slice(four);
        }
        // Not set: third number of the fog, fourth of moving texture coordinates.
        c[10] = f32::NAN;
        if vs.starts_with("tt_") || vs.ends_with("_tt.vso") {
            c[99] = f32::NAN;
            c[103] = f32::NAN;
        }
        if !state.contains("-f-") {
            c[8..12].fill(f32::NAN);
        }
        if family == "caster" {
            c[51] = f32::NAN;
        }
        all.extend(c);
    }
    Some(Call {
        text: if depth_only {
            format!("{pass} * {count} {state}")
        } else {
            let sampler = match samplers[0].split_once(':') {
                Some((kind, _)) if kind.ends_with('0') => format!("{kind}:0"),
                _ => samplers[0].to_owned(),
            };
            let environment = environment.map_or(String::new(), |e| format!(" {e}"));
            format!("{pass} {family} {texture} {count} {state} {sampler}{environment}")
        },
        numbers: all,
        exact,
    })
}

/// What two draws disagree about.
fn difference(a: &Call, b: &Call) -> Option<String> {
    if a.text != b.text {
        return Some(format!("{} | {}", a.text, b.text));
    }
    // The probe has six digits; positions reach 4000 m.
    let far = a.numbers[15].abs();
    for (i, (x, y)) in a.numbers.iter().zip(&b.numbers).enumerate() {
        let size = if i < 16 && i % 4 == 3 {
            // World positions have a last bit of 6e-5, which a long lens magnifies.
            let row = a.numbers[i - 3..i].iter().map(|v| v * v).sum::<f32>().sqrt();
            far.max(x.abs()).max(6.0 * row)
        } else {
            x.abs()
        };
        // The eye in the axes of a car comes from world positions, whose last bit is 6e-5.
        let size = if (16 + 52..16 + 56).contains(&i) {
            size.max(4.0)
        } else {
            size
        };
        // The projection of a shadow has six digits of terms that cancel.
        let size = if a.text.starts_with("4 ") && i >= 16 + 96 {
            size.max(1200.0)
        } else {
            size
        };
        // 0 and -0 are the same
        let wrong = if a.exact {
            x != y
        } else {
            (x - y).abs() > 3e-5 * size.max(1.0) + 1e-5
        };
        if !x.is_nan() && wrong {
            let place = if i < 16 {
                format!("m{}.{}", i / 4, i % 4)
            } else {
                format!("c{}.{}", (i - 16) / 4, i % 4)
            };
            return Some(format!("{}: {place} {x} {y}", a.text));
        }
    }
    None
}

fn compare(renderer: &mut OriginalRenderer, path: &Path) -> (usize, Vec<String>) {
    let text = std::fs::read_to_string(path).unwrap();
    let is = |kind: &str| {
        text.lines()
            .filter(|l| l.starts_with(kind))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let scene: Vec<&str> = text
        .lines()
        .filter(|l| !["draw ", "flare ", "viewport "].iter().any(|k| l.starts_with(k)))
        .collect();
    let scene = SceneFile::parse(&scene.join("\n")).unwrap();
    if scene.models.is_empty() {
        renderer.load_race(&scene.track, scene.players, &scene.cars).unwrap();
        scene.apply(renderer.world_mut().unwrap());
    }
    let draw = simulated(path, &scene).unwrap_or_else(|| scene.draw.clone());
    let mut mine = port(renderer, &scene, &draw);
    if let Some(area) = is("viewport ").lines().next() {
        // The port has the place of an area in its matrix.
        let area: Vec<f32> = area.split(' ').skip(1).map(|x| x.parse().unwrap()).collect();
        for call in &mut mine {
            for (row, sign) in [(0, 1.0), (1, -1.0)] {
                let whole = scene.size[row] as f32;
                let (from, size) = (area[row], area[row + 2]);
                for i in 0..4 {
                    let shift = sign * ((2.0 * from + size) / whole - 1.0);
                    let last = call.numbers[12 + i];
                    call.numbers[row * 4 + i] = (call.numbers[row * 4 + i] - last * shift) * whole / size;
                }
            }
        }
    }
    let exact = path.to_str().unwrap().contains("_exact-");
    let theirs: Vec<Call> = is("draw ").lines().filter_map(|l| original(l, exact)).collect();
    let mut out = Vec::new();
    for pass in ["1", "3", "4", "8", "9"] {
        let of = |all: &[Call]| -> Vec<Call> {
            let same = |c: &&Call| c.text.split(' ').next() == Some(pass);
            all.iter().filter(same).cloned().collect()
        };
        let (a, b) = (of(&theirs), of(&mine));
        if a.len() != b.len() {
            out.push(format!("pass {pass}: {} draws, original {}", b.len(), a.len()));
        }
        let differs = a.iter().zip(&b).enumerate();
        out.extend(differs.filter_map(|(i, (a, b))| Some(format!("{i}: {}", difference(a, b)?))));
    }
    if !scene.models.is_empty() {
        return (theirs.len(), out);
    }
    // Lamps.
    let lamps = renderer.flares().iter().filter(|f| f.kind != FlareKind::Sun);
    let mine: Vec<String> = lamps
        .map(|f| {
            let ([x, y, z], [dx, dy, dz]) = (f.position, f.direction);
            let (kind, colour, size) = (f.kind as usize, f.colour, f.size);
            format!("{kind} {x} {y} {z} {dx} {dy} {dz} {colour:08x} {size}")
        })
        .collect();
    let theirs: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("flare ")).collect();
    if mine.len() != theirs.len() {
        out.push(format!("{} flares, original {}", mine.len(), theirs.len()));
    }
    for (a, b) in theirs.iter().zip(&mine) {
        let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
        let close = a.iter().zip(&b).enumerate().all(|(i, (x, y))| match i {
            0 | 7 => x == y,
            _ if exact => x.parse::<f32>().unwrap() == y.parse::<f32>().unwrap(),
            1..=3 => (x.parse::<f32>().unwrap() - y.parse::<f32>().unwrap()).abs() < 4e-4,
            _ => (x.parse::<f32>().unwrap() - y.parse::<f32>().unwrap()).abs() < 1e-6,
        });
        if !close {
            out.push(format!("flare {a:?} {b:?}"));
        }
    }
    (theirs.len() + of_draws(&text), out)
}

fn of_draws(text: &str) -> usize {
    text.lines().filter(|l| l.starts_with("draw ")).count()
}

/// All files of `tests/data`, or those of the directory in `RENDER_CARS_DRAWS` for longer comparisons.
#[test]
fn cars_give_the_same_draws_as_the_original() {
    let Some(mut renderer) = common::renderer() else { return };
    let data = std::env::var_os("RENDER_CARS_DRAWS")
        .map_or(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data"), PathBuf::from);
    let mut paths: Vec<_> = std::fs::read_dir(data).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    let mut failed = false;
    for path in paths {
        let name = path.file_name().unwrap().to_str().unwrap();
        if !name.starts_with("render-cars_") || !name.ends_with(".txt") {
            continue;
        }
        if name.starts_with("render-cars_menu") {
            // The program has not had a race before: the pictures have no LOD bias yet.
            renderer = common::renderer().unwrap();
        }
        let (count, differences) = compare(&mut renderer, &path);
        // Uploads wait for the next submission, and nothing here is ever drawn.
        renderer.gpu().queue.submit([]);
        renderer.gpu().device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        println!("{name}: {count} draws and lamps, {} differences", differences.len());
        failed |= !differences.is_empty();
        for line in differences.iter().take(12) {
            println!("  {line}");
        }
    }
    assert!(!failed);
}
