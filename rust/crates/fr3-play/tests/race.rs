//! Plays races from `game/` without a GPU: the player's car answers the keyboard's controls, and a race driven by the
//! autopilot runs from the grid to the finish. Skipped without `game/`, except under CI.

use std::path::Path;

use fr3_physics::race::RacePhase;
use fr3_play::session::{PlayerInput, RaceSession, RaceSetup, Tables, TrackData};
use fr3_vfs::DirVfs;

fn session(setup: RaceSetup) -> Option<RaceSession> {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "the race test needs game/ in CI");
        eprintln!("skipping: no game/");
        return None;
    }
    let vfs = DirVfs::open(game).unwrap();
    let tables = Tables::load(&vfs).unwrap();
    let track = TrackData::load(&vfs, &tables, &setup.track).unwrap();
    Some(RaceSession::new(&tables, track, setup).unwrap())
}

fn heading(session: &RaceSession) -> f64 {
    let f = session.player().step.physics.state.forward;
    f[0].atan2(f[2])
}

#[test]
fn the_player_drives_with_the_keyboard_controls() {
    let Some(mut race) = session(RaceSetup::default()) else {
        return;
    };
    assert_eq!(race.racers.len(), 6);
    let idle = PlayerInput::default();
    while race.race.phase() != RacePhase::Racing {
        race.step(idle);
        assert!(race.steps < 600, "the race never started");
    }
    let start = race.player_standing().unwrap().progress;
    let throttle = PlayerInput {
        throttle: 1.0,
        ..PlayerInput::default()
    };
    for _ in 0..300 {
        race.step(throttle);
    }
    let state = &race.player().step.physics.state;
    assert!(
        state.speed_mph > 30.0,
        "5 s of throttle reached only {} mph",
        state.speed_mph
    );
    assert!(race.player_standing().unwrap().progress > start + 0.01);
    let before = heading(&race);
    for _ in 0..30 {
        race.step(PlayerInput {
            steer: -1.0,
            ..throttle
        });
    }
    let turned = heading(&race) - before;
    assert!(
        turned.abs() > 0.05,
        "half a second of full left lock turned {turned} rad"
    );
    // The AI rivals raced off the grid meanwhile.
    assert!(race.racers[1..].iter().all(|r| r.step.physics.state.speed_mps > 5.0));
}

#[test]
fn an_autopilot_race_runs_to_the_finish() {
    let setup = RaceSetup {
        laps: 1.0,
        autopilot: true,
        ..RaceSetup::default()
    };
    let Some(mut race) = session(setup) else { return };
    // `advance` with a long frame runs at most six steps, as a stalled browser tab would.
    assert_eq!(race.advance(1.0, PlayerInput::default()), 6);
    while race.race.phase() != RacePhase::Finished {
        race.step(PlayerInput::default());
        assert!(race.steps < 60 * 240, "no finish after four minutes");
    }
    let player = race.player_standing().unwrap();
    assert_eq!(player.completed_laps, 1.0);
    let time = player.finish_time.expect("the player finished");
    eprintln!("ENGAF, one lap on autopilot: P{} in {time:.3} s", player.place);
    assert!(time > 60.0 && time < 180.0);
}

/// ROPT.UI FIELD SAME on a car whose class the sweep lineup does not race: the menus' race puts five cars of its class
/// on the grid, and they race off it with the player's car on autopilot.
#[test]
fn a_same_class_field_races_cars_beyond_the_sweep_lineup() {
    use fr3_physics::sweep::SWEEP_LINEUP;
    use fr3_play::ui::menu::{FieldType, Launch, RaceOptions};

    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "the race test needs game/ in CI");
        return;
    }
    let vfs = DirVfs::open(game).unwrap();
    let tables = Tables::load(&vfs).unwrap();
    let cars = fr3_play::menu::available_cars(&vfs, &tables);
    let group = |id: &str| {
        let config = fr3_formats::databases::resolve_car_config(&tables.vehicles, id).unwrap();
        config.car.fields.car_group_type.clone()
    };
    let launch = Launch {
        track: "ENGAF".to_owned(),
        car: "BOSS_302".to_owned(),
        livery: None,
        options: RaceOptions {
            laps: 1,
            difficulty: 1,
            mode: fr3_physics::race::RaceMode::Racing,
            opponents: 5,
            field: FieldType::Match,
            catch_up: true,
        },
        automatic: true,
        opponent_ids: Vec::new(),
    };
    let setup = fr3_play::ui::race_setup(&launch, true, &tables, &cars);
    let class = group("BOSS_302");
    assert!(
        SWEEP_LINEUP.iter().all(|id| group(id) != class),
        "a sweep car is in BOSS_302's class"
    );
    assert_eq!(setup.opponents.len(), 5);
    assert!(setup.opponents.iter().all(|id| group(id) == class && id != "BOSS_302"));
    let opponents = setup.opponents.clone();
    let track = TrackData::load(&vfs, &tables, &setup.track).unwrap();
    let mut race = RaceSession::new(&tables, track, setup).unwrap();
    let ai: Vec<&str> = race.racers[1..].iter().map(|r| r.car_id.as_str()).collect();
    assert_eq!(ai, opponents);
    while race.race.phase() != RacePhase::Racing {
        race.step(PlayerInput::default());
        assert!(race.steps < 600, "the race never started");
    }
    for _ in 0..300 {
        race.step(PlayerInput::default());
    }
    let speeds: Vec<f64> = race.racers.iter().map(|r| r.step.physics.state.speed_mps).collect();
    assert!(speeds.iter().all(|s| *s > 5.0), "speeds after 5 s: {speeds:?}");
}

/// A pack set carries every car's AI limits measured (`AILIMITS.TXT`), so the browser does not measure six cars at
/// every race load: what it reads back must be the measured limits bit for bit.
#[test]
fn the_ai_limits_table_reads_back_the_measured_limits_bit_for_bit() {
    use fr3_formats::databases::resolve_car_config;
    use fr3_physics::ai::{limits_road, measure_ai_car_limits};
    use fr3_play::session::AiLimits;

    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "the race test needs game/ in CI");
        return;
    }
    let vfs = DirVfs::open(game).unwrap();
    let tables = Tables::load(&vfs).unwrap();
    assert!(tables.ai_limits.is_empty(), "a game directory has no table");
    let cars = fr3_play::menu::available_cars(&vfs, &tables);
    for id in &cars {
        let config = resolve_car_config(&tables.vehicles, id).unwrap();
        tables.ai_limits.get(&config).unwrap();
    }
    let table = AiLimits::parse(&tables.ai_limits.write());
    assert_eq!(table.len(), cars.len());
    let road = limits_road();
    let bits = |l: Option<fr3_physics::ai::AiCarLimits>| l.map(|l| (l.braking.to_bits(), l.cornering.to_bits()));
    for id in &cars {
        let config = resolve_car_config(&tables.vehicles, id).unwrap();
        let measured = measure_ai_car_limits(&config, &road).unwrap();
        assert_eq!(bits(table.get(&config).unwrap()), bits(measured), "{id}");
    }
    // Every car the table holds was read, not measured again: a second write is the same text.
    assert_eq!(table.write(), tables.ai_limits.write());
}
