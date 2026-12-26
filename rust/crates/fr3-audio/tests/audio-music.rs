//! Music and announcer against the original: its own functions run in the emulator, with every call that reaches DirectShow and DirectMusic
//! written down (`scripts/reference/probes/audio-music_vectors.py`), and the parts of Windows that play a line
//! (`audio-music_windows.py`).

mod common;

use std::sync::{Arc, Mutex};

use fr3_api::sound::{Balance, Music, SoundEvent, Speech};
use fr3_audio::original::device::{Command, Device};
use fr3_audio::original::music::{List, shuffle};
use fr3_audio::original::speech::{Wave, factors, master_level};
use fr3_audio::original::stream::{self, Loudness, Order};
use fr3_audio::original::{Files, Off, RaceSetup, Sound, Volumes, remote};
use fr3_base::rng::Lcg;
use serde_json::{Value, json};

const CALLS: &str = include_str!("data/audio-music_calls.json");
const WINDOWS: &str = include_str!("data/audio-music_windows.json");
const ENDS: &str = include_str!("data/audio-music_ends.json");

/// The menus' sound with a device elsewhere, and the tracks that it has opened since the last look. All tracks are the first second of one,
/// so that their end comes soon.
fn silent_sound() -> (Sound, Arc<Mutex<Vec<String>>>) {
    let tracks = Arc::new(Mutex::new(Vec::new()));
    let (files, log) = (common::game_files(), tracks.clone());
    let mut track = files("SND/MUSIC/FRONTEND/BL_MENU1.WMA").unwrap();
    track.truncate(30_000);
    let files: Files = Arc::new(move |path| {
        if path.ends_with(".WMA") {
            log.lock().unwrap().push(path.to_owned());
            return Some(track.clone());
        }
        files(path)
    });
    (Sound::remote(files).unwrap(), tracks)
}

fn commands(sound: &mut Sound) -> Vec<Command> {
    let message = sound.take_message();
    let mut bytes = &message[..];
    std::iter::from_fn(|| (!bytes.is_empty()).then(|| remote::read(&mut bytes).unwrap())).collect()
}

fn float(v: &Value) -> f32 {
    f32::from_bits(v.as_u64().unwrap() as u32)
}

fn speech(line: &Value, in_race: bool, force: bool) -> SoundEvent {
    let line = Speech(line.as_u64().unwrap() as u16);
    SoundEvent::Speech { line, in_race, force }
}

/// What plays, in the original (from its calls) and in the port (from its commands).
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    /// File, and whether it runs or is paused.
    track: Option<(String, bool)>,
    /// Level of the music while a track plays.
    level: i64,
    line: Option<String>,
    /// Tracks and lines that were started by the last step.
    started: Vec<String>,
}

impl State {
    fn original(&mut self, calls: &Value) {
        self.started.clear();
        for call in calls.as_array().unwrap() {
            let text = || call[1].as_str().unwrap().to_owned();
            match call[0].as_str().unwrap() {
                "play" => {
                    self.track = Some((text(), true));
                    self.level = call[2].as_i64().unwrap();
                    self.started.push(text());
                }
                "stop" => self.track = None,
                "pause" => self.run(false),
                "resume" => self.run(true),
                "level" => self.level = call[1].as_i64().unwrap(),
                "say" => {
                    self.line = Some(text());
                    self.started.push(text());
                }
                "quiet" => self.line = None,
                "effects" | "master" => {}
                other => panic!("{other}"),
            }
        }
    }

    fn run(&mut self, on: bool) {
        if let Some((_, running)) = &mut self.track {
            *running = on;
        }
    }

