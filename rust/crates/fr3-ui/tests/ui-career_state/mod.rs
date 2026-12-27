//! A career and a race as the probes of the career pages write them (`> state` in `ui-career_port.py`, `ui-career_more.py`,
//! `ui-career_live_pages.py` and `ui-career_pictures.py`). The tests of fr3-render use it too.

use fr3_career::Career;
use fr3_career::content::Files;
use fr3_career::rewards::Reward;
use fr3_career::unlock::Item;
use fr3_sim::World;
use fr3_ui::FlowView;
use std::collections::BTreeMap;

pub fn number(s: &str) -> i32 {
    s.parse().unwrap_or_else(|_| panic!("{s}"))
}

fn numbers(s: &str) -> Vec<i32> {
    s.split(',').map(number).collect()
}

pub fn float(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

/// `kind:index`, or `-`.
fn reward(s: &str) -> Option<Reward> {
    let (kind, index) = s.split_once(':')?;
    let kind = Item::from_number(number(kind))?;
    Some(Reward {
        kind,
        index: number(index) as usize,
    })
}

/// The drivers of a network race: `name:place:time/..`, or `-`.
pub fn drivers(s: &str) -> Vec<fr3_ui::NetworkPlace> {
    let driver = |w: &str| {
        let f: Vec<&str> = w.split(':').collect();
        fr3_ui::NetworkPlace {
            name: f[0].replace('_', " "),
            place: number(f[1]),
            time: float(f[2]),
        }
    };
    s.split('/').filter(|w| *w != "-").map(driver).collect()
}

/// The state that a `state` line describes.
#[derive(Clone)]
pub struct State {
    pub career: Career,
    pub flow: FlowView,
    pub world: World,
}

impl State {
    /// The files of the game, and the number of the language.
    pub fn new(game: Files, language: i32) -> Self {
        let image = concat!(env!("CARGO_MANIFEST_DIR"), "/../fr3-sim/tests/data/japbf_racing.bin");
        let image = std::fs::read(image).unwrap();
        Self {
            career: Career::new(game, language).unwrap(),
            flow: FlowView::default(),
            world: World::load(&fr3_base::mem::Image::state(&image, "start").unwrap()).unwrap(),
        }
    }

    /// Reads a line.
    pub fn read(&mut self, line: &str) {
        const SLOT: usize = 1;
        let v: BTreeMap<&str, &str> = line.split(' ').filter_map(|w| w.split_once('=')).collect();
        let int = |k: &str| number(v[k]);
        // `ui-career_more.py` tells the race that runs from the one that was chosen last
        let or = |k: &str, same: &str| v.get(k).map_or_else(|| int(same), |n| number(n));
        let c = &mut self.career;
        c.current = Some(SLOT);
        let p = &mut c.profiles[SLOT];
        p.level = int("level");
        p.help_seen[1..].copy_from_slice(&numbers(v["help"]));
        p.units = int("units");
        let skills: Vec<f32> = v["skills"].split(',').map(float).collect();
        [p.best_drift, p.best_wheelspin, p.best_air] = skills.try_into().unwrap();
        let name = v["name"].replace('_', " ");
        p.name.set(&name);
        p.high_score_name.set(&name);
        p.cup_results[1..].copy_from_slice(&numbers(v["cups"]));
        p.challenge_results.fill(0);
        for w in v["challenges"].split(',') {
            let (i, x) = w.split_once(':').unwrap();
            p.challenge_results[number(i) as usize] = number(x);
        }
        for (row, text) in p.liveries.iter_mut().zip(v["liveries"].split('/')) {
            *row = numbers(text).into_iter().map(|l| l as u8).collect();
        }
        p.update_rating();
        let n = numbers(v["progress"]);
        let cup = &mut c.cups[SLOT];
        cup.active = n[0];
        [cup.car, cup.cup, cup.rounds_raced, cup.livery] = [n[1], n[2], n[3], n[4]];
        for (row, places) in cup.places.iter_mut().zip(n[5..].chunks(6)) {
            row.copy_from_slice(places);
        }
        for t in 1..13 {
            let digits = v[format!("open{t}").as_str()].as_bytes();
            let bit = |i: usize| {
                let digit = digits.len().checked_sub(1 + i / 4).map_or(b'0', |at| digits[at]);
                (digit as char).to_digit(16).unwrap() >> (i % 4) & 1
            };
            for (i, b) in c.unlocks.lists[t].iter_mut().enumerate() {
                *b = *b & !(1 << SLOT) | (bit(i) as u8) << SLOT;
            }
        }
        for row in c.records[SLOT].places.iter_mut().flatten() {
            *row = Default::default();
        }
        for w in v["records"].split(',') {
            let f: Vec<&str> = w.split(':').collect();
            let place = number(f[0]) as usize * 8 + number(f[1]) as usize;
            let row = &mut c.records[SLOT].places[place][number(f[2]) as usize];
            (row.used, row.player, row.new) = (u8::from(f[3] == "1"), u8::from(f[4] == "1"), u8::from(f[5] == "1"));
            row.time = number(f[6]);
            row.car = c.content.cars[number(f[7]) as usize].text;
            row.name.set(&f[8].replace('_', " "));
        }
        let f = &mut self.flow;
        (f.flow, f.single_type) = (int("flow"), int("kind"));
        f.from_back = int("back") == 1;
        f.replay_valid = int("replay") == 1;
        (f.reward, f.other_reward) = (reward(v["reward"]), reward(v["other"]));
        f.race.mode = or("racemode", "mode");
        f.race.track = or("racetrack", "track") as usize;
        f.current.car = int("car") as usize;
        f.current.cup = int("cup");
        f.current.mode = int("mode");
        f.current.track = int("track") as usize;
        f.network = drivers(v["network"]);
        let raw = v["results"].as_bytes();
        let word = |i: usize| {
            let byte = |j: usize| std::str::from_utf8(&raw[8 * i + 2 * j..8 * i + 2 * j + 2]).unwrap();
            i32::from_le_bytes(std::array::from_fn(|j| u8::from_str_radix(byte(j), 16).unwrap()))
        };
        let real = |i: usize| f32::from_bits(word(i) as u32);
        let w = &mut self.world;
        let res = &mut w.flow.results;
        res.won = word(0);
        res.finished = [word(1), word(2)];
        [res.needed, res.done, res.humans] = [word(3), word(4), word(5)];
        [res.gates_hit, res.gates_missed, res.gates_passed, res.combos] = [word(6), word(7), word(8), word(9)];
        res.position = [word(10), word(11)];
        [res.time_left, res.time_limit] = [real(12), real(13)];
        res.best_lap = [real(15), real(16)];
        res.winner = word(18);
        let in_race = int("race") == 1;
        let state = v.get("racestate").map(|n| number(n));
        w.flow.race_state = state.unwrap_or(if in_race { 3 } else { 4 });
        w.clock.replay_mode = if v["playing"] == "1" { 3 } else { 1 };
        let car = w.session.players[0].unwrap();
        let record = w.cars[car.i()].record.unwrap();
        w.db.cars[record.i()].class = c.content.cars[or("racecar", "car") as usize].class;
    }
}
