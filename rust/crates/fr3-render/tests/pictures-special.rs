//! Whole pictures of the special modes against those of the running original (`scripts/reference/probes/pictures-special.py`): cars, HUD, tokens, gates,
//! racing line, markers, banners, streaks and blur together. World, HUD and renderer are put together as `fr3-play` does it; only the animations of the track
//! are set to the original's. The original's pictures come from Mesa's software rasteriser; the test runs only on one. The crate keeps every 16th pixel of them.
//!
//! With `FR3_SPECIAL=DIR[:DIR..]` it takes the files of these directories instead, and writes what it has drawn as `NAME_TICK.port.png`.
//!
//! What is left: single pixels at edges, and on SANTA1F up to 0.3 % of a picture, where leaves of trees lie in one plane: moving all depths of the port by
//! two parts of 2^24 changes as many pixels there, so the rounding of the rasteriser decides.

mod common;
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::FORMAT;
use fr3_api::draw::{PropDraw, PropModel, RaceDraw};
use fr3_api::ui2d::{DrawList, Layer, Prim};
use fr3_base::mem::Image;
use fr3_career::content::Content;
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_sim::World;
use fr3_sim::data::EffectSet;
use fr3_sim::draw::race_draw;
use fr3_sim::effects;
use fr3_sim::modes::raceline::ribbon::Ribbon;
use fr3_sim::world::overlay::{Overlay, Step, StepContent, StepDone, Word};
use fr3_sim::world::race::race_state;
use fr3_ui::hud::{Hud, HudSettings};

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

/// The messages of the HUD as the probe has written them: they are not in an image.
fn messages(text: &str) -> Overlay {
    let mut out = Overlay::default();
    for line in text.lines() {
        if let Some(ids) = line.strip_prefix("#start ") {
            let ids: Vec<u16> = ids.split(' ').map(|w| w.parse().unwrap()).collect();
            out.start_message = [ids[0], ids[1]].map(|id| (id != 0).then_some(id));
        }
        let Some((head, words)) = line.strip_prefix("#item ").and_then(|l| l.split_once('|')) else {
            continue;
        };
        let word: Vec<&str> = head.split(' ').collect();
        let number = |i: usize| word[i].parse::<f32>().unwrap();
        let hex = |i: usize| u32::from_str_radix(word[i], 16).unwrap();
        let on = |i: usize| word[i] != "0";
        let picture = word[0] == "PICTURE";
        let step = Step {
            content: if picture {
                StepContent::Picture(word[1].to_owned().leak())
            } else {
                StepContent::Text {
                    text: vec![Word::Raw(words.to_owned())],
                    font: word[1].parse().unwrap(),
                }
            },
            position: [number(4), number(5)],
            alignment: word[2].parse().unwrap(),
            colour: hex(3),
            left: number(6),
            duration: number(7),
            slide: [number(8), number(9)],
            scale: [10, 11, 12, 13].map(number),
            scaled: on(14),
            behind: Vec::new(),
            fade: [on(15), on(16)],
            flash: on(17).then(|| [hex(18), hex(19)]),
            sound: None,
            speech: None,
            done: StepDone::None,
        };
        let list = if picture { &mut out.pictures } else { &mut out.texts };
        list.push([step].into());
    }
    out
}

/// A picture: tick, parts of the pixels that are equal, that differ by at most 2, and by at most 16, and what it shows.
type Row = (u32, [f64; 3], String);

/// What there is to see besides track, cars and HUD.
fn shown(draw: &RaceDraw, world: &World) -> String {
    let mut out = String::new();
    let mut add = |what: &str, number: usize| {
        if number > 0 {
            out += &format!(", {what} {number}");
        }
    };
    add("blur", draw.views.iter().filter(|v| v.boost_blur > 0.0).count());
    add("streaks", draw.views.iter().filter(|v| v.streaks > 0.0).count());
    add("line", draw.racing_line.iter().filter(|l| !l.is_empty()).count());
    add("markers", draw.cars.iter().filter(|c| c.marker.is_some()).count());
    add("faded cars", draw.cars.iter().filter(|c| c.opacity[0] < 1.0).count());
    let flames = draw.cars.iter().filter(|c| c.exhaust_flame > 0).count();
    add("flames", flames);
    add("movable objects", draw.props.iter().filter(|p| p.visible).count());
    add("messages", world.overlay.pictures.len());
    out
}

