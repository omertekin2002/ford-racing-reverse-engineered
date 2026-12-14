//! Replays the TypeScript engine's cup rules (`engine/src/game/cupSession.ts`), as written by
//! `engine/scripts/rust-oracle-cup.ts` to the file named by `FR3_TS_CUP_ORACLE`: every COMP.DAT cup must read as the
//! same definition, need the same unsupported modes and be playable exactly when the TypeScript menus offer it, and
//! every fuzzed season (new or restored sessions, recorded rounds, their errors) must leave `fr3_play::cup::CupSession`
//! in the same state: round results, points, places, standings and the player's position. Every state's save
//! (`saveCupProgress`, `engine/src/game/cupProgress.ts`) must be written byte for byte by
//! `fr3_play::cup_progress::cup_progress_json`, and every saved value the oracle lists (the seasons' saves, each kind
//! of bad save, valid ones written in other ways) must be accepted or refused by `parse_cup_progress` exactly as
//! `parseCupProgress` does, an accepted one restoring the same rounds and state. Skipped without `game/` or its
//! oracle, except under CI, where either one missing is a failure.

use std::io::BufRead;
use std::path::Path;

use fr3_formats::databases::{DifficultyLevel, parse_competitions};
use fr3_play::cup::{
    COMP_DAT, CupDefinition, CupError, CupFinisher, CupRound, CupRoundResult, CupSession, cup_definitions,
    is_cup_playable, unsupported_cup_modes,
};
use fr3_play::cup_progress::{cup_progress_json, parse_cup_progress};
use fr3_play::menu::{available_cars, available_tracks};
use fr3_play::session::{Tables, read_text};
use fr3_play::ui::menu::MenuCup;
use fr3_vfs::DirVfs;
use serde_json::{Value, json};

/// A JSON number as JavaScript's `JSON.stringify` writes it: whole numbers without a fraction.
fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

fn definition_json(d: &CupDefinition) -> Value {
    json!({
        "id": d.id, "number": d.number, "titleKey": d.title_key, "icon": d.icon, "cup": d.cup,
        "difficulty": d.difficulty.name(), "playerCarId": d.player_car_id, "opponentCarIds": d.opponent_car_ids,
        "rounds": d.rounds.iter().map(|r| json!({
            "trackId": r.track_id, "laps": number(r.laps), "gameplayId": r.gameplay_id,
        })).collect::<Vec<_>>(),
    })
}

fn definition_from_json(value: &Value) -> CupDefinition {
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    CupDefinition {
        id: text("id").unwrap(),
        number: value["number"].as_u64().unwrap(),
        title_key: text("titleKey").unwrap(),
        icon: text("icon"),
        cup: text("cup"),
        difficulty: (DifficultyLevel::ALL.into_iter())
            .find(|level| level.name() == value["difficulty"].as_str().unwrap())
            .unwrap(),
        player_car_id: text("playerCarId").unwrap(),
        opponent_car_ids: strings(&value["opponentCarIds"]),
        rounds: (value["rounds"].as_array().unwrap().iter())
            .map(|r| CupRound {
                track_id: r["trackId"].as_str().unwrap().to_owned(),
                laps: r["laps"].as_f64().unwrap(),
                gameplay_id: r["gameplayId"].as_str().unwrap().to_owned(),
            })
            .collect(),
    }
}

