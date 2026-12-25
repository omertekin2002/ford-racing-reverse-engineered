//! The WMA 2 decoder (Windows Media Audio 7 to 9, format 0x161), the sound of the films and of the music.
//!
//! Microsoft never published this format. This follows FFmpeg 6.1.1 (`wmadec.c`, `wma.c`). Covered is everything that the
//! game's films with sound and 41 music files use: blocks of variable length, frames that go on in the next block of the
//! file, 44100 and 48000 Hz. An error is what only much lower bit rates have: noise in place of the high bands, exponents
//! as line spectral pairs.

use std::f64::consts::PI;

use crate::Error;
use crate::asf::Format;
use crate::bits::{Bits, Codes};
use crate::wma_tables::*;

/// A frame has 2048 samples (up to 22050 Hz it would have fewer).
const FRAME_BITS: usize = 11;
const FRAME: usize = 1 << FRAME_BITS;
/// The smallest block has 128 samples.
const MIN_BLOCK_BITS: usize = 7;
/// Frames that the decoder is behind: the first two hold nothing.
const DELAY_FRAMES: usize = 2;
/// Exponents are sixteenths of a decade.
const EXPONENT_RANGE: std::ops::Range<i32> = -60..96;
/// Exponent before the first difference.
const FIRST_EXPONENT: i32 = 36;

/// Codes for a coefficient with the zeros before it: 0 is the escape, 1 the end.
#[derive(Clone, Debug)]
struct CoefficientCodes {
    codes: Codes,
    /// Zeros before the coefficient, and its value.
    values: Vec<(usize, f32)>,
}

impl CoefficientCodes {
    fn new(codes: &[u32], bits: &[u8], levels: &[u16]) -> Self {
        let values = levels.iter().zip(1u16..);
        let values = values.flat_map(|(&runs, level)| (0..usize::from(runs)).map(move |run| (run, f32::from(level))));
        Self {
            codes: Codes::new(codes, bits),
            values: [(0, 0.0); 2].into_iter().chain(values).collect(),
        }
    }

    /// Fills `out` with coefficients.
    fn read(&self, bits: &mut Bits, out: &mut [f32], run_bits: usize, level_bits: usize) -> Result<(), Error> {
        let mut place = 0;
        while place < out.len() {
            let value = match self
                .codes
                .read(bits)
                .ok_or_else(|| Error::new("illegal WMA coefficient"))?
            {
                0 => {
                    let level = bits.read(level_bits) as f32;
                    place += bits.read(run_bits) as usize;
                    level
                }
                1 => break,
                code => {
                    place += self.values[code].0;
                    self.values[code].1
                }
            };
            let value = if bits.flag() { value } else { -value };
            *out.get_mut(place)
                .ok_or_else(|| Error::new("too many WMA coefficients"))? = value;
            place += 1;
        }
        Ok(())
    }
}

/// What depends on the length of a block.
#[derive(Clone, Debug)]
struct BlockSize {
    /// Number of exponents, and so of coefficients.
    length: usize,
    /// Widths of the bands with one exponent each.
    bands: Vec<usize>,
    /// End of the coefficients; behind it is nothing.
    end: usize,
    /// First half of the sine window for an overlap of this length.
    window: Vec<f32>,
    transform: Transform,
}

/// The state of a channel.
#[derive(Clone, Debug)]
struct Channel {
    coded: bool,
    exponents: Vec<f32>,
    max_exponent: f32,
    /// Size of the block (as an index) that the exponents were made for.
    exponents_size: Option<usize>,
    coefficients: Vec<f32>,
    /// The current frame and the overlap into the next one.
    overlap: Vec<f32>,
}

/// The state of a stream.
#[derive(Clone, Debug)]
pub(crate) struct Decoder {
    /// Bytes in a block of the file.
    block: usize,
    has_reservoir: bool,
    has_variable_blocks: bool,
    /// Bits for the place where the first new frame of a block of the file begins.
    offset_bits: usize,
    /// Block lengths: the frame, a half, a quarter...
    sizes: Vec<BlockSize>,
    coefficient_codes: [CoefficientCodes; 2],
    exponent_codes: Codes,
    channels: Vec<Channel>,
    /// Indices into `sizes` of the last, the current and the next block; `None` when they are read anew.
    lengths: Option<(usize, usize, usize)>,
    /// Beginning of a frame that goes on in the next block of the file, and the bits of it that are used already.
    reservoir: Vec<u8>,
    reservoir_offset: usize,
    frames_to_drop: usize,
}

