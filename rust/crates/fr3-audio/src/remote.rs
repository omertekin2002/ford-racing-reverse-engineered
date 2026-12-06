//! Driving an [`AudioEngine`] that runs somewhere else: the browser build mixes on WebAudio's rendering thread, in an
//! `AudioWorkletProcessor` (crate `fr3-audio-worklet`), so a slow game frame cannot starve the output.
//!
//! The game calls the [`AudioControl`] methods on a [`CommandWriter`], which encodes them into bytes; the bytes cross
//! to the audio thread (`postMessage`), and [`apply_commands`] replays them on the engine there, in order. The same
//! trait is implemented by [`AudioEngine`] itself, so the game drives a local engine (natively, or offline) and a
//! remote one through the same calls, and a test checks that both render the same samples.
//!
//! Samples cross already decoded and resampled to the output rate, as `f32`: decoding happens on the game's thread,
//! never on the audio thread. The encoding is little-endian; an opcode byte, then the call's arguments.

use std::sync::Arc;

use crate::bank::SharedAudio;
use crate::engine::{
    AudioBus, AudioEngine, CountdownStep, DrivingAudioState, EngineBank, EngineLayer, EngineLayerRole, MenuSound,
    TyreSurface,
};
use crate::sample::{AudioSample, Pcm, SampleLoop};

/// The calls the game makes on its audio.
pub trait AudioControl {
    fn set_engine_bank(&mut self, bank: Option<EngineBank>);
    fn set_shared_audio(&mut self, shared: SharedAudio);
    fn update(&mut self, state: DrivingAudioState);
    /// The engine off, and the wind and tyres quiet, keeping the rest of the driving state (the menus, and the end
    /// of a race).
    fn silence(&mut self);
    fn play_countdown(&mut self, step: CountdownStep);
    fn play_gear_shift(&mut self);
    fn play_boost(&mut self);
    fn play_collision(&mut self, impulse: f64);
    fn play_menu(&mut self, sound: MenuSound);
    fn set_muted(&mut self, muted: bool);
    /// A bus's volume, 0 to 1 (the options' sliders).
    fn set_volume(&mut self, bus: AudioBus, value: f64);
}

impl AudioControl for AudioEngine {
    fn set_engine_bank(&mut self, bank: Option<EngineBank>) {
        AudioEngine::set_engine_bank(self, bank);
    }
    fn set_shared_audio(&mut self, shared: SharedAudio) {
        AudioEngine::set_shared_audio(self, shared);
    }
    fn update(&mut self, state: DrivingAudioState) {
        AudioEngine::update(self, state);
    }
    fn silence(&mut self) {
        let current = self.driving_state();
        AudioEngine::update(
            self,
            DrivingAudioState {
                rpm: 0.0,
                speed_mps: 0.0,
                tyre_slip: 0.0,
                ..current
            },
        );
    }
    fn play_countdown(&mut self, step: CountdownStep) {
        AudioEngine::play_countdown(self, step);
    }
    fn play_gear_shift(&mut self) {
        AudioEngine::play_gear_shift(self);
    }
    fn play_boost(&mut self) {
        AudioEngine::play_boost(self);
    }
    fn play_collision(&mut self, impulse: f64) {
        AudioEngine::play_collision(self, impulse);
    }
    fn play_menu(&mut self, sound: MenuSound) {
        AudioEngine::play_menu(self, sound);
    }
    fn set_muted(&mut self, muted: bool) {
        AudioEngine::set_muted(self, muted);
    }
    fn set_volume(&mut self, bus: AudioBus, value: f64) {
        AudioEngine::set_volume(self, bus, value);
    }
}

mod op {
    pub const SET_ENGINE_BANK: u8 = 1;
    pub const SET_SHARED_AUDIO: u8 = 2;
    pub const UPDATE: u8 = 3;
    pub const SILENCE: u8 = 4;
    pub const COUNTDOWN: u8 = 5;
    pub const GEAR_SHIFT: u8 = 6;
    pub const BOOST: u8 = 7;
    pub const COLLISION: u8 = 8;
    pub const MENU: u8 = 9;
    pub const MUTED: u8 = 10;
    pub const VOLUME: u8 = 11;
}

const BUSES: [AudioBus; 4] = [AudioBus::Master, AudioBus::Sfx, AudioBus::Engine, AudioBus::Ui];

