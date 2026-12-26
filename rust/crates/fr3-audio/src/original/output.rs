//! Plays a [`Device`] through cpal: a native device, or WebAudio in the browser.
//!
//! The callback locks the device once per buffer; the game holds the lock only while it hands over the calls of a pass, so
//! that one pass is heard as a whole.

use std::sync::{Arc, Mutex, PoisonError};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};

use super::device::{Device, SharedDevice};

/// Frames in one piece of work of the callback.
const CHUNK: usize = 512;

/// An open stream. A native one that is lost, because its device was unplugged or the system has got another default device, is opened again on the default
/// device, as DirectSound does it for the original.
pub struct Output {
    device: SharedDevice,
    #[cfg(target_arch = "wasm32")]
    stream: cpal::Stream,
    #[cfg(not(target_arch = "wasm32"))]
    _keeper: keeper::Keeper,
}

impl Output {
    /// Opens the default device at its own rate. Without one the game goes on silently, as the original does.
    pub fn open() -> Result<Self, String> {
        let shared = Arc::new(Mutex::new(Device::new(48_000)));
        #[cfg(target_arch = "wasm32")]
        // a browser starts a context only from a key or a click: `resume` does it there
        return Ok(Self {
            stream: start(&shared, || {})?,
            device: shared,
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            let device = shared.clone();
            let keeper = keeper::Keeper::new(keeper::PAUSE, move |lost| {
                let stream = start(&shared, move || lost.tell())?;
                stream.play().map_err(|e| format!("audio stream start: {e}"))?;
                Ok(stream)
            })?;
            Ok(Self {
                device,
                _keeper: keeper,
            })
        }
    }

    /// The device, for [`super::Sound::with_device`].
    pub fn device(&self) -> SharedDevice {
        self.device.clone()
    }

    /// Starts to play, from the handler of a key or a click.
    #[cfg(target_arch = "wasm32")]
    pub fn resume(&self) -> Result<(), String> {
        self.stream.play().map_err(|e| format!("audio resume: {e}"))
    }
}

/// Opens the default device at its own rate, which `shared` then has too.
fn start(shared: &SharedDevice, lost: impl Fn() + Send + 'static) -> Result<cpal::Stream, String> {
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
    let rate = config.sample_rate;
    shared.lock().unwrap_or_else(PoisonError::into_inner).set_rate(rate);
    let shared = shared.clone();
    match format {
        SampleFormat::F32 => build::<f32>(&device, &config, shared, lost),
        SampleFormat::I16 => build::<i16>(&device, &config, shared, lost),
        SampleFormat::I32 => build::<i32>(&device, &config, shared, lost),
        SampleFormat::U16 => build::<u16>(&device, &config, shared, lost),
        other => Err(format!("unsupported audio sample format {other}")),
    }
}

/// The thread that has the stream. Not every system lets a stream go from one thread to another, so it is opened there each time.
#[cfg(not(target_arch = "wasm32"))]
mod keeper {
    use std::sync::mpsc::{self, RecvTimeoutError, Sender};
    use std::thread::JoinHandle;
    use std::time::Duration;

    /// Between a loss and the next try.
    pub const PAUSE: Duration = Duration::from_millis(500);

    enum Event {
        Lost,
        End,
    }

    /// Says that the stream plays no more.
    #[derive(Clone)]
    pub struct Lost(Sender<Event>);

    impl Lost {
        pub fn tell(&self) {
            // nobody hears it while the program ends
            let _ = self.0.send(Event::Lost);
        }
    }

    pub struct Keeper {
        events: Sender<Event>,
        thread: Option<JoinHandle<()>>,
    }

