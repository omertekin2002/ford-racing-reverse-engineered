//! Careers played through the original's own gameflow functions (`career-progression_vectors.py`): cups, challenges,
//! rewards, rating, cheat and orders. Every step compares the whole progress of the profile.

mod common;

use fr3_base::rng::Lcg;
use fr3_career::Career;
use fr3_career::challenge::*;
use fr3_career::cheat::{Arrow, Cheat};
use fr3_career::content::{GoalRule, Objective};
use fr3_career::cup::{CupProgress, Finisher, points_for};
use fr3_career::details::{HelpPage, cabinet, trophy_info};
use fr3_career::race_setup::{Flow, Race};
use fr3_career::rating::{self, Kind, row_shares};
use fr3_career::rewards::{Chain, Current, Goal, GoalsDone, Reward, Step, grant};
use fr3_career::unlock::Item;
use std::collections::BTreeMap;

fn numbers(s: &str) -> Vec<i32> {
    s.split([' ', ','])
        .filter(|w| !w.is_empty())
        .map(|w| w.parse().unwrap_or_else(|_| panic!("{s}")))
        .collect()
}

fn join<T: ToString>(items: impl IntoIterator<Item = T>, by: &str) -> String {
    items.into_iter().map(|i| i.to_string()).collect::<Vec<_>>().join(by)
}

/// Bits of the slot as one hexadecimal number.
fn packed(bytes: &[u8], slot: usize) -> String {
    let nibbles = bytes.chunks(4).map(|c| {
        let n = c.iter().enumerate().map(|(i, b)| u32::from(b >> slot & 1) << i).sum();
        char::from_digit(n, 16).unwrap()
    });
    let text: String = nibbles.collect::<Vec<_>>().into_iter().rev().collect();
    let text = text.trim_start_matches('0');
    if text.is_empty() { "0".into() } else { text.into() }
}

/// The parts of the state, written as in the file.
fn state(c: &Career, slot: usize) -> BTreeMap<String, String> {
    let p = &c.profiles[slot];
    let cup = &c.cups[slot];
    let mut s = BTreeMap::new();
    let mut put = |k: &str, v: String| {
        s.insert(k.to_owned(), v);
    };
    put(
        "cup",
        if cup.active != 0 {
            let head = [1, cup.car, cup.cup, cup.rounds_raced, cup.livery];
            join(head.iter().chain(cup.places.iter().flatten()), ",")
        } else {
            "-".into()
        },
    );
    let results = &p.challenge_results;
    let some = results.iter().enumerate().filter(|&(_, &r)| r != 0);
    put(
        "challenges",
        if results.iter().all(|r| *r == results[0]) {
            format!("all,{}", results[0])
        } else {
            join(some.map(|(i, r)| format!("{i}:{r}")), ",")
        },
    );
    put("cups", join(&p.cup_results[1..], ","));
    put("rating", format!("{},{}", p.rating_points, p.rating));
    put("level", p.level.to_string());
    put("help", join(&p.help_seen[1..], ","));
    put("done", packed(&c.goals_done.0, slot));
    put("changed", u8::from(c.changed).to_string());
    for (t, list) in c.unlocks.lists.iter().enumerate().skip(1) {
        put(&format!("open{t}"), packed(list, slot));
    }
    s
}

fn race_text(race: &Race) -> String {
    let row = |e: &fr3_career::race_setup::Entrant| format!("{}:{}:{}", e.car, e.livery, e.player);
    let entrants = join(race.entrants.iter().map(row), " ");
    format!("{} {} {} {} {entrants}", race.track, race.mode, race.laps, race.level)
}

/// Goal lists of the probe: objectives by `&`; goals `type,v,v,v,rows/rows`, then `;` and rewards `kind:item`.
fn own_goals(text: &str) -> Vec<Objective> {
    let rows = |s: &str| {
        s.split('.')
            .filter(|w| !w.is_empty())
            .map(|w| w.parse().unwrap())
            .collect()
    };
    let goal = |s: &str| {
        let f: Vec<&str> = s.split(',').collect();
        let v = |i: usize| f[i].parse::<i32>().unwrap();
        GoalRule {
            kind: v(0),
            values: [v(1), v(2), v(3)],
            blocks: f[4].split('/').map(rows).collect(),
        }
    };
    let reward = |s: &str| {
        let (kind, item) = s.split_once(':').unwrap();
        (Item::from_number(kind.parse().unwrap()).unwrap(), item.parse().ok())
    };
    let objective = |s: &str| {
        let (goals, rewards) = s.split_once(';').unwrap();
        Objective {
            name: String::new(),
            goals: goals.split(' ').map(goal).collect(),
            rewards: rewards.split(' ').map(reward).collect(),
        }
    };
    text.split('&').map(objective).collect()
}

