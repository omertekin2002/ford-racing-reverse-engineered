//! From the choices of the menus to a race that can be loaded (`modes-standard.md` 2, 3, `content-inventory.md` 6).
//!
//! The order of the original: the race record is cleared when the mode is chosen, the car pages add the players, the
//! options page sets laps and fills the field ([`Race::fill_opponents`]); quick races and challenges come from a file
//! ([`read_race_file`]), a cup's round from its record ([`Race::cup_round`]). Then [`prepare`] does what is decided
//! while the race loads.

use crate::Career;
use crate::content::{Content, LEVELS, LIVERIES, MODES, Mode, Tuning};
use crate::dat::Dat;
use fr3_base::rng::Lcg;

/// Control types of a participant (0x590a7c).
pub mod control {
    /// Driven by the AI.
    pub const AI_ACTIVE: i32 = 1;
    /// RELAY: waits for the baton.
    pub const AI_INACTIVE: i32 = 2;
    /// Another machine.
    pub const NETWORK: i32 = 3;
    /// A player.
    pub const PLAYER_ACTIVE: i32 = 5;
    /// RELAY: the player's next cars.
    pub const PLAYER_INACTIVE: i32 = 6;
}

/// Names of the control types (0x590a7c).
const CONTROLS: [&str; 7] = [
    "INVALID",
    "AI_ACTIVE",
    "AI_INACTIVE",
    "NETWORK",
    "NONE",
    "PLAYER_ACTIVE",
    "PLAYER_INACTIVE",
];

/// The rival of WORK_4 is not in CARDATA.DAT, and the original crashes when that race is loaded (0x4dd132,
/// `content-inventory.md` 9). The port puts the car there whose off-road copy it was (`deviations.md`).
const MISSING_CARS: [(&str, &str); 1] = [("POWERSTROKE_OFFROAD", "POWERSTROKE")];

/// A participant (0x6c bytes in the original); the field names of `fr3_sim::world::race::Participant`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entrant {
    /// Car index.
    pub car: usize,
    /// Livery letter, 0 = chosen when the race is made.
    pub livery: u8,
    /// 0, 1, or -1 for an AI and the waiting cars of a team.
    pub player: i32,
    /// See [`control`].
    pub control: i32,
    /// RELAY team.
    pub team: i32,
    /// +54. In a cup 0 = the player, i = rival i of COMP.DAT.
    pub cup_entrant: i32,
    /// +58. Place in the grid, 0 = last.
    pub grid_index: i32,
    /// Slot in a network game; the grid follows it instead of `grid_index` (0x5262fb).
    pub net_slot: Option<i32>,
    /// Start position in m along the line, negative = before it, and in m to the right. The start progress (+5c) is the
    /// first divided by the length of the track, stored as f32 (0x529d10).
    pub start: [f32; 2],
}

/// Kind of game (gameflow +b90, +b98).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Flow {
    #[default]
    Quick,
    Cup,
    Challenge,
    Collection,
    SplitScreen,
    Network,
    /// The attract demo.
    Demo,
}

impl Flow {
    /// The original's numbers: 1 quick race and demo, 2 single player, 3 split screen, 6 network; and for single player
    /// 1 cup, 2 challenge, 3 collection.
    pub fn numbers(self) -> (i32, i32) {
        match self {
            Self::Quick | Self::Demo => (1, 0),
            Self::Cup => (2, 1),
            Self::Challenge => (2, 2),
            Self::Collection => (2, 3),
            Self::SplitScreen => (3, 0),
            Self::Network => (6, 0),
        }
    }
}

/// A race record (0x48 bytes in the original) with everything that is decided before loading.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Race {
    /// Track index.
    pub track: usize,
    /// 1..=11.
    pub mode: i32,
    /// Laps.
    pub laps: i32,
    /// 1..=3. Set by [`prepare`].
    pub level: i32,
    /// In list order: the original's participant list from its head. **A new participant goes to the head**, so before
    /// [`prepare`] the last one added is first; afterwards the car on pole is first and the player last.
    pub entrants: Vec<Entrant>,
    /// Session +6c: the mode's value of the tuning tables for track, class and level (0x4ec2fd). For the solo modes 9, 10
    /// and 11 the last number of GAMEDATA.DAT.
    pub tuning: f32,
    /// What the mode's init reads, in its order:
    ///
    /// | mode | values |
    /// |---|---|
    /// | OVERTAKE | OT_TIME, OTSPC1, OTSPC2, OTLIMIT |
    /// | DRAFTING | DRTIME |
    /// | RACELINE | time target for HARD |
    /// | DRIVING_SKILLS | k1, k2, k3, target for the level, SKILLS |
    /// | SECONDS_OUT | k1, k2, target for HARD, SECONDS |
    /// | TIMEATTACK | target for the level or the player's own record, 1 if in record mode |
    ///
    /// The others read nothing.
    pub targets: Vec<f32>,
}

