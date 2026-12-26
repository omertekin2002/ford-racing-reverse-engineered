//! The device on another thread: [`Command`]s and ended one-shots as bytes, for the browser's audio worklet
//! (`fr3-audio-worklet`). All numbers are little-endian.

use std::sync::Arc;

use super::device::{Command, Sample};
use super::stream::{Loudness, Order};

/// Appends the bytes of a command.
pub fn write(command: &Command, out: &mut Vec<u8>) {
    let mut put = |tag: u8, words: &[u32]| {
        out.push(tag);
        words.iter().for_each(|w| out.extend(w.to_le_bytes()));
    };
    match command {
        Command::Sample(id, s) => {
            put(
                0,
                &[
                    *id,
                    s.rate,
                    u32::from(s.channels),
                    u32::from(s.effects),
                    s.pcm.len() as u32,
                ],
            );
            s.pcm.iter().for_each(|x| out.extend(x.to_le_bytes()));
        }
        Command::Buffer(id, sample) => put(1, &[*id, *sample]),
        Command::Clear => put(2, &[]),
        Command::Play {
            buffer,
            looped,
            rewind,
            start,
        } => {
            put(3, &[*buffer, u32::from(*looped), u32::from(*rewind), *start]);
        }
        Command::Stop(id) => put(4, &[*id]),
        Command::Rewind(id) => put(5, &[*id]),
        Command::Volume(id, level) => put(6, &[*id, *level as u32]),
        Command::Pan(id, level) => put(7, &[*id, *level as u32]),
        Command::Frequency(id, frequency) => put(8, &[*id, *frequency]),
        Command::Reverb(id, on) => put(9, &[*id, u32::from(*on)]),
        Command::Focus(focused) => put(16, &[u32::from(*focused)]),
        Command::Stream(id, order) => match order {
            Order::Open { rate, loudness } => {
                let [kind, left, right] = loudness_words(loudness);
                put(10, &[*id, *rate, kind, left, right]);
            }
            Order::Data { number, channels, pcm } => {
                put(11, &[*id, *number, u32::from(*channels), pcm.len() as u32]);
                pcm.iter().for_each(|x| out.extend(x.to_le_bytes()));
            }
            Order::Run { wait } => put(12, &[*id, *wait]),
            Order::Pause => put(13, &[*id]),
            Order::Stop { wait } => put(14, &[*id, *wait]),
            Order::Loudness(loudness) => {
                let [kind, left, right] = loudness_words(loudness);
                put(15, &[*id, kind, left, right]);
            }
        },
    }
}

fn loudness_words(loudness: &Loudness) -> [u32; 3] {
    match loudness {
        Loudness::Level(level) => [0, *level as u32, 0],
        Loudness::Voice([left, right]) => [1, *left as u32, *right as u32],
    }
}

fn loudness(kind: u32, left: u32, right: u32) -> Loudness {
    match kind {
        0 => Loudness::Level(left as i32),
        _ => Loudness::Voice([left as i32, right as i32]),
    }
}

/// Reads one command and moves `bytes` behind it. `None` when the bytes are not a command.
pub fn read(bytes: &mut &[u8]) -> Option<Command> {
    let (&tag, rest) = bytes.split_first()?;
    *bytes = rest;
    let mut word = || {
        let (word, rest) = bytes.split_first_chunk::<4>()?;
        *bytes = rest;
        Some(u32::from_le_bytes(*word))
    };
    Some(match tag {
        0 => {
            let (id, rate, channels, effects, len) = (word()?, word()?, word()?, word()?, word()? as usize);
            let pcm = bytes.get(..len.checked_mul(2)?)?;
            let sample = Sample {
                rate,
                channels: u8::try_from(channels).ok().filter(|c| matches!(c, 1 | 2))?,
                effects: effects != 0,
                pcm: pcm.as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect(),
            };
            *bytes = &bytes[2 * len..];
            Command::Sample(id, Arc::new(sample))
        }
        1 => Command::Buffer(word()?, word()?),
        2 => Command::Clear,
        3 => Command::Play {
            buffer: word()?,
            looped: word()? != 0,
            rewind: word()? != 0,
            start: word()?,
        },
        4 => Command::Stop(word()?),
        5 => Command::Rewind(word()?),
        6 => Command::Volume(word()?, word()? as i32),
        7 => Command::Pan(word()?, word()? as i32),
        8 => Command::Frequency(word()?, word()?),
        9 => Command::Reverb(word()?, word()? != 0),
        10 => {
            let (id, rate) = (word()?, word()?);
            let loudness = loudness(word()?, word()?, word()?);
            Command::Stream(id, Order::Open { rate, loudness })
        }
        11 => {
            let (id, number, channels, len) = (word()?, word()?, word()?, word()? as usize);
            let pcm = bytes.get(..len.checked_mul(2)?)?;
            let data = Order::Data {
                number,
                channels: u8::try_from(channels).ok().filter(|c| matches!(c, 1 | 2))?,
                pcm: Arc::new(pcm.as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect()),
            };
            *bytes = &bytes[2 * len..];
            Command::Stream(id, data)
        }
        12 => Command::Stream(word()?, Order::Run { wait: word()? }),
        13 => Command::Stream(word()?, Order::Pause),
        14 => Command::Stream(word()?, Order::Stop { wait: word()? }),
        15 => Command::Stream(word()?, Order::Loudness(loudness(word()?, word()?, word()?))),
        16 => Command::Focus(word()? != 0),
        _ => return None,
    })
}

/// What has ended ([`super::device::Device::take_ended`]), as the worklet sends it: pairs of numbers.
pub fn read_ended(bytes: &[u8]) -> impl Iterator<Item = (u32, u32)> + '_ {
    let word = |b: &[u8]| b.iter().rev().fold(0, |n, &b| n << 8 | u32::from(b));
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(move |b| (word(&b[..4]), word(&b[4..])))
}
