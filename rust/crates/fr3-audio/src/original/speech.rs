//! The announcer: names, files, rules (`music-speech-movies.md` 3), and what DirectMusic makes of a line (3.5).

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use fr3_base::Real;
use fr3_formats::data::names::SPEECH;

use super::Files;
use super::device::Command;
use super::mixer::level;
use super::stream::{FULL, Loudness, Order};

/// First stream of the announcer. He has several because a line that is cut off is still heard when the next one has been called.
const STREAM: u32 = 2;
/// Number of his streams.
const STREAMS: u32 = 4;

/// Frames per second that DirectMusic's synthesizer mixes when the game asks for nothing (`CPerformance::InitAudio`).
const RATE: u32 = 22_050;

/// The synthesizer is ahead of other sounds by so many seconds (`CDirectSoundSink::ProcessSink`): 55 ms, and 14 ms for a thread that
/// looks after it every 10 ms.
const LATENCY: f64 = 0.055 + 0.014;
/// After each `Stop` nothing starts for so many more seconds (`CPerformance::ResetAllControllers`).
const RESET: f64 = 0.060;
/// DirectMusic's thread looks every so many seconds for messages whose time has come (`CPerformance` +0x354, `Realtime`).
const THREAD: f64 = 0.010;

/// The line of the START screen, with a rule of its own (0x51dbb0).
const WELCOME: u16 = 0x56;

/// A line, ready for the synthesizer.
#[derive(Clone, Debug)]
pub struct Line {
    /// Mono, 22050 Hz.
    pub pcm: Arc<Vec<i16>>,
    /// Length of the segment, s (0x4767f0).
    pub length: f64,
}

/// The announcer.
#[derive(Debug)]
pub struct Speech {
    folder: &'static str,
    /// Name in the list of the language -> file name without extension.
    stems: HashMap<String, String>,
    /// Lines that have been said before.
    lines: HashMap<u16, Option<Line>>,
    /// 0x59072c.
    volume: f32,
    /// Seconds since the start.
    clock: f64,
    /// Time at which the current line starts and ends.
    current: Option<(f64, f64)>,
    /// Times at which DirectMusic says that a line has ended (`DMUS_NOTIFICATION_SEGEND`), also of one that was cut off just before its end.
    ends: VecDeque<f64>,
    /// Time before which DirectMusic starts or stops nothing (`CPerformance::GetLatency`). `None` before the first line.
    earliest: Option<f64>,
    /// He never says anything.
    off: bool,
    stream: u32,
    out: Vec<Command>,
}

impl Default for Speech {
    fn default() -> Self {
        Self {
            folder: "",
            stems: HashMap::new(),
            lines: HashMap::new(),
            volume: 1.0,
            clock: 0.0,
            current: None,
            ends: VecDeque::new(),
            earliest: None,
            off: false,
            stream: 0,
            out: Vec::new(),
        }
    }
}

impl Speech {
    /// 0x51d470: the lines of a language. Only German (3) has its own; all others are English (0x594c30). A line goes on.
    pub fn load(&mut self, files: &Files, language: i32) -> Result<(), String> {
        let (folder, path) = match language {
            3 => ("SND/SPEECH/GERMAN", "SND/SPEECH/GERMAN/GERMAN.VPC"),
            _ => ("SND/SPEECH/ENGLISH", "SND/SPEECH/ENGLISH/ENGLISH.VPC"),
        };
        let file = files(path).ok_or_else(|| format!("no {path}"))?;
        self.stems = records(&file).ok_or_else(|| format!("{path}: broken list"))?;
        self.folder = folder;
        self.lines.clear();
        Ok(())
    }

    /// Path of the sound of a line.
    pub fn path(&self, line: u16) -> Option<String> {
        let name = SPEECH.get(usize::from(line)).filter(|_| line != 0)?;
        let stem = self.stems.get(*name)?;
        Some(format!("{}/{}.WAV", self.folder, stem.to_uppercase()))
    }

    /// The volume that a line wants before it is said (0x51dbb0): the welcome of the START screen comes with 0.5 instead of more than 0.7.
    pub fn own_volume(&self, line: u16) -> Option<f32> {
        (line == WELCOME && self.volume > 0.7).then_some(0.5)
    }

