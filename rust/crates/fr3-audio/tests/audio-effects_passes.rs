//! Whole passes of the sound system against the original: `scripts/reference/probes/audio-effects_passes.py` ran the exe's mixer,
//! cars, tyres, ambience, impacts and interface sounds (with the plugin's hooks) on random races and noted every call
//! to a sound buffer. The port gets the same input and must make the same calls, in the same order, and hold the same volumes and frequencies.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use fr3_api::sound::{Balance, CarSound, Listener, RaceSound, SoundEvent, UiSound, WheelSound};
use fr3_audio::original::device::{Command, Device};
use fr3_audio::original::{Files, RaceSetup, Sound, Volumes, remote};
use fr3_base::{Vec3, vec3};

struct Words<'a>(&'a [u8]);

impl Words<'_> {
    fn u(&mut self) -> u32 {
        let (word, rest) = self.0.split_first_chunk::<4>().expect("end of the vectors");
        self.0 = rest;
        u32::from_le_bytes(*word)
    }
    fn i(&mut self) -> i32 {
        self.u() as i32
    }
    fn n(&mut self) -> usize {
        self.u() as usize
    }
    fn on(&mut self) -> bool {
        self.u() != 0
    }
    fn f(&mut self) -> f32 {
        f32::from_bits(self.u())
    }
    fn v(&mut self) -> Vec3 {
        vec3(self.f(), self.f(), self.f())
    }
    fn text(&mut self) -> String {
        (0..self.u()).map(|_| self.u() as u8 as char).collect()
    }
}

fn game_files() -> Files {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    let vfs = fr3_vfs::DirVfs::open(&game).expect("the game's files");
    Arc::new(move |path: &str| fr3_vfs::Vfs::read_unpacked(&vfs, path).ok())
}

const UI: [UiSound; 17] = [
    UiSound::Accept,
    UiSound::Back,
    UiSound::BoostEmpty,
    UiSound::BoostOn,
    UiSound::Clock,
    UiSound::Countdown,
    UiSound::Go,
    UiSound::Horizontal,
    UiSound::Locked,
    UiSound::Negative,
    UiSound::Positive,
    UiSound::RaceIconOn,
    UiSound::Recharge,
    UiSound::Slide,
    UiSound::TimerSlide,
    UiSound::Vertical,
    UiSound::Warning,
];

/// The buffers as the original sees them: turns the port's commands into the calls that reach DirectSound.
#[derive(Default)]
struct Buffers {
    playing: HashMap<u32, bool>,
    looped: HashMap<u32, bool>,
    frequency: HashMap<u32, u32>,
}

impl Buffers {
    fn calls(&mut self, command: &Command) -> Vec<[u32; 3]> {
        let mut calls = Vec::new();
        match *command {
            Command::Play {
                buffer, looped, rewind, ..
            } => {
                if rewind && !self.playing.get(&buffer).is_some_and(|p| *p) {
                    calls.push([0, buffer, 0]);
                }
                if self.frequency.get(&buffer).is_some_and(|&f| f != 0 && f < 1000) {
                    calls.push([1, buffer, 0]);
                    self.frequency.insert(buffer, 0);
                }
                self.playing.insert(buffer, true);
                self.looped.insert(buffer, looped);
                calls.push([2, buffer, u32::from(looped)]);
            }
            Command::Stop(b) => {
                self.playing.insert(b, false);
                calls.push([3, b, 0]);
            }
            Command::Rewind(b) => calls.push([0, b, 0]),
            Command::Volume(b, level) => calls.push([4, b, level as u32]),
            Command::Pan(b, level) => calls.push([5, b, level as u32]),
            Command::Frequency(b, f) => {
                self.frequency.insert(b, f);
                calls.push([1, b, f]);
            }
            // the plugin stops a sounding buffer for the change (P:bc30)
            Command::Reverb(b, on) if self.playing.get(&b).is_some_and(|p| *p) => {
                calls.extend([[3, b, 0], [6, b, u32::from(on)], [2, b, u32::from(self.looped[&b])]]);
            }
            Command::Reverb(b, on) => calls.push([6, b, u32::from(on)]),
            Command::Sample(..) | Command::Buffer(..) | Command::Clear => {}
        }
        calls
    }
}

fn event(w: &mut Words, effects: &mut Option<f32>) -> Option<SoundEvent> {
    Some(match w.u() {
        0 => SoundEvent::Ui(UI[w.n() - 1]),
        1 => SoundEvent::UiLoop(UI[w.n() - 1], w.on()),
        2 => SoundEvent::Place {
            id: w.u() as u8,
            position: w.v(),
            velocity: w.v(),
            volume: w.f(),
        },
        3 => {
            let car = w.u() as u8;
            SoundEvent::Boost {
                car,
                at: w.on().then(|| (w.v(), w.v())),
            }
        }
        4 => SoundEvent::Balance([Balance::Attract, Balance::InGame, Balance::Ui][w.n() - 1]),
        5 => SoundEvent::PauseAll,
        6 => SoundEvent::ResumeAll,
        _ => {
            *effects = Some(w.f());
            return None;
        }
    })
}

