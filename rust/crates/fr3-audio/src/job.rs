//! Resampling off the game's thread. Converting a car's engine bank and the shared samples to the output's rate (a
//! 32-tap windowed sinc over every frame, [`Pcm::resampled`](crate::Pcm::resampled)) is most of the work of loading
//! them, so the browser build does it in a Web Worker (`fr3-play/web/audio-decoder.js`, running
//! `fr3-audio-worklet`'s module) and the page does not stall for it while a race loads.
//!
//! The game loads the samples at their files' own rates ([`SOURCE_RATE`]), which only reads the banks and widens
//! their PCM, writes the calls that hand them to the engine ([`crate::remote`] commands), and wraps those in a
//! resample job ([`resample_job`]). The worker runs the job ([`run_resample_job`]): it replays the calls through a
//! [`Resampler`], which converts every sample to the output's rate exactly as loading at that rate does, and writes
//! the calls again. The game hands the result to the audio thread in the order it asked for it, so the engine gets
//! the very bytes it would have got had the game resampled them itself.

use std::sync::Arc;

use crate::bank::SharedAudio;
use crate::engine::{AudioBus, CountdownStep, DrivingAudioState, EngineBank, EngineLayer, MenuSound};
use crate::remote::{AudioControl, CommandWriter, apply_commands};

/// The rate to load samples at to leave them at their files' own rates ([`Pcm::resampled`](crate::Pcm::resampled)
/// keeps a buffer as it is for rate 0).
pub const SOURCE_RATE: u32 = 0;

/// An [`AudioControl`] that converts every sample it is handed to `sample_rate` and writes the calls on.
pub struct Resampler {
    sample_rate: u32,
    pub out: CommandWriter,
}

impl Resampler {
    pub fn new(sample_rate: u32) -> Resampler {
        Resampler {
            sample_rate,
            out: CommandWriter::default(),
        }
    }
}

impl AudioControl for Resampler {
    fn set_engine_bank(&mut self, bank: Option<EngineBank>) {
        let rate = self.sample_rate;
        self.out.set_engine_bank(bank.map(|bank| {
            EngineBank {
                layers: bank
                    .layers
                    .into_iter()
                    .map(|layer| EngineLayer {
                        sample: layer.sample.resampled(rate),
                        ..layer
                    })
                    .collect(),
                ..bank
            }
        }));
    }
    fn set_shared_audio(&mut self, shared: SharedAudio) {
        let rate = self.sample_rate;
        self.out.set_shared_audio(SharedAudio {
            wind: shared.wind.map(|s| s.resampled(rate)),
            skid: shared.skid.map(|s| s.resampled(rate)),
            collision: shared.collision.map(|pcm| Arc::new(pcm.resampled(rate))),
            boost: shared.boost.map(|pcm| Arc::new(pcm.resampled(rate))),
        });
    }
    fn update(&mut self, state: DrivingAudioState) {
        self.out.update(state);
    }
    fn silence(&mut self) {
        self.out.silence();
    }
    fn play_countdown(&mut self, step: CountdownStep) {
        self.out.play_countdown(step);
    }
    fn play_gear_shift(&mut self) {
        self.out.play_gear_shift();
    }
    fn play_boost(&mut self) {
        self.out.play_boost();
    }
    fn play_collision(&mut self, impulse: f64) {
        self.out.play_collision(impulse);
    }
    fn play_menu(&mut self, sound: MenuSound) {
        self.out.play_menu(sound);
    }
    fn set_muted(&mut self, muted: bool) {
        self.out.set_muted(muted);
    }
    fn set_volume(&mut self, bus: AudioBus, value: f64) {
        self.out.set_volume(bus, value);
    }
}

/// A resample job: the output rate (`u32`, little-endian), then commands whose samples are at their files' rates.
pub fn resample_job(sample_rate: u32, commands: &[u8]) -> Vec<u8> {
    let mut job = Vec::with_capacity(4 + commands.len());
    job.extend_from_slice(&sample_rate.to_le_bytes());
    job.extend_from_slice(commands);
    job
}

/// Runs a [`resample_job`]: its commands with every sample converted to the job's rate.
pub fn run_resample_job(job: &[u8]) -> Result<Vec<u8>, String> {
    let (rate, commands) = job.split_first_chunk::<4>().ok_or("resample job truncated")?;
    let mut resampler = Resampler::new(u32::from_le_bytes(*rate));
    apply_commands(&mut resampler, commands)?;
    Ok(resampler.out.take())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::EngineLayerRole;
    use crate::sample::{AudioSample, Pcm, SampleLoop};

    fn tone(sample_rate: u32, channels: usize) -> Pcm {
        let data = (0..2000 * channels).map(|i| ((i as f32) * 0.05).sin() * 0.5).collect();
        Pcm {
            sample_rate,
            channels,
            data,
        }
    }

    #[test]
    fn a_job_writes_what_resampling_in_place_writes() {
        let sample = |rate| AudioSample {
            pcm: Arc::new(tone(rate, 1)),
            loop_points: Some(SampleLoop {
                loop_start_frame: 10,
                loop_end_frame: 1500,
                sample_rate: rate,
            }),
        };
        let bank = |rate| EngineBank {
            layers: vec![
                EngineLayer {
                    role: EngineLayerRole::LowLoaded,
                    sample: sample(rate),
                    reference_rpm: 3500.0,
                    max_gain: Some(0.8),
                },
                EngineLayer {
                    role: EngineLayerRole::Turbo,
                    sample: AudioSample {
                        pcm: Arc::new(tone(44_100, 2)),
                        loop_points: None,
                    },
                    reference_rpm: 4000.0,
                    max_gain: None,
                },
            ],
            pitch_multiplier: Some(1.1),
        };
        let shared = SharedAudio {
            wind: Some(sample(22_050)),
            skid: None,
            collision: Some(Arc::new(tone(11_025, 1))),
            boost: Some(Arc::new(tone(48_000, 2))),
        };
        for rate in [44_100, 48_000] {
            let mut source = CommandWriter::default();
            source.set_engine_bank(Some(bank(22_050)));
            source.play_gear_shift();
            source.set_shared_audio(shared.clone());
            source.set_engine_bank(None);

            let mut direct = CommandWriter::default();
            let resampled = bank(22_050);
            direct.set_engine_bank(Some(EngineBank {
                layers: resampled
                    .layers
                    .into_iter()
                    .map(|layer| EngineLayer {
                        sample: AudioSample {
                            pcm: Arc::new(layer.sample.pcm.resampled(rate)),
                            loop_points: layer.sample.loop_points,
                        },
                        ..layer
                    })
                    .collect(),
                ..resampled
            }));
            direct.play_gear_shift();
            direct.set_shared_audio(SharedAudio {
                wind: shared.wind.as_ref().map(|s| AudioSample {
                    pcm: Arc::new(s.pcm.resampled(rate)),
                    loop_points: s.loop_points,
                }),
                skid: None,
                collision: shared.collision.as_ref().map(|p| Arc::new(p.resampled(rate))),
                boost: shared.boost.as_ref().map(|p| Arc::new(p.resampled(rate))),
            });
            direct.set_engine_bank(None);

            let job = resample_job(rate, &source.take());
            assert_eq!(run_resample_job(&job).unwrap(), direct.take());
        }
        assert!(run_resample_job(&[1, 2]).is_err());
        assert!(run_resample_job(&[0x44, 0xac, 0, 0, 250]).is_err());
        assert_eq!(run_resample_job(&resample_job(48_000, &[])).unwrap(), Vec::<u8>::new());
    }
}
