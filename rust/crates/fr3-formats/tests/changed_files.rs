//! Changed copies of the text files: single records with numbers in odd spellings, lines left out, doubled, joined or moved.
//! The port must make of each what the original's loader makes of it, and refuse those at which the original stops
//! (`scripts/reference/probes/formats-content_changed.py`).

mod common;

use common::{files, register, unlike};
use fr3_base::mem::{Image, Loader, Original, differences};
use fr3_formats::data::cars::{self, Databases};
use fr3_formats::data::{Error, Scanner, Tag, Tags, effects, rules, sounds, tracks, vibration};
use std::collections::BTreeMap;

const TEXT: u32 = 0x10000;
const REPORT: u32 = 0x40000;
const SESSION: u32 = 0xd0ff_0000;

/// A field of the original at a fixed place against the port's.
fn at<T: Original>(m: &Loader, at: u32, port: &T) -> Vec<String> {
    differences(port, &m.get(at).unwrap())
}

/// Loads one database from `file` and compares it. `shipped` are the tables of the unchanged files.
fn database(
    m: &Loader,
    path: &str,
    text: &[u8],
    shipped: &(Databases, Vec<tracks::Track>),
) -> Result<Vec<String>, Error> {
    // The files that follow the changed one and need its records are left empty.
    let empty: &[&str] = match path {
        "CARS/BODYDATA" => &["CARS/CARSETUP", "CARS/CARDATA"],
        "TUNING/OTLIMIT" => &[
            "SECONDS", "SKILLS", "AIMOD", "RLMOD", "DRMOD", "DRTIME", "OTMOD", "OT_TIME", "OTSPC1", "OTSPC2",
        ],
        "CARS/CARDATA" => &[],
        _ => &["CARS/CARDATA"],
    };
    let files = |p: &str| {
        let name = p.strip_prefix("DATA/ASCII/")?.strip_suffix(".DAT")?;
        if name == path {
            Some(text.to_vec())
        } else if empty.contains(&name) || name.strip_prefix("TUNING/").is_some_and(|n| empty.contains(&n)) {
            Some(Vec::new())
        } else {
            files(p)
        }
    };
    let cars = || Databases::load(&files);
    let factors = rules::DifficultyFactors::load;
    Ok(match path {
        "CARS/BODYDATA" => unlike(m, 0x594c78, &cars()?.bodies),
        "CARS/BRAKDATA" => unlike(m, 0x594c8c, &cars()?.brakes),
        "ENGSND" => unlike(m, 0x594cb8, &cars()?.sounds),
        "CARS/CTRLDATA" => unlike(m, 0x594cbc, &cars()?.controls),
        "CARS/ENGDATA" => unlike(m, 0x594ce0, &cars()?.engines),
        "CARS/GEARDATA" => unlike(m, 0x594d3c, &cars()?.gearboxes),
        "CARS/TYREDATA" => unlike(m, 0x594d44, &cars()?.tyres),
        "CARS/CARSETUP" => {
            let db = cars()?;
            let mut d = unlike(m, 0x595114, &db.setups);
            d.extend(unlike(m, 0x594c78, &db.bodies));
            d
        }
        "CARS/MATDATA" => unlike(m, 0x594d40, &cars()?.materials),
        "CARS/CARDATA" => unlike(m, 0x594c90, &cars()?.cars),
        "TRACKS" => unlike(m, 0x59522c, &tracks::tracks(&files)?),
        "SURFACE" => {
            let original: Vec<tracks::Surface> = m.array(0x8f9574, 45).unwrap();
            differences(&tracks::surfaces(&files)?, &original)
        }
        "GAMEPLAY/RULES" => unlike(m, 0x594ce4, &rules::rules(&files)?),
        "COMP" => unlike(m, 0x594cb4, &rules::competitions(&files, &shipped.0.cars, &shipped.1)?),
        "TUNING/OTLIMIT" => unlike(m, 0x59525c, &rules::Tunings::load(&files)?.overtake_opponents),
        "TIME/TIME" => {
            let mut t = tracks::tracks(&files)?;
            tracks::read_times(&files, &mut t, factors(&files)?.time_attack)?;
            unlike(m, 0x59522c, &t)
        }
        "VOLUMES" => at(m, 0x8f90f8, &sounds::volumes(&files)?),
        "VIBRATE/PC" => {
            let original: Vec<vibration::Vibration> = m.array(0x8d8c74, 11).unwrap();
            differences(&vibration::vibrations(&files)?, &original)
        }
        "GAMEDATA" => {
            let g = rules::game_data(&files)?;
            let mut d = at(m, SESSION + 0x80 + 0x48, &g.levels);
            let powers = [g.leader_power, g.loser_power, g.min_range, g.max_range];
            d.extend(at(m, SESSION + 0x1a4, &powers));
            d
        }
        "WORLD" => {
            let w = rules::driver_rating(&files)?;
            let mut d = at(m, SESSION + 0x200 + 0x24, &w.scores);
            d.extend(at(m, SESSION + 0x200 + 0x40, &w.level_points));
            d
        }
        _ => {
            let f = factors(&files)?;
            let mut d = at(m, 0x8db6e8 + 8, &f.seconds);
            d.extend(at(m, 0x8db708, &f.skills));
            d.extend(at(m, 0x8db72c, &f.time_attack));
            d
        }
    })
}

