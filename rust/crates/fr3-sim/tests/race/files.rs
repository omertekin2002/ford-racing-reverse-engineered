//! Races that nothing but the files of the game and the choices of the player describe: the way from a race file over `fr3_career::race_setup` to a [`Setup`].

use crate::race::{Start, setup_of};
use crate::track;
use fr3_career::Career;
use fr3_career::content::MODES;
use fr3_career::race_setup::{Entrant, Flow, Race, prepare, read_race_file};
use fr3_sim::collision::props;
use fr3_sim::create::Setup;
use fr3_sim::track::grid;
use fr3_sim::world::race::{Participant, PlayerSettings, RaceRecord};
use serde_json::Value;

/// The race file that `navigate.py` writes for its arguments.
fn race_file(career: &Career, args: &Value) -> Vec<u8> {
    let text = |key: &str| args[key].as_str();
    let car = text("car").unwrap();
    let cars = &career.content.cars;
    let opponents: Vec<String> = match &args["ai"] {
        Value::Array(names) => names.iter().map(|n| n.as_str().unwrap().to_owned()).collect(),
        count => {
            let at = career.content.car_by_name(car).unwrap();
            let count = count.as_u64().unwrap_or(5) as usize;
            let after = cars[at + 1..].iter().chain(&cars[..at]);
            let class: Vec<_> = after.filter(|c| c.class == cars[at].class).collect();
            class.iter().cycle().take(count).map(|c| c.name.clone()).collect()
        }
    };
    let mut out = format!(
        ":TRACK {}\n:GAMEPLAY {}\n:NUMBER_OF_LAPS {}\n",
        text("track").unwrap(),
        text("mode").unwrap_or("RACING"),
        args["laps"].as_i64().unwrap_or(2)
    );
    let mut add = |player: &str, car: &str, control: &str| {
        out += &format!("\n:PARTICIPANT\n{player}\t:CAR {car}\n\t:CONTROL {control}\n");
    };
    add("\t:PLAYER_INDEX PLAYER_ONE\n", car, "PLAYER_ACTIVE");
    if let Some(second) = text("p2") {
        add("\t:PLAYER_INDEX PLAYER_TWO\n", second, "PLAYER_ACTIVE");
    }
    for name in &opponents {
        add("", name, "AI_ACTIVE");
    }
    (out + ":END\n").into_bytes()
}

/// The race record of the race that the career has prepared.
fn record(career: &Career, race: &Race, flow: Flow) -> RaceRecord {
    let track = &career.content.tracks[race.track];
    let line = track::with_files(&track.name, |f| {
        let geometry = fr3_sim::track::ground::Geometry::new(f, &fr3_sim::track::ground::SURFACE_NAMES, 0).unwrap();
        fr3_sim::data::track_line(&track::file, &track.name, &geometry).unwrap()
    });
    let participant = |e: &Entrant| Participant {
        car_name: career.content.cars[e.car].name.clone(),
        net_id: 0,
        player: e.player,
        control: e.control,
        livery: i32::from(e.livery),
        team: e.team,
        grid_index: e.grid_index,
        start_progress: grid::start_progress(&line, e.start[0]),
        lateral: e.start[1],
        car: None,
    };
    let participants: Vec<_> = race.entrants.iter().map(participant).collect();
    RaceRecord {
        track: track.name.clone(),
        laps: race.laps,
        cones: 0,
        gates: 0,
        bonuses: 0,
        humans: race.humans(),
        triggers: 0,
        cars: participants.len() as i32,
        mode: race.mode,
        // only the rounds of a cup write their level here
        difficulty: if flow == Flow::Cup { race.level } else { 0 },
        participants,
    }
}

/// The race of `navigate.py`'s arguments (`Game.race`, or `file` for a race file of the game) as the first of a program start with a new profile.
pub fn setup(args: &Value, level: i32) -> Setup {
    let mut career = Career::new(&track::file, 0).unwrap();
    career.current = Some(0);
    career.name_profile("A");
    career.profile_mut().unwrap().level = level;
    let flow = match args["flow"].as_i64() {
        Some(3) => Flow::SplitScreen,
        Some(2) if args["fr_type"] == 1 => Flow::Cup,
        Some(2) if args["fr_type"] == 2 => Flow::Challenge,
        Some(2) => Flow::Collection,
        _ => Flow::Quick,
    };
    let mut race = if let Some(cup) = args["cup"].as_i64() {
        // the round `args["round"]` with the car that the cup proposes
        let first = career.choose_cup(cup as i32).unwrap();
        let round = args["round"].as_u64().unwrap() as usize - 1;
        let own = first.entrants.iter().find(|e| e.player == 0).unwrap();
        Race::cup_round(&career.content, cup as usize - 1, round, own.car, own.livery)
    } else {
        let text = match (args["file"].as_str(), args["text"].as_str()) {
            (Some(name), _) => track::file(&format!("DATA/ASCII/GAMEPLAY/{name}.DAT")).unwrap(),
            (_, Some(text)) => text.as_bytes().to_vec(),
            _ => race_file(&career, args),
        };
        read_race_file(&career.content, &text).unwrap()
    };
    assert!((1..MODES.len() as i32).contains(&race.mode));
    prepare(&mut career, &mut race, flow);
    let settings = PlayerSettings {
        automatic: args["manual"] != true,
        ..PlayerSettings::default()
    };
    let start = Start {
        level: race.level,
        tuning: race.tuning,
        targets: race.targets.clone(),
        settings: [settings; 2],
        // `navigate.py` leaves the kind of a single player game set in every flow
        flow: (flow.numbers().0, args["fr_type"].as_i64().unwrap_or(3) as i32),
        // and gives player 2 the letter that his car page leaves
        menu_liveries: [10, if args["p2"].is_null() { 0 } else { 10 }],
        rng: Setup::first_generators(1),
        game_time: 0.0,
        refresh_rate: 60,
        segment_limits: props::FIRST_LIMITS,
        demo: false,
    };
    setup_of(record(&career, &race, flow), start)
}
