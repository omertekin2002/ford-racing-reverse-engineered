//! Plays a [`Device`] through cpal: a native device, or WebAudio in the browser.
//!
//! The callback locks the device once per buffer; the game holds the lock only while it hands over the calls of a pass, so
//! that one pass is heard as a whole.

use std::sync::{Arc, Mutex, PoisonError};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use super::device::{Device, SharedDevice};

/// Frames in one piece of work of the callback.
const CHUNK: usize = 512;

/// An open stream.
pub struct Output {
    stream: cpal::Stream,
    device: SharedDevice,
}

impl Output {
    /// Opens the default device at its own rate. Without one the game goes on silently, as the original does.
    pub fn open() -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("no audio output device")?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("audio output config: {e}"))?;
        let format = supported.sample_format();
        let mut config: StreamConfig = supported.into();
        if cfg!(target_arch = "wasm32") {
            config.buffer_size = cpal::BufferSize::Fixed(1024);
        }
        let shared = Arc::new(Mutex::new(Device::new(config.sample_rate)));
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, &config, shared.clone()),
            SampleFormat::I16 => build::<i16>(&device, &config, shared.clone()),
            SampleFormat::I32 => build::<i32>(&device, &config, shared.clone()),
            SampleFormat::U16 => build::<u16>(&device, &config, shared.clone()),
            other => Err(format!("unsupported audio sample format {other}")),
        }?;
        // a browser starts a context only from a key or a click: `resume` does it there
        if !cfg!(target_arch = "wasm32") {
            stream.play().map_err(|e| format!("audio stream start: {e}"))?;
        }
        Ok(Self { stream, device: shared })
    }

    /// The device, for [`super::Sound::with_device`].
    pub fn device(&self) -> SharedDevice {
        self.device.clone()
    }

    /// Starts to play; in the browser from the handler of a key or a click.
    pub fn resume(&self) -> Result<(), String> {
        self.stream.play().map_err(|e| format!("audio resume: {e}"))
    }
}

/// Puts stereo frames into a buffer of any number of channels: the first two are left and right, one is their mean.
fn spread<T: SizedSample + FromSample<f32>>(stereo: &[f32], out: &mut [T], channels: usize) {
    for (frame, pair) in out.chunks_mut(channels).zip(stereo.as_chunks::<2>().0) {
        if let [mono] = frame {
            *mono = T::from_sample((pair[0] + pair[1]) * 0.5);
            continue;
        }
        for (i, value) in frame.iter_mut().enumerate() {
            *value = T::from_sample(pair.get(i).copied().unwrap_or(0.0));
        }
    }
}

fn build<T>(device: &cpal::Device, config: &StreamConfig, shared: SharedDevice) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels.max(1));
    let mut stereo = vec![0.0f32; CHUNK * 2];
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let mut device = shared.lock().unwrap_or_else(PoisonError::into_inner);
                for out in data.chunks_mut(CHUNK * channels) {
                    let stereo = &mut stereo[..out.len() / channels * 2];
                    device.render(stereo);
                    spread(stereo, out, channels);
                }
            },
            |error| log::warn!("audio stream error: {error}"),
            None,
        )
        .map_err(|e| format!("audio output stream: {e}"))
}

#[cfg(test)]
mod tests {
    use super::spread;

    #[test]
    fn stereo_goes_to_any_number_of_channels() {
        let stereo = [0.5, -0.25, 1.0, 0.0];
        let mut one = [0.0f32; 2];
        spread(&stereo, &mut one, 1);
        assert_eq!(one, [0.125, 0.5]);
        let mut four = [9.0f32; 8];
        spread(&stereo, &mut four, 4);
        assert_eq!(four, [0.5, -0.25, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    }
}
