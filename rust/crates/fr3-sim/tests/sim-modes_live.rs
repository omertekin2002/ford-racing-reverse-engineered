//! Whole races of the running original (`scripts/reference/probes/sim-modes_live.py`), one and two players: the rules of the port get the laps of the
//! cars in the order in which they were completed, and must decide the same in each tick up to the results.

use fr3_base::mem::{Field, Image};
use fr3_base::r;
use fr3_sim::modes;
use fr3_sim::track::ground::Geometry;
use fr3_sim::world::car::{control, finish};
use fr3_sim::world::modes::mode;
use fr3_sim::world::race::{Results, event, race_state};
use fr3_sim::world::{CarId, Subject, World};
use serde_json::Value;

/// What the rules read and write in a car. Times are bits.
struct Car {
    place: u8,
    boosts: u8,
    lap: u8,
    control: i32,
    finish: i32,
    best: u32,
    time: u32,
    last: u32,
    burn: u32,
    /// Progress at the last lap event.
    line: u32,
}

struct Row {
    cars: Vec<Car>,
    block: Vec<u32>,
}

struct Tick {
    tick: u32,
    before: Vec<Car>,
    after: Row,
    state: i32,
    results: Vec<i32>,
}

struct Race {
    name: String,
    mode: i32,
    laps: i32,
    humans: i32,
    flow: [i32; 2],
    players: [i32; 2],
    updates: Vec<usize>,
    start: Row,
    progress: Vec<u32>,
    intro: u32,
    countdown: u32,
    ticks: Vec<Tick>,
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap()
}

fn list<T>(v: &Value, f: impl Fn(&Value) -> T) -> Vec<T> {
    v.as_array().unwrap().iter().map(f).collect()
}

fn car(v: &Value) -> Car {
    let byte = |k: &str| int(&v[k]) as u8;
    let word = |k: &str| int(&v[k]) as u32;
    Car {
        place: byte("place"),
        boosts: byte("boosts"),
        lap: byte("lap"),
        control: int(&v["control"]) as i32,
        finish: int(&v["finish"]) as i32,
        best: word("best"),
        time: word("time"),
        last: word("last"),
        burn: word("burn"),
        line: word("line"),
    }
}

fn row(v: &Value) -> Row {
    Row {
        cars: list(&v["cars"], car),
        block: list(&v["block"], |x| int(x) as u32),
    }
}

fn race(v: &Value) -> Race {
    let number = |k: &str| int(&v[k]) as i32;
    let pair = |k: &str| [0, 1].map(|i| int(&v[k][i]) as i32);
    let tick = |t: &Value| Tick {
        tick: int(&t["tick"]) as u32,
        before: list(&t["before"], car),
        after: row(&t["after"]),
        state: int(&t["state"]) as i32,
        results: list(&t["results"], |x| int(x) as i32),
    };
    Race {
        name: v["name"].as_str().unwrap().to_owned(),
        mode: number("mode"),
        laps: number("laps"),
        humans: number("humans"),
        flow: pair("flow"),
        players: pair("players"),
        updates: list(&v["updates"], |x| int(x) as usize),
        start: row(&v["start"]),
        progress: list(&v["progress"], |x| int(x) as u32),
        intro: number("intro") as u32,
        countdown: number("countdown") as u32,
        ticks: list(&v["ticks"], tick),
    }
}

/// Six cars of another race; only what the rules read is replaced.
fn world(race: &Race) -> World {
    let file = include_bytes!("data/sim-modes_prerace.bin");
    let mut w = World::load(&Image::state(file, "start").unwrap()).unwrap();
    let n = race.start.cars.len();
    w.directors.clear();
    w.geometry = Geometry::level(8000.0).into();
    w.car_order = (0..n).map(CarId::new).collect();
    let r = &mut w.flow.race;
    (r.mode, r.laps, r.humans, r.cars) = (race.mode, race.laps, race.humans, n as i32);
    [w.flow.flow, w.flow.single_type] = race.flow;
    w.session.humans = race.humans;
    w.session.players = race.players.map(|p| usize::try_from(p).ok().map(CarId::new));
    for (i, driver) in w.drivers.iter_mut().enumerate() {
        driver.player = race
            .players
            .iter()
            .position(|&p| p == i as i32)
            .map_or(-1, |p| p as i32);
    }
    for (i, &progress) in race.progress.iter().enumerate() {
        let human = w.drivers[i].player >= 0;
        w.cars[i].progress = f32::from_bits(progress);
        w.cars[i].control = if human {
            control::PLAYER_ACTIVE
        } else {
            control::AI_ACTIVE
        };
    }
    w
}

fn set(w: &mut World, i: usize, from: &Car) {
    let c = &mut w.cars[i];
    (c.place, c.boosts, c.lap) = (from.place, from.boosts, from.lap);
    (c.control, c.finish) = (from.control, from.finish);
    [c.best_lap, c.lap_time, c.last_lap, c.boost_time] =
        [from.best, from.time, from.last, from.burn].map(f32::from_bits);
}

