//! Movies (`music-speech-movies.md` 4) and the decoder of the music (2 there).
//!
//! The files are ASF with WMV1 pictures (two of them, the same black film twice: WMV3) and WMA 2 sound. Everything is
//! decoded in software from bytes and gives the same on every target. [`Movie`] hands out pictures and sound one after
//! the other; [`Player`] picks the picture for a time; [`Sound`] is the sound alone, which also plays the `.WMA` music.
//!
//! The formats are not documented by Microsoft (but for ASF and WMV3). The code follows the description that FFmpeg 6.1.1
//! gives of them with its source (LGPL 2.1 or later; the code tables are taken from it), and the tests compare with its
//! output. What is known of Microsoft's own decoders, which the game used, is in `music-speech-movies.md` 4.1.
#![deny(missing_docs)]

mod asf;
mod bits;
mod coefficients;
mod picture;
mod wma;
mod wma_tables;
mod wmv1;
mod wmv1_tables;
mod wmv3;
mod wmv3_tables;

use std::fmt;

use asf::{Asf, Format, Object};
pub use picture::Picture;

/// Why a file cannot be decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl Error {
    fn new(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// A picture with its time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    /// Presentation time from the start of the movie, ms.
    pub time_ms: u32,
    /// What to show.
    pub picture: Picture,
}

/// A piece of sound with its time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Samples {
    /// Presentation time of the first sample from the start of the movie, in seconds.
    pub time: f64,
    /// Samples from -1.0 to 32767 / 32768, the channels in turn. All are multiples of 1 / 32768: Microsoft's decoder gives
    /// 16 bits, rounded to the nearest value and limited.
    pub samples: Vec<f32>,
}

#[derive(Clone, Debug)]
enum VideoDecoder {
    Wmv1(Box<wmv1::Decoder>),
    Wmv3(Box<wmv3::Decoder>),
}

#[derive(Clone, Debug)]
struct VideoTrack {
    stream: usize,
    size: (u32, u32),
    decoder: VideoDecoder,
    /// Number of pictures decoded.
    next: usize,
}

#[derive(Clone, Debug)]
struct SoundTrack {
    stream: usize,
    channels: u16,
    rate: u32,
    decoder: wma::Decoder,
    /// Number of media objects decoded.
    next: usize,
    finished: bool,
    /// Number of samples of each channel handed out.
    position: u64,
}

impl SoundTrack {
    fn open(file: &Asf) -> Result<Option<Self>, Error> {
        let track = file
            .streams
            .iter()
            .enumerate()
            .find_map(|(stream, found)| match found.format {
                Format::Audio { channels, rate, .. } => Some((stream, &found.format, channels, rate)),
                Format::Video { .. } => None,
            });
        let Some((stream, format, channels, rate)) = track else {
            return Ok(None);
        };
        let decoder = wma::Decoder::new(format)?;
        Ok(Some(Self {
            stream,
            channels,
            rate,
            decoder,
            next: 0,
            finished: false,
            position: 0,
        }))
    }

    fn next(&mut self, file: &Asf) -> Result<Option<Samples>, Error> {
        let objects = &file.streams[self.stream].objects;
        while !self.finished {
            let samples = if let Some(object) = objects.get(self.next) {
                self.next += 1;
                self.decoder.decode(&file.read(object))?
            } else {
                self.finished = true;
                self.decoder.finish()
            };
            if !samples.is_empty() {
                // The times of the later objects are those of the decoder's input, which is ahead by the frame it holds
                // back. So the first one counts, and the samples from there on.
                let start = f64::from(objects.first().map_or(0, |object| object.time_ms)) / 1000.0;
                let time = start + self.position as f64 / f64::from(self.rate);
                self.position += (samples.len() / usize::from(self.channels)) as u64;
                let samples = samples.into_iter().map(sixteen_bits).collect();
                return Ok(Some(Samples { time, samples }));
            }
        }
        Ok(None)
    }
}

