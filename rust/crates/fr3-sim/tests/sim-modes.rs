//! The rules of RACING, RACING_BOOST, ELIMINATION, DUEL and TIMEATTACK, the faders, the pre-race timer, the countdown and the end of a race against
//! single calls of the original (`scripts/reference/probes/sim-modes_vectors.py`, `sim-modes_session.py`).

mod track;

use fr3_api::sound::{Balance, Music, SoundEvent};
use fr3_base::mem::{Field, Image, differences};
use fr3_sim::faders;
use fr3_sim::modes::{self, rules};
use fr3_sim::world::modes::mode;
use fr3_sim::world::overlay::{Message, StepDone, Word, Words};
use fr3_sim::world::{CarId, World};
use fr3_sim::{overlay, session};
use serde_json::Value;

/// Fields that belong to other tasks: cameras are not driven here, the draws of the menu music are not the race's.
const NOT_COMPARED: [&str; 4] = ["directors", "cameras", "mountings", "effects"];
const TEXTURE: &str = ".texture:";

fn load_with_cameras(image: &Image) -> World {
    World::load(image).unwrap()
}

fn load(image: &Image) -> World {
    let mut w = World::load(image).unwrap();
    // no cameras: the end of the race leaves them alone
    w.directors.clear();
    w
}

fn text(words: &Words) -> String {
    let word = |w: &Word| match w {
        Word::Id(id) => format!("{id:x}"),
        Word::Raw(s) => s.clone(),
        Word::CarName(c) => c.i().to_string(),
    };
    words.iter().map(word).collect()
}

/// What the rules asked of the HUD, as the probe writes it.
fn messages(w: &World) -> Vec<String> {
    let list = |names: &[Words]| names.iter().map(text).collect::<Vec<_>>().join(" ");
    let one = |m: &Message| match m {
        Message::Banner { player, text: t } => format!("banner {player} {}", text(t)),
        Message::Banner2 { player, a, b } => format!("banner2 {player} {} {}", text(a), text(b)),
        Message::Eliminated { names, .. } => format!("eliminated {}", list(names)),
        Message::Beaten { names } => format!("beaten {}", list(names)),
        Message::NewOpponents { names, .. } => format!("new {}", list(names)),
        Message::Bonus { .. } => panic!("not in these modes"),
    };
    w.overlay.messages.iter().map(one).collect()
}

