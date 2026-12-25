//! Every table that the port makes of a text file against what the original's own loader puts into memory
//! (`scripts/reference/probes/formats-content_dump.py`), bit by bit.

mod common;

use common::{GAME, files, hex, register, unlike};
use fr3_base::mem::{Image, Loader, Original, assert_same};
use fr3_formats::data::cars::{self, Databases};
use fr3_formats::data::{effects, rules, sounds, tracks, vibration};
use fr3_vfs::Vfs;
use std::sync::LazyLock;

/// Compares a table with the original's list and tells how many records there were.
#[track_caller]
fn compare<T: Original + Clone>(m: &Loader, list: u32, port: &[T]) -> usize {
    let d = unlike(m, list, port);
    assert!(
        d.is_empty(),
        "{} fields differ (port, original):\n{}",
        d.len(),
        d[..d.len().min(40)].join("\n")
    );
    port.len()
}

static IMAGE: LazyLock<Image> = LazyLock::new(|| Image::state(include_bytes!("data/databases.bin"), "start").unwrap());

#[test]
fn car_databases() {
    let mut m = Loader::new(&IMAGE);
    register::<cars::BodyKind>(&mut m, 0x594c78);
    register::<cars::BrakeKind>(&mut m, 0x594c8c);
    register::<cars::SoundKind>(&mut m, 0x594cb8);
    register::<cars::ControlKind>(&mut m, 0x594cbc);
    register::<cars::EngineKind>(&mut m, 0x594ce0);
    register::<cars::GearboxKind>(&mut m, 0x594d3c);
    register::<cars::TyreKind>(&mut m, 0x594d44);
    register::<cars::SetupKind>(&mut m, 0x595114);
    let db = Databases::load(&files).unwrap();
    let counts = [
        compare(&m, 0x594c8c, &db.brakes),
        compare(&m, 0x594cb8, &db.sounds),
        compare(&m, 0x594cbc, &db.controls),
        compare(&m, 0x594ce0, &db.engines),
        compare(&m, 0x594d3c, &db.gearboxes),
        compare(&m, 0x594d44, &db.tyres),
        compare(&m, 0x595114, &db.setups),
        compare(&m, 0x594c78, &db.bodies),
        compare(&m, 0x594d40, &db.materials),
        compare(&m, 0x594c90, &db.cars),
    ];
    println!("{counts:?}");
    assert_eq!(counts[9], 148);
}

#[test]
fn tracks_rules_and_career() {
    let mut m = Loader::new(&IMAGE);
    let cars = Databases::load(&files).unwrap().cars;
    let factors = rules::DifficultyFactors::load(&files).unwrap();
    let mut tracks = tracks::tracks(&files).unwrap();
    tracks::read_times(&files, &mut tracks, factors.time_attack).unwrap();
    assert_eq!(compare(&m, 0x59522c, &tracks), 125);
    assert_eq!(compare(&m, 0x594ce4, &rules::rules(&files).unwrap()), 11);
    register::<rules::CarKind>(&mut m, 0x594c90);
    register::<tracks::TrackKind>(&mut m, 0x59522c);
    let cups = rules::competitions(&files, &cars, &tracks).unwrap();
    assert_eq!(compare(&m, 0x594cb4, &cups), 14);

    let surfaces: Vec<tracks::Surface> = m.array(0x8f9574, 45).unwrap();
    assert_same(&tracks::surfaces(&files).unwrap(), &surfaces);
    assert_same(&factors.seconds, &m.get(0x8db6e8 + 8).unwrap());
    assert_same(&factors.skills, &m.get(0x8db708).unwrap());
    assert_same(&factors.time_attack, &m.get(0x8db72c).unwrap());

    let t = rules::Tunings::load(&files).unwrap();
    let lists = [
        &t.seconds,
        &t.skills,
        &t.ai,
        &t.raceline,
        &t.drafting,
        &t.drafting_time,
        &t.overtake,
        &t.overtake_time,
        &t.overtake_start_spacing,
        &t.overtake_race_spacing,
        &t.overtake_opponents,
    ];
    for (i, list) in lists.into_iter().enumerate() {
        assert!(compare(&m, 0x595234 + 4 * i as u32, list) >= 125);
    }

    const SESSION: u32 = 0xd0ff_0000;
    let g = rules::game_data(&files).unwrap();
    assert_same(&g.levels, &m.get(SESSION + 0x80 + 0x48).unwrap());
    assert_same(
        &[g.leader_power, g.loser_power, g.min_range, g.max_range],
        &m.get(SESSION + 0x1a4).unwrap(),
    );
    let w = rules::driver_rating(&files).unwrap();
    assert_same(&w.scores, &m.get(SESSION + 0x200 + 0x24).unwrap());
    assert_same(&w.level_points, &m.get(SESSION + 0x200 + 0x40).unwrap());
}

