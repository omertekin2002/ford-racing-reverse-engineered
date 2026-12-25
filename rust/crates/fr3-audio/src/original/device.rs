//! The sound buffers of the original in software: what DirectSound does on Windows with the calls of [`super::mixer`].
//!
//! A buffer plays one sample at any rate, louder or softer on either side, with or without reverb. The game's side sends
//! [`Command`]s and gets back which one-shots have ended, so the device can run on another thread or in the browser's audio worklet
//! ([`super::remote`]).
//!
//! The arithmetic is that of the software mixer in Windows' dsound.dll (Vista and later; `audio-effects.md` 2.5): third-order
//! interpolation between four frames, levels in steps of 0.1 dB, 4 ms from an old level to a new one, reverb before the rate conversion.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::reverb::Reverb;
use super::stream::{self, Order, Stream};

/// A sound of 16 bits, one or two channels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Frames per second.
    pub rate: u32,
    /// 1 or 2.
    pub channels: u8,
    /// Its buffers may have reverb. Mono only.
    pub effects: bool,
    /// Interleaved.
    pub pcm: Vec<i16>,
}

impl Sample {
    /// Number of frames.
    pub fn frames(&self) -> usize {
        self.pcm.len() / usize::from(self.channels)
    }
}

/// A call to a buffer. Buffers are numbered by the caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Makes a sample known under a number.
    Sample(u32, Arc<Sample>),
    /// Makes a buffer (first number) that plays a sample (second number).
    Buffer(u32, u32),
    /// Forgets all buffers and samples; the streams play on.
    Clear,
    /// Plays a buffer.
    Play {
        /// The buffer.
        buffer: u32,
        /// For ever.
        looped: bool,
        /// From the first frame, unless it plays already.
        rewind: bool,
        /// Comes back in [`Device::take_ended`].
        start: u32,
    },
    /// Stops a buffer where it is.
    Stop(u32),
    /// Puts a buffer to its first frame.
    Rewind(u32),
    /// Level in 1/100 dB, 0 or less.
    Volume(u32, i32),
    /// Above 0 the left side is lower by so many 1/100 dB, below 0 the right side.
    Pan(u32, i32),
    /// Frames of the sample per second.
    Frequency(u32, u32),
    /// Reverb on or off.
    Reverb(u32, bool),
    /// To one of the [`stream::COUNT`] streams, which are always there.
    Stream(u32, Order),
}

/// Below this rate a sound that starts plays at its own rate (PitchFloor of the plugin).
const PITCH_FLOOR: u32 = 1000;

/// Factor of a level in 1/100 dB (`DBToAmpFactor`, a table of 65535ths in steps of 0.1 dB).
pub fn amplitude(level: i32) -> f32 {
    if level >= 0 {
        return 1.0;
    }
    let tenths = ((level + 5) / 10).clamp(-964, -1);
    ((65536.0 * 10f64.powf(f64::from(tenths) / 200.0)).floor() / 65535.0) as f32
}

/// A loudness that moves to a new value within 4 ms.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Gain {
    now: [f32; 2],
    step: [f32; 2],
    left: u32,
    goal: [f32; 2],
}

impl Gain {
    pub(super) fn set(&mut self, goal: [f32; 2], frames: u32) {
        if goal != self.goal {
            self.goal = goal;
            self.left = frames.max(1);
            self.step = std::array::from_fn(|i| (goal[i] - self.now[i]) / self.left as f32);
        }
    }

    pub(super) fn jump(&mut self, goal: [f32; 2]) {
        *self = Self {
            now: goal,
            goal,
            ..Self::default()
        };
    }

    pub(super) fn next(&mut self) -> [f32; 2] {
        let now = self.now;
        if self.left > 0 {
            self.left -= 1;
            self.now = if self.left == 0 {
                self.goal
            } else {
                [now[0] + self.step[0], now[1] + self.step[1]]
            };
        }
        now
    }
}

/// `SRCFromInt16MonoSse2` (0x32a50): third-order interpolation at `t` between the middle two of four values.
pub(super) fn interpolate(x: [f32; 4], t: f32) -> f32 {
    const SIXTH: f32 = 1.0 / 6.0;
    const THIRD: f32 = 1.0 / 3.0;
    let [a, b, c, d] = x;
    let c1 = c - THIRD * a - 0.5 * b - SIXTH * d;
    let c2 = 0.5 * (a + c) - b;
    let c3 = SIXTH * (d - a) + 0.5 * (b - c);
    ((c3 * t + c2) * t + c1) * t + b
}

