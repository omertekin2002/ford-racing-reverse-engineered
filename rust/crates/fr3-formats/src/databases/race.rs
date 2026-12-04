//! The race and career databases: `GAMEDATA.DAT`, the `DIFFMULT/` multipliers, `GAMEPLAY/RULES.DAT`, the
//! `GAMEPLAY/*.DAT` race definitions and quick races, `WORLD.DAT`, `COMP.DAT`, the `REWARD/` objectives and
//! `UNLOCK/UNLOCK.DAT`: lines 1159–1262 and 1489–1606 of `databases.ts`.

use super::Error;
use super::grammar::{
    Database, Directives, TextRow, arity, boolean, fail, fields, id, identifier, inline, integer,
    is_js_line_terminator, is_js_whitespace, mark, read_database_text, records, scalar, tagged, whole,
};
use super::tracks::{DifficultyLevel, difficulty_id};
use super::vehicles::numeric_row;
use crate::js_map::JsMap;

schema! {
    /// `GAMEDATA.DAT`'s two-player catch-up values, before the difficulty levels. Every field is set.
    GameFields {
        "MULTIPLAYER_CATCHUP_LEADER_POWER_ADJUSTMENT" => multiplayer_catchup_leader_power_adjustment: scalar,
        "MULTIPLAYER_CATCHUP_LOSER_POWER_ADJUSTMENT" => multiplayer_catchup_loser_power_adjustment: scalar,
        "MULTIPLAYER_CATCHUP_MIN_RANGE" => multiplayer_catchup_min_range: scalar,
        "MULTIPLAYER_CATCHUP_MAX_RANGE" => multiplayer_catchup_max_range: scalar,
    }
}

schema! {
    /// A `GAMEDATA.DAT` difficulty level's AI and catch-up values. Every field is set.
    AiFields {
        "DIFFICULTY_LINE_VARIATION" => difficulty_line_variation: scalar,
        "DIFFICULTY_OVERTAKE_CLEARANCE" => difficulty_overtake_clearance: scalar,
        "CATCHUP_ADDITIONAL_START_POWER" => catchup_additional_start_power: scalar,
        "CATCHUP_SUBTRACTIVE_START_POWER" => catchup_subtractive_start_power: scalar,
        "CATCHUP_ADDITIONAL_POWER" => catchup_additional_power: scalar,
        "CATCHUP_SUBTRACTIVE_POWER" => catchup_subtractive_power: scalar,
        "AI_OVERTAKE_POWER_MODIFIER" => ai_overtake_power_modifier: scalar,
        "AI_DRAFTING_POWER_MODIFIER" => ai_drafting_power_modifier: scalar,
        "AI_RACELINE_POWER_BOOST" => ai_raceline_power_boost: scalar,
        "CATCHUP_RANGE_AHEAD" => catchup_range_ahead: scalar,
        "CATCHUP_RANGE_BEHIND" => catchup_range_behind: scalar,
        "CATCHUP_START_FADEOUT" => catchup_start_fadeout: scalar,
        "CATCHUP_STOP_FADEOUT" => catchup_stop_fadeout: scalar,
        "CATCHUP_PACK_SPREAD" => catchup_pack_spread: scalar,
        "CATCHUP_PACK_SHIFT" => catchup_pack_shift: scalar,
        "CATCHUP_PACK_RATE_OF_CHANGE_PER_LAP" => catchup_pack_rate_of_change_per_lap: scalar,
        "CAR_BASE_DIFFICULTY_LEVEL" => car_base_difficulty_level: scalar,
        "CAR_DIFFICULTY_LEVEL_SPREAD" => car_difficulty_level_spread: scalar,
    }
}

/// `GAMEDATA.DAT`.
#[derive(Clone, Debug, PartialEq)]
pub struct GameSettings {
    pub global: GameFields,
    /// Per level, in [`DifficultyLevel::ALL`] order.
    pub difficulty: [AiFields; 3],
}

