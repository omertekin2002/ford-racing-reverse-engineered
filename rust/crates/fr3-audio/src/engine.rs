//! `AudioEngine`: `engine/src/audio/audioEngine.ts` on a software mixer.
//!
//! The TypeScript engine builds a fixed WebAudio graph once it is unlocked:
//!
//! ```text
//! engine layer loops ─ gain ──────────────────────────────┐
//! motor saw + triangle·0.45 ─ lowpass (Q 0.8) ─ motorGain ─┴─ engine bus ─┐
//! white noise loop ─ lowpass (Q 0.65) ─ wind gain ─────────── sfx bus ────┤
//! white noise ─ skidNoiseGain ─┬─ bandpass ─ skid gain ────── sfx bus     ├─ master ─ destination
//! skid sample loop ─ gain ─────┘                                          │
//! wind sample loop ─ gain ─────────────────────────────────── sfx bus     │
//! one-shot samples, tones, noise bursts ─ gain ────────────── sfx/ui bus ─┘
//! ```
//!
//! and moves its parameters with `setTargetAtTime(value, now, 0.035)`. This module keeps the same nodes as plain
//! structs and renders them one sample frame at a time, with the same constants and formulas. Time advances by
//! rendered frames: a call between two renders acts at the start of the next one, as a WebAudio call acts at the
//! next render quantum.
//!
//! Rendering never allocates. Voices that finish are only marked; the next call from the game thread drops them,
//! so a sample buffer is never freed on the audio thread.

use std::f64::consts::PI;
use std::sync::Arc;

use crate::biquad::{Biquad, FilterType};
use crate::param::{Automation, Param, Ramp};
use crate::sample::{AudioSample, Pcm};

/// TypeScript's `AudioBus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioBus {
    Master,
    Sfx,
    Engine,
    Ui,
}

impl AudioBus {
    const ALL: [AudioBus; 4] = [AudioBus::Master, AudioBus::Sfx, AudioBus::Engine, AudioBus::Ui];

    fn index(self) -> usize {
        self as usize
    }
}

/// TypeScript's `TyreSurface`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TyreSurface {
    Asphalt,
    Wet,
    Dirt,
    Gravel,
    Grass,
    Sand,
    Ice,
}

impl TyreSurface {
    /// The surface named as in TypeScript (`"asphalt"`, `"gravel"`, ...).
    pub fn from_name(name: &str) -> Option<TyreSurface> {
        Some(match name {
            "asphalt" => TyreSurface::Asphalt,
            "wet" => TyreSurface::Wet,
            "dirt" => TyreSurface::Dirt,
            "gravel" => TyreSurface::Gravel,
            "grass" => TyreSurface::Grass,
            "sand" => TyreSurface::Sand,
            "ice" => TyreSurface::Ice,
            _ => return None,
        })
    }
}

/// `SURFACES`: the skid bandpass frequency and resonance, and the skid level, per surface.
struct SurfaceSound {
    frequency: f64,
    resonance: f64,
    gain: f64,
}

fn surface_sound(surface: TyreSurface) -> SurfaceSound {
    let (frequency, resonance, gain) = match surface {
        TyreSurface::Asphalt => (2150.0, 5.0, 1.0),
        TyreSurface::Wet => (1900.0, 3.0, 0.82),
        TyreSurface::Dirt => (680.0, 0.9, 0.76),
        TyreSurface::Gravel => (920.0, 1.1, 1.1),
        TyreSurface::Grass => (460.0, 0.6, 0.64),
        TyreSurface::Sand => (520.0, 0.7, 0.72),
        TyreSurface::Ice => (1450.0, 2.0, 0.4),
    };
    SurfaceSound {
        frequency,
        resonance,
        gain,
    }
}

/// TypeScript's `MenuSound`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MenuSound {
    Navigate,
    Confirm,
    Back,
}

/// TypeScript's `CountdownStep`: 3, 2, 1, GO.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CountdownStep {
    Three,
    Two,
    One,
    Go,
}

/// TypeScript's `Effect`: the one-shot sounds a sample can replace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    Boost,
    Collision,
    GearShift,
    Menu(MenuSound),
    Countdown(CountdownStep),
}

impl Effect {
    const COUNT: usize = 10;

    fn index(self) -> usize {
        match self {
            Effect::Boost => 0,
            Effect::Collision => 1,
            Effect::GearShift => 2,
            Effect::Menu(sound) => 3 + sound as usize,
            Effect::Countdown(step) => 6 + step as usize,
        }
    }
}

/// TypeScript's `EngineLayerRole`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineLayerRole {
    HighLoaded,
    HighUnloaded,
    LowLoaded,
    LowUnloaded,
    Tickover,
    Supercharger,
    Turbo,
    GearboxWhine,
}

impl EngineLayerRole {
    /// The four crossfaded load/rev layers and the tickover; the others are added on top.
    pub fn is_primary(self) -> bool {
        !matches!(
            self,
            EngineLayerRole::Supercharger | EngineLayerRole::Turbo | EngineLayerRole::GearboxWhine
        )
    }
}

/// TypeScript's `EngineLayer`: a looped sample and how it is pitched and mixed.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineLayer {
    pub role: EngineLayerRole,
    pub sample: AudioSample,
    /// RPM at which the sample plays at its recorded pitch.
    pub reference_rpm: f64,
    /// Linear gain in [0, 1], before the crossfade.
    pub max_gain: Option<f64>,
}

/// TypeScript's `EngineBank`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineBank {
    pub layers: Vec<EngineLayer>,
    pub pitch_multiplier: Option<f64>,
}