/// A .PSE file, or TRK_PART.TPE.
fn effect(m: &Loader, path: &str, text: &[u8]) -> Result<Vec<String>, Error> {
    if path.ends_with(".PSE") {
        let port = effects::Effect::parse(path, text)?;
        // Nothing was kept when the original stopped.
        return Ok(m
            .get(0x899330)
            .map_or(Vec::new(), |original| differences(&port, &original)));
    }
    let port = effects::track_effects(&|_| Some(text.to_vec()))?;
    let count = m.ptr(0x58fed0).unwrap_or(0) as usize;
    let mut d = differences(&(port.len() as i32), &(count as i32));
    for (i, e) in port.iter().enumerate().take(count) {
        let to = 0x897190 + 0xc0 * i as u32;
        d.extend(differences(&e.effect, &m.string(to + 4, 0x40).unwrap()));
        d.extend(differences(&e.group, &m.string(to + 0x44, 0x40).unwrap()));
        d.extend(at(m, to + 0xac, &e.speed));
    }
    Ok(d)
}

/// The scanner's own functions, one letter each (`one` in the probe), on random text.
fn scanner(ops: &str, text: &[u8]) -> Vec<String> {
    let mut s = Scanner::new("", text, Tags::Data);
    let tag = |t: Tag| match t {
        Tag::Name(n) => n.to_string(),
        Tag::End => "END".into(),
        Tag::Word => "UNKNOWN_ALPHA".into(),
        Tag::Number => "UNKNOWN_NUMBER".into(),
    };
    let mut lines = Vec::new();
    for op in ops.chars() {
        let v = match op {
            't' => Ok(tag(s.tag())),
            'p' => Ok(tag(s.peek_tag())),
            'i' => s.int().map(|v| v.to_string()),
            'f' => s.float().map(|v| format!("{:08x}", v.to_bits())),
            'w' => s.word(64),
            'W' => s.word(4),
            _ => s.text(32),
        };
        match v {
            Ok(v) => lines.push(format!("{op} {} @{}", v.replace('\n', "~"), s.position())),
            Err(_) => {
                lines.push("stop".into());
                break;
            }
        }
    }
    lines
}

/// What the port makes of a case and how that differs from the original; the error with which it refuses the file.
fn check(m: &Loader, case: &str, text: &[u8], shipped: &(Databases, Vec<tracks::Track>)) -> Result<Vec<String>, Error> {
    let [part, path, _] = case.split(' ').collect::<Vec<_>>()[..] else {
        panic!("{case}");
    };
    let one = |p: &str| if p == path { Some(text.to_vec()) } else { files(p) };
    let name = path.strip_prefix("DATA/ASCII/").and_then(|p| p.strip_suffix(".DAT"));
    let track = path.rsplit(['/', '.']).nth(1).unwrap_or("");
    let lines = match part {
        "database" => return database(m, name.unwrap(), text, shipped),
        "effects" => return effect(m, path, text),
        "races" => common::races(&one, name.unwrap())?,
        "cameras" => common::camera_file(&one, track)?,
        "rewards" => common::goals(&one, "")?,
        "configs" => common::configuration(&one, track)?,
        "sounds" => common::ambience(&one, name.unwrap())?,
        "lines" => common::line(&one, track)?,
        _ => scanner(path, text),
    };
    let original = match m.ptr(0xffe0) {
        Ok(0) | Err(_) => String::new(),
        Ok(n) => m.bytes(REPORT, n).unwrap().iter().map(|&c| c as char).collect(),
    };
    let original: Vec<&str> = original.split('\n').filter(|l| !l.is_empty()).collect();
    let mut d: Vec<String> = (lines.iter().zip(&original))
        .filter(|(a, b)| a != b)
        .map(|(a, b)| format!("port {a:?}, original {b:?}"))
        .collect();
    if lines.len() != original.len() {
        d.push(format!(
            "{} lines, original {}: {:?}",
            lines.len(),
            original.len(),
            original.last()
        ));
    }
    Ok(d)
}

