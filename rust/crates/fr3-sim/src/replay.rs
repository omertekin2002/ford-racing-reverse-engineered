//! Recording and playing of races (`race-flow.md` 9), and the quantised controls that both use. Owner: sim-core.
//!
//! A recording holds the row of the frame table of every tick and the buttons and pedals of every human car in every tick. The original keeps it in
//! the object behind [0x595260], whose request and mode are [`crate::world::Clock::replay_request`] and `replay_mode`.

use crate::session;
use crate::tick::rate_index;
use crate::world::car::control;
use crate::world::{CarId, Clock, World};
use fr3_base::mem::Loader;
use fr3_base::{Real, r};

/// Values of [`Clock::replay_mode`].
pub mod mode {
    /// Neither.
    pub const IDLE: i32 = 1;
    /// The race is recorded.
    pub const RECORDING: i32 = 2;
    /// The race is played from the recording.
    pub const PLAYING: i32 = 3;
}

/// Values of [`Clock::replay_request`].
pub mod request {
    /// An ordinary race.
    pub const NONE: i32 = 0;
    /// Watch the replay.
    pub const WATCH: i32 = 1;
    /// The replay is over.
    pub const WATCHED: i32 = 2;
}

/// Bytes of a recording. What does not fit is lost.
const CAPACITY: usize = 0x2_0000;
/// Bits of the input word in the order in which they are written.
const BUTTONS: [u32; 11] = [
    0x020, 0x040, 0x080, 0x100, 0x200, 0x002, 0x004, 0x008, 0x010, 0x400, 0x800,
];
/// The two input records are served again after this time, s: in effect in every tick.
const PERIOD: f32 = 0.000_100_01;

/// The input record of a car (0xb8 bytes at +0x10 of the object).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputRecord {
    /// The input word that pedals and gearbox read ([`crate::world::model::input`]): the car model's, or that of the recording. +0x00.
    pub input: u32,
    /// +0x04.
    pub timer: f32,
    /// Buttons as last recorded. +0x84 ...
    pub buttons: u32,
    /// Steering, throttle and brake as last recorded. +0xb0 ...
    pub analog: [u8; 3],
    /// Controller type of the player when the recording started. +0xb4.
    pub controller: i32,
}

/// The bits of a race. The first bit is the highest of the first byte.
#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    /// The bits.
    pub data: Vec<u8>,
    /// Number of entries: changes of the row, of the buttons and of the pedals. Counts down while playing.
    pub entries: i32,
    /// Row of the last tick recorded or played.
    row: i16,
    /// Input records by car.
    pub inputs: [InputRecord; 6],
    /// Byte being written or read.
    at: usize,
    /// Bits of it that are left.
    left: u32,
    /// The rest of the byte being read.
    buffer: u8,
    /// All bytes are used.
    full: bool,
}

impl Default for Recording {
    fn default() -> Self {
        Self {
            data: Vec::new(),
            entries: 0,
            row: -999,
            inputs: [InputRecord {
                input: 1,
                ..InputRecord::default()
            }; 6],
            at: 0,
            left: 8,
            buffer: 0,
            full: false,
        }
    }
}

impl Recording {
    /// The input records of an image; the bits are not read. Older images do not hold them.
    pub(crate) fn load(m: &Loader) -> Self {
        let mut out = Self::default();
        for (i, record) in out.inputs.iter_mut().enumerate() {
            let at = |offset: u32| m.ptr(m.ptr(0x59_5260)? + 0xb8 * i as u32 + offset);
            record.input = at(0x10).unwrap_or(1);
            record.controller = at(0xc4).unwrap_or_default() as i32;
        }
        out
    }

    /// 0x524150: before a race the last row and the input records of the two players are forgotten; the bits stay.
    pub fn new_race(&mut self) {
        self.row = -999;
        for record in &mut self.inputs[..2] {
            *record = InputRecord {
                input: 1,
                controller: record.controller,
                ..InputRecord::default()
            };
        }
    }

    /// 0x4f7d00: back to the first bit.
    fn rewind(&mut self) {
        self.at = 0;
        self.left = 8;
        self.full = false;
        self.buffer = self.data.first().copied().unwrap_or_default();
    }

    /// Goes to the next byte when the present one is used up. False at the end.
    fn step(&mut self) -> bool {
        if self.full {
            return false;
        }
        if self.left == 0 {
            self.at += 1;
            self.left = 8;
            if self.at >= CAPACITY {
                self.full = true;
                return false;
            }
            self.buffer = self.data.get(self.at).copied().unwrap_or_default();
        }
        self.left -= 1;
        true
    }

    /// 0x4f7b30: the lowest `n` bits of a value, lowest first.
    fn write(&mut self, value: u32, n: u32) {
        for i in 0..n {
            if !self.step() {
                return;
            }
            if self.data.len() <= self.at {
                self.data.resize(self.at + 1, 0);
            }
            let byte = &mut self.data[self.at];
            *byte = *byte << 1 | (value >> i & 1) as u8;
        }
    }