impl Decoder {
    pub(crate) fn new(format: &Format) -> Result<Self, Error> {
        let Format::Audio {
            codec: 0x161,
            channels,
            rate,
            bytes_per_second,
            block,
            extra,
        } = format
        else {
            return Err(Error::new("the sound is not WMA 2"));
        };
        let (channels, block, rate) = (usize::from(*channels), *block, *rate);
        if !(1..=2).contains(&channels) || !(44_100..=50_000).contains(&rate) || block == 0 || extra.len() < 6 {
            return Err(Error::new("a WMA format that no file of the game has"));
        }
        let flags = u16::from_le_bytes([extra[4], extra[5]]);
        if flags & 1 == 0 {
            return Err(Error::new("WMA with line spectral pairs: no file of the game has it"));
        }
        let has_variable_blocks = flags & 4 != 0;
        let bit_rate = bytes_per_second * 8;
        let size_count = if has_variable_blocks {
            let count = usize::from(flags >> 3 & 3) + 1 + if bit_rate / channels as u32 >= 32_000 { 2 } else { 0 };
            count.min(FRAME_BITS - MIN_BLOCK_BITS) + 1
        } else {
            1
        };

        // Bits per sample, and the same with the gain that two channels have together.
        let density = bit_rate as f32 / (channels as u32 * rate) as f32;
        let joint = if channels == 2 {
            (f64::from(density) * 1.6) as f32
        } else {
            density
        };
        let (coefficients, joint_coefficients) = if joint >= 1.16 {
            (
                CoefficientCodes::new(&COEF_4_CODES, &COEF_4_BITS, &COEF_4_LEVELS),
                CoefficientCodes::new(&COEF_5_CODES, &COEF_5_BITS, &COEF_5_LEVELS),
            )
        } else if joint >= 0.72 {
            (
                CoefficientCodes::new(&COEF_2_CODES, &COEF_2_BITS, &COEF_2_LEVELS),
                CoefficientCodes::new(&COEF_3_CODES, &COEF_3_BITS, &COEF_3_LEVELS),
            )
        } else {
            return Err(Error::new("a WMA bit rate lower than any of the game's files has"));
        };
        let bytes_per_frame = (f64::from(density * FRAME as f32) / 8.0 + 0.5) as u32;
        Ok(Self {
            block,
            has_reservoir: flags & 2 != 0,
            has_variable_blocks,
            offset_bits: bytes_per_frame.max(1).ilog2() as usize + 2 + 3,
            sizes: (0..size_count).map(|size| BlockSize::new(rate, size)).collect(),
            coefficient_codes: [coefficients, joint_coefficients],
            exponent_codes: Codes::new(&EXPONENT_CODES, &EXPONENT_BITS),
            channels: vec![
                Channel {
                    coded: false,
                    exponents: vec![0.0; FRAME],
                    max_exponent: 1.0,
                    exponents_size: None,
                    coefficients: vec![0.0; FRAME],
                    overlap: vec![0.0; FRAME * 2],
                };
                channels
            ],
            lengths: None,
            reservoir: Vec::new(),
            reservoir_offset: 0,
            frames_to_drop: DELAY_FRAMES,
        })
    }

    /// Decodes a media object: whole blocks of the file. Gives the finished samples, one channel after the other in turn.
    pub(crate) fn decode(&mut self, data: &[u8]) -> Result<Vec<f32>, Error> {
        let mut out = Vec::new();
        for block in data.chunks_exact(self.block) {
            if let Err(error) = self.file_block(block, &mut out) {
                self.reservoir.clear();
                return Err(error);
            }
        }
        Ok(out)
    }

    /// The samples that are still inside when the stream has ended.
    pub(crate) fn finish(&mut self) -> Vec<f32> {
        let mut out = Vec::new();
        self.output_frame(&mut out);
        out
    }

