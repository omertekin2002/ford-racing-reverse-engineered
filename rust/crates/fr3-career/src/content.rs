//! The lists that the menus offer and the rules of what goes with what (`content-inventory.md`, `addons-plugin.md` 4, 5).
//!
//! Indices are positions in the files, as in the original's lists, saves and unlock lists. The original keeps them in a
//! byte, so there can be at most 256 cars and 256 tracks.

use crate::dat::Dat;
use crate::text::Texts;
use crate::unlock::Item;
use fr3_base::num::r;

/// Files that the lists are made from, by their path in the game directory, upper case, `/` separated.
pub type Files<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// Names of the car classes (0x590a98; 6 and 7 are the plugin's).
pub const CLASSES: [&str; 8] = [
    "INVALID",
    "CLASSIC",
    "MODERN",
    "OFFROAD",
    "PERFORMANCE",
    "VINTAGE",
    "HIGH_PERFORMANCE",
    "RALLY",
];
/// Names of the liveries (0x590ab0).
pub const LIVERIES: [&str; 13] = [
    "INVALID", "A", "A1", "A2", "B", "B1", "B2", "C", "C1", "C2", "DEFAULT", "D1", "D2",
];
/// Names of the challenge themes (0x590b98).
pub const THEMES: [&str; 8] = [
    "INVALID",
    "CONCEPTS",
    "GENERATIONS",
    "GTS",
    "MUSTANGS",
    "SVT",
    "THUNDERBIRDS",
    "TRUCKS",
];
/// Names of the locations (0x590e84).
pub const LOCATIONS: [&str; 7] = ["INVALID", "ALASKA", "ARENA", "ENGLAND", "JAPAN", "OVAL", "PACIFIC"];
/// Names of the terrains (0x590ea0).
pub const TERRAINS: [&str; 4] = [
    "TRACK_TERRAIN_TYPE_INVALID",
    "TRACK_TERRAIN_TYPE_OFFROAD",
    "TRACK_TERRAIN_TYPE_OVAL",
    "TRACK_TERRAIN_TYPE_ROAD",
];
/// Names of the modes (0x590e30).
pub const MODES: [&str; 12] = [
    "INVALID",
    "RACING",
    "RACING_BOOST",
    "ELIMINATION",
    "OVERTAKE",
    "DUEL",
    "DRAFTING",
    "RACELINE",
    "RELAY",
    "DRIVING_SKILLS",
    "SECONDS_OUT",
    "TIMEATTACK",
];
/// Names of the levels (0x590e20).
pub const LEVELS: [&str; 4] = ["INVALID", "EASY", "MEDIUM", "HARD"];
/// Names of the performance numbers (0x594c94).
pub const PERFORMANCES: [&str; 7] = [
    "CAR_PERFORMANCE_INVALID",
    "ACCELERATION",
    "BHP",
    "AGILITY",
    "SPEED",
    "WEIGHT",
    "WEIGHT_IN_KILOS",
];
/// Names of the surfaces (0x595118).
#[rustfmt::skip]
pub const SURFACES: [&str; 45] = [
    "INVALID", "DIRT_ALASKA", "GRAVEL_ALASKA", "SNOW_ALASKA", "SNOW_DRIVEABLE_ALASKA", "STREAM_ALASKA", "TARMAC_ALASKA",
    "WOOD_ALASKA", "CONCRETE_ENGLAND", "DIRT_ENGLAND", "GRASS_ENGLAND", "GRASS_GRIPPY_ENGLAND", "GRAVEL_ENGLAND",
    "LEAVES_ENGLAND", "TARMAC_ENGLAND", "TARMAC_MOTORWAY_ENGLAND", "DIRT_JAPAN", "GRASS_JAPAN", "TARMAC_JAPAN",
    "CONCRETE_OVAL", "GRASS_OVAL", "KERB_OVAL", "SAND_OVAL", "TARMAC_OVAL", "DIRT_PACIFIC", "GRASS_LONG_PACIFIC",
    "GRASS_SHORT_PACIFIC", "SAND_PACIFIC", "SAND_WET_PACIFIC", "SEA_BED_PACIFIC", "SEA_SHORE_PACIFIC",
    "STREAM_FAST_PACIFIC", "STREAM_PACIFIC", "TARMAC_PACIFIC", "WOOD_PACIFIC", "CONCRETE", "GRASS", "GRAVEL", "PAVING",
    "STONE", "STREAM", "TARMAC", "WATERFALL", "WOOD", "UNKNOWN",
];
/// Names of the goal types of REWARD.DAT (0x591710).
const GOALS: [&str; 10] = [
    "GOAL_TYPE_INVALID",
    "CHALLENGE_COUNT",
    "CHALLENGE_POSITION",
    "CHALLENGE_THEME",
    "COMPETITION_POSITION",
    "COMPETITION_ROUND_POSITION",
    "CUP_AND_TOKEN_COUNT",
    "INITIALISATION",
    "SHIELD_COUNT",
    "TOKEN_COUNT",
];
/// Names of the reward kinds (0x591738); the numbers are those of [`Item`].
const REWARDS: [&str; 13] = [
    "REWARD_TYPE_INVALID",
    "CAR",
    "CHALLENGE",
    "COMPETITION",
    "CUP",
    "GAMEMODE",
    "LIVERIES",
    "MOVIE",
    "PICTURE_PACK",
    "SHIELD",
    "TOKEN",
    "TRACK",
    "TROPHY",
];
/// Names of the trophies (0x590df8).
const TROPHIES: [&str; 5] = ["INVALID", "CHALLENGE", "COLLECTION", "COMPETITION", "FR3"];

