//! Track lists, their order, the player and the fade (`music-speech-movies.md` 1, 2), and the sound of movies (4).

use std::collections::VecDeque;
use std::sync::Arc;

use fr3_base::rng::Lcg;
use fr3_base::{Real, r};
use fr3_formats::spc::playlist_names;

use super::Files;
use super::device::Command;
use super::mixer::level;
use super::stream::{self, Loudness, Order};

/// Stream of the music.
const MUSIC: u32 = 0;
/// Stream of a movie's sound.
const MOVIE: u32 = 1;

/// Seconds of sound that wait in the device, enough for a pass of the main loop that takes long.
const AHEAD: f64 = 3.0;
/// Seconds that are decoded in one pass at most: a millisecond or two of work.
const AT_ONCE: f64 = 0.3;
/// Seconds that are decoded at the start of a file. The first pass of a race can take long.
const AT_START: f64 = 1.5;

/// The two track lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// `FRONTEND.MPC`, 18 entries.
    Menu,
    /// `INGAME.MPC`, 41 entries.
    Race,
}

/// Decodes a file bit by bit into a stream of the device.
#[derive(Debug)]
struct Feed {
    stream: u32,
    sound: Option<fr3_video::Sound>,
    /// Number of the next piece. Never starts again, so that late notices of an old file are known as such.
    next: u32,
    /// The pieces that the device has not played yet: number and seconds.
    waiting: VecDeque<(u32, f64)>,
    /// Nothing of the file has been decoded yet.
    at_start: bool,
}

impl Feed {
    fn new(stream: u32) -> Self {
        Self {
            stream,
            sound: None,
            next: 0,
            waiting: VecDeque::new(),
            at_start: true,
        }
    }

    /// Prepares a file; false when it cannot be played.
    fn open(&mut self, file: Vec<u8>, level: i32, out: &mut Vec<Command>) -> bool {
        self.sound = fr3_video::Sound::open(file).ok();
        self.waiting.clear();
        self.at_start = true;
        let Some(sound) = &self.sound else {
            return false;
        };
        let open = Order::Open {
            rate: sound.rate(),
            loudness: Loudness::Level(level),
        };
        out.push(Command::Stream(self.stream, open));
        self.fill(out);
        out.push(Command::Stream(self.stream, Order::Run { wait: 0 }));
        true
    }

    /// Decodes on if the device needs more.
    fn fill(&mut self, out: &mut Vec<Command>) {
        let mut ahead: f64 = self.waiting.iter().map(|piece| piece.1).sum();
        let enough = AHEAD.min(ahead + if self.at_start { AT_START } else { AT_ONCE });
        while ahead < enough {
            let Some(sound) = &mut self.sound else { return };
            // a file that breaks off ends there
            let Ok(Some(samples)) = sound.next_samples() else {
                self.sound = None;
                return;
            };
            let (rate, channels) = (f64::from(sound.rate()), sound.channels() as u8);
            // the first sample of some movies has a later time than 0
            let late = if std::mem::take(&mut self.at_start) {
                samples.time
            } else {
                0.0
            };
            let mut pcm = vec![0; (late * rate).round() as usize * usize::from(channels)];
            pcm.extend(samples.samples.iter().map(|&x| (x * 32768.0) as i16));
            let seconds = (pcm.len() / usize::from(channels)) as f64 / rate;
            let data = Order::Data {
                number: self.next,
                channels,
                pcm: Arc::new(pcm),
            };
            out.push(Command::Stream(self.stream, data));
            self.waiting.push_back((self.next, seconds));
            self.next += 1;
            ahead += seconds;
        }
    }

    /// A notice of the device.
    fn notice(&mut self, id: u32, number: u32) {
        if id == stream::FIRST + self.stream && self.waiting.front().is_some_and(|piece| piece.0 == number) {
            self.waiting.pop_front();
        }
    }

    /// Nothing is left to decode or to play.
    fn is_over(&self) -> bool {
        self.sound.is_none() && self.waiting.is_empty()
    }

    fn close(&mut self, out: &mut Vec<Command>) {
        self.sound = None;
        self.waiting.clear();
        out.push(Command::Stream(self.stream, Order::Stop { wait: 0 }));
    }
}

/// The fade before a race is loaded (0x474330).
#[derive(Clone, Copy, Debug)]
struct Fade {
    /// Volume before it.
    before: f32,
    now: f32,
}

/// The music.
#[derive(Debug)]
pub struct Music {
    /// 0x8b0b20: paths of the list in the order in which they are played.
    list: Vec<String>,
    /// 0x8b0b2c.
    cursor: usize,
    /// 0x590720.
    volume: f32,
    feed: Feed,
    playing: bool,
    fade: Option<Fade>,
    /// 0x8b2cc0 is 0.
    off: bool,
    out: Vec<Command>,
}

impl Default for Music {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            cursor: 0,
            volume: 1.0,
            feed: Feed::new(MUSIC),
            playing: false,
            fade: None,
            off: false,
            out: Vec::new(),
        }
    }
}

/// 0x472040: swaps each entry with a random one.
pub fn shuffle<T>(list: &mut [T], engine: &mut Lcg) {
    for i in 0..list.len() {
        list.swap(i, engine.draw() as usize % list.len());
    }
}