/// Kinds of field (0x526350).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    /// 1 MIX: other cars of the player's class.
    Mixed,
    /// 2 MATCH: the player's own car.
    Match,
}

/// Least and most opponents that can be chosen (0x49f3a0). In split screen the least is one too low, and the page
/// shows it.
pub fn opponent_range(mode: &Mode, humans: i32, split_screen: bool) -> [i32; 2] {
    let n = 1 + i32::from(split_screen);
    [mode.cars[0] - n, (mode.cars[1] - n).min(6 - humans)]
}

/// Launch ratings of the AI cars from pole backwards (0x527010): so many cars get type 4 (super start), the next so many
/// type 1, the rest 0.
pub fn super_starts(mode: i32, level: i32) -> [i32; 2] {
    match (mode, level) {
        (1 | 2 | 3 | 7 | 8, 1) => [0, 2],
        (1 | 2 | 3 | 7 | 8, 2) => [1, 2],
        (1 | 2 | 3 | 7 | 8, _) => [3, 2],
        (5, 1) => [0, 5],
        (5, _) => [5, 0],
        _ => [0, 0],
    }
}

/// How the next free livery is found (0x4dd120, ECX and 0x8db790).
#[derive(Default)]
struct Liveries {
    last: Option<u32>,
}

impl Liveries {
    /// 0x4dd120: the first call of a walk draws, the later ones count on from the reduced number.
    fn pick(&mut self, content: &Content, rng: &mut Lcg, entrants: &[Entrant], car: usize) -> u8 {
        let mut next = |last: Option<u32>| last.map_or_else(|| rng.draw(), |i| i + 1);
        let lines = &content.cars[car].liveries;
        let humans = entrants.iter().filter(|e| e.player >= 0).count();
        if humans >= lines.len() {
            let i = next(self.last) % lines.len().max(1) as u32;
            self.last = Some(i);
            return lines.get(i as usize).map_or(0, |l| l.letter);
        }
        let mut free = [false; LIVERIES.len()];
        for l in lines {
            free[l.letter as usize] = true;
        }
        let mut count = lines.len();
        let own = |e: &&Entrant| {
            matches!(e.control, control::PLAYER_ACTIVE | control::PLAYER_INACTIVE) && e.car == car && e.livery != 0
        };
        for e in entrants.iter().filter(own) {
            free[e.livery as usize] = false;
            // Counted down once for each, also for two players with the same livery.
            count = count.wrapping_sub(1);
        }
        if count == 0 || count > lines.len() {
            count = lines.len();
        }
        let i = next(self.last) % count as u32;
        self.last = Some(i);
        let letter = (0..free.len()).filter(|&l| free[l]).nth(i as usize);
        letter.map_or(i as u8, |l| l as u8)
    }
}

impl Race {
    /// 0x525ca0: adds a participant at the head. A player who is already there only gets the other car.
    pub fn add(&mut self, car: usize, control: i32, player: i32, team: i32) -> &mut Entrant {
        let known = self.entrants.iter().position(|e| player >= 0 && e.player == player);
        if let Some(i) = known {
            self.entrants[i].car = car;
            return &mut self.entrants[i];
        }
        let entrant = Entrant {
            car,
            player,
            control,
            team,
            grid_index: self.entrants.len() as i32,
            ..Entrant::default()
        };
        self.entrants.insert(0, entrant);
        &mut self.entrants[0]
    }

    /// Adds a player with a livery, as the car pages do (0x49cd70): player 1 is team 0, player 2 is team 1.
    pub fn add_player(&mut self, player: i32, car: usize, livery: u8) {
        self.add(car, control::PLAYER_ACTIVE, player, player).livery = livery;
    }

    /// Number of players.
    pub fn humans(&self) -> i32 {
        self.entrants.iter().filter(|e| e.player >= 0).count() as i32
    }