/// The number of an announcer sample by its name (0x590ef8), 226 of them.
pub fn speech_sample(name: &str) -> Option<i32> {
    speech_names()
        .position(|n| n.eq_ignore_ascii_case(name))
        .map(|i| i as i32)
}

/// The names of the announcer samples in their order.
pub fn speech_names() -> impl Iterator<Item = &'static str> {
    include_str!("names/speech.txt").lines()
}

/// A `:VALID_LIVERY` line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Livery {
    /// Number of the letter in [`LIVERIES`].
    pub letter: u8,
    /// Thumbnail in `GRAPHICS/GAME/MATRIX`.
    pub picture: String,
}

/// A car of the database (0x51ee10, list 0x594c90, `content-inventory.md` 2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Car {
    /// +001. Cars that are not approved are never listed.
    pub approved: bool,
    /// +003 `:CAR_TYPE`.
    pub name: String,
    /// +023. Model of the challenge token in `3DDATA/UI`; empty without a challenge.
    pub token: String,
    /// +033. Race file of the challenge in `DATA/ASCII/GAMEPLAY`; empty without one.
    pub challenge: String,
    /// +044. Text id of the full name. Lap records name a car by it.
    pub text: i32,
    /// +048. Text id of the token, 0 = none.
    pub token_text: i32,
    /// +04c. Text id of the short name.
    pub short_text: i32,
    /// +050. In the order of the file, which is that of the C key.
    pub liveries: Vec<Livery>,
    /// +154. Class 1..=7.
    pub class: i32,
    /// +158. Class for the time tables.
    pub time_class: i32,
    /// +15c. Theme of the challenge, 0 = none.
    pub theme: i32,
    /// +160. Announcer sample.
    pub speech: i32,
    /// +164.
    pub top_speed: f32,
    /// +168.
    pub ai_lateral_grip: f32,
    /// +16c.
    pub camera_radius: f32,
    /// +170, by [`PERFORMANCES`].
    pub performance: [f32; 7],
    /// +190.
    pub year: i32,
    /// `:CAR_BODY_TYPE`.
    pub body: String,
    /// Body record +05c: the folder under `3DDATA/CARS` and the name of its main shape.
    pub model: String,
}

impl Car {
    /// 0x4a2030: the livery of a new profile, of a cup and of a race file's player.
    pub fn first_livery(&self) -> u8 {
        self.liveries.first().map_or(0, |l| l.letter)
    }
}

/// A track of the database (0x522ed0, list 0x59522c).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// +001 `:TRACK`: the folder in `3DDATA/TRACKS` and the name of every file of the track.
    pub name: String,
    /// +015. Picture in `GRAPHICS/GAME/TRACKS` and `RIBBONS`.
    pub icon: String,
    /// +038.
    pub reverse: bool,
    /// +03c. Has no effect: the unlock list decides.
    pub unlocked: bool,
    /// +040.
    pub headlights: bool,
    /// +044. Index in [`SURFACES`].
    pub surface: i32,
    /// +048. Text id of `REGION - NAME`.
    pub text: i32,
    /// +04c. Location 1..=6.
    pub location: i32,
    /// +054. 1 OFFROAD, 2 OVAL, 3 ROAD.
    pub terrain: i32,
    /// +08c. Time targets in s by class 1..=5 and level 1..=3; index 0 is unused. [`Track::target`] reads them.
    pub targets: [[f32; 4]; 6],
    /// `FR2PORT.TXT` is in the folder of the track: other grid spacing.
    pub fr2: bool,
}

impl Track {
    /// 0x4d1910 with the plugin: the time target of a class at a level.
    pub fn target(&self, class: i32, level: i32) -> f32 {
        self.targets[rule_class(class) as usize][level as usize]
    }
}