/// Parses `GAMEDATA.DAT`, like TypeScript's `parseGameData`: the global fields, then `:DIFFICULTY_LEVEL` blocks for
/// `EASY`, `MEDIUM` and `HARD` in that order, then `:END`.
pub fn parse_game_data(text: &str) -> Result<GameSettings, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let global = fields(&mut input, &["DIFFICULTY_LEVEL"], &[])?;
    let mut level = |expected: DifficultyLevel| -> Result<AiFields, Error> {
        let row = inline(input.take(Some("DIFFICULTY_LEVEL"))?)?;
        if difficulty_id(row)? != expected {
            return Err(fail(row, format_args!("expected {} difficulty", expected.name())));
        }
        fields(&mut input, &["DIFFICULTY_LEVEL", "END"], &[])
    };
    let difficulty = [
        level(DifficultyLevel::Easy)?,
        level(DifficultyLevel::Medium)?,
        level(DifficultyLevel::Hard)?,
    ];
    input.end(true)?;
    Ok(GameSettings { global, difficulty })
}

/// Which `DIFFMULT/` file a multiplier table is, which sets its column count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DifficultyMultiplierKind {
    /// `SECONDS.DAT`: two columns.
    Seconds,
    /// `SKILLS.DAT`: three columns.
    Skills,
    /// `TIMEATTA.DAT`: one column.
    TimeAttack,
}

impl DifficultyMultiplierKind {
    pub const ALL: [Self; 3] = [Self::Seconds, Self::Skills, Self::TimeAttack];

    /// TypeScript's name for the kind, the file's stem.
    pub fn name(self) -> &'static str {
        match self {
            Self::Seconds => "SECONDS",
            Self::Skills => "SKILLS",
            Self::TimeAttack => "TIMEATTA",
        }
    }

    /// The values each row holds.
    pub fn columns(self) -> usize {
        match self {
            Self::Seconds => 2,
            Self::Skills => 3,
            Self::TimeAttack => 1,
        }
    }
}

/// Parses a `DIFFMULT/` table, like TypeScript's `parseDifficultyMultipliers`: exactly three untagged rows of reals,
/// one per level in [`DifficultyLevel::ALL`] order, with the kind's column count.
pub fn parse_difficulty_multipliers(text: &str, kind: DifficultyMultiplierKind) -> Result<[Vec<f64>; 3], Error> {
    let read = read_database_text(text)?;
    let ([easy, medium, hard], true) = (read.preamble.as_slice(), read.directives.is_empty()) else {
        return Err(Error::Parse(
            "Expected three untagged difficulty multiplier rows".to_owned(),
        ));
    };
    let columns = kind.columns();
    Ok([
        numeric_row(easy, columns)?,
        numeric_row(medium, columns)?,
        numeric_row(hard, columns)?,
    ])
}

schema! {
    /// A `GAMEPLAY/RULES.DAT` game mode's fields. Every field is set.
    RuleFields {
        "ICON_FILENAME" => icon_filename: id,
        "INGAME_TEXT_ENUM" => ingame_text_enum: id,
        "CUP_TEXT" => cup_text: id,
        "HELP" => help: id,
        "HOWTO" => howto: id,
        "DESCRIPTION_TEXT" => description_text: id,
        "SPEECH_TYPE" => speech_type: id,
        "MIN_CARS" => min_cars: whole,
        "MAX_CARS" => max_cars: whole,
        "MAX_LAPS" => max_laps: whole,
        "MULTIPLAYER" => multiplayer: boolean,
        "UNLOCKED" => unlocked: boolean,
    }
}

/// A `GAMEPLAY/RULES.DAT` game mode.
#[derive(Clone, Debug, PartialEq)]
pub struct RaceRule {
    pub id: String,
    pub fields: RuleFields,
}

/// Parses `GAMEPLAY/RULES.DAT`, like TypeScript's `parseRulesDatabase`: `:TYPE` records up to `:END`.
pub fn parse_rules_database(text: &str) -> Result<Database<RaceRule>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", false, |name, _, input| {
        Ok(RaceRule {
            id: name.to_owned(),
            fields: fields(input, &["TYPE", "END"], &[])?,
        })
    })
}

schema! {
    /// A race definition's own fields: `:TRACK` and `:GAMEPLAY` are required.
    RaceFields {
        "TRACK" => track: id,
        "GAMEPLAY" => gameplay: id,
        "NUMBER_OF_LAPS" => number_of_laps: whole,
    }
}

schema! {
    /// A `:PARTICIPANT`'s fields: `:CAR` and `:CONTROL` are required.
    ParticipantFields {
        "CAR" => car: id,
        "CONTROL" => control: id,
        "PLAYER_INDEX" => player_index: id,
        "TEAM" => team: whole,
    }
}

/// A car in a race.
#[derive(Clone, Debug, PartialEq)]
pub struct RaceParticipant {
    pub car_id: String,
    pub control: String,
    pub player_index: Option<String>,
    pub team: Option<f64>,
}

