//! FR3's resource wrapper: a little-endian `u32` output size followed by an RFC 1950 zlib stream. Ports
//! `hasFr3Wrapper` and `unpackFr3Resource` from `engine/src/vfs/zlib.ts`.

use std::borrow::Cow;

use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::inflate_flags::{
    TINFL_FLAG_COMPUTE_ADLER32, TINFL_FLAG_PARSE_ZLIB_HEADER, TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
};
use miniz_oxide::inflate::core::{DecompressorOxide, decompress};

use crate::Error;

const MAX_TRAILING_INFLATE_BYTES: usize = 64 * 1024 * 1024;
const HARD_INFLATE_CAP_BYTES: usize = 256 * 1024 * 1024;

/// Whether `bytes` is at least 12 bytes long and has a valid RFC 1950 header at offset 4.
pub fn has_fr3_wrapper(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    let (cmf, flg) = (u32::from(bytes[4]), u32::from(bytes[5]));
    cmf & 0x0f == 8 && cmf >> 4 <= 7 && ((cmf << 8) | flg) % 31 == 0
}

/// Inflates an FR3 resource, or returns `bytes` unchanged when it has no wrapper.
///
/// A stream that ends exactly at the end of the input must inflate to its declared size. A stream followed by
/// trailing junk is the TypeScript fallback's case (`DecompressionStream` rejects trailing junk): its declared
/// size may be stale, so it only has to fit the fallback cap. Either way the deflate data and its Adler-32
/// trailer must be valid.
pub fn unpack_fr3_resource(bytes: &[u8]) -> Result<Cow<'_, [u8]>, Error> {
    if !has_fr3_wrapper(bytes) {
        return Ok(Cow::Borrowed(bytes));
    }
    let declared = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let stream = &bytes[4..];
    let cap = fallback_cap(declared);
    // One byte past the larger limit, so output over the limit is reported rather than cut off.
    let (output, consumed) = inflate_zlib(stream, declared.max(cap).saturating_add(1))?;
    let actual = output.len();
    if consumed < stream.len() {
        if actual > cap {
            return Err(Error::TooLarge { limit: cap });
        }
    } else if actual > declared {
        return Err(Error::ExceedsDeclaredSize { declared, actual });
    } else if actual < declared {
        return Err(Error::SizeMismatch { declared, actual });
    }
    Ok(Cow::Owned(output))
}

/// The most a stream with trailing junk may inflate to: `min(max(declared, 64 MiB), 256 MiB)`.
fn fallback_cap(declared: usize) -> usize {
    declared.clamp(MAX_TRAILING_INFLATE_BYTES, HARD_INFLATE_CAP_BYTES)
}

/// Inflates one zlib stream into at most `limit` bytes and returns the output with the number of input bytes
/// the stream used, Adler-32 trailer included.
fn inflate_zlib(stream: &[u8], limit: usize) -> Result<(Vec<u8>, usize), Error> {
    const FLAGS: u32 =
        TINFL_FLAG_PARSE_ZLIB_HEADER | TINFL_FLAG_COMPUTE_ADLER32 | TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let mut state = Box::<DecompressorOxide>::default();
    // Grow from a guess so a forged size prefix cannot force a large allocation up front.
    let mut output = vec![0; limit.min(stream.len().saturating_mul(4).max(1024))];
    let (mut in_pos, mut out_pos) = (0, 0);
    loop {
        let (status, read, written) = decompress(&mut state, &stream[in_pos..], &mut output, out_pos, FLAGS);
        in_pos += read;
        out_pos += written;
        match status {
            TINFLStatus::Done => {
                output.truncate(out_pos);
                return Ok((output, in_pos));
            }
            TINFLStatus::HasMoreOutput if output.len() < limit => {
                output.resize(output.len().saturating_mul(2).min(limit), 0);
            }
            TINFLStatus::HasMoreOutput => return Err(Error::TooLarge { limit: limit - 1 }),
            TINFLStatus::NeedsMoreInput | TINFLStatus::FailedCannotMakeProgress => {
                return Err(Error::Truncated);
            }
            TINFLStatus::Adler32Mismatch => return Err(Error::Adler32Mismatch),
            _ => return Err(Error::CorruptDeflate),
        }
    }
}

