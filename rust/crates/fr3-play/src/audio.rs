//! The race's sound: `fr3-audio`'s engine fed as `FordRacing3App.stepRace` feeds the TypeScript `AudioEngine` (the
//! player's revs, load, speed, tyre slip and surface every frame, and the countdown, gear change, boost and impact
//! one-shots), playing through a device natively or WebAudio in the browser, or rendered offline for captures.

use std::sync::{Arc, Mutex};

use fr3_audio::bank::{load_engine_bank, load_engine_sounds, load_shared_audio};
use fr3_audio::{AudioEngine, DrivingAudioState, MenuSound, countdown_step_sound, surface_to_tyre_surface};
use fr3_formats::databases::{Database, EngineSoundRecord};
use fr3_physics::race::RacePhase;
use fr3_physics::track::Track;
use fr3_vfs::Vfs;

use crate::game::Game;
use crate::session::SessionEvent;

pub type SharedEngine = Arc<Mutex<AudioEngine>>;

pub struct GameAudio {
    engine: SharedEngine,
    output: Option<fr3_audio::AudioOutput>,
    sounds: Option<Database<EngineSoundRecord>>,
    shared_loaded: bool,
    /// The car whose engine bank is loaded.
    bank_car: Option<String>,
    sample_rate: u32,
    /// Every race frame's state and one-shots, when recording (`fr3-play capture --audio-script`).
    pub log: Option<Vec<(DrivingAudioState, Vec<SessionEvent>)>>,
    /// No device and nobody rendering: nothing is loaded or played, since voices only finish (and are freed) as the
    /// engine renders.
    disabled: bool,
}

impl GameAudio {
    /// Opens the default output device; without one the game runs silent (the engine still runs, unheard).
    pub fn open() -> GameAudio {
        match fr3_audio::AudioOutput::open() {
            Ok(output) => {
                let sample_rate = output.sample_rate();
                log::info!("audio: {sample_rate} Hz, {} channels", output.channels());
                GameAudio {
                    engine: output.shared_engine(),
                    output: Some(output),
                    sounds: None,
                    shared_loaded: false,
                    bank_car: None,
                    sample_rate,
                    log: None,
                    disabled: false,
                }
            }
            Err(error) => {
                log::warn!("audio unavailable: {error}");
                GameAudio {
                    disabled: true,
                    ..GameAudio::offline(48_000)
                }
            }
        }
    }

    /// An engine with no device, rendered by the caller with [`GameAudio::render`] (captures and tests).
    pub fn offline(sample_rate: u32) -> GameAudio {
        GameAudio {
            engine: Arc::new(Mutex::new(AudioEngine::new(sample_rate))),
            output: None,
            sounds: None,
            shared_loaded: false,
            bank_car: None,
            sample_rate,
            log: None,
            disabled: false,
        }
    }

