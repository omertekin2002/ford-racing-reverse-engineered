//! Decoded sample data, what `decodeAudioData` gives the TypeScript engine, and the loop points of a WAV `smpl` chunk.

use std::sync::Arc;

use fr3_formats::spc::WaveSample;

/// Decoded PCM: one or two channels of `f32` in [−1, 1), interleaved, at the file's own sample rate. The mixer
/// resamples while it plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Pcm {
    pub sample_rate: u32,
    /// 1 or 2.
    pub channels: usize,
    /// `frames × channels` values.
    pub data: Vec<f32>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.data.len() / self.channels
    }

    /// The buffer's duration in seconds.
    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.sample_rate as f64
    }

    /// One frame as a stereo pair: a mono frame on both channels, as Web Audio up-mixes it.
    #[inline]
    pub fn frame(&self, index: usize) -> [f32; 2] {
        if self.channels == 1 {
            let value = self.data[index];
            [value, value]
        } else {
            [self.data[index * 2], self.data[index * 2 + 1]]
        }
    }

    /// Decodes a WAVE's `data` chunk like `decodeAudioData` (8- and 16-bit PCM; a third or later channel is
    /// dropped). `None` for any other encoding, an empty buffer or a zero rate.
    pub fn decode(wave: &WaveSample<'_>) -> Option<Pcm> {
        let format = &wave.format;
        let source_channels = usize::from(format.channels);
        if format.codec != 1 || source_channels == 0 || format.sample_rate == 0 {
            return None;
        }
        let bytes = usize::from(format.bits_per_sample / 8);
        let channels = source_channels.min(2);
        let frame_bytes = bytes * source_channels;
        if bytes == 0 || bytes > 2 {
            return None;
        }
        let frames = wave.data.len() / frame_bytes;
        let mut data = Vec::with_capacity(frames * channels);
        for frame in wave.data.chunks_exact(frame_bytes) {
            for channel in 0..channels {
                let at = channel * bytes;
                data.push(if bytes == 2 {
                    f32::from(i16::from_le_bytes([frame[at], frame[at + 1]])) / 32768.0
                } else {
                    (f32::from(frame[at]) - 128.0) / 128.0
                });
            }
        }
        if data.is_empty() {
            return None;
        }
        Some(Pcm {
            sample_rate: format.sample_rate,
            channels,
            data,
        })
    }
}

/// Zero crossings on each side of the resampling kernel (Chromium's `SincResampler` uses a 32-tap kernel).
const KERNEL_HALF: usize = 16;
/// Kernel phases tabulated per input sample, interpolated linearly between.
const KERNEL_PHASES: usize = 512;

impl Pcm {
    /// The buffer converted to `sample_rate` with a Blackman-windowed sinc, as `decodeAudioData` converts a file to
    /// its context's rate (Chromium's `SincResampler`: 32 taps, cutoff at 0.9 of the lower Nyquist). Unchanged when
    /// the rates already match.
    pub fn resampled(&self, sample_rate: u32) -> Pcm {
        if sample_rate == self.sample_rate || sample_rate == 0 {
            return self.clone();
        }
        let ratio = f64::from(self.sample_rate) / f64::from(sample_rate);
        // Normalised cutoff in input samples.
        let cutoff = 0.9 * (1.0 / ratio).min(1.0);
        let taps = 2 * KERNEL_HALF;
        // table[phase][tap]: the kernel at offset (tap − KERNEL_HALF + 1 − phase / KERNEL_PHASES).
        let mut table = vec![0.0f64; (KERNEL_PHASES + 1) * taps];
        for phase in 0..=KERNEL_PHASES {
            let fraction = phase as f64 / KERNEL_PHASES as f64;
            for tap in 0..taps {
                let x = tap as f64 - (KERNEL_HALF as f64 - 1.0) - fraction;
                let sinc = if x == 0.0 {
                    1.0
                } else {
                    (std::f64::consts::PI * cutoff * x).sin() / (std::f64::consts::PI * cutoff * x)
                };
                let w = (x + KERNEL_HALF as f64) / (2.0 * KERNEL_HALF as f64);
                let window = if (0.0..=1.0).contains(&w) {
                    0.42 - 0.5 * (2.0 * std::f64::consts::PI * w).cos() + 0.08 * (4.0 * std::f64::consts::PI * w).cos()
                } else {
                    0.0
                };
                table[phase * taps + tap] = cutoff * sinc * window;
            }
        }
        let frames = self.frames();
        // Chromium truncates the converted length (`static_cast<size_t>(length / ratio)`); a buffer that loops whole
        // must keep exactly that length, or each pass drifts by a frame.
        let out_frames = ((frames as f64) / ratio) as usize;
        let channels = self.channels;
        let mut data = Vec::with_capacity(out_frames * channels);
        for j in 0..out_frames {
            let position = j as f64 * ratio;
            let base = position.floor();
            let fraction = (position - base) * KERNEL_PHASES as f64;
            let phase = (fraction as usize).min(KERNEL_PHASES - 1);
            let blend = fraction - phase as f64;
            let k0 = &table[phase * taps..(phase + 1) * taps];
            let k1 = &table[(phase + 1) * taps..(phase + 2) * taps];
            let first = base as i64 - (KERNEL_HALF as i64 - 1);
            for channel in 0..channels {
                let mut sum = 0.0f64;
                for tap in 0..taps {
                    let index = first + tap as i64;
                    if index < 0 || index >= frames as i64 {
                        continue;
                    }
                    let weight = k0[tap] + (k1[tap] - k0[tap]) * blend;
                    sum += weight * f64::from(self.data[index as usize * channels + channel]);
                }
                data.push(sum as f32);
            }
        }
        Pcm {
            sample_rate,
            channels,
            data,
        }
    }
}