/// A `GAMEPLAY/*.DAT` race.
#[derive(Clone, Debug, PartialEq)]
pub struct RaceDefinition {
    pub track_id: String,
    pub gameplay_id: String,
    pub laps: Option<f64>,
    pub participants: Vec<RaceParticipant>,
}

/// A `GAMEPLAY/QRACE_*.DAT` quick race: a race whose lap count is set.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickRace {
    pub track_id: String,
    pub gameplay_id: String,
    pub laps: f64,
    pub participants: Vec<RaceParticipant>,
}

/// Parses a race, like TypeScript's `parseRaceDefinition`: the race's fields, then `:PARTICIPANT` blocks up to
/// `:END`.
pub fn parse_race_definition(text: &str) -> Result<RaceDefinition, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let race: RaceFields = fields(&mut input, &["PARTICIPANT", "END"], &["NUMBER_OF_LAPS"])?;
    let mut participants = Vec::new();
    while input.peek() != Some("END") {
        mark(input.take(Some("PARTICIPANT"))?)?;
        let participant: ParticipantFields = fields(&mut input, &["PARTICIPANT", "END"], &["PLAYER_INDEX", "TEAM"])?;
        participants.push(RaceParticipant {
            car_id: participant.car.unwrap_or_default(),
            control: participant.control.unwrap_or_default(),
            player_index: participant.player_index,
            team: participant.team,
        });
    }
    input.end(true)?;
    Ok(RaceDefinition {
        track_id: race.track.unwrap_or_default(),
        gameplay_id: race.gameplay.unwrap_or_default(),
        laps: race.number_of_laps,
        participants,
    })
}

/// Parses a quick race, like TypeScript's `parseQuickRace`: a race that must have `:NUMBER_OF_LAPS`.
pub fn parse_quick_race(text: &str) -> Result<QuickRace, Error> {
    let race = parse_race_definition(text)?;
    let laps = race
        .laps
        .ok_or_else(|| Error::Parse("Missing :NUMBER_OF_LAPS".to_owned()))?;
    Ok(QuickRace {
        track_id: race.track_id,
        gameplay_id: race.gameplay_id,
        laps,
        participants: race.participants,
    })
}

/// `WORLD.DAT`: the driver ratings' scores and the points a win earns per difficulty level, in `Map` order (a
/// repeated key keeps its first position and its last value).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldRatings {
    pub rating_scores: JsMap<String, f64>,
    pub difficulty_points: JsMap<DifficultyLevel, f64>,
}

/// Parses `WORLD.DAT`, like TypeScript's `parseWorldRatings`: `:DRIVER_RATING_SCORES` with its `:DRIVER_RATING`
/// name and score rows, then `:DRIVER_RATING_DIFFICULTY_LEVEL_POINTS` with its `:DIFFICULTY_LEVEL` rows, then `:END`.
pub fn parse_world_ratings(text: &str) -> Result<WorldRatings, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut rating_scores = JsMap::new();
    let mut difficulty_points = JsMap::new();
    mark(input.take(Some("DRIVER_RATING_SCORES"))?)?;
    while input.peek() == Some("DRIVER_RATING") {
        let row = inline(input.take(Some("DRIVER_RATING"))?)?;
        arity(row, 2)?;
        let name = identifier(row, 0)?;
        rating_scores.set(name, integer(row, 1)?);
    }
    mark(input.take(Some("DRIVER_RATING_DIFFICULTY_LEVEL_POINTS"))?)?;
    while input.peek() == Some("DIFFICULTY_LEVEL") {
        let row = inline(input.take(Some("DIFFICULTY_LEVEL"))?)?;
        arity(row, 2)?;
        let level = difficulty_id(&TextRow {
            line: row.line,
            tokens: row.tokens[..1].to_vec(),
        })?;
        difficulty_points.set(level, integer(row, 1)?);
    }
    input.end(true)?;
    Ok(WorldRatings {
        rating_scores,
        difficulty_points,
    })
}

schema! {
    /// A `COMP.DAT` competition's fields. Every field is set.
    CompetitionFields {
        "ICON_FILENAME" => icon_filename: id,
        "CUP_FILENAME" => cup_filename: id,
        "TYPE" => competition_type: id,
        "SPEECH_TYPE" => speech_type: id,
        "DIFFICULTY_LEVEL" => difficulty_level: difficulty = difficulty_id,
        "CAR_TYPE" => car_type: id,
    }
}