    /// 0x526350: fills the field with `count` opponents. RELAY makes its two teams and ignores the count.
    pub fn fill_opponents(&mut self, content: &Content, rng: &mut Lcg, count: i32, field: FieldType) {
        use control::*;
        let class = self.entrants.first().map_or(0, |e| content.cars[e.car].class);
        let mut own: [Option<usize>; 2] = [None; 2];
        for e in self.entrants.iter().filter(|e| e.control == PLAYER_ACTIVE) {
            own[e.player as usize] = Some(e.car);
        }
        let Some(first) = own[0] else { return };
        let second = own[1].unwrap_or(first);
        if self.mode == 8 {
            self.add(first, PLAYER_INACTIVE, -1, 0);
            self.add(first, PLAYER_INACTIVE, -1, 0);
            if self.humans() == 1 {
                self.add(first, AI_ACTIVE, -1, 1);
                self.add(first, AI_INACTIVE, -1, 1);
                self.add(first, AI_INACTIVE, -1, 1);
            } else {
                self.add(second, PLAYER_INACTIVE, -1, 1);
                self.add(second, PLAYER_INACTIVE, -1, 1);
            }
        } else {
            for i in 0..count {
                self.add(if i % 2 == 0 { first } else { second }, AI_ACTIVE, -1, 0);
            }
        }
        let mut liveries = Liveries::default();
        match field {
            FieldType::Mixed => {
                let cars: Vec<usize> = (0..content.cars.len())
                    .filter(|&i| content.cars[i].class == class)
                    .collect();
                let mut used: Vec<i32> = cars
                    .iter()
                    .map(|&c| own.iter().filter(|&&o| o == Some(c)).count() as i32)
                    .collect();
                for i in 0..self.entrants.len() {
                    if !matches!(self.entrants[i].control, AI_ACTIVE | AI_INACTIVE | PLAYER_INACTIVE) {
                        continue;
                    }
                    let least = used.iter().copied().min().unwrap_or(0);
                    let n = loop {
                        let n = rng.draw() as usize % cars.len();
                        if used[n] == least {
                            break n;
                        }
                    };
                    self.entrants[i].car = cars[n];
                    used[n] += 1;
                    self.entrants[i].livery = liveries.pick(content, rng, &self.entrants, cars[n]);
                }
            }
            FieldType::Match => {
                for i in 0..self.entrants.len() {
                    if self.entrants[i].control == AI_ACTIVE {
                        let car = self.entrants[i].car;
                        self.entrants[i].livery = liveries.pick(content, rng, &self.entrants, car);
                    }
                }
            }
        }
    }

    /// 0x527770: a round of a cup, `round` from 0. The caller also stores the cup's level in the profile.
    pub fn cup_round(content: &Content, cup: usize, round: usize, car: usize, livery: u8) -> Self {
        let c = &content.cups[cup];
        let r = c.rounds[round];
        let mut race = Self {
            track: r.track,
            mode: r.mode,
            laps: r.laps,
            level: c.level,
            ..Self::default()
        };
        race.add(car, control::PLAYER_ACTIVE, 0, 0).livery = livery;
        for &rival in &c.rivals {
            race.add(rival, control::AI_ACTIVE, -1, 0);
        }
        race
    }

    /// 0x526fa0: liveries for the participants without one.
    fn assign_liveries(&mut self, content: &Content, rng: &mut Lcg) {
        let mut liveries = Liveries::default();
        for i in 0..self.entrants.len() {
            if self.entrants[i].livery == 0 {
                let car = self.entrants[i].car;
                self.entrants[i].livery = liveries.pick(content, rng, &self.entrants, car);
            }
        }
    }

    /// 0x5261b0: players first, numbered from the last grid place; then the list is turned round.
    fn sort_grid(&mut self) {
        let n = self.entrants.len();
        for (i, e) in self.entrants.iter_mut().enumerate() {
            e.cup_entrant = (n - 1 - i) as i32;
        }
        // The C library's sort (0x534858) below 16 elements; it is not stable.
        let rank = |e: &Entrant| i32::from(e.control != control::PLAYER_ACTIVE);
        for gap in [3, 1] {
            for i in (gap..n).step_by(gap) {
                let mut j = i;
                while j > 0 && rank(&self.entrants[j - gap]) > rank(&self.entrants[j]) {
                    self.entrants.swap(j - gap, j);
                    j -= gap;
                }
            }
        }
        for (i, e) in self.entrants.iter_mut().enumerate() {
            e.grid_index = i as i32;
        }
        self.entrants.reverse();
    }

