//! The device on another thread: [`Command`]s and ended one-shots as bytes, for the browser's audio worklet
//! (`fr3-audio-worklet`). All numbers are little-endian.

use std::sync::Arc;

use super::device::{Command, Sample};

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
        _ => return None,
    })
}

/// Ended one-shots, as the worklet sends them: pairs of the buffer and the number of its start.
pub fn read_ended(bytes: &[u8]) -> impl Iterator<Item = (u32, u32)> + '_ {
    let word = |b: &[u8]| b.iter().rev().fold(0, |n, &b| n << 8 | u32::from(b));
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(move |b| (word(&b[..4]), word(&b[4..])))
}