    /// Returns the numbers of the pieces of music that the device got.
    fn port(&mut self, commands: Vec<Command>, tracks: &Mutex<Vec<String>>, line: Option<String>) -> Vec<(u32, u32)> {
        self.started.clear();
        let mut pieces = Vec::new();
        for command in commands {
            let Command::Stream(stream, order) = command else {
                continue;
            };
            match (stream, order) {
                (0, Order::Open { loudness, .. }) => {
                    let file = tracks.lock().unwrap().remove(0);
                    self.track = Some((file.clone(), false));
                    self.started.push(file);
                    let Loudness::Level(level) = loudness else { panic!() };
                    self.level = level.into();
                }
                (0, Order::Loudness(Loudness::Level(level))) => self.level = level.into(),
                (0, Order::Data { number, .. }) => pieces.push((stream::FIRST, number)),
                (0, Order::Run { wait: 0 }) => self.run(true),
                (0, Order::Pause) => self.run(false),
                (0, Order::Stop { .. }) => self.track = None,
                (_, Order::Open { .. }) => {
                    self.line = line.clone();
                    self.started.extend(line.clone());
                }
                (_, Order::Stop { .. }) => self.line = None,
                (_, Order::Data { .. } | Order::Run { .. } | Order::Loudness(Loudness::Voice(_))) => {}
                other => panic!("{other:?}"),
            }
        }
        pieces
    }
}

/// The vectors that are kept, and more of them: `AUDIO_MUSIC_CALLS` and `AUDIO_MUSIC_WINDOWS` are lists of files of the probes, separated
/// by `:`.
fn vectors(kept: &str, more: &str) -> Vec<Value> {
    let more = std::env::var(more).unwrap_or_default();
    let more = more.split(':').filter(|file| !file.is_empty());
    std::iter::once(kept.to_owned())
        .chain(more.map(|file| std::fs::read_to_string(file).unwrap()))
        .map(|text| serde_json::from_str(&text).unwrap())
        .collect()
}

#[test]
fn random_calls_have_the_original_s_effect() {
    let compared: usize = vectors(CALLS, "AUDIO_MUSIC_CALLS").iter().map(replay).sum();
    assert!(compared > 1500, "{compared}");
}

