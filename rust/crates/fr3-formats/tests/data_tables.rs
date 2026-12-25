//! Every table that the port makes of a text file against what the original's own loader puts into memory
//! (`scripts/reference/probes/formats-content_dump.py`), bit by bit.

use fr3_base::mem::{Field, Id, Image, Kind, Loader, Original, assert_same};
use fr3_formats::data::cars::{self, Databases};
use fr3_formats::data::names::LOCATIONS;
use fr3_formats::data::{cameras, effects, races, rules, sounds, tracks, vibration};
use fr3_vfs::{DirVfs, Vfs};
use std::sync::LazyLock;

static GAME: LazyLock<DirVfs> =
    LazyLock::new(|| DirVfs::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game")).expect("the game's files"));

fn files(path: &str) -> Option<Vec<u8>> {
    GAME.read_unpacked(path).ok()
}

/// Lists that keep the order of the file: cars, tracks, rules, competitions. So do the eleven of TUNING.
const IN_FILE_ORDER: [u32; 4] = [0x594c90, 0x59522c, 0x594ce4, 0x594cb4];

/// Addresses of the records of a database list (0x42ed50) in file order. Most loaders put new records first. (The numbers in
/// the nodes are no help: the loader of the tyres counts something else in the same variable.)
fn records(m: &Loader, list: u32) -> Vec<u32> {
    let mut v = Vec::new();
    let mut node = m.ptr(m.ptr(list).unwrap() + 0x10).unwrap();
    while node != 0 {
        v.push(node + 0x20);
        node = m.ptr(node + 0x10).unwrap();
    }
    if !IN_FILE_ORDER.contains(&list) && !(0x595234..=0x59525c).contains(&list) {
        v.reverse();
    }
    v
}

fn register<K: Kind>(m: &mut Loader, list: u32) {
    for (i, at) in records(m, list).into_iter().enumerate() {
        m.register(at, Id::<K>::new(i));
    }
}

/// Compares a table with the original's list and tells how many records there were.
fn compare<T: Original + Field>(m: &Loader, list: u32, port: &[T]) -> usize {
    let original: Vec<T> = records(m, list).into_iter().map(|at| m.get(at).unwrap()).collect();
    assert_eq!(port.len(), original.len());
    for (a, b) in port.iter().zip(&original) {
        assert_same(a, b);
    }
    original.len()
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

fn hex(v: &[f32]) -> String {
    v.iter()
        .map(|x| format!("{:08x}", x.to_bits()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn xyz(v: fr3_base::Vec3) -> String {
    hex(&[v.x, v.y, v.z])
}

#[test]
fn race_files() {
    let cars = Databases::load(&files).unwrap();
    check_report(include_str!("data/races.txt"), |file| {
        let mut race = races::Race::default();
        if race.add(&files, file).is_err() {
            return vec!["refused".into()];
        }
        let mut l = Vec::new();
        if !race.track.is_empty() {
            l.push(format!("track {}", race.track));
        }
        for (name, v) in [
            ("mode", race.mode),
            ("difficulty", race.difficulty),
            ("laps", race.laps),
        ] {
            if v != 0 {
                l.push(format!("{name} {v}"));
            }
        }
        for p in &race.participants {
            assert!(cars.car(&p.car).is_some() || p.car == "POWERSTROKE_OFFROAD");
            assert_eq!(p.livery, None);
            l.push(format!(
                "car {} {} {} {}",
                p.car,
                p.control,
                p.player.unwrap_or(-1),
                p.team
            ));
        }
        l.extend(
            race.bonuses
                .iter()
                .map(|b| format!("bonus {} {}", b.kind, hex(&[b.u, b.offset]))),
        );
        l.extend(
            race.cones
                .iter()
                .map(|c| format!("cone {} {}", xyz(c.position), hex(&[c.u]))),
        );
        l.extend(
            race.triggers
                .iter()
                .map(|t| format!("trigger {} {}", t.kind, hex(&[t.u, t.offset, t.radius]))),
        );
        l
    });
}

#[test]
fn track_configurations() {
    check_report(include_str!("data/configs.txt"), |track| {
        let c = tracks::config(&files, track);
        let [red, green, blue, share] = c.fog;
        let fog = u32::from_be_bytes([share, red, green, blue]);
        let [from, to] = tracks::FOG_RANGE;
        let values = [from, to, c.headlights, c.wetness, c.heat_haze, c.snow, c.sun_flare];
        vec![format!("{} {fog:08x}", hex(&values))]
    });
}

#[test]
fn racing_lines() {
    check_report(include_str!("data/lines.txt"), |track| {
        let t = tracks::line(&files, track).unwrap();
        let head = [
            t.spacing,
            t.count,
            t.length,
            t.inverse_length,
            t.pit_length,
            t.pit_speed_limit,
            t.garage_length,
            t.pit_start,
            t.pit_end,
            t.ai_query,
            0.0,
        ];
        let mid = [
            t.garage_stop,
            t.speed_limit_zone,
            t.garage_start,
            t.garage_end,
            t.garage_width,
            t.edge_modifier,
            t.flying_lap_start,
        ];
        let mut l = vec![format!(
            "{} {} {} {} {} {} {} {}",
            xyz(t.pit_sphere),
            hex(&head),
            hex(&mid),
            hex(&[t.pit_sphere_radius]),
            t.n,
            t.pit.len(),
            t.garage.len(),
            t.direction
        )];
        for k in 0..t.points.len() {
            l.push(format!(
                "{} {} {} {}",
                hex(&[t.points[k].x, t.points[k].z]),
                xyz(t.sides[k].0),
                xyz(t.tangents[k].0),
                hex(&[t.u[k], t.width[k], t.line[k], t.radius[k]])
            ));
        }
        l.extend(t.pit.iter().chain(&t.garage).map(|p| hex(&[p.x, p.z])));
        l
    });
}

#[test]
fn track_sounds() {
    // The files of two of the 46, OVAL1R and OVAL2R, belong to no track of TRACKS.DAT.
    assert_eq!(sounds::tracks_with_sound(&files).unwrap().len(), 46);
    check_report(include_str!("data/sounds.txt"), |file| {
        let [_, location, track, kind] = file.split('/').collect::<Vec<_>>()[..] else {
            panic!("{file}");
        };
        let location = LOCATIONS.iter().position(|l| *l == location).unwrap();
        let track = tracks::Track {
            name: track.to_string(),
            location: location as i32,
            ..Field::zero()
        };
        let a = sounds::Ambience::load(&files, &track).unwrap();
        match kind {
            "STATIC" => (a.sounds.iter())
                .map(|s| {
                    let values = hex(&[s.progress, s.volume, s.min_distance, s.max_distance]);
                    let (play, laps) = (s.play_type, s.laps);
                    format!(
                        "static {} {} {} {values} {:08x} {play:08x} {laps:08x}",
                        s.sample,
                        s.index,
                        xyz(s.position),
                        s.looped
                    )
                })
                .collect(),
            "ANIMATED" => (a.animated.iter())
                .map(|s| {
                    let values = hex(&[s.volume, s.min_distance, s.max_distance]);
                    format!("animated {} {} {values} {:08x}", s.sample, s.object, s.object)
                })
                .collect(),
            _ => (a.reverb.iter())
                .map(|z| format!("reverb {} {}", xyz(z.centre), hex(&[z.radius])))
                .collect(),
        }
    });
}

#[test]
fn camera_files() {
    use cameras::{CameraSpecific, MountingSpecific};
    let or = |x: Option<String>, n: usize| x.unwrap_or_else(|| vec!["-"; n].join(" "));
    let int = |x: i32| format!("{x:08x}");
    check_report(include_str!("data/cameras.txt"), |file| {
        let mut l = Vec::new();
        if file == "CA_VPORT" {
            for set in &cameras::viewports(&files).unwrap()[1..] {
                for shape in set {
                    for (players, views) in shape.iter().enumerate() {
                        l.extend(
                            views[..=players]
                                .iter()
                                .map(|v| format!("{} {}", hex(&v.shape), hex(&v.edges))),
                        );
                    }
                }
            }
            return l;
        }
        for c in cameras::cameras(&files).unwrap() {
            l.push(format!(
                "camera {} {} {} {} {} {} {} {} {} {} {} {}",
                int(c.kind),
                int(c.group),
                c.name,
                int(c.level),
                or(c.fov.map(|x| hex(&[x])), 1),
                or(c.base_on_change.map(int), 1),
                or(c.specific_on_change.map(int), 1),
                or(c.offset.map(xyz), 3),
                or(c.secondary.map(int), 1),
                or(c.subject_visible.map(int), 1),
                or(c.time.map(|x| hex(&[x])), 1),
                or(c.viewport.map(|x| hex(&x)), 4),
            ));
            let mut blocks = ["-".to_string(), "- - - -".to_string()];
            match c.specific {
                CameraSpecific::None => {}
                CameraSpecific::Intro(x) => blocks[0] = hex(&[x]),
                CameraSpecific::LookAhead([a, b]) => blocks[1] = format!("- {} - {}", hex(&[a]), hex(&[b])),
            }
            l.push(format!("type {} {}", blocks[0], blocks[1]));
            for s in [c.shake, c.mounting_shake].into_iter().flatten() {
                l.push(format!("shake {} {}", u8::from(s.on), hex(&s.values)));
            }
            l.push(format!("mounting {}", or(c.mounting_offset.map(xyz), 3)));
            l.extend(
                c.subject_scales
                    .iter()
                    .map(|(n, x)| format!("scale {n} {}", hex(&[*x]))),
            );
            match c.mounting {
                MountingSpecific::None => {}
                MountingSpecific::Bonnet {
                    binding,
                    flags: [a, b, c],
                } => {
                    l.push(format!("block a8 {} {} {} {}", int(binding), int(a), int(b), int(c)));
                }
                MountingSpecific::Chase([a, b, c, d, e]) => {
                    l.push(format!("block ac - {} - {}", hex(&[c, d]), hex(&[b, e, a])))
                }
                MountingSpecific::Intro(x) => l.push(format!("block b0 {}", hex(&[x]))),
                MountingSpecific::LookAhead([a, b, c]) => l.push(format!("block b4 - - {}", hex(&[a, c, b]))),
                MountingSpecific::ReverseChase([a, b]) => l.push(format!("block c4 {}", hex(&[b, a]))),
            }
        }
        l
    });
}

#[test]
fn reward_goals() {
    use rules::Target;
    let show = |t: &Target| match t {
        Target::Current => "current".to_string(),
        Target::Name(n) => n.clone(),
        Target::Number(n) => n.to_string(),
    };
    check_report(include_str!("data/rewards.txt"), |_| {
        let mut l = Vec::new();
        for o in rules::objectives(&files).unwrap() {
            l.push(format!("objective {}", o.name));
            for g in &o.goals {
                let target = g.target.as_ref().map(show);
                // Where the original keeps them: value, second, and whether CHALLENGE_POSITION means the current one.
                let [a, b, c] = match (g.kind, target) {
                    (2, t) => {
                        let t = if t.as_deref() == Some("current") {
                            "current"
                        } else {
                            "1"
                        };
                        [g.value.to_string(), g.second.to_string(), t.to_string()]
                    }
                    (3, Some(t)) => [t, "0".into(), "0".into()],
                    (_, Some(t)) => [g.value.to_string(), t, "0".into()],
                    (_, None) => [g.value.to_string(), g.second.to_string(), "0".into()],
                };
                l.push(format!("goal {} {a} {b} {c}", g.kind));
                for (i, block) in g.rewards.iter().enumerate() {
                    l.extend(
                        block
                            .iter()
                            .map(|r| format!("reward {} {} block {i}", r.kind, show(&r.target))),
                    );
                }
            }
        }
        l
    });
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
