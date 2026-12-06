//! The race's sound: `fr3-audio`'s engine fed as `FordRacing3App.stepRace` feeds the TypeScript `AudioEngine` (the
//! player's revs, load, speed, tyre slip and surface every frame, and the countdown, gear change, boost and impact
//! one-shots), playing through a device natively, or rendered offline for captures.
//!
//! In the browser the engine runs on WebAudio's rendering thread, in an `AudioWorkletProcessor`
//! (`web/audio-worklet.js` around crate `fr3-audio-worklet`): the game sends it the same calls encoded
//! (`fr3_audio::remote`), once per frame, so a slow frame on the page delays the next change of revs but never the
//! sound itself. Samples are decoded and resampled here, on the game's side, and cross once per car.

use std::sync::{Arc, Mutex};

use fr3_audio::bank::{load_engine_bank, load_engine_sounds, load_shared_audio};
use fr3_audio::{
    AudioControl, AudioEngine, DrivingAudioState, MenuSound, countdown_step_sound, surface_to_tyre_surface,
};
use fr3_formats::databases::{Database, EngineSoundRecord};
use fr3_physics::race::RacePhase;
use fr3_physics::track::Track;
use fr3_vfs::Vfs;

use crate::game::Game;
use crate::session::SessionEvent;

pub type SharedEngine = Arc<Mutex<AudioEngine>>;

/// Where the engine runs.
enum Sink {
    /// In this process: a native device's callback renders it, or nothing does and the caller renders it offline.
    Local(SharedEngine),
    /// On the browser's audio rendering thread.
    #[cfg(target_arch = "wasm32")]
    Worklet {
        output: worklet::Output,
        commands: fr3_audio::CommandWriter,
        muted: bool,
    },
}

