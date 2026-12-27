//! The rules of a network race on top of RACING (netrac.c, 0x4f6900..0x4f7200; `multiplayer.md` 8.4).
//!
//! The host keeps the table of places: every computer tells him when its car has finished, he sorts the times and sends the places to all. The race of each computer ends at
//! its own finish, the client's when the host says so.

use crate::modes::{self, Mode, racing::Racing};
use crate::world::car::{control, finish};
use crate::world::race::Results;
use crate::world::{CarId, World};
use crate::{ai, multiplayer};
use fr3_base::r;

/// After the first finish the race of the host goes on for this long at most, s (0x4f6ed2).
const TIME_LEFT: f32 = 90.0;
/// Most members of a race.
pub const MOST_MEMBERS: usize = 6;
/// Status of a member who races (member +0x10).
pub const RACING: i32 = 2;

/// Which side of a session this computer is (0x591358).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    /// No session.
    #[default]
    None,
    /// It has made the session.
    Host,
    /// It has joined one.
    Client,
}

/// A line of the table 0x8e1640, 0x30 bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// Name of the driver.
    pub name: String,
    /// Number of the member.
    pub id: i32,
    /// Always -1: only the message 12, which nothing sends, writes it.
    pub ranking: i32,
    /// 1 = first; -1 = not known.
    pub place: i32,
    /// Time of his race, s; 0 = still racing.
    pub time: f32,
}

/// What the rules want to be sent. `fr3-net` empties the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Type 3 to all: this computer pauses or goes on.
    Pause,
    /// Type 5 to all who race: the countdown starts.
    StartCountdown,
    /// Type 13 to the host: a lap of the own car is over.
    Lap(Lap),
    /// Type 14 to all: numbers, places and times of the table.
    Places,
    /// Type 15 to this member: he has finished.
    EndRace(i32),
}

/// Contents of message 13.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lap {
    /// Laps done before this one.
    pub lap: i32,
    /// Time of this lap, s.
    pub lap_time: f32,
    /// Time of the race, s.
    pub race_time: f32,
    /// It was the last one.
    pub finished: bool,
}

/// State block 0x8e1760 and the table of places. It outlives the race: a host in the lobby still sorts the times of those who drive on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkRace {
    /// +0x30.
    pub role: Role,
    /// Number of this computer's member.
    pub own: i32,
    /// Clock of the session (0x8d0c58), s.
    pub time: f32,
    /// Status of every member, the own one included. The caller keeps it up to date.
    pub status: Vec<i32>,
    /// +8: the member on place 1.
    pub winner: Option<i32>,
    /// +0x14: time that the race of the host still has, 0 before the first finish.
    pub time_left: f32,
    /// 0x8e1640.
    pub table: Vec<Place>,
    /// The pause menu of this computer is open, and the others know it. Not so when the window has lost the focus.
    pub paused: bool,
    /// To be sent.
    pub messages: Vec<Message>,
}

impl NetworkRace {
    /// 0x4f6f50, when a race is about to be loaded: the table with all members in the order of the list.
    pub fn new_table(&mut self, members: impl IntoIterator<Item = (i32, String)>) {
        self.table = members
            .into_iter()
            .map(|(id, name)| Place {
                name,
                id,
                ranking: -1,
                place: -1,
                time: 0.0,
            })
            .collect();
    }

    /// 0x4f6ea0 on the host: a member has finished a lap. Only the last one counts.
    pub fn lap_done(&mut self, member: i32, lap: &Lap) {
        if !lap.finished {
            return;
        }
        // 0x4f6ff0
        if let Some(p) = self.table.iter_mut().find(|p| p.id == member) {
            p.time = lap.race_time;
        }
        if self.time_left == 0.0 {
            self.time_left = TIME_LEFT;
        }
        sort(&mut self.table);
        for (p, place) in self.table.iter_mut().zip(1..) {
            p.place = place;
        }
        if let Some(first) = self.table.first() {
            self.winner = Some(first.id);
        }
        self.messages.push(Message::Places);
        if member != self.own {
            self.messages.push(Message::EndRace(member));
        }
    }

