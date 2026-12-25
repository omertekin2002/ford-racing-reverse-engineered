//! The WMV3 decoder (Windows Media Video 9, the simple and main profile of VC-1), as far as the game has such films.
//!
//! `empire25.wmv` and `razor25.wmv` are the only ones: the same eight black intra pictures twice. This decodes intra
//! pictures with everything that the profile allows in them except the options that the game's films switch off
//! (overlapped transform, reduced range or resolution, the experimental formats of the first encoders). Predicted
//! pictures, which no film of the game has, are an error. The standard is SMPTE 421M; the tables are those of FFmpeg.

use crate::Error;
use crate::bits::{Bits, Codes};
use crate::coefficients::{
    BlockGrid, CoefficientCodes, DC_ESCAPE, DcCodes, EscapeLengths, block_place, expected_coded,
};
use crate::picture::{Picture, Plane, Planes};
use crate::wmv1_tables::{INTRA_CBP_BITS, INTRA_CBP_CODES, SCAN_HORIZONTAL, SCAN_INTRA, SCAN_VERTICAL};
use crate::wmv3_tables::*;

/// How the kind of quantizer is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuantizerMode {
    /// By the quantizer index.
    Implicit,
    /// By a bit in each picture.
    Explicit,
    NonUniform,
    Uniform,
}

/// The options of the sequence header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Options {
    loop_filter: bool,
    b_pictures: bool,
    quantizer_mode: QuantizerMode,
    interpolation_flag: bool,
}

impl Options {
    /// The four bytes behind the `BITMAPINFOHEADER`.
    fn read(extra: &[u8]) -> Result<Self, Error> {
        let mut bits = Bits::new(extra);
        if extra.len() < 4 || bits.read(2) == 3 {
            return Err(Error::new("not a WMV3 film of the simple or main profile"));
        }
        let old_format = bits.read(2) != 0;
        bits.skip(3 + 5); // frame rate and bit rate for post-processing
        let loop_filter = bits.flag();
        let experimental = bits.flag();
        let resolutions = bits.flag();
        let fast_transform = bits.flag();
        bits.skip(1 + 1 + 2 + 1); // fast chroma motion, long vectors, quantizer changes, transform sizes: only for P
        let other_tables = bits.flag();
        let overlap = bits.flag();
        bits.skip(1); // resync markers
        let range = bits.flag();
        let b_pictures = bits.read(3) != 0;
        let quantizer_mode = match bits.read(2) {
            0 => QuantizerMode::Implicit,
            1 => QuantizerMode::Explicit,
            2 => QuantizerMode::NonUniform,
            _ => QuantizerMode::Uniform,
        };
        let interpolation_flag = bits.flag();
        if old_format || experimental || resolutions || !fast_transform || other_tables || overlap || range {
            return Err(Error::new("a WMV3 option that no film of the game uses"));
        }
        Ok(Self {
            loop_filter,
            b_pictures,
            quantizer_mode,
            interpolation_flag,
        })
    }
}

/// The fields of the header of a picture.
#[derive(Clone, Copy, Debug)]
struct Header {
    quantizer: i32,
    half_step: bool,
    uniform: bool,
    luma_table: usize,
    chroma_table: usize,
    dc_table: usize,
}

