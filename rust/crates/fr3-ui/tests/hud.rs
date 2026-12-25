//! The HUD against the draw lists of the original's own code (`scripts/reference/probes/hud_dump.py`): vertices of every quad, texts, lines, fills
//! and clips, sounds, and what drawing changes in the race. All of it bit for bit.

mod common;
mod hud_lists;

use common::{content, files};
use fr3_api::ui2d::DrawList;
use fr3_base::mem::{Image, assert_same};
use fr3_career::content::Content;
use fr3_sim::overlay;
use fr3_sim::world::overlay::{StepDone, Word};
use fr3_sim::world::{CarId, World};
use fr3_ui::Files;
use fr3_ui::hud::{Hud, HudSettings};
use hud_lists::{call, float, int, list, original_sounds, rows, same};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

const SCENES: &[u8] = include_bytes!("data/hud_scenes.bin");

/// The files of the game, each read once: every state gets a new HUD.
fn cached() -> Files {
    static FILES: LazyLock<Files> = LazyLock::new(|| {
        let known = Mutex::new(HashMap::new());
        let files = files();
        Arc::new(move |path| {
            let mut known = known.lock().unwrap();
            known.entry(path.to_owned()).or_insert_with(|| files(path)).clone()
        })
    });
    FILES.clone()
}

fn screen(row: &Value) -> [u32; 2] {
    [0, 1].map(|i| int(&row["screen"][i]) as u32)
}

/// The plugin squeezes pictures for a wide screen before they reach the place where the probe sees them, but the probe calls the HUD without the switch that
/// tells the plugin so. Only the flying "+1" and "-1" do not need the switch. Here the squeeze is the renderer's work.
fn squeezed(want: &str, have: &str, [w, h]: [u32; 2]) -> bool {
    let parts = |s: &str| -> Option<(String, Vec<f32>)> {
        let words: Vec<_> = s.split(' ').collect();
        let named = words.len() == 11 && matches!(words[1], "plus1" | "minus1");
        let at = words.get(3..)?.iter().map(|w| w.parse().map(f32::from_bits));
        named.then(|| Some((words[..3].join(" "), at.collect::<Result<_, _>>().ok()?)))?
    };
    let (Some((a, want)), Some((b, have))) = (parts(want), parts(have)) else {
        return false;
    };
    let (w, h) = (w as f32, h as f32);
    let factor = (4.0 * h / (3.0 * w)).min(1.0);
    let near = |(i, (want, have)): (usize, (&f32, &f32))| {
        let x = (have - w / 2.0) * factor + w / 2.0;
        (want - if i % 2 == 0 { x } else { *have }).abs() < 0.001
    };
    a == b && want.iter().zip(&have).enumerate().all(near)
}

/// Draws the scenes of a pair of files and returns how many primitives were compared.
fn compare_scenes(content: &Content, bin: &[u8], rows: &[Value]) -> usize {
    let mut compared = 0;
    let images = Image::parse(bin).unwrap();
    let state = |name: String| {
        let image = images.iter().find(|i| i.0 == name);
        World::load(&image.unwrap_or_else(|| panic!("no state {name}")).1).unwrap()
    };
    for row in rows {
        let name = row["name"].as_str().unwrap();
        let mut w = state(format!("{name} before"));
        w.window = screen(row);
        // behind a pointer that an image does not follow: the probe has them in the order of the grid
        w.modes.elimination.by_place = (0..w.cars.len()).map(CarId::new).collect();
        let message = Some(int(&row["message"][1]) as u16).filter(|&m| m != 0);
        w.overlay.start_message[int(&row["message"][0]) as usize] = message;
        let mut hud = Hud::new(&cached(), content, &w);
        let settings = HudSettings {
            units: int(&row["units"]) as i32,
            track_map: int(&row["map"]) != 0,
        };
        let mut out = DrawList::default();
        hud.draw(&mut w, settings, float(&row["step"]), &mut out);
        compared += same(name, &out.prims, list(&row["prims"]), |want, have| {
            squeezed(want, have, w.window)
        });

        let sounds: Vec<_> = w.output.sounds.iter().filter_map(call).collect();
        assert_eq!(sounds, original_sounds(&row["calls"]), "{name}");
        let mut bests = [None; 3];
        for c in list(&row["calls"]).iter().filter(|c| c[0] == "best") {
            bests[int(&c[1]) as usize] = Some(float(&c[2]));
        }
        assert_eq!(hud.take_bests(), bests, "{name}");
        let left = list(&row["left"])
            .iter()
            .map(|m| Some(int(m) as u16).filter(|&m| m != 0));
        assert_eq!(w.overlay.start_message.to_vec(), left.collect::<Vec<_>>(), "{name}");

        let mut want = state(format!("{name} after"));
        // not in an image
        want.modes
            .elimination
            .by_place
            .clone_from(&w.modes.elimination.by_place);
        want.modes.drafting.shown = w.modes.drafting.shown;
        assert_same(&w.models, &want.models);
        assert_same(&w.modes, &want.modes);
        assert_same(&w.cars, &want.cars);
    }
    compared
}