/// A mode of RULES.DAT (0x521160, `modes-standard.md` 1.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mode {
    /// 1..=11.
    pub id: i32,
    /// Picture in `GRAPHICS/GAME/COMMON/MODEICON`.
    pub icon: String,
    /// Has no effect: the unlock list decides.
    pub unlocked: bool,
    /// Cars at least and at most.
    pub cars: [i32; 2],
    /// Laps at most.
    pub max_laps: i32,
    /// Offered in split screen.
    pub multiplayer: bool,
    /// Text ids.
    pub cup_text: i32,
    /// The name.
    pub text: i32,
    /// The rules.
    pub help: i32,
    /// How to get it, shown while it is locked.
    pub howto: i32,
    /// One sentence for the mode page.
    pub description: i32,
    /// Announcer sample.
    pub speech: i32,
}

/// A round of a cup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Round {
    /// Track index.
    pub track: usize,
    /// Laps.
    pub laps: i32,
    /// Mode 1..=11.
    pub mode: i32,
}

/// A cup (COMP.DAT, 0x51fad0, `progression.md` 3.1); index 0 is cup 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cup {
    /// +004 `:NAME`.
    pub name: String,
    /// +024. Picture in `GRAPHICS/GAME/CMPICON`.
    pub icon: String,
    /// +034. Model in `3DDATA/UI`.
    pub model: String,
    /// +044. Title text id.
    pub text: i32,
    /// +048. Recommended car; its class is the cup's.
    pub car: usize,
    /// +04c. Five rivals.
    pub rivals: Vec<usize>,
    /// +098. 1..=3.
    pub level: i32,
    /// Track, laps and mode of each round.
    pub rounds: Vec<Round>,
    /// +0b4. Announcer sample.
    pub speech: i32,
}

/// `:OBJECTIVE` of REWARD.DAT (0x498f90, `progression.md` 2), in the order of the file. **The original walks
/// objectives and the goals inside one from the last to the first**, rewards from the first to the last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Objective {
    /// Name in the file.
    pub name: String,
    /// Its goals.
    pub goals: Vec<GoalRule>,
    /// Its rewards; `None` = CURRENT.
    pub rewards: Vec<(Item, Option<usize>)>,
}

/// `:GOAL`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoalRule {
    /// Goal type 1..=9.
    pub kind: i32,
    /// The values (+80, +84, +88 of the goal), -1 = CURRENT: 2 CHALLENGE_POSITION place, level, car; 3 theme;
    /// 4, 5 place, cup; 6 cups, tokens; 1, 8, 9 the count.
    pub values: [i32; 3],
    /// Alternatives (`:REWARD` blocks), each with the numbers of its rewards in the objective.
    pub blocks: Vec<Vec<usize>>,
}

/// The tables of `DATA/ASCII/TUNING` (0x523ab0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Tuning {
    Seconds,
    Skills,
    AiMod,
    RacelineMod,
    DraftingMod,
    DraftingTime,
    OvertakeMod,
    OvertakeTime,
    OvertakeStartSpacing,
    OvertakeRaceSpacing,
    OvertakeLimit,
}

const TUNING_FILES: [&str; 11] = [
    "SECONDS", "SKILLS", "AIMOD", "RLMOD", "DRMOD", "DRTIME", "OTMOD", "OT_TIME", "OTSPC1", "OTSPC2", "OTLIMIT",
];

/// Values of one track by class 1..=5 (index 0 is class 1) and level.
type TuningRow = (String, [[f32; 3]; 5]);

/// Tuning values and difficulty multipliers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tables {
    tuning: [Vec<TuningRow>; 11],
    /// DIFFMULT/SECONDS.DAT by level, index 0 is EASY.
    pub seconds: [[f32; 2]; 3],
    /// DIFFMULT/SKILLS.DAT by level.
    pub skills: [[f32; 3]; 3],
    /// DIFFMULT/TIMEATTA.DAT by level.
    pub time_attack: [f32; 3],
    /// The last number of GAMEDATA.DAT, the "tuning value" of the modes without a table (0x4ec2ec).
    pub fallback: f32,
}

impl Tables {
    /// 0x523f80 with the plugin: the value for a track, a class and a level.
    pub fn tuning(&self, table: Tuning, track: &str, class: i32, level: i32) -> Option<f32> {
        let rows = &self.tuning[table as usize];
        let row = rows.iter().find(|r| r.0.eq_ignore_ascii_case(track))?;
        Some(row.1[rule_class(class) as usize - 1][level as usize - 1])
    }
}