    /// 0x4f6d60 on a client: the places from the host. Without a table there are lines for all members then, but nobody's number in them.
    pub fn places(&mut self, places: impl ExactSizeIterator<Item = (i32, i32, f32)>) {
        if self.table.is_empty() {
            self.table = vec![Place::default(); places.len()];
        }
        for (id, place, time) in places {
            let Some(p) = self.table.iter_mut().find(|p| p.id == id) else {
                continue;
            };
            (p.place, p.time) = (place, time);
            if place == 1 {
                self.winner = Some(id);
            }
        }
    }

    /// Place of this computer's member, -1 = not known.
    pub fn own_place(&self) -> i32 {
        self.table.iter().find(|p| p.id == self.own).map_or(-1, |p| p.place)
    }

    /// 0x4f6c40: whether this computer has won, as soon as a winner is known.
    pub fn show_winner(&self, results: &mut Results) {
        if let Some(winner) = self.winner {
            results.won = (winner == self.own).into();
        }
    }

    /// 0x4f6f00, 0x4f6aa0: members who are racing.
    fn racing(&self) -> i32 {
        self.status.iter().filter(|s| **s == RACING).count() as i32
    }
}

/// 0x4f9900 with 0x4f70a0: by time, those without one at the end. Two without a time change places in every pass, so their order depends on the number of passes.
fn sort(table: &mut [Place]) {
    let before = |a: &Place, b: &Place| b.time == 0.0 || (a.time != 0.0 && a.time < b.time);
    for _ in 1..table.len() {
        let mut changed = false;
        for i in 1..table.len() {
            if before(&table[i], &table[i - 1]) {
                table.swap(i, i - 1);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

/// 0x4f6ea0 with 0x4f7030 while the race of the host is loaded: a member has finished a lap.
pub fn lap_done(w: &mut World, member: i32, lap: &Lap) {
    w.network.lap_done(member, lap);
    if lap.finished {
        w.network.show_winner(&mut w.flow.results);
    }
}

/// Makes a race that was just created a network race: who this computer is, whether cars touch each other, and the names of the drivers.
pub fn begin(w: &mut World, network: NetworkRace, collisions: bool) {
    for p in &network.table {
        if let Some(car) = multiplayer::car_of(w, p.id) {
            w.cars[car.i()].network_name.clone_from(&p.name);
        }
    }
    w.session.collisions = collisions;
    w.network = NetworkRace {
        winner: None,
        time_left: 0.0,
        paused: false,
        messages: Vec::new(),
        ..network
    };
}

/// The rules.
pub struct Network;

impl Mode for Network {
    /// 0x4f6900, after that of RACING.
    fn init(&self, w: &mut World) {
        Racing.init(w);
        w.session.network_members = w.flow.race.cars;
    }

    /// 0x4f6af0. Cars of other computers count no laps.
    fn lap(&self, w: &mut World, car: CarId) {
        let laps = w.flow.race.laps;
        let c = &mut w.cars[car.i()];
        if !matches!(c.control, control::PLAYER_ACTIVE | control::AI_ACTIVE) || c.finish != finish::RACING {
            return;
        }
        let lap = i32::from(c.lap) + 1;
        c.lap = lap as u8;
        c.last_lap = c.lap_time;
        modes::best_lap(w, car);
        let c = &mut w.cars[car.i()];
        let mut done = Lap {
            lap: lap - 2,
            lap_time: c.last_lap,
            race_time: c.race_time,
            finished: false,
        };
        let host = w.network.role == Role::Host;
        if lap > laps {
            c.finish = finish::FINISHED;
            done.finished = true;
            ai::hand_over(w, car);
            if host {
                modes::end(w);
            }
        }
        if host {
            lap_done(w, w.network.own, &done);
        } else {
            w.network.messages.push(Message::Lap(done));
        }
        w.cars[car.i()].lap_time = 0.0;
    }

    /// 0x4f6a00 of the host, 0x4f6aa0 of a client.
    fn tick(&self, w: &mut World) {
        let racing = w.network.racing();
        if w.network.role == Role::Host {
            let left = w.network.time_left;
            if left > 0.0 {
                let left = (r(left) - w.clock.tick_dt).s().max(0.0);
                w.network.time_left = left;
                if left == 0.0 {
                    modes::end(w);
                }
            }
            if racing == 0 {
                modes::end(w);
            }
        }
        w.session.network_members = racing;
    }

    /// 0x4f6c30.
    fn result(&self, w: &mut World) {
        modes::offer_records(w);
        w.network.show_winner(&mut w.flow.results);
    }
}
