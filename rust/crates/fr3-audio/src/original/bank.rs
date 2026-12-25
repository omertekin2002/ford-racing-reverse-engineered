//! Sample banks, `SND/<name>.SPC` (0x472f50).

use std::sync::Arc;

use super::Files;
use super::device::Sample;

/// Bytes of a record in the table of a bank.
const RECORD: usize = 0x4c;

/// Bit of a sample's flags: it may carry effects (reverb).
const EFFECTS: u32 = 4;

/// One sample of a bank. There are no loop points: a sample is always played from its first to its last frame.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Whole, compared exactly (0x4730b0).
    pub name: String,
    /// The sound itself.
    pub sample: Arc<Sample>,
}

/// A bank.
#[derive(Clone, Debug, Default)]
pub struct Bank {
    entries: Vec<Entry>,
}

impl Bank {
    /// Reads a bank by its path; an empty bank when the file does not exist, as the original goes on without it.
    pub fn load(files: &Files, path: &str) -> Result<Self, String> {
        match files(path) {
            Some(file) => Self::parse(&file).ok_or_else(|| format!("{path}: broken sample bank")),
            None => Ok(Self::default()),
        }
    }

    /// Reads the content of a bank.
    pub fn parse(file: &[u8]) -> Option<Self> {
        let count = u32_at(file, 0)? as usize;
        let data = file.get(count.checked_mul(RECORD)?.checked_add(4)?..)?;
        let mut entries = Vec::with_capacity(count);
        for record in file[4..].as_chunks::<RECORD>().0.iter().take(count) {
            let name = record[..0x40].split(|&b| b == 0).next()?;
            let (flags, offset, size) = (u32_at(record, 0x40)?, u32_at(record, 0x44)?, u32_at(record, 0x48)?);
            let wave = data.get(offset as usize..)?.get(..size as usize)?;
            entries.push(Entry {
                name: String::from_utf8_lossy(name).into_owned(),
                sample: Arc::new(wave_file(wave, flags & EFFECTS != 0)?),
            });
        }
        Some(Self { entries })
    }

    /// 0x4730b0: a sample by its name.
    pub fn find(&self, name: &str) -> Option<&Arc<Sample>> {
        self.entries.iter().find(|e| e.name == name).map(|e| &e.sample)
    }

    /// All samples.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}

/// The `fmt ` and `data` chunks of a 16-bit PCM file; other chunks are not looked at.
fn wave_file(file: &[u8], effects: bool) -> Option<Sample> {
    let mut rest = file.get(12..)?;
    let mut format = None;
    loop {
        let size = u32_at(rest, 4)? as usize;
        let body = rest.get(8..)?;
        let chunk = &body[..size.min(body.len())];
        match &rest[..4] {
            b"fmt " => {
                let bits = u16::from_le_bytes([*chunk.get(14)?, *chunk.get(15)?]);
                format = Some((u16::from_le_bytes([chunk[2], chunk[3]]), u32_at(chunk, 4)?, bits));
            }
            b"data" => {
                let (channels @ 1..=2, rate, 16) = format? else {
                    return None;
                };
                let pcm = chunk
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&b| i16::from_le_bytes(b))
                    .collect();
                return Some(Sample {
                    rate,
                    channels: channels as u8,
                    effects,
                    pcm,
                });
            }
            _ => {}
        }
        rest = body.get(size + (size & 1)..)?;
    }
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
