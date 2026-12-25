//! The rules of OVERTAKE, DRAFTING, RACELINE, RELAY, DRIVING_SKILLS and SECONDS_OUT against single calls of the original, on states that were made up and in
//! whole races (`scripts/reference/probes/sim-modes-special_vectors.py`).

mod track;

use fr3_api::sound::{Balance, Music, SoundEvent};
use fr3_base::mem::{Field, Image, differences};
use fr3_base::{r, vec3};
use fr3_sim::data::track_line;
use fr3_sim::faders;
use fr3_sim::modes::raceline::ribbon::Ribbon;
use fr3_sim::modes::{self, drafting, rules, tokens};
use fr3_sim::track::ground::Geometry;
use fr3_sim::track::triggers;
use fr3_sim::world::car::control;
use fr3_sim::world::modes::mode;
use fr3_sim::world::overlay::{Message, StepDone, Word, Words};
use fr3_sim::world::{CarId, TrackLine, World};
use serde_json::Value;
use std::sync::Arc;

/// Fields that belong to other tasks: cameras are not driven here; of the effects only the switch of the speed streaks belongs to the rules.
const NOT_COMPARED: [&str; 4] = ["directors", "cameras", "mountings", "effects"];
const COMPARED: &str = "effects.streak_views";

fn load(image: &Image) -> World {
    let mut w = World::load(image).unwrap();
    // no cameras: the end of the race and the change of the car leave them alone
    w.directors.clear();
    w
}

fn text(words: &Words) -> String {
    let word = |w: &Word| match w {
        Word::Id(id) => format!("<{id:x}>"),
        Word::Raw(s) => s.clone(),
        Word::CarName(c) => c.i().to_string(),
    };
    words.iter().map(word).collect()
}

/// What the rules asked of the HUD, as the probe writes it.
fn messages(w: &World) -> Vec<String> {
    let one = |m: &Message| match m {
        Message::Banner { player, text: t } => format!("banner {player} {}", text(t)),
        Message::Banner2 { player, a, b } => format!("banner2 {player} {} {}", text(a), text(b)),
        Message::Bonus { word, follow } => {
            let follow = match follow {
                StepDone::OvertakeBonus => 0x53_1d30,
                StepDone::CleanSection => 0x53_1dd0,
                other => panic!("{other:?}"),
            };
            format!("bonus {} {follow:x}", text(word))
        }
        other => panic!("not in these modes: {other:?}"),
    };
    w.overlay.messages.iter().map(one).collect()
}

fn sounds(w: &World) -> Vec<String> {
    let one = |s: &SoundEvent| match s {
        SoundEvent::Speech { line, force, .. } => format!("say {:x} {}", line.0, u8::from(*force)),
        SoundEvent::UiInRace(s) => format!("play {}", *s as u8),
        SoundEvent::Balance(Balance::Ui) => "balance 3".into(),
        SoundEvent::Music(Music::Menu) => "menu music".into(),
        SoundEvent::Boost { at: None, .. } => "boost off".into(),
        SoundEvent::Boost { at: Some((p, v)), .. } => {
            let words = [p.x, p.y, p.z, v.x, v.y, v.z].map(|x| format!("{:08x}", x.to_bits()));
            format!("boost {}", words.join(" "))
        }
        other => panic!("{other:?}"),
    };
    w.output.sounds.iter().map(one).collect()
}

fn strings(v: &Value) -> Vec<String> {
    let all = v.as_array().unwrap().iter();
    all.map(|s| s.as_str().unwrap().to_owned()).collect()
}

fn float(v: &Value) -> f32 {
    f32::from_bits(v.as_u64().unwrap() as u32)
}