/// Hands each case to `f` with its memory laid over the databases of the shipped files.
fn cases(file: &[u8], mut f: impl FnMut(&str, &Image)) {
    let base = Image::state(include_bytes!("data/databases.bin"), "start").unwrap();
    let data = fr3_vfs::unpack_fr3_resource(file).unwrap();
    let mut rest = data.strip_prefix(b"FR3MEM1\0").unwrap();
    let mut take = |n: usize| {
        let (a, b) = rest.split_at(n);
        rest = b;
        a
    };
    let number = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
    for _ in 0..number(take(4)) {
        let n = number(take(4));
        let name = std::str::from_utf8(take(n as usize)).unwrap();
        let mut image = base.clone();
        for _ in 0..number(take(4)) {
            let (at, n) = (number(take(4)), number(take(4)));
            image.write(at, take(n as usize));
        }
        f(name, &image);
    }
}

#[test]
fn changed_files_load_as_in_the_original() {
    let shipped = (Databases::load(&files).unwrap(), tracks::tracks(&files).unwrap());
    let file = std::env::var("CHANGED").map_or_else(
        |_| include_bytes!("data/changed.bin").to_vec(),
        |f| std::fs::read(f).unwrap(),
    );
    let mut count = BTreeMap::<String, [usize; 3]>::new();
    let mut wrong = Vec::new();
    cases(&file, |case, image| {
        let mut m = Loader::new(image);
        // Links go to records that were there before; a file's own records are known by their new places.
        register::<cars::BodyKind>(&mut m, 0x594c78);
        register::<cars::BrakeKind>(&mut m, 0x594c8c);
        register::<cars::SoundKind>(&mut m, 0x594cb8);
        register::<cars::ControlKind>(&mut m, 0x594cbc);
        register::<cars::EngineKind>(&mut m, 0x594ce0);
        register::<cars::GearboxKind>(&mut m, 0x594d3c);
        register::<cars::TyreKind>(&mut m, 0x594d44);
        register::<cars::SetupKind>(&mut m, 0x595114);
        register::<rules::CarKind>(&mut m, 0x594c90);
        register::<tracks::TrackKind>(&mut m, 0x59522c);
        let [len, stops] = m.get::<[u32; 2]>(0xfff0).unwrap();
        let text = m.bytes(TEXT, len).unwrap();
        let got = check(&m, case, text, &shipped);
        let words: Vec<&str> = case.split(' ').collect();
        let c = count
            .entry(if words[0] == "database" { words[1] } else { words[0] }.into())
            .or_default();
        c[0] += 1;
        c[1] += usize::from(stops != 0);
        let message = match (got, stops != 0) {
            (Ok(d), false) if d.is_empty() => return,
            (Err(_), true) => return,
            (Ok(d), false) => d[..d.len().min(4)].join("\n  "),
            (Ok(_), true) => "the original stops, the port does not".into(),
            (Err(e), false) => format!("the original loads it, the port stops: {e}"),
        };
        c[2] += 1;
        let text: String = text.iter().map(|&c| c as char).collect();
        wrong.push(format!("{case}:\n  {message}\n{text:?}\n"));
    });
    println!("cases, stopped, wrong: {count:#?}");
    let shown = std::env::var("SHOW").map_or(8, |n| n.parse().unwrap());
    assert!(
        wrong.is_empty(),
        "{} cases differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(shown)].join("\n")
    );
}
