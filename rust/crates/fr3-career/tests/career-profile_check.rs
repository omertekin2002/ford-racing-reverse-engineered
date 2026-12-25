//! A second, independent set of comparisons with the live original: other languages and odd language files, split-screen races, mixed classes, restarts.

mod common;

use fr3_base::num::r;
use fr3_base::rng::Lcg;
use fr3_career::Career;
use fr3_career::content::*;
use fr3_career::race_setup::*;
use fr3_career::text::Texts;
use std::fmt::Write;

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

fn dump(t: &Texts) -> String {
    let mut out = String::new();
    for id in 0..t.len() as i32 {
        let text = t.get(id).replace('\n', "\\n");
        writeln!(out, "{id}\t{}\t{text}", t.name(id).unwrap()).unwrap();
    }
    out
}

/// Each shipped language in the place of the English file, and English files with odd lines (`career-profile_languages.py`).
#[test]
fn languages() {
    let golden = String::from_utf8(common::data("career-profile_languages.txt")).unwrap();
    for line in golden.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let files = |path: &str| match (f[0], path) {
            ("odd" | "addon", "LANGUAGE/ADDON_EN.DAT") => {
                (f[0] == "addon").then(|| common::data("career-profile_odd_addon.bin"))
            }
            ("odd", "LANGUAGE/TLATE_EN.DAT") => {
                let mut table = common::game(path).unwrap();
                table.extend(common::data("career-profile_odd_tlate.bin"));
                Some(table)
            }
            ("addon", _) => common::game(path),
            (language, "LANGUAGE/TLATE_EN.DAT") => common::game(&format!("LANGUAGE/TLATE_{language}.DAT")),
            _ => common::game(path),
        };
        let c = fr3_career::content::Content::load(&files, 0).unwrap();
        let mine = dump(&c.texts);
        assert_eq!(c.texts.len().to_string(), f[1], "{}", f[0]);
        assert_eq!(format!("{:016x}", fnv(&mine)), f[2], "{}", f[0]);
    }
}

/// What the mode's init makes of [`Race::targets`]: the numbers that the probe reads.
fn numbers(race: &Race, gates: i32) -> Vec<u32> {
    let t = &race.targets;
    match race.mode {
        4 => vec![t[0].to_bits(), t[1].to_bits(), t[2].to_bits(), t[3] as u32],
        6 => vec![t[0].to_bits()],
        // 0x4f3630
        7 => vec![(r(t[0]) * [1.5f32, 1.4, 1.2][race.level as usize - 1]).s().to_bits()],
        // 0x4f5e50
        9 => {
            let time = r(t[3]) * t[0] - r(gates as f32) * t[1] - r((gates / 5) as f32) * t[2];
            let mut v: Vec<u32> = t[..3].iter().map(|x| x.to_bits()).collect();
            v.push((time * t[4]).s().to_bits());
            v
        }
        // 0x4f5730
        10 => vec![t[0].to_bits(), t[1].to_bits(), (r(t[2]) * t[0] * t[3]).s().to_bits()],
        11 => vec![t[0].to_bits(), t[1] as u32],
        _ => Vec::new(),
    }
}

/// Races of the live original from known random seeds, before the first tick and after a restart: split screen with cars
/// of different time classes, fields of mixed classes, MIX, MATCH, RELAY, cups and challenges (`career-profile_races.py`).
#[test]
fn races() {
    assert_eq!(compare("career-profile_races.txt"), (47, 1));
}

/// Opponents chosen by leaving RACE_OPTIONS with the keyboard, and the record of a race that was driven to the line
/// (`career-profile_menu.py`).
#[test]
fn from_the_menu() {
    assert_eq!(compare("career-profile_menu.txt"), (5, 1));
}