fn car(w: &mut Words, car: usize, record: u16) -> CarSound {
    let mut c = CarSound {
        car: car as u8,
        record,
        control: w.i(),
        visible: w.on(),
        ..CarSound::default()
    };
    (c.position, c.velocity) = (w.v(), w.v());
    (c.rpm, c.speed, c.top_speed) = (w.f(), w.f(), w.f());
    c.gear = w.i() as i8;
    (c.load, c.throttle, c.brake, c.handbrake) = (w.f(), w.f(), w.f(), w.f());
    (c.axle_rpm, c.axle_speed, c.turbo, c.slipstream) = (w.f(), w.f(), [w.f(), w.f()], w.f());
    c.wheels = std::array::from_fn(|_| WheelSound {
        grounded: w.on(),
        surface: w.u() as u8,
        slip: w.f(),
        slip_angle: w.f(),
        offset: w.v(),
    });
    c.u = w.f();
    c
}

/// Number of the calls that were compared.
fn replay(file: &[u8]) -> usize {
    let mut w = Words(file);
    let (name, track) = (w.text(), w.text());
    let (humans, mode) = (w.n(), w.i());
    let count = w.n();
    let cars: Vec<(u16, bool)> = (0..count).map(|_| (w.u() as u16, w.on())).collect();
    let count = w.n();
    let animated: Vec<i32> = (0..count).map(|_| w.i()).collect();

    let mut sound = Sound::remote(game_files()).unwrap();
    sound
        .load_race(RaceSetup {
            track: &track,
            cars: &cars,
            humans,
            mode,
            animated: &animated,
        })
        .unwrap();
    sound.take_message();

    let channels = w.n();
    let loaded: Vec<_> = sound.mixer().states().collect();
    assert_eq!(loaded.len(), channels, "{name}: number of channels");
    // number of a buffer in the vectors
    let number: HashMap<u32, u32> = loaded.iter().zip(0..).map(|(&(buffer, ..), i)| (buffer, i)).collect();
    for (i, (_, state, _, frequency)) in loaded.iter().enumerate() {
        let (sample, kind) = (w.text(), w.u());
        assert_eq!(
            (*state as u32, *frequency),
            (w.u(), w.i()),
            "{name}: channel {i} {sample} of type {kind} after loading"
        );
    }

    let mut buffers = Buffers::default();
    let mut states: Vec<[u32; 3]> = vec![[u32::MAX; 3]; channels];
    let mut compared = 0;
    // the vectors begin with the balance of the race and volume 0.7
    let mut first = vec![SoundEvent::Balance(Balance::InGame)];
    let silent = Volumes {
        race_music: 0.0,
        menu_music: 0.0,
        effects: 0.0,
        speech: 0.0,
    };
    sound.set_volumes(Volumes { effects: 0.7, ..silent });
    for pass in 0..w.u() {
        let ended: Vec<u32> = (0..w.u()).flat_map(|_| [w.u(), w.u()]).collect();
        for buffer in ended.iter().step_by(2) {
            buffers.playing.insert(loaded[*buffer as usize].0, false);
        }
        let ended: Vec<u32> = ended
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[b, start]| [loaded[b as usize].0, start])
            .collect();
        sound.receive_ended(&ended.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>());
        let mut effects = None;
        let mut events = std::mem::take(&mut first);
        for _ in 0..w.u() {
            events.extend(event(&mut w, &mut effects));
        }
        let (mode, race_state) = (w.i(), w.i());
        let race = RaceSound {
            mode,
            race_state,
            cars: cars
                .iter()
                .enumerate()
                .map(|(i, (record, _))| car(&mut w, i, *record))
                .collect(),
            listeners: (0..humans)
                .map(|_| {
                    let mut l = Listener {
                        car: w.u() as u8,
                        trackside: w.on(),
                        ..Listener::default()
                    };
                    (l.camera.right, l.camera.up, l.camera.forward, l.camera.pos) = (w.v(), w.v(), w.v(), w.v());
                    l.velocity = w.v();
                    l
                })
                .collect(),
            animated: animated.iter().map(|_| w.v()).collect(),
            tick_dt: 0.0166,
        };
        sound.pass(&events, Some(&race), false, 0.0166);
        if let Some(effects) = effects {
            sound.set_volumes(Volumes { effects, ..silent });
        }

        let message = sound.take_message();
        let mut bytes = &message[..];
        let mut calls = Vec::new();
        while !bytes.is_empty() {
            let new = buffers.calls(&remote::read(&mut bytes).unwrap());
            calls.extend(new.into_iter().map(|[op, buffer, value]| [op, number[&buffer], value]));
        }
        let want: Vec<[u32; 3]> = (0..w.u()).map(|_| [w.u(), w.u(), w.u()]).collect();
        for (i, (got, want)) in calls.iter().zip(&want).enumerate() {
            assert_eq!(got, want, "{name}: pass {pass}, call {i} (operation, channel, value)");
        }
        assert_eq!(
            calls.len(),
            want.len(),
            "{name}: pass {pass}, number of calls, {events:?}, {:?}",
            (&calls[calls.len() - 6..], &want[want.len() - 6..], number.len())
        );
        compared += want.len();
        for _ in 0..w.u() {
            let channel = w.n();
            states[channel] = [w.u(), w.u(), w.u()];
        }
        for (i, ((_, state, volume, frequency), want)) in sound.mixer().states().zip(&states).enumerate() {
            let got = [state as u32, volume.to_bits(), frequency as u32];
            assert_eq!(
                &got, want,
                "{name}: pass {pass}, channel {i} (state, volume {volume}, frequency)"
            );
        }
    }
    assert!(w.0.is_empty());
    println!("{name}: {channels} channels, {compared} calls equal");
    compared
}

