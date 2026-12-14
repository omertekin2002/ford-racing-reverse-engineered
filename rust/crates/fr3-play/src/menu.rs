//! A minimal front end in the game's own fonts: pick the mode, track, car, laps, difficulty and gearbox, then race.
//! Up and down move between rows, left and right change a value, Enter starts the race (Escape quits natively). It is
//! not the game's `.UI` menus (those are the TypeScript build's); it only chooses a [`RaceSetup`].

use fr3_formats::databases::{RacingLine, parse_racing_line};
use fr3_physics::race::{ELIMINATION_LAPS, OVERTAKE_LAPS, RaceMode, validate_circuit};
use fr3_vfs::Vfs;
use winit::keyboard::KeyCode;

use crate::session::{PLAYABLE_MODES, RaceSetup, Tables, display_name, read_text};

/// What a key press in the menu asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuAction {
    None,
    /// The focus or a value moved.
    Moved,
    Start(RaceSetup),
    Quit,
}

/// The rows, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Mode,
    Track,
    Car,
    Laps,
    Difficulty,
    Gearbox,
    Start,
}

pub const ROWS: [Row; 7] = [
    Row::Mode,
    Row::Track,
    Row::Car,
    Row::Laps,
    Row::Difficulty,
    Row::Gearbox,
    Row::Start,
];

pub const DIFFICULTIES: [&str; 3] = ["EASY", "MEDIUM", "HARD"];

pub struct Menu {
    pub tracks: Vec<String>,
    pub cars: Vec<String>,
    mode: usize,
    track: usize,
    car: usize,
    laps: u32,
    difficulty: usize,
    automatic: bool,
    pub focus: usize,
    /// A line under the rows: the last race's error, or what is loading.
    pub message: Option<String>,
}

/// The tracks a race can run on: every `TRACKS.DAT` track whose model and racing line are present and whose racing
/// line is a circuit, in the database's order.
pub fn available_tracks(vfs: &dyn Vfs, tables: &Tables) -> Vec<String> {
    tables
        .tracks
        .values()
        .map(|record| record.id.to_uppercase())
        .filter(|id| {
            vfs.exists(&format!("3DDATA/TRACKS/{id}/3dobjs.xbx"))
                && read_text(vfs, &format!("DATA/ASCII/TRACKS/{id}.DAT"))
                    .ok()
                    .and_then(|text| parse_racing_line(&text).ok())
                    .is_some_and(|line: RacingLine| validate_circuit(&line).is_ok())
        })
        .collect()
}

/// The cars whose model is present, in the database's order.
pub fn available_cars(vfs: &dyn Vfs, tables: &Tables) -> Vec<String> {
    tables
        .vehicles
        .cars
        .values()
        .filter(|car| {
            fr3_formats::databases::resolve_car_config(&tables.vehicles, &car.id)
                .is_ok_and(|config| vfs.exists(&format!("{}/3dobjs.xbx", config.shape_folder)))
        })
        .map(|car| car.id.to_uppercase())
        .collect()
}

impl Menu {
    pub fn new(tracks: Vec<String>, cars: Vec<String>, initial: &RaceSetup) -> Menu {
        let find = |list: &[String], id: &str| list.iter().position(|t| t.eq_ignore_ascii_case(id)).unwrap_or(0);
        Menu {
            mode: PLAYABLE_MODES.iter().position(|m| *m == initial.mode).unwrap_or(0),
            track: find(&tracks, &initial.track),
            car: find(&cars, &initial.car),
            tracks,
            cars,
            laps: (initial.laps as u32).clamp(1, 9),
            difficulty: initial.difficulty.min(2),
            automatic: initial.automatic,
            focus: ROWS.len() - 1,
            message: None,
        }
    }

    pub fn mode(&self) -> RaceMode {
        PLAYABLE_MODES[self.mode]
    }

    /// The race the rows describe.
    pub fn setup(&self) -> RaceSetup {
        RaceSetup {
            track: self.tracks.get(self.track).cloned().unwrap_or_default(),
            car: self.cars.get(self.car).cloned().unwrap_or_default(),
            laps: f64::from(self.laps),
            mode: self.mode(),
            difficulty: self.difficulty,
            automatic: self.automatic,
            ..RaceSetup::default()
        }
    }

