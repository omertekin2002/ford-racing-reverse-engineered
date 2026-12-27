//! Save files whose layout is right and whose contents are not. The original has no checks behind the hash and mostly crashes on a number of a car
//! or a cup that does not exist (0x527910 makes a pointer of it); the port must go on.

mod common;

use fr3_career::Career;
use fr3_career::cup::Finisher;
use fr3_career::details::HelpPage;
use fr3_career::race_setup::Flow;
use fr3_career::rewards::{Chain, Current, Step};
use fr3_career::save::{load, save};
use fr3_career::unlock::Item;

/// All that the menus and races ask of the career.
fn use_everything(c: &mut Career) {
    let slots = c.current.map_or(0..3, |s| s..s + 1);
    for slot in slots {
        c.current = Some(slot);
        c.mark_done_choices();
        let _ = (
            c.statistics(),
            c.profiles[slot].rating_bar(),
            c.profiles[slot].percent_complete(),
            c.needs_help(HelpPage::Competition),
        );
        for kind in 0..6 {
            c.volume(kind);
        }
        for r in c.records[slot].places.clone().as_flattened().iter().take(200) {
            let _ = c.record_texts(r);
        }
        let _ = c.cup_rounds_left();
        for cup in 1..=14 {
            let _ = (c.cup_status(cup).text(), c.cup_lost_by(cup), c.cup_rewards_text(cup));
        }
        if let Some(now) = c.cup().cloned() {
            let _ = (now.standings(), now.round_table(), now.place(0));
            for entrant in 0..6 {
                let car = now.entrant_car(&c.content, entrant);
                assert!(car.is_none_or(|car| car < c.content.cars.len()));
            }
            // the cup goes on
            c.choose_cup(now.cup.clamp(1, 14));
            c.cup_round();
            let mut cars: Vec<_> = (0..6usize)
                .map(|entrant| Finisher {
                    entrant,
                    human: entrant == 0,
                    position: entrant as i32 + 1,
                })
                .collect();
            c.record_cup_round(&mut cars, true);
            let current = Current {
                cup: now.cup.clamp(1, 14),
                ..Current::default()
            };
            for mut chain in [Chain::round(c), Chain::competition(c), Chain::challenge(true, 3)] {
                for _ in 0..200 {
                    if matches!(chain.step(c, &current), Step::End | Step::Status) {
                        break;
                    }
                }
            }
            let _ = c.cup_is_better();
            c.award_cup();
            c.store_cup_result();
            c.retire_cup();
        }
        for car in c.content.challenges() {
            let _ = (c.challenge_result(car), c.challenge_is_better(car, true));
            c.award_challenge(car);
            c.finish_challenge(car, true);
        }
        c.offer_lap(0, 5, 40.0);
        c.results_seen(Flow::Quick);
        c.update_rating();
        for item in [Item::Car, Item::Token, Item::Trophy] {
            let _ = c.unlocks.count(slot, item);
        }
    }
}

#[test]
fn wrong_numbers() {
    let file = common::data("exchange.sav");
    let mut chunks = Vec::new();
    let mut at = 28;
    while at < file.len() {
        let size = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
        chunks.push((at + 8, size));
        at += 8 + size;
    }
    let empty = Career::new(&common::game, 0).unwrap();
    let mut seed = 1u32;
    let mut below = |n: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 8) as usize % n
    };
    const VALUES: [u32; 10] = [0, 1, 2, 7, 15, 99, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff, 0x7fc0_0000];
    // each chunk alone with each value in all its words, then many at once
    let single = (0..chunks.len())
        .flat_map(|k| VALUES.map(|v| (vec![k], Some(v))))
        .map(Ok);
    let many = (0..300).map(Err::<(Vec<usize>, Option<u32>), i32>);
    for case in single.chain(many) {
        let mut bad = file.clone();
        let mut fill = |k: usize, v: Option<u32>, below: &mut dyn FnMut(usize) -> usize| {
            let (from, size) = chunks[k];
            for i in (from..from + size.min(400)).step_by(4) {
                let v = v.unwrap_or_else(|| VALUES[below(VALUES.len())]);
                let n = (from + size - i).min(4);
                bad[i..i + n].copy_from_slice(&v.to_le_bytes()[..n]);
            }
        };
        match &case {
            Ok((list, v)) => list.iter().for_each(|&k| fill(k, *v, &mut below)),
            Err(_) => {
                for _ in 0..=below(20) {
                    let k = below(chunks.len());
                    let v = (below(2) == 0).then(|| VALUES[below(VALUES.len())]);
                    fill(k, v, &mut below);
                }
            }
        }
        let mut c = empty.clone();
        load(&mut c, &bad).unwrap();
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| use_everything(&mut c)));
        assert!(run.is_ok(), "{case:?}");
        assert_eq!(save(&c).len(), file.len());
    }
}
