//! Sound that arrives piece by piece: music, the sound of movies and the announcer's lines. The device's side.
//!
//! The original gives music and movies to DirectShow, whose sound renderer plays them through a DirectSound buffer with the format of the
//! file, and the announcer to DirectMusic, whose software synthesizer (dmsynth.dll) mixes 22050 frames per second into such a buffer.
//! So the last step is that of [`super::device`]: the same rate conversion, and for DirectShow the same levels.

use std::collections::VecDeque;
use std::sync::Arc;

use super::device::{Gain, amplitude, interpolate};

/// Number of the first stream in the notices of [`super::device::Device::take_ended`]; buffers have smaller ones.
pub const FIRST: u32 = 0x8000_0000;

/// Streams that a device has.
pub const COUNT: usize = 6;

/// Frames in which the synthesizer's voices start and end: its shortest attack and release, 4 ms at 22050 Hz (`CVoice::StartWave`).
const ATTACK: i32 = 88;

/// Factor 1 of the synthesizer (`CDigitalAudio::Init`): a volume is a multiple of 1/4095.
pub const FULL: i32 = 4095;

/// How loud a stream is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loudness {
    /// Level of a DirectSound buffer, 1/100 dB.
    Level(i32),
    /// A voice of the synthesizer: factors of left and right, [`FULL`] is 1. Its samples have 16 bits.
    Voice([i32; 2]),
}

/// A call to a stream.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Ends what the stream plays and prepares it for other sound, not running yet.
    Open {
        /// Frames per second.
        rate: u32,
        /// How loud.
        loudness: Loudness,
    },
    /// The next piece.
    Data {
        /// Comes back in [`super::device::Device::take_ended`] once the piece has been played.
        number: u32,
        /// 1 or 2.
        channels: u8,
        /// Interleaved.
        pcm: Arc<Vec<i16>>,
    },
    /// Plays, or goes on after a pause.
    Run {
        /// Silence before it, ms.
        wait: u32,
    },
    /// Stops where it is.
    Pause,
    /// Ends the sound for good.
    Stop {
        /// Time until then, ms.
        wait: u32,
    },
    /// Changes the loudness.
    Loudness(Loudness),
}

/// Volume of a voice, in steps of 1/256 of 1/4095, on its way to another one (`CVoice::Mix`, `CDigitalAudio::Mix`).
#[derive(Clone, Copy, Debug, Default)]
struct Ramp {
    now: [i32; 2],
    step: [i32; 2],
    goal: [i32; 2],
    /// Frames until the goal.
    left: i32,
    /// Frames until the next step.
    countdown: i32,
}

/// Frames between two steps of a volume that rises from or falls to silence within [`ATTACK`].
const PERIOD: i32 = 4;

impl Ramp {
    fn to(&mut self, goal: [i32; 2]) {
        let goal = goal.map(|g| g << 8);
        if goal != self.goal {
            self.goal = goal;
            // MulDiv rounds to the nearest
            self.step = std::array::from_fn(|i| {
                let way = (goal[i] >> 8) - (self.now[i] >> 8);
                let scaled = way.abs() * (PERIOD << 8);
                ((scaled + ATTACK / 2) / ATTACK) * way.signum()
            });
            // `CDigitalAudio::MixMulti16` counts down before it plays the first frame
            (self.left, self.countdown) = (ATTACK, PERIOD - 1);
        }
    }

    fn next(&mut self) -> [i32; 2] {
        if self.left == 0 {
            self.now = self.goal;
        } else if self.countdown == 0 {
            self.countdown = PERIOD;
            (0..2).for_each(|i| self.now[i] += self.step[i]);
        }
        self.left = (self.left - 1).max(0);
        self.countdown -= 1;
        self.now.map(|v| v >> 8)
    }
}

/// A sample of a voice as the synthesizer adds it to its buffer at half size (`CDigitalAudio::MixMulti16`), then doubled (`CSynth::FinishMix`).
fn voice_sample(sample: i16, volume: i32) -> i16 {
    (((i32::from(sample) * volume) >> 13) * 2) as i16
}