    /// 0x5262c0, 0x5267d0: start places.
    fn place_on_grid(&mut self, content: &Content) {
        if self.mode != 8 {
            self.sort_grid();
        }
        let cars = self.entrants.len() as i32;
        let humans = self.humans();
        let track = &content.tracks[self.track];
        let (pitch, first) = if track.fr2 { (15, 20) } else { (20, 10) };
        let slot = |index: i32| -((cars - (index + 1)) * pitch + first) as f32;
        let side = |index: i32| if index % 2 == 0 { -2.5 } else { 2.5 };
        for e in &mut self.entrants {
            let index = e.grid_index;
            e.start = match self.mode {
                _ if e.net_slot.is_some() => e.net_slot.map_or([0.0; 2], |s| [slot(s), side(s)]),
                1 | 2 | 3 | 7 if cars < 3 && humans == 2 => [0.0, side(index)],
                1 | 2 | 3 | 7 => [slot(index), side(index)],
                4 | 9 | 10 => [0.0001, 0.0],
                5 | 8 => [-20.0, side(index)],
                11 if track.name.eq_ignore_ascii_case("JAPCF") => [-375.0, 0.0],
                11 => [-450.0, 0.0],
                _ => [0.0, 0.0],
            };
        }
    }

    /// 0x4ec2fd: the value of the AI's table for the class **of the head of the list**. While loading that is the
    /// participant added last; [`Race::restart`] calls it again, and then it is the car on pole.
    fn read_tuning(&mut self, content: &Content) {
        let table = match self.mode {
            1 | 2 | 3 | 5 | 8 => Tuning::AiMod,
            7 => Tuning::RacelineMod,
            6 => Tuning::DraftingMod,
            4 => Tuning::OvertakeMod,
            _ => {
                self.tuning = content.tables.fallback;
                return;
            }
        };
        let class = self.entrants.first().map_or(0, |e| content.cars[e.car].class);
        self.tuning = self.table(content, table, class);
    }

    fn table(&self, content: &Content, table: Tuning, class: i32) -> f32 {
        let track = &content.tracks[self.track].name;
        content
            .tables
            .tuning(table, track, class, self.level)
            .unwrap_or_default()
    }

    /// The car in the last grid place, which the original makes last and finds first (0x4f2d5a, 0x4f19a2). With two
    /// players it is mostly that of player 2.
    fn first_car(&self) -> Option<usize> {
        self.entrants.iter().find(|e| e.grid_index == 0).map(|e| e.car)
    }

    /// 0x4f0900(0): the car of player 1.
    fn car_of_player_one(&self) -> Option<usize> {
        self.entrants.iter().find(|e| e.player == 0).map(|e| e.car)
    }
}

/// 0x4a1520: the level of a race.
pub fn level(career: &Career, flow: Flow, race: &Race) -> i32 {
    match flow {
        Flow::Demo => 2,
        Flow::Cup => race.level,
        _ => career.profile().map_or(1, |p| p.level),
    }
}

/// What is decided while a race loads: liveries (0x49f590), tuning value, grid, targets (0x49f610). Draws from
/// `career.rng` when a participant has no livery.
pub fn prepare(career: &mut Career, race: &mut Race, flow: Flow) {
    race.level = level(career, flow, race);
    let content = &career.content;
    race.assign_liveries(content, &mut career.rng);
    race.read_tuning(content);
    race.place_on_grid(content);
    read_targets(career, race, flow);
}

/// RESTART, RETRY and VIEW REPLAY make the session again from the same record (0x49f610 with a session). The tuning value can change, because the
/// list now begins with the car on pole, and so can the target of TIMEATTACK, when the race before has set a record.
pub fn restart(career: &Career, race: &mut Race, flow: Flow) {
    race.read_tuning(&career.content);
    read_targets(career, race, flow);
}

