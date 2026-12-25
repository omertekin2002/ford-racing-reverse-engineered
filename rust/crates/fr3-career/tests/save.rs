//! The save file against files of the original.

mod common;

use fr3_career::Career;
use fr3_career::save::{LoadError, load, save};

/// Compares two save files; only the address at offset 20 may differ.
fn same(mine: &[u8], golden: &[u8]) {
    assert_eq!(mine.len(), golden.len());
    let differs = |i: &usize| mine[*i] != golden[*i] && !(20..24).contains(i);
    let bad: Vec<usize> = (0..mine.len()).filter(differs).collect();
    assert!(
        bad.is_empty(),
        "{} bytes differ, first at {:?}",
        bad.len(),
        &bad[..bad.len().min(8)]
    );
}

/// A new game with a profile "bob" gives the original's file byte for byte: options, unlocks and 9345 random records.
#[test]
fn new_profile() {
    let mut c = Career::new(&common::game, 0).unwrap();
    c.current = Some(0);
    c.name_profile("bob");
    let golden = common::data("new_profile.sav");
    assert_eq!(golden.len(), 336_457);
    same(&save(&c), &golden);
}

#[test]
fn reads_its_own_and_refuses_others() {
    let golden = common::data("new_profile.sav");
    let mut c = Career::new(&common::game, 0).unwrap();
    assert_eq!(load(&mut c, &golden), Ok(()));
    assert_eq!(c.current, Some(0));
    assert_eq!(c.profile().unwrap().name.to_string(), "bob");
    same(&save(&c), &golden);
    let mut other = golden.clone();
    other[24] ^= 1;
    assert_eq!(load(&mut c, &other), Err(LoadError::WrongLayout));
    assert_eq!(load(&mut c, &[]), Err(LoadError::Unreadable));
    assert_eq!(load(&mut c, &golden[..20]), Err(LoadError::WrongLayout));
}

/// Inserting times gives the same tables as 0x5327d0, down to the letters left over from older names.
#[test]
fn records() {
    use fr3_career::records::RecordTable;
    let golden = String::from_utf8(common::data("records.txt")).unwrap();
    for line in golden.lines() {
        let (ops, table) = line.split_once('|').unwrap();
        let mut t = RecordTable::new(1);
        for op in ops.split(' ') {
            let f: Vec<&str> = op.split(',').collect();
            let number = |i: usize| f[i].parse::<i32>().unwrap();
            let inserted = t.insert(0, number(0) as usize, number(1), number(2), &f[3].replace('_', " "));
            assert_eq!(i32::from(inserted), number(4), "{line}");
        }
        let mut mine = String::new();
        for r in t.places[1..].as_flattened() {
            let mut b = vec![u8::from(r.used), u8::from(r.player), u8::from(r.new), 0xdd];
            b.extend(r.time.to_le_bytes());
            b.extend(r.car.to_le_bytes());
            b.extend(r.name.0.iter().flat_map(|u| u.to_le_bytes()));
            mine.extend(b.iter().map(|x| format!("{x:02x}")));
        }
        assert_eq!(mine, table);
    }
}

/// Splits a file into its chunks: position and length of their contents.
fn chunks(file: &[u8]) -> Vec<(usize, usize)> {
    let mut at = 28;
    let mut out = Vec::new();
    while at < file.len() {
        let size = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
        out.push((at + 8, size));
        at += 8 + size;
    }
    out
}