/// All lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    /// 148 with the shipped data.
    pub cars: Vec<Car>,
    /// 125.
    pub tracks: Vec<Track>,
    /// By mode number - 1.
    pub modes: Vec<Mode>,
    /// 14.
    pub cups: Vec<Cup>,
    /// REWARD.DAT.
    pub objectives: Vec<Objective>,
    /// Numbers of the modes.
    pub tables: Tables,
    /// Texts of the language.
    pub texts: Texts,
    /// The language number, 0 English.
    pub language: i32,
}

impl Content {
    /// Reads the databases in a language (0 in the shipped game).
    pub fn load(files: Files, language: i32) -> Result<Self, String> {
        let mut c = Self {
            texts: Texts::load(files, language)?,
            language,
            ..Self::default()
        };
        let read = |path: &str| files(path).ok_or_else(|| format!("{path} is missing"));
        // The order of 0x51dbe0: names without a text get their ids in it.
        c.read_tracks(&read("DATA/ASCII/TRACKS.DAT")?)?;
        for t in &mut c.tracks {
            t.fr2 = files(&format!("3DDATA/TRACKS/{}/FR2PORT.TXT", t.name.to_ascii_uppercase())).is_some();
        }
        c.read_modes(&read("DATA/ASCII/GAMEPLAY/RULES.DAT")?)?;
        let bodies = body_models(&read("DATA/ASCII/CARS/BODYDATA.DAT")?);
        c.read_cars(&read("DATA/ASCII/CARS/CARDATA.DAT")?, &bodies)?;
        c.read_cups(&read("DATA/ASCII/COMP.DAT")?)?;
        c.read_rewards(&read("DATA/ASCII/REWARD/REWARD.DAT")?)?;
        c.read_tables(&read)?;
        c.read_times(&read("DATA/ASCII/TIME/TIME.DAT")?)?;
        Ok(c)
    }

    /// 0x51ee10.
    fn read_cars(&mut self, file: &[u8], bodies: &[(String, String)]) -> Result<(), String> {
        let mut d = Dat::new("CARDATA.DAT", file);
        while let Some(tag) = d.tag() {
            if tag.eq_ignore_ascii_case("CAR_TYPE") {
                self.cars.push(Car {
                    name: d.word().into(),
                    ..Car::default()
                });
                continue;
            }
            let texts = &mut self.texts;
            let car = self
                .cars
                .last_mut()
                .ok_or_else(|| d.error("a value before the first car"))?;
            match tag.to_ascii_uppercase().as_str() {
                "CAR_APPROVED" => car.approved = d.int() as u8 != 0,
                "TOKEN_FILENAME" => car.token = d.word().into(),
                "CHALLENGE_FILENAME" => car.challenge = d.word().into(),
                "INGAME_TEXT_ENUM" => car.text = texts.id(d.word()),
                "TOKEN_TEXT_ENUM" => car.token_text = texts.id(d.word()),
                "INGAME_SHORT_TEXT_ENUM" => car.short_text = texts.id(d.word()),
                "VALID_LIVERY" => car.liveries.push(Livery {
                    letter: d.choice(&LIVERIES)? as u8,
                    picture: d.word().into(),
                }),
                "CAR_GROUP_TYPE" => car.class = d.choice(&CLASSES)?,
                "TIME_CAR_GROUP_TYPE" => car.time_class = d.choice(&CLASSES)?,
                "CHALLENGE_THEME_TYPE" => car.theme = d.choice(&THEMES)?,
                "SPEECH_TYPE" => car.speech = speech(&mut d)?,
                "CAR_APPROXIMATE_TOP_SPEED" => car.top_speed = d.float(),
                "AI_LATERAL_GRIP_MODIFIER" => car.ai_lateral_grip = d.float(),
                "CAR_CAMERA_COLLISION_SPHERE_RADIUS" => car.camera_radius = d.float(),
                "CAR_PERFORMANCE" => {
                    let which = d.choice(&PERFORMANCES)? as usize;
                    car.performance[which] = d.float();
                }
                "CAR_MODEL_YEAR" => car.year = d.int(),
                "CAR_BODY_TYPE" => {
                    car.body = d.word().into();
                    let body = bodies.iter().find(|b| b.0.eq_ignore_ascii_case(&car.body));
                    car.model = body.ok_or_else(|| d.error(&format!("no body {}", car.body)))?.1.clone();
                }
                "CAR_SETUP_TYPE"
                | "CAR_ENGINE_TYPE"
                | "CAR_GEARBOX_TYPE"
                | "CAR_BRAKE_TYPE"
                | "CAR_CONTROL_TYPE"
                | "CAR_SOUND_TYPE"
                | "CAR_FRONT_TYRE_TYPE"
                | "CAR_BACK_TYRE_TYPE" => {
                    d.word();
                }
                _ => return d.unknown(tag),
            }
        }
        Ok(())
    }

