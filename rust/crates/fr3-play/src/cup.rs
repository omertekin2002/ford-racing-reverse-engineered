//! Shuffle Competition cups (`DATA/ASCII/COMP.DAT`, `:NAME COMPETITIONn`): a port of the TypeScript build's
//! `engine/src/game/cupSession.ts`. Pure state, no I/O: the cups' definitions, which of them this build can play, and
//! a cup in progress with its rounds, points and standings. `tests/cup_oracle.rs` replays what
//! `engine/scripts/rust-oracle-cup.ts` writes.
//!
//! The data fixes each cup's car (`CAR_TYPE`), its five rivals (`:CAR`), its rounds (`TRACK`, `NUMBER_OF_LAPS`,
//! `GAMEPLAY_TYPE`) and its difficulty. It has no points table, so scoring, the standings' tie-breaks and what a
//! missing finisher scores are the TypeScript reimplementation's choices (docs/game-modes.md, "Cups"), shared here,
//! not byte-checked fr3.exe behaviour.

use std::fmt;

use fr3_formats::databases::{Competition, Database, DifficultyLevel};
use fr3_physics::race::{DRAFTING_CARS, ELIMINATION_CARS, OVERTAKE_CARS, RACELINE_CARS, RaceMode};

use crate::session::playable_mode;

/// Points per finishing place, 1st to 6th (`CUP_POINTS`). COMP.DAT has no points table; this scale is the
/// reimplementation's choice (docs/game-modes.md, "Cups").
pub const CUP_POINTS: [u32; 6] = [10, 8, 6, 4, 2, 1];

/// Where the cups are.
pub const COMP_DAT: &str = "DATA/ASCII/COMP.DAT";

/// Entrant id of the player in a cup field (the AI entrants use their car id).
pub const CUP_PLAYER_ID: &str = "player";

/// One race of a cup (`CupRound`).
#[derive(Clone, Debug, PartialEq)]
pub struct CupRound {
    pub track_id: String,
    pub laps: f64,
    /// COMP.DAT `GAMEPLAY_TYPE`, upper case (it may be a mode this build does not play).
    pub gameplay_id: String,
}

/// A cup as COMP.DAT defines it (`CupDefinition`).
#[derive(Clone, Debug, PartialEq)]
pub struct CupDefinition {
    /// `:NAME`, e.g. `COMPETITION2`.
    pub id: String,
    /// The number at the end of the name (`COMPETITION2` -> 2), 0 without one.
    pub number: u64,
    /// `:TYPE`, the title string key (`TXT_COMPETITION_TITLE_2`); the id without one.
    pub title_key: String,
    /// `:ICON_FILENAME`: `GRAPHICS\GAME\CMPICON\<icon>.PSD`.
    pub icon: Option<String>,
    /// `:CUP_FILENAME`: `GRAPHICS\GAME\CUPS\<cup>.PSD`.
    pub cup: Option<String>,
    /// `:DIFFICULTY_LEVEL`, `MEDIUM` without one.
    pub difficulty: DifficultyLevel,
    /// `:CAR_TYPE`: the car the player drives.
    pub player_car_id: String,
    /// The `:CAR` entries: the AI field, in file order.
    pub opponent_car_ids: Vec<String>,
    pub rounds: Vec<CupRound>,
}

/// One entrant of a cup's field (`CupEntrant`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CupEntrant {
    /// [`CUP_PLAYER_ID`] for the player, otherwise the AI car's id.
    pub id: String,
    pub car_id: String,
    pub is_player: bool,
}

/// One racer's line in a round's finishing order, as RCRES lists it (index 0 = 1st) (`CupFinisher`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CupFinisher {
    pub car_id: String,
    /// The row is the player's; `false` and unset are the same.
    pub is_player: bool,
}

/// A recorded round (`CupRoundResult`). The maps are lists in the order TypeScript's `Map`s hold them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CupRoundResult {
    /// Entrant ids in finishing order; entrants missing from the race are left out.
    pub order: Vec<String>,
    /// Each placed entrant's finishing place (its row, 1-based), in `order`'s order.
    pub places: Vec<(String, usize)>,
    /// Points each entrant scored this round (0 for entrants missing from `order`), in field order, an id listed once.
    pub points: Vec<(String, u32)>,
}