/// Files with missing, moved, doubled and foreign chunks, cut or too long: the same chunks are read as by 0x4f84a0.
#[test]
fn damaged_files() {
    let a = common::data("new_profile.sav");
    let list = chunks(&a);
    assert_eq!(list.len(), 223);
    // Another file in which one byte of each chunk differs.
    let mut b = a.clone();
    let mark = |k: usize| list[k].0 + if list[k].1 == 100_000 { 104 } else { 0 };
    for k in 0..list.len() {
        b[mark(k)] ^= 1;
    }
    // Two chunks of each profile hold the numbers of cars and cups; the port has no field for them.
    let fixed = |k: usize| (4..211).contains(&k) && matches!((k - 4) % 69, 16 | 17);
    let mut base = Career::new(&common::game, 0).unwrap();
    load(&mut base, &b).unwrap();
    let golden = String::from_utf8(common::data("damaged.txt")).unwrap();
    let mut n = 0;
    for line in golden.lines() {
        let f: Vec<&str> = line.split('|').collect();
        let mut file = a[..28].to_vec();
        for token in f[0].split(' ') {
            if let Some((id, size)) = token.strip_prefix('x').and_then(|t| t.split_once(':')) {
                let size: u32 = size.parse().unwrap();
                file.extend(id.parse::<i32>().unwrap().to_le_bytes());
                file.extend(size.to_le_bytes());
                file.resize(file.len() + size as usize, 0);
            } else {
                let (from, to) = token.split_once('-').unwrap_or((token, token));
                for k in from.parse::<usize>().unwrap()..=to.parse().unwrap() {
                    file.extend(&a[list[k].0 - 8..list[k].0 + list[k].1]);
                }
            }
        }
        file.truncate(f[1].parse().unwrap());
        let mut c = base.clone();
        assert_eq!(load(&mut c, &file).is_ok(), f[2] != "0", "{line}");
        let saved = save(&c);
        let missing: Vec<usize> = (0..list.len()).filter(|&k| saved[mark(k)] != a[mark(k)]).collect();
        let golden = f[3].split(' ').filter_map(|k| k.parse().ok());
        let golden: Vec<usize> = golden.filter(|&k| !fixed(k)).collect();
        assert_eq!(missing, golden, "{line}");
        n += 1;
    }
    assert_eq!(n, 150);
}

/// Files of one session of the live original, started with a save written by the port (`career-profile_live.py`): its own
/// SAVE GAME, the autosave after a lap record on END RACE, the autosave after a slot was overwritten with a new profile.
#[test]
fn a_session_of_the_original() {
    let saved = common::data("exchange.sav");
    let mut c = Career::new(&common::game, 0).unwrap();
    load(&mut c, &saved).unwrap();
    same(&save(&c), &saved);
    let p = c.profile().unwrap();
    assert_eq!((p.name.to_string().as_str(), p.level, p.units), ("Second_1.2", 2, 1));
    assert_eq!(c.cups[1].cup, 6);
    // Row 1 was made with the name "2nd"; seen like this on the leaderboard of the original (`records.png` of the probe).
    let mut row = c.records[1].table(0, 1)[0];
    assert_eq!(c.record_texts(&row).0, "2nd");
    row.car = 9999;
    row.name.set("SEC");
    assert_eq!(c.record_texts(&row), ("SEC".into(), "UNKNOWN CAR"));
    c.profiles[1].high_score_name.set("Second_1.2");
    assert_eq!(c.record_texts(&row).0, "Second_1.2");
    c.profiles[1].high_score_name.set("2nd");
    // 40.0009 s with a COBRA on BAYAF.
    let mut lap = saved.clone();
    let changes = String::from_utf8(common::data("lap_changes.txt")).unwrap();
    for change in changes.lines() {
        let (at, byte) = change.split_once(' ').unwrap();
        lap[at.parse::<usize>().unwrap()] = byte.parse().unwrap();
    }
    c.records[1].clear_new();
    let car = c.content.car_by_name("COBRA").unwrap();
    assert!(c.offer_lap(0, car, 40.0009));
    c.profile_mut().unwrap().help_seen[4] = 1;
    same(&save(&c), &lap);
    // YES to the overwrite question, then the name.
    c.rng = fr3_base::rng::Lcg(2_957_449_968);
    c.reset_profile(1);
    c.name_profile("new");
    assert_eq!(c.rng.0, 2_604_214_890);
    same(&save(&c), &common::data("overwritten.sav"));
}