fn replay(vectors: &Value) -> usize {
    let mut compared = 0;
    for sequence in vectors["calls"].as_array().unwrap() {
        let (mut sound, tracks) = silent_sound();
        sound.set_language(0).unwrap();
        let (mut original, mut port) = (State::default(), State::default());
        let (mut split, mut pieces) = (false, Vec::<(u32, u32)>::new());
        for (i, vector) in sequence.as_array().unwrap().iter().enumerate() {
            let op = &vector[0];
            let volumes = |v: &Value| Volumes {
                race_music: float(&v[0]),
                menu_music: float(&v[1]),
                effects: float(&v[2]),
                speech: float(&v[3]),
            };
            let mut events = Vec::new();
            let mut replay = false;
            let mut line = None;
            match op[0].as_str().unwrap() {
                kind @ ("menu" | "race") => {
                    let mut engine = Lcg(op[1].as_u64().unwrap() as u32);
                    let list = if kind == "menu" { List::Menu } else { List::Race };
                    sound.load_music(list, &mut engine).unwrap();
                    assert_eq!(json!(engine.0), op[3]);
                }
                "music_menu" => events.push(SoundEvent::Music(Music::Menu)),
                "music_race" => events.push(SoundEvent::Music(Music::Race)),
                "stop" => events.push(SoundEvent::Music(Music::None)),
                "pause" => events.push(SoundEvent::MusicPause),
                "resume" => events.push(SoundEvent::MusicResume),
                "end" => {
                    // the device plays everything it has got until the next track is there
                    while tracks.lock().unwrap().is_empty() {
                        for (stream, number) in std::mem::take(&mut pieces) {
                            sound.receive_ended(&[stream.to_le_bytes(), number.to_le_bytes()].concat());
                        }
                        sound.mix(0.0);
                        if tracks.lock().unwrap().is_empty() {
                            pieces = port.port(commands(&mut sound), &tracks, None);
                        }
                    }
                }
                "say" => {
                    line = op[1].as_u64();
                    events.push(speech(&op[1], false, false));
                }
                "say_race" => {
                    line = op[1].as_u64();
                    if split != (op[4] == 1) {
                        split = !split;
                        let race = RaceSetup {
                            track: "JAPBF",
                            cars: &[],
                            humans: 1 + usize::from(split),
                            mode: 1,
                            animated: &[],
                        };
                        sound.load_race(race).unwrap();
                    }
                    replay = op[3] == 1;
                    events.push(speech(&op[1], true, op[2] == 1));
                }
                "quiet" => events.push(SoundEvent::SpeechStop),
                "welcome" => {
                    line = Some(0x56);
                    events.push(speech(&json!(0x56), false, false));
                }
                "profile" => sound.set_volumes(volumes(&op[1])),
                "apply" => sound.apply_volumes(volumes(&op[1]), op[2] == 1),
                "none" => sound.clear_profile(),
                "bar_effects" => sound.set_effects_volume(float(&op[1])),
                "bar_menu" => sound.set_menu_music_volume(float(&op[1])),
                "mode" => {
                    let modes = [Balance::Attract, Balance::InGame, Balance::Ui];
                    events.push(SoundEvent::Balance(modes[op[1].as_u64().unwrap() as usize - 1]));
                }
                other => panic!("{other}"),
            }
            sound.events(&events, replay);
            let line = line.map(|id| sound.speech().path(id as u16).unwrap());
            pieces.extend(port.port(commands(&mut sound), &tracks, line));
            original.original(&vector[1]);
            for state in [&mut original, &mut port] {
                if state.track.is_none() {
                    state.level = 0;
                }
            }
            assert_eq!(port, original, "step {i}: {vector}");
            assert_eq!(json!(sound.music().list().1), vector[2], "step {i}: {vector}");
            assert_eq!(json!(sound.music().volume().to_bits()), vector[3], "step {i}: {vector}");
            assert_eq!(
                json!(sound.speech().volume().to_bits()),
                vector[4],
                "step {i}: {vector}"
            );
            for call in vector[1].as_array().unwrap() {
                match call[0].as_str().unwrap() {
                    "master" => assert_eq!(json!(master_level(sound.speech().volume())), call[1]),
                    "effects" => assert_eq!(json!(sound.mixer().master.to_bits()), call[1]),
                    _ => {}
                }
            }
            compared += 1;
        }
    }
    compared
}

#[test]
fn lists_have_the_original_s_order() {
    let vectors: Value = serde_json::from_str(CALLS).unwrap();
    let mut compared = 0;
    for vector in vectors["calls"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s.as_array().unwrap())
    {
        let op = &vector[0];
        if op[0] == "menu" || op[0] == "race" {
            let order = op[2].as_array().unwrap();
            let mut list: Vec<_> = (0..order.len()).collect();
            shuffle(&mut list, &mut Lcg(op[1].as_u64().unwrap() as u32));
            assert_eq!(json!(list), op[2]);
            assert_eq!(list.len(), if op[0] == "menu" { 18 } else { 41 });
            compared += 1;
        }
    }
    assert!(compared > 100, "{compared}");
}

#[test]
fn fades_fall_and_wait_like_the_original() {
    let vectors = vectors(CALLS, "AUDIO_MUSIC_CALLS");
    for fade in vectors.iter().flat_map(|v| v["fades"].as_array().unwrap()) {
        let mut music = fr3_audio::original::music::Music::default();
        music.set_volume(float(&fade["start"]));
        let (mut volumes, mut pass) = (Vec::new(), 0);
        while music
            .fade_step(
                float(&fade["times"][pass]),
                (pass as u64) < fade["rounds"].as_u64().unwrap(),
            )
            .is_some()
        {
            volumes.push(music.volume().to_bits());
            pass += 1;
        }
        volumes.push(music.volume().to_bits());
        assert_eq!(json!(volumes), fade["volumes"]);
        music.end_fade();
        assert_eq!(json!(music.volume().to_bits()), fade["after"]);
    }
}

