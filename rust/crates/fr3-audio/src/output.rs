//! Playback through cpal: the default output device natively, a WebAudio `AudioContext` in the browser.
//!
//! The engine sits behind an `Arc<Mutex<_>>` that the device callback locks once per buffer; the game thread holds
//! it only for the engine's short control calls (no decoding or file reading happens under the lock), and rendering
//! never allocates. If the lock is poisoned the callback keeps rendering from the inner value.
//!
//! In the browser an `AudioContext` stays suspended until a user gesture: call [`AudioOutput::resume`] from a key or
//! pointer event handler (the stream is created suspended and only starts there). Natively the stream starts at
//! once and `resume` is a harmless no-op.

use std::sync::{Arc, Mutex, MutexGuard};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use crate::engine::AudioEngine;

/// A shared handle to the engine the output plays.
pub type SharedEngine = Arc<Mutex<AudioEngine>>;

/// Frames rendered per chunk into the callback's scratch buffer.
const CHUNK_FRAMES: usize = 1024;

/// An open output stream playing an [`AudioEngine`].
pub struct AudioOutput {
    engine: SharedEngine,
    stream: cpal::Stream,
    sample_rate: u32,
    channels: u16,
}

impl AudioOutput {
    /// Opens the default output device at its default rate with a fresh engine. An error (no device, no host,
    /// unsupported format) is not fatal: the game keeps running silent.
    pub fn open() -> Result<AudioOutput, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no audio output device".to_owned())?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("audio output config: {e}"))?;
        let format = supported.sample_format();
        let mut config: StreamConfig = supported.into();
        if cfg!(target_arch = "wasm32") {
            // cpal's WebAudio backend double-buffers this many frames: about 21 ms each at 48 kHz.
            config.buffer_size = cpal::BufferSize::Fixed(CHUNK_FRAMES as u32);
        }
        let engine = Arc::new(Mutex::new(AudioEngine::new(config.sample_rate)));
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, &config, engine.clone()),
            SampleFormat::I16 => build::<i16>(&device, &config, engine.clone()),
            SampleFormat::I32 => build::<i32>(&device, &config, engine.clone()),
            SampleFormat::U16 => build::<u16>(&device, &config, engine.clone()),
            other => Err(format!("unsupported audio sample format {other}")),
        }?;
        // Browsers only let a context start inside a user gesture: `resume` does it there.
        if !cfg!(target_arch = "wasm32") {
            stream.play().map_err(|e| format!("audio stream start: {e}"))?;
        }
        Ok(AudioOutput {
            engine,
            stream,
            sample_rate: config.sample_rate,
            channels: config.channels,
        })
    }

    /// Starts (or restarts) playback. In the browser, call this from a user gesture handler; it returns whether the
    /// request was accepted (the context may still start a moment later).
    pub fn resume(&self) -> bool {
        match self.stream.play() {
            Ok(()) => true,
            Err(error) => {
                log::warn!("audio resume failed: {error}");
                false
            }
        }
    }

    /// Pauses playback (the engine keeps its state).
    pub fn pause(&self) -> bool {
        self.stream.pause().is_ok()
    }

    /// Locks the engine for control calls. Keep the guard briefly: the audio callback waits on it.
    pub fn engine(&self) -> MutexGuard<'_, AudioEngine> {
        self.engine.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A handle to the engine, for code that outlives this borrow.
    pub fn shared_engine(&self) -> SharedEngine {
        self.engine.clone()
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }
}

fn build<T>(device: &cpal::Device, config: &StreamConfig, engine: SharedEngine) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels.max(1));
    let mut scratch = vec![0.0f32; CHUNK_FRAMES * channels];
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let mut engine = engine.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                for chunk in data.chunks_mut(scratch.len()) {
                    let rendered = &mut scratch[..chunk.len()];
                    engine.render(rendered, channels);
                    for (out, &value) in chunk.iter_mut().zip(rendered.iter()) {
                        *out = T::from_sample(value.clamp(-1.0, 1.0));
                    }
                }
            },
            |error| log::warn!("audio stream error: {error}"),
            None,
        )
        .map_err(|e| format!("audio output stream: {e}"))
}
