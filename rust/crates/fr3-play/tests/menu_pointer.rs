//! The front end driven by a pointer, as the window hands it clicks: the car page's turntable steps the car back and
//! on with a click on its left or right half, and C picks the livery the race then uses (on cars whose liveries
//! differ). Skipped without `game/`, except under CI.

use std::path::Path;

use fr3_formats::databases::resolve_car_config;
use fr3_play::game::has_livery_variants;
use fr3_play::menu::{available_cars, available_tracks};
use fr3_play::session::{RaceSession, RaceSetup, Tables, TrackData, race_opponents};
use fr3_play::ui::menu::{Command, State};
use fr3_play::ui::{FrontEnd, race_setup};
use fr3_vfs::DirVfs;
use winit::keyboard::KeyCode;

fn game() -> Option<DirVfs> {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "the menu test needs game/ in CI");
        eprintln!("skipping: no game/");
        return None;
    }
    Some(DirVfs::open(game).unwrap())
}

fn car(ui: &FrontEnd) -> Option<String> {
    ui.menu.turntable_car().map(|(car, _)| car.id.clone())
}

fn frames(ui: &mut FrontEnd, n: usize) {
    for _ in 0..n {
        ui.update(1.0 / 60.0);
    }
}

#[test]
fn clicks_on_the_turntable_step_the_car() {
    let Some(vfs) = game() else { return };
    let tables = Tables::load(&vfs).unwrap();
    let cars = available_cars(&vfs, &tables);
    let tracks = available_tracks(&vfs, &tables);
    let mut ui = FrontEnd::new(&vfs, &tables, &cars, &tracks, "ENGAF").unwrap();
    frames(&mut ui, 30);
    // A click anywhere leaves the title, like a key.
    ui.click(0.5, 0.5);
    frames(&mut ui, 30);
    assert_eq!(ui.state(), State::MainMenu);
    for key in [KeyCode::ArrowDown, KeyCode::Enter, KeyCode::Enter, KeyCode::Enter] {
        ui.key(key);
        frames(&mut ui, 30);
    }
    assert_eq!(ui.state(), State::CarSelect);
    let first = car(&ui).expect("the car page shows a turntable car");
    ui.click(0.9, 0.4);
    frames(&mut ui, 5);
    let second = car(&ui).unwrap();
    assert_ne!(first, second, "a click on the right half steps the car on");
    ui.click(0.5, 0.4);
    frames(&mut ui, 5);
    assert_eq!(car(&ui).unwrap(), first, "a click on the left half steps it back");
    // Outside the turntable nothing steps.
    ui.click(0.9, 0.9);
    frames(&mut ui, 5);
    assert_eq!(car(&ui).unwrap(), first);

    // C picks the car's next livery (CAR.UI's COLOUR_ICON), and the race puts the player's car in it.
    let varies = |id: &str| has_livery_variants(&vfs, &resolve_car_config(&tables.vehicles, id).unwrap().shape_folder);
    for _ in 0..cars.len() {
        if (ui.menu.turntable_car()).is_some_and(|(car, _)| car.liveries.len() > 1 && varies(&car.id)) {
            break;
        }
        ui.click(0.9, 0.4);
        frames(&mut ui, 5);
    }
    let livery = |ui: &FrontEnd| ui.menu.turntable_car().and_then(|(_, livery)| livery.cloned());
    let shown = livery(&ui);
    ui.key(KeyCode::KeyC);
    frames(&mut ui, 5);
    let picked = livery(&ui);
    assert!(picked.is_some() && picked != shown, "C steps the livery");
    // Enter through the track page to RACE OPTIONS, then down its rows to RACE.
    let mut launch = None;
    for _ in 0..20 {
        if ui.state() == State::RaceOptions {
            ui.key(KeyCode::ArrowDown);
            frames(&mut ui, 5);
        }
        ui.key(KeyCode::Enter);
        for _ in 0..30 {
            for command in ui.update(1.0 / 60.0) {
                if let Command::Launch(l) = command {
                    launch = Some(l);
                }
            }
        }
        if launch.is_some() {
            break;
        }
    }
    let setup = race_setup(&launch.expect("RACE launches the race"), false, &tables, &cars);
    let track = TrackData::load(&vfs, &tables, &setup.track).unwrap();
    let race = RaceSession::new(&tables, track, setup).unwrap();
    assert_eq!(race.racers[0].livery, picked);
}

/// A race started from the command line or the page address and raced again with RETRY races the same cars: the
/// sweep lineup (cut to its count, or all five in ELIMINATION), or the field it was given.
#[test]
fn retry_after_a_direct_launch_races_the_same_cars() {
    use fr3_physics::race::RaceMode;
    use fr3_play::ui::menu::FieldType;

    let Some(vfs) = game() else { return };
    let tables = Tables::load(&vfs).unwrap();
    let cars = available_cars(&vfs, &tables);
    let tracks = available_tracks(&vfs, &tables);
    let mut ui = FrontEnd::new(&vfs, &tables, &cars, &tracks, "ENGAF").unwrap();
    let given = RaceSetup {
        opponents: vec!["GT90".to_owned(), "COBRA".to_owned()],
        opponent_count: 2,
        ..RaceSetup::default()
    };
    let cases = [
        (RaceSetup::default(), FieldType::Mix),
        (
            RaceSetup {
                opponent_count: 2,
                ..RaceSetup::default()
            },
            FieldType::Mix,
        ),
        (
            RaceSetup {
                mode: RaceMode::Elimination,
                ..RaceSetup::default()
            },
            FieldType::Mix,
        ),
        (given, FieldType::Match),
    ];
    for (setup, field) in cases {
        let raced = race_opponents(&setup, &setup.car);
        ui.menu.external_launch(&ui.assets, &setup, field);
        let launch = ui.menu.active_launch().unwrap().clone();
        assert_eq!(launch.options.field, field);
        assert_eq!(race_setup(&launch, false, &tables, &cars).opponents, raced, "{setup:?}");
    }
}

#[test]
fn liveries_that_look_the_same_are_offered_as_one() {
    let Some(vfs) = game() else { return };
    let tables = Tables::load(&vfs).unwrap();
    let cars = available_cars(&vfs, &tables);
    let tracks = available_tracks(&vfs, &tables);
    let mut ui = FrontEnd::new(&vfs, &tables, &cars, &tracks, "ENGAF").unwrap();
    // `hasLiveryTextureVariants`: the 16 GT/LMP bonus cars list 12 liveries, but no texture differs between them.
    let same: Vec<String> = (ui.menu.cars.iter())
        .filter(|car| car.liveries.len() > 1)
        .filter(|car| {
            let config = resolve_car_config(&tables.vehicles, &car.id).unwrap();
            !has_livery_variants(&vfs, &config.shape_folder)
        })
        .map(|car| car.id.clone())
        .collect();
    assert_eq!(same.len(), 16, "{same:?}");
    for id in &same {
        ui.menu.single_livery(&ui.assets, id);
    }
    let cars = &ui.menu.cars;
    assert!(
        cars.iter()
            .filter(|c| same.contains(&c.id))
            .all(|c| c.liveries.len() == 1)
    );
}