/// One stream.
#[derive(Debug)]
pub struct Stream {
    rate: u32,
    voice: Option<Ramp>,
    gain: Gain,
    level: i32,
    heard: bool,
    running: bool,
    /// Frames of the output until it starts.
    wait: u32,
    /// Frames of the output until it ends.
    stop: Option<u32>,
    /// A voice that fades out.
    released: bool,
    pieces: VecDeque<(u32, u8, Arc<Vec<i16>>)>,
    /// Next frame of the first piece.
    position: usize,
    /// The last four frames, by channel.
    window: [[f32; 4]; 2],
    /// Frames of silence at the end of the window.
    silent: u8,
    phase: f64,
    /// A frame has been read.
    fed: bool,
}

impl Default for Stream {
    fn default() -> Self {
        Self {
            rate: 1,
            voice: None,
            gain: Gain::default(),
            level: 0,
            heard: false,
            running: false,
            wait: 0,
            stop: None,
            released: false,
            pieces: VecDeque::with_capacity(16),
            position: 0,
            window: [[0.0; 4]; 2],
            silent: 4,
            phase: 0.0,
            fed: false,
        }
    }
}

impl Stream {
    /// Carries out a call. `output` is the rate of the device.
    pub fn order(&mut self, order: Order, output: u32) {
        let frames = |ms: u32| (u64::from(ms) * u64::from(output) / 1000) as u32;
        match order {
            Order::Open { rate, loudness } => {
                *self = Self {
                    rate: rate.max(1),
                    pieces: std::mem::take(&mut self.pieces),
                    ..Self::default()
                };
                self.pieces.clear();
                self.set_loudness(loudness);
            }
            Order::Data { number, channels, pcm } => {
                if matches!(channels, 1 | 2) {
                    self.pieces.push_back((number, channels, pcm));
                }
            }
            Order::Run { wait } => (self.running, self.wait) = (true, frames(wait)),
            Order::Pause => self.running = false,
            Order::Stop { wait } => self.stop = Some(frames(wait)),
            Order::Loudness(loudness) => self.set_loudness(loudness),
        }
        if !self.running && self.stop.is_some() {
            self.end();
        }
    }

    fn set_loudness(&mut self, loudness: Loudness) {
        match loudness {
            Loudness::Level(level) => self.level = level,
            Loudness::Voice(goal) if !self.released => self.voice.get_or_insert_default().to(goal),
            Loudness::Voice(_) => {}
        }
    }

    fn end(&mut self) {
        (self.running, self.stop) = (false, None);
        self.pieces.clear();
        self.position = 0;
    }

    /// Whether it may be heard now or later without another call.
    pub fn is_active(&self) -> bool {
        self.running && (self.stop.is_some() || !self.pieces.is_empty() || self.silent < 4)
    }

    /// Reads the next frame into the window; silence while there is none. A piece that is over goes to `spent`.
    fn feed(&mut self, spent: &mut Vec<(u32, Arc<Vec<i16>>)>) {
        let mut frame = [0i16; 2];
        self.silent = (self.silent + 1).min(4);
        if let Some((number, channels, pcm)) = self.pieces.front() {
            let channels = usize::from(*channels);
            let at = self.position * channels;
            if let Some(read) = pcm.get(at..at + channels) {
                frame = [read[0], read[channels - 1]];
                self.silent = 0;
            }
            self.position += 1;
            if (self.position + 1) * channels > pcm.len() {
                spent.push((*number, pcm.clone()));
                self.pieces.pop_front();
                self.position = 0;
            }
        }
        if let Some(ramp) = &mut self.voice {
            let volume = ramp.next();
            frame = std::array::from_fn(|i| voice_sample(frame[i], volume[i]));
        }
        for (window, value) in self.window.iter_mut().zip(frame) {
            window.rotate_left(1);
            window[3] = f32::from(value) * (1.0 / 32768.0);
        }
    }

