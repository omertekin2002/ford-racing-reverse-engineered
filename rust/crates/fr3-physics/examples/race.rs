//! Runs a whole race in Rust: six `sim::Vehicle` cars (the race sweep's lineup, the first one standing in for the
//! player) on a real track's `TrackSpatial`, under `race::RaceManager`'s rules, from the grid through the intro and the
//! 3-2-1 countdown to the finish, each car driven by the parity oracle's pure-pursuit driver. It prints the race as it
//! happens (the countdown, every lap, ELIMINATION cuts, OVERTAKE passes and recycles, the finish) and the final
//! standings, then the stepping cost.
//!
//! ```sh
//! cargo run --release -p fr3-physics --example race -- ../game [TRACK] [MODE] [--laps N] [--overtake TIME,TARGET,START,SPACING] [--drafting TIME,POWER]
//! ```
//!
//! MODE is RACING (the default), RACING_BOOST, ELIMINATION, RACELINE, OVERTAKE or DRAFTING. OVERTAKE's numbers default
//! to a 90 s clock, 4 passes, 30 m start spacing and 25 m recycle spacing (the TypeScript engine reads them from the
//! OT_TIME/OTLIMIT/OTSPC tuning tables, which fr3-formats does not parse yet). DRAFTING's default to a 90 s clock and
//! rivals at 0.95 power (`drafting_rules` reads them from DRTIME.DAT and DRMOD.DAT; the `ai_race` example does). The
//! drivers here do not seek a slipstream, so in a DRAFTING race a catch happens only when the player's car falls in
//! behind a rival by chance, and the clock usually runs out.

#[allow(dead_code)]
#[path = "../tests/common/drive.rs"]
mod drive;
#[path = "../tests/common/race.rs"]
mod race;
#[path = "../tests/common/track.rs"]
mod track;

use std::path::Path;

use fr3_formats::databases::parse_racing_line;
use fr3_physics::VehicleOptions;
use fr3_physics::race::{
    DRAFTING_LAPS, DraftingRules, ELIMINATION_LAPS, OVERTAKE_LAPS, OvertakeRules, RaceEntrant, RaceMode, RaceOptions,
    RacePhase, RaceStanding,
};
use fr3_vfs::DirVfs;