    /// 0x522ed0. The numbers of `:DIFFICULTY_DATA` are read and forgotten, as there.
    fn read_tracks(&mut self, file: &[u8]) -> Result<(), String> {
        let mut d = Dat::new("TRACKS.DAT", file);
        while let Some(tag) = d.tag() {
            if tag.eq_ignore_ascii_case("TRACK") {
                self.tracks.push(Track {
                    name: d.word().into(),
                    ..Track::default()
                });
                continue;
            }
            let texts = &mut self.texts;
            let t = self
                .tracks
                .last_mut()
                .ok_or_else(|| d.error("a value before the first track"))?;
            match tag.to_ascii_uppercase().as_str() {
                "ICON_FILENAME" => t.icon = d.word().into(),
                "REVERSE" => t.reverse = d.int() != 0,
                "UNLOCKED" => t.unlocked = d.int() != 0,
                "CAR_HEADLIGHTS_REQUIRED_FLAG" => t.headlights = d.int() != 0,
                "DEFAULT_TRACK_SURFACE" => t.surface = d.choice(&SURFACES)?,
                "INGAME_TEXT_ENUM" => t.text = texts.id(d.word()),
                "TRACK_GROUP_TYPE" => t.location = d.choice(&LOCATIONS)?,
                "TRACK_TERRAIN_TYPE" => t.terrain = d.choice(&TERRAINS)?,
                "SPEECH_TYPE" => {
                    speech(&mut d)?;
                }
                "DIFFICULTY_DATA" => {
                    for _ in 0..3 {
                        d.tag();
                        d.choice(&LEVELS)?;
                        for _ in 0..3 {
                            d.float();
                        }
                    }
                }
                _ => return d.unknown(tag),
            }
        }
        Ok(())
    }

    /// 0x521160.
    fn read_modes(&mut self, file: &[u8]) -> Result<(), String> {
        let mut d = Dat::new("RULES.DAT", file);
        while let Some(tag) = d.tag() {
            if tag.eq_ignore_ascii_case("TYPE") {
                let id = d.choice(&MODES)?;
                self.modes.push(Mode { id, ..Mode::default() });
                continue;
            }
            let texts = &mut self.texts;
            let m = self
                .modes
                .last_mut()
                .ok_or_else(|| d.error("a value before the first mode"))?;
            match tag.to_ascii_uppercase().as_str() {
                "ICON_FILENAME" => m.icon = d.word().into(),
                "UNLOCKED" => m.unlocked = d.int() != 0,
                "MIN_CARS" => m.cars[0] = d.int(),
                "MAX_CARS" => m.cars[1] = d.int(),
                "MAX_LAPS" => m.max_laps = d.int(),
                "MULTIPLAYER" => m.multiplayer = d.int() != 0,
                "CUP_TEXT" => m.cup_text = texts.id(d.word()),
                "INGAME_TEXT_ENUM" => m.text = texts.id(d.word()),
                "HELP" => m.help = texts.id(d.word()),
                "HOWTO" => m.howto = texts.id(d.word()),
                "DESCRIPTION_TEXT" => m.description = texts.id(d.word()),
                "SPEECH_TYPE" => m.speech = speech(&mut d)?,
                _ => return d.unknown(tag),
            }
        }
        Ok(())
    }

    /// 0x51fad0.
    fn read_cups(&mut self, file: &[u8]) -> Result<(), String> {
        let mut d = Dat::new("COMP.DAT", file);
        while let Some(tag) = d.tag() {
            if tag.eq_ignore_ascii_case("NAME") {
                self.cups.push(Cup {
                    name: d.word().into(),
                    ..Cup::default()
                });
                continue;
            }
            let mut cup = self.cups.pop().ok_or_else(|| d.error("a value before the first cup"))?;
            let find = |list: Option<usize>, d: &Dat| list.ok_or_else(|| d.error("unknown car or track"));
            let car = |d: &mut Dat| find(self.car_by_name(d.word()), d);
            match tag.to_ascii_uppercase().as_str() {
                "ICON_FILENAME" => cup.icon = d.word().into(),
                "CUP_FILENAME" => cup.model = d.word().into(),
                "SPEECH_TYPE" => cup.speech = speech(&mut d)?,
                "DIFFICULTY_LEVEL" => cup.level = d.choice(&LEVELS)?,
                "CAR_TYPE" => cup.car = car(&mut d)?,
                "CAR" => cup.rivals.push(car(&mut d)?),
                "TRACK" => {
                    let track = find(self.track_by_name(d.word()), &d)?;
                    d.tag();
                    let laps = d.int();
                    d.tag();
                    let mode = d.choice(&MODES)?;
                    cup.rounds.push(Round { track, laps, mode });
                }
                "TYPE" => cup.text = self.texts.id(d.word()),
                _ => return d.unknown(tag),
            }
            self.cups.push(cup);
        }
        Ok(())
    }