impl CupRoundResult {
    pub fn place_of(&self, id: &str) -> Option<usize> {
        self.places.iter().find(|(e, _)| e == id).map(|(_, place)| *place)
    }

    pub fn points_of(&self, id: &str) -> Option<u32> {
        self.points.iter().find(|(e, _)| e == id).map(|(_, points)| *points)
    }
}

/// A row of the standings (`CupStanding`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CupStanding {
    pub entrant: CupEntrant,
    pub points: u32,
    /// 1-based place in the standings.
    pub position: usize,
}

/// Why a cup cannot start or take a round: the messages TypeScript's `RangeError`s carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CupError(pub String);

impl fmt::Display for CupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CupError {}

/// `competitionNumber`: the digits that end `id`, 0 without any.
pub fn competition_number(id: &str) -> u64 {
    let digits = id.len() - id.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return 0;
    }
    // `Number("…")` of a long run of digits: the nearest double, then (here) saturated to an integer.
    id[id.len() - digits..].parse::<f64>().map_or(0, |n| n as u64)
}

/// `cupDefinitionFromCompetition`.
pub fn cup_definition(competition: &Competition) -> CupDefinition {
    let fields = &competition.fields;
    CupDefinition {
        id: competition.id.clone(),
        number: competition_number(&competition.id),
        title_key: (fields.competition_type.clone()).unwrap_or_else(|| competition.id.clone()),
        icon: fields.icon_filename.clone(),
        cup: fields.cup_filename.clone(),
        difficulty: fields.difficulty_level.unwrap_or(DifficultyLevel::Medium),
        player_car_id: fields.car_type.clone().unwrap_or_default(),
        opponent_car_ids: competition.cars.clone(),
        rounds: (competition.rounds.iter())
            .map(|round| CupRound {
                track_id: round.track_id.clone(),
                laps: round.laps,
                gameplay_id: round.gameplay_id.to_uppercase(),
            })
            .collect(),
    }
}

/// `cupDefinitions`: COMP.DAT's cups in file order (COMPETITION1..14).
pub fn cup_definitions(competitions: &Database<Competition>) -> Vec<CupDefinition> {
    competitions.values().map(cup_definition).collect()
}

/// `unsupportedCupModes`: the rounds' modes this build does not play (DUEL, ...), each once, in round order. A cup
/// with any of them stays locked rather than racing that round as another mode.
pub fn unsupported_cup_modes(cup: &CupDefinition) -> Vec<String> {
    let mut missing: Vec<String> = Vec::new();
    for round in &cup.rounds {
        if playable_mode(&round.gameplay_id).is_none() && !missing.contains(&round.gameplay_id) {
            missing.push(round.gameplay_id.clone());
        }
    }
    missing
}

/// The grid a mode always races (RULES.DAT MIN_CARS = MAX_CARS; `FIXED_GRID`); RACING and RACING_BOOST race any field.
fn fixed_grid(mode: RaceMode) -> Option<usize> {
    match mode {
        RaceMode::Elimination => Some(ELIMINATION_CARS),
        RaceMode::Raceline => Some(RACELINE_CARS),
        RaceMode::Overtake => Some(OVERTAKE_CARS),
        RaceMode::Drafting => Some(DRAFTING_CARS),
        _ => None,
    }
}

/// A fixed-grid round the cup's car and rivals do not fill (a cup round races its listed field, and the race refuses
/// any other size): `(the cup's grid, the grid that round races)`.
pub fn cup_grid_mismatch(cup: &CupDefinition) -> Option<(usize, usize)> {
    let grid = 1 + cup.opponent_car_ids.len();
    (cup.rounds.iter())
        .filter_map(|round| playable_mode(&round.gameplay_id).and_then(fixed_grid))
        .find(|&cars| cars != grid)
        .map(|cars| (grid, cars))
}

