//! The HUD against the draw lists of the original's own code (`scripts/reference/probes/hud_dump.py`): vertices of every quad, texts, lines, fills
//! and clips, sounds, and what drawing changes in the race. All of it bit for bit.

mod common;
mod hud_lists;

use common::{content, files};
use fr3_api::ui2d::{DrawList, Picture, Prim};
use fr3_base::mem::{Image, assert_same};
use fr3_career::content::Content;
use fr3_sim::overlay;
use fr3_sim::world::World;
use fr3_ui::Files;
use fr3_ui::hud::{Hud, HudSettings};
use hud_lists::{ask, call, float, int, list, original_sounds, prepare, rows, same, screen};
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
        let settings = prepare(&mut w, row);
        let mut hud = Hud::new(&cached(), content, &w);
        for group in list(&row["placed"]) {
            // each change of the view moves the map
            let mut w = w.clone();
            let camera = w.directors[0].active.unwrap().i();
            w.cameras[camera].group = int(group) as i32;
            hud.draw(&mut w, settings, 0.0, &mut DrawList::default());
            hud.take_bests();
        }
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

/// The distance line of DRAFTING is written once per second, so after a change of the unit in the pause menu the old text stays until then.
#[test]
fn distance_keeps_its_unit() {
    const DRAFTING: i32 = 6;
    let images = Image::parse(SCENES).unwrap();
    let rows = rows(include_bytes!("data/hud_scenes.txt"));
    let mut worlds = images.iter().filter(|i| i.0.ends_with(" before")).zip(&rows);
    let (mut w, row) = worlds
        .find_map(|(image, row)| {
            let w = World::load(&image.1).unwrap();
            let seen = list(&row["prims"])
                .iter()
                .any(|p| p.as_str().unwrap().starts_with("t AHEAD"));
            (w.mode() == DRAFTING && seen).then_some((w, row))
        })
        .unwrap();
    let mut settings = prepare(&mut w, row);
    w.modes.drafting.distance_timer = 0.0;
    let mut hud = Hud::new(&cached(), &content(), &w);
    let mut line = |w: &mut World, units| {
        settings.units = units;
        let mut out = DrawList::default();
        hud.draw(w, settings, 1.0 / 60.0, &mut out);
        let mut texts = out.prims.iter().filter_map(|p| match &p.1 {
            Prim::Text { text, .. } if text.starts_with("AHEAD ") => Some(text.clone()),
            _ => None,
        });
        texts.next().unwrap()
    };
    let feet = line(&mut w, 2);
    assert!(feet.ends_with("ft"), "{feet}");
    assert_eq!(line(&mut w, 1), feet);
    let after: Vec<_> = (0..61).map(|_| line(&mut w, 1)).collect();
    assert!(after[60].ends_with('m') && after[50] == feet, "{after:?}");
}