    /// 0x498f90.
    fn read_rewards(&mut self, file: &[u8]) -> Result<(), String> {
        let mut d = Dat::new("REWARD.DAT", file);
        let mut all: Vec<Objective> = Vec::new();
        while let Some(tag) = d.tag() {
            if tag.eq_ignore_ascii_case("OBJECTIVE") {
                all.push(Objective {
                    name: d.word().into(),
                    ..Objective::default()
                });
                continue;
            }
            let o = all
                .last_mut()
                .ok_or_else(|| d.error("a value before the first objective"))?;
            match tag.to_ascii_uppercase().as_str() {
                "GOAL" => {
                    d.tag();
                    let kind = d.choice(&GOALS)?;
                    let int = |d: &mut Dat| {
                        d.tag();
                        d.int()
                    };
                    let mut values = [0; 3];
                    match kind {
                        1 | 8 | 9 => values[0] = int(&mut d),
                        2 => {
                            values[0] = int(&mut d);
                            d.tag();
                            values[1] = d.choice(&LEVELS)?;
                            d.tag();
                            values[2] = if is_current(d.word()) { -1 } else { 1 };
                        }
                        3 => {
                            d.tag();
                            if !is_current(d.word()) {
                                return Err(d.error("a theme must be CURRENT"));
                            }
                            values[0] = -1;
                        }
                        4 | 5 => {
                            values[0] = int(&mut d);
                            d.tag();
                            let name = d.word();
                            values[1] = if is_current(name) { -1 } else { self.cup_id(name, &d)? };
                        }
                        6 => values = [int(&mut d), int(&mut d), 0],
                        _ => {}
                    }
                    o.goals.push(GoalRule {
                        kind,
                        values,
                        blocks: Vec::new(),
                    });
                }
                "REWARD" => {
                    let mut block = Vec::new();
                    while let Some(tag) = d.tag() {
                        if tag.eq_ignore_ascii_case("REWARD_END") {
                            break;
                        }
                        let kind = Item::from_number(d.choice(&REWARDS)?).ok_or_else(|| d.error("no reward"))?;
                        let item = self.reward_item(kind, &mut d)?;
                        block.push(o.rewards.len());
                        o.rewards.push((kind, item));
                    }
                    let goal = o.goals.last_mut().ok_or_else(|| d.error("a reward without a goal"))?;
                    goal.blocks.push(block);
                }
                _ => return d.unknown(tag),
            }
        }
        self.objectives = all;
        Ok(())
    }

    /// The number of a reward's item in its list.
    fn reward_item(&self, kind: Item, d: &mut Dat) -> Result<Option<usize>, String> {
        match kind {
            Item::Movie | Item::PicturePack => return Ok(Some(d.int() as usize)),
            Item::Trophy => return Ok(Some(d.choice(&TROPHIES)? as usize)),
            _ => {}
        }
        let name = d.word();
        if is_current(name) {
            return Ok(None);
        }
        let found = match kind {
            Item::Car | Item::Challenge | Item::Liveries => self.car_by_name(name),
            Item::Competition => return Ok(Some(self.cup_id(name, d)? as usize)),
            Item::GameMode => MODES.iter().position(|m| m.eq_ignore_ascii_case(name)),
            Item::Track => self.track_by_name(name),
            _ => None,
        };
        found.map(Some).ok_or_else(|| d.error(&format!("unknown item {name}")))
    }

    fn cup_id(&self, name: &str, d: &Dat) -> Result<i32, String> {
        let at = self.cups.iter().position(|c| c.name.eq_ignore_ascii_case(name));
        at.map(|i| i as i32 + 1)
            .ok_or_else(|| d.error(&format!("unknown cup {name}")))
    }

