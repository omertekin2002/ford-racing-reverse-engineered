//! The whole game against the original: the scripts of keys in `data/gameflow_*.json` were played in the original by
//! `scripts/reference/probes/gameflow_script.py run`, which wrote down every state of the program on the way, the state at some moments, and the
//! save file at the end (`gameflow_script.py golden` packs them). Here the same scripts go through the real application, with a graphics card that
//! draws nothing.
//!
//! Not compared: what a race does on its way, which depends on the time of the keys (the other crates compare races tick by tick), and the generator
//! of random numbers behind the first race, from which the cameras and sounds of that race draw.
#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use fr3_play::capture::{self, Card, Draw, Script};
use fr3_play::files::GameFiles;
use fr3_play::gameflow::saves::SaveFile;
use fr3_vfs::DirVfs;
use serde_json::Value;

/// The first bytes of a save file hold the address of a buffer and rubbish in the original (`save-profile.md`).
const RUBBISH: std::ops::Range<usize> = 4..24;

fn data(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/gameflow_{name}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// The save file of the original at the end of a script.
fn saved(data: &Value) -> Vec<u8> {
    let digit = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let mut packed = Vec::new();
    for four in data["save"]
        .as_str()
        .unwrap()
        .trim_end_matches('=')
        .as_bytes()
        .chunks(4)
    {
        let bits = four.iter().fold(0u32, |sum, &c| sum << 6 | u32::from(digit(c))) << (6 * (4 - four.len()));
        packed.extend(&bits.to_be_bytes()[1..four.len()]);
    }
    miniz_oxide::inflate::decompress_to_vec_zlib(&packed).unwrap()
}

/// A graphics card that accepts everything and draws nothing.
fn card(size: [u32; 2]) -> Card {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::NOOP,
        backend_options: wgpu::BackendOptions {
            noop: wgpu::NoopBackendOptions {
                enable: true,
                ..Default::default()
            },
            ..Default::default()
        },
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    Card::new(device, queue, "none".to_owned(), size)
}

/// The states that stay for a while, as `gameflow_script.py` counts them.
fn way(out: &Path) -> Vec<Vec<i64>> {
    let text = std::fs::read_to_string(out.join("way.jsonl")).unwrap();
    let log: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let mut way: Vec<Vec<i64>> = Vec::new();
    for (i, s) in log.iter().enumerate() {
        let time = |s: &Value| s["time"].as_f64().unwrap();
        let short = log.get(i + 1).is_some_and(|after| time(after) - time(s) < 0.075);
        let race = s["stage"] == 15 && [3, 6].iter().any(|&r| s["raceState"] == r) && !short;
        let state: Vec<i64> = ["stage", "module", "raceState", "kind", "single", "paused", "demo"]
            .iter()
            .map(|&k| s[k].as_i64().unwrap_or_else(|| i64::from(s[k] == true)))
            .collect();
        if (s["stage"] == 24 || race) && way.last() != Some(&state) {
            way.push(state);
        }
    }
    way
}

/// The cars in the order of the grid: name, livery, player.
fn cars(state: &Value) -> Vec<(i64, String, i64, i64)> {
    let mut cars: Vec<_> = state["cars"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let number = |k: &str| c[k].as_i64().unwrap();
            (
                number("grid"),
                c["name"].as_str().unwrap().to_owned(),
                number("livery"),
                number("player"),
            )
        })
        .collect();
    cars.sort();
    cars
}

/// Plays a script of the original, beginning with a save file. `cars_until`: the number of dumps whose cars are compared; behind that the
/// liveries are drawn from the generator that a race has used.
fn compare(name: &str, start: Option<&[u8]>, cars_until: usize) {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "this test needs game/ in CI");
        return;
    }
    let wanted = data(name);
    // several runs of the tests may share the directory
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gameflow_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let save = out.join("autosave");
    if let Some(bytes) = start {
        std::fs::write(&save, bytes).unwrap();
    }
    let size = [640, 480];
    let script = Script {
        files: GameFiles::from_vfs(DirVfs::open(&game).unwrap()),
        saves: Box::new(SaveFile::at(&save)),
        text: wanted["script"].as_str().unwrap().to_owned(),
        out: out.clone(),
        size,
        refresh_rate: 60,
        intro: false,
        draw: Draw::None,
        sound_rate: 0,
        language: 0,
        online: Default::default(),
        live: false,
    };
    capture::run_on(card(size), script).unwrap();

    // each state of the port is one of the original, in this order; the original also shows some for the moment in which it loads
    let original: Vec<Vec<i64>> = serde_json::from_value(wanted["way"].clone()).unwrap();
    let mut rest = original.iter();
    for state in way(&out) {
        assert!(
            rest.any(|s| *s == state),
            "{name}: {state:?} is not on the way of the original"
        );
    }
    for (i, dump) in wanted["dumps"].as_array().unwrap().iter().enumerate() {
        let moment = dump["name"].as_str().unwrap();
        let state: Value = serde_json::from_slice(&std::fs::read(out.join(format!("{moment}.json"))).unwrap()).unwrap();
        for (key, value) in dump.as_object().unwrap() {
            match key.as_str() {
                "name" => {}
                "cars" if i < cars_until => assert_eq!(cars(&state), cars(dump), "{name} {moment}"),
                "cars" => {}
                // no driver is chosen
                "profile" if state["profile"].is_null() => assert_eq!(*value, -1, "{name} {moment}"),
                _ => assert_eq!(state[key], *value, "{name} {moment}: {key}"),
            }
        }
    }
    let (ours, theirs) = (std::fs::read(&save).unwrap(), saved(&wanted));
    assert_eq!(ours.len(), theirs.len(), "{name}: length of the save file");
    let differs = |i: &usize| !RUBBISH.contains(i) && ours[*i] != theirs[*i];
    assert_eq!((0..ours.len()).find(differs), None, "{name}: a byte of the save file");
    std::fs::remove_dir_all(&out).unwrap();
}

/// A new driver, a quick race with pause, end, results, once more, replay.
#[test]
fn quick_race() {
    compare("quick", None, usize::MAX);
}

/// The first qualifying cup: three rounds, places, points, the prize.
#[test]
fn cup() {
    compare("cup", Some(&saved(&data("quick"))), 1);
}

/// A challenge, lost and won.
#[test]
fn challenge() {
    compare("chall", Some(&saved(&data("quick"))), 1);
}

/// A race on the split screen.
#[test]
fn split_screen() {
    compare("split", Some(&saved(&data("quick"))), 1);
}

/// Every page of the options with changes, and those of the driver's details. No race: the generator is compared to the end.
#[test]
fn options() {
    compare("options", Some(&saved(&data("quick"))), usize::MAX);
}