/// TypeScript's `DrivingAudioState`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrivingAudioState {
    pub rpm: f64,
    pub idle_rpm: f64,
    pub redline_rpm: f64,
    /// Throttle or engine load in [0, 1].
    pub throttle: f64,
    pub speed_mps: f64,
    /// Magnitude of tyre slip mapped to [0, 1] by the vehicle simulation.
    pub tyre_slip: f64,
    pub surface: TyreSurface,
}

impl Default for DrivingAudioState {
    /// The TypeScript engine's initial state: engine off.
    fn default() -> Self {
        DrivingAudioState {
            rpm: 0.0,
            idle_rpm: 850.0,
            redline_rpm: 7000.0,
            throttle: 0.0,
            speed_mps: 0.0,
            tyre_slip: 0.0,
            surface: TyreSurface::Asphalt,
        }
    }
}

fn smoothstep(min: f64, max: f64, value: f64) -> f64 {
    let t = ((value - min) / (max - min)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// TypeScript's `clamp` (`Math.min(Math.max(value, min), max)`).
fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

/// `layerWeight`: a layer's share of the mix at `revs` (0 at idle, 1 at the redline), `high` (smoothstep of revs)
/// and `load` (smoothstep of the throttle). A small floor lets a partial bank cover the full driving range.
pub fn layer_weight(role: EngineLayerRole, revs: f64, high: f64, load: f64) -> f64 {
    match role {
        EngineLayerRole::HighLoaded => 0.02 + high * load,
        EngineLayerRole::HighUnloaded => 0.02 + high * (1.0 - load),
        EngineLayerRole::LowLoaded => 0.02 + (1.0 - high) * load,
        EngineLayerRole::LowUnloaded => 0.02 + (1.0 - high) * (1.0 - load),
        EngineLayerRole::Tickover => 0.02 + 2.0 * (1.0 - smoothstep(0.0, 0.23, revs)),
        EngineLayerRole::Supercharger => load * smoothstep(0.18, 0.8, revs) * 0.2,
        EngineLayerRole::Turbo => load * smoothstep(0.3, 0.75, revs) * 0.2,
        EngineLayerRole::GearboxWhine => smoothstep(0.08, 0.85, revs) * 0.12,
    }
}

/// WebAudio renders in blocks of this many frames; k-rate parameters change only at their starts.
const RENDER_QUANTUM: u64 = 128;

/// Where a looped sample's gain node is connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoopDestination {
    EngineBus,
    SfxBus,
    SkidFilter,
}

/// `makeLoop`: a looping `AudioBufferSourceNode` into its own gain node.
struct LoopVoice {
    pcm: Arc<Pcm>,
    /// Read position in the buffer's own frames.
    position: f64,
    loop_start: f64,
    loop_end: f64,
    /// Buffer frames per output frame at playback rate 1.
    step: f64,
    rate: Param,
    /// `playbackRate` is k-rate: the value at the start of each 128-frame render quantum.
    quantum_rate: f64,
    gain: Param,
    stop_frame: u64,
    destination: LoopDestination,
    done: bool,
}

impl LoopVoice {
    fn new(sample: &AudioSample, destination: LoopDestination, output_rate: f64) -> LoopVoice {
        let buffer_rate = f64::from(sample.pcm.sample_rate);
        let (loop_start, loop_end) = match sample.loop_seconds() {
            Some((start, end)) => (start * buffer_rate, end * buffer_rate),
            None => (0.0, sample.pcm.frames() as f64),
        };
        LoopVoice {
            pcm: sample.pcm.clone(),
            position: 0.0,
            loop_start,
            loop_end,
            step: buffer_rate / output_rate,
            rate: Param::new(1.0, output_rate),
            quantum_rate: 1.0,
            gain: Param::new(0.0, output_rate),
            stop_frame: u64::MAX,
            destination,
            // An empty buffer plays nothing.
            done: sample.pcm.frames() == 0,
        }
    }

    /// `retireLoop`: fade out, then stop 0.18 s later.
    fn retire(&mut self, now_frame: u64, output_rate: f64, late: bool) {
        self.gain.smooth(0.0, late);
        self.stop_frame = self.stop_frame.min(now_frame + (0.18 * output_rate).ceil() as u64);
    }

    #[inline]
    fn next(&mut self, frame: u64) -> [f32; 2] {
        if self.done {
            return [0.0; 2];
        }
        if frame >= self.stop_frame {
            self.done = true;
            return [0.0; 2];
        }
        let gain = self.gain.tick() as f32;
        let rate = self.rate.tick();
        if frame.is_multiple_of(RENDER_QUANTUM) {
            self.quantum_rate = rate;
        }
        let rate = self.quantum_rate;
        let value = read_interpolated(&self.pcm, self.position, Some(self.loop_end - self.loop_start));
        self.position += rate * self.step;
        if self.position >= self.loop_end {
            let span = self.loop_end - self.loop_start;
            self.position = self.loop_start + (self.position - self.loop_start) % span;
        }
        [value[0] * gain, value[1] * gain]
    }

    /// `smooth(source.playbackRate, ...)`. `playbackRate` is k-rate, so a late event (see [`Param::smooth`])
    /// restarts from the rate of the previous render quantum.
    fn smooth_rate(&mut self, target: f64, late: bool) {
        if late {
            self.rate.set_target_after(target, self.quantum_rate);
        } else {
            self.rate.set_target(target);
        }
    }
}

/// Linear interpolation between a buffer's frames, like Chromium's `AudioBufferSourceNode`: past the buffer's end
/// the second frame wraps back by the loop length when looping and repeats the last frame otherwise.
#[inline]
fn read_interpolated(pcm: &Pcm, position: f64, loop_span: Option<f64>) -> [f32; 2] {
    let frames = pcm.frames();
    let index = (position as usize).min(frames - 1);
    let fraction = (position - index as f64) as f32;
    let mut index2 = index + 1;
    if index2 >= frames {
        index2 = match loop_span {
            Some(span) => ((position + 1.0 - span).max(0.0) as usize).min(frames - 1),
            None => index,
        };
    }
    let a = pcm.frame(index);
    let b = pcm.frame(index2);
    [a[0] + (b[0] - a[0]) * fraction, a[1] + (b[1] - a[1]) * fraction]
}

/// `playSample`: a buffer played once at a fixed rate and level.
struct OneShot {
    pcm: Arc<Pcm>,
    position: f64,
    step: f64,
    level: f32,
    bus: AudioBus,
    done: bool,
}

/// `OscillatorType` values the engine uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wave {
    Sine,
    Triangle,
    Sawtooth,
}