/// Runs the port on every state before a step and compares the state after it, the queue and what was said to the outside. Returns the number of steps.
fn compare(file: &[u8], steps: &str, ground: Option<&str>) -> usize {
    let steps: Vec<Value> = serde_json::from_str(steps).unwrap();
    let mut geometry: Option<Arc<Geometry>> = None;
    let mut bad = Vec::new();
    let mut before = None;
    let mut done = 0;
    Image::each(file, |state, image| {
        let world = load(&image);
        let Some((n, when)) = state.split_once(' ') else {
            geometry = ground.map(|name| track::geometry(name, world.flow.default_surface));
            return;
        };
        if when == "before" {
            before = Some(world);
            return;
        }
        let step = &steps[n.parse::<usize>().unwrap()];
        let (mut w, mut want) = (before.take().unwrap(), world);
        if let Some(ground) = &geometry {
            track::attach(&mut w, ground);
        }
        let lines = run(&mut w, step);
        // of a free slot an image keeps nothing
        for f in w.faders.iter_mut().filter(|f| f.active == 0) {
            *f = Field::zero();
        }
        // the handle of the texture archive counts the tracks loaded before
        for w in [&mut w, &mut want] {
            let points = w.bodies.iter_mut().flatten().flat_map(|b| &mut b.points);
            (points.filter(|p| p.texture != -1)).for_each(|p| p.texture = p.texture & !0xff | 1);
        }
        let mut d = differences(&w, &want);
        d.retain(|l| l.starts_with(COMPARED) || !NOT_COMPARED.iter().any(|f| l.starts_with(f)));
        if w.events != want.events {
            d.push(format!("events: {:?}, original {:?}", w.events, want.events));
        }
        // the switch of the vibration is a state in the port
        let (switched, said): (Vec<String>, _) = strings(&step["sounds"])
            .into_iter()
            .partition(|s| s.starts_with("feedback"));
        if step["what"] == "update" {
            for p in 0..2 {
                let off = switched.contains(&format!("feedback {p} 0"));
                // a car that the AI has taken over after the finish is silent anyway
                let driven = w.session.players[p].is_some_and(|c| w.cars[c.i()].control == control::PLAYER_ACTIVE);
                if w.session.feedback_off[p] != off && (driven || !off) {
                    d.push(format!("vibration of player {p}: {:?}", switched));
                }
            }
        }
        let mut told = messages(&w);
        told.extend(lines.unwrap_or_else(|| strings(&step["messages"])));
        for (what, got, original) in [
            ("sounds", sounds(&w), said),
            ("messages", told, strings(&step["messages"])),
        ] {
            if got != original {
                d.push(format!("{what}: {got:?}, original {original:?}"));
            }
        }
        done += 1;
        if !d.is_empty() {
            let shown = d[..d.len().min(8)].join("\n   ");
            bad.push(format!(
                "step {n} {} in mode {}: {} differences\n   {shown}",
                step["what"],
                w.mode(),
                d.len()
            ));
        }
    })
    .unwrap();
    let shown = bad[..bad.len().min(6)].join("\n");
    assert!(bad.is_empty(), "{} of {} steps differ\n{shown}", bad.len(), steps.len());
    assert_eq!(done, steps.len());
    done
}

/// Runs a step. Returns the lines of text that the HUD would draw, if they can be known.
fn run(w: &mut World, step: &Value) -> Option<Vec<String>> {
    let car = || CarId::new(step["car"].as_u64().unwrap() as usize);
    let (mut lines, mut known) = (Vec::new(), true);
    match step["what"].as_str().unwrap() {
        "init" => {
            w.session.targets = step["targets"].as_array().unwrap().iter().map(float).collect();
            modes::init(w);
            if w.mode() == mode::RELAY {
                // the race of the image has the trigger already
                let relay: Vec<usize> = (0..w.triggers.len())
                    .filter(|&i| w.triggers[i].kind == triggers::kind::RELAY_PARTNER_START)
                    .collect();
                let [new, old] = relay[..] else { panic!("{relay:?}") };
                let new = w.triggers.remove(new);
                assert!(differences(&new, &w.triggers[old - 1]).is_empty());
            }
        }
        "update" => modes::update(w),
        "hud" => {
            for p in (0..step["humans"].as_u64().unwrap() as usize).rev() {
                // an image does not hold the text of the last refresh
                known &= w.modes.drafting.distance_timer <= 0.0 || w.modes.drafting.shown.is_some();
                lines.push(distance_line(w, step["metric"] == 1));
                rules(w.mode()).hud_drawn(w, CarId::new(p), p, float(&step["dt"]));
            }
        }
        "faders" => faders::update(w),
        "press" => rules(mode::RACELINE).boost_pressed(w, car()),
        "held" => rules(mode::RACELINE).boost_held(w, car()),
        "release" => rules(mode::RACELINE).boost_released(w, car()),
        "burn" => rules(mode::RACELINE).car_tick(w, car()),
        "turn" => tokens::update(w),
        "contacts" => tokens::contacts(w),
        other => panic!("{other}"),
    }
    known.then_some(lines)
}