fn strings(value: &Value) -> Vec<String> {
    (value.as_array().unwrap().iter())
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

fn result_json(result: &CupRoundResult) -> Value {
    json!({
        "order": result.order,
        "places": result.places.iter().map(|(id, place)| json!([id, place])).collect::<Vec<_>>(),
        "points": result.points.iter().map(|(id, points)| json!([id, points])).collect::<Vec<_>>(),
    })
}

fn state_json(session: &CupSession) -> Value {
    let ids: Vec<&str> = (session.entrants.iter().map(|e| e.id.as_str()))
        .chain(["nobody"])
        .collect();
    json!({
        "roundIndex": session.round_index(),
        "roundCount": session.round_count(),
        "finished": session.finished(),
        "currentRound": session.current_round().map(|(r, mode)| json!({
            "trackId": r.track_id, "laps": number(r.laps), "gameplayId": r.gameplay_id, "mode": mode.name(),
        })),
        "entrants": session.entrants.iter().map(|e| json!([e.id, e.car_id, e.is_player])).collect::<Vec<_>>(),
        "rounds": session.rounds().iter().map(result_json).collect::<Vec<_>>(),
        "pointsOf": ids.iter().map(|id| json!([id, session.points_of(id)])).collect::<Vec<_>>(),
        "placeIn": ids.iter().map(|id| json!([id, (0..=session.round_count())
            .map(|r| session.place_in(r, id)).collect::<Vec<_>>()])).collect::<Vec<_>>(),
        "standings": session.standings().iter()
            .map(|s| json!([s.entrant.id, s.points, s.position])).collect::<Vec<_>>(),
        "playerPosition": session.player_position(),
        "save": cup_progress_json(session),
    })
}

fn saved_rounds(value: &Value) -> Vec<Vec<Option<String>>> {
    (value.as_array().unwrap().iter())
        .map(|round| {
            (round.as_array().unwrap().iter())
                .map(|id| id.as_str().map(str::to_owned))
                .collect()
        })
        .collect()
}

/// A step's outcome as the oracle writes it.
fn outcome(step: &Value, run: Result<Option<Value>, CupError>, session: Option<&CupSession>) -> Value {
    let mut out = step.clone();
    let fields = out.as_object_mut().unwrap();
    fields.remove("result");
    fields.remove("state");
    fields.remove("error");
    match run {
        Ok(result) => {
            fields.insert("result".to_owned(), result.unwrap_or(Value::Null));
            fields.insert("state".to_owned(), state_json(session.unwrap()));
        }
        Err(error) => {
            fields.insert("error".to_owned(), json!(error.0));
        }
    }
    out
}

/// Replays one season's steps; returns the steps as Rust ran them and the rounds it replayed.
fn replay(definition: &CupDefinition, steps: &[Value]) -> (Vec<Value>, usize) {
    let mut out = Vec::new();
    let mut rounds = 0;
    let mut session: Option<CupSession> = None;
    for step in steps {
        match step["op"].as_str().unwrap() {
            "new" => {
                let run = CupSession::new(definition.clone()).map(|s| {
                    session = Some(s);
                    None
                });
                out.push(outcome(step, run, session.as_ref()));
            }
            "restore" => {
                let saved = saved_rounds(&step["rounds"]);
                let run = CupSession::restore(definition.clone(), &saved).map(|s| {
                    rounds += saved.len();
                    session = Some(s);
                    None
                });
                out.push(outcome(step, run, session.as_ref()));
            }
            "record" => {
                let finishers: Vec<CupFinisher> = (step["finishers"].as_array().unwrap().iter())
                    .map(|row| CupFinisher {
                        car_id: row["carId"].as_str().unwrap().to_owned(),
                        is_player: row["isPlayer"].as_bool() == Some(true),
                    })
                    .collect();
                let live = session.as_mut().expect("a record step after the session started");
                let run = live.record_round(&finishers).map(|result| Some(result_json(result)));
                if run.is_ok() {
                    rounds += 1;
                }
                out.push(outcome(step, run, session.as_ref()));
            }
            other => panic!("unknown step {other}"),
        }
        if out.last().unwrap().get("error").is_some() && step["op"] != "record" {
            break;
        }
    }
    (out, rounds)
}

#[test]
fn cups_match_the_typescript_engine() {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    let oracle = std::env::var_os("FR3_TS_CUP_ORACLE").filter(|path| Path::new(path).is_file());
    let (true, Some(oracle)) = (game.is_dir(), oracle) else {
        let reason = "needs game/ and FR3_TS_CUP_ORACLE pointing at engine/scripts/rust-oracle-cup.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "cup oracle test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the cup oracle test: it {reason}");
        return;
    };
    let vfs = DirVfs::open(&game).unwrap();
    let tables = Tables::load(&vfs).unwrap();
    let competitions = parse_competitions(&read_text(&vfs, COMP_DAT).unwrap()).unwrap();
    let definitions = cup_definitions(&competitions);
    let cars = available_cars(&vfs, &tables);
    let tracks = available_tracks(&vfs, &tables);
    let installed = |list: &[String], id: &str| list.iter().any(|i| i.eq_ignore_ascii_case(id));

    let file = std::fs::File::open(oracle).unwrap();
    let menu_cups: Vec<MenuCup> = (definitions.iter())
        .map(|definition| MenuCup {
            definition: definition.clone(),
            playable: is_cup_playable(definition, |id| installed(&cars, id), |id| installed(&tracks, id)),
        })
        .collect();
    let (mut cups, mut playable, mut seasons, mut steps, mut rounds) = (0, 0, 0, 0, 0);
    let (mut saves, mut accepted, mut writes) = (0, 0, 0);
    let mut classes: std::collections::BTreeMap<String, usize> = Default::default();
    let mut mismatches: Vec<String> = Vec::new();
    for line in std::io::BufReader::new(file).lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        match line["kind"].as_str().unwrap() {
            "cup" => {
                let Some(definition) = definitions.get(cups) else {
                    mismatches.push(format!("COMP.DAT has no cup {}: {line}", cups + 1));
                    cups += 1;
                    continue;
                };
                let actual = json!({
                    "kind": "cup",
                    "definition": definition_json(definition),
                    "unsupported": unsupported_cup_modes(definition),
                    "playable": is_cup_playable(definition, |id| installed(&cars, id), |id| installed(&tracks, id)),
                });
                if actual != line {
                    mismatches.push(format!("{line}\n  Rust: {actual}"));
                }
                playable += usize::from(actual["playable"] == true);
                cups += 1;
            }
            "season" => {
                let definition = definition_from_json(&line["definition"]);
                if definition_json(&definition) != line["definition"] {
                    mismatches.push(format!("definition does not round-trip: {}", line["definition"]));
                }
                let expected = line["steps"].as_array().unwrap();
                let (actual, replayed) = replay(&definition, expected);
                if actual != *expected {
                    let at = (actual.iter().zip(expected)).position(|(a, e)| a != e);
                    let detail = match at {
                        Some(i) => format!("step {i}:\n  TypeScript: {}\n  Rust:       {}", expected[i], actual[i]),
                        None => format!("{} steps, TypeScript has {}", actual.len(), expected.len()),
                    };
                    mismatches.push(format!("season {} of {}: {detail}", line["seed"], definition.id));
                }
                seasons += 1;
                steps += expected.len();
                rounds += replayed;
            }
            "save" => {
                let text = line["text"].as_str();
                let locked = strings(&line["locked"]);
                let offered: Vec<MenuCup> = (menu_cups.iter())
                    .map(|cup| MenuCup {
                        playable: cup.playable && !locked.contains(&cup.definition.id),
                        ..cup.clone()
                    })
                    .collect();
                let restored = parse_cup_progress(text, &offered).map(|r| {
                    json!({
                        "cupId": r.cup_id,
                        "rounds": r.rounds,
                        "state": state_json(&r.session),
                    })
                });
                let actual = json!({
                    "kind": "save", "class": line["class"], "text": line["text"], "locked": line["locked"],
                    "restored": restored,
                });
                if actual != line {
                    mismatches.push(format!("save {line}\n  Rust restored: {}", actual["restored"]));
                }
                saves += 1;
                accepted += usize::from(!actual["restored"].is_null());
                *classes.entry(line["class"].as_str().unwrap().to_owned()).or_default() += 1;
            }
            "write" => {
                let definition = definition_from_json(&line["definition"]);
                let session = CupSession::restore(definition, &saved_rounds(&line["rounds"])).unwrap();
                let text = cup_progress_json(&session);
                if text != line["text"].as_str().unwrap() {
                    mismatches.push(format!("write {}\n  Rust: {text}", line["text"]));
                }
                writes += 1;
            }
            other => panic!("unknown oracle line {other}"),
        }
    }
    assert_eq!(cups, definitions.len(), "the oracle has a different number of cups");
    println!(
        "cup oracle: {cups} cups ({playable} playable), {seasons} seasons, {steps} steps, {rounds} rounds replayed, \
         {saves} saves ({accepted} accepted; by class {classes:?}), {writes} writes, {} mismatches",
        mismatches.len()
    );
    assert!(
        mismatches.is_empty(),
        "{} differences:\n{}",
        mismatches.len(),
        mismatches[..mismatches.len().min(10)].join("\n")
    );
    assert!(seasons > 0 && rounds > 0);
    assert!(
        saves > 0 && accepted > 0 && accepted < saves && writes > 0,
        "the oracle lists saves and writes"
    );
}