impl Music {
    /// 0x51d370, 0x51d330: a list in a new random order, from its first entry on. What plays goes on.
    pub fn load(&mut self, files: &Files, list: List, engine: &mut Lcg) -> Result<(), String> {
        if self.off {
            // no bank, no list, and nothing is drawn
            self.list.clear();
            return Ok(());
        }
        let path = match list {
            List::Menu => "SND/MUSIC/FRONTEND/FRONTEND.MPC",
            List::Race => "SND/MUSIC/INGAME/INGAME.MPC",
        };
        let file = files(path).ok_or_else(|| format!("no {path}"))?;
        let names = playlist_names(&file).map_err(|e| format!("{path}: {e:?}"))?;
        let folder = &path[..=path.rfind('/').expect("a path")];
        self.list = names
            .iter()
            .map(|name| format!("{folder}{}.WMA", name.to_uppercase()))
            .collect();
        shuffle(&mut self.list, engine);
        self.cursor = 0;
        Ok(())
    }

    /// The list in its order, and the entry that is played next.
    pub fn list(&self) -> (&[String], usize) {
        (&self.list, self.cursor)
    }

    /// 0x4720d0: the entry at the cursor from its beginning; after the last one comes the first one again.
    pub fn play_next(&mut self, files: &Files) {
        let Some(path) = self.list.get(self.cursor).filter(|_| !self.off).cloned() else {
            return;
        };
        self.cursor = (self.cursor + 1) % self.list.len();
        self.stop();
        if let Some(file) = files(&path) {
            self.playing = self.feed.open(file, level(self.volume), &mut self.out);
        }
    }

    /// Without music: the command line arguments `nomusic` and `nosound`. Volumes and the fade work on (0x4759a0).
    pub fn switch_off(&mut self) {
        self.stop();
        self.off = true;
    }

    /// 0x475910.
    pub fn stop(&mut self) {
        if std::mem::take(&mut self.playing) {
            self.feed.close(&mut self.out);
        }
    }

    /// 0x475930.
    pub fn pause(&mut self) {
        if self.playing {
            self.out.push(Command::Stream(MUSIC, Order::Pause));
        }
    }

    /// 0x475950: goes on where it was.
    pub fn resume(&mut self) {
        if self.playing {
            self.out.push(Command::Stream(MUSIC, Order::Run { wait: 0 }));
        }
    }

    /// 0x4759a0: volume 0..=1, balance included. Heard at once.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
        if self.playing {
            let loudness = Loudness::Level(level(volume));
            self.out.push(Command::Stream(MUSIC, Order::Loudness(loudness)));
        }
    }

    /// 0x4759d0.
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// A track plays or is paused.
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// A notice of the device: a piece has been played.
    pub fn notice(&mut self, id: u32, number: u32) {
        self.feed.notice(id, number);
    }

    /// 0x475990, at the end of each mixer step: decodes on; after the end of a track comes the next one at the same volume.
    pub fn update(&mut self, files: &Files) {
        if self.playing {
            self.feed.fill(&mut self.out);
            if self.feed.is_over() {
                self.play_next(files);
            }
        }
    }

    /// One round of the loop of 0x474330 up to its mixer step: the volume falls by 1 in a second. `None` when the loop is over: it lasts
    /// until the volume is 0 and the announcer is silent. `dt` is the time of the pass before.
    pub fn fade_step(&mut self, dt: f32, speaking: bool) -> Option<()> {
        let fade = self.fade.get_or_insert(Fade {
            before: self.volume,
            now: self.volume,
        });
        if fade.now <= 0.0 && !speaking {
            return None;
        }
        let now = (r(fade.now) - dt).s();
        // The original compares with 1 by the bits: a volume that is no number, out of a damaged save file, becomes 1. With the sign bit it would stay
        // what it is, and the loop would never end; not here.
        let above = now.is_nan() || now > 1.0;
        fade.now = if above { 1.0 } else { now.max(0.0) };
        let now = fade.now;
        self.set_volume(now);
        Some(())
    }

    /// The volume from before the fade, after the music has stopped.
    pub fn end_fade(&mut self) {
        if let Some(fade) = self.fade.take() {
            self.set_volume(fade.before);
        }
    }

    /// The calls since the last time.
    pub fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.out)
    }
}

/// The sound of a movie. The original mixes nothing else while it shows one (0x42ffb0).
#[derive(Debug)]
pub struct MovieSound {
    feed: Feed,
    open: bool,
    /// 0x58d0c4 is 0.
    off: bool,
    out: Vec<Command>,
}

impl Default for MovieSound {
    fn default() -> Self {
        Self {
            feed: Feed::new(MOVIE),
            open: false,
            off: false,
            out: Vec::new(),
        }
    }
}

impl MovieSound {
    /// Starts the sound of a `.wmv` file; nothing for a file without sound.
    pub fn play(&mut self, file: Vec<u8>, volume: impl Into<Real>) {
        self.open = !self.off && self.feed.open(file, level(volume), &mut self.out);
    }

    /// Movies are silent from now on: the command line argument `nosound`.
    pub fn switch_off(&mut self) {
        self.stop();
        self.off = true;
    }

    /// 0x4277a0: volume 0..=1.
    pub fn set_volume(&mut self, volume: impl Into<Real>) {
        if self.open {
            let loudness = Loudness::Level(level(volume));
            self.out.push(Command::Stream(MOVIE, Order::Loudness(loudness)));
        }
    }

    /// Decodes on.
    pub fn update(&mut self) {
        if self.open {
            self.feed.fill(&mut self.out);
        }
    }

    /// Ends it.
    pub fn stop(&mut self) {
        if std::mem::take(&mut self.open) {
            self.feed.close(&mut self.out);
        }
    }

    /// A notice of the device: a piece has been played.
    pub fn notice(&mut self, id: u32, number: u32) {
        self.feed.notice(id, number);
    }

    /// The calls since the last time.
    pub fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.out)
    }
}