/// `isCupPlayable`: the cup has rounds, every round is a mode this build plays, no fixed-grid round lacks cars
/// ([`cup_grid_mismatch`]), and its car, rivals and tracks are installed (as `has_car` and `has_track` say).
pub fn is_cup_playable(cup: &CupDefinition, has_car: impl Fn(&str) -> bool, has_track: impl Fn(&str) -> bool) -> bool {
    !cup.rounds.is_empty()
        && unsupported_cup_modes(cup).is_empty()
        && cup_grid_mismatch(cup).is_none()
        && has_car(&cup.player_car_id)
        && cup.opponent_car_ids.iter().all(|id| has_car(id))
        && cup.rounds.iter().all(|round| has_track(&round.track_id))
}

/// `pointsForPlace`: [`CUP_POINTS`] for 1st to 6th, 0 for any other place.
pub fn points_for_place(place: usize) -> u32 {
    place
        .checked_sub(1)
        .and_then(|i| CUP_POINTS.get(i))
        .copied()
        .unwrap_or(0)
}

/// A cup in progress (`CupSession`): the field, the rounds raced so far and the standings.
#[derive(Clone, Debug)]
pub struct CupSession {
    pub definition: CupDefinition,
    /// The player, then the AI in `:CAR` order.
    pub entrants: Vec<CupEntrant>,
    results: Vec<CupRoundResult>,
}

impl CupSession {
    /// A cup at its first round; an error for a cup with no rounds or with a mode this build does not play.
    pub fn new(definition: CupDefinition) -> Result<CupSession, CupError> {
        if definition.rounds.is_empty() {
            return Err(CupError(format!("{} has no rounds", definition.id)));
        }
        let unsupported = unsupported_cup_modes(&definition);
        if !unsupported.is_empty() {
            return Err(CupError(format!(
                "{} needs unsupported modes: {}",
                definition.id,
                unsupported.join(", ")
            )));
        }
        let mut entrants = vec![CupEntrant {
            id: CUP_PLAYER_ID.to_owned(),
            car_id: definition.player_car_id.clone(),
            is_player: true,
        }];
        entrants.extend(definition.opponent_car_ids.iter().map(|car| CupEntrant {
            id: car.clone(),
            car_id: car.clone(),
            is_player: false,
        }));
        Ok(CupSession {
            definition,
            entrants,
            results: Vec::new(),
        })
    }

    /// Index of the next round to race (the number of rounds raced).
    pub fn round_index(&self) -> usize {
        self.results.len()
    }

    pub fn round_count(&self) -> usize {
        self.definition.rounds.len()
    }

    /// The next round to race and its mode, or `None` once the cup is finished.
    pub fn current_round(&self) -> Option<(&CupRound, RaceMode)> {
        let round = self.definition.rounds.get(self.results.len())?;
        playable_mode(&round.gameplay_id).map(|mode| (round, mode))
    }

    pub fn finished(&self) -> bool {
        self.results.len() >= self.definition.rounds.len()
    }

    pub fn rounds(&self) -> &[CupRoundResult] {
        &self.results
    }

    /// `recordRound`: the current round's finishing order (RCRES order, 1st first; ELIMINATION's knock-outs already
    /// in their locked places). The player row is the first one flagged `is_player`, or else the first with the
    /// player's car; every other row claims the first unplaced AI entrant with its car (ids compare ignoring case). A
    /// row that matches no entrant still holds its place (nobody moves up into it), and entrants with no row score
    /// nothing for the round.
    pub fn record_round(&mut self, finishers: &[CupFinisher]) -> Result<&CupRoundResult, CupError> {
        if self.finished() {
            return Err(CupError(format!("{} is already finished", self.definition.id)));
        }
        let player_car = self.definition.player_car_id.to_lowercase();
        let player_row = (finishers.iter().position(|row| row.is_player))
            .or_else(|| finishers.iter().position(|row| row.car_id.to_lowercase() == player_car));
        let mut order: Vec<String> = Vec::new();
        let mut places: Vec<(String, usize)> = Vec::new();
        for (index, row) in finishers.iter().enumerate() {
            let entrant = if Some(index) == player_row {
                Some(&self.entrants[0])
            } else {
                let car = row.car_id.to_lowercase();
                (self.entrants.iter()).find(|e| {
                    !e.is_player && !places.iter().any(|(id, _)| *id == e.id) && e.car_id.to_lowercase() == car
                })
            };
            let Some(entrant) = entrant else { continue };
            order.push(entrant.id.clone());
            places.push((entrant.id.clone(), index + 1));
        }
        Ok(self.push_round(order, places))
    }