/// Draws the states of a race.
fn compare(device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path, name: &str, write: bool) -> Vec<Row> {
    let files = common::files().unwrap();
    let content = Content::load(&|path| files(path), 0).unwrap();
    let bin = std::fs::read(dir.join(format!("{name}.bin"))).unwrap();
    let states: Vec<(u32, World)> = (Image::parse(&bin).unwrap().iter())
        .map(|(tick, image)| (tick.parse().unwrap(), World::load(image).unwrap()))
        .collect();
    let text = |tick: u32| std::fs::read_to_string(dir.join(format!("{name}_{tick}.txt"))).unwrap();
    let mut renderer = OriginalRenderer::new(device, queue, FORMAT, files.clone());
    let mut loaded = None;
    let mut set = EffectSet::default();
    let mut distance = None;
    let mut lights = Vec::new();
    let mut last = 0;
    let mut out = Vec::new();
    for (tick, world) in &states {
        if *tick != last + 1 {
            lights = Vec::new();
        }
        last = *tick;
        let own_text = text(*tick);
        let scene = SceneFile::parse(&own_text).unwrap();
        let mut world = world.clone();
        world.window = scene.size;
        let (hud, geometry, ribbon) = loaded.get_or_insert_with(|| {
            let entrants = &world.flow.race.participants;
            let livery = |i| {
                let own = entrants.iter().find(|p| p.grid_index == i);
                own.map_or(0, |p| p.livery as u8)
            };
            let cars: Vec<_> = (world.cars.iter().zip(0..))
                .map(|(c, i)| (world.db.cars[c.record.unwrap().i()].name.clone(), livery(i)))
                .collect();
            renderer.load_race(&scene.track, scene.players, &cars).unwrap();
            let geometry = track::geometry(&scene.track, 0);
            set = track::with_files(&scene.track, |f| {
                effects::files::effect_set(&track::file, f, Vec::new()).unwrap()
            });
            let ribbon = Arc::new(Ribbon::new(&world.line, &geometry));
            (Hud::new(&files, &content, &world), geometry, ribbon)
        });
        (world.geometry, world.ribbon) = (geometry.clone(), ribbon.clone());
        world.effects.light_areas.clone_from(&set.light_areas);
        // the light on a car is that of its place in the picture before, and an image does not have the light of the area there
        let areas = &world.effects.light_areas;
        for (i, light) in world.effects.car_lights.iter_mut().enumerate() {
            let place = world.cars[i].picture_matrix().pos;
            let now = || (place, effects::light::area(areas, &world.geometry, place));
            (light.place, light.area) = lights.get(i).copied().unwrap_or_else(now);
            light.area_light = light.area.map(|a| Box::new(areas[a].light.clone()));
        }
        let track = renderer.world_mut().unwrap();
        scene.apply(track);
        track.centres.clear();
        // what the original does while it draws, and the port at the end of its tick
        effects::after_tick(&mut world);
        lights = (world.effects.car_lights.iter().map(|l| (l.place, l.area))).collect();
        world.overlay = messages(&own_text);
        for line in own_text.lines().filter_map(|l| l.strip_prefix("#slot ")) {
            let n: Vec<f32> = line.split(' ').map(|w| w.parse().unwrap()).collect();
            let car = &mut world.cars[n[0] as usize];
            (car.marker_phase, car.view_opacity) = (n[1], [n[2], n[3]]);
        }
        // the distance line of DRAFTING, which is written once in a second
        world.modes.drafting.shown = distance.take();
        let mut draw = race_draw(&world);
        // an image does not say which shape a movable object of the track has
        let of_track = |p: &PropDraw| matches!(p.model, PropModel::Track(_) | PropModel::TrackPart(..));
        draw.props.retain(|p| !of_track(p));
        draw.props
            .extend(scene.draw.props.iter().filter(|p| of_track(p)).cloned());
        if let Some(sun) = own_text.lines().find_map(|l| l.strip_prefix("#sun ")) {
            let sun: Vec<f32> = sun.split(' ').map(|w| w.parse().unwrap()).collect();
            renderer.set_sun([sun[0], sun[1], sun[2]]);
        }
        let number = |key: &str| -> Vec<i32> {
            let line = own_text.lines().find_map(|l| l.strip_prefix(key)).unwrap();
            line.split_whitespace().map(|w| w.parse().unwrap()).collect()
        };
        let profile = number("#hud");
        let settings = HudSettings {
            units: profile[0],
            track_map: profile[1] != 0,
        };
        let mut list = DrawList::default();
        for view in 0..draw.views.len() as u8 {
            list.push(Layer::Raw, Prim::Scene(view));
        }
        let step = world.clock.tick_dt;
        hud.draw(&mut world, settings, step, &mut list);
        distance.clone_from(&world.modes.drafting.shown);
        let target = common::picture_of(device, scene.size);
        let view = target.create_view(&Default::default());
        renderer.draw(&view, scene.size, Some(&draw), true, &list);
        let port = common::pixels(device, queue, &target);
        let picture = dir.join(format!("{name}_{tick}.png"));
        // the pages of the results lie over a race that has ended
        if !picture.exists() || ![race_state::PRE_RACE, race_state::RACING].contains(&world.flow.race_state) {
            continue;
        }
        if write {
            write_png(&dir.join(format!("{name}_{tick}.port.png")), scene.size, &port);
        }
        let original = read_png(&picture);
        let every_16th = original.len() < port.len();
        let [width, _] = scene.size.map(|v| v as usize);
        let mut counts = [0u32; 3];
        for (i, b) in original.iter().enumerate() {
            let a = if every_16th {
                let (x, y) = (i % (width / 4), i / (width / 4));
                port[(4 * y + x % 4) * width + 4 * x + y % 4]
            } else {
                port[i]
            };
            let difference = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
            for (count, most) in counts.iter_mut().zip([0, 2, 16]) {
                *count += u32::from(difference <= most);
            }
        }
        out.push((
            *tick,
            counts.map(|n| f64::from(n) / original.len() as f64),
            shown(&draw, &world),
        ));
    }
    out
}