    fn file_block(&mut self, data: &[u8], out: &mut Vec<f32>) -> Result<(), Error> {
        let mut bits = Bits::new(data);
        if !self.has_reservoir {
            return self.frame(&mut bits, out);
        }
        bits.skip(4); // number of the block
        let frames = bits.read(4) as usize;
        if frames == 0 || frames == 1 && self.reservoir.is_empty() {
            // Nothing begins or ends here: all of it belongs to the frame that has begun.
            if frames == 0 && self.reservoir.is_empty() {
                return Err(Error::new("a WMA block without a frame"));
            }
            self.reservoir.extend(&data[1..]);
            return Ok(());
        }
        let offset = bits.read(self.offset_bits) as usize;
        if offset as i64 > bits.left() {
            return Err(Error::new("a WMA frame begins behind its block"));
        }
        let start = bits.position() + offset;
        if !self.reservoir.is_empty() {
            // The frame from the last block ends with the first `offset` bits.
            let mut left = offset;
            while left > 0 {
                let count = left.min(8);
                self.reservoir.push((bits.read(count) << (8 - count)) as u8);
                left -= count;
            }
            let joined = std::mem::take(&mut self.reservoir);
            let mut bits = Bits::new(&joined);
            bits.skip(self.reservoir_offset);
            self.frame(&mut bits, out)?;
        }
        let mut bits = Bits::new(data);
        bits.skip(start);
        self.lengths = None;
        // The number counts the frame that ends here; without its beginning that one is lost.
        for _ in 1..frames {
            self.frame(&mut bits, out)?;
        }
        if bits.left() < 0 {
            return Err(Error::new("a WMA block is cut off"));
        }
        self.reservoir_offset = bits.position() % 8;
        self.reservoir.extend(&data[bits.position() / 8..]);
        Ok(())
    }

    /// Decodes a frame.
    fn frame(&mut self, bits: &mut Bits, out: &mut Vec<f32>) -> Result<(), Error> {
        let mut start = 0;
        while start < FRAME {
            start += self.block(bits, start)?;
        }
        self.output_frame(out);
        Ok(())
    }

    /// Moves the first frame of the overlap to the output.
    fn output_frame(&mut self, out: &mut Vec<f32>) {
        if self.frames_to_drop > 0 {
            self.frames_to_drop -= 1;
        } else {
            out.extend((0..FRAME).flat_map(|i| self.channels.iter().map(move |channel| channel.overlap[i])));
        }
        for channel in &mut self.channels {
            channel.overlap.copy_within(FRAME.., 0);
        }
    }

    /// Reads the index of a block length.
    fn read_size(&self, bits: &mut Bits) -> Result<usize, Error> {
        let size = bits.read((self.sizes.len() - 1).ilog2() as usize + 1) as usize;
        if size < self.sizes.len() {
            Ok(size)
        } else {
            Err(Error::new("illegal length of a WMA block"))
        }
    }

    /// Decodes the block at `start` of the frame and gives its length.
    fn block(&mut self, bits: &mut Bits, start: usize) -> Result<usize, Error> {
        let lengths = if self.has_variable_blocks {
            let (last, current) = match self.lengths {
                Some((_, current, next)) => (current, next),
                None => (self.read_size(bits)?, self.read_size(bits)?),
            };
            (last, current, self.read_size(bits)?)
        } else {
            (0, 0, 0)
        };
        self.lengths = Some(lengths);
        let current = lengths.1;
        let length = self.sizes[current].length;
        if start + length > FRAME {
            return Err(Error::new("a WMA block goes beyond its frame"));
        }

        let joint = self.channels.len() == 2 && bits.flag();
        for channel in &mut self.channels {
            channel.coded = bits.flag();
        }
        if self.channels.iter().any(|channel| channel.coded) {
            self.read_block(bits, current, joint)?;
            if joint && self.channels[1].coded {
                let (left, right) = self.channels.split_at_mut(1);
                let (left, right) = (&mut left[0], &mut right[0]);
                if !left.coded {
                    left.coefficients[..length].fill(0.0);
                    left.coded = true;
                }
                for (left, right) in left.coefficients[..length].iter_mut().zip(&mut right.coefficients) {
                    (*left, *right) = (*left + *right, *left - *right);
                }
            }
        }

        let mut samples = vec![0.0; length * 2];
        for (i, channel) in self.channels.iter_mut().enumerate() {
            if channel.coded {
                self.sizes[current]
                    .transform
                    .inverse(&channel.coefficients[..length], &mut samples);
            } else if !(joint && i == 1) {
                samples.fill(0.0);
            } // else: without a difference both channels are the same
            let place = FRAME / 2 + start - length / 2;
            let (rise, fall) = (
                &self.sizes[lengths.0.max(current)].window,
                &self.sizes[lengths.2.max(current)].window,
            );
            add_windowed(&mut channel.overlap[place..place + length * 2], &samples, rise, fall);
        }
        Ok(length)
    }