#[test]
fn volumes_and_vibration() {
    let m = Loader::new(&IMAGE);
    assert_same(&sounds::volumes(&files).unwrap(), &m.get(0x8f90f8).unwrap());
    let original: Vec<vibration::Vibration> = m.array(0x8d8c74, 11).unwrap();
    assert_same(&vibration::vibrations(&files).unwrap(), &original);
}

#[test]
fn particle_effects() {
    let image = Image::state(include_bytes!("data/effects.bin"), "effects").unwrap();
    let m = Loader::new(&image);
    let original: Vec<effects::Effect> = m.array(0x899330, m.ptr(0x590648).unwrap() as usize).unwrap();
    assert_eq!(original.len(), 24);
    assert_same(&effects::effects(&files).unwrap(), &original);
    let port = effects::track_effects(&files).unwrap();
    assert_eq!(port.len(), m.ptr(0x58fed0).unwrap() as usize);
    for (i, e) in port.iter().enumerate() {
        let at = 0x897190 + 0xc0 * i as u32;
        assert_eq!(e.effect, m.string(at + 4, 0x40).unwrap());
        assert_eq!(e.group, m.string(at + 0x44, 0x40).unwrap());
        assert_same(&e.speed, &m.get(at + 0xac).unwrap());
    }
}

/// The hash of `formats-content_dump.py`.
fn fnv(text: &str) -> u64 {
    text.chars().fold(0xcbf2_9ce4_8422_2325, |h, c| {
        (h ^ u64::from(c as u32)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Compares what the port reads of each file, one line per item, with the number and hash of the original's lines.
/// `formats-content_dump.py PART FILE` prints the original's lines.
fn check_report(report: &str, port: impl Fn(&str) -> Vec<String>) {
    let mut wrong = Vec::new();
    let mut lines = 0;
    for line in report.lines() {
        let [file, count, hash] = line.split(' ').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        let got = port(file);
        lines += got.len();
        if (got.len().to_string(), format!("{:016x}", fnv(&got.join("\n")))) != (count.into(), hash.into()) {
            wrong.push(format!(
                "{file}: original {count} lines, port {}:\n{}",
                got.len(),
                got[..got.len().min(12)].join("\n")
            ));
        }
    }
    println!("{} files, {lines} lines", report.lines().count());
    assert!(wrong.is_empty(), "{} files differ, first:\n{}", wrong.len(), wrong[0]);
}

#[test]
fn raw_pictures_have_the_colours_of_the_screen() {
    use fr3_formats::pcg::{decode_pcg_entry_rgba, find_pcg_entry, parse_pcg};
    let (mut last, mut width, mut rgba) = (("", ""), 0, Vec::new());
    for line in include_str!("data/raw_pictures.txt").lines().skip(1) {
        let w: Vec<&str> = line.split(' ').collect();
        if last != (w[0], w[1]) {
            let bytes = files(w[0]).unwrap();
            let pictures = parse_pcg(&bytes).unwrap();
            let entry = find_pcg_entry(&pictures, w[1]).unwrap();
            (last, width) = ((w[0], w[1]), entry.stored_width as usize);
            rgba = decode_pcg_entry_rgba(entry).unwrap();
        }
        let n: Vec<usize> = w[2..].iter().map(|x| x.parse().unwrap()).collect();
        let at = 4 * (n[1] * width + n[0]);
        // The screen shows the picture scaled down to 640x480.
        for (c, &want) in n[2..].iter().enumerate() {
            assert!(
                usize::from(rgba[at + c]).abs_diff(want) <= 6,
                "{line}: {:?}",
                &rgba[at..at + 3]
            );
        }
    }
}

/// The TV cameras of JAPBF and GENERIC_CAR against the models in the memory of a race.
#[test]
fn stored_cameras() {
    use fr3_formats::scene::{parse_3dobjdb, parse_bininfo};
    check_report(include_str!("data/model_cameras.txt"), |name| {
        let (folder, shape) = match name {
            "GENERIC_CAR" => ("3DDATA/MISC", name.to_string()),
            _ => ("3DDATA/TRACKS/JAPBF", format!("{name}_OBJECTS")),
        };
        let names = files(&format!("{folder}/BININFO.BIN")).unwrap();
        let scene = files(&format!("{folder}/3DOBJDB.BIN")).unwrap();
        let names = parse_bininfo(&names).unwrap();
        let scene = parse_3dobjdb(&scene, Some(&names)).unwrap();
        let mut l = Vec::new();
        for c in scene.stored_cameras(&names, &shape) {
            let role = names.cameras.iter().position(|r| *r == c.role).unwrap();
            let words: Vec<String> = c.words[15..]
                .iter()
                .chain(&c.words[1..15])
                .map(|w| format!("{w:08x}"))
                .collect();
            l.push(format!("camera {role} {}", words.join(" ")));
            for (channel, keys) in &c.curves {
                let keys: Vec<String> = keys.iter().map(|k| hex(&k[..2])).collect();
                l.push(format!("curve {channel} {}", keys.join(" ")));
            }
            l.extend(c.volume.iter().map(|t| format!("volume {}", hex(t))));
        }
        l
    });
}

/// Every scene file loads, and its cameras are found: `_OBJECTS` of 63 of the 125 tracks has some.
#[test]
fn every_track_with_cameras() {
    use fr3_formats::scene::{parse_3dobjdb, parse_bininfo};
    let mut counts = Vec::new();
    for t in tracks::tracks(&files).unwrap() {
        let file = |f: &str| files(&format!("3DDATA/TRACKS/{}/{f}.BIN", t.name)).unwrap();
        let (names, scene) = (file("BININFO"), file("3DOBJDB"));
        let names = parse_bininfo(&names).unwrap();
        let scene = parse_3dobjdb(&scene, Some(&names)).unwrap();
        let cameras = scene.stored_cameras(&names, &format!("{}_OBJECTS", t.name));
        counts.push(cameras.len());
    }
    counts.retain(|n| *n > 0);
    assert_eq!((counts.len(), counts.iter().sum::<usize>()), (63, 1394));
}

#[test]
fn playlists_repeat_the_last_track() {
    use fr3_formats::spc::playlist_names;
    let list = |path: &str| playlist_names(&files(path).unwrap()).unwrap();
    let menu = list("SND/MUSIC/FRONTEND/FRONTEND.MPC");
    let race = list("SND/MUSIC/INGAME/INGAME.MPC");
    // Lengths read from the running game (`music-speech-movies.md` 2.1).
    assert_eq!((menu.len(), race.len()), (18, 41));
    assert_eq!((&menu[0][..], &menu[15][..]), ("BL_MENU1", "TIRMENU2"));
    assert_eq!(
        (&race[27][..], &race[28][..], &race[40][..]),
        ("TIRRACE7", "SB_RACE3", "SB_RACE3")
    );
}

/// Every binary file of the game loads, DTOWN3F's and DTOWN3R's textures too, at which the original stops.
#[test]
fn every_binary_file_loads() {
    use fr3_formats::{dxt, fonts, pcg, scene, spc, xbx};
    let (mut counts, mut bad) = (std::collections::BTreeMap::<String, usize>::new(), Vec::new());
    for path in GAME.list("") {
        let kind = path.rsplit(['/', '.']).next().unwrap_or("");
        let name = path.rsplit('/').next().unwrap_or("");
        let read = |p: &str| GAME.read_unpacked(p).unwrap();
        let text = |e: &dyn std::fmt::Display| e.to_string();
        let result = match (kind, name) {
            ("dxt", _) => dxt::parse_textures_dxt(&read(&path)).map(drop).map_err(|e| text(&e)),
            ("pcg", _) => pcg::parse_pcg(&read(&path)).map(drop).map_err(|e| text(&e)),
            ("spc", _) => spc::parse_spc(&read(&path)).map(drop).map_err(|e| text(&e)),
            ("bin", "3dobjdb.bin") => {
                let names = read(&path.replace("3dobjdb", "bininfo"));
                let names = scene::parse_bininfo(&names).unwrap();
                let bytes = read(&path);
                scene::parse_3dobjdb(&bytes, Some(&names))
                    .map(drop)
                    .map_err(|e| text(&e))
            }
            ("xbx", "3dobjs.xbx") => {
                let vertices = path.replace("3dobjs", "3dobjsp");
                let vertices = if GAME.exists(&vertices) {
                    read(&vertices)
                } else {
                    Vec::new()
                };
                xbx::parse_xbx(&read(&path), &vertices, Default::default())
                    .map(drop)
                    .map_err(|e| text(&e))
            }
            _ => continue,
        };
        *counts.entry(kind.to_string()).or_default() += 1;
        if let Err(e) = result {
            bad.push(format!("{path}: {e}"));
        }
    }
    let read = |p: &str| files(p).unwrap();
    let fonts = fonts::parse_fonts(&read("FONTS/FONTBASE.DAT"), &read("FONTS/FONTDATA.DAT")).map(|f| f.len());
    assert!(fonts.is_ok());
    println!("{counts:?}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert_eq!((counts["dxt"], counts["bin"], counts["xbx"]), (462, 462, 462));
}

#[test]
fn race_files() {
    let cars = Databases::load(&files).unwrap();
    check_report(include_str!("data/races.txt"), |file| {
        let lines = common::races(&files, file).unwrap_or_else(|_| vec!["refused".into()]);
        for car in lines.iter().filter_map(|l| l.strip_prefix("car ")?.split(' ').next()) {
            assert!(cars.car(car).is_some() || car == "POWERSTROKE_OFFROAD");
        }
        lines
    });
}

#[test]
fn track_configurations() {
    check_report(include_str!("data/configs.txt"), |file| {
        common::configuration(&files, file).unwrap()
    });
}

#[test]
fn racing_lines() {
    check_report(include_str!("data/lines.txt"), |file| {
        common::line(&files, file).unwrap()
    });
}

#[test]
fn track_sounds() {
    // The files of two of the 46, OVAL1R and OVAL2R, belong to no track of TRACKS.DAT.
    assert_eq!(sounds::tracks_with_sound(&files).unwrap().len(), 46);
    check_report(include_str!("data/sounds.txt"), |file| {
        common::ambience(&files, file).unwrap()
    });
}

#[test]
fn camera_files() {
    check_report(include_str!("data/cameras.txt"), |file| {
        common::camera_file(&files, file).unwrap()
    });
}

#[test]
fn reward_goals() {
    check_report(include_str!("data/rewards.txt"), |file| {
        common::goals(&files, file).unwrap()
    });
}