const ROLES: [EngineLayerRole; 8] = [
    EngineLayerRole::HighLoaded,
    EngineLayerRole::HighUnloaded,
    EngineLayerRole::LowLoaded,
    EngineLayerRole::LowUnloaded,
    EngineLayerRole::Tickover,
    EngineLayerRole::Supercharger,
    EngineLayerRole::Turbo,
    EngineLayerRole::GearboxWhine,
];
const SURFACES: [TyreSurface; 7] = [
    TyreSurface::Asphalt,
    TyreSurface::Wet,
    TyreSurface::Dirt,
    TyreSurface::Gravel,
    TyreSurface::Grass,
    TyreSurface::Sand,
    TyreSurface::Ice,
];
const STEPS: [CountdownStep; 4] = [
    CountdownStep::Three,
    CountdownStep::Two,
    CountdownStep::One,
    CountdownStep::Go,
];
const MENU_SOUNDS: [MenuSound; 3] = [MenuSound::Navigate, MenuSound::Confirm, MenuSound::Back];

fn index_of<T: PartialEq>(all: &[T], value: &T) -> u8 {
    all.iter().position(|v| v == value).unwrap_or(0) as u8
}

/// Encodes [`AudioControl`] calls; [`CommandWriter::take`] hands over the bytes so far.
#[derive(Default)]
pub struct CommandWriter {
    bytes: Vec<u8>,
}

impl CommandWriter {
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// The commands written since the last call.
    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.bytes)
    }

    fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    fn opt_f64(&mut self, v: Option<f64>) {
        self.u8(u8::from(v.is_some()));
        self.f64(v.unwrap_or(0.0));
    }
    fn pcm(&mut self, pcm: &Pcm) {
        self.u32(pcm.sample_rate);
        self.u8(pcm.channels as u8);
        self.u32(pcm.data.len() as u32);
        self.bytes.reserve(pcm.data.len() * 4);
        for value in &pcm.data {
            self.bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    fn opt_pcm(&mut self, pcm: Option<&Pcm>) {
        self.u8(u8::from(pcm.is_some()));
        if let Some(pcm) = pcm {
            self.pcm(pcm);
        }
    }
    fn sample(&mut self, sample: &AudioSample) {
        self.pcm(&sample.pcm);
        self.u8(u8::from(sample.loop_points.is_some()));
        let lp = sample.loop_points.unwrap_or(SampleLoop {
            loop_start_frame: 0,
            loop_end_frame: 0,
            sample_rate: 0,
        });
        self.u32(lp.loop_start_frame);
        self.u32(lp.loop_end_frame);
        self.u32(lp.sample_rate);
    }
    fn opt_sample(&mut self, sample: Option<&AudioSample>) {
        self.u8(u8::from(sample.is_some()));
        if let Some(sample) = sample {
            self.sample(sample);
        }
    }
}

impl AudioControl for CommandWriter {
    fn set_engine_bank(&mut self, bank: Option<EngineBank>) {
        self.u8(op::SET_ENGINE_BANK);
        self.u8(u8::from(bank.is_some()));
        if let Some(bank) = bank {
            self.opt_f64(bank.pitch_multiplier);
            self.u32(bank.layers.len() as u32);
            for layer in &bank.layers {
                self.u8(index_of(&ROLES, &layer.role));
                self.f64(layer.reference_rpm);
                self.opt_f64(layer.max_gain);
                self.sample(&layer.sample);
            }
        }
    }
    fn set_shared_audio(&mut self, shared: SharedAudio) {
        self.u8(op::SET_SHARED_AUDIO);
        self.opt_sample(shared.wind.as_ref());
        self.opt_sample(shared.skid.as_ref());
        self.opt_pcm(shared.collision.as_deref());
        self.opt_pcm(shared.boost.as_deref());
    }
    fn update(&mut self, state: DrivingAudioState) {
        self.u8(op::UPDATE);
        for v in [
            state.rpm,
            state.idle_rpm,
            state.redline_rpm,
            state.throttle,
            state.speed_mps,
            state.tyre_slip,
        ] {
            self.f64(v);
        }
        self.u8(index_of(&SURFACES, &state.surface));
    }
    fn silence(&mut self) {
        self.u8(op::SILENCE);
    }
    fn play_countdown(&mut self, step: CountdownStep) {
        self.u8(op::COUNTDOWN);
        self.u8(index_of(&STEPS, &step));
    }
    fn play_gear_shift(&mut self) {
        self.u8(op::GEAR_SHIFT);
    }
    fn play_boost(&mut self) {
        self.u8(op::BOOST);
    }
    fn play_collision(&mut self, impulse: f64) {
        self.u8(op::COLLISION);
        self.f64(impulse);
    }
    fn play_menu(&mut self, sound: MenuSound) {
        self.u8(op::MENU);
        self.u8(index_of(&MENU_SOUNDS, &sound));
    }
    fn set_muted(&mut self, muted: bool) {
        self.u8(op::MUTED);
        self.u8(u8::from(muted));
    }
    fn set_volume(&mut self, bus: AudioBus, value: f64) {
        self.u8(op::VOLUME);
        self.u8(index_of(&BUSES, &bus));
        self.f64(value);
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

type Read<T> = Result<T, String>;

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Read<&[u8]> {
        let slice = self
            .bytes
            .get(self.at..self.at.saturating_add(n))
            .ok_or_else(|| format!("audio commands truncated at byte {}", self.at))?;
        self.at += n;
        Ok(slice)
    }
    fn u8(&mut self) -> Read<u8> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Read<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4 bytes")))
    }
    fn f64(&mut self) -> Read<f64> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().expect("8 bytes")))
    }
    fn flag(&mut self) -> Read<bool> {
        Ok(self.u8()? != 0)
    }
    fn pick<T: Copy>(&mut self, all: &[T]) -> Read<T> {
        let i = usize::from(self.u8()?);
        all.get(i)
            .copied()
            .ok_or_else(|| format!("bad audio command value {i}"))
    }
    fn opt_f64(&mut self) -> Read<Option<f64>> {
        let present = self.flag()?;
        let value = self.f64()?;
        Ok(present.then_some(value))
    }
    fn pcm(&mut self) -> Read<Pcm> {
        let sample_rate = self.u32()?;
        let channels = usize::from(self.u8()?);
        let len = self.u32()? as usize;
        let raw = self.take(len.checked_mul(4).ok_or("bad audio sample length")?)?;
        let data = raw.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        if !(1..=2).contains(&channels) {
            return Err(format!("bad audio channel count {channels}"));
        }
        Ok(Pcm {
            sample_rate,
            channels,
            data,
        })
    }
    fn sample(&mut self) -> Read<AudioSample> {
        let pcm = Arc::new(self.pcm()?);
        let has_loop = self.flag()?;
        let lp = SampleLoop {
            loop_start_frame: self.u32()?,
            loop_end_frame: self.u32()?,
            sample_rate: self.u32()?,
        };
        Ok(AudioSample {
            pcm,
            loop_points: has_loop.then_some(lp),
        })
    }
    fn opt_sample(&mut self) -> Read<Option<AudioSample>> {
        if self.flag()? {
            Ok(Some(self.sample()?))
        } else {
            Ok(None)
        }
    }
    fn opt_pcm(&mut self) -> Read<Option<Arc<Pcm>>> {
        if self.flag()? {
            Ok(Some(Arc::new(self.pcm()?)))
        } else {
            Ok(None)
        }
    }
}