#[test]
fn pictures_of_the_special_modes_equal_those_of_the_original() {
    let Some(_) = common::files() else { return };
    let Some((device, queue, true)) = common::device() else {
        return;
    };
    let given = std::env::var("FR3_SPECIAL").ok();
    let write = given.is_some();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/pictures-special");
    let dirs: Vec<PathBuf> = given.map_or_else(
        || {
            (std::fs::read_dir(&data).unwrap().flatten())
                .map(|d| d.path())
                .collect()
        },
        |dirs| dirs.split(':').map(PathBuf::from).collect(),
    );
    let mut failed = Vec::new();
    let mut shots = 0;
    for dir in dirs {
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|f| Some(f.file_name().to_str()?.strip_suffix(".bin")?.to_owned()))
            .collect();
        names.sort();
        for name in names {
            for (tick, [equal, close, near], shown) in compare(&device, &queue, &dir, &name, write) {
                println!("{name} {tick}: {equal:.4} equal, {close:.4} within 2, {near:.5} within 16{shown}");
                shots += 1;
                if equal < 0.997 || close < 0.9998 {
                    failed.push(format!("{name} {tick}"));
                }
            }
        }
    }
    println!("{shots} pictures");
    assert!(shots > 0 && failed.is_empty(), "{failed:?}");
}
