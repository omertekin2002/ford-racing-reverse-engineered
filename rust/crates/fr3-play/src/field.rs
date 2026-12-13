//! ROPT.UI OPPONENTS and FIELD: the AI cars a menu race runs against, picked as the TypeScript build's
//! `pickRaceField` (engine/src/app.ts) picks them. `tests/field_oracle.rs` replays what
//! `engine/scripts/rust-oracle-field.ts` writes for every installed car.

use fr3_physics::race::RaceMode;
use fr3_physics::sweep::SWEEP_LINEUP;

use crate::session::Tables;
use crate::ui::menu::FieldType;

/// The most AI cars a race has (ROPT.UI OPPONENTS' top), and how many ELIMINATION, RACELINE, OVERTAKE and DRAFTING
/// always race (`ELIMINATION_CARS`, `RACELINE_CARS`, `OVERTAKE_CARS`, `DRAFTING_CARS` less the player).
pub const MAX_FIELD: usize = 5;

/// What a race asks of its field (`RaceFieldRequest`).
#[derive(Clone, Copy, Debug)]
pub struct FieldRequest<'a> {
    pub mode: RaceMode,
    /// ROPT.UI OPPONENTS; ELIMINATION, RACELINE, OVERTAKE and DRAFTING ignore it.
    pub opponents: u32,
    pub field: FieldType,
    /// Cars that race first (a QUICK RACE preset's participants).
    pub preset: &'a [String],
    /// `fixedField`: `preset` is the whole field, as listed (a cup round).
    pub fixed: bool,
}

/// `pickSpread`: `count` picks spread evenly over `pool`.
pub fn pick_spread<T: Clone>(pool: &[T], count: usize) -> Vec<T> {
    let n = count.min(pool.len());
    (0..n)
        .map(|k| pool[((k as f64 + 0.5) * pool.len() as f64 / n as f64).floor() as usize].clone())
        .collect()
}

/// `pickRaceField`: the AI field, in grid order. Preset cars first (not the player's car, only installed ones), then
/// MIX: a spread over every other installed car, or MATCH: a spread over the player's CAR_GROUP_TYPE, topped up with
/// a spread over the other classes. `installed` is in the car database's order; ids compare exactly, as there.
pub fn pick_race_field<'g>(
    installed: &[String],
    group_of: impl Fn(&str) -> Option<&'g str>,
    player: &str,
    request: FieldRequest<'_>,
) -> Vec<String> {
    let is_installed = |id: &String| installed.contains(id);
    if request.fixed {
        return request.preset.iter().filter(|id| is_installed(id)).cloned().collect();
    }
    let count = match request.mode {
        RaceMode::Elimination | RaceMode::Raceline | RaceMode::Overtake | RaceMode::Drafting => MAX_FIELD,
        _ => (request.opponents as usize).min(MAX_FIELD),
    };
    let preset: Vec<String> = (request.preset.iter())
        .filter(|id| is_installed(id) && *id != player)
        .cloned()
        .collect();
    let others: Vec<String> = (installed.iter())
        .filter(|id| *id != player && !preset.contains(id))
        .cloned()
        .collect();
    let group = group_of(player);
    let (same_class, other_classes): (Vec<String>, Vec<String>) =
        others.iter().cloned().partition(|id| group_of(id) == group);
    let missing = count.saturating_sub(preset.len());
    let fill = match request.field {
        FieldType::Match => {
            let mut fill = pick_spread(&same_class, missing);
            if fill.len() < missing {
                fill.extend(pick_spread(&other_classes, missing - fill.len()));
            }
            fill
        }
        FieldType::Mix => pick_spread(&others, missing),
    };
    let mut field = preset;
    field.extend(fill);
    field.truncate(count);
    field
}

/// The cars a pack set's races pick their field from: its cars, and the sweep lineup's, whose models and AI limits its
/// base pack holds, so a pack set of a few cars still fills the five-car modes.
pub fn pack_set_pool(cars: &[String]) -> Vec<String> {
    let mut pool = cars.to_vec();
    for id in SWEEP_LINEUP {
        if !pool.iter().any(|car| car.eq_ignore_ascii_case(id)) {
            pool.push(id.to_owned());
        }
    }
    pool
}

