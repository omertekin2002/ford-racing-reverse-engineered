//! The sound buffers of the original in software: what DirectSound does on Windows with the calls of [`super::mixer`].
//!
//! A buffer plays one sample at any rate, louder or softer on either side, with or without reverb. The game's side sends
//! [`Command`]s and gets back which one-shots have ended, so the device can run on another thread or in the browser's audio worklet
//! ([`super::remote`]).
//!
//! The arithmetic is that of the software mixer in Windows' dsound.dll (Vista and later; `audio-effects.md` 2.5): third-order
//! interpolation between four frames, levels in steps of 0.1 dB, 4 ms from an old level to a new one, reverb before the rate conversion.
//! It works in blocks of 10 ms: a call counts from the next block on, and a one-shot ends with the block in which its last frame is read.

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
    /// The window has the focus, or not: then the buffers go on in silence. The streams stay.
    Focus(bool),
    /// To one of the [`stream::COUNT`] streams, which are always there.
    Stream(u32, Order),
}

/// Below this rate a sound that starts plays at its own rate (PitchFloor of the plugin).
const PITCH_FLOOR: u32 = 1000;

/// So often, in blocks, the thread of dsound.dll looks which window has the focus (500 ms, 0x39770, 0x2ccc1).
const FOCUS: u32 = 50;

/// Factor of a level in 1/100 dB (`DBToAmpFactor`, a table of 65535ths in steps of 0.1 dB).
pub fn amplitude(level: i32) -> f32 {
    if level >= 0 {
        return 1.0;
    }
    let tenths = ((level + 5) / 10).clamp(-964, -1);
    // times this number, which is nearly 1 / 65535 (0x59570, 0x2b420)
    ((65536.0 * 10f64.powf(f64::from(tenths) / 200.0)).floor() * f64::from_bits(0x3ef0_0010_0000_0000)) as f32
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

/// Frames of a sample that a block can need: 190000 a second at least, and two more.
const MOST_READ: usize = 8192;

#[derive(Clone, Debug)]
struct Buffer {
    sample: Arc<Sample>,
    playing: bool,
    looped: bool,
    start: u32,
    /// Frame that is read next.
    position: usize,
    converter: Converter,
    frequency: u32,
    volume: i32,
    pan: i32,
    /// Factors of the two sides, `None` until the buffer has been heard for the first time.
    gain: Option<[f32; 2]>,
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
            converter: Converter::default(),
            volume: 0,
            pan: 0,
            gain: None,
            reverb: None,
        }
    }

    /// Factors of the two sides (`FillDsVolumePan`).
    fn sides(&self, muted: bool) -> [f32; 2] {
        if muted {
            return [0.0; 2]; // SetMute, 0x59990
        }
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
        }
        if self.frequency < PITCH_FLOOR {
            self.frequency = self.sample.rate;
        }
        (self.playing, self.looped, self.start) = (self.sample.frames() > 0, looped, start);
    }

    /// Reads the next frames, one channel after the other (`ProcessLooped` 0x63770, `ProcessOneShot` 0x639a3). After the last frame of a
    /// one-shot comes silence. False when that frame has been read.
    fn read(&mut self, count: usize, into: &mut [Vec<i16>; 2]) -> bool {
        let frames = self.sample.frames();
        let channels = usize::from(self.sample.channels);
        into.iter_mut().for_each(Vec::clear);
        for _ in 0..count {
            if self.looped && self.position >= frames {
                self.position = 0;
            }
            if self.position >= frames {
                into[..channels].iter_mut().for_each(|c| c.push(0));
                continue;
            }
            for (channel, into) in into[..channels].iter_mut().enumerate() {
                let mut value = self.sample.pcm[self.position * channels + channel];
                if let Some(reverb) = &mut self.reverb {
                    value = reverb.process(value);
                }
                into.push(value);
            }
            self.position += 1;
        }
        self.looped || self.position < frames
    }

    /// Adds a block of the sound to `out` (stereo). False when a one-shot has ended.
    fn mix(&mut self, out: &mut [[f32; 2]], rate: u32, muted: bool, scratch: &mut Scratch) -> bool {
        self.converter.set(rate, self.frequency);
        let need = self.converter.need(out.len()).min(MOST_READ);
        let goes_on = self.read(need, &mut scratch.input);
        let channels = usize::from(self.sample.channels);
        let [left, right] = &mut scratch.converted;
        self.converter.run(
            &scratch.input[..channels],
            &mut [&mut left[..out.len()], &mut right[..out.len()]],
        );

        // CAudioSuperMix::APOProcess, 0x64690: 4 ms from the old factors to the new ones
        let goal = self.sides(muted);
        let now = self.gain.replace(goal).unwrap_or(goal);
        let ramp = match now == goal {
            true => 0,
            false => ((rate * 4 / 1000) as usize).min(out.len()),
        };
        let step = std::array::from_fn(|i| ((f64::from(goal[i]) - f64::from(now[i])) / ramp as f64) as f32);
        let sides = if channels == 2 { [&*left, &*right] } else { [&*left; 2] };
        let (first, rest) = out.split_at_mut(ramp);
        add(first, sides.map(|s| &s[..ramp]), now, step);
        add(rest, sides.map(|s| &s[ramp..]), goal, [0.0; 2]);
        goes_on
    }
}