/// One race of a competition.
#[derive(Clone, Debug, PartialEq)]
pub struct CompetitionRound {
    pub track_id: String,
    pub laps: f64,
    pub gameplay_id: String,
}

/// A `COMP.DAT` competition (a cup).
#[derive(Clone, Debug, PartialEq)]
pub struct Competition {
    pub id: String,
    pub fields: CompetitionFields,
    pub cars: Vec<String>,
    pub rounds: Vec<CompetitionRound>,
}

/// Parses `COMP.DAT`, like TypeScript's `parseCompetitions`: `:NAME` records with their fields, their `:CAR`s and
/// their rounds (`:TRACK`, `:NUMBER_OF_LAPS`, `:GAMEPLAY_TYPE`), up to `:END`.
pub fn parse_competitions(text: &str) -> Result<Database<Competition>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "NAME", false, |name, _, input| {
        let fields = fields(input, &["CAR", "TRACK", "NAME", "END"], &[])?;
        let mut cars = Vec::new();
        let mut rounds = Vec::new();
        while input.peek() == Some("CAR") {
            cars.push(id(inline(input.take(Some("CAR"))?)?)?);
        }
        while input.peek() == Some("TRACK") {
            let track_id = id(inline(input.take(Some("TRACK"))?)?)?;
            let laps = whole(inline(input.take(Some("NUMBER_OF_LAPS"))?)?)?;
            let gameplay_id = id(inline(input.take(Some("GAMEPLAY_TYPE"))?)?)?;
            rounds.push(CompetitionRound {
                track_id,
                laps,
                gameplay_id,
            });
        }
        Ok(Competition {
            id: name.to_owned(),
            fields,
            cars,
            rounds,
        })
    })
}

schema! {
    /// A reward goal's optional fields.
    GoalFields {
        "NAME" => name: id,
        "DIFFICULTY_LEVEL" => difficulty_level: difficulty = difficulty_id,
    }
}

/// A goal's `:VALUE`: an integer when the token is `[+-]?\d+`, else an identifier.
#[derive(Clone, Debug, PartialEq)]
pub enum RewardValue {
    Integer(f64),
    Identifier(String),
}

/// One thing a reward grants.
#[derive(Clone, Debug, PartialEq)]
pub struct Reward {
    pub reward_type: String,
    pub target: String,
}

/// A goal of a reward objective.
#[derive(Clone, Debug, PartialEq)]
pub struct RewardGoal {
    pub goal_type: String,
    pub values: Vec<RewardValue>,
    pub fields: GoalFields,
    /// Each `:REWARD` … `:REWARD_END` block's rewards.
    pub reward_groups: Vec<Vec<Reward>>,
}

/// A `REWARD/*.DAT` objective.
#[derive(Clone, Debug, PartialEq)]
pub struct RewardObjective {
    pub id: String,
    pub goals: Vec<RewardGoal>,
}

/// `text` with a `:` before the first `TYPE` that `/^(\s*)TYPE(?=[ \t]+CHALLENGE[ \t]+MACH1_SIXTY\b)/m` matches, as
/// TypeScript fixes the demo's one colon-less reward row. `^` matches at the start or after a line terminator, and
/// `\s*` may span lines, so a `TYPE` matches when the whitespace before it reaches the start of the text or holds a
/// line terminator.
fn fix_mach1_sixty_reward(text: &str) -> String {
    for (at, _) in text.match_indices("TYPE") {
        let before = &text[..at];
        let run = before.trim_end_matches(is_js_whitespace);
        let line_start = run.is_empty() || before[run.len()..].contains(is_js_line_terminator);
        if line_start && is_mach1_sixty_challenge(&text[at + 4..]) {
            return format!("{before}:{}", &text[at..]);
        }
    }
    text.to_owned()
}

/// `/^[ \t]+CHALLENGE[ \t]+MACH1_SIXTY\b/`.
fn is_mach1_sixty_challenge(rest: &str) -> bool {
    let blanks = |text: &str| text.len() - text.trim_start_matches([' ', '\t']).len();
    let skip = blanks(rest);
    if skip == 0 {
        return false;
    }
    let Some(rest) = rest[skip..].strip_prefix("CHALLENGE") else {
        return false;
    };
    let skip = blanks(rest);
    if skip == 0 {
        return false;
    }
    rest[skip..].strip_prefix("MACH1_SIXTY").is_some_and(|after| {
        !after
            .bytes()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_')
    })
}