/// Replays the commands a [`CommandWriter`] wrote on `target`, in order. Stops at the first malformed command
/// (the ones before it have been applied).
pub fn apply_commands(target: &mut dyn AudioControl, bytes: &[u8]) -> Result<(), String> {
    let mut r = Reader { bytes, at: 0 };
    while r.at < bytes.len() {
        match r.u8()? {
            op::SET_ENGINE_BANK => {
                let bank = if r.flag()? {
                    let pitch_multiplier = r.opt_f64()?;
                    let count = r.u32()? as usize;
                    let mut layers = Vec::with_capacity(count.min(64));
                    for _ in 0..count {
                        let role = r.pick(&ROLES)?;
                        let reference_rpm = r.f64()?;
                        let max_gain = r.opt_f64()?;
                        let sample = r.sample()?;
                        layers.push(EngineLayer {
                            role,
                            sample,
                            reference_rpm,
                            max_gain,
                        });
                    }
                    Some(EngineBank {
                        layers,
                        pitch_multiplier,
                    })
                } else {
                    None
                };
                target.set_engine_bank(bank);
            }
            op::SET_SHARED_AUDIO => {
                let shared = SharedAudio {
                    wind: r.opt_sample()?,
                    skid: r.opt_sample()?,
                    collision: r.opt_pcm()?,
                    boost: r.opt_pcm()?,
                };
                target.set_shared_audio(shared);
            }
            op::UPDATE => {
                let mut v = [0.0; 6];
                for x in &mut v {
                    *x = r.f64()?;
                }
                let surface = r.pick(&SURFACES)?;
                target.update(DrivingAudioState {
                    rpm: v[0],
                    idle_rpm: v[1],
                    redline_rpm: v[2],
                    throttle: v[3],
                    speed_mps: v[4],
                    tyre_slip: v[5],
                    surface,
                });
            }
            op::SILENCE => target.silence(),
            op::COUNTDOWN => {
                let step = r.pick(&STEPS)?;
                target.play_countdown(step);
            }
            op::GEAR_SHIFT => target.play_gear_shift(),
            op::BOOST => target.play_boost(),
            op::COLLISION => {
                let impulse = r.f64()?;
                target.play_collision(impulse);
            }
            op::MENU => {
                let sound = r.pick(&MENU_SOUNDS)?;
                target.play_menu(sound);
            }
            op::MUTED => {
                let muted = r.flag()?;
                target.set_muted(muted);
            }
            op::VOLUME => {
                let bus = *BUSES.get(usize::from(r.u8()?)).ok_or("bad audio bus")?;
                let value = r.f64()?;
                target.set_volume(bus, value);
            }
            other => return Err(format!("unknown audio command {other}")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, frames: usize, channels: usize, freq: f32) -> Pcm {
        Pcm {
            sample_rate: rate,
            channels,
            data: (0..frames * channels)
                .map(|i| ((i / channels) as f32 * freq / rate as f32 * std::f32::consts::TAU).sin() * 0.5)
                .collect(),
        }
    }

    fn sample(rate: u32, frames: usize, freq: f32, looped: bool) -> AudioSample {
        AudioSample {
            pcm: Arc::new(tone(rate, frames, 1, freq)),
            loop_points: looped.then_some(SampleLoop {
                loop_start_frame: 100,
                loop_end_frame: frames as u32 - 50,
                sample_rate: rate,
            }),
        }
    }

    /// A session's worth of calls: banks, a drive with one-shots, the menus.
    fn script(c: &mut dyn AudioControl, step: usize) {
        match step {
            0 => {
                c.set_shared_audio(SharedAudio {
                    wind: Some(sample(48_000, 9000, 300.0, true)),
                    skid: Some(sample(48_000, 7000, 900.0, false)),
                    collision: Some(Arc::new(tone(48_000, 4000, 2, 120.0))),
                    boost: None,
                });
                c.set_engine_bank(Some(EngineBank {
                    layers: [
                        EngineLayerRole::HighLoaded,
                        EngineLayerRole::LowUnloaded,
                        EngineLayerRole::Tickover,
                        EngineLayerRole::Turbo,
                    ]
                    .iter()
                    .enumerate()
                    .map(|(i, &role)| EngineLayer {
                        role,
                        sample: sample(48_000, 6000 + i * 500, 80.0 + i as f32 * 40.0, true),
                        reference_rpm: 2000.0 + i as f64 * 1000.0,
                        max_gain: (i != 2).then_some(0.8),
                    })
                    .collect(),
                    pitch_multiplier: Some(1.1),
                }));
                c.play_countdown(CountdownStep::Three);
            }
            3 => c.play_countdown(CountdownStep::Go),
            5 => c.play_gear_shift(),
            7 => c.play_collision(1500.0),
            8 => c.play_boost(),
            11 => c.set_muted(true),
            12 => c.set_muted(false),
            14 => c.silence(),
            15 => c.play_menu(MenuSound::Confirm),
            16 => c.set_engine_bank(None),
            _ => {}
        }
        if step < 14 {
            c.update(DrivingAudioState {
                rpm: 900.0 + step as f64 * 450.0,
                idle_rpm: 900.0,
                redline_rpm: 7200.0,
                throttle: if step.is_multiple_of(3) { 0.2 } else { 1.0 },
                speed_mps: step as f64 * 3.0,
                tyre_slip: if step == 9 { 0.8 } else { f64::NAN },
                surface: SURFACES[step % SURFACES.len()],
            });
        }
    }

    #[test]
    fn a_remote_engine_renders_what_a_local_one_does() {
        let mut local = AudioEngine::new(48_000);
        let mut remote = AudioEngine::new(48_000);
        let mut writer = CommandWriter::default();
        let (mut a, mut b) = (vec![0.0f32; 2 * 1024], vec![0.0f32; 2 * 1024]);
        let mut loud = 0.0f32;
        for step in 0..20 {
            script(&mut local, step);
            script(&mut writer, step);
            apply_commands(&mut remote, &writer.take()).unwrap();
            assert!(writer.is_empty());
            // A game frame is not a multiple of WebAudio's 128-frame quantum: render 800 frames per step.
            local.render_stereo(&mut a[..1600]);
            remote.render_stereo(&mut b[..1600]);
            assert_eq!(a, b, "step {step}");
            loud = a.iter().fold(loud, |m, v| m.max(v.abs()));
        }
        assert!(loud > 0.05, "the script should be audible ({loud})");
    }

    #[test]
    fn malformed_commands_are_errors() {
        let mut engine = AudioEngine::new(48_000);
        let mut writer = CommandWriter::default();
        writer.play_menu(MenuSound::Back);
        writer.play_collision(10.0);
        let bytes = writer.take();
        assert!(apply_commands(&mut engine, &bytes[..bytes.len() - 1]).is_err());
        assert!(apply_commands(&mut engine, &[200]).is_err());
        assert!(apply_commands(&mut engine, &[op::MENU, 9]).is_err());
        assert!(apply_commands(&mut engine, &bytes).is_ok());
    }
}