#[derive(Clone, Debug)]
struct Buffer {
    sample: Arc<Sample>,
    playing: bool,
    looped: bool,
    start: u32,
    /// Frame that is read next.
    position: usize,
    /// The last four frames read, by channel. Never cleared: `CAudioSRC::Reset` (0x2e5c0) does nothing.
    window: [[f32; 4]; 2],
    /// A frame has been read.
    fed: bool,
    /// Place between the middle two of them.
    phase: f64,
    frequency: u32,
    volume: i32,
    pan: i32,
    gain: Gain,
    heard: bool,
    reverb: Option<Box<Reverb>>,
}

impl Buffer {
    fn new(sample: Arc<Sample>) -> Self {
        Self {
            frequency: sample.rate,
            sample,
            playing: false,
            looped: false,
            start: 0,
            position: 0,
            window: [[0.0; 4]; 2],
            fed: false,
            phase: 0.0,
            volume: 0,
            pan: 0,
            gain: Gain::default(),
            heard: false,
            reverb: None,
        }
    }

    /// Factors of the two sides (`FillDsVolumePan`).
    fn sides(&self) -> [f32; 2] {
        [
            amplitude(self.volume - self.pan.max(0)),
            amplitude(self.volume + self.pan.min(0)),
        ]
    }

    /// `StartFxProcessing`: the effect begins empty, 32 frames before the first one that is heard.
    fn prepare_reverb(&mut self) {
        let Some(reverb) = &mut self.reverb else { return };
        reverb.clear();
        let frames = self.sample.frames();
        for i in 0..32 {
            reverb.process(self.sample.pcm[(self.position + frames - 32 + i) % frames]);
        }
    }

    fn play(&mut self, looped: bool, rewind: bool, start: u32) {
        if !self.playing {
            if rewind {
                self.position = 0;
            }
            self.prepare_reverb();
            // the converter keeps its last frames and its phase over a stop, also when the sound starts again from its
            // beginning; before the very first frame it has silence
            if !self.fed {
                self.feed();
            }
        }
        if self.frequency < PITCH_FLOOR {
            self.frequency = self.sample.rate;
        }
        (self.playing, self.looped, self.start) = (self.sample.frames() > 0, looped, start);
    }

    /// Reads the next frame into the window. After the last frame of a one-shot comes silence.
    fn feed(&mut self) {
        self.fed = true;
        let frames = self.sample.frames();
        if self.looped && self.position >= frames {
            self.position = 0;
        }
        let channels = usize::from(self.sample.channels);
        for channel in 0..channels {
            let mut value = 0;
            if self.position < frames {
                value = self.sample.pcm[self.position * channels + channel];
                if let Some(reverb) = &mut self.reverb {
                    value = reverb.process(value);
                }
            }
            let window = &mut self.window[channel];
            window.rotate_left(1);
            window[3] = f32::from(value) * (1.0 / 32768.0);
        }
        self.position += 1;
    }

    /// Adds the sound to `out` (stereo). False when a one-shot has ended.
    fn mix(&mut self, out: &mut [[f32; 2]], rate: u32) -> bool {
        let sides = self.sides();
        if self.heard {
            self.gain.set(sides, rate * 4 / 1000);
        } else {
            self.gain.jump(sides);
            self.heard = true;
        }
        let ratio = rate as f32 / self.frequency as f32;
        let step = 1.0 / ratio;
        let (whole, part) = (step as usize, f64::from(step.fract()));
        for frame in out {
            let phase = self.phase as f32;
            let left = interpolate(self.window[0], phase);
            let right = if self.sample.channels == 2 {
                interpolate(self.window[1], phase)
            } else {
                left
            };
            let gain = self.gain.next();
            frame[0] += left * gain[0];
            frame[1] += right * gain[1];
            (0..whole).for_each(|_| self.feed());
            self.phase += part;
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.feed();
            }
            if !self.looped && self.position >= self.sample.frames() + 3 {
                return false;
            }
        }
        true
    }
}