/// Another track and car, numbers at the limits, map lines of any shape after several changes of the view, a mirror in front (`--wild` of the probe).
#[test]
fn unusual_scenes() {
    let bin = include_bytes!("data/hud_unusual.bin");
    let n = compare_scenes(&content(), bin, &rows(include_bytes!("data/hud_unusual.txt")));
    assert!(n > 2500, "{n}");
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

/// `scripts/reference/probes/hud_vectors.json`: what the HUD hands to its drawing functions, rounded to four decimals, points of the map to two. The states
/// were made again from the same snapshot. Its timelines are those of [`queue_of_messages`] with fewer pictures.
#[test]
fn older_vectors() {
    let text = include_str!("../../../../scripts/reference/probes/hud_vectors.json");
    let all: Value = serde_json::from_str(text).unwrap();
    let images = Image::parse(include_bytes!("data/hud_vectors.bin")).unwrap();
    let content = content();
    let (mut scenes, mut compared) = (0, 0);
    for (name, theirs) in all["scenes"].as_object().unwrap() {
        // the exe's own layout for wide screens, which the plugin never uses
        if name.starts_with("exe wide") {
            continue;
        }
        let image = images.iter().find(|i| i.0 == *name);
        let mut w = World::load(&image.unwrap_or_else(|| panic!("no state {name}")).1).unwrap();
        let split = name.starts_with("split");
        let metric = name.contains("km/h");
        // the scenes set the HUD's own switch only
        w.flow.flow = if split { 3 } else { 1 };
        w.overlay.start_message = [None; 2];
        // the function that finds the runner of a car was replaced by one that says 0
        w.modes.relay.runner[0] = w.directors[0].subject;
        let mut out = DrawList::default();
        let settings = HudSettings {
            units: if metric { 1 } else { 2 },
            track_map: true,
        };
        Hud::new(&cached(), &content, &w).draw(&mut w, settings, 1.0 / 60.0, &mut out);
        // the scenes of the split screen did not tell the panel of the lap times about it, so it has the rows of a whole screen
        let mut rows = 0;
        let extra = |p: &&Value| {
            let text = p[1].as_str().unwrap_or_default();
            rows += i32::from(text == "pantimer");
            split && (text == "pantimer" && rows > 1 || text.starts_with("LAST ") || text.starts_with("BEST "))
        };
        let (_, theirs): (Vec<_>, Vec<_>) = list(theirs).iter().partition(extra);
        assert_eq!(out.prims.len(), theirs.len(), "{name}");
        for (i, (ours, theirs)) in out.prims.iter().zip(&theirs).enumerate() {
            older(&ours.1, theirs, metric).unwrap_or_else(|e| panic!("{name}, {i}: {e}\n{ours:?}\n{theirs}"));
        }
        scenes += 1;
        compared += theirs.len();
    }
    assert_eq!(scenes, 33);
    assert!(compared > 1100, "{compared}");
}

/// Compares a primitive with one of the older list.
fn older(ours: &Prim, theirs: &Value, metric: bool) -> Result<(), String> {
    let at = |i: usize| theirs[i].as_f64().unwrap_or(f64::NAN);
    let near = |have: f32, i: usize, by: f64| {
        let far = (f64::from(have) - at(i)).abs();
        if far <= by {
            Ok(())
        } else {
            Err(format!("{have} is not {}", at(i)))
        }
    };
    let equal = |have: &str, want: &str| {
        if have == want {
            Ok(())
        } else {
            Err(format!("{have} is not {want}"))
        }
    };
    let hex = |c: u32| format!("{c:08x}");
    let text = |i: usize| theirs[i].as_str().unwrap_or_default();
    match (ours, text(0)) {
        (
            Prim::Picture {
                picture,
                corners,
                colour,
                ..
            },
            "pic",
        ) => {
            let Picture::Pcg(_, name) = picture else {
                return Err("another picture".into());
            };
            // the snapshot held the dials for miles only
            if !(metric && name.ends_with('k')) {
                equal(name, text(1))?;
            }
            equal(&hex(*colour), text(6))?;
            if theirs.get(7).is_none() {
                for (c, i, k) in [(0, 2, 3), (2, 4, 5)] {
                    near(corners[c].x + 0.5, i, 1e-4)?;
                    near(corners[c].y + 0.5, k, 1e-4)?;
                }
                return Ok(());
            }
            // a needle: the corners turned about the pivot, which the half pixel does not move
            let (sin, cos) = at(9).sin_cos();
            for (corner, (x, y)) in corners.iter().zip([(2, 3), (4, 3), (4, 5), (2, 5)]) {
                let (x, y) = (at(x) - 0.5 - at(7), at(y) - 0.5 - at(8));
                let turned = (at(7) + x * cos - y * sin, at(8) + x * sin + y * cos);
                let far = (f64::from(corner.x) - turned.0).abs() + (f64::from(corner.y) - turned.1).abs();
                if far > 2e-3 {
                    return Err(format!("{corner:?} is not {turned:?}"));
                }
            }
            Ok(())
        }
        (Prim::Picture { corners, colour, .. }, "fill") => {
            equal(&hex(*colour), text(5))?;
            near(corners[0].x, 1, 1e-4)?;
            near(corners[0].y, 2, 1e-4)?;
            near(corners[2].x, 3, 1e-4)?;
            near(corners[2].y, 4, 1e-4)
        }
        (Prim::Line { points, colour, .. }, "line") => {
            equal(&hex(*colour), text(3))?;
            let theirs = list(&theirs[2]);
            let far = |(a, b): (&[f32; 2], &Value)| {
                let far = |i: usize| (f64::from(a[i]) - b[i].as_f64().unwrap()).abs() > 6e-3;
                far(0) || far(1)
            };
            if points.len() != theirs.len() || points.iter().zip(theirs).any(far) {
                return Err("another line".into());
            }
            Ok(())
        }
        (Prim::Clip(Some(c)), "clip") => {
            near(c.x0, 1, 1e-4)?;
            near(c.y0, 2, 1e-4)?;
            near(c.x1, 3, 1e-4)?;
            near(c.y1, 4, 1e-4)
        }
        (Prim::Clip(None), "clip") => near(640.0, 3, 0.01),
        (
            Prim::Text {
                text: ours,
                x,
                y,
                font,
                colour,
                ..
            },
            "text",
        ) => {
            equal(ours, text(1))?;
            equal(&hex(*colour), text(6))?;
            near(f32::from(*font), 5, 0.0)?;
            if (f64::from(*x), f64::from(*y)) != (at(2).trunc(), at(3).trunc()) {
                return Err("another place".into());
            }
            Ok(())
        }
        _ => Err("another kind".into()),
    }
}