impl Header {
    fn read(bits: &mut Bits, options: Options) -> Result<Self, Error> {
        if options.interpolation_flag {
            bits.skip(1);
        }
        bits.skip(2); // number of the picture
        if bits.flag() || options.b_pictures && !bits.flag() {
            return Err(Error::new("a predicted WMV3 picture: no film of the game has one"));
        }
        bits.skip(7); // fullness of the buffer
        let index = bits.read(5) as usize;
        if index == 0 {
            return Err(Error::new("illegal quantizer of a WMV3 picture"));
        }
        let half_step = index <= 8 && bits.flag();
        let implicit = options.quantizer_mode == QuantizerMode::Implicit;
        let quantizer = if implicit {
            i32::from(QUANTIZER_IMPLICIT[index])
        } else {
            index as i32
        };
        let uniform = match options.quantizer_mode {
            QuantizerMode::Implicit => index <= 8,
            QuantizerMode::Explicit => bits.flag(),
            QuantizerMode::NonUniform => false,
            QuantizerMode::Uniform => true,
        };
        // Tables 2 and 3 (low motion) or 6 and 7 (high rate), 0 and 1 (high motion), 4 and 5 (middle rate).
        let set = |choice: usize| [if index <= 8 { 6 } else { 2 }, 0, 4][choice];
        Ok(Self {
            quantizer,
            half_step,
            uniform,
            chroma_table: set(bits.one_of_three()) + 1,
            luma_table: set(bits.one_of_three()),
            dc_table: bits.read(1) as usize,
        })
    }
}

/// The state of a stream.
#[derive(Clone, Debug)]
pub(crate) struct Decoder {
    width: usize,
    height: usize,
    columns: usize,
    rows: usize,
    options: Options,
    pattern: Codes,
    dc_codes: DcCodes,
    coefficients: [CoefficientCodes; 8],
}

/// What the blocks of one picture are predicted from.
struct Predictors {
    dc: BlockGrid<i32>,
    /// First column (`0..8`) and first row (`8..16`) of the quantized coefficients.
    ac: BlockGrid<[i16; 16]>,
}

impl Decoder {
    /// `extra`: the bytes behind the `BITMAPINFOHEADER`.
    pub(crate) fn new(width: usize, height: usize, extra: &[u8]) -> Result<Self, Error> {
        Ok(Self {
            width,
            height,
            columns: width.div_ceil(16),
            rows: height.div_ceil(16),
            options: Options::read(extra)?,
            pattern: Codes::new(&INTRA_CBP_CODES, &INTRA_CBP_BITS),
            dc_codes: DcCodes::new(),
            coefficients: [
                CoefficientCodes::new(&AC_0_CODES, &AC_0_BITS, &AC_0_RUNS, &AC_0_LEVELS, AC_LAST[0]),
                CoefficientCodes::new(&AC_1_CODES, &AC_1_BITS, &AC_1_RUNS, &AC_1_LEVELS, AC_LAST[1]),
                CoefficientCodes::new(&AC_2_CODES, &AC_2_BITS, &AC_2_RUNS, &AC_2_LEVELS, AC_LAST[2]),
                CoefficientCodes::new(&AC_3_CODES, &AC_3_BITS, &AC_3_RUNS, &AC_3_LEVELS, AC_LAST[3]),
                CoefficientCodes::new(&AC_4_CODES, &AC_4_BITS, &AC_4_RUNS, &AC_4_LEVELS, AC_LAST[4]),
                CoefficientCodes::new(&AC_5_CODES, &AC_5_BITS, &AC_5_RUNS, &AC_5_LEVELS, AC_LAST[5]),
                CoefficientCodes::new(&AC_6_CODES, &AC_6_BITS, &AC_6_RUNS, &AC_6_LEVELS, AC_LAST[6]),
                CoefficientCodes::new(&AC_7_CODES, &AC_7_BITS, &AC_7_RUNS, &AC_7_LEVELS, AC_LAST[7]),
            ],
        })
    }

