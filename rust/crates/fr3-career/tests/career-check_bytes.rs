//! The save file is raw memory: the original copies each piece as it is (0x4f8aa0) and writes it back as it is (0x40c500). What a file of the right layout
//! holds, whatever it is, comes out again.

mod common;

use fr3_career::Career;
use fr3_career::save::{load, save};

#[test]
fn every_byte_comes_back() {
    let file = common::data("exchange.sav");
    let empty = Career::new(&common::game, 0).unwrap();
    let mut seed = 5u32;
    for round in 0..40 {
        let mut bad = file.clone();
        let mut at = 28;
        while at < file.len() {
            let size = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
            for byte in &mut bad[at + 8..at + 8 + size] {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                // now all, now a few
                if round < 4 || seed >> 24 == 0 {
                    *byte = (seed >> 16) as u8;
                }
            }
            at += 8 + size;
        }
        // the number of the driver: one that does not exist becomes none
        bad[36..40].copy_from_slice(&(round % 4 - 1i32).to_le_bytes());
        let mut c = empty.clone();
        load(&mut c, &bad).unwrap();
        let out = save(&c);
        let wrong: Vec<_> = (28..file.len()).filter(|&i| out[i] != bad[i]).take(8).collect();
        assert!(wrong.is_empty(), "round {round}: {wrong:?}");
    }
}

/// Results that no game stores, and other numbers of challenges and cups, count as in the original's code (`career-check_rating.py`): it takes points from
/// behind its tables, and a reset clears as many results as the numbers say.
#[test]
fn odd_results() {
    let mut c = Career::new(&common::game, 0).unwrap();
    c.current = Some(1);
    let vectors = String::from_utf8(common::data("career-check_rating.txt")).unwrap();
    let mut n = 0;
    for line in vectors.lines() {
        let parts: Vec<&str> = line.split('|').collect();
        let numbers = |i: usize| -> Vec<i32> { parts[i].split_whitespace().map(|w| w.parse().unwrap()).collect() };
        let p = &mut c.profiles[1];
        p.counts = numbers(0).try_into().unwrap();
        p.challenge_results.fill(0);
        for pair in parts[1].split_whitespace() {
            let (car, result) = pair.split_once(':').unwrap();
            p.challenge_results[car.parse::<usize>().unwrap()] = result.parse().unwrap();
        }
        p.cup_results = numbers(2);
        p.update_rating();
        let got = [p.rating_points, p.rating, p.rating_bar(), p.percent_complete()];
        assert_eq!(got[..], numbers(3), "{line}");
        let [car, level, kept] = numbers(4)[..] else {
            panic!("{line}")
        };
        c.store_challenge_result(car as usize, level);
        assert_eq!(c.challenge_result(car as usize), kept, "{line}");
        let [cup, place, kept] = numbers(5)[..] else {
            panic!("{line}")
        };
        // the place that the driver gets in a cup of one round
        c.cups[1].active = 1;
        (c.cups[1].cup, c.cups[1].rounds_raced) = (cup, 1);
        for (entrant, places) in c.cups[1].places.iter_mut().enumerate() {
            let rival = entrant as i32 + i32::from(entrant as i32 >= place);
            places[0] = if entrant == 0 { place } else { rival };
        }
        c.store_cup_result();
        assert_eq!(c.cups[1].place(0), place, "{line}");
        assert_eq!(c.cup_result(cup), kept, "{line}");
        if parts[6].trim() != "- -" {
            let p = &mut c.profiles[1];
            p.challenge_results.fill(1);
            p.cup_results.fill(1);
            c.reset_profile(1);
            let p = &c.profiles[1];
            let left = [&p.challenge_results, &p.cup_results].map(|r| r.iter().sum::<i32>());
            assert_eq!(left[..], numbers(6), "{line}");
        }
        n += 1;
    }
    assert_eq!(n, 120);
}
