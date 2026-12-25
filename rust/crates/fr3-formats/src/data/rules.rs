//! The rules and the career: `RULES.DAT`, `COMP.DAT`, `REWARD.DAT`, `WORLD.DAT`, `GAMEDATA.DAT`, `DIFFMULT/`, `TUNING/`.

use super::cars::{Car, TextKey};
use super::names::{CLASSES, DIFFICULTIES, DRIVER_RATINGS, GOALS, MODES, REWARDS, SPEECH, TROPHIES};
use super::tracks::{Track, TrackKind};
use super::{Files, Result, Scanner, Tag, with_file};
use fr3_base::mem::{Field, Id, Kind};
use fr3_base::original;

/// CARDATA.DAT.
#[derive(Debug)]
pub enum CarKind {}
impl Kind for CarKind {
    const NAME: &'static str = "CARDATA";
}

original! {
    /// RULES record of a race mode.
    pub struct Rules: 0x70 {
        /// Name of the mode in [`MODES`].
        0x00 name: String = |m, at| m.string(at, 0x20),
        /// ICON_FILENAME.
        0x20 icon: String = |m, at| m.string(at + 0x20, 0x20),
        /// Index of [`MODES`].
        0x40 mode: i32,
        0x44 unlocked: i32,
        0x48 min_cars: i32,
        0x4c max_cars: i32,
        0x50 max_laps: i32,
        /// Offered in split screen.
        0x54 multiplayer: i32,
        0x58 cup_text: TextKey,
        /// INGAME_TEXT_ENUM.
        0x5c text: TextKey,
        /// HELP.
        0x60 help: TextKey,
        /// HOWTO.
        0x64 how_to: TextKey,
        /// DESCRIPTION_TEXT.
        0x68 description: TextKey,
        /// SPEECH_TYPE, an index of [`SPEECH`].
        0x6c speech: i32,
    }

    /// COMP record: a cup.
    pub struct Competition: 0xb8 {
        /// Number of the cup, from 1.
        0x00 index: i32,
        0x04 name: String = |m, at| m.string(at + 4, 0x20),
        /// ICON_FILENAME.
        0x24 icon: String = |m, at| m.string(at + 0x24, 0x10),
        /// CUP_FILENAME.
        0x34 cup: String = |m, at| m.string(at + 0x34, 0x10),
        /// TYPE: the title.
        0x44 title: TextKey,
        /// CAR_TYPE: the player's car.
        0x48 player: Option<Id<CarKind>>,
        /// CAR lines: the rivals.
        0x4c rivals: Vec<Option<Id<CarKind>>> = |m, at| m.array(at + 0x4c, m.get::<i32>(at + 0x78)? as usize),
        /// Tracks of the rounds.
        0x60 tracks: Vec<Option<Id<TrackKind>>> = |m, at| m.array(at + 0x60, m.get::<i32>(at + 0x7c)? as usize),
        0x80 laps: Vec<i32> = |m, at| m.array(at + 0x80, m.get::<i32>(at + 0x7c)? as usize),
        /// DIFFICULTY_LEVEL, an index of [`DIFFICULTIES`].
        0x98 difficulty: i32,
        /// Indices of [`MODES`].
        0x9c modes: Vec<i32> = |m, at| m.array(at + 0x9c, m.get::<i32>(at + 0x7c)? as usize),
        /// SPEECH_TYPE, an index of [`SPEECH`].
        0xb4 speech: i32,
    }

    /// A TUNING record: a value per class and difficulty for a track.
    pub struct Tuning: 0x4c {
        0x00 track: String = |m, at| m.string(at, 0x10),
        /// By class - 1 (CLASSIC .. VINTAGE) and difficulty - 1.
        0x10 values: [[f32; 3]; 5],
    }

    /// The part of the session data that a DIFFICULTY_LEVEL block of GAMEDATA fills, 0x48 bytes at +0x80 + 0x48 * level.
    pub struct AiLevel: 0x48 {
        /// CATCHUP_ADDITIONAL_START_POWER.
        0x00 additional_start_power: f32,
        /// CATCHUP_SUBTRACTIVE_START_POWER.
        0x04 subtractive_start_power: f32,
        /// CATCHUP_ADDITIONAL_POWER.
        0x08 additional_power: f32,
        /// CATCHUP_SUBTRACTIVE_POWER.
        0x0c subtractive_power: f32,
        /// CATCHUP_RANGE_AHEAD.
        0x10 range_ahead: f32,
        /// CATCHUP_RANGE_BEHIND.
        0x14 range_behind: f32,
        /// CATCHUP_START_FADEOUT.
        0x18 start_fadeout: f32,
        /// CATCHUP_STOP_FADEOUT.
        0x1c stop_fadeout: f32,
        /// CATCHUP_PACK_SPREAD.
        0x20 pack_spread: f32,
        /// CATCHUP_PACK_SHIFT.
        0x24 pack_shift: f32,
        /// CATCHUP_PACK_RATE_OF_CHANGE_PER_LAP.
        0x28 pack_rate_per_lap: f32,
        /// DIFFICULTY_LINE_VARIATION.
        0x2c line_variation: f32,
        /// DIFFICULTY_OVERTAKE_CLEARANCE.
        0x30 overtake_clearance: f32,
        /// CAR_BASE_DIFFICULTY_LEVEL.
        0x34 car_base_level: f32,
        /// CAR_DIFFICULTY_LEVEL_SPREAD.
        0x38 car_level_spread: f32,
        /// AI_OVERTAKE_POWER_MODIFIER.
        0x3c overtake_power: f32,
        /// AI_DRAFTING_POWER_MODIFIER.
        0x40 drafting_power: f32,
        /// AI_RACELINE_POWER_BOOST.
        0x44 raceline_power: f32,
    }
}

