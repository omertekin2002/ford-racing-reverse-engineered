//! Channels, emitters, listeners, distance, pan, Doppler, volume table (`audio-effects.md` 2): from what the game wants to
//! hear to the calls of the sound buffers.

use std::sync::Arc;
use std::sync::OnceLock;

use fr3_base::{Mat, Real, Vec3, r};

use super::device::{Command, Sample};

/// Lowest and highest frequency a buffer gets (0x8b1330): the device's limits 100 and 200000, times 1.2 and 0.95.
const FREQUENCIES: [i32; 2] = [120, 190_000];

/// Voices that sound at once (16 in the exe, 64 with the plugin).
const VOICES: usize = 64;

/// Length of the list of audible channels (0x8b1340).
const LIST: usize = 512;

/// Volume type of a channel: the column of VOLUMES.DAT that scales it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Kind {
    Crash = 1,
    Engine = 2,
    EngineSecondary = 3,
    Tyres = 4,
    Ambient = 5,
    AmbientAnimated = 6,
    Interface = 11,
}

/// State of a channel (+0x54).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Starts at the next pass that hears it.
    Queued = 0,
    /// Sounds.
    Playing = 1,
    /// Silent.
    Stopped = 2,
    /// Holds its place until [`Mixer::resume_all`].
    Paused = 3,
}

/// A sound source in space (0x472160).
#[derive(Clone, Debug)]
pub struct Emitter {
    /// World position.
    pub position: Vec3,
    /// m/s.
    pub velocity: Vec3,
    /// Full volume up to this distance.
    pub min: f32,
    /// Silent from this distance on.
    pub max: f32,
    /// Index of the listener; without one there is no distance, pan or Doppler.
    pub listener: Option<usize>,
    channels: Vec<ChannelId>,
}

/// A buffer with what the game wants of it (0x4731f0).
#[derive(Clone, Debug)]
pub struct Channel {
    emitter: EmitterId,
    kind: Kind,
    looped: bool,
    state: State,
    /// Its buffer may carry effects.
    effects: bool,
    sample_rate: u32,
    wanted_frequency: i32,
    wanted_volume: f32,
    frequency: i32,
    volume: f32,
    pan: f32,
    sent_frequency: i32,
    sent_volume: f32,
    sent_pan: f32,
    reverb: bool,
    /// Resumed after a pause and not started since: goes on where it was (the plugin's list 0x100a7710).
    resumed: bool,
    /// Counts the starts, to know which one has ended.
    start: u32,
}

/// Number of an [`Emitter`], in the order of creation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmitterId(u32);

/// Number of a [`Channel`], in the order of creation; also the number of its buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelId(u32);

/// Who hears: a camera with the velocity of its mounting (0x4e4ba0).
#[derive(Clone, Copy, Debug, Default)]
pub struct Ear {
    /// Axes and position of the camera.
    pub camera: Mat,
    /// Velocity of the mounting.
    pub velocity: Vec3,
    /// Bit 4 of +0x50, set by the plugin.
    pub reverb: bool,
}

/// All sounds of the game's side.
#[derive(Debug)]
pub struct Mixer {
    emitters: Vec<Emitter>,
    channels: Vec<Channel>,
    samples: Vec<Arc<Sample>>,
    /// The listeners.
    pub ears: [Ear; 2],
    /// Profile volume 4 (0x5906f4). 1 until the first profile is in use: 0x4a0e80 does nothing without one.
    pub master: f32,
    /// VOLUMES.DAT.
    pub balance: [[f32; 12]; 4],
    /// Its row in force (0x8f91c0).
    pub mode: usize,
    commands: Vec<Command>,
}

/// The table 0x8b1b40: 1/100 dB for a volume times 255, 10 dB for each halving.
pub fn level(volume: impl Into<Real>) -> i32 {
    static TABLE: OnceLock<[i32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        std::array::from_fn(|i| match i {
            0 => -10_000,
            // 0x4726c0
            _ => ((Real::int(255) / Real::int(i as i32)).ln() / Real::int(2).ln() * -1000.0)
                .clamp(Real::int(-10_000), Real::ZERO)
                .to_i32(),
        })
    });
    let at = (volume.into() * 255.0).to_i32();
    table[at.clamp(0, 255) as usize]
}

