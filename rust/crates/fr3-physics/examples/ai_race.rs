//! Runs a whole six-car AI race in Rust, headless: the race sweep's lineup on a real track, every car driven by its own
//! `ai::AiDriver` (the first one standing in for the player), with car-to-car collisions, the AI's flip and stall
//! recovery and `race::RaceManager`'s rules, from the grid through the intro and the 3-2-1 countdown to the finish. It
//! is `fr3_physics::sweep::run_sweep_track`, the port of the TypeScript engine's `runSweepTrack`, given a lap count.
//! It prints every lap, OVERTAKE passes and the final standings with each car's spin-outs, then the stepping cost.
//!
//! ```sh
//! cargo run --release -p fr3-physics --example ai_race -- ../game [TRACK] [MODE] [--laps N] [--difficulty LEVEL] [--overtake TIME,TARGET,START,SPACING]
//! ```
//!
//! MODE is RACING (the default), RACING_BOOST, RACELINE, OVERTAKE or DRAFTING (its numbers from the DRTIME/DRMOD tuning
//! tables); LEVEL is EASY, MEDIUM (the default) or HARD.
//! OVERTAKE's numbers default to a 90 s clock, 4 passes, 30 m start spacing and 25 m recycle spacing (the TypeScript
//! engine reads them from the OT_TIME/OTLIMIT/OTSPC tuning tables, which fr3-formats does not parse yet).

#[path = "../tests/common/ai.rs"]
mod ai;
#[allow(dead_code)]
#[path = "../tests/common/drive.rs"]
mod drive;
#[path = "../tests/common/track.rs"]
mod track;

use std::path::Path;

use fr3_formats::databases::{parse_racing_line, resolve_car_config};
use fr3_physics::ai::{limits_road, measure_ai_car_limits};
use fr3_physics::race::{OvertakeRules, RaceMode, RacePhase};
use fr3_physics::sweep::{SWEEP_LINEUP, SweepOptions, run_sweep_track};
use fr3_vfs::DirVfs;