/// The line of DRAFTING as the HUD writes it.
fn distance_line(w: &World, metric: bool) -> String {
    drafting::distance(w).map_or(String::new(), |d| {
        let word = if d.behind { 0x316 } else { 0x315 };
        if metric {
            format!("<{word:x}> {}<308>", r(d.metres).to_i32())
        } else {
            format!("<{word:x}> {}<303>", r(d.feet).to_i32())
        }
    })
}

macro_rules! vectors {
    ($($name:ident: $file:literal, $ground:expr, $least:literal;)*) => {$(
        #[test]
        fn $name() {
            let file = include_bytes!(concat!("data/sim-modes-special_", $file, ".bin"));
            let steps = include_str!(concat!("data/sim-modes-special_", $file, ".json"));
            assert!(compare(file, steps, $ground) >= $least);
        }
    )*};
}
vectors! {
    overtake: "overtake", Some("OVAL1F"), 130;
    drafts: "drafting", Some("OVAL1F"), 100;
    raceline: "raceline", None, 100;
    relay: "relay", Some("JAPBF"), 100;
    skills: "skills", None, 100;
    seconds_out: "seconds", None, 150;
    race_overtake: "race_overtake", Some("OVAL1F"), 5;
    race_drafting: "race_drafting", Some("OVAL1F"), 3;
    race_raceline: "race_raceline", Some("JAPBF"), 4;
    race_relay: "race_relay", Some("JAPBF"), 9;
    race_skills: "race_skills", Some("JAPBF"), 12;
    race_seconds: "race_seconds", Some("JAPBF"), 10;
}

/// Other files of the probe, made with another seed or on other tracks: `SPECIAL_CALLS=NAME[@TRACK]:...` without the endings.
#[test]
fn named_calls() {
    for path in std::env::var("SPECIAL_CALLS").iter().flat_map(|p| p.split(':')) {
        let (path, ground) = path.split_once('@').map_or((path, None), |(p, t)| (p, Some(t)));
        let file = std::fs::read(format!("{path}.bin")).unwrap();
        let steps = std::fs::read_to_string(format!("{path}.json")).unwrap();
        println!("{path}: {} calls", compare(&file, &steps, ground));
    }
}

/// The ribbon of JAPBF as the original has it in memory after loading the track, and the vertices that it hands to the graphics card.
#[test]
fn ribbon_on_the_road() {
    let file = include_bytes!("data/jap_raceline.bin");
    let mut w = load(&Image::state(file, "start").unwrap());
    let ground = track::geometry("JAPBF", w.flow.default_surface);
    track::attach(&mut w, &ground);
    let ribbon = Ribbon::new(&w.line, &w.geometry);
    let want: Value = serde_json::from_str(include_str!("data/sim-modes-special_ribbon.json")).unwrap();
    let words = |v: &Value| -> Vec<u32> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_u64().unwrap() as u32)
            .collect()
    };
    let segments = want["segments"].as_array().unwrap();
    assert_eq!(ribbon.segments.len(), segments.len());
    for (i, (got, want)) in ribbon.segments.iter().zip(segments).enumerate() {
        let got: Vec<Vec<u32>> = got
            .iter()
            .map(|e| {
                let [a, b] = e.ends;
                [a.x, a.y, a.z, b.x, b.y, b.z, e.u].map(f32::to_bits).to_vec()
            })
            .collect();
        let want: Vec<Vec<u32>> = want.as_array().unwrap().iter().map(words).collect();
        assert_eq!(got, want, "segment {i}");
    }
    for (i, d) in want["drawn"].as_array().unwrap().iter().enumerate() {
        same_picture(&w.line, &ribbon, d, &format!("picture {i}"));
    }
}

fn digest(words: impl Iterator<Item = u32>) -> String {
    let digest = words.fold(0u64, |d, w| d.wrapping_mul(0x100_0000_01b3).wrapping_add(w.into()));
    digest.to_string()
}