/// `SetPan` of a side -1..=1.
fn pan_level(pan: f32) -> i32 {
    if pan < 0.0 {
        level(Real::ONE + pan)
    } else {
        -level(Real::ONE - pan)
    }
}

/// Volume, pan and frequency at a listener (0x473f20). `None`: out of earshot; volume 0 with the old pan: not worth going on.
pub fn spatial(volume: f32, frequency: i32, e: &Emitter, ear: &Ear) -> (f32, Option<f32>, i32) {
    let away = e.position.minus(ear.camera.pos);
    let square = away.length_squared().s();
    if r(e.max) * e.max <= square {
        return (0.0, None, frequency);
    }
    let exact = r(square).sqrt();
    let distance = exact.s();
    let mut volume = volume;
    if exact > r(e.min) {
        let part = ((r(distance) - e.min) / (r(e.max) - e.min)).s();
        let left = Real::ONE - part;
        let factor = (left * left.s()).s().clamp(0.0, 1.0);
        volume = (r(volume) * factor).s();
    }
    if volume <= 0.0 {
        return (volume, None, frequency);
    }
    let pan = away.unit_len(distance).dot(ear.camera.right).s().clamp(-1.0, 1.0);
    let before = e
        .position
        .minus(e.velocity)
        .distance(ear.camera.pos.minus(ear.velocity));
    let shifted = (r(340.0) - (r(distance) - before)) * 0.002_941_176_5_f32 * Real::int(frequency);
    (
        volume,
        Some(pan),
        shifted.to_i32().max(FREQUENCIES[0]).min(FREQUENCIES[1]),
    )
}

/// 0x474140: sorts the keys from the largest to the smallest and takes the channels along.
fn sort(channels: &mut [ChannelId], keys: &mut [f32], mut low: i32, high: i32) {
    loop {
        let middle = keys[((low + high) / 2) as usize];
        let (mut i, mut j) = (low, high);
        while i <= j {
            while keys[i as usize] > middle && i < high {
                i += 1;
            }
            while middle > keys[j as usize] && j > low {
                j -= 1;
            }
            if i <= j {
                keys.swap(i as usize, j as usize);
                channels.swap(i as usize, j as usize);
                i += 1;
                j -= 1;
            }
        }
        if low < j {
            sort(channels, keys, low, j);
        }
        if i >= high {
            return;
        }
        low = i;
    }
}

impl Default for Mixer {
    fn default() -> Self {
        Self {
            emitters: Vec::new(),
            channels: Vec::new(),
            samples: Vec::new(),
            ears: [Ear::default(); 2],
            master: 1.0,
            balance: [[0.0; 12]; 4],
            mode: 3,
            commands: Vec::new(),
        }
    }
}

impl Mixer {
    /// Releases all sounds.
    pub fn clear(&mut self) {
        self.emitters.clear();
        self.channels.clear();
        self.samples.clear();
        self.commands.push(Command::Clear);
    }

    /// 0x472160.
    pub fn emitter(&mut self, listener: Option<usize>) -> EmitterId {
        self.emitters.push(Emitter {
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            min: 1.0,
            max: 50.0,
            listener,
            channels: Vec::new(),
        });
        EmitterId(self.emitters.len() as u32 - 1)
    }

    /// 0x4731f0: a stopped channel with volume 0 and without a frequency.
    pub fn channel(&mut self, emitter: EmitterId, sample: &Arc<Sample>, kind: Kind) -> ChannelId {
        let known = self
            .samples
            .iter()
            .position(|s| Arc::ptr_eq(s, sample))
            .unwrap_or_else(|| {
                self.commands
                    .push(Command::Sample(self.samples.len() as u32, sample.clone()));
                self.samples.push(sample.clone());
                self.samples.len() - 1
            });
        let id = ChannelId(self.channels.len() as u32);
        self.commands.push(Command::Buffer(id.0, known as u32));
        self.channels.push(Channel {
            emitter,
            kind,
            looped: false,
            state: State::Stopped,
            effects: sample.effects,
            sample_rate: sample.rate,
            wanted_frequency: 0,
            wanted_volume: 0.0,
            frequency: 0,
            volume: 0.0,
            pan: 0.0,
            sent_frequency: 0,
            sent_volume: 0.0,
            sent_pan: 0.0,
            reverb: false,
            resumed: false,
            start: 0,
        });
        self.emitters[emitter.0 as usize].channels.push(id);
        id
    }