/// `MatrixFromFl32MonoToStereoSse` (0x31ef0), `MatrixFromFl32DiagonalSse` (0x31c30): two frames at a time, each with factors of its own.
fn add(out: &mut [[f32; 2]], sides: [&[f32]; 2], from: [f32; 2], step: [f32; 2]) {
    let mut factors = [from, [from[0] + step[0], from[1] + step[1]]];
    for (i, out) in out.iter_mut().enumerate() {
        let factors = &mut factors[i % 2];
        for side in 0..2 {
            out[side] += sides[side][i] * factors[side];
            factors[side] += step[side] + step[side];
        }
    }
}

/// Room for one block of one sound.
#[derive(Debug)]
struct Scratch {
    input: [Vec<i16>; 2],
    converted: [Vec<f32>; 2],
}

/// The rate converter of dsound.dll, `CAudioSRC`. It begins its sums anew with each block and keeps a phase in single precision, so it drifts a little, and
/// where the product of rate and frames is rounded up over a whole number, one frame of the sample is lost (44100 frames a second in the first block at 48000).
#[derive(Clone, Debug, Default)]
struct Converter {
    /// For each channel the four frames before the next one and the first three of the present block.
    window: [[f32; 8]; 2],
    /// Place between the middle two of four frames.
    phase: f32,
    /// 0 before the first block, else mostly -1: the last frame that was read is not used up.
    index: i32,
    /// Frames of the sample for one of the device.
    step: f32,
}

impl Converter {
    /// 0x653b0, 0x65190. Nothing is ever cleared: `CAudioSRC::Reset` (0x2e5c0) is empty.
    fn set(&mut self, rate: u32, frequency: u32) {
        self.step = 1.0 / (rate as f32 / frequency as f32);
    }

    /// `CalcInputFrames`, 0x65190.
    fn need(&self, frames: usize) -> usize {
        let way = (f64::from(self.step) * frames as f64) as f32;
        (f64::from(way) + f64::from(self.phase) + f64::from(self.index)) as usize + 1
    }

    /// `input` holds [`Converter::need`] frames for each channel.
    fn run(&mut self, input: &[Vec<i16>], out: &mut [&mut [f32]; 2]) {
        let count = input[0].len() as i32;
        let (phase, index) = (self.phase, self.index);
        let stereo = input.len() == 2;
        for ((window, input), out) in self.window.iter_mut().zip(input).zip(out) {
            for (new, &value) in window[4..7].iter_mut().zip(input) {
                *new = f32::from(value) * SCALE;
            }
            (self.phase, self.index) = (phase, index);
            let (whole, part) = (self.step.trunc() as i32, self.step.fract());
            let mut done = 0;
            // one channel: the first frames, which still need those before the block (0x32b04); two channels: all (SRCFromInt16GeneralSafe, 0x68130)
            while done < out.len() && (self.index < 3 || stereo) {
                let near = std::array::from_fn(|i| {
                    let at = self.index - 3 + i as i32;
                    match usize::try_from(at) {
                        Ok(at) if at >= 3 => f32::from(input[at]) * SCALE,
                        _ => window[(at + 4) as usize],
                    }
                });
                out[done] = cubic(near, self.phase);
                done += 1;
                self.index += whole;
                let mut way = f64::from(self.phase) + f64::from(part);
                if !stereo {
                    way = f64::from(way as f32);
                }
                while way >= 1.0 {
                    way -= 1.0;
                    self.index += 1;
                }
                self.phase = way as f32;
            }
            if !stereo {
                (self.phase, self.index) = curve(input, self.index, self.phase, (whole, part), &mut out[done..]);
            }
            // what the next block needs of this one (0x32efd): how far it really came does not count
            self.index = if self.index == count { 0 } else { -1 };
            for i in self.index - 3..0 {
                let (from, to) = (i + count, (i + 4) as usize);
                window[to] = match usize::try_from(from) {
                    Ok(from) => f32::from(input[from]) * SCALE,
                    Err(_) => window[(from + 4) as usize],
                };
            }
        }
    }
}

/// Third-order interpolation at `t` between the middle two of four frames, on the x87 with 53 bits (0x32b22, 0x68389).
fn cubic(frames: [f32; 4], t: f32) -> f32 {
    const SIXTH: f64 = (1.0f32 / 6.0) as f64;
    const THIRD: f64 = (1.0f32 / 3.0) as f64;
    let [a, b, c, d] = frames.map(f64::from);
    let t = f64::from(t);
    let c1 = c - THIRD * a - 0.5 * b - SIXTH * d;
    let c2 = 0.5 * (a + c) - b;
    let c3 = SIXTH * (d - a) + 0.5 * (b - c);
    (((c3 * t + c2) * t + c1) * t + b) as f32
}

