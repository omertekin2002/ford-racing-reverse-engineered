//! Replays the AI fields the TypeScript engine races (`pickRaceField`), as written by
//! `engine/scripts/rust-oracle-field.ts` to the file named by `FR3_TS_FIELD_ORACLE`: the installed cars must be the
//! same cars in the same order with the same classes, every player car × MIX/MATCH × mode × OPPONENTS count must race
//! the same opponents in the same order through the menus' `race_setup`, and QUICK RACE's presets must race the same
//! fields. Skipped without `game/` or its oracle, except under CI, where either one missing is a failure.

use std::io::BufRead;
use std::path::Path;

use fr3_physics::race::RaceMode;
use fr3_play::menu::available_cars;
use fr3_play::session::Tables;
use fr3_play::ui::menu::{FieldType, Launch, MenuCar, MenuTrack, RaceOptions};
use fr3_play::ui::{quick_races, race_setup};
use fr3_vfs::DirVfs;
use serde_json::Value;

fn strings(value: &Value) -> Vec<String> {
    (value.as_array().unwrap().iter())
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

fn mode(value: &Value) -> RaceMode {
    RaceMode::parse(value.as_str().unwrap()).unwrap_or_else(|| panic!("unknown mode {value}"))
}

#[test]
fn menu_fields_match_the_typescript_engine() {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    let oracle = std::env::var_os("FR3_TS_FIELD_ORACLE").filter(|path| Path::new(path).is_file());
    let (true, Some(oracle)) = (game.is_dir(), oracle) else {
        let reason = "needs game/ and FR3_TS_FIELD_ORACLE pointing at engine/scripts/rust-oracle-field.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "field oracle test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the field oracle test: it {reason}");
        return;
    };
    let vfs = DirVfs::open(&game).unwrap();
    let tables = Tables::load(&vfs).unwrap();
    let cars = available_cars(&vfs, &tables);
    // A pack set lists its cars in its own order: the field must not depend on it.
    let shuffled: Vec<String> = cars.iter().rev().cloned().collect();
    let group = |id: &str| {
        (tables.vehicles.cars.values())
            .find(|car| car.id.eq_ignore_ascii_case(id))
            .and_then(|car| car.fields.car_group_type.clone())
    };
    let menu_cars: Vec<MenuCar> = (cars.iter())
        .map(|id| MenuCar {
            id: id.clone(),
            name: String::new(),
            liveries: Vec::new(),
            group: group(id),
            ratings: [0.0; 4],
        })
        .collect();
    let menu_tracks: Vec<MenuTrack> = Vec::new();
    let quick = quick_races(&vfs, &menu_cars, &menu_tracks, "ENGAF");

    let file = std::fs::File::open(oracle).unwrap();
    let (mut fields, mut quicks, mut mismatches) = (0, 0, Vec::new());
    let mut installed_checked = false;
    for line in std::io::BufReader::new(file).lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        match line["kind"].as_str().unwrap() {
            "installed" => {
                let expected: Vec<(String, Option<String>)> = (line["cars"].as_array().unwrap().iter())
                    .map(|pair| {
                        (
                            pair[0].as_str().unwrap().to_owned(),
                            pair[1].as_str().map(str::to_owned),
                        )
                    })
                    .collect();
                let actual: Vec<(String, Option<String>)> = cars.iter().map(|id| (id.clone(), group(id))).collect();
                assert_eq!(actual, expected, "available_cars differs from DemoAssets.installedCars");
                installed_checked = true;
            }
            "field" => {
                let field = match line["fieldType"].as_str().unwrap() {
                    "MIX" => FieldType::Mix,
                    "MATCH" => FieldType::Match,
                    other => panic!("unknown field type {other}"),
                };
                let launch = Launch {
                    track: "ENGAF".to_owned(),
                    car: line["player"].as_str().unwrap().to_owned(),
                    livery: None,
                    options: RaceOptions {
                        laps: 3,
                        difficulty: 1,
                        mode: mode(&line["mode"]),
                        opponents: line["opponents"].as_u64().unwrap() as u32,
                        field,
                        catch_up: true,
                    },
                    automatic: true,
                    opponent_ids: strings(&line["opponentIds"]),
                    cup: None,
                };
                let setup = race_setup(&launch, false, &tables, &shuffled);
                if setup.opponents != strings(&line["picked"]) {
                    mismatches.push(format!("{line}: Rust picked {:?}", setup.opponents));
                }
                assert_eq!(setup.opponent_count, setup.opponents.len());
                fields += 1;
            }
            "quick" => {
                let index = line["index"].as_u64().unwrap() as usize;
                let launch = quick.get(index).unwrap_or_else(|| panic!("no quick race {index}"));
                let same = launch.car == line["player"].as_str().unwrap()
                    && launch.options.mode == mode(&line["mode"])
                    && launch.options.opponents == line["opponents"].as_u64().unwrap() as u32
                    && launch.opponent_ids == strings(&line["opponentIds"]);
                let setup = race_setup(launch, false, &tables, &cars);
                if !same || setup.opponents != strings(&line["picked"]) {
                    mismatches.push(format!(
                        "{line}: Rust launched {launch:?}, picked {:?}",
                        setup.opponents
                    ));
                }
                quicks += 1;
            }
            other => panic!("unknown oracle line {other}"),
        }
    }
    assert!(installed_checked, "the oracle has no installed line");
    assert_eq!(quicks, quick.len(), "QUICK RACE has a different number of presets");
    println!(
        "field oracle: {} installed cars, {fields} fields, {quicks} quick races, {} mismatches",
        cars.len(),
        mismatches.len()
    );
    assert!(
        mismatches.is_empty(),
        "{} of {} fields differ:\n{}",
        mismatches.len(),
        fields + quicks,
        mismatches[..mismatches.len().min(10)].join("\n")
    );
    assert!(fields > 0);
}
