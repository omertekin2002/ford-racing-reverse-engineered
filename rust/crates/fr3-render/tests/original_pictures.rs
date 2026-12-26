//! Whole pictures against screenshots of the original, which stood still at the same camera
//! (`scripts/reference/probes/render-world_pictures.py`). Cars, HUD and particles are off. The screenshots come from
//! Mesa's software rasteriser; the test runs only on one, since graphics cards filter textures differently.
//!
//! With `FR3_PICTURES=DIR` it writes what it has drawn as `DIR/NAME.port.png`.

mod common;

use std::path::{Path, PathBuf};

use common::{FORMAT, SIZE};
use fr3_api::ui2d::{DrawList, Layer, Prim};
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::pipeline::scene_file::SceneFile;

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

/// Loads the track of a scene file and draws it.
fn draw(renderer: &mut OriginalRenderer, device: &wgpu::Device, queue: &wgpu::Queue, path: &Path) -> Vec<[u8; 4]> {
    let scene = SceneFile::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(scene.size, SIZE);
    renderer.load_race(&scene.track, scene.players, &[]).unwrap();
    scene.apply(renderer.world_mut().unwrap());
    let texture = common::picture(device);
    let view = texture.create_view(&Default::default());
    let mut list = DrawList::default();
    for i in 0..scene.players {
        list.push(Layer::Raw, Prim::Scene(i as u8));
    }
    // Flares know their visibility from the frame before.
    for _ in 0..2 {
        renderer.draw(&view, scene.size, Some(&scene.draw), false, &list);
    }
    common::pixels(device, queue, &texture)
}

/// Compares one picture: parts of the pixels that are equal and that differ by at most 2 of 255.
fn compare(renderer: &mut OriginalRenderer, device: &wgpu::Device, queue: &wgpu::Queue, name: &str) -> [f64; 2] {
    let base = data(&format!("render-world-picture_{name}"));
    let port = draw(renderer, device, queue, &base.with_extension("txt"));
    if let Some(dir) = std::env::var_os("FR3_PICTURES") {
        let file = std::fs::File::create(Path::new(&dir).join(format!("{name}.port.png"))).unwrap();
        let mut encoder = png::Encoder::new(file, SIZE[0], SIZE[1]);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(port.as_flattened())
            .unwrap();
    }
    let file = std::io::BufReader::new(std::fs::File::open(base.with_extension("png")).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut original = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut original).unwrap();
    let mut counts = [0u32; 2];
    for (a, b) in port.iter().zip(original.as_chunks::<3>().0) {
        let difference = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
        counts[0] += u32::from(difference == 0);
        counts[1] += u32::from(difference <= 2);
    }
    counts.map(|n| f64::from(n) / port.len() as f64)
}

#[test]
fn pictures_equal_screenshots_of_the_original() {
    let Some(files) = common::files() else { return };
    let Some((device, queue, true)) = common::device() else {
        return;
    };
    let mut renderer = OriginalRenderer::new(&device, &queue, FORMAT, files);
    let mut failed = false;
    for name in [
        // These three have no sun: they come first, see below.
        "tmonza",
        "tspring",
        "trock",
        "bayaf",
        "jungc-split",
        "jungc-split2",
        "alascf-lamps",
        "desa-dof",
        "tmonza-glint",
    ] {
        if name == "tmonza-glint" {
            // The original had a race on SANTA1F before: its sun still shines on the road (0x894dec).
            draw(&mut renderer, &device, &queue, &data("render-world-scene_santa1f.txt"));
        }
        let [equal, close] = compare(&mut renderer, &device, &queue, name);
        println!("{name}: {equal:.4} equal, {close:.4} within 2");
        failed |= equal < 0.995 || close < 0.9998;
    }
    assert!(!failed);
}