/// An `OscillatorNode`, phase in cycles. The sawtooth is band-limited with PolyBLEP, like Chromium's wavetables,
/// and scaled by their peak normalisation.
#[derive(Clone, Copy, Debug)]
struct Oscillator {
    wave: Wave,
    phase: f64,
}

/// Chromium normalises its band-limited sawtooth table to a peak of 1, and the Gibbs overshoot of the full table
/// puts that peak about 18 % above the ideal ramp's: its sawtooth measures 0.4882 RMS against the ramp's 0.5774.
const SAWTOOTH_NORMALIZATION: f64 = 0.4882 / 0.57735;

impl Oscillator {
    fn new(wave: Wave) -> Oscillator {
        Oscillator { wave, phase: 0.0 }
    }

    #[inline]
    fn next(&mut self, frequency: f64, sample_rate: f64) -> f32 {
        let increment = (frequency / sample_rate).clamp(-0.5, 0.5);
        let p = self.phase;
        let value = match self.wave {
            Wave::Sine => (2.0 * PI * p).sin(),
            Wave::Triangle => {
                if p < 0.25 {
                    4.0 * p
                } else if p < 0.75 {
                    2.0 - 4.0 * p
                } else {
                    4.0 * p - 4.0
                }
            }
            Wave::Sawtooth => {
                // 0 at phase 0, rising, with the jump at half a cycle.
                let shifted = (p + 0.5).fract();
                let naive = 2.0 * shifted - 1.0;
                let dt = increment.abs().max(1e-9);
                let blep = if shifted < dt {
                    let t = shifted / dt;
                    t + t - t * t - 1.0
                } else if shifted > 1.0 - dt {
                    let t = (shifted - 1.0) / dt;
                    t * t + t + t + 1.0
                } else {
                    0.0
                };
                (naive - blep) * SAWTOOTH_NORMALIZATION
            }
        };
        self.phase = (p + increment).rem_euclid(1.0);
        value as f32
    }
}

/// `playTone`: an oscillator with an exponential pitch sweep through an envelope.
struct Tone {
    oscillator: Oscillator,
    frequency: Automation,
    gain: Automation,
    start_frame: u64,
    end_frame: u64,
    bus: AudioBus,
    done: bool,
}

/// `playNoise`: the noise buffer, once, through a swept filter and an envelope into the sfx bus.
struct NoiseBurst {
    position: usize,
    filter: Biquad,
    frequency: Automation,
    gain: Automation,
    start_frame: u64,
    end_frame: u64,
    done: bool,
}

/// An engine layer's voice.
struct EngineVoice {
    voice: LoopVoice,
    role: EngineLayerRole,
    reference_rpm: f64,
    max_gain: Option<f64>,
    weight: f64,
}

/// The persistent nodes `createGraph` builds.
struct Graph {
    buses: [Param; 4],
    motor_gain: Param,
    motor_filter: Biquad,
    motor_filter_frequency: Param,
    motor: Oscillator,
    motor_frequency: Param,
    motor_harmonic: Oscillator,
    motor_harmonic_frequency: Param,
    noise: Vec<f32>,
    noise_position: usize,
    wind_filter: Biquad,
    wind_filter_frequency: Param,
    wind_gain: Param,
    skid_filter: Biquad,
    skid_filter_frequency: Param,
    skid_filter_q: Param,
    skid_gain: Param,
    skid_noise_gain: Param,
}

/// A small xorshift generator for the noise buffer (`Math.random() * 2 - 1`).
fn white_noise(len: usize, mut seed: u64) -> Vec<f32> {
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            ((seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32
        })
        .collect()
}

/// Spare room so voices are rarely pushed past their capacity (pushing happens on the game thread anyway).
const VOICE_CAPACITY: usize = 32;

/// The game's audio engine: the TypeScript `AudioEngine`'s state and controls over a software mixer.
pub struct AudioEngine {
    sample_rate: f64,
    frame: u64,
    graph: Graph,

    volumes: [f64; 4],
    muted: bool,
    driving: DrivingAudioState,

    bank: Option<EngineBank>,
    engine_voices: Vec<EngineVoice>,
    skid_sample: Option<AudioSample>,
    skid_voice: Option<LoopVoice>,
    wind_sample: Option<AudioSample>,
    wind_voice: Option<LoopVoice>,
    retired: Vec<LoopVoice>,
    effects: [Option<Arc<Pcm>>; Effect::COUNT],

    one_shots: Vec<OneShot>,
    tones: Vec<Tone>,
    bursts: Vec<NoiseBurst>,
}