    /// An emitter, to move it.
    pub fn emitter_mut(&mut self, id: EmitterId) -> &mut Emitter {
        &mut self.emitters[id.0 as usize]
    }

    /// Rate of a channel's sample (0x473610).
    pub fn sample_rate(&self, id: ChannelId) -> u32 {
        self.channels[id.0 as usize].sample_rate
    }

    /// The volume set last (0x473570), balance included.
    pub fn volume(&self, id: ChannelId) -> f32 {
        self.channels[id.0 as usize].wanted_volume
    }

    /// 0x473550.
    pub fn set_volume(&mut self, id: ChannelId, volume: f32) {
        self.channels[id.0 as usize].wanted_volume = volume;
    }

    /// 0x473580.
    pub fn set_frequency(&mut self, id: ChannelId, frequency: i32) {
        // compared without a sign
        let [low, high] = FREQUENCIES.map(|f| f as u32);
        self.channels[id.0 as usize].wanted_frequency = (frequency as u32).clamp(low, high) as i32;
    }

    /// 0x51d180: a volume with the balance of a channel's type.
    pub fn balanced(&self, id: ChannelId, volume: f32) -> f32 {
        (r(volume) * self.balance[self.mode][self.channels[id.0 as usize].kind as usize]).s()
    }

    /// 0x51d1b0: sets the volume of all channels of an emitter, with their balance.
    pub fn set_emitter_volume(&mut self, id: EmitterId, volume: f32) {
        for i in 0..self.emitters[id.0 as usize].channels.len() {
            let channel = self.emitters[id.0 as usize].channels[i];
            self.set_volume(channel, self.balanced(channel, volume));
        }
    }

    fn each(&mut self, id: EmitterId, mut f: impl FnMut(&mut Vec<Command>, u32, &mut Channel)) {
        for &c in self.emitters[id.0 as usize].channels.iter().rev() {
            f(&mut self.commands, c.0, &mut self.channels[c.0 as usize]);
        }
    }

    /// 0x472250: plays a one-shot from its beginning (`restart`, always so with the plugin), or lets a loop run.
    pub fn play(&mut self, id: EmitterId, looped: bool, restart: bool) {
        self.each(id, |commands, buffer, c| {
            c.looped = looped;
            if restart {
                commands.extend([Command::Stop(buffer), Command::Rewind(buffer)]);
            }
            c.state = State::Queued;
        });
    }

    /// 0x472300: only what sounds now stops; a queued sound stays queued.
    pub fn stop(&mut self, id: EmitterId) {
        self.each(id, |commands, buffer, c| c.stop(commands, buffer));
    }

    /// 0x472280.
    pub fn resume(&mut self, id: EmitterId) {
        self.each(id, |_, _, c| c.resume());
    }

    /// 0x4722c0.
    pub fn pause_all(&mut self) {
        for &id in self.emitters.iter().rev().flat_map(|e| e.channels.iter().rev()) {
            let c = &mut self.channels[id.0 as usize];
            if c.state != State::Stopped {
                self.commands.push(Command::Stop(id.0));
                c.state = State::Paused;
            }
        }
    }

    /// 0x4722e0.
    pub fn resume_all(&mut self) {
        self.channels.iter_mut().for_each(Channel::resume);
    }