/// Rounds and limits a sample to what fits into 16 bits.
fn sixteen_bits(sample: f32) -> f32 {
    (sample * 32768.0).round().clamp(-32768.0, 32767.0) / 32768.0
}

/// A movie being decoded: pictures and sound, each one after the other and independent of each other.
#[derive(Clone, Debug)]
pub struct Movie {
    file: Asf,
    video: VideoTrack,
    sound: Option<SoundTrack>,
}

impl Movie {
    /// Reads the headers of a `.wmv` file and finds everything in it. Nothing is decoded yet.
    pub fn open(file: Vec<u8>) -> Result<Self, Error> {
        let file = Asf::open(file)?;
        let video = file
            .streams
            .iter()
            .enumerate()
            .find_map(|(stream, found)| match &found.format {
                Format::Video {
                    codec,
                    width,
                    height,
                    extra,
                } => Some((stream, codec, *width, *height, extra)),
                Format::Audio { .. } => None,
            });
        let (stream, codec, width, height, extra) = video.ok_or_else(|| Error::new("the movie has no pictures"))?;
        if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
            return Err(Error::new("illegal size of a movie"));
        }
        let decoder = match codec {
            b"WMV1" => VideoDecoder::Wmv1(Box::new(wmv1::Decoder::new(width as usize, height as usize))),
            b"WMV3" => VideoDecoder::Wmv3(Box::new(wmv3::Decoder::new(width as usize, height as usize, extra)?)),
            _ => return Err(Error(format!("unknown video codec {}", codec.escape_ascii()))),
        };
        let sound = SoundTrack::open(&file)?;
        Ok(Self {
            file,
            video: VideoTrack {
                stream,
                size: (width, height),
                decoder,
                next: 0,
            },
            sound,
        })
    }

    /// Width and height.
    pub fn size(&self) -> (u32, u32) {
        self.video.size
    }

    /// Sample rate and number of channels, or `None` without sound.
    pub fn audio_format(&self) -> Option<(u32, u16)> {
        self.sound.as_ref().map(|sound| (sound.rate, sound.channels))
    }

    fn pictures(&self) -> &[Object] {
        &self.file.streams[self.video.stream].objects
    }

    /// Number of pictures.
    pub fn frame_count(&self) -> usize {
        self.pictures().len()
    }

    /// Time until the last picture has been shown for as long as the pictures before it on average, ms.
    ///
    /// Not the length in the header of the file, which is seconds more than there is (`music-speech-movies.md` 4.1). The sound
    /// ends some ms later: [`Movie::sound_end_ms`].
    pub fn duration_ms(&self) -> u32 {
        let (Some(first), Some(last)) = (self.pictures().first(), self.pictures().last()) else {
            return 0;
        };
        let gaps = (self.frame_count() as u32 - 1).max(1);
        last.time_ms + ((last.time_ms - first.time_ms) + gaps / 2) / gaps
    }

    /// Time at which the last sample has been played, ms, rounded up; 0 without sound. Decodes the rest of the sound to find it,
    /// but leaves [`Movie::next_audio`] where it is.
    pub fn sound_end_ms(&self) -> Result<u32, Error> {
        let Some(mut sound) = self.sound.clone() else {
            return Ok(0);
        };
        while sound.next(&self.file)?.is_some() {}
        let start = self.file.streams[sound.stream]
            .objects
            .first()
            .map_or(0, |object| object.time_ms);
        Ok(start + (sound.position * 1000).div_ceil(u64::from(sound.rate)) as u32)
    }

    /// Presentation time of the next picture, ms; `None` after the last one.
    pub fn next_time_ms(&self) -> Option<u32> {
        self.pictures().get(self.video.next).map(|object| object.time_ms)
    }

    /// Decodes the next picture; `None` after the last one.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, Error> {
        let Some(object) = self.file.streams[self.video.stream].objects.get(self.video.next) else {
            return Ok(None);
        };
        self.video.next += 1;
        let data = self.file.read(object);
        let picture = match &mut self.video.decoder {
            VideoDecoder::Wmv1(decoder) => decoder.decode(&data)?,
            VideoDecoder::Wmv3(decoder) => decoder.decode(&data)?,
        };
        Ok(Some(Frame {
            time_ms: object.time_ms,
            picture,
        }))
    }

    /// Decodes the next piece of sound, up to half a second; `None` at the end or without sound.
    pub fn next_audio(&mut self) -> Result<Option<Samples>, Error> {
        self.sound.as_mut().map_or(Ok(None), |sound| sound.next(&self.file))
    }
}

