//! Whole pictures with effects against those of the running original (`scripts/reference/probes/render-effects-2d_live.py`): five steps of a race one after
//! the other, since the boost blur feeds on the picture before. The HUD is off, and so are cars where the scene is not called `.._cars`. The original's pictures come from Mesa's software rasteriser; the test
//! runs only on one.
//!
//! With `FR3_PICTURES=DIR` it takes every scene of that directory instead, and writes what it has drawn as `DIR/NAME_N.port.png`. Two kinds of pixels differ in
//! all scenes: near ground by 1 or 2 of 255 (probably rounding of its corners, not traced), and single ones at the edge of leaves and posts.

mod common;
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::FORMAT;
use fr3_api::ui2d::{DrawList, Layer, Prim};
use fr3_base::mem::Image;
use fr3_base::{Mat, Vec3};
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_sim::World;
use fr3_sim::draw::race_draw;
use fr3_sim::modes::raceline::ribbon::Ribbon;

fn read_png(path: &Path) -> Vec<[u8; 3]> {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut out = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut out).unwrap();
    out.as_chunks::<3>().0.to_vec()
}

fn write_png(path: &Path, size: [u32; 2], pixels: &[[u8; 4]]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels.as_flattened()).unwrap();
}

/// Draws the steps of a scene. Returns for each step that has a picture of the original: parts of the pixels that are equal and that differ by at most 2.
fn compare(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path, name: &str, write: bool) -> Vec<(usize, [f64; 2])> {
    let image = std::fs::read(dir.join(format!("{name}.bin"))).unwrap();
    let mut renderer = OriginalRenderer::new(device, queue, FORMAT, common::files().unwrap());
    let with_cars = name.ends_with("_cars");
    let mut geometry = None;
    let mut out = Vec::new();
    for step in 0.. {
        let Ok(text) = std::fs::read_to_string(dir.join(format!("{name}_{step}.txt"))) else {
            break;
        };
        let (names, text): (Vec<_>, Vec<_>) =
            (text.lines()).partition(|l| l.starts_with("name ") || l.starts_with("pose "));
        let scene = SceneFile::parse(&text.join("\n")).unwrap();
        let target = common::picture_of(device, scene.size);
        let view = target.create_view(&Default::default());
        let load = |step: usize| Some(World::load(&Image::state(&image, &step.to_string()).ok()?).unwrap());
        let mut world = load(step).unwrap();
        if geometry.is_none() {
            let entrants = &world.flow.race.participants;
            let livery = |i| {
                entrants
                    .iter()
                    .find(|p| p.grid_index == i)
                    .map_or(0, |p| p.livery as u8)
            };
            let cars: Vec<_> = (world.cars.iter().zip(0..))
                .map(|(c, i)| (world.db.cars[c.record.unwrap().i()].name.clone(), livery(i)))
                .collect();
            renderer.load_race(&scene.track, scene.players, &cars).unwrap();
        }
        world.geometry = geometry.get_or_insert_with(|| track::geometry(&scene.track, 0)).clone();
        world.ribbon = Arc::new(Ribbon::new(&world.line, &world.geometry));
        scene.apply(renderer.world_mut().unwrap());
        let mut draw = race_draw(&world);
        draw.props.clone_from(&scene.draw.props);
        for (view, seen) in draw.views.iter_mut().zip(&scene.draw.views) {
            (view.camera, view.fov) = (seen.camera, seen.fov);
        }
        // Without the cars, but for the one that carries a marker.
        for line in names {
            let (car, value) = line["name ".len()..].split_once(' ').unwrap();
            let car = draw.cars.iter_mut().find(|c| c.car == car.parse().unwrap()).unwrap();
            if line.starts_with("name ") {
                car.name = Some(value.to_owned());
            } else {
                let n: Vec<f32> = value.split(' ').map(|w| w.parse().unwrap()).collect();
                let row = |i| Vec3::new(n[i], n[i + 1], n[i + 2]);
                car.matrix = Mat {
                    right: row(0),
                    up: row(3),
                    forward: row(6),
                    pos: row(9),
                };
            }
        }
        // The wheels in an image are those of the picture before.
        if let Some(next) = load(step + 1).map(|w| race_draw(&w)) {
            for (car, next) in draw.cars.iter_mut().zip(&next.cars) {
                for (wheel, next) in car.wheels.iter_mut().zip(&next.wheels) {
                    wheel.spin = next.spin;
                }
            }
        }
        if !with_cars {
            draw.cars.retain(|c| c.marker.is_some());
            draw.cars.iter_mut().for_each(|c| c.opacity = [0.0; 2]);
        }
        let mut list = DrawList::default();
        list.push(Layer::Raw, Prim::Scene(0));
        renderer.draw(&view, scene.size, Some(&draw), false, &list);
        let port = common::pixels(device, queue, &target);
        if write {
            write_png(&dir.join(format!("{name}_{step}.port.png")), scene.size, &port);
        }
        let picture = dir.join(format!("{name}_{step}.png"));
        // The first one lacks the picture before, which lens flares and blur need.
        if step == 0 || !picture.exists() {
            continue;
        }
        let mut counts = [0u32; 2];
        for (a, b) in port.iter().zip(read_png(&picture)) {
            let difference = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
            counts[0] += u32::from(difference == 0);
            counts[1] += u32::from(difference <= 2);
        }
        out.push((step, counts.map(|n| f64::from(n) / port.len() as f64)));
    }
    out
}

#[test]
fn pictures_with_effects_equal_those_of_the_original() {
    let Some(_) = common::files() else { return };
    let Some((device, queue, true)) = common::device() else {
        return;
    };
    let given = std::env::var_os("FR3_PICTURES").map(PathBuf::from);
    let write = given.is_some();
    let dir =
        given.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/render-effects-2d_pictures"));
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(".bin")?.to_owned()))
        .collect();
    names.sort();
    let mut failed = names.is_empty();
    for name in names {
        for (step, [equal, close]) in compare(&device, &queue, &dir, &name, write) {
            println!("{name} {step}: {equal:.4} equal, {close:.4} within 2");
            failed |= equal < 0.95 || close < 0.999;
        }
    }
    assert!(!failed);
}