impl AudioEngine {
    /// An engine rendering at `sample_rate` Hz, its graph built as `resume()` builds it in TypeScript.
    pub fn new(sample_rate: u32) -> AudioEngine {
        Self::with_noise_seed(sample_rate, 0x9e37_79b9_7f4a_7c15)
    }

    /// [`AudioEngine::new`] with a chosen seed for the white-noise buffer.
    pub fn with_noise_seed(sample_rate: u32, seed: u64) -> AudioEngine {
        let rate = f64::from(sample_rate.max(1));
        let param = |value: f64| Param::new(value, rate);
        let graph = Graph {
            buses: [param(1.0), param(1.0), param(1.0), param(1.0)],
            motor_gain: param(0.0),
            motor_filter: Biquad::new(FilterType::Lowpass, 350.0, 0.8, rate),
            motor_filter_frequency: param(350.0),
            motor: Oscillator::new(Wave::Sawtooth),
            motor_frequency: param(440.0),
            motor_harmonic: Oscillator::new(Wave::Triangle),
            motor_harmonic_frequency: param(440.0),
            noise: white_noise(rate as usize, seed.max(1)),
            noise_position: 0,
            wind_filter: Biquad::new(FilterType::Lowpass, 350.0, 0.65, rate),
            wind_filter_frequency: param(350.0),
            wind_gain: param(0.0),
            skid_filter: Biquad::new(FilterType::Bandpass, 350.0, 1.0, rate),
            skid_filter_frequency: param(350.0),
            skid_filter_q: param(1.0),
            skid_gain: param(0.0),
            skid_noise_gain: param(1.0),
        };
        let mut engine = AudioEngine {
            sample_rate: rate,
            frame: 0,
            graph,
            volumes: [1.0; 4],
            muted: false,
            driving: DrivingAudioState::default(),
            bank: None,
            engine_voices: Vec::with_capacity(VOICE_CAPACITY),
            skid_sample: None,
            skid_voice: None,
            wind_sample: None,
            wind_voice: None,
            retired: Vec::with_capacity(VOICE_CAPACITY),
            effects: Default::default(),
            one_shots: Vec::with_capacity(VOICE_CAPACITY),
            tones: Vec::with_capacity(VOICE_CAPACITY),
            bursts: Vec::with_capacity(VOICE_CAPACITY),
        };
        engine.apply_driving_state();
        engine
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate as u32
    }

    /// Seconds rendered so far (`AudioContext.currentTime`).
    pub fn current_time(&self) -> f64 {
        self.frame as f64 / self.sample_rate
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.apply_volume(AudioBus::Master);
    }

    pub fn volume(&self, bus: AudioBus) -> f64 {
        self.volumes[bus.index()]
    }

    /// Sets a bus volume in [0, 1]; a non-finite value is ignored.
    pub fn set_volume(&mut self, bus: AudioBus, value: f64) {
        if !value.is_finite() {
            return;
        }
        self.volumes[bus.index()] = clamp(value, 0.0, 1.0);
        self.apply_volume(bus);
    }

    fn apply_volume(&mut self, bus: AudioBus) {
        let volume = if bus == AudioBus::Master && self.muted {
            0.0
        } else {
            self.volumes[bus.index()]
        };
        let late = self.late();
        self.graph.buses[bus.index()].smooth(volume, late);
    }

    /// The driving state the last [`AudioEngine::update`] left.
    pub fn driving_state(&self) -> DrivingAudioState {
        self.driving
    }

    /// Replaces the engine layers (crossfading the old ones out), or removes them with `None`.
    pub fn set_engine_bank(&mut self, bank: Option<EngineBank>) {
        self.collect();
        self.bank = bank;
        self.replace_engine_voices();
        self.apply_driving_state();
    }

    pub fn has_engine_bank(&self) -> bool {
        self.bank.is_some()
    }

    /// The looped tyre skid sample; `None` falls back to filtered noise.
    pub fn set_skid_sample(&mut self, sample: Option<AudioSample>) {
        self.collect();
        self.skid_sample = sample;
        if let Some(mut voice) = self.skid_voice.take() {
            voice.retire(self.frame, self.sample_rate, self.late());
            self.retired.push(voice);
        }
        self.skid_voice = self
            .skid_sample
            .as_ref()
            .map(|sample| LoopVoice::new(sample, LoopDestination::SkidFilter, self.sample_rate));
        self.apply_driving_state();
    }

    /// The looped wind sample (`ENGINE_SAMPLE_TYPE_WIND` from SND/GEN_ENG.SPC); `None` falls back to filtered noise.
    pub fn set_wind_sample(&mut self, sample: Option<AudioSample>) {
        self.collect();
        self.wind_sample = sample;
        if let Some(mut voice) = self.wind_voice.take() {
            voice.retire(self.frame, self.sample_rate, self.late());
            self.retired.push(voice);
        }
        self.wind_voice = self
            .wind_sample
            .as_ref()
            .map(|sample| LoopVoice::new(sample, LoopDestination::SfxBus, self.sample_rate));
        self.apply_driving_state();
    }

    pub fn has_wind_sample(&self) -> bool {
        self.wind_sample.is_some()
    }

    /// The sample an effect plays instead of its procedural sound; `None` restores the procedural one.
    pub fn set_effect_sample(&mut self, effect: Effect, buffer: Option<Arc<Pcm>>) {
        self.collect();
        self.effects[effect.index()] = buffer;
    }