    /// `CupSession.restore`: a session rebuilt from saved rounds, each the entrant ids in finishing order with `None`
    /// for a row that matched no entrant (it still holds its place). The rounds are scored as [`Self::record_round`]
    /// scores them. An error for a cup [`Self::new`] refuses, more rounds than the cup has, more places than the
    /// field has, an id outside the field, or an entrant placed twice.
    pub fn restore(definition: CupDefinition, rounds: &[Vec<Option<String>>]) -> Result<CupSession, CupError> {
        let mut session = CupSession::new(definition)?;
        let id = session.definition.id.clone();
        if rounds.len() > session.round_count() {
            return Err(CupError(format!("{id} has only {} rounds", session.round_count())));
        }
        for saved in rounds {
            if saved.len() > session.entrants.len() {
                return Err(CupError(format!("{id}: place {} is out of range", saved.len())));
            }
            let mut order: Vec<String> = Vec::new();
            let mut places: Vec<(String, usize)> = Vec::new();
            for (index, entrant) in saved.iter().enumerate() {
                let Some(entrant) = entrant else { continue };
                if !session.entrants.iter().any(|e| e.id == *entrant) {
                    return Err(CupError(format!("{id}: {entrant} is not in the field")));
                }
                if places.iter().any(|(placed, _)| placed == entrant) {
                    return Err(CupError(format!("{id}: {entrant} is placed twice")));
                }
                order.push(entrant.clone());
                places.push((entrant.clone(), index + 1));
            }
            session.push_round(order, places);
        }
        Ok(session)
    }

    fn push_round(&mut self, order: Vec<String>, places: Vec<(String, usize)>) -> &CupRoundResult {
        let mut points: Vec<(String, u32)> = Vec::new();
        for entrant in &self.entrants {
            let place = places.iter().find(|(id, _)| *id == entrant.id).map(|(_, place)| *place);
            let scored = place.map_or(0, points_for_place);
            // A `Map`: an id already set keeps its position and takes the new value.
            match points.iter_mut().find(|(id, _)| *id == entrant.id) {
                Some(slot) => slot.1 = scored,
                None => points.push((entrant.id.clone(), scored)),
            }
        }
        self.results.push(CupRoundResult { order, places, points });
        self.results.last().expect("just pushed")
    }

    /// `placeIn`: the entrant's place (1-based) in round `round`, if that round was raced and the entrant placed.
    pub fn place_in(&self, round: usize, entrant: &str) -> Option<usize> {
        self.results.get(round)?.place_of(entrant)
    }

    /// `pointsOf`: the entrant's points over the rounds raced.
    pub fn points_of(&self, entrant: &str) -> u32 {
        self.results.iter().map(|r| r.points_of(entrant).unwrap_or(0)).sum()
    }