/// The vertices that the original drew of the ribbon for a car at a place.
fn same_picture(line: &TrackLine, ribbon: &Ribbon, want: &Value, name: &str) {
    let words = |v: &Value| -> Vec<u32> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_u64().unwrap() as u32)
            .collect()
    };
    let at = words(&want["place"]);
    let [x, y, z] = [0, 1, 2].map(|i| f32::from_bits(at[i]));
    let u = Ribbon::viewer(line, vec3(x, y, z));
    let drawn = ribbon.visible(u, want["colour"].as_u64().unwrap() as u32);
    let got: Vec<u32> = (drawn.iter().flatten())
        .flat_map(|v| {
            let [x, y, z] = [v.position.x, v.position.y, v.position.z].map(f32::to_bits);
            [x, y, z, v.colour, v.uv[0].to_bits(), v.uv[1].to_bits()]
        })
        .collect();
    assert_eq!(2 * drawn.len() as u64, want["count"].as_u64().unwrap(), "{name}");
    assert_eq!(got[..24], words(&want["first"]), "{name}");
    assert_eq!(digest(got.into_iter()), want["digest"].as_str().unwrap(), "{name}");
}

/// The ribbons of seventeen other tracks, made from their files, against those in the memory of the original.
#[test]
fn ribbons_of_other_tracks() {
    let want: Vec<Value> = serde_json::from_str(include_str!("data/sim-modes-special_ribbons.json")).unwrap();
    assert!(want.len() >= 17);
    for want in &want {
        let name = want["track"].as_str().unwrap();
        let ground = track::geometry(name, 1);
        let line = track_line(&track::file, name, &ground).unwrap();
        let ribbon = Ribbon::new(&line, &ground);
        assert_eq!(
            ribbon.segments.len() as u64,
            want["segments"].as_u64().unwrap(),
            "{name}"
        );
        let words = ribbon.segments.iter().flat_map(|s| {
            s.iter().flat_map(|e| {
                let [a, b] = e.ends;
                let place = [a.x, a.y, a.z, b.x, b.y, b.z, e.u].map(f32::to_bits);
                std::iter::once(s.len() as u32).chain(place)
            })
        });
        assert_eq!(digest(words), want["digest"].as_str().unwrap(), "{name}");
        for (i, d) in want["drawn"].as_array().unwrap().iter().enumerate() {
            same_picture(&line, &ribbon, d, &format!("{name}, picture {i}"));
        }
    }
}

/// The tokens of JAPBF, made from the file, against those that the running game made; a clock of the race has turned them since.
#[test]
fn tokens_from_the_file() {
    let file = include_bytes!("data/sim-modes-special_seconds.bin");
    let want = load(&Image::state(file, "start").unwrap());
    let mut w = want.clone();
    let ground = track::geometry("JAPBF", w.flow.default_surface);
    track::attach(&mut w, &ground);
    w.bonuses.clear();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game/DATA/ASCII/BONUS/JAPBF.DAT");
    let script = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
    let mut list: Vec<(i32, f32, f32)> = Vec::new();
    for line in script.lines() {
        let mut words = line.split_whitespace();
        let (tag, value) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
        let number = || fr3_base::text::parse_f32(value.as_bytes());
        match tag {
            ":BONUS" => list.push((0, 0.0, 0.0)),
            ":TYPE" => {
                list.last_mut().unwrap().0 = if value.ends_with("BAD") {
                    4
                } else {
                    value[value.len() - 1..].parse().unwrap()
                }
            }
            ":INTERPOLANT" => list.last_mut().unwrap().1 = number(),
            ":OFFSET" => list.last_mut().unwrap().2 = number(),
            _ => {}
        }
    }
    let model = track::with_files("MISC", |files| {
        fr3_sim::collision::props::cone(files, tokens::MODEL).unwrap()
    });
    tokens::create(&mut w, &list, &model);
    assert_eq!(w.bonuses.len(), want.bonuses.len());
    for (a, b) in w.bonuses.iter_mut().zip(&want.bonuses) {
        let pos = a.matrix.pos;
        a.matrix = b.matrix;
        a.matrix.pos = pos;
        // the body records of the image are only those in use, so the numbers differ
        assert_eq!(
            a.record.map(|r| w.db.bodies[r.i()].name.clone()),
            b.record.map(|r| want.db.bodies[r.i()].name.clone())
        );
        assert!(differences(a, b).is_empty(), "{:?}", differences(a, b));
    }
}