/// Returns the numbers of races and lap records.
fn compare(file: &str) -> (i32, i32) {
    let golden = String::from_utf8(common::data(file)).unwrap();
    let mut c = Career::new(&common::game, 0).unwrap();
    c.current = Some(0);
    let mut before = Race::default();
    let (mut n, mut laps) = (0, 0);
    for line in golden.lines() {
        let f: Vec<&str> = line.split('|').collect();
        if f[0] == "laps" {
            lap_records(&mut c, &f);
            laps += 1;
            continue;
        }
        let number = |i: usize| f[i].parse::<i32>().unwrap();
        let hex = |i: usize| u32::from_str_radix(f[i], 16).unwrap();
        let flow = match f[2] {
            "split" => Flow::SplitScreen,
            "collection" => Flow::Collection,
            "cup" => Flow::Cup,
            _ => Flow::Challenge,
        };
        let again = f[0].ends_with(" again");
        c.rng = Lcg(f[1].parse().unwrap());
        c.profiles[0].level = number(6);
        let mut race = if again {
            let mut race = before.clone();
            restart(&c, &mut race, flow);
            race
        } else if let Some(cup) = f[0].strip_prefix("cup ") {
            let (cup, round) = cup.split_once(' ').unwrap();
            let (cup, round) = (cup.parse::<usize>().unwrap() - 1, round.parse::<usize>().unwrap() - 1);
            let car = c.content.cups[cup].car;
            let livery = f[11].split(' ').next_back().unwrap().split(':').nth(3).unwrap();
            Race::cup_round(&c.content, cup, round, car, livery.parse().unwrap())
        } else if let Some(file) = f[0].strip_prefix("file ") {
            let text = common::game(&format!("DATA/ASCII/GAMEPLAY/{file}.DAT")).unwrap();
            read_race_file(&c.content, &text).unwrap()
        } else {
            let mut race = Race {
                track: c.content.track_by_name(f[3]).unwrap(),
                mode: number(4),
                laps: number(5),
                ..Race::default()
            };
            for (i, player) in f[13].split(' ').enumerate() {
                let (car, livery) = player.split_once(':').unwrap();
                let car = c.content.car_by_name(car).unwrap();
                race.add_player(i as i32, car, livery.parse().unwrap());
            }
            if let Some((field, count)) = f[14].split_once(':') {
                let field = if field == "1" {
                    FieldType::Mixed
                } else {
                    FieldType::Match
                };
                race.fill_opponents(&c.content, &mut c.rng, count.parse().unwrap(), field);
            } else {
                for car in f[14].split(' ').filter(|n| !n.is_empty()) {
                    race.add(c.content.car_by_name(car).unwrap(), control::AI_ACTIVE, -1, 0);
                }
            }
            race
        };
        if !again {
            prepare(&mut c, &mut race, flow);
        }
        // Two players on the same place touch while the cars settle, and the sound of that draws once more.
        if race.mode < 9 || race.humans() == 1 {
            assert_eq!(c.rng.0.to_string(), f[8], "{line}");
        }
        assert_eq!(c.content.tracks[race.track].name, f[3]);
        assert_eq!((race.mode, race.laps, race.level), (number(4), number(5), number(6)));
        assert_eq!(race.tuning.to_bits(), hex(9), "{line}");
        let length = f32::from_bits(hex(10));
        let row = |e: &Entrant| {
            let name = &c.content.cars[e.car].name;
            let u = (r(e.start[0]) / length).s().to_bits();
            let side = e.start[1].to_bits();
            let cup = if flow == Flow::Cup { e.cup_entrant } else { 0 };
            let (player, control, livery, team, index) = (e.player, e.control, e.livery, e.team, e.grid_index);
            format!("{name}:{player}:{control}:{livery}:{team}:{cup}:{index}:{u:08x}:{side:08x}")
        };
        let list: Vec<String> = race.entrants.iter().map(row).collect();
        assert_eq!(list.join(" "), f[11], "{line}");
        let mine = numbers(&race, number(7))
            .iter()
            .map(|v| format!("{v:08x}"))
            .collect::<Vec<_>>();
        assert_eq!(mine.join(" "), f[12], "{line}");
        before = race;
        n += 1;
    }
    (n, laps)
}