#[test]
fn a_fade_waits_for_the_line_and_restores_the_volume() {
    let (mut sound, _) = silent_sound();
    sound.set_language(0).unwrap();
    // LET'S RACE, 1.13 s
    sound.events(&[speech(&json!(0xca), false, false)], false);
    let mut passes = 0;
    // it is not heard at once, but a menu needs longer than that to close
    for _ in 0..10 {
        assert!(!sound.is_speaking() || passes > 5);
        sound.mix(0.0166);
        passes += 1;
    }
    let before = sound.music().volume();
    while !sound.fade_out(0.0166, 0.0166) {
        passes += 1;
    }
    assert_eq!(sound.music().volume(), before);
    let seconds = passes as f32 * 0.0166;
    assert!((1.25..1.29).contains(&seconds), "{seconds}");
}

/// 0x474330 compares the volume with 1 by its bits: one that is no number, out of a damaged save file, falls from 1.
#[test]
fn a_volume_that_is_no_number_fades_too() {
    for nan in [f32::from_bits(0x7fff_ffff), f32::from_bits(0xffff_ffff)] {
        let (mut sound, _) = silent_sound();
        sound.set_volumes(fr3_audio::original::Volumes {
            menu_music: nan,
            race_music: 0.7,
            effects: 0.7,
            speech: 0.7,
        });
        assert!(sound.music().volume().is_nan());
        let mut passes = 0;
        while !sound.fade_out(0.0166, 0.0166) {
            passes += 1;
            assert!(passes < 100);
        }
        // one that makes it 1, then 1 / 0.0166
        assert_eq!(passes, 62);
    }
}

/// Milliseconds from the call to the start of the line and to the end of the one before.
fn waits(sound: &mut Sound) -> (Option<u32>, Option<u32>) {
    let (mut start, mut stop) = (None, None);
    for command in commands(sound) {
        match command {
            Command::Stream(_, Order::Run { wait }) => start = Some(wait),
            Command::Stream(_, Order::Stop { wait }) => stop = Some(wait),
            _ => {}
        }
    }
    (start, stop)
}

/// The times of dmime.dll: `Stop` ends what plays at `GetLatency`, and `ResetAllControllers` then moves that by 60 ms. The original stops
/// once before each line and once more when it cuts one off.
#[test]
fn a_line_that_cuts_off_another_one_starts_later() {
    let (mut sound, _) = silent_sound();
    sound.set_language(0).unwrap();
    commands(&mut sound);
    let say = |sound: &mut Sound| sound.events(&[speech(&json!(0xca), false, false)], false);
    let quiet = |sound: &mut Sound| sound.events(&[SoundEvent::SpeechStop], false);
    // before the first line there is nothing to stop
    quiet(&mut sound);
    say(&mut sound);
    assert_eq!(waits(&mut sound), (Some(129), None));
    // 0.1 s later it is not heard yet, so it is stopped only once
    sound.mix(0.1);
    say(&mut sound);
    assert_eq!(waits(&mut sound), (Some(129), Some(69)));
    // it would start in 79 ms, which is later than what DirectMusic can still change: it ends when it starts, so nothing of it is heard
    sound.mix(0.05);
    say(&mut sound);
    assert_eq!(waits(&mut sound), (Some(139), Some(0)));
    sound.mix(0.5);
    assert!(sound.is_speaking());
    say(&mut sound);
    assert_eq!(waits(&mut sound), (Some(189), Some(69)));
    assert!(!sound.is_speaking());
    // right after it another one: everything waits for the last stop, and the first one is not heard
    say(&mut sound);
    assert_eq!(waits(&mut sound), (Some(249), Some(0)));
    // later nothing is left of that, not even of the stop at the end of the line; a stop of its own counts like the others
    sound.mix(2.0);
    sound.mix(1.0);
    quiet(&mut sound);
    say(&mut sound);
    assert_eq!(waits(&mut sound), (Some(189), None));
}