    /// 0x4d1600, 0x523ab0, 0x4ebf00.
    fn read_tables(&mut self, read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<(), String> {
        let t = &mut self.tables;
        for (file, table) in TUNING_FILES.iter().zip(&mut t.tuning) {
            let text = read(&format!("DATA/ASCII/TUNING/{file}.DAT"))?;
            let mut d = Dat::new(file, &text);
            while let Some(tag) = d.tag() {
                match (tag.to_ascii_uppercase().as_str(), table.last_mut()) {
                    ("TRACK", _) => table.push((d.word().into(), Default::default())),
                    ("CAR_GROUP_TYPE", Some(row)) => {
                        let class = d.choice(&CLASSES[..6])? as usize;
                        row.1[class - 1] = [d.float(), d.float(), d.float()];
                    }
                    _ => return d.unknown(tag),
                }
            }
        }
        let text = read("DATA/ASCII/DIFFMULT/SECONDS.DAT")?;
        let mut d = Dat::new("SECONDS.DAT", &text);
        t.seconds = std::array::from_fn(|_| [d.float(), d.float()]);
        let text = read("DATA/ASCII/DIFFMULT/SKILLS.DAT")?;
        let mut d = Dat::new("SKILLS.DAT", &text);
        t.skills = std::array::from_fn(|_| [d.float(), d.float(), d.float()]);
        let text = read("DATA/ASCII/DIFFMULT/TIMEATTA.DAT")?;
        let mut d = Dat::new("TIMEATTA.DAT", &text);
        t.time_attack = std::array::from_fn(|_| d.float());
        let text = read("DATA/ASCII/GAMEDATA.DAT")?;
        let mut d = Dat::new("GAMEDATA.DAT", &text);
        while let Some(tag) = d.tag() {
            if tag.eq_ignore_ascii_case("DIFFICULTY_LEVEL") {
                d.word();
            } else {
                t.fallback = d.float();
            }
        }
        Ok(())
    }

    /// 0x4d1790: the first number is the base of HARD; the others replace MEDIUM and EASY when they are not 0.
    fn read_times(&mut self, file: &[u8]) -> Result<(), String> {
        let k = self.tables.time_attack;
        let mut d = Dat::new("TIME.DAT", file);
        let mut track = None;
        while let Some(tag) = d.tag() {
            match tag.to_ascii_uppercase().as_str() {
                "TRACK" => {
                    let name = d.word();
                    track = Some(
                        self.track_by_name(name)
                            .ok_or_else(|| d.error(&format!("unknown track {name}")))?,
                    );
                }
                "CAR_GROUP_TYPE" => {
                    let class = d.choice(&CLASSES[..6])? as usize;
                    let track = track.ok_or_else(|| d.error("a time without a track"))?;
                    let base = d.float();
                    for level in [3, 2, 1] {
                        let own = if level == 3 { 0.0 } else { d.float() };
                        let time = if own == 0.0 { (r(base) * k[level - 1]).s() } else { own };
                        self.tracks[track].targets[class][level] = round(time);
                    }
                }
                _ => return d.unknown(tag),
            }
        }
        Ok(())
    }

    /// 0x51f620.
    pub fn car_by_name(&self, name: &str) -> Option<usize> {
        self.cars.iter().position(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// 0x51f660: the car of a lap record, by the text id of its name.
    pub fn car_by_text(&self, text: i32) -> Option<usize> {
        self.cars.iter().position(|c| c.text == text)
    }

    /// 0x523250.
    pub fn track_by_name(&self, name: &str) -> Option<usize> {
        self.tracks.iter().position(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// Rules of a mode 1..=11.
    pub fn mode(&self, id: i32) -> &Mode {
        &self.modes[id as usize - 1]
    }

    /// The classes of the class page: those of the approved cars, in the order of their first car.
    pub fn classes(&self) -> Vec<i32> {
        distinct(self.cars.iter().filter(|c| c.approved).map(|c| c.class))
    }

    /// The approved cars of a class in the order of the grid; 16 make a page.
    pub fn cars_of_class(&self, class: i32) -> Vec<usize> {
        let has = |i: &usize| self.cars[*i].approved && self.cars[*i].class == class;
        (0..self.cars.len()).filter(has).collect()
    }

    /// The locations of the location page, in the order of their first track.
    pub fn locations(&self) -> Vec<i32> {
        distinct(self.tracks.iter().map(|t| t.location))
    }

    /// The tracks of a location in the order of the row; 6 make a page.
    pub fn tracks_of_location(&self, location: i32) -> Vec<usize> {
        let has = |i: &usize| self.tracks[*i].location == location;
        (0..self.tracks.len()).filter(has).collect()
    }

    /// The cars that have a challenge, in the order of the database. A challenge is named by its car.
    pub fn challenges(&self) -> Vec<usize> {
        let has = |i: &usize| !self.cars[*i].challenge.is_empty();
        (0..self.cars.len()).filter(has).collect()
    }
}

fn is_current(word: &str) -> bool {
    word.eq_ignore_ascii_case("CURRENT")
}

fn speech(d: &mut Dat) -> Result<i32, String> {
    let word = d.word();
    speech_sample(word).ok_or_else(|| d.error(&format!("unknown sample {word}")))
}

fn distinct(numbers: impl Iterator<Item = i32>) -> Vec<i32> {
    let mut out = Vec::new();
    for n in numbers {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// 0x4d1920: whole seconds, half up.
fn round(v: f32) -> f32 {
    if r(v).frac() >= 0.5 { v.ceil() } else { v.floor() }
}

/// 0x51dc80: names of the body records with their model folders; a body without one has its ancestor's (0x51e440).
fn body_models(file: &[u8]) -> Vec<(String, String)> {
    let mut d = Dat::new("BODYDATA.DAT", file);
    let mut out: Vec<(String, String)> = Vec::new();
    while let Some(tag) = d.tag() {
        if tag.eq_ignore_ascii_case("AEROFOIL") {
            // Its own `:TYPE` follows.
            d.tag();
        } else if tag.eq_ignore_ascii_case("TYPE") {
            out.push((d.word().into(), String::new()));
        } else if tag.eq_ignore_ascii_case("OBJECT_3D_SHAPE") {
            let word = d.word();
            if let Some(body) = out.last_mut() {
                body.1 = word.into();
            }
        } else if tag.eq_ignore_ascii_case("INHERIT_TYPE") {
            let word = d.word();
            let from = out.iter().find(|b| b.0.eq_ignore_ascii_case(word));
            if let (Some(from), Some(body)) = (from.map(|b| b.1.clone()), out.last_mut())
                && body.1.is_empty()
            {
                body.1 = from;
            }
        }
    }
    out
}

/// What the class page and the rules know about a class (0x590b20; 6 and 7 from the plugin).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassInfo {
    /// Name of its text.
    pub text: &'static str,
    /// Location offered first.
    pub first_location: i32,
    /// Bit L = may race at location L.
    pub locations: i32,
    /// Class whose times, tuning values and multipliers it uses.
    pub rules_as: i32,
    /// Announcer sample when it is chosen (0x51d6c0).
    pub speech: i32,
}

/// The class table; `class` is 1..=7.
pub fn class_info(class: i32) -> ClassInfo {
    let row = |text, first_location, locations, rules_as, speech| ClassInfo {
        text,
        first_location,
        locations,
        rules_as,
        speech,
    };
    match class {
        1 => row("TXT_CAR_THEME_ROAD_1", 3, 0x3c, 1, 0x89),
        2 => row("TXT_CAR_THEME_ROAD_2", 3, 0x3c, 2, 0x8f),
        3 => row("TXT_CAR_THEME_OFF_ROAD", 6, 0x7e, 3, 0x90),
        4 => row("TXT_CAR_THEME_PERFORMANCE", 3, 0x3c, 4, 0x92),
        5 => row("TXT_CAR_THEME_VINTAGE", 3, 0x3c, 5, 0x98),
        6 => row("TXT_CAR_THEME_HIGH_PERFORMANCE", 3, 0x3c, 4, 55),
        7 => row("TXT_CAR_THEME_RALLY", 6, 0x7e, 3, 56),
        _ => row("TXT_SYSTEM_INVALID", 0, 0, 0, 0),
    }
}

/// The class in which the rules read a class: 4 for 6, 3 for 7 (0x1000be80 of the plugin).
pub fn rule_class(class: i32) -> i32 {
    match class {
        6 => 4,
        7 => 3,
        c => c,
    }
}

/// 0x490b50: may a class race at a location?
pub fn class_allowed_at(class: i32, location: i32) -> bool {
    class_info(class).locations >> location & 1 == 1
}

/// 0x4abeb0: may a class be chosen for a mode?
pub fn class_allowed_in(class: i32, mode: i32) -> bool {
    class != 5 || !matches!(mode, 4 | 5 | 6 | 8 | 9 | 10 | 11)
}

/// 0x4c4bd1: may a mode be raced at a location?
pub fn mode_allowed_at(mode: i32, location: i32) -> bool {
    !(matches!(mode, 9 | 10) && matches!(location, 1 | 6))
}

/// The name of a location's text, and the announcer sample when it is chosen (0x51d750).
pub fn location_info(location: i32) -> (&'static str, i32) {
    match location {
        1 => ("TXT_TRACKS_THEME_ALASKA", 0x79),
        2 => ("TXT_TRACKS_THEME_ARENA", 0x7d),
        3 => ("TXT_TRACKS_THEME_ENGLAND", 0x7b),
        4 => ("TXT_TRACKS_THEME_JAPAN", 0x7a),
        5 => ("TXT_TRACKS_THEME_OVAL", 0x7d),
        6 => ("TXT_TRACKS_THEME_PACIFIC", 0x7c),
        _ => ("TXT_SYSTEM_INVALID", 0),
    }
}