/// Both drivers of a split-screen race enter the table of the profile in use (0x4ec810).
fn lap_records(c: &mut Career, f: &[&str]) {
    let bytes = |t: &str| -> Vec<u8> {
        (0..t.len() / 2)
            .map(|i| u8::from_str_radix(&t[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    };
    let track = c.content.track_by_name(f[1]).unwrap();
    let rows = |c: &Career| {
        let places = &c.records[0].places[track * 8..track * 8 + 8];
        let row = |r: &fr3_career::records::Record| {
            let mut b = vec![u8::from(r.used), u8::from(r.player), u8::from(r.new), 0xdd];
            b.extend(r.time.to_le_bytes());
            b.extend(r.car.to_le_bytes());
            b.extend(r.name.0.iter().flat_map(|u| u.to_le_bytes()));
            b
        };
        places.as_flattened().iter().flat_map(row).collect::<Vec<u8>>()
    };
    for (place, b) in c.records[0].places[track * 8..track * 8 + 8]
        .as_flattened_mut()
        .iter_mut()
        .zip(bytes(f[5]).chunks(20))
    {
        (place.used, place.player, place.new) = (b[0] == 1, b[1] == 1, b[2] == 1);
        place.time = i32::from_le_bytes(b[4..8].try_into().unwrap());
        place.car = i32::from_le_bytes(b[8..12].try_into().unwrap());
        place.name.0 = std::array::from_fn(|i| u16::from_le_bytes([b[12 + 2 * i], b[13 + 2 * i]]));
    }
    assert_eq!(rows(c), bytes(f[5]));
    c.profiles[0].high_score_name.set(f[2]);
    let cars = f.get(7).copied().unwrap_or("VISOS TICKFORD_TS50");
    for (car, lap) in cars.split(' ').zip([f[3], f[4]]) {
        let car = c.content.car_by_name(car).unwrap();
        c.offer_lap(track, car, lap.parse().unwrap());
    }
    assert_eq!(rows(c), bytes(f[6]));
}

/// Start places of a network game by slot, and what may go with what, from the original's code (`career-profile_network.py`).
#[test]
fn network_grid_and_limits() {
    let golden = String::from_utf8(common::data("career-profile_network.txt")).unwrap();
    let mut c = Career::new(&common::game, 0).unwrap();
    let mut length = 0.0;
    let mut counts = [0; 3];
    for line in golden.lines() {
        let f: Vec<&str> = line.split('|').collect();
        let head: Vec<&str> = f[0].split(' ').collect();
        let number = |i: usize| head[i].parse::<i32>().unwrap();
        let bits = |t: &str| t.split(' ').map(|b| b == "1").collect::<Vec<_>>();
        match head[0] {
            "length" => length = f32::from_bits(u32::from_str_radix(head[1], 16).unwrap()),
            "grid" => {
                let mut race = Race {
                    track: c
                        .content
                        .track_by_name(if head[2] == "1" { "BAYAF" } else { "JAPBF" })
                        .unwrap(),
                    mode: number(1),
                    laps: 3,
                    ..Race::default()
                };
                for (i, slot) in f[1].split(' ').enumerate() {
                    let own = i as i32 == number(3);
                    let control = if own { control::PLAYER_ACTIVE } else { control::NETWORK };
                    let e = race.add(0, control, if own { 0 } else { -1 }, 0);
                    (e.livery, e.net_slot) = (1, Some(slot.parse().unwrap()));
                }
                prepare(&mut c, &mut race, Flow::Network);
                let row = |e: &Entrant| {
                    let u = (r(e.start[0]) / length).s().to_bits();
                    let side = e.start[1].to_bits();
                    format!("{}:{}:{u:08x}:{side:08x}", e.net_slot.unwrap(), e.grid_index)
                };
                let mine: Vec<String> = race.entrants.iter().map(row).collect();
                assert_eq!(mine.join(" "), f[2], "{line}");
                counts[0] += 1;
            }
            "class" => {
                let class = number(1);
                if head[2] != "-" {
                    assert_eq!(class_info(class).speech, number(2));
                }
                let at: Vec<bool> = (1..=6).map(|l| class_allowed_at(class, l)).collect();
                let modes: Vec<bool> = (1..=11).map(|m| class_allowed_in(class, m)).collect();
                assert_eq!((at, modes), (bits(f[1]), bits(f[2])));
                counts[1] += 1;
            }
            _ => {
                assert_eq!(location_info(number(1)).1, number(2));
                counts[2] += 1;
            }
        }
    }
    assert_eq!(counts, [60, 7, 6]);
}

/// Overwriting a slot lets its goals give their rewards again, all but those of a new profile (0x499ab0, 0x4994e0), and
/// leaves the other slots alone.
#[test]
fn goals_after_a_reset() {
    let mut c = Career::new(&common::game, 0).unwrap();
    // The done bits of the running original with a new game: the first goal of the file is INITIALISATION.
    let kinds = c.content.objectives.iter().flat_map(|o| o.goals.iter().map(|g| g.kind));
    let done: Vec<u8> = kinds.map(|k| if k == 7 { 7 } else { 0 }).collect();
    assert_eq!((c.goals_done.0.len(), c.goals_done.0[0]), (50, 7));
    assert_eq!(c.goals_done.0, done);
    c.goals_done.0.fill(7);
    c.reset_profile(1);
    assert!(c.goals_done.0.iter().zip(&done).all(|(b, d)| *b == 5 | (d & 2)));
}