    /// `standings`, best first: most points; then count-back (more 1st places, then more 2nd places, ...); then the
    /// better place in the latest round raced, then the round before, and so on (a place beats no place); then the
    /// field order (the player, then COMP.DAT's `:CAR` order), which only decides entrants that never finished a round.
    pub fn standings(&self) -> Vec<CupStanding> {
        struct Row<'a> {
            entrant: &'a CupEntrant,
            slot: usize,
            points: u32,
            places: Vec<Option<usize>>,
        }
        let mut rows: Vec<Row<'_>> = (self.entrants.iter().enumerate())
            .map(|(slot, entrant)| Row {
                entrant,
                slot,
                points: self.points_of(&entrant.id),
                places: self.results.iter().map(|r| r.place_of(&entrant.id)).collect(),
            })
            .collect();
        let place_count = (self.results.iter())
            .flat_map(|r| r.places.iter().map(|(_, place)| *place))
            .fold(CUP_POINTS.len(), usize::max);
        rows.sort_by(|a, b| {
            b.points
                .cmp(&a.points)
                .then_with(|| {
                    let count = |row: &Row<'_>, place: usize| row.places.iter().filter(|p| **p == Some(place)).count();
                    (1..=place_count)
                        .map(|place| count(b, place).cmp(&count(a, place)))
                        .find(|o| o.is_ne())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| {
                    (0..self.results.len())
                        .rev()
                        .map(|round| match (a.places[round], b.places[round]) {
                            (Some(x), Some(y)) => x.cmp(&y),
                            (Some(_), None) => std::cmp::Ordering::Less,
                            (None, Some(_)) => std::cmp::Ordering::Greater,
                            (None, None) => std::cmp::Ordering::Equal,
                        })
                        .find(|o| o.is_ne())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then(a.slot.cmp(&b.slot))
        });
        (rows.into_iter().enumerate())
            .map(|(index, row)| CupStanding {
                entrant: row.entrant.clone(),
                points: row.points,
                position: index + 1,
            })
            .collect()
    }

    /// `playerPosition`: the player's place in the standings (1-based).
    pub fn player_position(&self) -> usize {
        (self.standings().iter())
            .position(|row| row.entrant.is_player)
            .map_or(0, |i| i + 1)
    }
}

/// A cup round to race straight away (`?cup=COMPETITIONn&round=k` in the page, `--cup COMPETITIONn --round k`
/// natively).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CupLaunch {
    /// The cup's `:NAME` (any case).
    pub cup: String,
    /// 1-based.
    pub round: usize,
}

impl CupLaunch {
    /// The launch the `cup` and `round` parameters ask for: none without either, round 1 without `round`, an error
    /// for a `round` that is not a whole number from 1 or that comes without `cup`.
    pub fn parse(cup: Option<&str>, round: Option<&str>) -> Result<Option<CupLaunch>, String> {
        let round = match round {
            Some(text) => Some(
                (text.trim().parse::<usize>().ok())
                    .filter(|k| *k >= 1)
                    .ok_or_else(|| format!("round={text}: a round number from 1"))?,
            ),
            None => None,
        };
        match (cup.map(str::trim).filter(|c| !c.is_empty()), round) {
            (Some(cup), round) => Ok(Some(CupLaunch {
                cup: cup.to_owned(),
                round: round.unwrap_or(1),
            })),
            (None, Some(_)) => Err("round needs a cup (cup=COMPETITIONn)".to_owned()),
            (None, None) => Ok(None),
        }
    }
}

/// The race of `launch`'s round, as the TypeScript menus launch it (`launchCupRound`): the cup's car, its rivals as a
/// fixed field (the installed ones, in `:CAR` order), the round's track, laps and mode, and the cup's difficulty, with
/// catch-up on. `cars` are the cars the player may drive, `pool` those the AI may race, `tracks` the tracks there are
/// (ids compare ignoring case, and the race takes their spelling); the rest of `base` (gearbox, autopilot) is kept.
/// An error, and no race, for a cup COMP.DAT lacks, a locked one ([`is_cup_playable`]), or a round it does not have.
pub fn cup_round_setup(
    definitions: &[CupDefinition],
    launch: &CupLaunch,
    tables: &crate::session::Tables,
    cars: &[String],
    pool: &[String],
    tracks: &[String],
    base: &crate::session::RaceSetup,
) -> Result<crate::session::RaceSetup, String> {
    let find = |list: &[String], id: &str| list.iter().find(|i| i.eq_ignore_ascii_case(id)).cloned();
    let cup = (definitions.iter())
        .find(|cup| cup.id.eq_ignore_ascii_case(&launch.cup))
        .ok_or_else(|| format!("cup={}: COMP.DAT has no such cup", launch.cup))?;
    let unsupported = unsupported_cup_modes(cup);
    if !unsupported.is_empty() {
        return Err(format!(
            "cup={}: locked, it needs modes this build does not play ({})",
            cup.id,
            unsupported.join(", ")
        ));
    }
    if let Some((grid, cars)) = cup_grid_mismatch(cup) {
        return Err(format!(
            "cup={}: locked, a round races {cars} cars but the cup lists {grid}",
            cup.id
        ));
    }
    let has_car = |id: &str| find(cars, id).is_some() || (id != cup.player_car_id && find(pool, id).is_some());
    if !is_cup_playable(cup, has_car, |id| find(tracks, id).is_some()) {
        let mut missing: Vec<String> = Vec::new();
        if find(cars, &cup.player_car_id).is_none() {
            missing.push(cup.player_car_id.clone());
        }
        missing.extend(
            (cup.opponent_car_ids.iter())
                .filter(|id| find(pool, id).is_none() && find(cars, id).is_none())
                .cloned(),
        );
        missing.extend(
            (cup.rounds.iter())
                .filter(|r| find(tracks, &r.track_id).is_none())
                .map(|r| r.track_id.clone()),
        );
        return Err(format!(
            "cup={}: locked, not installed: {}",
            cup.id,
            if missing.is_empty() {
                "its rounds".to_owned()
            } else {
                missing.join(", ")
            }
        ));
    }
    let round = (launch.round.checked_sub(1).and_then(|i| cup.rounds.get(i))).ok_or_else(|| {
        format!(
            "round={}: {} has rounds 1 to {}",
            launch.round,
            cup.id,
            cup.rounds.len()
        )
    })?;
    let mode = playable_mode(&round.gameplay_id).expect("a playable cup's modes parse");
    let car = find(cars, &cup.player_car_id).expect("a playable cup's car is installed");
    let mut field_cars = pool.to_vec();
    field_cars.extend(cars.iter().filter(|id| find(pool, id).is_none()).cloned());
    let request = crate::field::FieldRequest {
        mode,
        opponents: cup.opponent_car_ids.len() as u32,
        field: crate::ui::menu::FieldType::Mix,
        preset: &cup.opponent_car_ids,
        fixed: true,
    };
    let opponents = crate::field::menu_field(tables, &field_cars, &car, request);
    Ok(crate::session::RaceSetup {
        track: find(tracks, &round.track_id).expect("a playable cup's tracks are installed"),
        car,
        livery: None,
        opponent_count: opponents.len(),
        opponents,
        laps: round.laps,
        mode,
        difficulty: DifficultyLevel::ALL
            .iter()
            .position(|level| *level == cup.difficulty)
            .unwrap_or(1),
        catch_up: true,
        ..base.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(track: &str, mode: &str) -> CupRound {
        CupRound {
            track_id: track.to_owned(),
            laps: 2.0,
            gameplay_id: mode.to_owned(),
        }
    }

    fn cup(rounds: Vec<CupRound>) -> CupDefinition {
        CupDefinition {
            id: "COMPETITION7".to_owned(),
            number: 7,
            title_key: "TXT_COMPETITION_TITLE_7".to_owned(),
            icon: None,
            cup: None,
            difficulty: DifficultyLevel::Medium,
            player_car_id: "P".to_owned(),
            opponent_car_ids: ["A", "B", "C", "D", "E"].map(str::to_owned).to_vec(),
            rounds,
        }
    }

    fn three() -> CupDefinition {
        cup(vec![
            round("ENGAF", "RACING"),
            round("ICEAF", "ELIMINATION"),
            round("TMONZA", "OVERTAKE"),
        ])
    }

    fn rows(cars: &[&str]) -> Vec<CupFinisher> {
        (cars.iter())
            .map(|car| CupFinisher {
                car_id: (*car).to_owned(),
                is_player: false,
            })
            .collect()
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    fn saved(list: &[Option<&str>]) -> Vec<Option<String>> {
        list.iter().map(|id| id.map(str::to_owned)).collect()
    }

    fn order(session: &CupSession) -> Vec<String> {
        session.standings().into_iter().map(|row| row.entrant.id).collect()
    }

    #[test]
    fn the_points_table_scores_six_places() {
        assert_eq!(CUP_POINTS, [10, 8, 6, 4, 2, 1]);
        assert_eq!(
            (1..=7).map(points_for_place).collect::<Vec<_>>(),
            [10, 8, 6, 4, 2, 1, 0]
        );
        assert_eq!(points_for_place(0), 0);
        assert_eq!(competition_number("COMPETITION12"), 12);
        assert_eq!(competition_number("CUP"), 0);
    }

    #[test]
    fn unsupported_modes_lock_a_cup() {
        let mut duel = three();
        duel.rounds.push(round("ENGAF", "DUEL"));
        duel.rounds.push(round("ICEAF", "DUEL"));
        assert_eq!(unsupported_cup_modes(&duel), ids(&["DUEL"]));
        assert!(!is_cup_playable(&duel, |_| true, |_| true));
        // DRAFTING plays: a cup with DRAFTING rounds (COMPETITION10's) is not locked by them.
        let mut drafting = three();
        drafting.rounds.push(round("ENGAF", "DRAFTING"));
        assert!(unsupported_cup_modes(&drafting).is_empty());
        assert!(is_cup_playable(&drafting, |_| true, |_| true));
        // A fixed-grid round needs five rivals: the cup races its listed field, which the race would refuse.
        let mut short = drafting.clone();
        short.opponent_car_ids.pop();
        assert!(!is_cup_playable(&short, |_| true, |_| true));
        assert_eq!(cup_grid_mismatch(&short), Some((5, 6)));
        assert_eq!(cup_grid_mismatch(&drafting), None);
        let mut racing = cup(vec![round("ENGAF", "RACING")]);
        racing.opponent_car_ids.pop();
        assert!(is_cup_playable(&racing, |_| true, |_| true));
        let mut session = CupSession::new(drafting).unwrap();
        for _ in 0..3 {
            session.record_round(&rows(&["P"])).unwrap();
        }
        assert_eq!(
            session.current_round().map(|(r, m)| (r.track_id.as_str(), m)),
            Some(("ENGAF", RaceMode::Drafting))
        );
        assert!(is_cup_playable(&three(), |_| true, |_| true));
        assert!(!is_cup_playable(&three(), |car| car != "C", |_| true));
        assert!(!is_cup_playable(&three(), |_| true, |track| track != "ICEAF"));
        assert!(!is_cup_playable(&cup(Vec::new()), |_| true, |_| true));
        assert_eq!(
            CupSession::new(duel).unwrap_err().0,
            "COMPETITION7 needs unsupported modes: DUEL"
        );
        assert_eq!(
            CupSession::new(cup(Vec::new())).unwrap_err().0,
            "COMPETITION7 has no rounds"
        );
    }

    #[test]
    fn rows_match_the_player_then_the_first_unplaced_rival() {
        let mut session = CupSession::new(three()).unwrap();
        assert_eq!(
            session.current_round().map(|(r, m)| (r.track_id.as_str(), m)),
            Some(("ENGAF", RaceMode::Racing))
        );
        // The player row by car (any case), an unknown car holding 3rd, a missing rival scoring nothing.
        let result = session
            .record_round(&rows(&["b", "p", "NOPE", "A", "C", "E"]))
            .unwrap()
            .clone();
        assert_eq!(result.order, ids(&["B", "player", "A", "C", "E"]));
        assert_eq!(result.place_of("A"), Some(4));
        assert_eq!(result.points_of("D"), Some(0));
        assert_eq!(session.points_of(CUP_PLAYER_ID), 8);
        assert_eq!(session.place_in(0, CUP_PLAYER_ID), Some(2));
        assert_eq!(session.place_in(0, "D"), None);
        assert_eq!(session.place_in(1, CUP_PLAYER_ID), None);
        // A flagged row is the player's whatever its car; the player's car then counts as a rival's.
        let mut flagged = rows(&["A", "P", "B"]);
        flagged[2].is_player = true;
        let result = session.record_round(&flagged).unwrap().clone();
        assert_eq!(result.order, ids(&["A", "player"]));
        assert_eq!(result.place_of(CUP_PLAYER_ID), Some(3));
        // A car twice: the second row finds no unplaced entrant with it.
        let result = session.record_round(&rows(&["A", "A", "P"])).unwrap().clone();
        assert_eq!(result.order, ids(&["A", "player"]));
        assert!(session.finished());
        assert!(session.current_round().is_none());
        assert_eq!(
            session.record_round(&rows(&["P"])).unwrap_err().0,
            "COMPETITION7 is already finished"
        );
    }

    #[test]
    fn restore_scores_saved_rounds_and_refuses_bad_ones() {
        let restored = CupSession::restore(three(), &[saved(&[Some("B"), Some("player"), None, Some("A")])]).unwrap();
        let mut live = CupSession::new(three()).unwrap();
        live.record_round(&rows(&["B", "P", "NOPE", "A"])).unwrap();
        assert_eq!(restored.rounds(), live.rounds());
        assert_eq!(restored.standings(), live.standings());
        let error = |rounds: &[Vec<Option<String>>]| CupSession::restore(three(), rounds).unwrap_err().0;
        let full = saved(&[Some("player")]);
        assert_eq!(
            error(&[full.clone(), full.clone(), full.clone(), full]),
            "COMPETITION7 has only 3 rounds"
        );
        assert_eq!(
            error(&[saved(&[None, None, None, None, None, None, Some("A")])]),
            "COMPETITION7: place 7 is out of range"
        );
        assert_eq!(
            error(&[saved(&[Some("PLAYER")])]),
            "COMPETITION7: PLAYER is not in the field"
        );
        assert_eq!(
            error(&[saved(&[Some("A"), Some("A")])]),
            "COMPETITION7: A is placed twice"
        );
        assert_eq!(CupSession::restore(three(), &[]).unwrap().round_index(), 0);
    }

    #[test]
    fn standings_break_ties_by_points_count_back_latest_round_then_field_order() {
        let restore = |rounds: &[&[Option<&str>]]| {
            let rounds: Vec<_> = rounds.iter().map(|r| saved(r)).collect();
            CupSession::restore(three(), &rounds).unwrap()
        };
        // Points first: A 10, player 8, B 6.
        let s = restore(&[&[Some("A"), Some("player"), Some("B")]]);
        assert_eq!(order(&s)[..3], ids(&["A", "player", "B"]));
        assert_eq!(s.player_position(), 2);
        // Count-back: A 1st (10) and absent; B 2nd (8) then 5th (2). Both have 10; A's win puts it ahead.
        let s = restore(&[&[Some("A"), Some("B")], &[None, None, None, None, Some("B")]]);
        assert_eq!(s.points_of("A"), 10);
        assert_eq!(s.points_of("B"), 10);
        assert_eq!(order(&s)[..2], ids(&["A", "B"]), "A has a win, B none");
        // Same points and same places, so the latest round decides: B is 1st in round 2.
        let s = restore(&[&[Some("A"), Some("B")], &[Some("B"), Some("A")]]);
        assert_eq!(s.points_of("A"), s.points_of("B"));
        assert_eq!(order(&s)[..2], ids(&["B", "A"]));
        // A place beats no place in the latest round: C won round 1 and D round 2, both 10 points and one win; D
        // placed in the latest round and C did not.
        let s = restore(&[&[Some("C")], &[Some("D")]]);
        assert_eq!(order(&s)[..2], ids(&["D", "C"]));
        // A place with no points (7th+ cannot happen in a saved round; a live row can) still beats no place.
        let mut live = CupSession::new(three()).unwrap();
        live.record_round(&rows(&["X", "X", "X", "X", "X", "X", "E"])).unwrap();
        assert_eq!(live.place_in(0, "E"), Some(7));
        assert_eq!(order(&live)[0], "E");
        // Nobody raced: field order.
        let s = restore(&[]);
        assert_eq!(order(&s), ids(&["player", "A", "B", "C", "D", "E"]));
        assert_eq!(
            s.standings().iter().map(|r| r.position).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5, 6]
        );
    }
}