fn sounds(w: &World) -> Vec<String> {
    let one = |s: &SoundEvent| match s {
        SoundEvent::Speech {
            line, in_race: false, ..
        } => format!("introduce {:x}", line.0),
        SoundEvent::SpeechStop => "speech stop".into(),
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
    // the pause of the music and of all sounds is the sound library's, which the probe leaves out
    let of_the_race = |s: &&SoundEvent| {
        use SoundEvent::{Mix, MusicPause, MusicResume, PauseAll, ResumeAll};
        !matches!(s, PauseAll | ResumeAll | MusicPause | MusicResume | Mix)
    };
    w.output.sounds.iter().filter(of_the_race).map(one).collect()
}

fn records(w: &World) -> Vec<[i64; 2]> {
    let one = |r: &fr3_sim::world::RecordOffer| [w.db.cars[r.car.i()].class.into(), r.time_ms.into()];
    w.output.records.iter().map(one).collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

fn float(v: &Value) -> f32 {
    f32::from_bits(v.as_u64().unwrap() as u32)
}

/// Runs the port on every state before a step and compares the state after it, the queue and what was said to the outside. Returns the number of steps.
fn compare(file: &[u8], steps: &str, geometry: bool, run: impl Fn(&mut World, &Value)) -> usize {
    compare_with(load, &NOT_COMPARED, file, steps, geometry, run)
}

/// [`compare`] with another loader and other exceptions.
fn compare_with(
    load: fn(&Image) -> World,
    but: &[&str],
    file: &[u8],
    steps: &str,
    geometry: bool,
    run: impl Fn(&mut World, &Value),
) -> usize {
    let steps: Vec<Value> = serde_json::from_str(steps).unwrap();
    let mut ground = None;
    let mut bad = Vec::new();
    let mut before = None;
    Image::each(file, |state, image| {
        let world = load(&image);
        let Some((n, when)) = state.split_once(' ') else {
            ground = geometry.then(|| track::geometry(&world.flow.race.track, world.flow.default_surface));
            return;
        };
        if when == "before" {
            before = Some(world);
            return;
        }
        let step = &steps[n.parse::<usize>().unwrap()];
        let (mut w, want) = (before.take().unwrap(), world);
        if let Some(ground) = &ground {
            track::attach(&mut w, ground);
        }
        // the measured frame time comes from outside too; only a race that goes on uses it
        w.clock.frame_dt = want.clock.tick_dt;
        // the pictures' own list and the target come from outside
        w.session.targets = vec![want.modes.time_attack.start_target];
        w.modes.elimination.by_place = by_place(&w);
        run(&mut w, step);
        // of a free slot an image keeps nothing
        for f in w.faders.iter_mut().filter(|f| f.active == 0) {
            *f = Field::zero();
        }
        let mut d = differences(&w, &want);
        d.retain(|l| {
            !but.iter()
                .any(|f| l.starts_with(f) || *f == TEXTURE && l.contains(TEXTURE))
        });
        if w.events != want.events {
            d.push(format!("events: {:?}, original {:?}", w.events, want.events));
        }
        let offered: Vec<[i64; 2]> = step["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| [1, 2].map(|i| r[i].as_i64().unwrap()))
            .collect();
        for (what, got, original) in [
            ("sounds", sounds(&w), strings(&step["sounds"])),
            ("messages", messages(&w), strings(&step["messages"])),
        ] {
            if got != original {
                d.push(format!("{what}: {got:?}, original {original:?}"));
            }
        }
        if records(&w) != offered {
            d.push(format!("records: {:?}, original {offered:?}", records(&w)));
        }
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
    steps.len()
}

/// The order of the last lap event: nobody has moved since.
fn by_place(w: &World) -> Vec<CarId> {
    let mut cars = w.car_order.clone();
    cars.sort_by_key(|c| w.cars[c.i()].place);
    cars
}

fn run(w: &mut World, step: &Value) {
    let car = || CarId::new(step["car"].as_u64().unwrap() as usize);
    let player = CarId::new(0);
    match step["what"].as_str().unwrap() {
        "init" => modes::init(w),
        "update" => {
            // an image does not tell that the callbacks are gone
            w.session.rules_gone = w.flow.stage == session::stage::UI;
            modes::update(w);
        }
        "hud" => {
            for p in (0..step["humans"].as_u64().unwrap() as usize).rev() {
                rules(w.mode()).hud_drawn(w, CarId::new(p), p, float(&step["dt"]));
            }
        }
        "press" => rules(mode::RACING_BOOST).boost_pressed(w, player),
        "burn" => rules(mode::RACING_BOOST).car_tick(w, player),
        "out" => modes::take_out(w, car(), float(&step["fade"])),
        "in" => modes::activate(w, car(), step["fade"] == 1),
        "faders" => faders::update(w),
        "timer" => {
            w.speaking = step["speaking"] == 1;
            session::update_timer(w);
        }
        "tick" => {
            session::update_timer(w);
            overlay::update(w);
        }
        "enter" => session::enter_pre_race(w),
        "skip" => {
            w.speaking = step["speaking"] == 1;
            session::skip_intro(w);
        }
        "pause" => {
            let stands = w.session.paused != 0;
            let before = w.output.sounds.len();
            assert_eq!(session::pause(w), !stands);
            // 0x49ef7f..0x49ef89
            let calls = [SoundEvent::MusicPause, SoundEvent::PauseAll, SoundEvent::Mix];
            assert_eq!(w.output.sounds[before..], calls[..if stands { 0 } else { 3 }]);
        }
        "resume" => {
            let stands = w.session.paused != 0;
            let before = w.output.sounds.len();
            session::resume(w);
            // 0x49f0c4, 0x49f0c9
            let calls = [SoundEvent::MusicResume, SoundEvent::ResumeAll];
            assert_eq!(w.output.sounds[before..], calls[..if stands { 2 } else { 0 }]);
        }
        "end" => session::request_end(w),
        "restart" => session::write_results(w),
        "views" => modes::hud_drawn(w, float(&step["dt"])),
        other => panic!("{other}"),
    }
}

/// Begin of a race in every mode, intro cut short, pause, CONTINUE, END RACE, RESTART, an end before GO and in a replay, end of the demo, and which views count for
/// the HUD's own state, all with the cameras: one player and two.
#[test]
fn sessions_with_cameras() {
    let steps = include_str!("data/sim-modes_session.json");
    let file = include_bytes!("data/sim-modes_session.bin");
    assert_eq!(compare_with(load_with_cameras, &[], file, steps, false, run), 90);
    let steps = include_str!("data/sim-modes_session_split.json");
    let file = include_bytes!("data/sim-modes_session_split.bin");
    assert_eq!(compare_with(load_with_cameras, &[], file, steps, false, run), 84);
}

/// Races of `sim-modes_session.py fuzz`, for a look: files without their ending in `SIM_MODES_FUZZ`, separated by colons.
#[test]
fn other_random_races() {
    let names = std::env::var("SIM_MODES_FUZZ").unwrap_or_default();
    // the handle of a texture counts the tracks that were loaded before
    let but = ["directors", "cameras", "mountings", "effects", TEXTURE];
    for name in names.split(':').filter(|n| !n.is_empty()) {
        let file = std::fs::read(format!("{name}.bin")).unwrap();
        let steps = std::fs::read_to_string(format!("{name}.json")).unwrap();
        compare_with(load, &but, &file, &steps, true, run);
    }
}

#[test]
fn laps_boosts_ends_and_faders() {
    let steps = include_str!("data/sim-modes_rules.json");
    assert!(compare(include_bytes!("data/sim-modes_rules.bin"), steps, false, run) > 250);
}

/// The laps in whole ticks of the original's races.
#[test]
fn laps_of_whole_races() {
    let steps = include_str!("data/sim-modes_races.json");
    assert!(compare(include_bytes!("data/sim-modes_races.bin"), steps, false, run) >= 9);
}

#[test]
fn duels_with_cars_put_on_the_road() {
    let steps = include_str!("data/sim-modes_duel.json");
    assert!(compare(include_bytes!("data/sim-modes_duel.bin"), steps, true, run) > 30);
}

/// The whole of the countdown is one run of the port; the image has the original's state at some of its 239 ticks. Then a race that ends before GO, in the
/// intro and in the countdown.
#[test]
fn from_the_intro_to_go_and_an_end_before_it() {
    let file = include_bytes!("data/sim-modes_prerace.bin");
    let steps: Vec<Value> = serde_json::from_str(include_str!("data/sim-modes_prerace.json")).unwrap();
    let states: Vec<(String, World)> = Image::parse(file)
        .unwrap()
        .iter()
        .map(|(n, i)| (n.clone(), load(i)))
        .collect();
    let state = |name: String| states.iter().find(|s| s.0 == name).unwrap().1.clone();
    let same = |w: &World, want: &World, tick: &str| {
        let mut d = differences(w, want);
        // the cars do not move here, and the replay's buffer is not in the image
        d.retain(|l| !NOT_COMPARED.iter().any(|f| l.starts_with(f)));
        assert!(d.is_empty(), "{tick}: {}", d.join("\n"));
    };
    let mut w = state("0 before".into());
    let mut shown = Vec::new();
    session::update_timer(&mut w);
    same(&w, &state("0 after".into()), "start");
    let mut tick = 0;
    for (n, step) in steps.iter().enumerate().filter(|s| s.1["what"] == "tick") {
        let at = step["n"].as_u64().unwrap();
        while tick < at {
            tick += 1;
            session::update_timer(&mut w);
            overlay::update(&mut w);
            let present = w.overlay.pictures.first().and_then(|item| item.front()).cloned();
            overlay::drawn(&mut w);
            // a step that is drawn first says what it has to say
            if let Some(step) = present.filter(|s| s.sound.is_some() || s.speech.is_some() || s.left == s.duration) {
                let bits = |v: &[f32]| v.iter().map(|x| u64::from(x.to_bits())).collect::<Vec<_>>();
                let mut row = vec![tick];
                row.extend(bits(&step.position));
                row.extend(bits(&[step.left, step.duration]));
                row.extend(bits(&step.slide));
                row.extend(bits(&step.scale));
                row.push(step.sound.map_or(0, |s| s as u64));
                row.push(step.speech.map_or(0, |s| s.0.into()));
                row.extend([u64::from(step.colour), u64::from(step.alignment)]);
                row.extend(step.fade.map(u64::from));
                row.push(if step.done == StepDone::ReleaseCars {
                    0x4e_cb50
                } else {
                    0
                });
                shown.push(row);
                let said = sounds(&w).len();
                assert_eq!(said, usize::from(step.sound.is_some() || step.speech.is_some()));
            } else {
                assert!(sounds(&w).is_empty(), "tick {tick}");
            }
            w.output.sounds.clear();
        }
        same(&w, &state(format!("{n} after")), &format!("tick {tick}"));
    }
    assert!(w.overlay.pictures.is_empty());
    let original = steps.iter().find_map(|s| s.get("shown")).unwrap();
    let original: Vec<Vec<u64>> = serde_json::from_value(original.clone()).unwrap();
    assert_eq!(shown.len(), 20);
    assert_eq!(shown, original);

    for (n, step) in steps.iter().enumerate().filter(|s| s.1["what"] == "update") {
        let mut w = state(format!("{n} before"));
        modes::update(&mut w);
        same(&w, &state(format!("{n} after")), &format!("end {n}"));
        assert_eq!(sounds(&w), strings(&step["sounds"]));
    }
}