    impl Keeper {
        /// Opens a stream, and again after each loss. The error is that of the first time.
        pub fn new<S>(
            pause: Duration,
            mut open: impl FnMut(Lost) -> Result<S, String> + Send + 'static,
        ) -> Result<Self, String> {
            let (events, heard) = mpsc::channel();
            let (first, opened) = mpsc::channel();
            let lost = Lost(events.clone());
            let work = move || {
                let mut stream = match open(lost.clone()) {
                    Ok(stream) => {
                        let _ = first.send(Ok(()));
                        Some(stream)
                    }
                    Err(error) => return drop(first.send(Err(error))),
                };
                while let Ok(Event::Lost) = heard.recv() {
                    // what the old stream still says comes before the end of the pause
                    drop(stream.take());
                    while stream.is_none() {
                        match heard.recv_timeout(pause) {
                            Ok(Event::Lost) => {}
                            Err(RecvTimeoutError::Timeout) => {
                                stream = open(lost.clone())
                                    .inspect_err(|error| log::debug!("no sound yet: {error}"))
                                    .ok();
                            }
                            Ok(Event::End) | Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                }
            };
            let thread = std::thread::Builder::new().name("sound".to_owned()).spawn(work);
            let thread = Some(thread.map_err(|e| format!("audio thread: {e}"))?);
            opened.recv().map_err(|e| format!("audio thread: {e}"))??;
            Ok(Self { events, thread })
        }
    }

    impl Drop for Keeper {
        fn drop(&mut self) {
            let _ = self.events.send(Event::End);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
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

fn build<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    shared: SharedDevice,
    lost: impl Fn() + Send + 'static,
) -> Result<cpal::Stream, String>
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
            move |error| {
                log::warn!("audio stream error: {error}");
                // after any other error the stream goes on
                if matches!(
                    error.kind(),
                    ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated | ErrorKind::HostUnavailable
                ) {
                    lost();
                }
            },
            None,
        )
        .map_err(|e| format!("audio output stream: {e}"))
}

#[cfg(test)]
mod tests {
    use super::super::device::{Command, Device, Sample};
    use super::keeper::Keeper;
    use super::spread;
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    #[test]
    fn a_lost_stream_is_opened_again() {
        /// Says when it is closed.
        struct Stream(usize, mpsc::Sender<(&'static str, usize)>);
        impl Drop for Stream {
            fn drop(&mut self) {
                let _ = self.1.send(("closed", self.0));
            }
        }
        let (say, said) = mpsc::channel();
        let (give, given) = mpsc::channel();
        let mut count = 0;
        let keeper = Keeper::new(Duration::from_millis(20), move |lost| {
            count += 1;
            // the new device is not there at once
            if matches!(count, 2 | 3) {
                say.send(("no device", count)).unwrap();
                return Err("no device".to_owned());
            }
            say.send(("open", count)).unwrap();
            give.send(lost).unwrap();
            Ok(Stream(count, say.clone()))
        });
        let keeper = keeper.unwrap();
        let next = || said.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(next(), ("open", 1));
        let lost = given.recv().unwrap();
        // a stream may say it more than once
        lost.tell();
        lost.tell();
        for event in [("closed", 1), ("no device", 2), ("no device", 3), ("open", 4)] {
            assert_eq!(next(), event);
        }
        given.recv().unwrap().tell();
        assert_eq!(next(), ("closed", 4));
        assert_eq!(next(), ("open", 5));
        drop(keeper);
        assert_eq!(next(), ("closed", 5));
        let none = Keeper::new(Duration::ZERO, |_| Err::<(), _>("no device".to_owned()));
        assert_eq!(none.err().unwrap(), "no device");
    }

    /// A loop of a sample goes on where it was, equally high, when the next device of the system has another rate.
    #[test]
    fn another_rate_changes_no_pitch() {
        let pcm = (0..441).map(|i| if i % 63 < 31 { 9000 } else { -9000 }).collect();
        let sample = Sample {
            rate: 44_100,
            channels: 1,
            effects: false,
            pcm,
        };
        let mut device = Device::new(48_000);
        device.run(Command::Sample(1, Arc::new(sample)));
        device.run(Command::Buffer(0, 1));
        device.run(Command::Play {
            buffer: 0,
            looped: true,
            rewind: true,
            start: 1,
        });
        for rate in [48_000, 96_000, 44_100, 22_050] {
            device.set_rate(rate);
            let mut heard = vec![0.0; rate as usize * 2];
            device.render(&mut heard);
            let left: Vec<f32> = heard.iter().step_by(2).copied().collect();
            let waves = left.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!(waves.abs_diff(700) <= 3, "{waves} waves in a second at {rate}");
        }
    }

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