fn clock(seconds: f64) -> String {
    format!("{}:{:06.3}", (seconds / 60.0).floor(), seconds % 60.0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|arg| arg == name).map(|i| args[i + 1].clone());
    let positional: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, arg)| !arg.starts_with("--") && (*i == 0 || !args[i - 1].starts_with("--")))
        .map(|(_, arg)| arg)
        .collect();
    let game = Path::new(positional.first().map_or("../game", |game| game.as_str()));
    let track_id = positional.get(1).map_or("ICEAF", |id| id.as_str()).to_uppercase();
    let mode = RaceMode::parse(&positional.get(2).map_or("RACING", |m| m.as_str()).to_uppercase())
        .filter(|mode| *mode != RaceMode::Elimination)
        .expect("MODE: RACING, RACING_BOOST, RACELINE, OVERTAKE or DRAFTING");
    let laps: f64 = flag("--laps").map_or(2.0, |laps| laps.parse().expect("--laps N"));
    let level = flag("--difficulty")
        .unwrap_or_else(|| "MEDIUM".to_owned())
        .to_uppercase();
    let level_index = ["EASY", "MEDIUM", "HARD"]
        .iter()
        .position(|l| *l == level)
        .expect("--difficulty EASY, MEDIUM or HARD");
    let overtake = flag("--overtake").map_or([90.0, 4.0, 30.0, 25.0], |values| {
        let v: Vec<f64> = values
            .split(',')
            .map(|v| v.parse().expect("--overtake TIME,TARGET,START,SPACING"))
            .collect();
        [v[0], v[1], v[2], v[3]]
    });

    let vfs = DirVfs::open(game).expect("open the game directory");
    let tables = ai::load_ai_tables(&vfs);
    let (spatial, _) = track::load_track(&vfs, &tables.track, &track_id);
    let line = parse_racing_line(&track::read_text(&vfs, &format!("DATA/ASCII/TRACKS/{track_id}.DAT"))).unwrap();
    let configs: Vec<_> = SWEEP_LINEUP
        .iter()
        .map(|id| resolve_car_config(&tables.vehicles, id).unwrap())
        .collect();
    let road = limits_road();
    let measured = std::time::Instant::now();
    let limits: Vec<_> = configs
        .iter()
        .map(|config| measure_ai_car_limits(config, &road).unwrap())
        .collect();
    let measured = measured.elapsed();
    let options = SweepOptions {
        seconds: 1800.0,
        mode,
        laps,
        difficulty: tables.game.difficulty[level_index].clone(),
        track_offsets: tables
            .track
            .tracks
            .get(&track_id.to_lowercase())
            .map(|record| record.difficulty[level_index]),
        overtake: (mode == RaceMode::Overtake).then_some(OvertakeRules {
            time_limit: overtake[0],
            required: overtake[1],
            start_spacing: overtake[2],
            race_spacing: overtake[3],
            ai_mod: 1.0,
        }),
        drafting: (mode == RaceMode::Drafting).then(|| ai::sweep_drafting_rules(&tables, &track_id, level_index)),
    };
    println!(
        "{track_id}: six-car AI {} race at {level}, {} lap(s) of {:.0} m (car limits measured in {:.2} s)",
        mode.name(),
        if matches!(mode, RaceMode::Overtake | RaceMode::Drafting) {
            1.0
        } else {
            laps
        },
        spatial.length(),
        measured.as_secs_f64(),
    );
    let name = |slot: usize| format!("car-{slot} ({})", SWEEP_LINEUP[slot]);
    let mut laps_seen = [0.0; 6];
    let mut last_label = None;
    let mut overtakes_seen = 0;
    let started = std::time::Instant::now();
    let (result, race) = run_sweep_track(&spatial, &line, &configs, &limits, &options, |frame| {
        let race = frame.race;
        let time = race.elapsed_race_time();
        if race.countdown_label() != last_label {
            if let Some(label) = race.countdown_label() {
                println!("  {label}");
            }
            last_label = race.countdown_label();
        }
        for standing in race.standings() {
            if standing.completed_laps > laps_seen[standing.slot] {
                laps_seen[standing.slot] = standing.completed_laps;
                let crossed = standing.finish_time.unwrap_or(time - standing.lap_time);
                println!(
                    "  {} {} completes lap {} in P{}",
                    clock(crossed),
                    name(standing.slot),
                    standing.completed_laps,
                    standing.place,
                );
            }
        }
        if let Some(status) = race.overtake()
            && status.overtakes != overtakes_seen
        {
            overtakes_seen = status.overtakes;
            println!(
                "  {} overtake {} of {} ({:.1} s left)",
                clock(time),
                status.overtakes,
                status.required,
                status.time_left
            );
        }
    })
    .expect("start the race");
    let elapsed = started.elapsed();
    if race.phase() == RacePhase::Finished {
        println!("  {} the race is over", clock(race.elapsed_race_time()));
    }
    let standings = race.final_standings().map_or_else(|| race.standings(), <[_]>::to_vec);
    println!(
        "Final standings ({:?} after {}):",
        race.phase(),
        clock(race.elapsed_race_time())
    );
    for s in &standings {
        let car = &result.cars[s.slot];
        let finish = match s.finish_time {
            Some(time) => format!("finished in {}", clock(time)),
            None => format!("{} lap(s) done, {:.3} laps run", s.completed_laps, s.progress),
        };
        println!(
            "  P{} {:<20} {finish}, best lap {}, {} spin-out(s), {} flip reset(s), {:.1} m driven",
            s.place,
            name(s.slot),
            s.best_lap_time.map_or("-".to_owned(), clock),
            car.spin_outs.len(),
            car.flip_resets,
            car.distance,
        );
    }
    if let Some(o) = result.overtake {
        println!(
            "OVERTAKE: {} of {} passes, {}, {} recycles",
            o.overtakes,
            o.required,
            if o.reached { "target reached" } else { "time ran out" },
            o.recycles
        );
    }
    if let Some(d) = result.drafting {
        println!(
            "DRAFTING: {} of {} rivals caught, {} ({:.2} s left; {:.0} s per catch, rivals at {} power)",
            d.caught,
            d.rivals,
            if d.won { "won" } else { "time ran out" },
            d.time_left,
            d.time_limit,
            d.ai_power
        );
    }
    let steps = result.frames * SWEEP_LINEUP.len();
    println!(
        "{} frames ({} simulated, from the grid) in {:.2} s: {:.1} µs per car step (AI, physics and collisions), {:.0}x real time",
        result.frames,
        clock(result.frames as f64 / 60.0),
        elapsed.as_secs_f64(),
        elapsed.as_secs_f64() * 1e6 / steps as f64,
        result.frames as f64 / 60.0 / elapsed.as_secs_f64(),
    );
}