/// Reads a wrapped resource piece by piece: for one that is much larger than what is wanted of it. A copy goes on from the same place, so a place that
/// was reached once can be read from again.
#[derive(Clone)]
pub struct Unpacker {
    state: Box<DecompressorOxide>,
    /// Place in the packed bytes.
    at: usize,
    /// The unpacked bytes before the next one, which the stream refers to.
    window: Vec<u8>,
    done: bool,
}

/// How far back a zlib stream refers.
const WINDOW: usize = 32 * 1024;

impl Unpacker {
    /// At the start of a resource; `None` when it has no wrapper.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        has_fr3_wrapper(bytes).then(|| Self {
            state: Box::default(),
            at: 4,
            window: Vec::new(),
            done: false,
        })
    }

    /// The next `size` bytes, fewer at the end of the resource. `bytes` is the resource of [`Unpacker::new`].
    pub fn read(&mut self, bytes: &[u8], size: usize) -> Result<Vec<u8>, Error> {
        const FLAGS: u32 =
            TINFL_FLAG_PARSE_ZLIB_HEADER | TINFL_FLAG_COMPUTE_ADLER32 | TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
        let before = self.window.len();
        let mut output = std::mem::take(&mut self.window);
        output.resize(before + size, 0);
        let mut end = before;
        while end < output.len() && !self.done {
            let rest = bytes.get(self.at..).unwrap_or_default();
            let (status, read, written) = decompress(&mut self.state, rest, &mut output, end, FLAGS);
            self.at += read;
            end += written;
            match status {
                TINFLStatus::Done => self.done = true,
                TINFLStatus::HasMoreOutput => {}
                TINFLStatus::NeedsMoreInput | TINFLStatus::FailedCannotMakeProgress => return Err(Error::Truncated),
                TINFLStatus::Adler32Mismatch => return Err(Error::Adler32Mismatch),
                _ => return Err(Error::CorruptDeflate),
            }
        }
        output.truncate(end);
        self.window = output[end.saturating_sub(WINDOW)..].to_vec();
        output.drain(..before);
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::deflate::compress_to_vec_zlib;

    fn packet(declared: usize, stream: &[u8], junk: &[u8]) -> Vec<u8> {
        [&(declared as u32).to_le_bytes()[..], stream, junk].concat()
    }

    fn unpack(bytes: &[u8]) -> Result<Vec<u8>, Error> {
        unpack_fr3_resource(bytes).map(Cow::into_owned)
    }

    fn payload() -> Vec<u8> {
        let mut data = "FR3 Shuffle trailing junk regression payload ".repeat(64).into_bytes();
        data.extend(0..=255u8);
        data
    }

    #[test]
    fn pieces_are_those_of_the_whole() {
        let data: Vec<u8> = (0..300_000u32)
            .map(|i| (i.wrapping_mul(i) >> 7) as u8 & if i % 5000 < 2500 { 3 } else { 0xff })
            .collect();
        let packed = packet(data.len(), &compress_to_vec_zlib(&data, 6), &[]);
        let mut reader = Unpacker::new(&packed).unwrap();
        let mut places = Vec::new();
        let mut at = 0;
        for size in [16, 5, 40_000, 0, 1, 100_000, 60_000, 99_978, 10] {
            places.push((at, size, reader.clone()));
            let piece = reader.read(&packed, size).unwrap();
            assert_eq!(piece, data[at..(at + size).min(data.len())]);
            at = (at + size).min(data.len());
        }
        assert_eq!(at, data.len());
        for (at, size, mut reader) in places.into_iter().rev() {
            let piece = reader.read(&packed, size).unwrap();
            assert_eq!(piece, data[at..(at + size).min(data.len())]);
        }
        assert!(Unpacker::new(b"no wrapper at all").is_none());
        let cut = &packed[..packed.len() / 2];
        assert!(matches!(
            Unpacker::new(cut).unwrap().read(cut, data.len()),
            Err(Error::Truncated)
        ));
    }

    #[test]
    fn detects_the_wrapper() {
        let plain = b"plain resource";
        assert!(!has_fr3_wrapper(plain));
        assert!(matches!(unpack_fr3_resource(plain), Ok(Cow::Borrowed(b)) if b == plain));
        let wrapped = packet(18, &compress_to_vec_zlib(b"synthetic resource", 6), &[]);
        assert!(has_fr3_wrapper(&wrapped));
        assert!(!has_fr3_wrapper(&wrapped[..11]));
        let mut bad_check = wrapped.clone();
        bad_check[5] ^= 1;
        assert!(!has_fr3_wrapper(&bad_check));
    }

    #[test]
    fn round_trips_at_several_levels_and_checks_the_declared_size() {
        let text = b"synthetic resource";
        for level in [0, 1, 6, 9] {
            let stream = compress_to_vec_zlib(text, level);
            assert_eq!(unpack(&packet(text.len(), &stream, &[])).unwrap(), text);
        }
        assert_eq!(unpack(&packet(0, &compress_to_vec_zlib(b"", 6), &[])).unwrap(), b"");
        let stream = compress_to_vec_zlib(text, 6);
        let short = unpack(&packet(text.len() - 1, &stream, &[]));
        assert!(matches!(
            short,
            Err(Error::ExceedsDeclaredSize {
                declared: 17,
                actual: 18
            })
        ));
        let long = unpack(&packet(text.len() + 1, &stream, &[]));
        assert!(matches!(
            long,
            Err(Error::SizeMismatch {
                declared: 19,
                actual: 18
            })
        ));
        let truncated = packet(text.len(), &stream, &[]);
        assert!(matches!(
            unpack(&truncated[..truncated.len() - 1]),
            Err(Error::Truncated)
        ));
    }

    #[test]
    fn falls_back_on_trailing_junk_and_stale_sizes_but_rejects_corruption() {
        let payload = payload();
        let junk = [0xa5; 1024];
        for level in [0, 1, 6, 9] {
            let stream = compress_to_vec_zlib(&payload, level);
            for declared in [payload.len(), payload.len() + 50_000, payload.len() - 100] {
                assert_eq!(unpack(&packet(declared, &stream, &junk)).unwrap(), payload);
            }
            let mut bad_adler = packet(payload.len() + 100, &stream, &junk);
            bad_adler[4 + stream.len() - 1] ^= 0xff;
            assert!(matches!(unpack(&bad_adler), Err(Error::Adler32Mismatch)));
        }
        let empty = packet(1234, &compress_to_vec_zlib(b"", 6), &junk);
        assert_eq!(unpack(&empty).unwrap(), b"");
        let mut bad_deflate = packet(payload.len(), &compress_to_vec_zlib(&payload, 6), &junk);
        bad_deflate[6] ^= 0xff;
        bad_deflate[7] ^= 0xff;
        assert!(unpack(&bad_deflate).is_err());
    }

    #[test]
    fn caps_trailing_junk_output_like_the_typescript_fallback() {
        assert_eq!(fallback_cap(0), MAX_TRAILING_INFLATE_BYTES);
        assert_eq!(fallback_cap(100 << 20), 100 << 20);
        assert_eq!(fallback_cap(u32::MAX as usize), HARD_INFLATE_CAP_BYTES);
        let stream = compress_to_vec_zlib(&[0; 4096], 6);
        assert!(matches!(inflate_zlib(&stream, 4097), Ok((out, _)) if out.len() == 4096));
        assert!(matches!(
            inflate_zlib(&stream, 4000),
            Err(Error::TooLarge { limit: 3999 })
        ));
    }
}