/// All buffers and their sum.
#[derive(Debug)]
pub struct Device {
    rate: u32,
    samples: HashMap<u32, Arc<Sample>>,
    buffers: Vec<Option<Buffer>>,
    streams: [Stream; stream::COUNT],
    /// Pieces of streams that are over, kept so that [`Device::render`] frees no memory.
    spent: Vec<(u32, Arc<Vec<i16>>)>,
    ended: Vec<(u32, u32)>,
    mix: Vec<[f32; 2]>,
}

/// A device that the game and the audio thread share.
pub type SharedDevice = Arc<Mutex<Device>>;

/// Frames that are mixed at once.
const BLOCK: usize = 512;

impl Device {
    /// A silent device with `rate` frames per second.
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            samples: HashMap::new(),
            buffers: Vec::new(),
            streams: Default::default(),
            spent: Vec::with_capacity(256),
            ended: Vec::with_capacity(256),
            mix: vec![[0.0; 2]; BLOCK],
        }
    }

    /// Frames per second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Carries out a call. Calls to a buffer that does not exist do nothing.
    pub fn run(&mut self, command: Command) {
        self.spent.clear();
        match command {
            Command::Sample(id, sample) => drop(self.samples.insert(id, sample)),
            Command::Buffer(id, sample) => {
                let id = id as usize;
                if self.buffers.len() <= id {
                    self.buffers.resize(id + 1, None);
                }
                self.buffers[id] = self.samples.get(&sample).cloned().map(Buffer::new);
                self.ended.reserve(self.buffers.len() + 256);
            }
            Command::Clear => {
                self.samples.clear();
                self.buffers.clear();
                self.ended.retain(|e| e.0 >= stream::FIRST);
            }
            Command::Play {
                buffer,
                looped,
                rewind,
                start,
            } => self.on(buffer, |b| b.play(looped, rewind, start)),
            Command::Stop(buffer) => self.on(buffer, |b| b.playing = false),
            Command::Rewind(buffer) => self.on(buffer, |b| b.position = 0),
            Command::Volume(buffer, level) => self.on(buffer, |b| b.volume = level),
            Command::Pan(buffer, level) => self.on(buffer, |b| b.pan = level),
            Command::Frequency(buffer, frequency) => self.on(buffer, |b| b.frequency = frequency.max(1)),
            Command::Reverb(buffer, on) => self.on(buffer, |b| {
                b.reverb = (on && b.sample.effects).then(|| Box::new(Reverb::new(b.sample.rate)));
                if b.playing {
                    b.prepare_reverb();
                }
            }),
            Command::Stream(id, order) => {
                if let Some(stream) = self.streams.get_mut(id as usize) {
                    stream.order(order, self.rate);
                }
            }
        }
    }

    fn on(&mut self, buffer: u32, f: impl FnOnce(&mut Buffer)) {
        if let Some(Some(b)) = self.buffers.get_mut(buffer as usize) {
            f(b);
        }
    }

    /// What has ended by itself since the last call. One-shots: buffer and the number of its start. Pieces of streams:
    /// [`stream::FIRST`] plus the stream, and the number of the piece.
    pub fn take_ended(&mut self, into: &mut Vec<(u32, u32)>) {
        into.append(&mut self.ended);
    }

    /// Mixes the next frames, interleaved stereo within -1..=1. Does not allocate.
    pub fn render(&mut self, out: &mut [f32]) {
        for out in out.as_chunks_mut::<2>().0.chunks_mut(BLOCK) {
            let mix = &mut self.mix[..out.len()];
            mix.fill([0.0; 2]);
            for (id, buffer) in self.buffers.iter_mut().enumerate() {
                let Some(b) = buffer.as_mut().filter(|b| b.playing) else {
                    continue;
                };
                if !b.mix(mix, self.rate) {
                    b.playing = false;
                    b.position = 0;
                    self.ended.push((id as u32, b.start));
                }
            }
            for (id, stream) in (stream::FIRST..).zip(&mut self.streams) {
                if stream.is_active() {
                    let known = self.spent.len();
                    stream.mix(mix, self.rate, &mut self.spent);
                    self.ended.extend(self.spent[known..].iter().map(|piece| (id, piece.0)));
                }
            }
            for (out, mix) in out.iter_mut().zip(mix) {
                *out = mix.map(|x| x.clamp(-1.0, 1.0));
            }
        }
    }
}