    /// Each row's label, value, and whether it can change (ELIMINATION, OVERTAKE and DRAFTING fix their laps).
    pub fn rows(&self) -> Vec<(&'static str, String, bool)> {
        ROWS.iter()
            .map(|row| match row {
                Row::Mode => ("MODE", self.mode().name().replace('_', " "), true),
                Row::Track => (
                    "TRACK",
                    self.tracks.get(self.track).map_or("-".to_owned(), |t| t.clone()),
                    self.tracks.len() > 1,
                ),
                Row::Car => (
                    "CAR",
                    self.cars.get(self.car).map_or("-".to_owned(), |c| display_name(c)),
                    self.cars.len() > 1,
                ),
                Row::Laps => match self.mode() {
                    RaceMode::Elimination => ("LAPS", format!("{ELIMINATION_LAPS}"), false),
                    RaceMode::Overtake => ("LAPS", format!("{OVERTAKE_LAPS} (TIMED)"), false),
                    RaceMode::Drafting => ("LAPS", "- (TIMED)".to_owned(), false),
                    _ => ("LAPS", self.laps.to_string(), true),
                },
                Row::Difficulty => ("DIFFICULTY", DIFFICULTIES[self.difficulty].to_owned(), true),
                Row::Gearbox => (
                    "GEARBOX",
                    if self.automatic { "AUTOMATIC" } else { "MANUAL" }.to_owned(),
                    true,
                ),
                Row::Start => ("START RACE", String::new(), true),
            })
            .collect()
    }

    fn change(&mut self, step: i64) -> bool {
        let wrap = |value: usize, len: usize| -> usize {
            if len == 0 {
                0
            } else {
                (value as i64 + step).rem_euclid(len as i64) as usize
            }
        };
        match ROWS[self.focus] {
            Row::Mode => self.mode = wrap(self.mode, PLAYABLE_MODES.len()),
            Row::Track => self.track = wrap(self.track, self.tracks.len()),
            Row::Car => self.car = wrap(self.car, self.cars.len()),
            Row::Laps => {
                if matches!(
                    self.mode(),
                    RaceMode::Elimination | RaceMode::Overtake | RaceMode::Drafting
                ) {
                    return false;
                }
                self.laps = (self.laps as i64 - 1 + step).rem_euclid(9) as u32 + 1;
            }
            Row::Difficulty => self.difficulty = wrap(self.difficulty, 3),
            Row::Gearbox => self.automatic = !self.automatic,
            Row::Start => return false,
        }
        true
    }

    pub fn key(&mut self, key: KeyCode) -> MenuAction {
        use KeyCode::*;
        match key {
            ArrowUp | KeyW => {
                self.focus = (self.focus + ROWS.len() - 1) % ROWS.len();
                MenuAction::Moved
            }
            ArrowDown | KeyS => {
                self.focus = (self.focus + 1) % ROWS.len();
                MenuAction::Moved
            }
            ArrowLeft | KeyA if self.change(-1) => MenuAction::Moved,
            ArrowRight | KeyD if self.change(1) => MenuAction::Moved,
            Enter | NumpadEnter | Space => {
                if ROWS[self.focus] == Row::Start || key != Space {
                    if self.tracks.is_empty() || self.cars.is_empty() {
                        self.message = Some("NO TRACKS OR CARS FOUND".to_owned());
                        return MenuAction::None;
                    }
                    MenuAction::Start(self.setup())
                } else if self.change(1) {
                    MenuAction::Moved
                } else {
                    MenuAction::None
                }
            }
            Escape => MenuAction::Quit,
            _ => MenuAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_pick_a_setup_and_fix_the_laps_of_the_fixed_modes() {
        let mut menu = Menu::new(
            vec!["ENGAF".into(), "ICEAF".into()],
            vec!["FORD_GT".into(), "RS200".into()],
            &RaceSetup::default(),
        );
        assert_eq!(menu.key(KeyCode::Enter), MenuAction::Start(menu.setup()));
        menu.focus = 0;
        assert_eq!(menu.key(KeyCode::ArrowRight), MenuAction::Moved);
        assert_eq!(menu.mode(), RaceMode::RacingBoost);
        menu.key(KeyCode::ArrowRight);
        assert_eq!(menu.mode(), RaceMode::Elimination);
        menu.key(KeyCode::ArrowDown);
        menu.key(KeyCode::ArrowLeft);
        assert_eq!(menu.setup().track, "ICEAF");
        menu.key(KeyCode::ArrowDown);
        menu.key(KeyCode::ArrowRight);
        assert_eq!(menu.setup().car, "RS200");
        menu.key(KeyCode::ArrowDown);
        assert_eq!(
            menu.key(KeyCode::ArrowRight),
            MenuAction::None,
            "ELIMINATION's laps are fixed"
        );
        assert_eq!(menu.rows()[3].1, "3");
        menu.key(KeyCode::ArrowDown);
        menu.key(KeyCode::ArrowRight);
        menu.key(KeyCode::ArrowDown);
        menu.key(KeyCode::ArrowRight);
        let setup = menu.setup();
        assert_eq!((setup.difficulty, setup.automatic), (2, false));
        assert_eq!(menu.key(KeyCode::Escape), MenuAction::Quit);
    }
}