    /// 0x51d5d0: says a line at once; it cuts off the one before.
    pub fn say(&mut self, files: &Files, line: u16) {
        if self.off || self.stems.is_empty() {
            return;
        }
        if self.is_speaking() {
            self.stop();
        }
        if !self.lines.contains_key(&line) {
            let file = self.path(line).and_then(|path| files(&path));
            self.lines.insert(line, file.and_then(|file| prepare(&file)));
        }
        let Some(Some(Line { pcm, length })) = self.lines.get(&line).cloned() else {
            return;
        };
        // 0x476340 stops everything once more. Two stops in a row add up: a line that cuts off another one starts later
        self.earliest.get_or_insert(f64::NEG_INFINITY);
        self.stop();
        let start = self.earliest.unwrap_or(self.clock);
        self.stream = (self.stream + 1) % STREAMS;
        let open = Order::Open {
            rate: RATE,
            loudness: Loudness::Voice(factors(master_level(self.volume))),
        };
        let data = Order::Data {
            number: 0,
            channels: 1,
            pcm,
        };
        let wait = self.milliseconds_until(start);
        self.out
            .extend([open, data, Order::Run { wait }].map(|order| Command::Stream(STREAM + self.stream, order)));
        self.current = Some((start, start + length));
        self.ends.push_back(start + length);
    }

    /// 0x51d600: a line of the race. `split` is a race of two players on one screen; only the countdown forces its lines there.
    pub fn say_in_race(&mut self, files: &Files, line: u16, force: bool, replay: bool, split: bool) {
        if !replay && (force || !split) {
            self.say(files, line);
        }
    }

    fn milliseconds_until(&self, time: f64) -> u32 {
        ((time - self.clock) * 1000.0).round() as u32
    }

    /// 0x475d40. DirectMusic stops everything as soon as it can and then rests, also when nothing plays.
    pub fn stop(&mut self) {
        let Some(earliest) = self.earliest else { return };
        let end = earliest.max(self.clock + LATENCY);
        self.earliest = Some(end + RESET);
        // `FlushMainEventQueues`: what was to be said from then on is not said any more
        self.ends.retain(|&time| time < end);
        if let Some((start, _)) = self.current.take() {
            // a line that ends before it starts is not heard at all
            let wait = if end <= start { 0 } else { self.milliseconds_until(end) };
            self.out
                .push(Command::Stream(STREAM + self.stream, Order::Stop { wait }));
        }
    }

    /// Without him: the command line argument `nosound`.
    pub fn switch_off(&mut self) {
        self.stop();
        self.off = true;
    }

    /// 0x475d60: whether a line is heard at this moment. Not yet right after the call.
    pub fn is_speaking(&self) -> bool {
        self.current.is_some_and(|(start, _)| start <= self.clock)
    }

    /// 0x476270, in every step of the mixer: when DirectMusic has said that a line is over, the game stops everything, also the line that has been called
    /// since then and has not started yet: nobody hears that one. One message in a step.
    ///
    /// The thread that delivers the message comes up to 10 ms after the end, but [`Speech::is_speaking`] is false from the end on. So a line that waits for
    /// the one before is swallowed when the thread comes after the mixer.
    pub fn hear_ends(&mut self) {
        let delivered = |end: f64| (end / THREAD).ceil() * THREAD <= self.clock;
        if self.ends.front().is_some_and(|&end| delivered(end)) {
            self.ends.pop_front();
            self.stop();
        }
    }

    /// Time goes on. It counts by itself and not by what the device says, so that nobody waits for a device that does not play.
    pub fn advance(&mut self, dt: f32) {
        self.clock += f64::from(dt);
        if self.current.is_some_and(|(_, end)| end <= self.clock) {
            self.current = None;
        }
    }

    /// 0x475de0: volume 0..=1, balance included.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
        if self.current.is_some() {
            let loudness = Loudness::Voice(factors(master_level(volume)));
            self.out
                .push(Command::Stream(STREAM + self.stream, Order::Loudness(loudness)));
        }
    }

    /// 0x475e20.
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// The calls since the last time.
    pub fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.out)
    }
}

/// `GUID_PerfMasterVolume` for a volume (0x476730), 1/100 dB.
pub fn master_level(volume: f32) -> i32 {
    level(volume) + 1000
}

/// Factors of left and right of the synthesizer's voice (`CVoice::GetNewVolume`, `CDigitalAudio::VRELToVFRACT`), in 1/4095.
///
/// To the game's master volume come the synthesizer's boost of 6 dB, the volume 100 of 127 that every channel starts with, and the
/// middle of the panorama, 64 of 127. It never amplifies.
pub fn factors(master: i32) -> [i32; 2] {
    const BOOST: i32 = 600;
    const CHANNEL: i32 = -415;
    // trunc(1000 * log10(i / 127)) for 63 and 64
    const MIDDLE: [i32; 2] = [-304, -297];
    MIDDLE.map(|side| {
        let steps = ((master + BOOST + CHANNEL + side) / 10).clamp(-1000, 0);
        (10f64.powf(f64::from(steps) / 200.0) * f64::from(FULL)) as i32
    })
}