    /// Decodes one picture.
    pub(crate) fn decode(&self, data: &[u8]) -> Result<Picture, Error> {
        let mut bits = Bits::new(data);
        let header = Header::read(&mut bits, self.options)?;
        let mut planes = Planes::new(self.columns, self.rows);
        let scale = i32::from(DC_SCALE[header.quantizer as usize]);
        let grid = |columns, rows| Predictors {
            dc: BlockGrid::new(columns, rows, (1024 + scale / 2) / scale),
            ac: BlockGrid::new(columns, rows, [0; 16]),
        };
        let mut predictors = [
            grid(self.columns * 2, self.rows * 2),
            grid(self.columns, self.rows),
            grid(self.columns, self.rows),
        ];
        let mut coded = BlockGrid::new(self.columns * 2, self.rows * 2, false);
        let mut escape_lengths = EscapeLengths::new(header.quantizer, 2);
        for row in 0..self.rows {
            for column in 0..self.columns {
                let code = self
                    .pattern
                    .read(&mut bits)
                    .ok_or_else(|| Error::new("illegal block pattern"))?;
                let predict_ac = bits.flag();
                for n in 0..6 {
                    let (plane, x, y) = block_place(column, row, n);
                    let mut has_ac = code >> (5 - n) & 1 != 0;
                    if plane == 0 {
                        has_ac ^= expected_coded(&coded, x, y);
                        coded.set(x, y, has_ac);
                    }
                    let place = (plane != 0, x, y);
                    let predictors = &mut predictors[plane];
                    let block = self.block(
                        &mut bits,
                        header,
                        place,
                        has_ac,
                        predict_ac,
                        predictors,
                        &mut escape_lengths,
                    )?;
                    planes.0[plane].put(x * 8, y * 8, &block);
                }
                if bits.left() < 0 {
                    return Err(Error::new("a WMV3 picture is cut off"));
                }
            }
        }
        if self.options.loop_filter {
            planes.0.iter_mut().for_each(|plane| filter(plane, header.quantizer));
        }
        Ok(planes.picture(self.width, self.height))
    }

    /// Reads and transforms a block.
    #[expect(clippy::too_many_arguments)]
    fn block(
        &self,
        bits: &mut Bits,
        header: Header,
        (chroma, x, y): (bool, usize, usize),
        coded: bool,
        predict_ac: bool,
        predictors: &mut Predictors,
        escape_lengths: &mut EscapeLengths,
    ) -> Result<[i16; 64], Error> {
        // The two finest quantizers have finer DC values too.
        let finer = if header.quantizer <= 2 {
            3 - header.quantizer as usize
        } else {
            0
        };
        let mut dc = self.dc_codes.read(bits, header.dc_table, chroma)? as i32;
        if dc != 0 {
            if dc == DC_ESCAPE {
                dc = bits.read(8 + finer) as i32;
            } else {
                dc = (dc << finer) + bits.read(finer) as i32 - ((1 << finer) - 1);
            }
            if bits.flag() {
                dc = -dc;
            }
        }
        let (left, above) = (predictors.dc.left(x, y), predictors.dc.above(x, y));
        let corner = predictors.dc.above_left(x, y);
        let from_left = (above - corner).abs() <= (corner - left).abs();
        dc += if from_left { left } else { above };
        predictors.dc.set(x, y, dc);

        let mut block = [0i16; 64];
        if coded {
            let scan = match (predict_ac, from_left) {
                (false, _) => &SCAN_INTRA,
                (true, true) => &SCAN_VERTICAL,
                (true, false) => &SCAN_HORIZONTAL,
            };
            let codes = &self.coefficients[if chroma { header.chroma_table } else { header.luma_table }];
            let mut place = 1;
            loop {
                let found = codes.read(bits, escape_lengths)?;
                place += found.run;
                if place > 63 {
                    break;
                }
                block[usize::from(scan[place])] = found.level as i16;
                place += 1;
                if found.last {
                    break;
                }
            }
        }
        if predict_ac {
            if from_left {
                let from = predictors.ac.left(x, y);
                (1..8).for_each(|i| block[i * 8] = block[i * 8].wrapping_add(from[i]));
            } else {
                let from = predictors.ac.above(x, y);
                (1..8).for_each(|i| block[i] = block[i].wrapping_add(from[8 + i]));
            }
        }
        predictors.ac.set(
            x,
            y,
            std::array::from_fn(|i| if i < 8 { block[i * 8] } else { block[i - 8] }),
        );

        let step = header.quantizer * 2 + i32::from(header.half_step);
        let offset = if header.uniform { 0 } else { header.quantizer };
        for level in &mut block {
            let value = i32::from(*level);
            *level = (value * step + value.signum() * offset) as i16;
        }
        block[0] = (dc * i32::from(DC_SCALE[header.quantizer as usize])) as i16;
        transform(&mut block);
        Ok(block)
    }
}