    /// Updates the continuous voices. Non-finite fields keep their previous value; zero RPM is off.
    pub fn update(&mut self, state: DrivingAudioState) {
        self.collect();
        let driving = &mut self.driving;
        if state.rpm.is_finite() {
            driving.rpm = state.rpm.max(0.0);
        }
        if state.idle_rpm.is_finite() {
            driving.idle_rpm = state.idle_rpm.max(1.0);
        }
        if state.redline_rpm.is_finite() {
            driving.redline_rpm = state.redline_rpm.max(2.0);
        }
        if state.throttle.is_finite() {
            driving.throttle = clamp(state.throttle, 0.0, 1.0);
        }
        if state.speed_mps.is_finite() {
            driving.speed_mps = state.speed_mps.abs();
        }
        if state.tyre_slip.is_finite() {
            driving.tyre_slip = clamp(state.tyre_slip, 0.0, 1.0);
        }
        driving.surface = state.surface;
        self.apply_driving_state();
    }

    pub fn play_boost(&mut self) {
        if self.play_sample(Effect::Boost, AudioBus::Sfx, 0.42, 1.0) {
            return;
        }
        self.play_noise(FilterType::Highpass, 260.0, 1550.0, 0.38, 0.32, 0.035);
    }

    /// Scales impact loudness and pitch by the collision impulse in N·s.
    pub fn play_collision(&mut self, impulse: f64) {
        if !impulse.is_finite() || impulse <= 0.0 {
            return;
        }
        let strength = 1.0 - (-impulse / 2000.0).exp();
        if self.play_sample(
            Effect::Collision,
            AudioBus::Sfx,
            0.8 * strength,
            lerp(1.22, 0.8, strength),
        ) {
            return;
        }
        self.play_noise(
            FilterType::Lowpass,
            lerp(650.0, 2800.0, strength),
            130.0,
            0.22,
            0.64 * strength,
            0.006,
        );
        self.play_tone(
            AudioBus::Sfx,
            Wave::Sine,
            lerp(95.0, 65.0, strength),
            36.0,
            0.18,
            0.23 * strength,
            0.0,
        );
    }

    pub fn play_gear_shift(&mut self) {
        if self.play_sample(Effect::GearShift, AudioBus::Sfx, 0.28, 1.0) {
            return;
        }
        self.play_tone(AudioBus::Sfx, Wave::Triangle, 230.0, 100.0, 0.09, 0.13, 0.0);
        self.play_noise(FilterType::Bandpass, 900.0, 380.0, 0.055, 0.12, 0.004);
    }

    pub fn play_countdown(&mut self, step: CountdownStep) {
        if self.play_sample(Effect::Countdown(step), AudioBus::Ui, 0.52, 1.0) {
            return;
        }
        if step == CountdownStep::Go {
            self.play_tone(AudioBus::Ui, Wave::Triangle, 659.0, 659.0, 0.12, 0.18, 0.0);
            self.play_tone(AudioBus::Ui, Wave::Triangle, 988.0, 988.0, 0.24, 0.2, 0.09);
        } else {
            let pitch = match step {
                CountdownStep::One => 587.0,
                CountdownStep::Two => 523.0,
                _ => 440.0,
            };
            self.play_tone(AudioBus::Ui, Wave::Triangle, pitch, pitch, 0.15, 0.18, 0.0);
        }
    }

    pub fn play_menu(&mut self, sound: MenuSound) {
        if self.play_sample(Effect::Menu(sound), AudioBus::Ui, 0.4, 1.0) {
            return;
        }
        match sound {
            MenuSound::Navigate => self.play_tone(AudioBus::Ui, Wave::Triangle, 880.0, 1050.0, 0.05, 0.12, 0.0),
            MenuSound::Confirm => {
                self.play_tone(AudioBus::Ui, Wave::Triangle, 659.0, 784.0, 0.08, 0.16, 0.0);
                self.play_tone(AudioBus::Ui, Wave::Triangle, 988.0, 1175.0, 0.10, 0.15, 0.045);
            }
            MenuSound::Back => self.play_tone(AudioBus::Ui, Wave::Triangle, 520.0, 300.0, 0.1, 0.15, 0.0),
        }
    }

    /// Drops finished voices. Runs on the game thread, so sample buffers are freed there.
    fn collect(&mut self) {
        self.retired.retain(|voice| !voice.done);
        self.one_shots.retain(|voice| !voice.done);
        self.tones.retain(|voice| !voice.done);
        self.bursts.retain(|voice| !voice.done);
    }

    fn replace_engine_voices(&mut self) {
        let (frame, rate, late) = (self.frame, self.sample_rate, self.late());
        for mut engine_voice in self.engine_voices.drain(..) {
            engine_voice.voice.retire(frame, rate, late);
            self.retired.push(engine_voice.voice);
        }
        if let Some(bank) = &self.bank {
            self.engine_voices.extend(bank.layers.iter().map(|layer| EngineVoice {
                voice: LoopVoice::new(&layer.sample, LoopDestination::EngineBus, rate),
                role: layer.role,
                reference_rpm: layer.reference_rpm,
                max_gain: layer.max_gain,
                weight: 0.0,
            }));
        }
    }

    /// Whether an event at `currentTime` lands just before the current frame once Chromium converts it back to a
    /// frame (`frame / rate * rate < frame` in doubles); see [`Param::smooth`].
    fn late(&self) -> bool {
        let frame = self.frame as f64;
        frame / self.sample_rate * self.sample_rate < frame
    }