/// Records of a `.vpc` file: name -> file. The first one of a name counts (0x475b70).
fn records(file: &[u8]) -> Option<HashMap<String, String>> {
    let count = u32::from_le_bytes(*file.first_chunk()?) as usize;
    let text = |b: &[u8]| String::from_utf8_lossy(b.split(|&c| c == 0).next().unwrap_or_default()).into_owned();
    let mut names = HashMap::new();
    for record in file[4..].as_chunks::<128>().0.iter().take(count) {
        names.entry(text(&record[..64])).or_insert_with(|| text(&record[64..]));
    }
    Some(names)
}

/// Reads a `.wav` file of the announcer.
pub fn prepare(file: &[u8]) -> Option<Line> {
    let wave = Wave::parse(file)?;
    // 44100 Hz against the synthesizer's 22050: it steps over every second frame, without a filter
    if wave.rate != 2 * RATE {
        return None;
    }
    let pcm = wave.decode()?.into_iter().step_by(2).collect();
    // 0x4767f0, music time: 768 to a quarter, 120 quarters in a minute
    let ticks = (Real::int(wave.frames as i32) / Real::int(wave.rate as i32) * (1.0 / 60.0) * 120.0 * 768.0).to_i32();
    Some(Line {
        pcm: Arc::new(pcm),
        length: f64::from(ticks) / 1536.0,
    })
}

/// A mono MS ADPCM file.
pub struct Wave<'a> {
    /// Frames per second.
    pub rate: u32,
    /// Frames, from the `fact` chunk.
    pub frames: usize,
    block: usize,
    coefficients: Vec<[i32; 2]>,
    data: &'a [u8],
}

impl<'a> Wave<'a> {
    /// Finds the chunks.
    pub fn parse(file: &'a [u8]) -> Option<Self> {
        let word = |b: &[u8], at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
        let half = |b: &[u8], at: usize| Some(i16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?));
        let (mut format, mut frames, mut data) = (None, None, None);
        let mut rest = file.get(12..)?;
        while rest.len() >= 8 {
            let size = word(rest, 4)? as usize;
            let body = &rest[8..];
            let chunk = &body[..size.min(body.len())];
            match &rest[..4] {
                b"fmt " => format = Some(chunk),
                b"fact" => frames = word(chunk, 0),
                b"data" => data = Some(chunk),
                _ => {}
            }
            rest = body.get(size + (size & 1)..).unwrap_or_default();
        }
        let format = format?;
        // MS ADPCM, mono
        if (half(format, 0)?, half(format, 2)?) != (2, 1) {
            return None;
        }
        let pairs = usize::try_from(half(format, 20)?).ok()?;
        Some(Self {
            rate: word(format, 4)?,
            frames: frames? as usize,
            block: usize::try_from(half(format, 12)?).ok().filter(|&b| b > 7)?,
            coefficients: (0..pairs)
                .map(|i| Some([half(format, 22 + 4 * i)?.into(), half(format, 24 + 4 * i)?.into()]))
                .collect::<Option<_>>()?,
            data: data?,
        })
    }

    /// Decodes everything as Windows' msadp32.acm does.
    pub fn decode(&self) -> Option<Vec<i16>> {
        const STEPS: [i32; 16] = [
            230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230,
        ];
        let mut pcm = Vec::with_capacity(self.frames + 2 * self.block);
        for block in self.data.chunks(self.block).filter(|b| b.len() > 6) {
            let [c1, c2] = *self.coefficients.get(usize::from(block[0]))?;
            let [mut delta, mut newer, mut older] =
                [1, 3, 5].map(|at| i32::from(i16::from_le_bytes([block[at], block[at + 1]])));
            pcm.extend([older as i16, newer as i16]);
            for nibble in block[7..].iter().flat_map(|b| [b >> 4, b & 15]) {
                let signed = i32::from((nibble << 4) as i8 >> 4);
                let guess = (newer * c1 + older * c2) >> 8;
                let sample = (guess + signed * delta).clamp(-0x8000, 0x7fff);
                (older, newer) = (newer, sample);
                delta = ((STEPS[usize::from(nibble)] * delta) >> 8).max(16);
                pcm.push(sample as i16);
            }
        }
        pcm.truncate(self.frames);
        Some(pcm)
    }
}