    /// 0x472a90, once per pass of the main loop. `ended` are the one-shots the device has finished.
    pub fn update(&mut self, ended: &[(u32, u32)]) {
        for &(buffer, start) in ended {
            if let Some(c) = self.channels.get_mut(buffer as usize)
                && c.start == start
                && c.state == State::Playing
                && !c.looped
            {
                c.state = State::Stopped;
            }
        }
        let mut list = Vec::with_capacity(LIST);
        let mut keys = Vec::with_capacity(LIST);
        // the original's lists have the newest first
        for e in self.emitters.iter().rev() {
            for &id in e.channels.iter().rev() {
                let c = &mut self.channels[id.0 as usize];
                if matches!(c.state, State::Stopped | State::Paused) {
                    continue;
                }
                c.volume = (r(self.master) * c.wanted_volume).s();
                (c.frequency, c.pan) = (c.wanted_frequency, 0.0);
                if let Some(listener) = e.listener {
                    let (volume, pan, frequency) = match c.volume {
                        v if v <= 0.0 => (v, None, c.frequency),
                        v => spatial(v, c.frequency, e, &self.ears[listener]),
                    };
                    (c.volume, c.frequency, c.pan) = (volume, frequency, pan.unwrap_or(c.pan));
                }
                let key = (r(c.volume) + c.volume).s();
                if c.volume > 0.0 && list.len() < LIST && key != 0.0 {
                    list.push(id);
                    keys.push(key);
                } else {
                    c.stop(&mut self.commands, id.0);
                    if c.looped {
                        c.state = State::Queued;
                    }
                }
            }
        }
        if list.len() > 1 {
            let last = list.len() as i32 - 1;
            sort(&mut list, &mut keys, 0, last);
        }
        for (rank, &id) in list.iter().enumerate().rev() {
            let c = &mut self.channels[id.0 as usize];
            let ear = self.emitters[c.emitter.0 as usize].listener.map(|l| &self.ears[l]);
            if rank < VOICES {
                c.send(&mut self.commands, id.0, ear.map(|e| e.reverb));
            } else if c.state == State::Playing {
                c.stop(&mut self.commands, id.0);
                c.state = State::Queued;
            }
        }
    }

    /// The calls to the buffers since the last time.
    pub fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.commands)
    }

    /// The emitter of each channel, in the order of [`Mixer::states`], for tests.
    pub fn sources(&self) -> impl Iterator<Item = &Emitter> + '_ {
        self.emitters
            .iter()
            .flat_map(|e| std::iter::repeat_n(e, e.channels.len()))
    }

    /// Buffer, state, wanted volume and wanted frequency of each channel, for tests: the original's lists from their end, that is by
    /// the age of the emitter and then of the channel.
    pub fn states(&self) -> impl Iterator<Item = (u32, State, f32, i32)> + '_ {
        self.emitters.iter().flat_map(|e| &e.channels).map(|&id| {
            let c = &self.channels[id.0 as usize];
            (id.0, c.state, c.wanted_volume, c.wanted_frequency)
        })
    }
}

impl Channel {
    /// 0x4733d0.
    fn stop(&mut self, commands: &mut Vec<Command>, buffer: u32) {
        if self.state == State::Playing {
            commands.extend([Command::Stop(buffer), Command::Rewind(buffer)]);
            self.state = State::Stopped;
        }
    }

    /// 0x473340 with the plugin's note that it is not to be rewound.
    fn resume(&mut self) {
        if self.state == State::Paused {
            self.resumed = true;
            self.state = State::Queued;
        }
    }

    /// The second half of 0x472a90 for one voice.
    fn send(&mut self, commands: &mut Vec<Command>, buffer: u32, reverb: Option<bool>) {
        if self.volume != self.sent_volume {
            self.sent_volume = self.volume;
            commands.push(Command::Volume(buffer, level(self.volume)));
        }
        if self.frequency != self.sent_frequency {
            self.sent_frequency = self.frequency;
            commands.push(Command::Frequency(buffer, self.frequency as u32));
        }
        if self.pan != self.sent_pan {
            self.sent_pan = self.pan;
            commands.push(Command::Pan(buffer, pan_level(self.pan)));
        }
        if let Some(reverb) = reverb
            && reverb != self.reverb
        {
            self.reverb = reverb;
            if self.effects {
                commands.push(Command::Reverb(buffer, reverb));
            }
        }
        if self.state == State::Queued {
            self.state = State::Playing;
            self.start = self.start.wrapping_add(1);
            let rewind = !std::mem::take(&mut self.resumed);
            commands.push(Command::Play {
                buffer,
                looped: self.looped,
                rewind,
                start: self.start,
            });
        }
    }
}