/// The field a menu race on `cars` (the cars it may pick, in any order) runs: `cars` taken in the car database's
/// order, as `DemoAssets.installedCars` lists them, so a pack set's own order does not change who races. Ids are
/// upper-cased, as `available_cars` and pack manifests list them.
pub fn menu_field(tables: &Tables, cars: &[String], player: &str, request: FieldRequest<'_>) -> Vec<String> {
    let installed: Vec<(String, Option<&str>)> = (tables.vehicles.cars.values())
        .filter(|car| cars.iter().any(|id| id.eq_ignore_ascii_case(&car.id)))
        .map(|car| (car.id.to_uppercase(), car.fields.car_group_type.as_deref()))
        .collect();
    let ids: Vec<String> = installed.iter().map(|(id, _)| id.clone()).collect();
    let group_of = |id: &str| {
        (installed.iter()).find(|(i, _)| i == id).map_or_else(
            || {
                (tables.vehicles.cars.values())
                    .find(|car| car.id.eq_ignore_ascii_case(id))
                    .and_then(|car| car.fields.car_group_type.as_deref())
            },
            |(_, group)| *group,
        )
    };
    let preset: Vec<String> = request.preset.iter().map(|id| id.to_uppercase()).collect();
    let request = FieldRequest {
        preset: &preset,
        ..request
    };
    pick_race_field(&ids, group_of, &player.to_uppercase(), request)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    /// `pickRaceField`'s test in engine/tests/app.test.ts, on its cars but with P in a class of its own (MATCH is then
    /// all top-up), plus A1 as the player for the class cases.
    #[test]
    fn spreads_mix_fills_match_from_the_class_first_and_keeps_presets() {
        let installed = ids(&["A1", "B1", "P", "A2", "C1", "B2", "A3", "C2"]);
        let group_of = |id: &str| ["A", "B", "C", "P"].into_iter().find(|g| id.starts_with(g));
        let pick = |mode, opponents, field, preset: &[&str], fixed, player: &str| {
            let preset = ids(preset);
            let request = FieldRequest {
                mode,
                opponents,
                field,
                preset: &preset,
                fixed,
            };
            pick_race_field(&installed, group_of, player, request)
        };
        let racing = |opponents, field| pick(RaceMode::Racing, opponents, field, &[], false, "P");
        // P is in class "P" alone here, unlike the TypeScript test's class A: MATCH is then all top-up.
        assert_eq!(racing(3, FieldType::Mix), ids(&["B1", "C1", "A3"]));
        assert_eq!(racing(5, FieldType::Mix), ids(&["A1", "A2", "C1", "B2", "C2"]));
        assert_eq!(racing(9, FieldType::Mix), racing(5, FieldType::Mix));
        assert_eq!(racing(0, FieldType::Mix), Vec::<String>::new());
        assert_eq!(racing(5, FieldType::Match), racing(5, FieldType::Mix));
        let a1 = |opponents, field| pick(RaceMode::Racing, opponents, field, &[], false, "A1");
        // A1's class: A2 and A3, then the other classes' spread.
        assert_eq!(a1(2, FieldType::Match), ids(&["A2", "A3"]));
        assert_eq!(a1(4, FieldType::Match), ids(&["A2", "A3", "P", "B2"]));
        for mode in [
            RaceMode::Elimination,
            RaceMode::Raceline,
            RaceMode::Overtake,
            RaceMode::Drafting,
        ] {
            assert_eq!(pick(mode, 1, FieldType::Match, &[], false, "P").len(), 5);
        }
        assert_eq!(
            pick(RaceMode::Racing, 3, FieldType::Mix, &["C2", "P", "NOPE"], false, "P"),
            ids(&["C2", "B1", "B2"])
        );
        assert_eq!(
            pick(RaceMode::Racing, 1, FieldType::Mix, &["C2", "C1"], false, "P"),
            ids(&["C2"])
        );
        assert_eq!(
            pick(RaceMode::Racing, 1, FieldType::Mix, &["P", "B2", "NOPE"], true, "P"),
            ids(&["P", "B2"])
        );
    }

    #[test]
    fn a_pack_set_pool_adds_the_sweep_lineup_once() {
        let pool = pack_set_pool(&ids(&["GT90", "ford_gt"]));
        assert_eq!(pool[..2], ids(&["GT90", "ford_gt"]));
        assert_eq!(pool.len(), 2 + SWEEP_LINEUP.len() - 1);
        assert!(
            SWEEP_LINEUP
                .iter()
                .all(|id| pool.iter().any(|c| c.eq_ignore_ascii_case(id)))
        );
    }

    #[test]
    fn pick_spread_matches_the_typescript_examples() {
        assert_eq!(pick_spread(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 3), vec![2, 6, 9]);
        assert_eq!(pick_spread(&[1, 2], 5), vec![1, 2]);
    }
}