/// Runs the chain; the choices between two alternatives come from the file.
fn run_chain(chain: &mut Chain, c: &mut Career, current: &Current, expected: &str) -> String {
    let item = |r: Option<Reward>| r.map_or("-".into(), |r| format!("{}:{}", r.kind as i32, r.index));
    let mut out = Vec::new();
    let mut words = expected.split(' ');
    loop {
        let expected = words.next().unwrap_or_default();
        match chain.step(c, current) {
            Step::Wait => out.push(".".to_owned()),
            Step::Show(a, b) => {
                let mut shown = format!("{}+{}", item(a), item(b));
                if let Some((_, choice)) = expected.split_once('/') {
                    chain.choose(choice.parse().unwrap());
                    shown += &format!("/{choice}");
                }
                out.push(shown);
            }
            Step::Status => out.push(". >18".to_owned()),
            Step::End => out.push(". >5".to_owned()),
        }
        if out.last().is_some_and(|w| w.contains('>')) {
            return out.join(" ");
        }
    }
}

/// Plays a file of the probe and compares the state after each step. Gives the number of steps by name.
fn play(file: &str) -> BTreeMap<String, i32> {
    let text = String::from_utf8(common::data(file)).unwrap();
    let mut fresh = Career::new(&common::game, 0).unwrap();
    // Without a slot in the first line, the states of all three profiles are compared.
    let mut slot = 1;
    let mut all = true;
    fresh.current = Some(slot);
    let mut c = fresh.clone();
    let mut current = Current::default();
    let mut expected = BTreeMap::new();
    let lines: Vec<&str> = text.lines().collect();
    let (mut car, mut won, mut table, mut chain) = (0, false, false, None);
    let mut steps = BTreeMap::new();
    let mut shown = BTreeMap::new();
    for (n, line) in lines.iter().enumerate() {
        let f: Vec<&str> = line.split('|').collect();
        let (name, rest) = f[0].split_once(' ').unwrap_or((f[0], ""));
        *steps.entry(name.to_owned()).or_insert(0) += 1;
        let result = match name {
            "current" => {
                let v = numbers(rest);
                (current.mode, current.track) = (v[0], v[1] as usize);
                continue;
            }
            "slot" => {
                (slot, all) = (rest.parse().unwrap(), false);
                continue;
            }
            "new" => {
                c = fresh.clone();
                c.current = Some(slot);
                c.rng = Lcg(1);
                c.reset_profile(slot);
                expected.clear();
                (current.car, current.cup) = (c.content.challenges()[0], 0);
                String::new()
            }
            "goals" => {
                c.content.objectives = own_goals(rest);
                let goals = c.content.objectives.iter().map(|o| o.goals.len()).sum();
                c.goals_done = GoalsDone(vec![0; goals]);
                String::new()
            }
            "set" => {
                let v = numbers(rest);
                let kind = Item::from_number(v[0]).unwrap();
                c.unlocks.set(slot, kind, v[1] as usize, v[2] == 1);
                continue;
            }
            "start" => String::new(),
            "random" => {
                c = fresh.clone();
                expected.clear();
                slot = random_state(&mut c, rest.parse().unwrap());
                String::new()
            }
            "select" => {
                current.cup = numbers(rest)[0];
                continue;
            }
            "use" => {
                slot = rest.parse().unwrap();
                c.current = Some(slot);
                c.mark_done_choices();
                String::new()
            }
            "reset" => {
                c.reset_profile(rest.parse().unwrap());
                String::new()
            }
            "grant" => {
                let v = numbers(rest);
                current.car = v[0] as usize;
                let goal = match v[1] {
                    1 => Goal::ChallengeCount(v[2]),
                    2 => Goal::ChallengePosition(v[2], v[3], v[4]),
                    3 => Goal::ChallengeTheme(v[2], v[3], v[4]),
                    4 => Goal::CompetitionPosition(v[2], v[3]),
                    5 => Goal::RoundPosition(v[2], v[3]),
                    6 => Goal::CupAndTokenCount(v[2], v[3]),
                    7 => Goal::Initialisation,
                    8 => Goal::ShieldCount(v[2]),
                    _ => Goal::TokenCount(v[2]),
                };
                grant(&mut c, &current, goal, v[5] as usize);
                String::new()
            }
            "results" => {
                c.results_seen(match rest {
                    "1 0" => Flow::Quick,
                    "3 0" => Flow::SplitScreen,
                    _ => Flow::Collection,
                });
                String::new()
            }
            "network" => {
                c.results_seen(Flow::Network);
                c.network_result(numbers(rest)[0]);
                let p = &c.profiles[slot];
                format!("{} {}", join(p.online_places, " "), p.online_points)
            }
            "numbers" => {
                let p = &c.profiles[slot];
                format!("{} {}", p.rating_bar(), p.percent_complete())
            }
            "theme" => {
                let (all, won) = c.theme_progress(numbers(rest)[0]);
                format!("{all} {won} {}", join((1..4).map(|r| c.challenges_won(r)), " "))
            }
            "last" => {
                (current.car, current.single_type) = (c.cups[slot].car as usize, 1);
                String::new()
            }
            "cheat" => {
                c.unlock_everything();
                String::new()
            }
            "choices" => {
                c.mark_done_choices();
                String::new()
            }
            "challenge" => {
                let v = numbers(rest);
                (car, won, table) = (v[0] as usize, v[2] == 1, v[3] == 1);
                (current.car, current.single_type) = (car, 2);
                c.profiles[slot].level = v[1];
                String::new()
            }
            "page" => {
                let k = numbers(rest)[0];
                current.cup = k;
                let texts = &c.content.texts;
                let status = format!("{} : {}", texts.get(0x2db), texts.get(c.cup_status(k).text()));
                let asked = u8::from(c.cup_lost_by(k).is_some());
                format!("{asked} {status} # {}", c.cup_rewards_text(k).replace('\n', "\\"))
            }
            "choose" => {
                current.cup = numbers(rest)[0];
                race_text(&c.choose_cup(current.cup).unwrap())
            }
            "retire" => race_text(&c.retire_cup().unwrap()),
            "round" => race_text(&c.cup_round().unwrap()),
            "car" => {
                let v = numbers(rest);
                c.choose_cup_car(v[0] as usize, v[1] as u8);
                String::new()
            }
            "places" => {
                // The round itself was stored when RACE_RESULTS closed, one line before.
                let mut cars = finishers(rest);
                let before = c.cups[slot].clone();
                c.record_cup_round(&mut cars, rest.ends_with('1'));
                assert_eq!(c.cups[slot], before);
                cars.sort_by_key(|c| c.entrant);
                let table = c.cups[slot].round_table();
                for (i, &(entrant, points)) in table.iter().enumerate() {
                    assert_eq!(cars[entrant].position, i as i32 + 1);
                    assert_eq!(points, points_for(i as i32 + 1));
                }
                join(cars.iter().map(|c| c.position), " ")
            }
            "standings" => {
                let table = c.cups[slot].standings();
                for (i, &(entrant, _)) in table.iter().enumerate() {
                    assert_eq!(c.cups[slot].place(entrant), i as i32 + 1);
                }
                join(table.iter().map(|(e, p)| format!("{e}:{p}")), " ")
            }
            "rating" => {
                let award = match current.single_type {
                    2 => c.award_challenge(car),
                    _ => c.award_cup(),
                };
                let award = award.unwrap();
                format!("{} {} {}", award.rating, award.bar, join(award.lit.map(u8::from), ""))
            }
            "chain" => {
                let result = run_chain(chain.as_mut().unwrap(), &mut c, &current, f[1]);
                for item in result.split(' ').filter(|w| w.contains('+')) {
                    let kind = item.split(':').next().unwrap().to_owned();
                    *shown.entry(kind).or_insert(0) += 1;
                }
                result
            }
            // The gameflow of a closed module, as far as it touches the career.
            "close" => match (rest, current.single_type) {
                ("3a", _) if lines.get(n + 1).is_some_and(|l| l.starts_with("places ")) => {
                    current.single_type = 1;
                    let next = lines[n + 1];
                    let next = next.split('|').next().unwrap().strip_prefix("places ").unwrap();
                    c.record_cup_round(&mut finishers(next), next.ends_with('1'));
                    c.results_seen(Flow::Cup);
                    "18:44".to_owned()
                }
                ("44", _) => {
                    chain = Some(Chain::round(&c));
                    "4".to_owned()
                }
                ("48", _) if c.cup_is_better() => "18:a".to_owned(),
                ("48", _) => {
                    c.store_cup_result();
                    chain = Some(Chain::competition(&c));
                    "3".to_owned()
                }
                ("a", 1) => {
                    chain = Some(Chain::competition(&c));
                    "3".to_owned()
                }
                ("a", _) => {
                    chain = Some(Chain::challenge(won, c.profiles[slot].level));
                    "2".to_owned()
                }
                ("3a" | "16", 2) => {
                    let results = rest == "3a";
                    if results {
                        c.results_seen(Flow::Challenge);
                    }
                    if results && table {
                        "18:16".to_owned()
                    } else if c.challenge_is_better(car, won) {
                        "18:a".to_owned()
                    } else {
                        c.finish_challenge(car, won);
                        chain = Some(Chain::challenge(won, c.profiles[slot].level));
                        "2".to_owned()
                    }
                }
                _ => panic!("{line}"),
            },
            _ => panic!("{line}"),
        };
        if matches!(name, "choose" | "round" | "retire") {
            current.car = c.cups[slot].car as usize;
            // The race lists the participants from the last one added.
            let race = c.cup_round().unwrap();
            for (i, e) in race.entrants.iter().rev().enumerate() {
                assert_eq!(c.cups[slot].entrant_car(&c.content, i), Some(e.car));
            }
        }
        assert_eq!(result, f[1], "line {}: {line}", n + 1);
        for part in f[2].split(' ').filter(|p| !p.is_empty()) {
            let (k, v) = part.split_once('=').unwrap();
            expected.insert(k.to_owned(), v.to_owned());
        }
        let now: BTreeMap<_, _> = if all {
            let of = |s: usize| state(&c, s).into_iter().map(move |(k, v)| (format!("{s}.{k}"), v));
            (0..3).flat_map(of).collect()
        } else {
            state(&c, slot)
        };
        for (name, value) in &expected {
            assert_eq!(now.get(name), Some(value), "{name} in line {}: {}", n + 1, f[0]);
        }
        assert_eq!(now.len(), expected.len());
    }
    println!("{steps:?} shown {shown:?}");
    steps
}