    /// Reads exponents and coefficients of the coded channels.
    fn read_block(&mut self, bits: &mut Bits, current: usize, joint: bool) -> Result<(), Error> {
        let size = &self.sizes[current];
        let mut gain = 1;
        loop {
            if bits.left() < 7 {
                return Err(Error::new("a WMA block is cut off"));
            }
            let more = bits.read(7);
            gain += more;
            if more != 127 {
                break;
            }
        }
        let level_bits = match gain {
            ..15 => 13,
            15..32 => 12,
            32..40 => 11,
            40..45 => 10,
            _ => 9,
        };

        // A short block can go on with the exponents of the one before.
        if current == 0 || bits.flag() {
            for channel in self.channels.iter_mut().filter(|channel| channel.coded) {
                let mut exponent = FIRST_EXPONENT;
                let mut place = 0;
                channel.max_exponent = 0.0;
                for &width in &size.bands {
                    let code = self
                        .exponent_codes
                        .read(bits)
                        .ok_or_else(|| Error::new("illegal WMA exponent"))?;
                    exponent += code as i32 - 60;
                    if !EXPONENT_RANGE.contains(&exponent) {
                        return Err(Error::new("a WMA exponent is out of range"));
                    }
                    let value = 10f64.powf(f64::from(exponent) / 16.0) as f32;
                    channel.max_exponent = channel.max_exponent.max(value);
                    let end = (place + width).min(channel.exponents.len());
                    channel.exponents[place..end].fill(value);
                    place = end;
                }
                channel.exponents_size = Some(current);
            }
        }

        let norm = 1.0 / (size.length / 2) as f32;
        let mut levels = vec![[0.0f32; FRAME]; self.channels.len()];
        for (i, (channel, levels)) in self.channels.iter().zip(&mut levels).enumerate() {
            if channel.coded {
                let codes = &self.coefficient_codes[usize::from(joint && i == 1)];
                codes.read(bits, &mut levels[..size.end], FRAME_BITS, level_bits)?;
            }
        }
        for (channel, levels) in self.channels.iter_mut().zip(&levels) {
            if !channel.coded {
                continue;
            }
            let made_for = channel
                .exponents_size
                .ok_or_else(|| Error::new("a WMA block without exponents"))?;
            let factor = (10f64.powf(f64::from(gain) * 0.05) / f64::from(channel.max_exponent)) as f32 * norm;
            channel.coefficients[size.end..].fill(0.0);
            for (place, out) in channel.coefficients[..size.end].iter_mut().enumerate() {
                // Exponents of a longer or a shorter block are stretched.
                *out = levels[place] * channel.exponents[place << current >> made_for] * factor;
            }
        }
        Ok(())
    }
}

impl BlockSize {
    /// `size`: 0 is the frame, 1 its half, and so on.
    fn new(rate: u32, size: usize) -> Self {
        let length = FRAME >> size;
        let listed: Option<&[u16]> = match length {
            128 => Some(&BANDS_44100_128),
            256 => Some(&BANDS_44100_256),
            512 => Some(&BANDS_44100_512),
            _ => None,
        };
        let bands = if let Some(bands) = listed {
            bands.iter().map(|&width| usize::from(width)).collect()
        } else {
            let mut bands = Vec::new();
            let mut last = 0;
            for frequency in CRITICAL_BANDS {
                let end = (length as u32 * 2 * frequency + rate * 2) / (4 * rate) * 4;
                let end = (end as usize).min(length);
                if end > last {
                    bands.push(end - last);
                    last = end;
                }
                if end == length {
                    break;
                }
            }
            bands
        };
        let window = (0..length)
            .map(|i| ((i as f64 + 0.5) * PI / (2 * length) as f64).sin() as f32)
            .collect();
        // The highest 9 percent are never there.
        Self {
            length,
            bands,
            end: (FRAME - FRAME * 9 / 100) >> size,
            window,
            transform: Transform::new(length),
        }
    }
}

