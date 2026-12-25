//! Opponents, liveries, grid, race files and mode numbers against the original's code (`career-profile_vectors.py`).

mod common;

use fr3_base::rng::Lcg;
use fr3_career::Career;
use fr3_career::content::Tuning;
use fr3_career::race_setup::*;

fn metres_to_u(start: f32, length: f32) -> f32 {
    (fr3_base::num::r(start) / length).s()
}

/// car:livery:grid:cup entrant:u:lateral of the whole list.
fn grid(race: &Race, length: f32, cup: bool) -> String {
    let row = |e: &Entrant| {
        let u = metres_to_u(e.start[0], length).to_bits() as i32;
        let side = e.start[1].to_bits() as i32;
        let entrant = if cup { e.cup_entrant } else { 0 };
        format!("{}:{}:{}:{entrant}:{u}:{side}", e.car, e.livery, e.grid_index)
    };
    race.entrants.iter().map(row).collect::<Vec<_>>().join(" ")
}

/// Takes the entrant number out of a golden row when the race does not have a cup's six cars.
fn golden_grid(rows: &str, cup: bool) -> String {
    let row = |r: &str| {
        let mut f: Vec<&str> = r.split(':').collect();
        if !cup {
            f[3] = "0";
        }
        f.join(":")
    };
    rows.split(' ').map(row).collect::<Vec<_>>().join(" ")
}

#[test]
fn like_the_original() {
    let golden = String::from_utf8(common::data("setup.txt")).unwrap();
    let mut c = Career::new(&common::game, 0).unwrap();
    let mut length = 0.0;
    let (mut fills, mut files, mut tables) = (0, 0, 0);
    let track = |c: &Career, name| c.content.track_by_name(name).unwrap();
    for line in golden.lines() {
        let f: Vec<&str> = line.split('|').collect();
        let head: Vec<&str> = f[0].split(' ').collect();
        let number = |i: usize| head[i].parse::<i64>().unwrap();
        match head[0] {
            "length" => length = f32::from_bits(u32::from_str_radix(head[1], 16).unwrap()),
            "fill" => {
                let mut race = Race {
                    mode: number(1) as i32,
                    laps: 3,
                    track: track(&c, if number(5) == 1 { "BAYAF" } else { "JAPBF" }),
                    ..Race::default()
                };
                for (i, p) in f[1].split(' ').enumerate() {
                    let (car, livery) = p.split_once(':').unwrap();
                    race.add_player(i as i32, car.parse().unwrap(), livery.parse().unwrap());
                }
                let field = if number(3) == 1 {
                    FieldType::Mixed
                } else {
                    FieldType::Match
                };
                c.rng = Lcg(number(4) as u32);
                race.fill_opponents(&c.content, &mut c.rng, number(2) as i32, field);
                let row = |e: &Entrant| format!("{}:{}:{}:{}:{}", e.car, e.livery, e.player, e.control, e.team);
                let list: Vec<String> = race.entrants.iter().map(row).collect();
                assert_eq!(list.join(" "), f[3], "{line}");
                assert_eq!(c.rng.0.to_string(), f[2], "{line}");
                prepare(&mut c, &mut race, Flow::Quick);
                assert_eq!(c.rng.0.to_string(), f[4], "{line}");
                let cup = race.entrants.len() == 6;
                assert_eq!(grid(&race, length, cup), golden_grid(f[5], cup), "{line}");
                fills += 1;
            }
            "file" => {
                let text = common::game(&format!("DATA/ASCII/GAMEPLAY/{}.DAT", head[1])).unwrap();
                let mut race = read_race_file(&c.content, &text).unwrap();
                let real = race.track;
                race.track = track(&c, "JAPBF");
                c.rng = Lcg(number(2) as u32);
                prepare(&mut c, &mut race, Flow::Quick);
                assert_eq!(c.rng.0.to_string(), f[1], "{line}");
                let cup = race.entrants.len() == 6;
                assert_eq!(grid(&race, length, cup), golden_grid(f[2], cup), "{line}");
                assert!(String::from_utf8_lossy(&text).contains(&c.content.tracks[real].name));
                files += 1;
            }
            _ => {
                use Tuning::*;
                let t = &c.content.tracks[track(&c, head[1])];
                let mut values = f[1].split(' ').map(|v| u32::from_str_radix(v, 16).unwrap());
                let all = [
                    Seconds,
                    Skills,
                    AiMod,
                    RacelineMod,
                    DraftingMod,
                    DraftingTime,
                    OvertakeMod,
                    OvertakeTime,
                    OvertakeStartSpacing,
                    OvertakeRaceSpacing,
                    OvertakeLimit,
                ];
                let classes = || (1..=7).flat_map(|class| (1..=3).map(move |level| (class, level)));
                for table in all {
                    for (class, level) in classes() {
                        let v = c.content.tables.tuning(table, &t.name, class, level).unwrap();
                        assert_eq!(Some(v.to_bits()), values.next(), "{} {table:?} {class} {level}", t.name);
                    }
                }
                for (class, level) in classes() {
                    assert_eq!(Some(t.target(class, level).to_bits()), values.next());
                }
                tables += 1;
            }
        }
    }
    assert_eq!((fills, files, tables), (600, 80, 40));
}