    fn apply_driving_state(&mut self) {
        let late = self.late();
        let DrivingAudioState {
            rpm,
            idle_rpm,
            redline_rpm,
            throttle,
            speed_mps,
            tyre_slip,
            surface,
        } = self.driving;
        let revs = clamp((rpm - idle_rpm) / (redline_rpm - idle_rpm).max(1.0), 0.0, 1.0);
        let running = smoothstep(0.0, idle_rpm * 0.65, rpm);
        let high = smoothstep(0.25, 0.78, revs);
        let load = smoothstep(0.05, 0.92, throttle);
        let bank_pitch = self.bank.as_ref().and_then(|bank| bank.pitch_multiplier).unwrap_or(1.0);
        let pitch = if bank_pitch.is_finite() && bank_pitch > 0.0 {
            bank_pitch
        } else {
            1.0
        };

        let mut primary_weight = 0.0;
        for voice in &mut self.engine_voices {
            voice.weight = layer_weight(voice.role, revs, high, load);
            if voice.role.is_primary() {
                primary_weight += voice.weight;
            }
        }
        for voice in &mut self.engine_voices {
            let reference = if voice.reference_rpm.is_finite() && voice.reference_rpm > 0.0 {
                voice.reference_rpm
            } else {
                idle_rpm
            };
            let rate = clamp((rpm / reference) * pitch, 0.3, 3.0);
            let max_gain = match voice.max_gain {
                Some(gain) if gain.is_finite() => clamp(gain, 0.0, 1.0),
                _ => 1.0,
            };
            let mix = if voice.role.is_primary() {
                voice.weight / primary_weight
            } else {
                voice.weight
            };
            voice.voice.smooth_rate(rate, late);
            voice.voice.gain.smooth(mix * max_gain * running * 0.56, late);
        }

        let graph = &mut self.graph;
        let firing_hz = clamp(rpm / 30.0, 21.0, 370.0);
        graph.motor_frequency.smooth(firing_hz, late);
        graph.motor_harmonic_frequency.smooth(firing_hz * 2.0, late);
        graph
            .motor_filter_frequency
            .smooth(145.0 + 1100.0 * revs + 900.0 * load, late);
        graph.motor_gain.smooth(
            if primary_weight > 0.0 {
                0.0
            } else {
                running * (0.1 + 0.14 * load)
            },
            late,
        );

        let wind = smoothstep(12.0, 75.0, speed_mps);
        graph.wind_filter_frequency.smooth(lerp(320.0, 3400.0, wind), late);
        graph
            .wind_gain
            .smooth(if self.wind_voice.is_some() { 0.0 } else { 0.23 * wind }, late);
        if let Some(voice) = &mut self.wind_voice {
            voice.smooth_rate(lerp(0.85, 1.25, wind), late);
            voice.gain.smooth(0.3 * wind, late);
        }

        let tyre = surface_sound(surface);
        let slip = smoothstep(0.11, 0.92, tyre_slip);
        graph
            .skid_filter_frequency
            .smooth(tyre.frequency * lerp(0.8, 1.22, tyre_slip), late);
        graph.skid_filter_q.smooth(tyre.resonance, late);
        graph.skid_gain.smooth(slip * tyre.gain * 0.42, late);
        graph
            .skid_noise_gain
            .smooth(if self.skid_voice.is_some() { 0.0 } else { 1.0 }, late);
        if let Some(voice) = &mut self.skid_voice {
            voice.smooth_rate(lerp(0.76, 1.28, tyre_slip), late);
            voice.gain.smooth(1.0, late);
        }
    }

    fn play_sample(&mut self, effect: Effect, bus: AudioBus, level: f64, rate: f64) -> bool {
        let Some(pcm) = self.effects[effect.index()].clone() else {
            return false;
        };
        self.collect();
        if pcm.frames() == 0 {
            // An empty buffer plays, silently.
            return true;
        }
        self.one_shots.push(OneShot {
            step: rate * f64::from(pcm.sample_rate) / self.sample_rate,
            pcm,
            position: 0.0,
            level: level as f32,
            bus,
            done: false,
        });
        true
    }

    /// `playEnvelope`'s gain: 0 at `start`, a linear attack to `level`, then an exponential decay to 0.0001 at `end`.
    fn envelope(start: f64, duration: f64, level: f64, attack: f64) -> Automation {
        Automation::new(0.0)
            .push(Ramp::Set, 0.0, start)
            .push(Ramp::Linear, level, start + attack)
            .push(Ramp::Exponential, level.min(0.0001), start + duration)
    }

    fn frame_at(&self, time: f64) -> u64 {
        (time * self.sample_rate).ceil().max(0.0) as u64
    }

    #[allow(clippy::too_many_arguments)] // `playTone`'s parameters.
    fn play_tone(
        &mut self,
        bus: AudioBus,
        wave: Wave,
        start_hz: f64,
        end_hz: f64,
        duration: f64,
        level: f64,
        delay: f64,
    ) {
        if level <= 0.0 || level.is_nan() {
            return;
        }
        self.collect();
        let start = self.current_time() + delay;
        let end = start + duration;
        self.tones.push(Tone {
            oscillator: Oscillator::new(wave),
            frequency: Automation::new(440.0)
                .push(Ramp::Set, start_hz, start)
                .push(Ramp::Exponential, end_hz, end),
            gain: Self::envelope(start, duration, level, 0.006),
            start_frame: self.frame_at(start),
            end_frame: self.frame_at(end),
            bus,
            done: false,
        });
    }