/// Adds a transformed block to the end of the one before. A window shorter than the block sits in its middle.
fn add_windowed(out: &mut [f32], samples: &[f32], rise: &[f32], fall: &[f32]) {
    let length = samples.len() / 2;
    let (first, second) = out.split_at_mut(length);
    let (samples_first, samples_second) = samples.split_at(length);

    let flat = (length - rise.len()) / 2;
    let sloped = first[flat..].iter_mut().zip(&samples_first[flat..]).zip(rise);
    sloped.for_each(|((out, sample), window)| *out += sample * window);
    let start = flat + rise.len();
    first[start..].copy_from_slice(&samples_first[start..]);

    let flat = (length - fall.len()) / 2;
    second[..flat].copy_from_slice(&samples_second[..flat]);
    let sloped = second[flat..]
        .iter_mut()
        .zip(&samples_second[flat..])
        .zip(fall.iter().rev());
    sloped.for_each(|((out, sample), window)| *out = sample * window);
    second[flat + fall.len()..].fill(0.0);
}

/// The inverse modified cosine transform, from `length` coefficients to twice as many samples.
///
/// `out[i] = -sum(in[k] * cos(pi / length * (i + 1/2 + length / 2) * (k + 1/2))) / 32768`, by way of a complex Fourier
/// transform of half the length, in double precision.
#[derive(Clone, Debug)]
struct Transform {
    /// `exp(-i * pi * (8 * n + 1) / (8 * length))` for the steps before and after.
    twist: Vec<(f64, f64)>,
    /// `exp(-2 * i * pi * n / (length / 2))`.
    roots: Vec<(f64, f64)>,
}

fn multiply(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

impl Transform {
    fn new(length: usize) -> Self {
        let turn = |angle: f64| (angle.cos(), -angle.sin());
        let half = length / 2;
        Self {
            twist: (0..half)
                .map(|n| turn(PI * (8 * n + 1) as f64 / (8 * length) as f64))
                .collect(),
            roots: (0..half / 2).map(|n| turn(2.0 * PI * n as f64 / half as f64)).collect(),
        }
    }

    fn inverse(&self, input: &[f32], out: &mut [f32]) {
        let length = input.len();
        let half = length / 2;
        let shift = usize::BITS - (half - 1).leading_zeros();
        let mut values = vec![(0.0, 0.0); half];
        for (n, &twist) in self.twist.iter().enumerate() {
            let value = (f64::from(input[2 * n]), f64::from(input[length - 1 - 2 * n]));
            values[n.reverse_bits() >> (usize::BITS - shift)] = multiply(value, twist);
        }
        let mut size = 1;
        while size < half {
            for group in values.chunks_exact_mut(size * 2) {
                let (low, high) = group.split_at_mut(size);
                for ((low, high), &root) in low.iter_mut().zip(high).zip(self.roots.iter().step_by(half / 2 / size)) {
                    let turned = multiply(*high, root);
                    *high = (low.0 - turned.0, low.1 - turned.1);
                    *low = (low.0 + turned.0, low.1 + turned.1);
                }
            }
            size *= 2;
        }
        // The cosine transform of type 4; the samples are its values unfolded.
        let mut cosine = vec![0.0f32; length];
        for (k, (value, &twist)) in values.into_iter().zip(&self.twist).enumerate() {
            let value = multiply(value, twist);
            cosine[2 * k] = (value.0 / 32768.0) as f32;
            cosine[length - 1 - 2 * k] = (-value.1 / 32768.0) as f32;
        }
        let (first, second) = cosine.split_at(half);
        for i in 0..half {
            out[i] = -second[i];
            out[length - 1 - i] = second[i];
            out[length + i] = first[half - 1 - i];
            out[2 * length - 1 - i] = first[half - 1 - i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_equals_its_definition() {
        for length in [4, 16, 128, 512] {
            let mut seed = 7u32;
            let input: Vec<f32> = (0..length)
                .map(|_| {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    (seed >> 16) as f32 - 32768.0
                })
                .collect();
            let mut out = vec![0.0; length * 2];
            Transform::new(length).inverse(&input, &mut out);
            for (i, &out) in out.iter().enumerate() {
                let sum: f64 = (input.iter().enumerate())
                    .map(|(k, &x)| {
                        let turns = ((2 * i + 1 + length) * (2 * k + 1) % (8 * length)) as f64;
                        f64::from(x) * (PI * turns / (4 * length) as f64).cos()
                    })
                    .sum();
                assert!(
                    (f64::from(out) + sum / 32768.0).abs() < 1e-5,
                    "{length} {i}: {out} {sum}"
                );
            }
        }
    }
}