    /// Adds the sound to `out` (stereo, `output` frames per second). `spent` receives the pieces that are over.
    pub fn mix(&mut self, out: &mut [[f32; 2]], output: u32, spent: &mut Vec<(u32, Arc<Vec<i16>>)>) {
        let gain = amplitude(self.level);
        if self.heard {
            self.gain.set([gain; 2], output * 4 / 1000);
        } else {
            self.gain.jump([gain; 2]);
            self.heard = true;
        }
        let step = 1.0 / (output as f32 / self.rate as f32);
        let (whole, part) = (step as usize, f64::from(step.fract()));
        for frame in out {
            if let Some(left) = &mut self.stop {
                if *left > 0 {
                    *left -= 1;
                } else if let Some(ramp) = self
                    .voice
                    .as_mut()
                    .filter(|r| self.wait == 0 && (r.goal != [0; 2] || r.left > 0))
                {
                    self.released = true;
                    ramp.to([0; 2]);
                } else {
                    self.end();
                    return;
                }
            }
            if self.wait > 0 {
                self.wait -= 1;
                continue;
            }
            // as each buffer (`super::device`): two silent frames come first
            if !std::mem::replace(&mut self.fed, true) {
                self.feed(spent);
            }
            let gain = self.gain.next();
            let phase = self.phase as f32;
            frame[0] += interpolate(self.window[0], phase) * gain[0];
            frame[1] += interpolate(self.window[1], phase) * gain[1];
            (0..whole).for_each(|_| self.feed(spent));
            self.phase += part;
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.feed(spent);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(stream: &mut Stream, frames: usize) -> (Vec<[f32; 2]>, Vec<u32>) {
        let mut out = vec![[0.0; 2]; frames];
        let mut spent = Vec::new();
        stream.mix(&mut out, 48_000, &mut spent);
        (out, spent.into_iter().map(|s| s.0).collect())
    }

    fn data(number: u32, pcm: Vec<i16>) -> Order {
        Order::Data {
            number,
            channels: 2,
            pcm: Arc::new(pcm),
        }
    }

    #[test]
    fn pieces_join_without_a_seam_and_come_back() {
        let mut s = Stream::default();
        let open = Order::Open {
            rate: 48_000,
            loudness: Loudness::Level(0),
        };
        let ramp: Vec<i16> = (0..2000).collect();
        for order in [
            open,
            data(7, ramp[..600].to_vec()),
            data(8, ramp[600..].to_vec()),
            Order::Run { wait: 1 },
        ] {
            s.order(order, 48_000);
        }
        let (out, spent) = play(&mut s, 400);
        // 1 ms of silence, then the two frames that the converter is behind
        assert!(out[..50].iter().all(|f| *f == [0.0; 2]));
        for (i, frame) in out[50..].iter().enumerate() {
            assert_eq!(frame.map(|x| x * 32768.0), [2.0 * i as f32, 2.0 * i as f32 + 1.0]);
        }
        assert_eq!(spent, [7]);
        s.order(Order::Pause, 48_000);
        assert!(!s.is_active());
        s.order(Order::Run { wait: 0 }, 48_000);
        let (out, spent) = play(&mut s, 800);
        assert_eq!(out[0][0] * 32768.0, 2.0 * 350.0);
        assert_eq!(spent, [8]);
        assert!(!s.is_active());
    }

    #[test]
    fn a_stopped_voice_fades_in_four_ms() {
        let mut s = Stream::default();
        let open = Order::Open {
            rate: 48_000,
            loudness: Loudness::Voice([FULL; 2]),
        };
        for order in [open, data(1, vec![0x4000; 20_000]), Order::Run { wait: 0 }] {
            s.order(order, 48_000);
        }
        let (out, _) = play(&mut s, 200);
        assert_eq!(out[199][0], f32::from(voice_sample(0x4000, FULL)) / 32768.0);
        s.order(Order::Stop { wait: 1 }, 48_000);
        let (out, _) = play(&mut s, 200);
        assert_eq!(out[46], out[0]);
        assert!(out[60][0] < out[50][0] && out[150] == [0.0; 2]);
        assert!(!s.is_active());
    }
}