/// 0x521160: `RULES.DAT`.
pub fn rules(files: Files) -> Result<Vec<Rules>> {
    with_file(files, "DATA/ASCII/GAMEPLAY/RULES.DAT", |s| {
        let mut list: Vec<Rules> = Vec::new();
        loop {
            let tag = s.tag();
            if tag == Tag::End {
                return Ok(list);
            }
            if tag == Tag::Name("TYPE") {
                let mode = s.choice(&MODES)?;
                list.push(Rules {
                    name: MODES[mode as usize].to_string(),
                    mode,
                    ..Field::zero()
                });
                continue;
            }
            let Some(x) = list.last_mut() else {
                return s.unexpected(tag);
            };
            match tag {
                Tag::Name("CUP_TEXT") => x.cup_text = TextKey(s.word(0x40)?),
                Tag::Name("DESCRIPTION_TEXT") => x.description = TextKey(s.word(0x40)?),
                Tag::Name("HELP") => x.help = TextKey(s.word(0x40)?),
                Tag::Name("HOWTO") => x.how_to = TextKey(s.word(0x40)?),
                Tag::Name("ICON_FILENAME") => x.icon = s.word(0x20)?,
                Tag::Name("INGAME_TEXT_ENUM") => x.text = TextKey(s.word(0x40)?),
                Tag::Name("MAX_CARS") => x.max_cars = s.int()?,
                Tag::Name("MAX_LAPS") => x.max_laps = s.int()?,
                Tag::Name("MIN_CARS") => x.min_cars = s.int()?,
                Tag::Name("MULTIPLAYER") => x.multiplayer = s.int()?,
                Tag::Name("SPEECH_TYPE") => x.speech = s.choice(&SPEECH)?,
                Tag::Name("UNLOCKED") => x.unlocked = s.int()?,
                tag => return s.unexpected(tag),
            }
        }
    })
}

/// 0x51fad0: `COMP.DAT`. A car or track that does not exist is `None`.
pub fn competitions(files: Files, cars: &[Car], tracks: &[Track]) -> Result<Vec<Competition>> {
    fn car(s: &mut Scanner, cars: &[Car]) -> Result<Option<Id<CarKind>>> {
        let name = s.word(0x100)?;
        let i = cars.iter().position(|c| c.name.eq_ignore_ascii_case(&name));
        Ok(i.map(Id::new))
    }
    with_file(files, "DATA/ASCII/COMP.DAT", |s| {
        let mut list: Vec<Competition> = Vec::new();
        loop {
            let tag = s.tag();
            if tag == Tag::End {
                return Ok(list);
            }
            if tag == Tag::Name("NAME") {
                list.push(Competition {
                    index: list.len() as i32 + 1,
                    name: s.word(0x20)?,
                    ..Field::zero()
                });
                continue;
            }
            let Some(c) = list.last_mut() else {
                return s.unexpected(tag);
            };
            match tag {
                Tag::Name("CAR") => c.rivals.push(car(s, cars)?),
                Tag::Name("CAR_TYPE") => c.player = car(s, cars)?,
                Tag::Name("CUP_FILENAME") => c.cup = s.word(0x10)?,
                Tag::Name("DIFFICULTY_LEVEL") => c.difficulty = s.choice(&DIFFICULTIES)?,
                Tag::Name("ICON_FILENAME") => c.icon = s.word(0x10)?,
                Tag::Name("SPEECH_TYPE") => c.speech = s.choice(&SPEECH)?,
                Tag::Name("TRACK") => {
                    let name = s.word(0x100)?;
                    let i = tracks.iter().position(|t| t.name.eq_ignore_ascii_case(&name));
                    c.tracks.push(i.map(Id::new));
                    s.skip_tag();
                    c.laps.push(s.int()?);
                    s.skip_tag();
                    c.modes.push(s.choice(&MODES)?);
                }
                Tag::Name("TYPE") => c.title = TextKey(s.word(0x100)?),
                tag => return s.unexpected(tag),
            }
        }
    })
}