    fn play_noise(&mut self, kind: FilterType, start_hz: f64, end_hz: f64, duration: f64, level: f64, attack: f64) {
        if level <= 0.0 || level.is_nan() {
            return;
        }
        self.collect();
        let now = self.current_time();
        let end = now + duration;
        self.bursts.push(NoiseBurst {
            position: 0,
            filter: Biquad::new(kind, start_hz, 1.0, self.sample_rate),
            frequency: Automation::new(350.0)
                .push(Ramp::Set, start_hz, now)
                .push(Ramp::Exponential, end_hz, end),
            gain: Self::envelope(now, duration, level, attack),
            start_frame: self.frame,
            end_frame: self.frame_at(end),
            done: false,
        });
    }

    /// Renders interleaved frames with `channels` channels: the stereo mix on the first two (both on a mono output,
    /// halved), silence on any others.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        for frame in out.chunks_mut(channels) {
            let [left, right] = self.render_frame();
            match frame {
                [mono] => *mono = 0.5 * (left + right),
                [l, r, rest @ ..] => {
                    *l = left;
                    *r = right;
                    rest.fill(0.0);
                }
                [] => {}
            }
        }
    }

    /// Renders interleaved stereo.
    pub fn render_stereo(&mut self, out: &mut [f32]) {
        self.render(out, 2);
    }

    #[inline]
    fn render_frame(&mut self) -> [f32; 2] {
        let frame = self.frame;
        let rate = self.sample_rate;
        let time = frame as f64 / rate;
        let graph = &mut self.graph;
        let mut buses = [[0.0f32; 2]; 4];
        let add = |sum: &mut [f32; 2], value: [f32; 2]| {
            sum[0] += value[0];
            sum[1] += value[1];
        };

        let mut skid_input = [0.0f32; 2];
        for voice in &mut self.engine_voices {
            add(&mut buses[AudioBus::Engine.index()], voice.voice.next(frame));
        }
        for voice in &mut self.retired {
            let value = voice.next(frame);
            match voice.destination {
                LoopDestination::EngineBus => add(&mut buses[AudioBus::Engine.index()], value),
                LoopDestination::SfxBus => add(&mut buses[AudioBus::Sfx.index()], value),
                LoopDestination::SkidFilter => add(&mut skid_input, value),
            }
        }
        if let Some(voice) = &mut self.wind_voice {
            add(&mut buses[AudioBus::Sfx.index()], voice.next(frame));
        }
        if let Some(voice) = &mut self.skid_voice {
            add(&mut skid_input, voice.next(frame));
        }

        // Motor: sawtooth + triangle·0.45 → lowpass → motorGain. Skipped while its gain rests at zero.
        let motor_frequency = graph.motor_frequency.tick();
        let harmonic_frequency = graph.motor_harmonic_frequency.tick();
        let motor_filter_frequency = graph.motor_filter_frequency.tick();
        let motor_gain = graph.motor_gain.tick();
        if motor_gain != 0.0 || graph.motor_gain.target() != 0.0 {
            let saw = graph.motor.next(motor_frequency, rate);
            let triangle = graph.motor_harmonic.next(harmonic_frequency, rate) * 0.45;
            let filtered = graph
                .motor_filter
                .process(motor_filter_frequency, 0.8, [saw + triangle; 2]);
            let g = motor_gain as f32;
            add(&mut buses[AudioBus::Engine.index()], [filtered[0] * g, filtered[1] * g]);
        }

        // The looped noise buffer feeds the wind lowpass and, through skidNoiseGain, the skid bandpass.
        let noise = graph.noise[graph.noise_position];
        graph.noise_position += 1;
        if graph.noise_position == graph.noise.len() {
            graph.noise_position = 0;
        }
        let wind_frequency = graph.wind_filter_frequency.tick();
        let wind_gain = graph.wind_gain.tick();
        if wind_gain != 0.0 || graph.wind_gain.target() != 0.0 {
            let wind = graph.wind_filter.process(wind_frequency, 0.65, [noise; 2]);
            let g = wind_gain as f32;
            add(&mut buses[AudioBus::Sfx.index()], [wind[0] * g, wind[1] * g]);
        }
        let skid_noise = (graph.skid_noise_gain.tick() as f32) * noise;
        add(&mut skid_input, [skid_noise; 2]);
        let skid_frequency = graph.skid_filter_frequency.tick();
        let skid_q = graph.skid_filter_q.tick();
        let skid = graph.skid_filter.process(skid_frequency, skid_q, skid_input);
        let skid_gain = graph.skid_gain.tick() as f32;
        add(
            &mut buses[AudioBus::Sfx.index()],
            [skid[0] * skid_gain, skid[1] * skid_gain],
        );

        for shot in &mut self.one_shots {
            if shot.done {
                continue;
            }
            let value = read_interpolated(&shot.pcm, shot.position, None);
            add(
                &mut buses[shot.bus.index()],
                [value[0] * shot.level, value[1] * shot.level],
            );
            shot.position += shot.step;
            if shot.position >= shot.pcm.frames() as f64 {
                shot.done = true;
            }
        }
        for tone in &mut self.tones {
            if tone.done || frame < tone.start_frame {
                continue;
            }
            if frame >= tone.end_frame {
                tone.done = true;
                continue;
            }
            // Chromium quirk, kept so the tones line up with the TypeScript build's: an oscillator started inside a
            // render quantum reads that quantum's frequency values from its start, so for the rest of its first
            // quantum it plays the frequencies of `start offset` frames earlier (the default 440 Hz before the
            // tone's own setValueAtTime).
            let offset = tone.start_frame % RENDER_QUANTUM;
            let frequency_time = if offset != 0 && frame < tone.start_frame - offset + RENDER_QUANTUM {
                (frame - offset) as f64 / rate
            } else {
                time
            };
            let value =
                tone.oscillator.next(tone.frequency.value_at(frequency_time), rate) * tone.gain.value_at(time) as f32;
            add(&mut buses[tone.bus.index()], [value; 2]);
        }
        for burst in &mut self.bursts {
            if burst.done || frame < burst.start_frame {
                continue;
            }
            if frame >= burst.end_frame || burst.position >= graph.noise.len() {
                burst.done = true;
                continue;
            }
            let input = graph.noise[burst.position];
            burst.position += 1;
            let filtered = burst.filter.process(burst.frequency.value_at(time), 1.0, [input; 2]);
            let g = burst.gain.value_at(time) as f32;
            add(&mut buses[AudioBus::Sfx.index()], [filtered[0] * g, filtered[1] * g]);
        }

        let mut out = [0.0f32; 2];
        for bus in [AudioBus::Engine, AudioBus::Sfx, AudioBus::Ui] {
            let g = graph.buses[bus.index()].tick() as f32;
            let value = buses[bus.index()];
            out[0] += value[0] * g;
            out[1] += value[1] * g;
        }
        let master = graph.buses[AudioBus::Master.index()].tick() as f32;
        self.frame += 1;
        [out[0] * master, out[1] * master]
    }
}