/// Shows a movie by the clock, as the original's DirectShow graph does.
///
/// The graph is reader, decoder, sample grabber, null renderer (`create_wmv_graph` in `getkey.dll`), and the game copies
/// what the grabber holds (0x426e80). The renderer keeps each picture until its time has come, and only then does the next
/// one pass the grabber. So the game shows every picture **one early**: from the time of the picture before it.
#[derive(Clone, Debug)]
pub struct Player {
    movie: Movie,
    shown: Option<Frame>,
    end_ms: u32,
}

impl Player {
    /// Starts at the beginning.
    pub fn new(movie: Movie) -> Result<Self, Error> {
        let last = movie.pictures().last().map_or(0, |object| object.time_ms);
        let end_ms = last.max(movie.sound_end_ms()?);
        Ok(Self {
            movie,
            shown: None,
            end_ms,
        })
    }

    /// The movie, for its sound. Taking pictures from it makes the player miss them.
    pub fn movie(&mut self) -> &mut Movie {
        &mut self.movie
    }

    /// Goes on to `time_ms` after the start. Gives the picture to show if it is a new one. It stays until the next one.
    pub fn advance(&mut self, time_ms: u32) -> Result<Option<&Frame>, Error> {
        let mut new = false;
        // The renderer lets the next picture through when the time of the one that it holds has come.
        while self.shown.as_ref().is_none_or(|held| held.time_ms <= time_ms) {
            let Some(next) = self.movie.next_frame()? else { break };
            self.shown = Some(next);
            new = true;
        }
        Ok(self.shown.as_ref().filter(|_| new))
    }

    /// The picture on the screen; `None` before the first one.
    pub fn picture(&self) -> Option<&Frame> {
        self.shown.as_ref()
    }

    /// Length, ms: when the original gets EC_COMPLETE and leaves its loop (0x42ffb0). That is the end of the sound or the
    /// time of the last picture, whichever is later: a DirectShow renderer does not wait for the end of the last sample
    /// when that is less than 50 ms away.
    pub fn duration_ms(&self) -> u32 {
        self.end_ms
    }
}

/// The sound of a file being decoded: a `.WMA` track of the music, or a movie.
#[derive(Clone, Debug)]
pub struct Sound {
    file: Asf,
    track: SoundTrack,
}

impl Sound {
    /// Reads the headers and finds everything in the file. Nothing is decoded yet.
    pub fn open(file: Vec<u8>) -> Result<Self, Error> {
        let file = Asf::open(file)?;
        let track = SoundTrack::open(&file)?.ok_or_else(|| Error::new("the file has no sound"))?;
        Ok(Self { file, track })
    }

    /// Samples per second.
    pub fn rate(&self) -> u32 {
        self.track.rate
    }

    /// Number of channels.
    pub fn channels(&self) -> u16 {
        self.track.channels
    }

    /// Decodes the next piece, up to half a second; `None` at the end.
    pub fn next_samples(&mut self) -> Result<Option<Samples>, Error> {
        self.track.next(&self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::sixteen_bits;

    #[test]
    fn samples_have_sixteen_bits() {
        let steps = [
            (0.4, 0.0),
            (0.6, 1.0),
            (-5208.7, -5209.0),
            (40000.0, 32767.0),
            (-50000.0, -32768.0),
        ];
        for (value, expected) in steps {
            assert_eq!(sixteen_bits(value / 32768.0) * 32768.0, expected);
        }
    }
}
