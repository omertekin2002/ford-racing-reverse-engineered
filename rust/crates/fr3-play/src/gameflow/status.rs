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
    /// Opacity by the network game, and whether others touch the car.
    pub opacity: f32,
    /// See `opacity`.
    pub solid: bool,
    /// Revolutions a minute.
    pub rpm: f32,
}

/// A member of a network game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemberStatus {
    /// His number.
    pub id: i32,
    /// His name.
    pub name: String,
    /// 1 SELECT CAR, 2 RACING, 3 READY, 4 SETTINGS, 5 WAITING.
    pub status: i32,
    /// Number of his car and its livery letter.
    pub car: [i32; 2],
    /// Place on the grid, 0 = first.
    pub start_place: i32,
    /// Place and time of the last race, -1 and 0 while they are not known.
    pub result: (i32, f32),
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
    /// Speed of its time: 0 when it is paused or the window has no focus (0x8e3544).
    pub scale: f32,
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
    /// State of the network session, 0 without one (0x58f68c).
    pub session: i32,
    /// Its members.
    pub members: Vec<MemberStatus>,
}

impl Status {
    /// As JSON.
    pub fn json(&self) -> Value {
        let cars = self.cars.iter().map(|c| {
            json!({
                "grid": c.grid, "name": c.name, "livery": c.livery, "player": c.player, "control": c.control, "progress": c.progress,
                "lap": c.lap, "position": c.position, "speed": c.speed, "place": c.place, "opacity": c.opacity, "solid": c.solid, "rpm": c.rpm,
            })
        });
        let members = self.members.iter().map(|m| {
            json!({
                "id": m.id, "name": m.name, "status": m.status, "car": m.car, "startPlace": m.start_place,
                "place": m.result.0, "time": m.result.1,
            })
        });
        let of_status = |status: i32| self.members.iter().filter(|m| m.status == status).count();
        let finished = self.members.iter().filter(|m| m.result.1 > 0.0).count();
        json!({
            "netFinished": finished, "session": self.session, "netMembers": self.members.len(), "netRacing": of_status(2), "netReady": of_status(3),
            "members": members.collect::<Vec<_>>(),
            "stage": self.stage, "module": self.module, "depth": self.depth, "raceState": self.race_state, "kind": self.kind,
            "single": self.single, "show": self.show, "race": self.race, "paused": self.paused, "scale": self.scale, "demo": self.demo,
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