/// The generator of the probe's random states.
struct Gen(u64);

impl Gen {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

/// `random_state` of the probe: all three profiles; gives the one in use.
fn random_state(c: &mut Career, seed: u64) -> usize {
    let mut g = Gen(seed);
    let challenges = c.content.challenges();
    for slot in 0..3 {
        c.current = Some(slot);
        for number in 1..=12 {
            let kind = Item::from_number(number).unwrap();
            let density = [0, 1, 5, 9, 10][g.below(5)];
            for i in 0..c.unlocks.size(kind) {
                c.unlocks.set(slot, kind, i, g.below(10) < density);
            }
        }
        let density = [0, 0, 3][g.below(3)];
        let kinds = c.content.objectives.iter().flat_map(|o| o.goals.iter().map(|g| g.kind));
        for (done, kind) in c.goals_done.0.iter_mut().zip(kinds) {
            let on = g.below(10) < density || kind == 7; // the goal of a new profile always is
            *done = *done & !(1 << slot) | u8::from(on) << slot;
        }
        let kind = g.below(4);
        for (car, result) in c.profiles[slot].challenge_results.iter_mut().enumerate() {
            *result = match kind {
                0 => 0,
                1 | 3 if !challenges.contains(&car) => 0,
                3 => 3,
                _ => g.below(4) as i32,
            };
        }
        let kind = g.below(3);
        for result in &mut c.profiles[slot].cup_results[1..] {
            *result = if kind < 2 { kind } else { g.below(7) } as i32;
        }
        if g.below(3) != 0 {
            c.update_rating();
        } else {
            c.profiles[slot].rating_points = g.below(900) as i32;
            c.profiles[slot].rating = 1 + g.below(6) as i32;
        }
        c.profiles[slot].level = 1 + g.below(3) as i32;
        for help in &mut c.profiles[slot].help_seen[1..] {
            *help = g.below(2) as i32;
        }
        c.cups[slot] = CupProgress {
            car: -1,
            ..CupProgress::default()
        };
        if g.below(4) != 0 {
            let (cup, car) = (g.below(14), g.below(148));
            let liveries = &c.content.cars[car].liveries;
            let livery = liveries[g.below(liveries.len())].letter;
            let raced = g.below(c.content.cups[cup].rounds.len() + 1);
            let mut places = [[0; 6]; 6];
            for round in 0..raced {
                let mut order = [1, 2, 3, 4, 5, 6];
                for i in (1..6).rev() {
                    order.swap(i, g.below(i + 1));
                }
                for (row, place) in places.iter_mut().zip(order) {
                    row[round] = place;
                }
            }
            c.cups[slot] = CupProgress {
                active: 1,
                car: car as i32,
                cup: cup as i32 + 1,
                rounds_raced: raced as i32,
                livery: i32::from(livery),
                places,
            };
        }
    }
    c.changed = g.below(2) == 1;
    let slot = g.below(3);
    c.current = Some(slot);
    slot
}

/// Whole careers from a new profile, a third of them with random goal lists.
#[test]
fn careers() {
    let steps = play("career-progression_runs.txt");
    assert!(steps["chain"] > 1000 && steps["close"] > 2000 && steps["goals"] >= 10);
}

/// The running original (`progression_check.py last`): cup 14 with five rounds raced, END RACE in the sixth. The player was
/// last on the grid and stays sixth, second in the end: rating screen, then the trophy of the competitions and nothing else.
#[test]
fn live_cup_14() {
    let mut c = Career::new(&common::game, 0).unwrap();
    c.current = Some(0);
    c.choose_cup(14).unwrap();
    let car = c.cups[0].car as usize;
    c.cups[0].rounds_raced = 5;
    for (entrant, place) in [2, 1, 3, 4, 5, 6].into_iter().enumerate() {
        c.cups[0].places[entrant][..5].fill(place);
    }
    let round = c.cup_round().unwrap();
    assert_eq!((round.mode, round.laps, round.level), (1, 4, 3));
    // The rivals crossed the line in the order of the file.
    let mut cars = finishers("0:6 1:1 2:2 3:3 4:4 5:5");
    c.record_cup_round(&mut cars, false);
    let current = Current {
        car,
        cup: 14,
        mode: 1,
        track: round.track,
        single_type: 1,
    };
    assert_eq!(run_chain(&mut Chain::round(&c), &mut c, &current, ""), ". >18");
    assert_eq!(
        c.cups[0].standings(),
        [(1, 60), (0, 30), (2, 26), (3, 14), (4, 7), (5, 1)]
    );
    assert!(!c.cup_rounds_left() && c.cup_is_better());
    c.award_cup();
    assert_eq!(state(&c, 0)["rating"], "6,1");
    let shown = run_chain(&mut Chain::competition(&c), &mut c, &current, "");
    let shown: Vec<&str> = shown.split(' ').filter(|w| w.contains('+')).collect();
    assert_eq!(shown, ["12:3+-"]);
    assert_eq!(c.cup_status(14).text(), 0x490);
}

/// Random states of all three profiles, a few steps from each; the other profiles must stay as they are.
#[test]
fn random_states() {
    let steps = play("career-progression_states.txt");
    assert!(steps["random"] >= 300 && steps["grant"] > 100 && steps["last"] > 20 && steps["use"] > 100);
}

/// `entrant:position` of each car, then whether the player finished.
fn finishers(text: &str) -> Vec<Finisher> {
    let car = |w: &str| {
        let (entrant, position) = w.split_once(':')?;
        let entrant = entrant.parse().ok()?;
        Some(Finisher {
            entrant,
            human: entrant == 0,
            position: position.parse().ok()?,
        })
    };
    text.split(' ').filter_map(car).collect()
}

#[test]
fn tables() {
    const SLOT: usize = 1;
    let text = String::from_utf8(common::data("career-progression_tables.txt")).unwrap();
    let mut c = Career::new(&common::game, 0).unwrap();
    c.current = Some(SLOT);
    let stats = c.statistics();
    assert_eq!((stats.percent, stats.rating), (0, 0x15c));
    for line in text.lines() {
        let (name, rest) = line.split_once(' ').unwrap();
        let f: Vec<&str> = rest.split(' ').collect();
        let v = |i: usize| f[i].parse::<i32>().unwrap();
        let p = &mut c.profiles[SLOT];
        match name {
            "points" => {
                (p.rating_points, p.rating) = (v(0), rating::rating_of(v(0)));
                let all = [p.rating_points, p.rating, p.rating_bar(), p.percent_complete()];
                assert_eq!(join(all, " "), rest);
            }
            "points0" => {
                (p.rating_points, p.rating) = (0, 0);
                assert_eq!([p.rating_bar(), p.percent_complete()], [v(0), v(1)]);
            }
            "shares" => {
                let kind = if f[0] == "cup" { Kind::Cup } else { Kind::Challenge };
                let shares = row_shares(kind, v(1)).unwrap().map(|s| format!("{:x}", s.to_bits()));
                assert_eq!(shares[..], f[2..], "{line}");
            }
            "rating" => {
                assert_eq!(rating::text(v(0)), v(1));
                assert_eq!(rating::speech(v(0)), f[2].parse().ok());
            }
            "theme_order" => assert_eq!(THEMES_ON_SCREEN[v(0) as usize - 1], v(1)),
            "theme" => {
                assert_eq!(theme_info(v(0)), (v(1), v(2)));
                assert_eq!(shield_model(v(0)), f[3]);
                assert_eq!(join(cars_of_theme(&c.content, v(0)), " "), f[4..].join(" "));
            }
            "tokens" => assert_eq!(join(cabinet(&c.content, Item::Token), " "), rest),
            "shields" => assert_eq!(join(cabinet(&c.content, Item::Shield), " "), rest),
            "trophies" => assert_eq!(join(cabinet(&c.content, Item::Trophy), " "), rest),
            "trophy_text" => assert_eq!(trophy_info(v(0) as usize).0, v(1)),
            "help" => {
                use HelpPage::*;
                let page = [Challenge, Collection, Competition, SplitScreen][v(0) as usize - 1];
                assert_eq!((page as i32, page.info()), (v(0), (v(1), v(2))));
            }
            "trophy" => assert_eq!(trophy_info(v(0) as usize).1, f[1]),
            "cup_points" => assert_eq!(join((1..7).map(points_for), " "), rest),
            "count" => {
                let (have, all) = (v(1) as usize, v(2) as usize);
                let (of, unused) = match v(0) {
                    1 => (stats.vehicles, 0),
                    5 => (stats.race_types, 1),
                    11 => (stats.tracks, 0),
                    _ => (stats.trophies, 2),
                };
                assert_eq!(of, [have, all - unused]);
            }
            "cheat" => {
                let mut cheat = Cheat::default();
                let press = |key| {
                    let arrow = match key {
                        'U' => Arrow::Up,
                        'D' => Arrow::Down,
                        'L' => Arrow::Left,
                        'R' => Arrow::Right,
                        'c' => {
                            cheat.end();
                            return '.';
                        }
                        _ => {
                            cheat.begin(key == 'C');
                            return '.';
                        }
                    };
                    if cheat.key(arrow) { '!' } else { '.' }
                };
                assert_eq!(f[0].chars().map(press).collect::<String>(), f[1], "{line}");
            }
            _ => panic!("{line}"),
        }
    }
    let mut tokens = cabinet(&c.content, Item::Token);
    tokens.sort_unstable();
    assert_eq!(tokens, c.content.challenges());
    // 0x49bb9e: the mark of a quick race is the one of split screen.
    assert!(c.needs_help(HelpPage::SplitScreen));
    c.results_seen(Flow::Quick);
    assert!(!c.needs_help(HelpPage::SplitScreen) && c.needs_help(HelpPage::Collection));
}