impl AudioSample {
    /// The sample with its buffer converted to `sample_rate` (see [`Pcm::resampled`]); the loop stays in the file's
    /// own frames, as `SampleLoop` keeps it.
    pub fn resampled(&self, sample_rate: u32) -> AudioSample {
        AudioSample {
            pcm: if self.pcm.sample_rate == sample_rate {
                self.pcm.clone()
            } else {
                Arc::new(self.pcm.resampled(sample_rate))
            },
            loop_points: self.loop_points,
        }
    }
}

/// TypeScript's `SampleLoop`: a WAV `smpl` loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleLoop {
    pub loop_start_frame: u32,
    /// Inclusive end frame, as the `smpl` chunk stores it.
    pub loop_end_frame: u32,
    /// The WAV's own sample rate.
    pub sample_rate: u32,
}

impl SampleLoop {
    /// The first `smpl` loop of a WAVE, as the TypeScript loader takes it.
    pub fn from_wave(wave: &WaveSample<'_>) -> Option<SampleLoop> {
        wave.smpl_loops.first().map(|smpl| SampleLoop {
            loop_start_frame: smpl.start_frame,
            loop_end_frame: smpl.end_frame_inclusive,
            sample_rate: wave.format.sample_rate,
        })
    }
}

/// TypeScript's `AudioSample`: a buffer and its optional loop.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioSample {
    pub pcm: Arc<Pcm>,
    pub loop_points: Option<SampleLoop>,
}

impl AudioSample {
    /// Decodes a WAVE with its first `smpl` loop.
    pub fn from_wave(wave: &WaveSample<'_>) -> Option<AudioSample> {
        Some(AudioSample {
            pcm: Arc::new(Pcm::decode(wave)?),
            loop_points: SampleLoop::from_wave(wave),
        })
    }

    /// The loop as `makeLoop` sets it, in seconds: `loopStart = start / rate` and
    /// `loopEnd = min((end + 1) / rate, duration)`, when the loop is well formed and not empty. `None` loops the whole
    /// buffer.
    pub fn loop_seconds(&self) -> Option<(f64, f64)> {
        let lp = self.loop_points?;
        if lp.sample_rate == 0 || lp.loop_end_frame < lp.loop_start_frame {
            return None;
        }
        let rate = f64::from(lp.sample_rate);
        let start = f64::from(lp.loop_start_frame) / rate;
        let end = ((f64::from(lp.loop_end_frame) + 1.0) / rate).min(self.pcm.duration());
        (end > start).then_some((start, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(frames: usize, rate: u32, lp: Option<(u32, u32)>) -> AudioSample {
        AudioSample {
            pcm: Arc::new(Pcm {
                sample_rate: rate,
                channels: 1,
                data: vec![0.0; frames],
            }),
            loop_points: lp.map(|(start, end)| SampleLoop {
                loop_start_frame: start,
                loop_end_frame: end,
                sample_rate: rate,
            }),
        }
    }

    #[test]
    fn resampling_keeps_a_tone_and_its_level() {
        let rate = 22_050u32;
        let tone = |rate: u32, frames: usize| -> Vec<f32> {
            (0..frames)
                .map(|i| (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / f64::from(rate)).sin() as f32 * 0.5)
                .collect()
        };
        let pcm = Pcm {
            sample_rate: rate,
            channels: 1,
            data: tone(rate, 22_050),
        };
        let up = pcm.resampled(48_000);
        assert_eq!(up.frames(), 48_000);
        // Truncated like Chromium's: 35808 frames at 44.1 kHz become 38974 at 48 kHz.
        let odd = Pcm {
            sample_rate: 44_100,
            channels: 1,
            data: vec![0.0; 35_808],
        };
        assert_eq!(odd.resampled(48_000).frames(), 38_974);
        let expected = tone(48_000, 48_000);
        let worst = up.data[100..47_900]
            .iter()
            .zip(&expected[100..47_900])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 2e-3, "{worst}");
        // Stereo frames stay interleaved.
        let stereo = Pcm {
            sample_rate: 44_100,
            channels: 2,
            data: (0..44_100).flat_map(|_| [0.25f32, -0.5]).collect(),
        }
        .resampled(48_000);
        let mid = stereo.frame(24_000);
        assert!((mid[0] - 0.25).abs() < 1e-3 && (mid[1] + 0.5).abs() < 1e-3, "{mid:?}");
    }

    #[test]
    fn loop_points_follow_make_loop() {
        // The inclusive end frame becomes an exclusive end time.
        assert_eq!(
            sample(22_050, 22_050, Some((100, 22_049))).loop_seconds(),
            Some((100.0 / 22_050.0, 1.0))
        );
        // Clamped to the buffer.
        assert_eq!(sample(1000, 1000, Some((10, 5000))).loop_seconds(), Some((0.01, 1.0)));
        // Reversed or past-the-end loops fall back to the whole buffer.
        assert_eq!(sample(1000, 1000, Some((10, 5))).loop_seconds(), None);
        assert_eq!(sample(1000, 1000, Some((1000, 1200))).loop_seconds(), None);
        assert_eq!(sample(1000, 1000, None).loop_seconds(), None);
        // A one-frame loop is kept.
        assert_eq!(sample(1000, 1000, Some((5, 5))).loop_seconds(), Some((0.005, 0.006)));
    }
}
