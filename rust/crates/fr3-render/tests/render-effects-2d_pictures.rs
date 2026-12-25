//! Whole pictures with effects against those of the running original (`scripts/reference/probes/render-effects-2d_live.py`): five steps of a race one after
//! the other, since the boost blur feeds on the picture before. Cars and HUD are off. The original's pictures come from Mesa's software rasteriser; the test
//! runs only on one.
//!
//! With `FR3_PICTURES=DIR` it takes every scene of that directory instead (`chimney` is the one with the fewest equal pixels, 0.87), and writes what it has drawn as `DIR/NAME_N.port.png`.

mod common;
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{FORMAT, SIZE};
use fr3_api::ui2d::{DrawList, Layer, Prim};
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

fn write_png(path: &Path, pixels: &[[u8; 4]]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, SIZE[0], SIZE[1]);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels.as_flattened()).unwrap();
}

/// Draws the steps of a scene. Returns for each step that has a picture of the original: parts of the pixels that are equal and that differ by at most 2.
fn compare(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path, name: &str, write: bool) -> Vec<(usize, [f64; 2])> {
    let image = std::fs::read(dir.join(format!("{name}.bin"))).unwrap();
    let mut renderer = OriginalRenderer::new(device, queue, FORMAT, common::files().unwrap());
    let target = common::picture(device);
    let view = target.create_view(&Default::default());
    let mut geometry = None;
    let mut out = Vec::new();
    for step in 0.. {
        let Ok(text) = std::fs::read_to_string(dir.join(format!("{name}_{step}.txt"))) else {
            break;
        };
        let scene = SceneFile::parse(&text).unwrap();
        assert_eq!(scene.size, SIZE);
        let mut world = World::load(&Image::state(&image, &step.to_string()).unwrap()).unwrap();
        if geometry.is_none() {
            let cars: Vec<_> = (world.cars.iter())
                .map(|c| (world.db.cars[c.record.unwrap().i()].name.clone(), 0))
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
        draw.cars.retain(|c| c.marker.is_some());
        for car in &mut draw.cars {
            car.opacity = [0.0; 2];
        }
        let mut list = DrawList::default();
        list.push(Layer::Raw, Prim::Scene(0));
        renderer.draw(&view, scene.size, Some(&draw), false, &list);
        let port = common::pixels(device, queue, &target);
        if write {
            write_png(&dir.join(format!("{name}_{step}.port.png")), &port);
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