const LINEUP: [&str; 6] = ["SHELBY_GR1", "FORD_GT", "MODEL_T", "RS200", "F150", "CHAMP_CAR"];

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
        .expect("MODE: RACING, RACING_BOOST, ELIMINATION, RACELINE, OVERTAKE or DRAFTING");
    let laps = match mode {
        RaceMode::Elimination => ELIMINATION_LAPS,
        RaceMode::Overtake => OVERTAKE_LAPS,
        RaceMode::Drafting => DRAFTING_LAPS,
        _ => flag("--laps").map_or(2.0, |laps| laps.parse().expect("--laps N")),
    };
    let overtake = flag("--overtake").map_or([90.0, 4.0, 30.0, 25.0], |values| {
        let v: Vec<f64> = values
            .split(',')
            .map(|v| v.parse().expect("--overtake TIME,TARGET,START,SPACING"))
            .collect();
        [v[0], v[1], v[2], v[3]]
    });
    let drafting = flag("--drafting").map_or([90.0, 0.95], |values| {
        let v: Vec<f64> = values
            .split(',')
            .map(|v| v.parse().expect("--drafting TIME,POWER"))
            .collect();
        [v[0], v[1]]
    });

    let vfs = DirVfs::open(game).expect("open the game directory");
    let tables = track::load_tables(&vfs);
    let (spatial, _) = track::load_track(&vfs, &tables, &track_id);
    let line = parse_racing_line(&track::read_text(&vfs, &format!("DATA/ASCII/TRACKS/{track_id}.DAT"))).unwrap();
    let entrants: Vec<RaceEntrant> = LINEUP
        .iter()
        .enumerate()
        .map(|(i, car)| RaceEntrant {
            id: if i == 0 { "player".to_owned() } else { format!("ai-{i}") },
            car_id: (*car).to_owned(),
            is_player: i == 0,
            top_speed: None,
        })
        .collect();
    let mut options = RaceOptions::new(line, entrants, laps, mode);
    options.ground = Some(Box::new(|x, z| race::track_ground(&spatial, x, z)));
    options.start_u = Some(0.02);
    options.intro_seconds = Some(1.4);
    options.countdown_step_seconds = Some(2.9 / 3.0);
    if mode == RaceMode::Overtake {
        options.overtake = Some(OvertakeRules {
            time_limit: overtake[0],
            required: overtake[1],
            start_spacing: overtake[2],
            race_spacing: overtake[3],
            ai_mod: 1.0,
        });
    }
    if mode == RaceMode::Drafting {
        options.drafting = Some(DraftingRules {
            time_limit: drafting[0],
            ai_power: drafting[1],
        });
    }
    println!(
        "{track_id}: {} race, {laps} lap(s) of {:.0} m, {} cars",
        mode.name(),
        spatial.length(),
        LINEUP.len()
    );
    // DRAFTING's rivals race at its power, the player (car 0) at full power, as in the sweep.
    let cars = race::lineup_cars_with(game, &spatial, &LINEUP, |i| VehicleOptions {
        power_multiplier: (mode == RaceMode::Drafting && i > 0).then_some(drafting[1]),
        ..VehicleOptions::default()
    });
    let name = |id: &str| {
        let i = if id == "player" { 0 } else { id[3..].parse().unwrap() };
        format!("{id} ({})", LINEUP[i])
    };

    let mut last_label = None;
    let mut last_phase = RacePhase::Intro;
    let mut laps_seen = vec![0.0; LINEUP.len()];
    let mut eliminations_seen = 0;
    let mut overtakes_seen = 0;
    let mut catches_seen = 0;
    let started = std::time::Instant::now();
    let run = race::run_race(&spatial, cars, options, |_, run, _| {
        let race = &run.race;
        let time = race.elapsed_race_time();
        if race.countdown_label() != last_label {
            if let Some(label) = race.countdown_label() {
                println!("  {label}");
            }
            last_label = race.countdown_label();
        }
        for standing in race.standings() {
            let slot = standing.slot;
            if standing.completed_laps > laps_seen[slot] {
                laps_seen[slot] = standing.completed_laps;
                // The line was crossed part way through the frame: at the finish time, or where the new lap began.
                let crossed = standing.finish_time.unwrap_or(time - standing.lap_time);
                println!(
                    "  {} {} completes lap {} in P{} (best lap so far {})",
                    clock(crossed),
                    name(&standing.entrant.id),
                    standing.completed_laps,
                    standing.place,
                    clock(standing.best_lap_time.unwrap()),
                );
            }
        }
        for cut in &race.eliminations()[eliminations_seen..] {
            println!(
                "  {} {} is eliminated on lap {} (P{})",
                clock(time),
                name(&cut.id),
                cut.lap,
                cut.place
            );
        }
        eliminations_seen = race.eliminations().len();
        if let Some(status) = race.overtake()
            && status.overtakes != overtakes_seen
        {
            overtakes_seen = status.overtakes;
            println!(
                "  {} overtake {} of {} ({:.1} s left, {} rivals recycled)",
                clock(time),
                status.overtakes,
                status.required,
                status.time_left,
                status.recycles
            );
        }
        if let Some(status) = race.drafting() {
            for catch in &status.catches[catches_seen..] {
                println!(
                    "  {} {} is caught ({} of {}, {:.1} s left)",
                    clock(catch.time),
                    name(&catch.id),
                    status.caught,
                    status.rivals,
                    status.time_left
                );
            }
            catches_seen = status.catches.len();
        }
        if race.phase() != last_phase {
            if race.phase() == RacePhase::Finished {
                println!("  {} the race is over", clock(time));
            }
            last_phase = race.phase();
        }
    });
    let elapsed = started.elapsed();
    let race = &run.race;
    if let Some(status) = race.overtake() {
        println!(
            "OVERTAKE {:?}: {} of {} passes, {} recycles",
            status.result, status.overtakes, status.required, status.recycles
        );
    }
    if let Some(status) = race.drafting() {
        println!(
            "DRAFTING {:?}: {} of {} rivals caught, {:.1} s left",
            status.result, status.caught, status.rivals, status.time_left
        );
    }
    println!(
        "Final standings ({:?} after {}):",
        race.phase(),
        clock(race.elapsed_race_time())
    );
    let standings: Vec<RaceStanding> = race.standings();
    for s in &standings {
        let result = match (s.finish_time, s.eliminated_on_lap) {
            (Some(time), _) => format!("finished in {}", clock(time)),
            (None, Some(lap)) => format!("eliminated on lap {lap}"),
            (None, None) => format!("{} lap(s) done, at {:.3} laps", s.completed_laps, s.progress),
        };
        println!(
            "  P{} {:<24} {result}, best lap {}",
            s.place,
            name(&s.entrant.id),
            s.best_lap_time.map_or("-".to_owned(), clock),
        );
    }
    let steps = run.frames * LINEUP.len();
    println!(
        "{} frames ({} simulated, from the grid) in {:.2} s: {:.1} µs per car step, {:.0}x real time",
        run.frames,
        clock(run.frames as f64 / 60.0),
        elapsed.as_secs_f64(),
        elapsed.as_secs_f64() * 1e6 / steps as f64,
        run.frames as f64 / 60.0 / elapsed.as_secs_f64(),
    );
}