#[test]
fn every_call_to_a_buffer_is_the_original_s() {
    let files = [
        &include_bytes!("data/audio-effects_one.bin")[..],
        &include_bytes!("data/audio-effects_two.bin")[..],
        &include_bytes!("data/audio-effects_zones.bin")[..],
    ];
    let compared: usize = files.into_iter().map(replay).sum();
    assert!(compared > 10_000, "{compared}");
}

#[test]
fn every_track_and_every_car_can_be_loaded() {
    let files = game_files();
    let tracks = fr3_formats::data::tracks::tracks(&*files).unwrap();
    let cars = fr3_formats::data::cars::Databases::load(&*files).unwrap().cars.len();
    let mut sound = Sound::remote(files.clone()).unwrap();
    let ambience: Vec<_> = tracks
        .iter()
        .map(|t| fr3_formats::data::sounds::Ambience::load(&*files, t).unwrap())
        .collect();
    let quiet = &tracks[ambience.iter().position(|a| a.sounds.is_empty()).unwrap()];
    for (i, (track, ambience)) in tracks.iter().zip(&ambience).enumerate() {
        // six other cars each time, the player last
        let field: Vec<(u16, bool)> = (0..6).map(|k| (((6 * i + k) % cars) as u16, k == 5)).collect();
        let mut channels = |track: &str| {
            let setup = RaceSetup {
                track,
                cars: &field,
                humans: 1,
                mode: 1,
                animated: &[],
            };
            sound.load_race(setup).unwrap_or_else(|e| panic!("{track}: {e}"));
            sound.take_message();
            sound.mixer().states().count()
        };
        // 17 interface sounds, 10 rolling sounds a car, 4 skids, 32 voices of 16 other samples, 4 to 8 engine layers a car
        let cars = channels(&quiet.name);
        assert!(
            (113 + 24..=113 + 48).contains(&cars),
            "{cars} channels without ambience"
        );
        assert_eq!(
            channels(&track.name) - cars,
            ambience.sounds.len(),
            "{}: ambience",
            track.name
        );
    }
    assert!(6 * tracks.len() >= cars);
    // SND_TRKS.DAT names 46, but TRACKS.DAT has no OVAL1R and OVAL2R
    assert_eq!(ambience.iter().filter(|a| !a.sounds.is_empty()).count(), 44);
    sound.unload_race().unwrap();
    assert_eq!(sound.mixer().states().count(), 17);
}

#[test]
fn a_device_hears_what_was_sent_to_it() {
    let device = Arc::new(Mutex::new(Device::new(48_000)));
    let mut local = Sound::with_device(game_files(), device).unwrap();
    let mut far = Sound::remote(game_files()).unwrap();
    let mut other = Device::new(48_000);
    let mut out = [vec![0.0; 1600], vec![0.0; 1600]];
    let mut peak = 0.0f32;
    let mut heard = 0;
    for pass in 0..200 {
        let events: &[SoundEvent] = if pass == 3 {
            &[SoundEvent::Ui(UiSound::Accept)]
        } else {
            &[]
        };
        let mut ended = Vec::new();
        other.take_ended(&mut ended);
        far.receive_ended(
            &ended
                .iter()
                .flat_map(|(a, b)| [a.to_le_bytes(), b.to_le_bytes()].concat())
                .collect::<Vec<_>>(),
        );
        for sound in [&mut local, &mut far] {
            sound.pass(events, None, false, 1.0 / 60.0);
        }
        let message = far.take_message();
        let mut bytes = &message[..];
        while !bytes.is_empty() {
            other.run(remote::read(&mut bytes).unwrap());
        }
        local.render(&mut out[0]);
        other.render(&mut out[1]);
        assert_eq!(out[0], out[1], "pass {pass}");
        peak = out[0].iter().fold(peak, |p, x| p.max(x.abs()));
        heard += usize::from(out[0].iter().any(|x| *x != 0.0));
    }
    // ACCEPT lasts 1.008 s: 60.5 passes of 1/60 s
    assert!((60..=62).contains(&heard), "{heard}");
    assert!(peak > 0.1);
    assert_eq!(
        local.mixer().states().next().unwrap().1 as u32,
        2,
        "the one-shot has ended"
    );
}