/// The eleven files of `TUNING/` (0x523ab0), in the order of their lists 0x595234..0x59525c.
#[derive(Clone, Debug, Default)]
pub struct Tunings {
    /// SECONDS: limit factor of SECONDS_OUT.
    pub seconds: Vec<Tuning>,
    /// SKILLS: clock factor of DRIVING_SKILLS.
    pub skills: Vec<Tuning>,
    /// AIMOD: strength of the AI in the ordinary modes.
    pub ai: Vec<Tuning>,
    /// RLMOD: the same for RACELINE.
    pub raceline: Vec<Tuning>,
    /// DRMOD: the same for DRAFTING.
    pub drafting: Vec<Tuning>,
    /// DRTIME: time limits of DRAFTING.
    pub drafting_time: Vec<Tuning>,
    /// OTMOD: strength of the AI in OVERTAKE.
    pub overtake: Vec<Tuning>,
    /// OT_TIME: time limits of OVERTAKE.
    pub overtake_time: Vec<Tuning>,
    /// OTSPC1: spacing at the start of OVERTAKE.
    pub overtake_start_spacing: Vec<Tuning>,
    /// OTSPC2: spacing during OVERTAKE.
    pub overtake_race_spacing: Vec<Tuning>,
    /// OTLIMIT: number of opponents in OVERTAKE.
    pub overtake_opponents: Vec<Tuning>,
}

impl Tunings {
    /// 0x523ab0.
    pub fn load(files: Files) -> Result<Self> {
        let read = |name: &str| tuning(files, name);
        Ok(Self {
            seconds: read("SECONDS")?,
            skills: read("SKILLS")?,
            ai: read("AIMOD")?,
            raceline: read("RLMOD")?,
            drafting: read("DRMOD")?,
            drafting_time: read("DRTIME")?,
            overtake: read("OTMOD")?,
            overtake_time: read("OT_TIME")?,
            overtake_start_spacing: read("OTSPC1")?,
            overtake_race_spacing: read("OTSPC2")?,
            overtake_opponents: read("OTLIMIT")?,
        })
    }
}

/// 0x523c90: a file of `TUNING/`.
fn tuning(files: Files, name: &str) -> Result<Vec<Tuning>> {
    with_file(files, &format!("DATA/ASCII/TUNING/{name}.DAT"), |s| {
        let mut list: Vec<Tuning> = Vec::new();
        loop {
            match s.tag() {
                Tag::End => return Ok(list),
                Tag::Name("TRACK") => list.push(Tuning {
                    track: s.word(0x10)?,
                    ..Field::zero()
                }),
                Tag::Name("CAR_GROUP_TYPE") => {
                    let class = s.choice(&CLASSES[..6])?;
                    let values = s.floats()?;
                    match (list.last_mut(), class) {
                        (Some(t), 1..) => t.values[class as usize - 1] = values,
                        _ => return Err(s.error("values without track or class")),
                    }
                }
                tag => return s.unexpected(tag),
            }
        }
    })
}

/// `DIFFMULT/` (0x4d1600): factors by difficulty - 1. The files hold nothing but numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DifficultyFactors {
    /// SECONDS: time, number of tokens.
    pub seconds: [[f32; 2]; 3],
    /// SKILLS.
    pub skills: [[f32; 3]; 3],
    /// TIMEATTA.
    pub time_attack: [f32; 3],
}