/// Parses a `REWARD/*.DAT` file, like TypeScript's `parseRewardObjectives`: `:OBJECTIVE` records of `:GOAL`s, each
/// with its `:TYPE`, `:VALUE`s, optional `:NAME` and `:DIFFICULTY_LEVEL`, and `:REWARD` … `:REWARD_END` groups of
/// `:TYPE <type> <target>` rows, up to `:END`. The demo's colon-less `TYPE CHALLENGE MACH1_SIXTY` row is read as a
/// directive.
pub fn parse_reward_objectives(text: &str) -> Result<Database<RewardObjective>, Error> {
    let read = tagged(&fix_mach1_sixty_reward(text))?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "OBJECTIVE", false, |name, _, input| {
        let mut goals = Vec::new();
        while input.peek() == Some("GOAL") {
            mark(input.take(Some("GOAL"))?)?;
            let goal_type = id(inline(input.take(Some("TYPE"))?)?)?;
            let mut values = Vec::new();
            while input.peek() == Some("VALUE") {
                let row = inline(input.take(Some("VALUE"))?)?;
                arity(row, 1)?;
                let token = row.tokens[0].as_str();
                let unsigned = token.strip_prefix(['+', '-']).unwrap_or(token);
                values.push(
                    if !unsigned.is_empty() && unsigned.bytes().all(|c| c.is_ascii_digit()) {
                        RewardValue::Integer(integer(row, 0)?)
                    } else {
                        RewardValue::Identifier(identifier(row, 0)?)
                    },
                );
            }
            let fields = fields(
                input,
                &["REWARD", "GOAL", "OBJECTIVE", "END"],
                &["NAME", "DIFFICULTY_LEVEL"],
            )?;
            let mut reward_groups = Vec::new();
            while input.peek() == Some("REWARD") {
                mark(input.take(Some("REWARD"))?)?;
                let mut rewards = Vec::new();
                while input.peek() == Some("TYPE") {
                    let row = inline(input.take(Some("TYPE"))?)?;
                    arity(row, 2)?;
                    rewards.push(Reward {
                        reward_type: identifier(row, 0)?,
                        target: identifier(row, 1)?,
                    });
                }
                mark(input.take(Some("REWARD_END"))?)?;
                reward_groups.push(rewards);
            }
            goals.push(RewardGoal {
                goal_type,
                values,
                fields,
                reward_groups,
            });
        }
        Ok(RewardObjective {
            id: name.to_owned(),
            goals,
        })
    })
}

/// An `UNLOCK/UNLOCK.DAT` step: what a collection total unlocks.
#[derive(Clone, Debug, PartialEq)]
pub struct CollectionUnlock {
    pub collection_total: f64,
    pub driver_rating: Option<String>,
    /// Whether the player picks one of the challenges (`:CHOICE`).
    pub choice: bool,
    pub challenges: Vec<String>,
}

/// Parses `UNLOCK/UNLOCK.DAT`, like TypeScript's `parseCollectionUnlocks`: `:COLLECTION_TOTAL` steps, each with an
/// optional `:DRIVER_RATING`, an optional `:CHOICE` and `:CHALLENGE_TYPE`s, closed by `:END_OF_RECORD` (which the last
/// step before `:END` may leave out).
pub fn parse_collection_unlocks(text: &str) -> Result<Vec<CollectionUnlock>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut unlocks = Vec::new();
    while input.peek() != Some("END") {
        let collection_total = whole(inline(input.take(Some("COLLECTION_TOTAL"))?)?)?;
        let driver_rating = if input.peek() == Some("DRIVER_RATING") {
            Some(id(inline(input.take(Some("DRIVER_RATING"))?)?)?)
        } else {
            None
        };
        let choice = input.peek() == Some("CHOICE");
        if choice {
            mark(input.take(Some("CHOICE"))?)?;
        }
        let mut challenges = Vec::new();
        while input.peek() == Some("CHALLENGE_TYPE") {
            challenges.push(id(inline(input.take(Some("CHALLENGE_TYPE"))?)?)?);
        }
        if input.peek() != Some("END") {
            mark(input.take(Some("END_OF_RECORD"))?)?;
        }
        unlocks.push(CollectionUnlock {
            collection_total,
            driver_rating,
            choice,
            challenges,
        });
    }
    input.end(true)?;
    Ok(unlocks)
}
