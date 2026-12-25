//! Movies (`music-speech-movies.md` 4). Task: video.
//!
//! The game's movies are ASF files with WMV3 pictures and WMA sound. Everything is decoded in software from bytes.
#![deny(missing_docs)]

pub mod asf;
pub mod wma;
pub mod wmv;

/// Why a movie cannot be decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

/// A decoded picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    /// Presentation time, ms.
    pub time_ms: u32,
    /// Y, U and V planes, 4:2:0, without padding.
    pub planes: [Vec<u8>; 3],
}

/// A movie being decoded.
#[derive(Debug)]
pub struct Movie {}

impl Movie {
    /// Reads the headers of a `.wmv` file.
    pub fn open(file: Vec<u8>) -> Result<Self, Error> {
        let _ = file;
        todo!("video")
    }

    /// Width and height.
    pub fn size(&self) -> (u32, u32) {
        todo!("video")
    }

    /// Sample rate and number of channels, or `None` without sound.
    pub fn audio_format(&self) -> Option<(u32, u16)> {
        todo!("video")
    }

    /// Length, ms.
    pub fn duration_ms(&self) -> u32 {
        todo!("video")
    }

    /// The next picture.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, Error> {
        todo!("video")
    }

    /// The next block of interleaved samples.
    pub fn next_audio(&mut self) -> Result<Option<Vec<f32>>, Error> {
        todo!("video")
    }
}