impl AudioBus {
    /// Every bus.
    pub fn all() -> [AudioBus; 4] {
        Self::ALL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::SampleLoop;

    #[test]
    fn layer_weights_match_typescript() {
        use EngineLayerRole::*;
        // Values computed with audioEngine.ts's layerWeight.
        let (revs, high, load) = (0.5, smoothstep(0.25, 0.78, 0.5), smoothstep(0.05, 0.92, 0.7));
        assert!((layer_weight(HighLoaded, revs, high, load) - (0.02 + high * load)).abs() < 1e-15);
        assert!((layer_weight(LowUnloaded, revs, high, load) - (0.02 + (1.0 - high) * (1.0 - load))).abs() < 1e-15);
        assert_eq!(layer_weight(Tickover, 0.0, 0.0, 0.0), 2.02);
        assert!((layer_weight(Tickover, 0.23, 0.0, 0.0) - 0.02).abs() < 1e-15);
        assert_eq!(layer_weight(Supercharger, 0.1, 0.0, 1.0), 0.0);
        assert!((layer_weight(Turbo, 1.0, 1.0, 1.0) - 0.2).abs() < 1e-15);
        assert!((layer_weight(GearboxWhine, 1.0, 1.0, 0.0) - 0.12).abs() < 1e-15);
        assert!(!GearboxWhine.is_primary() && Tickover.is_primary());
    }

    fn tone_pcm(frames: usize, rate: u32) -> Arc<Pcm> {
        Arc::new(Pcm {
            sample_rate: rate,
            channels: 1,
            data: (0..frames).map(|i| ((i as f32) * 0.05).sin() * 0.5).collect(),
        })
    }

    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    #[test]
    fn silent_until_the_engine_runs_and_audible_after() {
        let mut engine = AudioEngine::new(48_000);
        let mut out = vec![0.0; 9600];
        engine.render_stereo(&mut out);
        assert!(out.iter().all(|&s| s == 0.0) || rms(&out) < 1e-6);
        let layer = |role| EngineLayer {
            role,
            sample: AudioSample {
                pcm: tone_pcm(22_050, 22_050),
                loop_points: Some(SampleLoop {
                    loop_start_frame: 1000,
                    loop_end_frame: 20_000,
                    sample_rate: 22_050,
                }),
            },
            reference_rpm: 3000.0,
            max_gain: Some(0.8),
        };
        engine.set_engine_bank(Some(EngineBank {
            layers: vec![layer(EngineLayerRole::Tickover), layer(EngineLayerRole::LowLoaded)],
            pitch_multiplier: Some(1.0),
        }));
        engine.update(DrivingAudioState {
            rpm: 3000.0,
            idle_rpm: 900.0,
            redline_rpm: 7000.0,
            throttle: 0.5,
            ..DrivingAudioState::default()
        });
        // Render 2 s so every loop wraps several times.
        let mut out = vec![0.0; 192_000];
        engine.render_stereo(&mut out);
        let tail = &out[96_000..];
        assert!(rms(tail) > 0.05, "{}", rms(tail));
        assert!(out.iter().all(|s| s.is_finite()));
        // Muting fades to silence.
        engine.set_muted(true);
        engine.render_stereo(&mut out);
        assert!(rms(&out[96_000..]) < 1e-5);
    }

    #[test]
    fn procedural_effects_play_and_end() {
        let mut engine = AudioEngine::new(44_100);
        engine.play_countdown(CountdownStep::Go);
        engine.play_gear_shift();
        engine.play_collision(3000.0);
        engine.play_boost();
        engine.play_menu(MenuSound::Confirm);
        let mut out = vec![0.0; 44_100];
        engine.render_stereo(&mut out);
        assert!(rms(&out[..8820]) > 0.01);
        engine.update(DrivingAudioState::default());
        assert!(engine.tones.is_empty() && engine.bursts.is_empty());
    }

    #[test]
    fn one_shot_samples_replace_the_procedural_sound() {
        let mut engine = AudioEngine::new(48_000);
        engine.set_effect_sample(Effect::Boost, Some(tone_pcm(4800, 24_000)));
        engine.play_boost();
        assert_eq!(engine.one_shots.len(), 1);
        assert!(engine.bursts.is_empty());
        let mut out = vec![0.0; 2 * 9600];
        engine.render_stereo(&mut out);
        // 4800 frames at 24 kHz last 9600 output frames.
        assert!(engine.one_shots[0].done);
        assert!(rms(&out[..9000]) > 0.05);
    }
}
