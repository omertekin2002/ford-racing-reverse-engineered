//! How the game is, for tests, tools and the statistics of the web page: the same numbers that `race-flow_timeline.py` reads from the original.

use serde_json::{Value, json};

/// A car of the race.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarStatus {
    /// Place in the grid, 0 = last.
    pub grid: i32,
    /// CARDATA name.
    pub name: String,
    /// Livery letter.
    pub livery: i32,
    /// Player, -1 for the AI.
    pub player: i32,
    /// Control type.
    pub control: i32,
    /// Way since the start in laps.
    pub progress: f32,
    /// Lap.
    pub lap: i32,
    /// Position in the race, 1..=6.
    pub position: i32,
    /// Speed, m/s.
    pub speed: f32,
    /// Place in the world.
    pub place: [f32; 3],
}

/// The state at the end of a pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Stage of the gameflow.
    pub stage: i32,
    /// Page, 0 before the first.
    pub module: i32,
    /// Pages behind it.
    pub depth: usize,
    /// Race state: 4 without a race.
    pub race_state: i32,
    /// Kind of game.
    pub kind: i32,
    /// Kind of single player game.
    pub single: i32,
    /// What is drawn.
    pub show: i32,
    /// A race is loaded.
    pub race: bool,
    /// It stands still behind the pause menu.
    pub paused: bool,
    /// The attract demo runs.
    pub demo: bool,
    /// 1 idle, 2 recording, 3 playing.
    pub replay: i32,
    /// Track, mode and laps of the race.
    pub track: String,
    /// See `track`.
    pub mode: i32,
    /// See `track`.
    pub laps: i32,
    /// Seconds that were simulated since the start of the program.
    pub game_time: f32,
    /// Ticks of the race.
    pub ticks: u32,
    /// Row of the frame table.
    pub row: i32,
    /// Length of the last pass.
    pub frame_dt: f32,
    /// The game generator.
    pub rng: u32,
    /// The profile in use.
    pub profile: Option<usize>,
    /// Level of the race.
    pub level: i32,
    /// Cars by their place in the grid.
    pub cars: Vec<CarStatus>,
    /// Passes of the main loop.
    pub passes: u64,
}

impl Status {
    /// As JSON.
    pub fn json(&self) -> Value {
        let cars = self.cars.iter().map(|c| {
            json!({
                "grid": c.grid, "name": c.name, "livery": c.livery, "player": c.player, "control": c.control, "progress": c.progress,
                "lap": c.lap, "position": c.position, "speed": c.speed, "place": c.place,
            })
        });
        json!({
            "stage": self.stage, "module": self.module, "depth": self.depth, "raceState": self.race_state, "kind": self.kind,
            "single": self.single, "show": self.show, "race": self.race, "paused": self.paused, "demo": self.demo,
            "replay": self.replay, "track": self.track, "mode": self.mode, "laps": self.laps, "gameTime": self.game_time,
            "ticks": self.ticks, "row": self.row, "frameDt": self.frame_dt, "rng": self.rng, "profile": self.profile,
            "level": self.level, "passes": self.passes, "cars": cars.collect::<Vec<_>>(),
        })
    }

    /// The fields whose changes tell the way through the game.
    pub fn way(&self) -> [i32; 7] {
        [
            self.stage,
            self.module,
            self.race_state,
            self.kind,
            self.single,
            i32::from(self.paused),
            i32::from(self.demo),
        ]
    }
}