    /// 0x4f7c50: `n` bits, or `None` when nothing was left before. A value that is cut off by the end is 0.
    fn read(&mut self, n: u32) -> Option<u32> {
        if self.full {
            return None;
        }
        let mut value = 0;
        for i in 0..n {
            if !self.step() {
                return Some(0);
            }
            value |= u32::from(self.buffer >> 7) << i;
            self.buffer <<= 1;
        }
        Some(value)
    }

    /// A single bit; an exhausted recording gives 0.
    fn bit(&mut self) -> bool {
        self.read(1).unwrap_or(0) != 0
    }

    /// 0x524f20: the row of the tick, if it changed.
    fn write_row(&mut self, row: i32) {
        if i32::from(self.row) == row {
            return self.write(0, 1);
        }
        self.write(1, 1);
        self.write(row as u32, 6);
        self.row = row as i16;
        self.entries += 1;
    }

    /// 0x525460: the row of the next tick; `None` at the end. 0 marks the end too.
    fn read_row(&mut self) -> Option<i32> {
        if self.entries <= 0 {
            return None;
        }
        let changed = self.read(1);
        if changed.is_some_and(|c| c != 0) {
            self.row = self.read(6)? as i16;
            self.entries -= 1;
            if self.entries <= 0 {
                return None;
            }
        }
        changed.map(|_| self.row.into())
    }

    /// 0x5246b0: buttons and pedals of a car, if they changed.
    fn write_inputs(&mut self, car: usize, analog: [u8; 3]) {
        let buttons = self.inputs[car].input & BUTTONS.iter().sum::<u32>();
        if buttons == self.inputs[car].buttons {
            self.write(0, 1);
        } else {
            self.write(1, 1);
            for b in BUTTONS {
                self.write(u32::from(buttons & b != 0), 1);
            }
            self.inputs[car].buttons = buttons;
            self.entries += 1;
        }
        if analog == self.inputs[car].analog {
            return self.write(0, 1);
        }
        self.write(1, 1);
        for (i, value) in analog.into_iter().enumerate() {
            if value == self.inputs[car].analog[i] {
                self.write(0, 1);
            } else {
                self.write(1, 1);
                self.write(value.into(), 8);
                self.inputs[car].analog[i] = value;
            }
        }
        self.entries += 1;
    }

    /// 0x524f90: buttons into the input record and changed pedals into `analog`.
    fn read_inputs(&mut self, car: usize, analog: &mut [u8; 3]) {
        if self.entries <= 0 {
            return;
        }
        if self.bit() {
            for b in BUTTONS {
                if self.bit() {
                    self.inputs[car].input |= b;
                } else {
                    self.inputs[car].input &= !b;
                }
            }
            self.entries -= 1;
        }
        if self.bit() {
            for value in analog {
                if self.bit() {
                    *value = self.read(8).unwrap_or(0) as u8;
                }
            }
            self.entries -= 1;
        }
    }
}

impl Clock {
    /// Tick and substep of a row of the frame table.
    fn use_row(&mut self, rows: &[crate::world::FrameRate], row: i32) {
        self.rate_index = row;
        let row = &rows[row as usize];
        self.set_tick(row.tick_dt);
        self.set_substep(row.substep);
    }
}

/// Length of the tick that comes next, when it is given this row. In a race that draws in its passes (0x49a6b3) the picture comes behind [`select_rate`], so in a
/// replay it has the time of the recorded row already.
pub fn coming_tick(w: &World, row: i32) -> f32 {
    if w.clock.replay_mode != mode::PLAYING {
        return w.frame_rates[row as usize].tick_dt;
    }
    let mut next = w.clone();
    next.clock.rate_index = row;
    select_rate(&mut next);
    next.clock.tick_dt
}

/// 0x4f92a0: sets tick and substep length from the frame table; writes the row when recording, reads it when
/// playing.
pub fn select_rate(w: &mut World) {
    match w.clock.replay_mode {
        mode::RECORDING => w.recording.write_row(w.clock.rate_index),
        mode::PLAYING if w.clock.replay_request != request::WATCHED => match play_row(w) {
            // a row that the table does not have: the race of the replay has got out of step with its recording
            Some(row) if row != 0 && (row as usize) < w.frame_rates.len() => {
                w.clock.rate_index = row;
                w.clock.replay_rate_index = row;
            }
            _ => {
                w.clock.rate_index = 0;
                w.clock.replay_request = request::WATCHED;
                session::request_end(w);
            }
        },
        _ => {}
    }
    let row = &w.frame_rates[w.clock.rate_index as usize];
    let (tick, substep, scale) = (row.tick_dt, row.substep, w.clock.time_scale);
    if scale < 1.0 {
        w.clock.set_tick((r(tick) * scale).s());
        w.clock.set_substep((r(substep) * scale).s());
    } else {
        w.clock.set_tick(tick);
        w.clock.set_substep(substep);
    }
}

fn play_row(w: &mut World) -> Option<i32> {
    let row = w.recording.read_row();
    if row.is_none() && w.recording.entries <= 0 {
        end_playing(w);
    }
    row
}