/// A line that ends by itself lets the game stop everything once more, a moment later: the next one starts 60 ms later, or is not heard at all. The game's code
/// and the message queue of dmime.dll, run by `scripts/reference/probes/audio-music_ends.py`.
#[test]
fn the_end_of_a_line_stops_the_next_one() {
    let (mut swallowed, mut late) = (0, 0);
    for sequence in vectors(ENDS, "AUDIO_MUSIC_ENDS")
        .iter()
        .flat_map(|v| v.as_array().unwrap())
    {
        let (mut sound, _) = silent_sound();
        sound.set_language(0).unwrap();
        commands(&mut sound);
        for (i, step) in sequence.as_array().unwrap().iter().enumerate() {
            match step[0].as_str().unwrap() {
                "wait" => sound.mix((step[1].as_f64().unwrap() / 1000.0) as f32),
                "say" => sound.events(&[speech(&step[1], false, false)], false),
                _ => sound.events(&[SoundEvent::SpeechStop], false),
            }
            let (mut start, mut stop) = (None, None);
            for call in step[2].as_array().unwrap() {
                match call[0].as_str().unwrap() {
                    // stopped where it starts: not heard
                    "stop" => stop = Some(call[1].as_f64().map_or(0, |ms| ms as u32)),
                    _ => start = Some(call[1].as_f64().unwrap() as u32),
                }
            }
            assert_eq!(waits(&mut sound), (start, stop), "step {i}: {step}");
            assert_eq!(sound.is_speaking(), step[3] == 1, "step {i}: {step}");
            swallowed += usize::from(step[0] == "wait" && stop == Some(0));
            late += usize::from(start.is_some_and(|ms| ms > 129));
        }
    }
    assert!(swallowed >= 10 && late > 100, "{swallowed}, {late}");
}

#[test]
fn the_command_line_switches_sound_off() {
    let speak = [
        speech(&json!(0xca), false, false),
        SoundEvent::Music(Music::Race),
        SoundEvent::Ui(fr3_api::sound::UiSound::Accept),
    ];
    let heard = |what: Option<Off>| {
        let (mut sound, _) = silent_sound();
        what.into_iter().for_each(|what| sound.switch_off(what));
        commands(&mut sound);
        sound.set_language(0).unwrap();
        sound.load_music(List::Race, &mut Lcg(1)).unwrap();
        sound.events(&speak, false);
        sound.mix(0.2);
        let speaking = sound.is_speaking();
        sound.play_movie(common::game_files()("ANIMS/UI/COMP.WMV").unwrap(), 1.0);
        let commands = commands(&mut sound);
        let stream = |id: std::ops::Range<u32>| {
            commands
                .iter()
                .any(|c| matches!(c, Command::Stream(i, Order::Run { .. }) if id.contains(i)))
        };
        let effect = commands.iter().any(|c| matches!(c, Command::Play { .. }));
        // the volume, and with it the fade, is the same without music
        assert_eq!(sound.music().volume(), 0.799_999_95);
        assert_eq!(speaking, stream(2..6));
        [stream(0..1), stream(1..2), speaking, effect]
    };
    assert_eq!(heard(None), [true; 4]);
    assert_eq!(heard(Some(Off::Music)), [false, true, true, true]);
    assert_eq!(heard(Some(Off::Everything)), [false; 4]);
}

#[test]
fn every_line_has_the_original_s_file_and_length() {
    let vectors: Value = serde_json::from_str(CALLS).unwrap();
    let files = common::game_files();
    let lines = &vectors["lines"];
    let mut lengths = 0;
    for language in 0..7 {
        let mut speech = fr3_audio::original::speech::Speech::default();
        speech.load(&files, language).unwrap();
        let folder = lines["files"][language.to_string()].as_str().unwrap();
        let named = lines["files"][folder].as_array().unwrap();
        assert_eq!(named.len(), 0xe1);
        for (line, path) in (1..).zip(named) {
            assert_eq!(speech.path(line).as_deref(), path.as_str(), "{language} {line}");
        }
    }
    for (path, ticks) in lines["lengths"].as_object().unwrap() {
        let file = files(path).unwrap();
        let line = fr3_audio::original::speech::prepare(&file).unwrap();
        assert_eq!(line.length * 1536.0, ticks.as_f64().unwrap(), "{path}");
        lengths += 1;
    }
    assert!(lengths > 330, "{lengths}");
}

