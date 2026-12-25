//! The lists that the menus offer (`content-inventory.md`, `addons-plugin.md` 4, 5). Task: career-progression.

/// Files that the lists are made from, by their path in the game directory, upper case, `/` separated.
pub type Files<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// A car of the database (CARDATA.DAT order).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Car {
    /// `:CAR_TYPE`.
    pub name: String,
    /// Text id of the full name.
    pub text: i32,
    /// Class 1..=7 (CAR_GROUP).
    pub class: i32,
    /// Class for the time tables.
    pub time_class: i32,
    /// Livery numbers in letter order.
    pub liveries: Vec<u8>,
    /// Livery at the first visit.
    pub default_livery: u8,
    /// Added by FR3AddOns or a copy of another car.
    pub clone: bool,
}

/// A track of the database (TRACKS.DAT order).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// `:TRACK_NAME`.
    pub name: String,
    /// Text ids of region and name.
    pub text: [i32; 2],
    /// Location 1..=6.
    pub location: i32,
    /// 1 OFFROAD, 2 OVAL, 3 ROAD.
    pub terrain: i32,
    /// Ported from Ford Racing 2: other grid spacing.
    pub fr2: bool,
}

/// Rules of a mode (RULES.DAT, `modes-standard.md` 1.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mode {
    /// 1..=11.
    pub id: i32,
    /// Cars at least and at most.
    pub cars: [i32; 2],
    /// Laps at most.
    pub max_laps: i32,
    /// Text ids: name in a race, help, how to, description.
    pub texts: [i32; 4],
    /// Announcer line.
    pub speech: i32,
}

/// A cup (COMP.DAT, `progression.md` 3.1); index 0 is cup 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cup {
    /// `:NAME`.
    pub name: String,
    /// Title text id.
    pub text: i32,
    /// Recommended car.
    pub car: usize,
    /// Five rivals.
    pub rivals: Vec<usize>,
    /// 1..=3.
    pub level: i32,
    /// Track, laps and mode of each round.
    pub rounds: Vec<(usize, i32, i32)>,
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
    /// 28.
    pub challenges: Vec<crate::challenge::Challenge>,
}

impl Content {
    /// Reads the databases.
    pub fn load(files: Files) -> Result<Self, String> {
        let _ = files;
        todo!("career-progression")
    }
}