#[test]
fn scenes_of_all_modes() {
    let n = compare_scenes(&content(), SCENES, &rows(include_bytes!("data/hud_scenes.txt")));
    assert!(n > 7000, "{n}");
}

/// Files of `hud_dump.py scenes` with other numbers, for a look: names without their ending in `HUD_SCENES`, separated by colons.
#[test]
fn other_random_scenes() {
    let names = std::env::var("HUD_SCENES").unwrap_or_default();
    for name in names.split(':').filter(|n| !n.is_empty()) {
        let [bin, txt] = ["bin", "txt"].map(|end| std::fs::read(format!("{name}.{end}")).unwrap());
        println!("{name}: {} primitives", compare_scenes(&content(), &bin, &rows(&txt)));
    }
}

/// Countdown, banners, bonus words and name lists, tick by tick.
#[test]
fn queue_of_messages() {
    let content = content();
    let start = World::load(&Image::parse(SCENES).unwrap()[0].1).unwrap();
    let rows = rows(include_bytes!("data/hud_queue.txt"));
    // a row without a list ends each message
    let runs = rows.split_inclusive(|r| r.get("ticks").is_some());
    let compared: usize = runs.map(|run| compare_queue(&content, &start, run)).sum();
    assert!(compared > 9000, "{compared}");
}

fn compare_queue(content: &Content, start: &World, run: &[Value]) -> usize {
    const OTHER_STATE: i32 = 6;
    let (end, rows) = run.split_last().unwrap();
    let kind = end["name"].as_str().unwrap();
    let half = int(&end["half"]);
    let mut w = start.clone();
    w.window = screen(end);
    w.flow.race.mode = int(&end["mode"]) as i32;
    w.flow.flow = if half > 0 { 3 } else { 1 };
    // seen when GO releases the cars
    w.flow.race_state = OTHER_STATE;
    // no view shows anything; the queue is drawn whatever they are
    w.directors.iter_mut().for_each(|d| d.subject = None);
    let several = ["countdown", "banner", "overtake", "eliminated 2", "new 2"];
    let kinds = if kind == "all" { &several[..] } else { &[kind] };
    for kind in kinds {
        ask(&mut w, kind, (half - 1).max(0) as usize);
    }
    let mut hud = Hud::new(&cached(), content, &w);
    let settings = HudSettings {
        units: 2,
        track_map: true,
    };
    w.clock.tick_dt = float(&rows[0]["step"]);
    let mut rows = rows.iter().peekable();
    let (mut compared, mut tick, mut calls) = (0, 0, Vec::new());
    overlay::lay_out_messages(&mut w);
    while !(w.overlay.pictures.is_empty() && w.overlay.texts.is_empty()) {
        let mut out = DrawList::default();
        hud.draw(&mut w, settings, 0.0, &mut out);
        let heard = std::mem::take(&mut w.output.sounds);
        calls.extend(heard.iter().filter_map(call).map(|c| (tick, c.0, c.1)));
        if let Some(row) = rows.next_if(|r| int(&r["tick"]) == tick) {
            let what = format!("{kind} {half}, tick {tick}");
            compared += same(&what, &out.prims, list(&row["prims"]), |_, _| false);
        }
        tick += 1;
        overlay::update(&mut w);
        w.output.sounds.clear();
        if std::mem::replace(&mut w.flow.race_state, OTHER_STATE) != OTHER_STATE {
            calls.push((tick, "go".into(), 0));
        }
        if std::mem::take(&mut w.modes.duel.list_requested) != 0 {
            calls.push((tick, "new opponents".into(), 0));
        }
    }
    assert_eq!(tick, int(&end["ticks"]), "{kind}");
    let theirs = list(&end["heard"]).iter();
    let theirs = theirs.map(|c| (int(&c[0]), c[1].as_str().unwrap().to_owned(), int(&c[2])));
    // the port loads voices its own way
    let theirs: Vec<_> = theirs.filter(|c| c.1 != "load voice").collect();
    assert_eq!(calls, theirs, "{kind}");
    compared
}

/// Asks for a message as a rule does.
fn ask(w: &mut World, kind: &str, player: usize) {
    let (what, n) = kind.split_once(' ').unwrap_or((kind, "0"));
    let n: usize = n.parse().unwrap();
    let names: Vec<_> = (0..n).map(|i| vec![Word::CarName(CarId::new(i))]).collect();
    let id = |id: u16| vec![Word::Id(id)];
    match what {
        "countdown" => overlay::countdown(w),
        "banner" => overlay::banner(w, player, id(0x31b)),
        "banner2" => overlay::banner2(w, player, id(0x314), vec![Word::Raw("+00:03.21".into())]),
        "overtake" => overlay::bonus(w, id(0x31c), StepDone::OvertakeBonus),
        "clean" => overlay::bonus(w, id(0x31d), StepDone::CleanSection),
        "eliminated" => overlay::eliminated(w, player, &names, if n < 3 { 1 } else { 2 }),
        "beaten" => overlay::beaten(w, &names),
        "new" => overlay::new_opponents(w, player, &names),
        other => panic!("{other}"),
    }
}