    pub fn has_device(&self) -> bool {
        self.output.is_some()
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn engine(&self) -> std::sync::MutexGuard<'_, AudioEngine> {
        self.engine.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts playback; in the browser this must run inside a key or pointer event (autoplay rules).
    pub fn resume(&self) {
        if let Some(output) = &self.output {
            output.resume();
        }
    }

    /// `loadSharedAudioOnce` and `loadEngineBankForCar`: the wind, skid, impact and boost samples once, and the
    /// player car's engine bank when the car changes. Decoding happens outside the engine's lock.
    pub fn load_for_car(&mut self, vfs: &dyn Vfs, car_id: &str, car_sound_type: Option<&str>) {
        if self.disabled {
            return;
        }
        self.load_shared(vfs);
        let mut read = |path: &str| vfs.read_unpacked(path);
        if self.bank_car.as_deref() != Some(car_id)
            && let Some(sounds) = &self.sounds
        {
            let bank = load_engine_bank(&mut read, sounds, car_sound_type, self.sample_rate);
            self.engine().set_engine_bank(bank);
            self.bank_car = Some(car_id.to_owned());
        }
    }

    /// `ENGSND.DAT` and the samples every car shares, once.
    pub fn load_shared(&mut self, vfs: &dyn Vfs) {
        if self.disabled {
            return;
        }
        let mut read = |path: &str| vfs.read_unpacked(path);
        if self.sounds.is_none() {
            match load_engine_sounds(&mut read) {
                Ok(sounds) => self.sounds = Some(sounds),
                Err(error) => log::warn!("audio: {error}"),
            }
        }
        if !self.shared_loaded {
            self.shared_loaded = true;
            let shared = load_shared_audio(&mut read, self.sample_rate);
            self.engine().set_shared_audio(shared);
        }
    }

    /// Feeds one frame of the race: the steps' one-shots and the player's driving state.
    pub fn race_frame(&mut self, game: &mut Game) {
        let events = game.session.take_events();
        if self.disabled {
            return;
        }
        let session = &game.session;
        let player = session.player();
        let state = &player.step.physics.state;
        let mobile = session.race.can_move();
        let mut engine = self.engine.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        for event in events.iter().copied() {
            match event {
                SessionEvent::Countdown(step) => engine.play_countdown(countdown_step_sound(step)),
                SessionEvent::GearShift => engine.play_gear_shift(),
                SessionEvent::Boost => engine.play_boost(),
                SessionEvent::Collision(impulse) => engine.play_collision(impulse),
            }
        }
        let max_slip = state
            .wheels
            .iter()
            .map(|w| w.slip_ratio.abs() + w.slip_angle.abs() * 0.6)
            .fold(f64::NEG_INFINITY, f64::max);
        let surface = state
            .wheels
            .iter()
            .find(|w| w.grounded)
            .map_or("tarmac", |w| session.track.spatial.surface_name(w.surface_name));
        let finished = session.race.phase() == RacePhase::Finished && session.race.phase_elapsed() >= 2.2;
        let current = engine.driving_state();
        let state = if finished {
            DrivingAudioState {
                rpm: 0.0,
                speed_mps: 0.0,
                tyre_slip: 0.0,
                ..current
            }
        } else {
            DrivingAudioState {
                rpm: state.rpm,
                idle_rpm: player.tickover_rpm.unwrap_or(1000.0),
                redline_rpm: state.redline_rpm,
                throttle: state.throttle,
                speed_mps: state.speed_mps,
                tyre_slip: if mobile {
                    ((max_slip - 0.18) * 1.4).clamp(0.0, 1.0)
                } else {
                    0.0
                },
                surface: surface_to_tyre_surface(surface),
            }
        };
        engine.update(state);
        if let Some(log) = &mut self.log {
            log.push((state, events));
        }
    }

    /// The recorded frames as a script for `fr3-audio/compare` (`drive_script.json`'s format: one keyframe per frame
    /// at 60 Hz), so the TypeScript engine can play the same race.
    pub fn script(&self, car_sound_type: &str) -> Option<String> {
        let log = self.log.as_ref()?;
        let first = log.first().map(|(s, _)| *s).unwrap_or_default();
        let t = |i: usize| i as f64 / 60.0;
        let series = |f: &dyn Fn(&DrivingAudioState) -> f64| {
            log.iter()
                .enumerate()
                .map(|(i, (s, _))| format!("[{:.6},{:.6}]", t(i), f(s)))
                .collect::<Vec<_>>()
                .join(",")
        };
        let surfaces = log
            .iter()
            .enumerate()
            .filter(|(i, (s, _))| *i == 0 || log[i - 1].0.surface != s.surface)
            .map(|(i, (s, _))| format!("[{:.6},\"{}\"]", t(i), format!("{:?}", s.surface).to_lowercase()))
            .collect::<Vec<_>>()
            .join(",");
        let events = log
            .iter()
            .enumerate()
            .flat_map(|(i, (_, events))| {
                events.iter().map(move |event| match event {
                    SessionEvent::Countdown(step) => format!(
                        "{{\"time\":{:.6},\"type\":\"countdown\",\"step\":\"{}\"}}",
                        t(i),
                        ["3", "2", "1", "GO"][(*step).clamp(0, 3) as usize]
                    ),
                    SessionEvent::GearShift => format!("{{\"time\":{:.6},\"type\":\"gearShift\"}}", t(i)),
                    SessionEvent::Boost => format!("{{\"time\":{:.6},\"type\":\"boost\"}}", t(i)),
                    SessionEvent::Collision(impulse) => format!(
                        "{{\"time\":{:.6},\"type\":\"collision\",\"impulse\":{impulse:.3}}}",
                        t(i)
                    ),
                })
            })
            .collect::<Vec<_>>()
            .join(",");
        Some(format!(
            "{{\"description\":\"A race recorded by fr3-play capture\",\"carSoundType\":\"{car_sound_type}\",\"sampleRate\":{},\"duration\":{:.6},\"updateHz\":60,\"idleRpm\":{},\"redlineRpm\":{},\"tracks\":{{\"rpm\":[{}],\"throttle\":[{}],\"speedMps\":[{}],\"tyreSlip\":[{}]}},\"surface\":[{surfaces}],\"events\":[{events}]}}",
            self.sample_rate,
            t(log.len()),
            first.idle_rpm,
            first.redline_rpm,
            series(&|s| s.rpm),
            series(&|s| s.throttle),
            series(&|s| s.speed_mps),
            series(&|s| s.tyre_slip),
        ))
    }

    /// The engine off and the wind and tyres quiet (the menus).
    pub fn silence(&self) {
        if self.disabled {
            return;
        }
        let mut engine = self.engine();
        let state = engine.driving_state();
        engine.update(DrivingAudioState {
            rpm: 0.0,
            speed_mps: 0.0,
            tyre_slip: 0.0,
            ..state
        });
    }

    pub fn menu(&self, sound: MenuSound) {
        if self.disabled {
            return;
        }
        self.engine().play_menu(sound);
    }

    pub fn set_muted(&self, muted: bool) {
        self.engine().set_muted(muted);
    }

    pub fn muted(&self) -> bool {
        self.engine().muted()
    }

    /// Renders `frames` stereo frames offline (only meaningful without a device).
    pub fn render(&self, frames: usize, out: &mut Vec<f32>) {
        let start = out.len();
        out.resize(start + frames * 2, 0.0);
        self.engine().render_stereo(&mut out[start..]);
    }
}

/// Writes interleaved stereo `f32` samples as a 16-bit PCM WAV.
pub fn write_wav(path: &std::path::Path, sample_rate: u32, stereo: &[f32]) -> std::io::Result<()> {
    let data_len = (stereo.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in stereo {
        out.extend_from_slice(&((sample.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    std::fs::write(path, out)
}