/// 0x524340: starts to record; called when the countdown starts.
pub fn start_recording(w: &mut World) {
    let rec = &mut w.recording;
    rec.entries = 0;
    rec.data.clear();
    rec.rewind();
    rec.row = -1;
    w.clock.replay_mode = mode::RECORDING;
    w.clock.replay_request = request::NONE;
    for (player, car) in w
        .session
        .players
        .iter()
        .enumerate()
        .take(w.flow.race.humans.max(0) as usize)
    {
        if let Some(car) = car {
            rec.inputs[car.i()].controller = w.settings[player].controller;
        }
    }
    let row = rate_index(w, w.clock.tick_dt, w.clock.refresh_rate) as i32;
    w.recording.write_row(row);
    w.clock.use_row(&w.frame_rates, row);
}

/// 0x5245a0: starts to play the recording.
pub fn start_playing(w: &mut World) {
    w.clock.replay_mode = mode::PLAYING;
    w.clock.replay_request = request::WATCH;
    w.recording.rewind();
    let row = play_row(w)
        .filter(|&row| (row as usize) < w.frame_rates.len())
        .unwrap_or(0);
    w.clock.use_row(&w.frame_rates, row);
}

/// 0x524450: ends the recording with the row 0.
pub fn stop_recording(w: &mut World) {
    if w.clock.replay_mode != mode::RECORDING {
        return;
    }
    w.clock.replay_request = request::NONE;
    w.recording.write_row(0);
    w.clock.replay_mode = mode::IDLE;
    for record in &mut w.recording.inputs[..2] {
        record.input = 1;
    }
}

/// 0x524630: the replay has been watched, or there was none.
pub fn end_playing(w: &mut World) {
    if w.clock.replay_mode == mode::PLAYING {
        w.clock.replay_request = request::WATCHED;
        w.clock.replay_mode = mode::IDLE;
    } else {
        w.clock.replay_request = request::NONE;
    }
}

fn is_ai(w: &World, car: CarId) -> bool {
    matches!(w.cars[car.i()].control, control::AI_ACTIVE | control::AI_INACTIVE)
}

/// True when the record of a car is due, and starts its next period.
fn due(record: &mut InputRecord) -> bool {
    let due = record.timer <= 0.0;
    if due {
        record.timer = PERIOD;
    }
    due
}

/// 0x5143b0, before the pedals: the input word of the car model goes to the input record, or that of the recording, whose pedals go to the model.
pub fn read_controls(w: &mut World, car: CarId) {
    let i = car.i();
    if due(&mut w.recording.inputs[i]) {
        if w.clock.replay_mode == mode::PLAYING && !is_ai(w, car) {
            let m = &mut w.models[i];
            let mut analog = [m.quantised_steer as u8, m.quantised_throttle, m.quantised_brake];
            w.recording.read_inputs(i, &mut analog);
            [m.quantised_throttle, m.quantised_brake] = [analog[1], analog[2]];
            m.quantised_steer = analog[0] as i8;
            [m.ai_throttle, m.ai_brake] = pedals(m);
        } else {
            w.recording.inputs[i].input = w.models[i].input;
        }
    }
    let record = &mut w.recording.inputs[i];
    record.timer = (r(record.timer) - r(w.clock.substep) * w.clock.time_scale).s();
}

/// 0x514260, after the pedals: throttle, brake and steering of a human car are rounded to 8 bits and recorded.
pub fn controls(w: &mut World, car: CarId) {
    let i = car.i();
    if due(&mut w.recording.inputs[i]) && w.clock.replay_mode != mode::PLAYING && !is_ai(w, car) {
        let m = &mut w.models[i];
        quantise(m);
        let analog = [m.quantised_steer as u8, m.quantised_throttle, m.quantised_brake];
        if w.clock.replay_mode == mode::RECORDING {
            w.recording.write_inputs(i, analog);
        }
        let m = &mut w.models[i];
        [m.throttle, m.brake] = pedals(m);
    }
    let record = &mut w.recording.inputs[i];
    record.timer = (r(record.timer) - w.clock.substep).s();
}

/// Throttle, brake and steering rounded to 8 bits.
pub fn quantise(m: &mut crate::world::Model) {
    m.quantised_throttle = (r((r(m.throttle) * 255.0).s()) + 0.5f32).to_i32() as u8;
    m.quantised_brake = (r((r(m.brake) * 255.0).s()) + 0.5f32).to_i32() as u8;
    let sign = if 0.0 > m.steer { -1.0 } else { 1.0f32 };
    m.quantised_steer = (r(sign) * 0.5f32 + (r(m.steer) * 127.0).s()).to_i32() as i8;
}

/// 0x514480: throttle and brake of the quantised values; the steering goes to the model at once.
pub fn pedals(m: &mut crate::world::Model) -> [f32; 2] {
    m.steer = (Real::int(m.quantised_steer.into()) / 127.0f32).s();
    [m.quantised_throttle, m.quantised_brake].map(|q| (Real::int(q.into()) * 0.003_921_569f32).s())
}