/// The numbers of the modes, and a cup's round.
#[test]
fn targets() {
    let mut c = Career::new(&common::game, 0).unwrap();
    c.current = Some(0);
    c.name_profile("bob");
    let read = |c: &Career, file: &str| {
        let text = common::game(&format!("DATA/ASCII/GAMEPLAY/{file}.DAT")).unwrap();
        read_race_file(&c.content, &text).unwrap()
    };
    // FORD_GT, class 6 with the times of 4, on BAYAF: 80 s on EASY.
    let mut race = read(&c, "TRACK_1");
    prepare(&mut c, &mut race, Flow::Challenge);
    assert_eq!((race.level, race.laps, &race.targets[..]), (1, 3, &[80.0, 0.0][..]));
    assert_eq!(race.entrants[0].start, [-450.0, 0.0]);
    assert_eq!(race.tuning.to_bits(), 0x3ee6_6666);
    // In the collection an own first place in the table of the *time class* is the target.
    let car = race.entrants[0].car;
    assert!(c.records[0].insert(race.track, 4, 65_000, 1, "bob"));
    prepare(&mut c, &mut race, Flow::Collection);
    assert_eq!(race.targets, [65.0, 1.0]);
    assert_eq!(c.content.cars[car].class, 6);
    // The challenge that names a car which does not exist.
    let race = read(&c, "WORK_4");
    assert_eq!(c.content.cars[race.entrants[1].car].name, "POWERSTROKE");
    // Cup 14, round 6.
    let cup = Race::cup_round(&c.content, 13, 5, c.content.cups[13].car, 10);
    let mut race = cup.clone();
    prepare(&mut c, &mut race, Flow::Cup);
    assert_eq!((race.level, race.mode, race.laps), (3, 1, 4));
    let order: Vec<i32> = race.entrants.iter().map(|e| e.cup_entrant).collect();
    assert_eq!(order, [1, 2, 3, 4, 5, 0]);
    assert_eq!(opponent_range(c.content.mode(1), 2, true), [-1, 4]);
    assert_eq!(opponent_range(c.content.mode(1), 1, false), [0, 5]);
}

/// Eleven races that ran in the live game, one of each mode: rivals and players as they were chosen there, everything
/// else as `prepare` makes it (`career-profile_images.py`).
#[test]
fn live_races() {
    let golden = String::from_utf8(common::data("live_races.txt")).unwrap();
    let mut c = Career::new(&common::game, 0).unwrap();
    c.current = Some(0);
    let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
    for line in golden.lines() {
        let f: Vec<&str> = line.split('|').collect();
        let number = |i: usize| f[i].parse::<i32>().unwrap();
        let mut race = Race {
            track: c.content.track_by_name(f[1]).unwrap(),
            mode: number(2),
            laps: number(3),
            ..Race::default()
        };
        // The six-car sort leaves the first added rival on pole; RELAY keeps the order of creation, last one first.
        let mut order: Vec<&str> = f[7].split(' ').rev().collect();
        if race.mode != 8 {
            order[1..].reverse();
        }
        for p in order {
            let p: Vec<&str> = p.split(':').collect();
            let number = |i: usize| p[i].parse::<i32>().unwrap();
            let car = c.content.car_by_name(p[0]).unwrap();
            race.add(car, number(2), number(1), number(4)).livery = number(3) as u8;
        }
        prepare(&mut c, &mut race, Flow::Quick);
        assert_eq!(race.level, number(4));
        assert_eq!(race.tuning.to_bits(), hex(f[5]), "{line}");
        let length = f32::from_bits(hex(f[6]));
        let row = |e: &Entrant| {
            let name = &c.content.cars[e.car].name;
            let u = metres_to_u(e.start[0], length).to_bits();
            let side = e.start[1].to_bits();
            let (player, control, livery, team, index) = (e.player, e.control, e.livery, e.team, e.grid_index);
            format!("{name}:{player}:{control}:{livery}:{team}:{index}:{u:08x}:{side:08x}")
        };
        let list: Vec<String> = race.entrants.iter().map(row).collect();
        assert_eq!(list.join(" "), f[7]);
        for (i, v) in f[8].split(' ').filter(|v| !v.is_empty()).enumerate() {
            if (race.mode, i) == (4, 0) {
                continue; // OVERTAKE's clock already runs in the image.
            }
            let mine = race.targets[i];
            // OVERTAKE keeps its fourth number, the overtakes needed, as an integer.
            let mine = if (race.mode, i) == (4, 3) {
                mine as u32
            } else {
                mine.to_bits()
            };
            assert_eq!(mine, hex(v), "{line}");
        }
    }
    assert_eq!(golden.lines().count(), 11);
}
