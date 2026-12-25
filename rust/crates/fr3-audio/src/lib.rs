//! The game's audio. [`original`] is the port of the original's sound system, checked against its code call by call. The other modules are the
//! earlier engine, which `fr3-play` uses until it switches over: ported from `engine/src/audio/audioEngine.ts` and the bank selection of `engine/src/app.ts`.
//!
//! - [`AudioEngine`] is the TypeScript `AudioEngine` over a pure-Rust software mixer that reproduces the WebAudio
//!   graph it builds: engine sample layers crossfaded by revs and load, the wind and tyre-skid loops (or filtered
//!   noise), the impact and boost samples, and the procedural tones and noise bursts that stand in for missing
//!   samples. [`AudioEngine::render`] renders without any device, so tests and tools can listen offline.
//! - [`bank`] picks and decodes the samples from the game's SPC banks and `ENGSND.DAT` through a caller's file
//!   reader, and lists the files it reads.
//! - `AudioOutput` (feature `output`, on by default) plays an engine through cpal: a native device, or WebAudio in
//!   the browser, where it needs [`AudioOutput::resume`](output::AudioOutput::resume) from a user gesture.
//!
//! - [`remote`] drives an engine that runs elsewhere, the browser's audio rendering thread (`fr3-audio-worklet`),
//!   through the same [`AudioControl`] calls as a local one, and [`job`] resamples the samples in those calls
//!   elsewhere (the browser's Web Worker).
//!
//! The core does no I/O and builds for `wasm32-unknown-unknown`.

pub mod bank;
pub mod biquad;
pub mod engine;
pub mod job;
pub mod original;
#[cfg(feature = "output")]
pub mod output;
pub mod param;
pub mod remote;
pub mod sample;

pub use bank::{
    SharedAudio, audio_file_paths, countdown_step_sound, load_effect_samples, load_engine_bank, load_engine_sounds,
    load_shared_audio, load_shared_loops, surface_to_tyre_surface,
};
pub use engine::{
    AudioBus, AudioEngine, CountdownStep, DrivingAudioState, Effect, EngineBank, EngineLayer, EngineLayerRole,
    MenuSound, TyreSurface,
};
pub use job::{Resampler, resample_job, run_resample_job};
#[cfg(feature = "output")]
pub use output::{AudioOutput, SharedEngine};
pub use remote::{AudioControl, CommandWriter, apply_commands};
pub use sample::{AudioSample, Pcm, SampleLoop};