impl DifficultyFactors {
    /// 0x4d1600.
    pub fn load(files: Files) -> Result<Self> {
        let seconds = with_file(files, "DATA/ASCII/DIFFMULT/SECONDS.DAT", |s| {
            Ok([s.floats()?, s.floats()?, s.floats()?])
        })?;
        let skills = with_file(files, "DATA/ASCII/DIFFMULT/SKILLS.DAT", |s| {
            Ok([s.floats()?, s.floats()?, s.floats()?])
        })?;
        let time_attack = with_file(files, "DATA/ASCII/DIFFMULT/TIMEATTA.DAT", |s| s.floats())?;
        Ok(Self {
            seconds,
            skills,
            time_attack,
        })
    }
}

/// `GAMEDATA.DAT` (0x4ebf00).
#[derive(Clone, Debug)]
pub struct GameData {
    /// By difficulty - 1.
    pub levels: [AiLevel; 3],
    /// MULTIPLAYER_CATCHUP_LEADER_POWER_ADJUSTMENT (session +0x1a4).
    pub leader_power: f32,
    /// MULTIPLAYER_CATCHUP_LOSER_POWER_ADJUSTMENT (+0x1a8).
    pub loser_power: f32,
    /// MULTIPLAYER_CATCHUP_MIN_RANGE (+0x1ac).
    pub min_range: f32,
    /// MULTIPLAYER_CATCHUP_MAX_RANGE (+0x1b0).
    pub max_range: f32,
}

/// 0x4ebf00, the reading part.
pub fn game_data(files: Files) -> Result<GameData> {
    with_file(files, "DATA/ASCII/GAMEDATA.DAT", |s| {
        let mut g = GameData {
            levels: Field::zero(),
            leader_power: 0.0,
            loser_power: 0.0,
            min_range: 0.0,
            max_range: 0.0,
        };
        loop {
            match s.tag() {
                Tag::End => return Ok(g),
                Tag::Name("MULTIPLAYER_CATCHUP_LEADER_POWER_ADJUSTMENT") => g.leader_power = s.float()?,
                Tag::Name("MULTIPLAYER_CATCHUP_LOSER_POWER_ADJUSTMENT") => g.loser_power = s.float()?,
                Tag::Name("MULTIPLAYER_CATCHUP_MIN_RANGE") => g.min_range = s.float()?,
                Tag::Name("MULTIPLAYER_CATCHUP_MAX_RANGE") => g.max_range = s.float()?,
                Tag::Name("DIFFICULTY_LEVEL") => {
                    let level = s.choice(&DIFFICULTIES)?;
                    // The order counts, not the names of the tags.
                    let mut number = || {
                        s.skip_tag();
                        s.float()
                    };
                    let row = AiLevel {
                        line_variation: number()?,
                        overtake_clearance: number()?,
                        additional_start_power: number()?,
                        subtractive_start_power: number()?,
                        additional_power: number()?,
                        subtractive_power: number()?,
                        range_ahead: number()?,
                        range_behind: number()?,
                        start_fadeout: number()?,
                        stop_fadeout: number()?,
                        pack_spread: number()?,
                        pack_shift: number()?,
                        pack_rate_per_lap: number()?,
                        car_base_level: number()?,
                        car_level_spread: number()?,
                        overtake_power: number()?,
                        drafting_power: number()?,
                        raceline_power: number()?,
                    };
                    if level == 0 {
                        return Err(s.error("no difficulty"));
                    }
                    g.levels[level as usize - 1] = row;
                }
                tag => return s.unexpected(tag),
            }
        }
    })
}

/// `WORLD.DAT` (0x4d2310).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriverRating {
    /// Points needed, by index of [`DRIVER_RATINGS`] - 1.
    pub scores: [i32; 6],
    /// Points for a challenge, by difficulty - 1.
    pub level_points: [i32; 3],
}

/// 0x4d2310.
pub fn driver_rating(files: Files) -> Result<DriverRating> {
    fn table<const N: usize>(s: &mut Scanner, names: &[&str], table: &mut [i32; N]) -> Result<()> {
        for _ in 0..N {
            s.skip_tag();
            let i = s.choice(names)?;
            let points = s.int()?;
            *usize::try_from(i - 1)
                .ok()
                .and_then(|i| table.get_mut(i))
                .ok_or_else(|| s.error("points for INVALID"))? = points;
        }
        Ok(())
    }
    with_file(files, "DATA/ASCII/WORLD.DAT", |s| {
        let mut w = DriverRating::default();
        loop {
            match s.tag() {
                Tag::End => return Ok(w),
                Tag::Name("DRIVER_RATING_DIFFICULTY_LEVEL_POINTS") => table(s, &DIFFICULTIES, &mut w.level_points)?,
                Tag::Name("DRIVER_RATING_SCORES") => table(s, &DRIVER_RATINGS, &mut w.scores)?,
                tag => return s.unexpected(tag),
            }
        }
    })
}