/// The inverse transform of the standard (8.6 of SMPTE 421M, annex A): small integers, rows first.
fn transform(block: &mut [i16; 64]) {
    let butterfly = |v: [i32; 8], round: i32, shift: u32, late_round: i32| -> [i32; 8] {
        let sum = |w: [i32; 4], v: [i32; 4]| w.iter().zip(v).map(|(w, v)| w * v).sum::<i32>();
        let (evens, odds) = ([v[0], v[2], v[4], v[6]], [v[1], v[3], v[5], v[7]]);
        let even = [
            sum([12, 16, 12, 6], evens) + round,
            sum([12, 6, -12, -16], evens) + round,
            sum([12, -6, -12, 16], evens) + round,
            sum([12, -16, 12, -6], evens) + round,
        ];
        let odd = [
            sum([16, 15, 9, 4], odds),
            sum([15, -4, -16, -9], odds),
            sum([9, -16, 4, 15], odds),
            sum([4, -9, 15, -16], odds),
        ];
        std::array::from_fn(|i| {
            if i < 4 {
                (even[i] + odd[i]) >> shift
            } else {
                (even[7 - i] - odd[7 - i] + late_round) >> shift
            }
        })
    };
    for row in block.as_chunks_mut::<8>().0 {
        let out = butterfly(std::array::from_fn(|i| i32::from(row[i])), 4, 3, 0);
        row.iter_mut().zip(out).for_each(|(value, out)| *value = out as i16);
    }
    for column in 0..8 {
        let out = butterfly(std::array::from_fn(|i| i32::from(block[i * 8 + column])), 64, 7, 1);
        (0..8).for_each(|i| block[i * 8 + column] = out[i] as i16);
    }
}

/// The deblocking filter of an intra picture: all edges between blocks, first the horizontal, then the vertical ones.
fn filter(plane: &mut Plane, quantizer: i32) {
    let (width, height) = (plane.width, plane.height);
    for y in (8..height).step_by(8) {
        for x in (0..width).step_by(4) {
            filter_edge(&mut plane.samples, y * width + x, 1, width, quantizer);
        }
    }
    for y in (0..height).step_by(4) {
        for x in (8..width).step_by(8) {
            filter_edge(&mut plane.samples, y * width + x, width, 1, quantizer);
        }
    }
}

/// Filters four samples along an edge. The third decides for the others.
fn filter_edge(samples: &mut [u8], start: usize, along: usize, across: usize, quantizer: i32) {
    if filter_line(samples, start + 2 * along, across, quantizer) {
        for i in [0, 1, 3] {
            filter_line(samples, start + i * along, across, quantizer);
        }
    }
}

/// Filters the two samples next to an edge; `start` is the one behind it. Says whether the edge is one to filter.
fn filter_line(samples: &mut [u8], start: usize, across: usize, quantizer: i32) -> bool {
    let p: [i32; 8] = std::array::from_fn(|i| i32::from(samples[start + i * across - 4 * across]));
    let slope = |i: usize| (2 * (p[i] - p[i + 3]) - 5 * (p[i + 1] - p[i + 2]) + 4) >> 3;
    let edge = slope(2);
    let step = edge.abs();
    if step >= quantizer {
        return false;
    }
    let calm = slope(0).abs().min(slope(4).abs());
    let limit = (p[3] - p[4]).abs() / 2;
    if calm >= step || limit == 0 {
        return false;
    }
    let falling = p[3] > p[4];
    // `calm < step`, so the change goes against the sign of the slope at the edge.
    if (edge < 0) == falling {
        let change = ((5 * (step - calm)) >> 3).min(limit);
        let change = if falling { change } else { -change };
        samples[start - across] = (p[3] - change).clamp(0, 255) as u8;
        samples[start] = (p[4] + change).clamp(0, 255) as u8;
    }
    true
}