/// The value of a sample as part of full scale.
const SCALE: f32 = 1.0 / 32768.0;

/// The loop of `SRCFromInt16MonoSse2` from 0x32c0f on: the weight of each of the four frames is a product of three straight lines, which advance frame by frame.
fn curve(input: &[i16], index: i32, phase: f32, (whole, part): (i32, f32), out: &mut [f32]) -> (f32, i32) {
    /// Third roots of 1/6 and 1/2.
    const OUTER: f32 = f32::from_bits(0x3f0c_e1da);
    const INNER: f32 = f32::from_bits(0x3f4b_2ff5);
    const SLOPE: [f32; 4] = [-OUTER, INNER, -INNER, OUTER];
    let (before, behind) = (phase - 2.0, phase - 1.0);
    let last = (f64::from(OUTER) * (f64::from(phase) - 1.0)) as f32;
    let mut a = [-OUTER * before, INNER * before, -INNER * before, last];
    let mut b = [-OUTER * behind, INNER * behind, -INNER * phase, OUTER * phase];
    let (outer, inner) = (OUTER * phase, INNER * phase);
    let mut c = [-OUTER * phase, inner + INNER, -INNER - inner, outer + OUTER];
    let slope = SLOPE.map(|s| s * part);
    let mut at = index as usize;
    for out in out {
        let near: [f32; 4] = std::array::from_fn(|i| input.get(at + i - 3).map_or(0.0, |&x| f32::from(x)));
        let y: [f32; 4] = std::array::from_fn(|i| a[i] * c[i] * b[i] * (near[i] * SCALE));
        *out = y[2] + y[0] + y[1] + y[3];
        for i in 0..4 {
            (a[i], b[i], c[i]) = (a[i] + slope[i], b[i] + slope[i], c[i] + slope[i]);
        }
        if c[0] <= SLOPE[0] {
            at += 1;
            for i in 0..4 {
                (a[i], b[i], c[i]) = (a[i] - SLOPE[i], b[i] - SLOPE[i], c[i] - SLOPE[i]);
            }
        }
        at += whole as usize;
    }
    let phase = f64::from(c[0]) * f64::from(f32::from_bits(0xbfe8_9768));
    (phase as f32, at as i32)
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
    /// The present block of all buffers, and how much of it has been given away.
    block: Vec<[f32; 2]>,
    given: usize,
    scratch: Scratch,
    focused: bool,
    /// What the buffers do about the focus, and the blocks until they look again.
    muted: bool,
    look: u32,
}

/// A device that the game and the audio thread share.
pub type SharedDevice = Arc<Mutex<Device>>;

impl Device {
    /// A silent device with `rate` frames per second.
    pub fn new(rate: u32) -> Self {
        let block = (rate / 100) as usize;
        Self {
            rate,
            samples: HashMap::new(),
            buffers: Vec::new(),
            streams: Default::default(),
            spent: Vec::with_capacity(256),
            ended: Vec::with_capacity(256),
            block: vec![[0.0; 2]; block],
            given: block,
            focused: true,
            muted: false,
            look: 0,
            scratch: Scratch {
                input: std::array::from_fn(|_| Vec::with_capacity(MOST_READ)),
                converted: std::array::from_fn(|_| vec![0.0; block]),
            },
        }
    }

    /// Goes on with `rate` frames per second, on another device of the system.
    pub fn set_rate(&mut self, rate: u32) {
        if rate == self.rate {
            return;
        }
        let block = (rate / 100) as usize;
        self.rate = rate;
        self.block = vec![[0.0; 2]; block];
        self.given = block;
        self.scratch.converted = std::array::from_fn(|_| vec![0.0; block]);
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
            Command::Focus(focused) => self.focused = focused,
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

    /// Mixes the next 10 ms of all buffers.
    fn mix_block(&mut self) {
        self.block.fill([0.0; 2]);
        self.given = 0;
        if self.look == 0 {
            (self.look, self.muted) = (FOCUS, !self.focused);
        }
        self.look -= 1;
        for (id, buffer) in self.buffers.iter_mut().enumerate() {
            let Some(b) = buffer.as_mut().filter(|b| b.playing) else {
                continue;
            };
            if !b.mix(&mut self.block, self.rate, self.muted, &mut self.scratch) {
                b.playing = false;
                b.position = 0;
                self.ended.push((id as u32, b.start));
            }
        }
    }

    /// Mixes the next frames, interleaved stereo within -1..=1. Does not allocate.
    pub fn render(&mut self, out: &mut [f32]) {
        let mut rest = out.as_chunks_mut::<2>().0;
        while !rest.is_empty() {
            if self.given == self.block.len() {
                self.mix_block();
            }
            let count = rest.len().min(self.block.len() - self.given);
            let (out, later) = rest.split_at_mut(count);
            rest = later;
            let mix = &mut self.block[self.given..][..count];
            self.given += count;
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