pub struct GameAudio {
    sink: Sink,
    #[cfg(not(target_arch = "wasm32"))]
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
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open() -> GameAudio {
        match fr3_audio::AudioOutput::open() {
            Ok(output) => {
                let sample_rate = output.sample_rate();
                log::info!("audio: {sample_rate} Hz, {} channels", output.channels());
                GameAudio {
                    sink: Sink::Local(output.shared_engine()),
                    output: Some(output),
                    ..GameAudio::offline(sample_rate)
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

    /// Starts an `AudioContext` with the mixer in an audio worklet (`audio-worklet.js` and
    /// `fr3_audio_worklet.wasm`, next to the page); without WebAudio the game runs silent.
    #[cfg(target_arch = "wasm32")]
    pub fn open() -> GameAudio {
        match worklet::Output::new("audio-worklet.js", "fr3_audio_worklet.wasm") {
            Ok(output) => {
                let sample_rate = output.sample_rate();
                log::info!("audio: {sample_rate} Hz in an audio worklet");
                GameAudio {
                    sink: Sink::Worklet {
                        output,
                        commands: Default::default(),
                        muted: false,
                    },
                    ..GameAudio::offline(sample_rate)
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
            sink: Sink::Local(Arc::new(Mutex::new(AudioEngine::new(sample_rate)))),
            #[cfg(not(target_arch = "wasm32"))]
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
        match &self.sink {
            #[cfg(target_arch = "wasm32")]
            Sink::Worklet { .. } => true,
            Sink::Local(_) => {
                #[cfg(not(target_arch = "wasm32"))]
                return self.output.is_some();
                #[cfg(target_arch = "wasm32")]
                return false;
            }
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Makes `calls` on the engine: directly, or sent to the audio thread as one message.
    fn control(&mut self, calls: impl FnOnce(&mut dyn AudioControl)) {
        if self.disabled {
            return;
        }
        match &mut self.sink {
            Sink::Local(engine) => calls(&mut *engine.lock().unwrap_or_else(|poisoned| poisoned.into_inner())),
            #[cfg(target_arch = "wasm32")]
            Sink::Worklet { output, commands, .. } => {
                calls(commands);
                if !commands.is_empty() {
                    output.post(&commands.take());
                }
            }
        }
    }

    /// Starts playback; in the browser this must run inside a key or pointer event (autoplay rules).
    pub fn resume(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(output) = &self.output {
            output.resume();
        }
        #[cfg(target_arch = "wasm32")]
        if let Sink::Worklet { output, .. } = &self.sink {
            output.resume();
        }
    }

    /// `loadSharedAudioOnce` and `loadEngineBankForCar`: the wind, skid, impact and boost samples once, and the
    /// player car's engine bank when the car changes. Decoding happens on this thread, outside the engine's lock.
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
            self.control(|engine| engine.set_engine_bank(bank));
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
            self.control(|engine| engine.set_shared_audio(shared));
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
        let driving = DrivingAudioState {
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
        };
        self.control(|engine| {
            for event in events.iter().copied() {
                match event {
                    SessionEvent::Countdown(step) => engine.play_countdown(countdown_step_sound(step)),
                    SessionEvent::GearShift => engine.play_gear_shift(),
                    SessionEvent::Boost => engine.play_boost(),
                    SessionEvent::Collision(impulse) => engine.play_collision(impulse),
                }
            }
            // Past the finish the engine goes off and the wind and tyres quiet, whatever the car does.
            if finished {
                engine.silence();
            } else {
                engine.update(driving);
            }
        });
        if self.log.is_some() {
            let logged = match &self.sink {
                Sink::Local(engine) if finished => engine
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .driving_state(),
                _ => driving,
            };
            if let Some(log) = &mut self.log {
                log.push((logged, events));
            }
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
    pub fn silence(&mut self) {
        self.control(|engine| engine.silence());
    }

    pub fn menu(&mut self, sound: MenuSound) {
        self.control(|engine| engine.play_menu(sound));
    }

    pub fn set_muted(&mut self, muted: bool) {
        #[cfg(target_arch = "wasm32")]
        if let Sink::Worklet { muted: flag, .. } = &mut self.sink {
            *flag = muted;
        }
        self.control(|engine| engine.set_muted(muted));
    }

    pub fn muted(&self) -> bool {
        match &self.sink {
            Sink::Local(engine) => engine.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).muted(),
            #[cfg(target_arch = "wasm32")]
            Sink::Worklet { muted, .. } => *muted,
        }
    }

    /// Renders `frames` stereo frames offline (only meaningful without a device; silence for a worklet).
    #[allow(
        irrefutable_let_patterns,
        reason = "the worklet sink exists only in the browser build"
    )]
    pub fn render(&self, frames: usize, out: &mut Vec<f32>) {
        let start = out.len();
        out.resize(start + frames * 2, 0.0);
        if let Sink::Local(engine) = &self.sink {
            engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .render_stereo(&mut out[start..]);
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod worklet {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(module = "/web/audio_output.js")]
    extern "C" {
        #[wasm_bindgen(js_name = Fr3AudioOutput)]
        pub type Output;
        #[wasm_bindgen(constructor, catch, js_class = Fr3AudioOutput)]
        fn create(worklet_url: &str, wasm_url: &str) -> Result<Output, JsValue>;
        #[wasm_bindgen(method, js_class = Fr3AudioOutput, js_name = sampleRate)]
        fn rate(this: &Output) -> f64;
        #[wasm_bindgen(method, js_class = Fr3AudioOutput)]
        pub fn post(this: &Output, bytes: &[u8]);
        #[wasm_bindgen(method, js_class = Fr3AudioOutput)]
        pub fn resume(this: &Output);
    }

    impl Output {
        pub fn new(worklet_url: &str, wasm_url: &str) -> Result<Output, String> {
            Output::create(worklet_url, wasm_url).map_err(|e| format!("{e:?}"))
        }

        pub fn sample_rate(&self) -> u32 {
            self.rate() as u32
        }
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