/// Something a goal or reward names: a thing by name or number, or the one the player has just won.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// CURRENT (the original's -1); a car reward also takes INVALID for it.
    Current,
    /// A car, competition, mode or track by name.
    Name(String),
    /// MOVIE and PICTURE_PACK, or the place in [`TROPHIES`] of a trophy.
    Number(i32),
}

/// A goal of `REWARD.DAT` and what it gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    /// Index of [`GOALS`].
    pub kind: i32,
    /// First value: a count or a position.
    pub value: i32,
    /// Second value: the difficulty of CHALLENGE_POSITION, the tokens of CUP_AND_TOKEN_COUNT.
    pub second: i32,
    /// The competition or theme meant by the goal.
    pub target: Option<Target>,
    /// REWARD blocks; a block gives everything in it.
    pub rewards: Vec<Vec<Reward>>,
}

/// One line of a REWARD block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reward {
    /// Index of [`REWARDS`].
    pub kind: i32,
    /// Which one.
    pub target: Target,
}

/// An OBJECTIVE of `REWARD.DAT`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Objective {
    /// Its name.
    pub name: String,
    /// Its goals in file order.
    pub goals: Vec<Goal>,
}

/// 0x498f90: `REWARD/REWARD.DAT`.
pub fn objectives(files: Files) -> Result<Vec<Objective>> {
    fn target(s: &mut Scanner) -> Result<Target> {
        let name = s.word(0x20)?;
        Ok(if name.eq_ignore_ascii_case("CURRENT") {
            Target::Current
        } else {
            Target::Name(name)
        })
    }
    with_file(files, "DATA/ASCII/REWARD/REWARD.DAT", |s| {
        let mut list: Vec<Objective> = Vec::new();
        loop {
            match s.tag() {
                Tag::End => return Ok(list),
                Tag::Name("OBJECTIVE") => list.push(Objective {
                    name: s.text(0x20)?,
                    goals: Vec::new(),
                }),
                Tag::Name("GOAL") => {
                    s.skip_tag();
                    let mut goal = Goal {
                        kind: s.choice(&GOALS)?,
                        value: 0,
                        second: 0,
                        target: None,
                        rewards: Vec::new(),
                    };
                    if !matches!(goal.kind, 3 | 7) {
                        s.skip_tag();
                        goal.value = s.int()?;
                    }
                    match goal.kind {
                        2 => {
                            s.skip_tag();
                            goal.second = s.choice(&DIFFICULTIES)?;
                            s.skip_tag();
                            goal.target = Some(target(s)?);
                        }
                        3..=5 => {
                            s.skip_tag();
                            goal.target = Some(target(s)?);
                        }
                        6 => {
                            s.skip_tag();
                            goal.second = s.int()?;
                        }
                        0 => return Err(s.error("no kind of goal")),
                        _ => {}
                    }
                    match list.last_mut() {
                        Some(o) => o.goals.push(goal),
                        None => return Err(s.error("a goal without objective")),
                    }
                }
                Tag::Name("REWARD") => {
                    let mut block = Vec::new();
                    while s.tag() != Tag::Name("REWARD_END") {
                        let kind = s.choice(&REWARDS)?;
                        let target = match kind {
                            7 | 8 => Target::Number(s.int()?),
                            12 => Target::Number(s.choice(&TROPHIES)?),
                            0 => return Err(s.error("no kind of reward")),
                            _ => match target(s)? {
                                Target::Name(n) if matches!(kind, 1 | 2 | 6) && n.eq_ignore_ascii_case("INVALID") => {
                                    Target::Current
                                }
                                Target::Name(_) if matches!(kind, 4 | 9 | 10) => {
                                    return Err(s.error("only the CURRENT one can be won"));
                                }
                                t => t,
                            },
                        };
                        block.push(Reward { kind, target });
                    }
                    match list.last_mut().and_then(|o| o.goals.last_mut()) {
                        Some(g) => g.rewards.push(block),
                        None => return Err(s.error("a reward without goal")),
                    }
                }
                tag => return s.unexpected(tag),
            }
        }
    })
}