#[test]
fn lines_are_decoded_and_mixed_as_windows_does() {
    vectors(WINDOWS, "AUDIO_MUSIC_WINDOWS").iter().for_each(windows);
}

fn windows(vectors: &Value) {
    let files = common::game_files();
    let pcm = |name: &Value| {
        let file = files(&format!("SND/SPEECH/{}.WAV", name.as_str().unwrap())).unwrap();
        Wave::parse(&file).unwrap().decode().unwrap()
    };
    for (name, crc) in vectors["decoded"].as_object().unwrap() {
        let bytes: Vec<u8> = pcm(&json!(name)).iter().flat_map(|x| x.to_le_bytes()).collect();
        assert_eq!(json!(crc32(&bytes)), *crc, "{name}");
    }
    for voice in vectors["voices"].as_array().unwrap() {
        let master = voice["master"].as_i64().unwrap() as i32;
        let start = voice["start"].as_u64().unwrap() as usize;
        let half: Vec<i16> = pcm(&voice["file"])[start..].iter().copied().step_by(2).collect();
        let mut device = Device::new(22_050);
        let orders = [
            Order::Open {
                rate: 22_050,
                loudness: Loudness::Voice(factors(master)),
            },
            Order::Data {
                number: 0,
                channels: 1,
                pcm: Arc::new(half),
            },
            Order::Run { wait: 0 },
        ];
        orders
            .into_iter()
            .for_each(|order| device.run(Command::Stream(2, order)));
        // the rate converter is two frames behind
        let mut out = vec![0.0; 604];
        device.render(&mut out);
        let frames: Vec<i32> = out[4..].iter().map(|x| (x * 32768.0) as i32).collect();
        assert_eq!(json!(frames), voice["frames"], "{} at {master}", voice["file"]);
    }
    for (master, gains) in vectors["gains"].as_object().unwrap() {
        assert_eq!(json!(factors(master.parse().unwrap())), *gains, "{master}");
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, &b| {
        (0..8).fold(crc ^ u32::from(b), |c, _| {
            (c >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(c & 1))
        })
    })
}

#[test]
fn a_movie_sounds_as_long_as_its_pieces() {
    let files = common::game_files();
    let device = Arc::new(Mutex::new(Device::new(44_100)));
    let mut sound = Sound::with_device(files.clone(), device.clone()).unwrap();
    sound.play_movie(files("ANIMS/UI/COMP.WMV").unwrap(), 1.0);
    let mut whole = fr3_video::Sound::open(files("ANIMS/UI/COMP.WMV").unwrap()).unwrap();
    let mut expected = Vec::new();
    while let Some(piece) = whole.next_samples().unwrap() {
        expected.extend(piece.samples);
    }
    let mut heard = vec![0.0; expected.len() + 4];
    for frames in heard.chunks_mut(2 * 735) {
        sound.movie_pass(None, 1.0 / 60.0);
        device.lock().unwrap().render(frames);
    }
    assert_eq!(heard[4..], expected);
    let mut rest = vec![0.0; 2000];
    device.lock().unwrap().render(&mut rest);
    assert!(rest.iter().all(|x| *x == 0.0));
}

