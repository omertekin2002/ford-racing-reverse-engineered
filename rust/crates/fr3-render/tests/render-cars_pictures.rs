//! Whole pictures with cars against screenshots of the original: races that stood still
//! (`scripts/reference/probes/render-cars_live.py`) and models in menu pages (`render-cars_menus.py`), for which the
//! page without its models is the background. The screenshots come from Mesa's software rasteriser; the test runs only
//! on one, since graphics cards filter textures differently.

mod common;

use std::path::{Path, PathBuf};

use common::FORMAT;
use fr3_api::ui2d::{DrawList, Layer, Prim};
use fr3_render::pipeline::cars::menu::MenuModels;
use fr3_render::pipeline::gpu::{Frame, Gpu, Pixels, Sampler, State, Target};
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_render::pipeline::{Files, OriginalRenderer};

fn directory() -> PathBuf {
    std::env::var_os("RENDER_CARS_PICTURES")
        .map_or(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data"), PathBuf::from)
}

fn scene(path: &Path) -> SceneFile {
    SceneFile::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Width and pixels of a picture file, as R, G, B, A.
fn read(path: &Path) -> (usize, Vec<[u8; 4]>) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut data).unwrap();
    let pixels = data.as_chunks::<3>().0.iter().map(|&[r, g, b]| [r, g, b, 255]);
    (reader.info().width as usize, pixels.collect())
}

/// Prints and returns the parts of the pixels that are equal and that differ by at most 2 of 255. Of a menu page only
/// an area counts over which the page draws nothing after its models.
fn compare(name: &str, width: usize, port: &[[u8; 4]], original: &[[u8; 4]]) -> [f64; 2] {
    assert_eq!(port.len(), original.len());
    let area = match name {
        _ if name.starts_with("render-cars-menu-car") => [160..640, 95..288],
        _ if name.starts_with("render-cars-menu-instr") => [0..640, 230..335],
        _ if name.starts_with("render-cars-menu-reward") => [0..300, 0..480],
        _ if name.starts_with("render-cars-menu") => [0..640, 0..280],
        _ => [0..width, 0..original.len() / width],
    };
    // The plugin keeps the menus of a wide window as wide as a 4:3 picture and in the middle.
    let place = |x: usize| (x as f64 - 320.0) * original.len() as f64 / width as f64 / 480.0 + width as f64 / 2.0;
    let area = if name.starts_with("render-cars-menu") {
        let [columns, rows] = area;
        let height = original.len() / width;
        [
            place(columns.start) as usize..place(columns.end) as usize,
            rows.start * height / 480..rows.end * height / 480,
        ]
    } else {
        area
    };
    let mut counts = [0u32; 2];
    let mut all = 0;
    for (i, (a, b)) in port.iter().zip(original).enumerate() {
        if !area[0].contains(&(i % width)) || !area[1].contains(&(i / width)) {
            continue;
        }
        all += 1;
        let difference = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
        counts[0] += u32::from(difference == 0);
        counts[1] += u32::from(difference <= 2);
    }
    let parts = counts.map(|n| f64::from(n) / f64::from(all));
    println!("{name}: {:.4} equal, {:.4} within 2", parts[0], parts[1]);
    parts
}

fn race(renderer: &mut OriginalRenderer, device: &wgpu::Device, queue: &wgpu::Queue, path: &Path) -> Vec<[u8; 4]> {
    let scene = scene(path);
    renderer.load_race(&scene.track, scene.players, &scene.cars).unwrap();
    scene.apply(renderer.world_mut().unwrap());
    let texture = common::picture_of(device, scene.size);
    let view = texture.create_view(&Default::default());
    let mut list = DrawList::default();
    list.push(Layer::Raw, Prim::Scene(0));
    // Lamps know their visibility from the frame before.
    for _ in 0..2 {
        renderer.draw(&view, scene.size, Some(&scene.draw), false, &list);
    }
    common::pixels(device, queue, &texture)
}

fn menu(
    gpu: &mut Gpu,
    files: &Files,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    path: &Path,
    page: &[[u8; 4]],
) -> Vec<[u8; 4]> {
    let scene = scene(path);
    let mut models = MenuModels::new(gpu);
    let background = gpu.texture("page", scene.size, &Pixels::Rgba(vec![page.as_flattened().to_vec()]));
    let mut frame = Frame::new(gpu, scene.size);
    frame.target(Target::MAIN);
    let [w, h] = scene.size.map(|x| x as f32);
    frame.screen_quad(
        [-0.5, -0.5, w - 0.5, h - 0.5],
        [0.0, 0.0, 1.0, 1.0],
        u32::MAX,
        State::SCREEN,
        (background, Sampler::default()),
    );
    for (layer, model) in &scene.models {
        models.draw(&mut frame, files, *layer, model);
    }
    let texture = common::picture_of(device, scene.size);
    frame.finish(Some((&texture.create_view(&Default::default()), FORMAT)));
    common::pixels(device, queue, &texture)
}

#[test]
fn pictures_with_cars_equal_screenshots_of_the_original() {
    let Some(files) = common::files() else { return };
    let Some((device, queue, true)) = common::device() else {
        return;
    };
    let mut renderer = OriginalRenderer::new(&device, &queue, FORMAT, files.clone());
    let mut gpu = Gpu::new(&device, &queue);
    let mut names: Vec<_> = std::fs::read_dir(directory())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_str().unwrap().starts_with("render-cars-"))
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    let mut failed = false;
    for path in names {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let (width, original) = read(&path.with_extension("png"));
        let bare = path.with_extension("bare.png");
        let port = if bare.exists() {
            menu(&mut gpu, &files, &device, &queue, &path, &read(&bare).1)
        } else {
            race(&mut renderer, &device, &queue, &path)
        };
        common::keep(name, width as u32, &port);
        let [equal, close] = compare(name, width, &port, &original);
        // The cameras of these three have an angle that the game does not make.
        let least = match name {
            "render-cars-ghost-3" | "render-cars-split-sun" => 0.99,
            "render-cars-wide-florc" => 0.998,
            _ => 0.9994,
        };
        failed |= equal < least || close < 0.9998;
    }
    assert!(!failed);
}
