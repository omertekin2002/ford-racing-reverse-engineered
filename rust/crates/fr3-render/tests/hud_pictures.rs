//! Finished pictures of the HUD, HUD and renderer together, against the back buffer of the running original (`scripts/reference/probes/hud_live.py`), which
//! drew the same states on a plain background: random states of all modes and moments of the messages. The original's pictures come from Mesa's software
//! rasteriser; the test runs only on one.
//!
//! With `FR3_HUD_PICTURES=DIR` it takes what that probe has written there instead, and writes what it has drawn as `DIR/NAME.port.png`.

mod common;
#[path = "../../fr3-ui/tests/hud_lists/mod.rs"]
mod hud_lists;

use std::path::{Path, PathBuf};

use fr3_api::ui2d::{DrawList, Layer, Prim, Rect};
use fr3_base::mem::Image;
use fr3_career::content::Content;
use fr3_render::pipeline::OriginalRenderer;
use fr3_sim::overlay;
use fr3_sim::world::World;
use fr3_ui::hud::Hud;
use hud_lists::{ask, float, int, prepare, rows};
use serde_json::Value;

const BACKGROUND: u32 = 0xff5a_8c50;

fn read_png(path: &Path) -> Vec<[u8; 3]> {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut out = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut out).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    out.as_chunks::<3>().0.to_vec()
}

fn write_png(path: &Path, size: [u32; 2], pixels: &[[u8; 4]]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels.as_flattened()).unwrap();
}

/// What the HUD draws in the state of a row.
fn list(files: &fr3_ui::Files, content: &Content, mut w: World, row: &Value) -> DrawList {
    let settings = prepare(&mut w, row);
    let step = float(&row["step"]);
    if let Some(kind) = row["kind"].as_str() {
        w.clock.tick_dt = step;
        ask(&mut w, kind, (int(&row["half"]) - 1).max(0) as usize);
        (0..int(&row["ticks"])).for_each(|_| overlay::update(&mut w));
    }
    let [x1, y1] = w.window.map(|v| v as f32);
    let rect = Rect {
        x0: 0.0,
        y0: 0.0,
        x1,
        y1,
    };
    let mut out = DrawList::default();
    out.push(
        Layer::Raw,
        Prim::Fill {
            rect,
            colour: BACKGROUND,
        },
    );
    let mut hud = Hud::new(files, content, &w);
    for group in hud_lists::list(&row["placed"]) {
        let mut w = w.clone();
        let camera = w.directors[0].active.unwrap().i();
        w.cameras[camera].group = int(group) as i32;
        hud.draw(&mut w, settings, 0.0, &mut DrawList::default());
    }
    hud.draw(&mut w, settings, step, &mut out);
    out
}

#[test]
fn hud_looks_like_the_original() {
    let Some(files) = common::files() else { return };
    let Some((device, queue, true)) = common::device() else {
        return;
    };
    let given = std::env::var_os("FR3_HUD_PICTURES").map(PathBuf::from);
    let write = given.is_some();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/hud_pictures");
    let dirs = given.map_or_else(|| vec![data.join("640x480"), data.join("1280x720")], |dir| vec![dir]);
    let content = Content::load(&|path| files(path), 0).unwrap();
    let mut renderer = OriginalRenderer::new(&device, &queue, common::FORMAT, files.clone());
    let (mut shots, mut failed) = (0, Vec::new());
    for dir in dirs {
        let bin = std::fs::read(dir.join("shot.bin")).unwrap();
        let images = Image::parse(&bin).unwrap();
        for row in rows(&std::fs::read(dir.join("shot.txt")).unwrap()) {
            let state = format!("{} before", row["name"].as_str().unwrap());
            let world = World::load(&images.iter().find(|i| i.0 == state).unwrap().1).unwrap();
            let size = hud_lists::screen(&row);
            let target = common::picture_of(&device, size);
            let view = target.create_view(&Default::default());
            renderer.draw(&view, size, None, false, &list(&files, &content, world, &row));
            let port = common::pixels(&device, &queue, &target);
            let name = row["picture"].as_str().unwrap();
            if write {
                write_png(&dir.join(format!("{name}.port.png")), size, &port);
            }
            let original = read_png(&dir.join(format!("{name}.png")));
            assert_eq!(port.len(), original.len(), "{name}");
            let far = |(a, b): (&[u8; 4], &[u8; 3])| (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
            let worst = port.iter().zip(&original).map(far).max().unwrap();
            // the two rasterisers of Mesa, OpenGL there and Vulkan here, round the blending differently
            if worst > 2 {
                failed.push(format!("{} {name}: {worst}", dir.display()));
            }
            shots += 1;
        }
    }
    println!("{shots} pictures");
    assert!(shots > 0 && failed.is_empty(), "{failed:#?}");
}