#[test]
fn a_device_plays_track_after_track_and_a_line_after_its_delay() {
    let files = common::game_files();
    let mut track = files("SND/MUSIC/FRONTEND/BL_MENU1.WMA").unwrap();
    track.truncate(60_000);
    let mut decoded = fr3_video::Sound::open(track.clone()).unwrap();
    let (rate, mut frames) = (decoded.rate() as usize, 0);
    while let Ok(Some(piece)) = decoded.next_samples() {
        frames += piece.samples.len() / 2;
    }
    let short: Files = Arc::new(move |path| match path.ends_with(".WMA") {
        true => Some(track.clone()),
        false => files(path),
    });
    let device = Arc::new(Mutex::new(Device::new(44_100)));
    let mut sound = Sound::with_device(short, device.clone()).unwrap();
    let pass = |sound: &mut Sound| {
        sound.mix(0.01);
        let mut out = vec![0.0; 882];
        device.lock().unwrap().render(&mut out);
        out
    };
    sound.set_language(0).unwrap();
    let volumes = Volumes {
        race_music: 0.7,
        menu_music: 0.7,
        effects: 0.7,
        speech: 0.7,
    };
    sound.set_volumes(volumes);
    sound.apply_volumes(volumes, false);

    // RS01 is loud from its first ms on
    sound.events(&[speech(&json!(0x68), false, false)], false);
    let heard: Vec<bool> = (0..90)
        .map(|_| pass(&mut sound).iter().any(|x| x.abs() > 1e-3))
        .collect();
    let first = heard.iter().position(|h| *h).unwrap();
    assert!((13..=14).contains(&first), "{first}");
    assert!(!sound.is_speaking() && !heard[89]);

    sound.load_music(List::Menu, &mut Lcg(1)).unwrap();
    sound.events(&[SoundEvent::Music(Music::Menu)], false);
    assert_eq!(sound.music().list().1, 1);
    let mut passes = 0;
    while sound.music().list().1 < 4 {
        pass(&mut sound);
        passes += 1;
    }
    // a pass or two between two tracks
    let expected = 3 * frames * 100 / rate;
    assert!((expected..expected + 9).contains(&passes), "{passes} {expected}");
    // paused it is silent
    sound.events(&[SoundEvent::MusicPause], false);
    assert!(pass(&mut sound).iter().all(|x| *x == 0.0));
    assert!(sound.music().is_playing());
}

/// Music, a line that cuts off another one, a pause and a movie sound the same in the browser's worklet, to which the calls go as bytes.
#[test]
fn a_remote_device_plays_the_same() {
    let files = common::game_files();
    let device = Arc::new(Mutex::new(Device::new(48_000)));
    let mut near = Sound::with_device(files.clone(), device.clone()).unwrap();
    let mut far = Sound::remote(files.clone()).unwrap();
    let mut remote_device = Device::new(48_000);
    let mut loud = 0;
    for pass in 0..200 {
        for sound in [&mut near, &mut far] {
            match pass {
                0 => {
                    sound.set_language(3).unwrap();
                    sound.load_music(List::Race, &mut Lcg(9)).unwrap();
                    sound.events(&[SoundEvent::Music(Music::Race)], false);
                }
                20 | 50 => sound.events(&[speech(&json!(0xad), false, false)], false),
                70 => sound.events(&[SoundEvent::MusicPause], false),
                90 => sound.events(&[SoundEvent::MusicResume], false),
                120 => sound.events(&[SoundEvent::SpeechStop, SoundEvent::Music(Music::None)], false),
                130 => sound.play_movie(files("ANIMS/UI/ROUND.WMV").unwrap(), 0.7),
                180 => sound.stop_movie(),
                _ => {}
            }
            if pass > 130 {
                sound.movie_pass(Some(0.7), 0.0166);
            } else {
                sound.mix(0.0166);
            }
        }
        for command in commands(&mut far) {
            remote_device.run(command);
        }
        let (mut a, mut b) = (vec![0.0; 1600], vec![0.0; 1600]);
        device.lock().unwrap().render(&mut a);
        remote_device.render(&mut b);
        assert_eq!(a, b, "{pass}");
        loud += usize::from(a.iter().any(|x| x.abs() > 1e-3));
        let mut ended = Vec::new();
        remote_device.take_ended(&mut ended);
        let bytes: Vec<u8> = ended
            .iter()
            .flat_map(|e| [e.0.to_le_bytes(), e.1.to_le_bytes()].concat())
            .collect();
        far.receive_ended(&bytes);
    }
    assert!((140..190).contains(&loud), "{loud}");
}