/// The mode's block as the original's words. Pointers are 0xca000000 + car as in the probe; `None`: not compared (the pointer to the list of ELIMINATION, the
/// length of the other track in DUEL).
fn block(w: &World) -> Vec<Option<u32>> {
    let car = |c: Option<CarId>| c.map_or(0, |c| 0xca00_0000 + c.i() as u32);
    let ints = |v: &[i32]| v.iter().map(|&x| Some(x as u32)).collect::<Vec<_>>();
    let floats = |v: &[f32]| v.iter().map(|x| Some(x.to_bits())).collect::<Vec<_>>();
    let cars = |v: &[Option<CarId>]| v.iter().map(|&c| Some(car(c))).collect::<Vec<_>>();
    let m = &w.modes;
    match w.mode() {
        mode::RACING | mode::RACING_BOOST => {
            let s = &m.racing;
            let words = [
                s.boost,
                s.refilling[0],
                s.refilling[1],
                s.finished[0],
                s.finished[1],
                s.laps,
                s.humans,
                s.cars,
            ];
            [
                ints(&words),
                floats(&s.refill),
                cars(&[s.winner, s.players[0], s.players[1]]),
            ]
            .concat()
        }
        mode::ELIMINATION => {
            let s = &m.elimination;
            let words = [
                s.finished,
                s.taken_out,
                [s.cut, s.laps],
                [s.humans, s.list[0]],
                [s.list[1], s.list[2]],
                [s.cars, s.out],
            ];
            let four = cars(&[s.last, s.winner, s.second_last, s.third_last]);
            [ints(&words.concat()), four, vec![None], cars(&s.players)].concat()
        }
        mode::DUEL => {
            let s = &m.duel;
            let words = [
                s.finished,
                s.list_requested,
                s.stage,
                s.cursor,
                s.humans,
                s.opponents,
                s.beaten,
                s.cars,
            ];
            let ids = [ints(&words), ints(&s.ids), vec![Some(0), None], vec![Some(0); 16]].concat();
            [ids, cars(&[s.winner, s.player]), cars(&s.rivals), cars(&s.listed)].concat()
        }
        _ => {
            let s = &m.time_attack;
            let words = ints(&[s.finished, s.record_mode, s.laps, s.humans]);
            [
                words,
                floats(&[s.target, s.start_target, s.best]),
                cars(&[s.winner, s.player]),
            ]
            .concat()
        }
    }
}

fn same_block(w: &World, want: &[u32], at: &str) {
    let got = block(w);
    assert_eq!(got.len(), want.len(), "{at}");
    for (i, (got, want)) in got.iter().zip(want).enumerate() {
        assert!(
            got.is_none_or(|g| g == *want),
            "{at}: word {i} is {got:x?}, original {want:x}"
        );
    }
}

fn results(w: &World) -> Vec<i32> {
    let r = &w.flow.results;
    let bits = |x: f32| x.to_bits() as i32;
    let mut v = vec![
        r.won,
        r.finished[0],
        r.finished[1],
        r.needed,
        r.done,
        r.humans,
        r.gates_hit,
        r.gates_missed,
        r.gates_passed,
        r.combos,
    ];
    v.extend(r.position);
    v.extend([
        bits(r.time_left),
        bits(r.time_limit),
        0,
        bits(r.best_lap[0]),
        bits(r.best_lap[1]),
        r.class,
        r.winner,
    ]);
    v
}

#[test]
fn whole_races_are_decided_as_in_the_running_game() {
    let races: Value = serde_json::from_str(include_str!("data/sim-modes_live.json")).unwrap();
    let races = list(&races, race);
    assert_eq!(races.len(), 10);
    let mut laps = 0;
    for race in &races {
        // the programmed intro of 3.0 s and the countdown up to the third step of GO, at 60 Hz
        assert!((180..=183).contains(&race.intro), "{}", race.name);
        assert_eq!(race.countdown, 195);

        let mut w = world(race);
        if race.mode == mode::TIMEATTACK {
            w.session.targets = vec![f32::from_bits(race.start.block[4])];
            // the class of the car that drove
            let class = race.ticks.last().unwrap().results[17];
            let record = w.cars[0].record.unwrap();
            w.db.cars[record.i()].class = class;
        }
        modes::init(&mut w);
        same_block(&w, &race.start.block, &format!("{} start", race.name));
        for (i, want) in race.start.cars.iter().enumerate() {
            let c = &w.cars[i];
            assert_eq!(
                (c.control, c.boosts),
                (want.control, want.boosts),
                "{} car {i}",
                race.name
            );
            assert!(
                c.finish == want.finish || race.mode != mode::DUEL,
                "{} car {i}",
                race.name
            );
        }
        w.flow.results = Results::zero();
        w.flow.race_state = race_state::RACING;
        for t in &race.ticks {
            let at = format!("{} tick {}", race.name, t.tick);
            for (i, c) in t.before.iter().enumerate() {
                set(&mut w, i, c);
            }
            let over = w.flow.race_state == race_state::OVER;
            let crossing: Vec<usize> = race
                .updates
                .iter()
                .copied()
                .filter(|&i| t.before[i].line != t.after.cars[i].line)
                .collect();
            for &i in &crossing {
                let c = &mut w.cars[i];
                c.lap_time = (r(c.lap_time) + w.clock.substep).s();
                modes::send(&mut w, event::LAP, Subject::Car(CarId::new(i)), Subject::None, 0.0);
                laps += 1;
            }
            modes::update(&mut w);
            assert_eq!(w.flow.race_state, t.state, "{at}");
            same_block(&w, &t.after.block, &at);
            for (i, want) in t.after.cars.iter().enumerate() {
                let (c, before) = (&w.cars[i], &t.before[i]);
                let place = format!("{at} car {i}");
                assert_eq!(c.control, want.control, "{place}");
                assert!(c.finish == want.finish || before.finish == finish::GRID, "{place}");
                assert_eq!(
                    (c.lap, c.best_lap.to_bits(), c.last_lap.to_bits()),
                    (want.lap, want.best, want.last),
                    "{place}"
                );
                if crossing.contains(&i) && !over {
                    assert_eq!(c.boosts, want.boosts, "{place}");
                }
            }
            if t.state == race_state::OVER {
                assert_eq!(results(&w), t.results, "{at}");
            }
        }
        assert_eq!(w.flow.race_state, race_state::OVER, "{}", race.name);
    }
    assert_eq!(laps, 56);
}
