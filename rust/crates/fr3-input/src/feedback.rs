//! Vibration effects (`vibrate.c`) and the force that a device gets (`input-controls.md` 6, 7).

use fr3_api::input::Rumble;
use fr3_base::{Real, r};
use fr3_formats::data::vibration::Vibration;

/// Number of effects that can run at once, of both players together.
const RECORDS: usize = 10;
/// `[0x54ea7c]`: device units of the full force.
const FULL_FORCE: f32 = 10000.0;
/// The force of a steering wheel is given out this often, ms.
const WHEEL_PERIOD: u32 = 100;

/// A running effect, 0x20 bytes.
#[derive(Clone, Copy, Debug)]
struct Record {
    looped: bool,
    player: usize,
    remaining: f32,
    length: f32,
    scale: f32,
    effect: usize,
}

/// The player of effects.
#[derive(Clone, Debug, Default)]
pub(crate) struct Effects {
    table: Vec<Vibration>,
    /// Newest first (0x8d96f4).
    running: Vec<Record>,
    /// How often an effect runs for a player (effect + 0x48). Counted before a record is looked for: an effect that found none cannot be
    /// started any more.
    count: Vec<[u32; 2]>,
    /// Strength of this pass (0x8d8c68).
    pub strength: [f32; 2],
    /// Strength that the device was given last (0x8d8c58).
    sent: [f32; 2],
}

impl Effects {
    pub fn new(table: Vec<Vibration>) -> Self {
        Self {
            count: vec![[0; 2]; table.len()],
            table,
            ..Self::default()
        }
    }

    /// 0x497a50, at the end of a race.
    pub fn reset(&mut self) {
        *self = Self::new(std::mem::take(&mut self.table));
    }

    pub fn event(&mut self, event: &Rumble) {
        match *event {
            Rumble::Start { player, id, looped } => {
                self.start(player.into(), id.into(), looped);
            }
            Rumble::Stop { player, id } => {
                if let Some(i) = self.find(player, id) {
                    self.remove(i);
                }
            }
            Rumble::Scale { player, id, scale } => {
                if let Some(i) = self.find(player, id) {
                    self.running[i].scale = scale;
                }
            }
        }
    }

    fn find(&self, player: u8, id: u8) -> Option<usize> {
        self.running
            .iter()
            .position(|x| x.looped && x.player == usize::from(player) && x.effect == usize::from(id))
    }

    /// 0x497db0 after its tests of the settings, which the simulation makes. False when the effect runs already or no record is free.
    pub fn start(&mut self, player: usize, effect: usize, looped: bool) -> bool {
        let Some(count) = self.count.get_mut(effect).and_then(|c| c.get_mut(player)) else {
            return false;
        };
        if *count >= 1 {
            return false;
        }
        *count += 1;
        if self.running.len() == RECORDS {
            return false;
        }
        let length = self.table[effect].length;
        self.running.insert(
            0,
            Record {
                looped,
                player,
                remaining: length,
                length,
                scale: 1.0,
                effect,
            },
        );
        true
    }

    fn remove(&mut self, i: usize) {
        let x = self.running.remove(i);
        self.count[x.effect][x.player] -= 1;
    }

    /// 0x497ed0: the strongest step that runs wins, compared before it is scaled. Then the clocks go on.
    pub fn step(&mut self, dt: f32) {
        self.strength = [0.0; 2];
        let mut i = 0;
        while i < self.running.len() {
            let x = &mut self.running[i];
            let time = r(x.length) - x.remaining;
            let out = &mut self.strength[x.player];
            for step in &self.table[x.effect].steps {
                let end = r(step.start) + step.duration;
                if time >= r(step.start) && end > r(time.s()) && step.strength > *out {
                    *out = (r(step.strength) * x.scale).s();
                }
            }
            x.remaining = (r(x.remaining) - dt).s();
            if x.remaining > 0.0 {
                i += 1;
            } else if x.looped {
                x.remaining = x.length;
                i += 1;
            } else {
                self.remove(i);
            }
        }
    }

    /// The strength if the device has to get it: only a change is sent.
    pub fn change(&mut self, player: usize) -> Option<f32> {
        let now = self.strength[player];
        (now != self.sent[player]).then(|| {
            self.sent[player] = now;
            now
        })
    }
}

/// The motor of a device.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Motor {
    /// The game drives the device (+0x350).
    pub on: bool,
    /// Constant force in device units, 10000 = full. More than that is possible.
    pub magnitude: i32,
    /// Level of both motors of an XInput pad.
    pub level: u16,
}

impl Motor {
    /// 0x4792e0: a constant force without end. `works`: the device has force feedback.
    pub fn force(&mut self, works: bool, strength: f32) {
        if !self.on || !works {
            return;
        }
        self.magnitude = (r(strength) * FULL_FORCE).to_i32();
        self.level = motor_level(self.magnitude);
    }

    /// 0x4791e0.
    pub fn switch(&mut self, works: bool, on: bool) {
        if self.on != on {
            self.force(works, 0.0);
            self.on = on;
        }
    }
}

/// P:8e00 and P:8b00: a force of either direction moves both motors of the pad. Single precision, rounded to nearest.
fn motor_level(magnitude: i32) -> u16 {
    let strength = (magnitude.unsigned_abs() as f32 / 10000.0).min(1.0);
    (strength * 65535.0) as u16
}

/// Mean of the steering wheel's force (0x479210).
#[derive(Clone, Debug, Default)]
pub(crate) struct WheelForce {
    sum: [f32; 2],
    last: [u32; 2],
    /// Shared by both players, as the original has it (0x59078c).
    count: u32,
}

impl WheelForce {
    /// Adds the force of a model step; every 100 ms the mean goes to the device, the other way round.
    pub fn add(&mut self, player: usize, force: f32, now: u32) -> Option<f32> {
        self.count += 1;
        self.sum[player] = (r(self.sum[player]) + force).s();
        if now.wrapping_sub(self.last[player]) < WHEEL_PERIOD {
            return None;
        }
        self.last[player] = now;
        let mean = (-r(self.sum[player]) / Real::new(self.count.into())).s();
        self.sum[player] = 0.0;
        self.count = 0;
        Some(mean)
    }
}