/// What the modes read when the session is made (0x4efee0).
fn read_targets(career: &Career, race: &mut Race, flow: Flow) {
    let content = &career.content;
    let Some(first) = race.first_car() else { return };
    let car = &content.cars[first];
    // The timed modes read the class of player 1's car, OVERTAKE and DRAFTING that of the first car.
    let timed = content.cars[race.car_of_player_one().unwrap_or(first)].time_class;
    let track = &content.tracks[race.track];
    let l = race.level as usize - 1;
    race.targets = match race.mode {
        4 => [
            Tuning::OvertakeTime,
            Tuning::OvertakeStartSpacing,
            Tuning::OvertakeRaceSpacing,
            Tuning::OvertakeLimit,
        ]
        .map(|t| race.table(content, t, car.class))
        .to_vec(),
        6 => vec![race.table(content, Tuning::DraftingTime, car.class)],
        7 => vec![track.target(timed, 3)],
        9 => {
            let [k1, k2, k3] = content.tables.skills[l];
            let factor = race.table(content, Tuning::Skills, timed);
            vec![k1, k2, k3, track.target(timed, race.level), factor]
        }
        10 => {
            let [k1, k2] = content.tables.seconds[l];
            let factor = race.table(content, Tuning::Seconds, timed);
            vec![k1, k2, track.target(timed, 3), factor]
        }
        11 => {
            let own = (flow == Flow::Collection)
                .then(|| career.records[career.current.unwrap_or(0)].own_time(race.track, timed as usize))
                .flatten();
            let target = track.target(timed, race.level);
            let target = own.filter(|&t| t < target).unwrap_or(target);
            vec![target, f32::from(u8::from(flow == Flow::Collection))]
        }
        _ => Vec::new(),
    };
}

/// Reads a race file of `DATA/ASCII/GAMEPLAY` (0x526990): `QRACE_1`, `AM_1`, a challenge. A player gets the first livery
/// of his car, an AI none.
pub fn read_race_file(content: &Content, text: &[u8]) -> Result<Race, String> {
    let mut d = Dat::new("race file", text);
    let mut race = Race::default();
    while let Some(tag) = d.tag() {
        match tag.to_ascii_uppercase().as_str() {
            "TRACK" => {
                let name = d.word();
                race.track = content
                    .track_by_name(name)
                    .ok_or_else(|| d.error(&format!("unknown track {name}")))?;
            }
            "GAMEPLAY" => race.mode = d.choice(&MODES)?,
            "NUMBER_OF_LAPS" => race.laps = d.int(),
            "DIFFICULTY_LEVEL" => race.level = d.choice(&LEVELS)?,
            "PARTICIPANT" => race.entrants.insert(0, Entrant::default()),
            tag => {
                let first = race.entrants.is_empty();
                let index = race.entrants.len() as i32 - 1;
                let e = race.entrants.first_mut().filter(|_| !first);
                let e = e.ok_or_else(|| d.error(&format!("{tag} before a participant")))?;
                match tag {
                    "PLAYER_INDEX" => e.player = 1 + d.choice(&["PLAYER_ONE", "PLAYER_TWO"])?,
                    "TEAM" => e.team = d.int(),
                    "CAR" => {
                        let name = d.word();
                        let other = MISSING_CARS.iter().find(|m| m.0.eq_ignore_ascii_case(name));
                        e.car = content
                            .car_by_name(name)
                            .or_else(|| content.car_by_name(other?.1))
                            .ok_or_else(|| d.error(&format!("unknown car {name}")))?;
                    }
                    "CONTROL" => {
                        e.control = d.choice(&CONTROLS)?;
                        e.grid_index = index;
                        // PLAYER_INDEX was stored one higher, so that 0 means none.
                        e.player -= 1;
                        if matches!(e.control, control::PLAYER_ACTIVE | control::PLAYER_INACTIVE) {
                            e.livery = content.cars[e.car].first_livery();
                        }
                    }
                    "VALID_LIVERY" => e.livery = d.choice(&LIVERIES)? as u8,
                    tag => return d.unknown(tag),
                }
            }
        }
    }
    Ok(race)
}

/// The race file of a quick race by its number 1..=6. The original starts with 1 at every program start and goes on by
/// one with each race, 6 is followed by 1 (0x49a4c0).
pub fn quick_race_file(number: i32) -> String {
    format!("DATA/ASCII/GAMEPLAY/QRACE_{number}.DAT")
}

/// The race file of a car's challenge.
pub fn challenge_file(content: &Content, car: usize) -> String {
    format!("DATA/ASCII/GAMEPLAY/{}.DAT", content.cars[car].challenge)
}
