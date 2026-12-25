//! Pictures of menus and of a race with its HUD against those of the running original (`scripts/reference/probes/render-effects-2d_screens.py`). The
//! primitives are those that the original's code drew. The original's pictures come from Mesa's software rasteriser; the test runs only on one.
//!
//! With `FR3_SCREENS=DIR` it takes every screen of that directory instead, and writes what it has drawn as `DIR/NAME.port.png`.

mod common;
#[path = "render-effects-2d_lines/mod.rs"]
mod lines;
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::FORMAT;
use fr3_api::draw::RaceDraw;
use fr3_api::ui2d::{DrawList, Layer, Prim, Rect};
use fr3_base::mem::Image;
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

/// The race behind the HUD, without the cars in the one that is called `HUD`.
fn race(renderer: &mut OriginalRenderer, dir: &Path, name: &str) -> Option<RaceDraw> {
    let text = std::fs::read_to_string(dir.join(format!("{name}.txt"))).ok()?;
    let scene = SceneFile::parse(&text).unwrap();
    let image = std::fs::read(dir.join(format!("{name}.bin"))).unwrap();
    let mut world = World::load(&Image::state(&image, "0").unwrap()).unwrap();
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
    world.geometry = track::geometry(&scene.track, 0);
    world.ribbon = Arc::new(Ribbon::new(&world.line, &world.geometry));
    scene.apply(renderer.world_mut().unwrap());
    let mut draw = race_draw(&world);
    draw.props.clone_from(&scene.draw.props);
    for (view, seen) in draw.views.iter_mut().zip(&scene.draw.views) {
        (view.camera, view.fov) = (seen.camera, seen.fov);
    }
    if name.starts_with("HUD") {
        draw.cars.clear();
    }
    // The wheels in an image are those of the picture before.
    let next = Image::state(&image, "1")
        .ok()
        .map(|i| race_draw(&World::load(&i).unwrap()));
    for (car, next) in draw.cars.iter_mut().zip(next.iter().flat_map(|d| &d.cars)) {
        for (wheel, next) in car.wheels.iter_mut().zip(&next.wheels) {
            wheel.spin = next.spin;
        }
    }
    Some(draw)
}

/// The picture that the probe puts into the texture of a film.
fn film() -> Vec<u8> {
    let pixel = |x: u32, y: u32| [(x ^ y) / 8 * 16, x * y / 24, x / 5 * 23 + y / 4 * 51, 0].map(|c| c as u8);
    (0..60).flat_map(|y| (0..100).flat_map(move |x| pixel(x, y))).collect()
}

/// Parts of the pixels that are equal and that differ by at most 2, and the largest difference.
fn compare(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path, name: &str, write: bool) -> ([f64; 2], u8) {
    let text = std::fs::read_to_string(dir.join(format!("{name}.list"))).unwrap();
    let mut rows = text.lines();
    let head: Vec<&str> = rows.next().unwrap().split(' ').collect();
    let size = [head[1].parse().unwrap(), head[2].parse().unwrap()];
    let layer = lines::layer(head[3]);
    let mut renderer = OriginalRenderer::new(device, queue, FORMAT, common::files().unwrap());
    let draw = race(&mut renderer, dir, name);
    let mut list = DrawList::default();
    if draw.is_some() {
        list.push(Layer::Raw, Prim::Scene(0));
    }
    for row in rows {
        match row.strip_prefix("clip ") {
            Some(clip) => {
                let n = lines::numbers(&clip.split(' ').collect::<Vec<_>>());
                let [x0, y0, x1, y1] = n[..].try_into().unwrap();
                list.push(layer, Prim::Clip(Some(Rect { x0, y0, x1, y1 })));
            }
            None => {
                if row.starts_with("movie ") {
                    renderer.movie(Some(([100, 60], &film())));
                }
                list.push(layer, lines::primitive(row));
            }
        }
    }
    let target = common::picture_of(device, size);
    let view = target.create_view(&Default::default());
    // Sun and lamps know from the frame before whether they are seen.
    for _ in 0..2 {
        renderer.draw(&view, size, draw.as_ref(), false, &list);
    }
    let port = common::pixels(device, queue, &target);
    if write {
        write_png(&dir.join(format!("{name}.port.png")), size, &port);
    }
    let original = read_png(&dir.join(format!("{name}.png")));
    assert_eq!(port.len(), original.len());
    let mut counts = [0u32; 2];
    let mut worst = 0;
    for (a, b) in port.iter().zip(original) {
        let difference = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
        counts[0] += u32::from(difference == 0);
        counts[1] += u32::from(difference <= 2);
        worst = worst.max(difference);
    }
    (counts.map(|n| f64::from(n) / port.len() as f64), worst)
}

#[test]
fn screens_equal_those_of_the_original() {
    let Some(_) = common::files() else { return };
    let Some((device, queue, true)) = common::device() else {
        return;
    };
    let given = std::env::var_os("FR3_SCREENS").map(PathBuf::from);
    let write = given.is_some();
    let dir =
        given.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/render-effects-2d_screens"));
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(".list")?.to_owned()))
        .collect();
    names.sort();
    let mut failed = names.is_empty();
    for name in names {
        let ([equal, close], worst) = compare(&device, &queue, &dir, &name, write);
        println!("{name}: {equal:.4} equal, {close:.4} within 2, largest difference {worst}");
        failed |= equal < 0.98 || close < 0.9999;
    }
    assert!(!failed);
}
