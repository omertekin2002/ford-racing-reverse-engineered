//! The WMV1 decoder (Windows Media Video 7): intra and predicted pictures of 16 x 16 macroblocks.
//!
//! Microsoft never published this format. This follows what FFmpeg 6.1.1 does (`msmpeg4dec.c`, `h263dec.c`) and gives the
//! same pictures bit for bit, see `tests/movies.rs`.

use crate::Error;
use crate::bits::{Bits, Codes};
use crate::coefficients::{
    BlockGrid, CoefficientCodes, DC_ESCAPE, DcCodes, EscapeLengths, block_place, expected_coded,
};
use crate::picture::{Picture, Plane, Planes};
use crate::wmv1_tables::*;

/// Above this many bits per second each macroblock can choose its table of coefficients.
const TABLE_PER_MACROBLOCK_RATE: u32 = 50 * 1024;
/// Up to this many bits per second small pictures predict the DC of intra macroblocks from the picture itself.
const INTER_INTRA_RATE: u32 = 128 * 1024;
/// DC of a block that is not intra or not in the picture.
const NO_DC: i16 = 1024;

/// Where the prediction of a block comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Left,
    Above,
}

/// The values of a plane's blocks that later blocks are predicted from.
#[derive(Clone, Debug)]
struct Predictors {
    dc: BlockGrid<i16>,
    /// First column (`0..8`) and first row (`8..16`) of the quantized coefficients.
    ac: BlockGrid<[i16; 16]>,
}

impl Predictors {
    fn new(columns: usize, rows: usize) -> Self {
        Self {
            dc: BlockGrid::new(columns, rows, NO_DC),
            ac: BlockGrid::new(columns, rows, [0; 16]),
        }
    }
}

/// The fields of the header of a picture, and what stays from one picture to the next.
#[derive(Clone, Copy, Debug, Default)]
struct Header {
    intra: bool,
    quantizer: i32,
    /// Macroblock rows in a slice; a slice does not use motion vectors from above it.
    slice_rows: usize,
    bit_rate: u32,
    /// The rounding of half pixels alternates between predicted pictures.
    alternate_rounding: bool,
    round_down: bool,
    table_per_macroblock: bool,
    luma_table: usize,
    chroma_table: usize,
    dc_table: usize,
    motion_table: usize,
    skip_flags: bool,
    inter_intra: bool,
}

/// The state of a stream.
#[derive(Clone, Debug)]
pub(crate) struct Decoder {
    width: usize,
    height: usize,
    columns: usize,
    rows: usize,
    intra_pattern: Codes,
    inter_pattern: Codes,
    dc_codes: DcCodes,
    /// Three tables for the luma of intra blocks, three for all other blocks.
    coefficients: [CoefficientCodes; 6],
    motion_codes: [Codes; 2],
    header: Header,
    escape_lengths: EscapeLengths,
    current: Planes,
    previous: Planes,
    /// Is there a picture to predict from?
    started: bool,
    predictors: [Predictors; 3],
    coded: BlockGrid<bool>,
    /// Motion vectors of the macroblocks in half pixels.
    motion: Vec<(i32, i32)>,
}

impl Decoder {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        let (columns, rows) = (width.div_ceil(16), height.div_ceil(16));
        let chroma = Predictors::new(columns, rows);
        Self {
            width,
            height,
            columns,
            rows,
            intra_pattern: Codes::new(&INTRA_CBP_CODES, &INTRA_CBP_BITS),
            inter_pattern: Codes::new(&INTER_CBP_CODES, &INTER_CBP_BITS),
            dc_codes: DcCodes::new(),
            coefficients: [
                CoefficientCodes::new(&COEF_0_CODES, &COEF_0_BITS, &COEF_0_RUNS, &COEF_0_LEVELS, 85),
                CoefficientCodes::new(&COEF_1_CODES, &COEF_1_BITS, &COEF_1_RUNS, &COEF_1_LEVELS, 119),
                CoefficientCodes::new(&COEF_2_CODES, &COEF_2_BITS, &COEF_2_RUNS, &COEF_2_LEVELS, 67),
                CoefficientCodes::new(&COEF_3_CODES, &COEF_3_BITS, &COEF_3_RUNS, &COEF_3_LEVELS, 81),
                CoefficientCodes::new(&COEF_4_CODES, &COEF_4_BITS, &COEF_4_RUNS, &COEF_4_LEVELS, 99),
                CoefficientCodes::new(&COEF_5_CODES, &COEF_5_BITS, &COEF_5_RUNS, &COEF_5_LEVELS, 58),
            ],
            motion_codes: [
                Codes::new(&MOTION_0_CODES, &MOTION_0_BITS),
                Codes::new(&MOTION_1_CODES, &MOTION_1_BITS),
            ],
            header: Header::default(),
            escape_lengths: EscapeLengths::new(1, 1),
            current: Planes::new(columns, rows),
            previous: Planes::new(columns, rows),
            started: false,
            predictors: [Predictors::new(columns * 2, rows * 2), chroma.clone(), chroma],
            coded: BlockGrid::new(columns * 2, rows * 2, false),
            motion: vec![(0, 0); columns * rows],
        }
    }

    /// Decodes one picture.
    pub(crate) fn decode(&mut self, data: &[u8]) -> Result<Picture, Error> {
        let mut bits = Bits::new(data);
        self.read_header(&mut bits)?;
        std::mem::swap(&mut self.current, &mut self.previous);
        for row in 0..self.rows {
            for column in 0..self.columns {
                if bits.left() <= 0 {
                    return Err(Error::new("a WMV1 picture is cut off"));
                }
                self.macroblock(&mut bits, column, row)?;
            }
        }
        self.started = true;
        Ok(self.current.picture(self.width, self.height))
    }

    fn read_header(&mut self, bits: &mut Bits) -> Result<(), Error> {
        let header = &mut self.header;
        header.intra = match bits.read(2) {
            0 => true,
            1 if self.started => false,
            1 => return Err(Error::new("a WMV1 film begins with a predicted picture")),
            _ => return Err(Error::new("illegal type of a WMV1 picture")),
        };
        header.quantizer = bits.read(5) as i32;
        if header.quantizer == 0 {
            return Err(Error::new("illegal quantizer of a WMV1 picture"));
        }
        self.escape_lengths = EscapeLengths::new(header.quantizer, 1);
        if header.intra {
            header.slice_rows = (bits.read(5) as usize)
                .checked_sub(0x16)
                .and_then(|slices| self.rows.checked_div(slices))
                .filter(|&rows| rows != 0)
                .ok_or_else(|| Error::new("illegal slices in a WMV1 picture"))?;
            bits.skip(5); // pictures per second
            header.bit_rate = bits.read(11) * 1024;
            header.alternate_rounding = bits.flag();
            header.inter_intra = false;
            header.round_down = true;
        } else {
            header.skip_flags = bits.flag();
            header.inter_intra = self.width * self.height < 320 * 240 && header.bit_rate <= INTER_INTRA_RATE;
            header.round_down = header.alternate_rounding && !header.round_down;
        }
        header.table_per_macroblock = header.bit_rate > TABLE_PER_MACROBLOCK_RATE && bits.flag();
        if !header.table_per_macroblock {
            header.chroma_table = bits.one_of_three();
            header.luma_table = if header.intra {
                bits.one_of_three()
            } else {
                header.chroma_table
            };
        }
        header.dc_table = bits.read(1) as usize;
        if !header.intra {
            header.motion_table = bits.read(1) as usize;
        }
        Ok(())
    }

    fn macroblock(&mut self, bits: &mut Bits, column: usize, row: usize) -> Result<(), Error> {
        let mut intra = self.header.intra;
        // Bit 5 is block 0, bit 0 is block 5.
        let pattern;
        if intra {
            let code = self
                .intra_pattern
                .read(bits)
                .ok_or_else(|| Error::new("illegal block pattern"))?;
            let mut coded = code;
            for n in 0..4 {
                let (_, x, y) = block_place(column, row, n);
                let flag = (code >> (5 - n) & 1 != 0) != expected_coded(&self.coded, x, y);
                self.coded.set(x, y, flag);
                coded = coded & !(1 << (5 - n)) | usize::from(flag) << (5 - n);
            }
            pattern = coded;
        } else {
            if self.header.skip_flags && bits.flag() {
                self.predict(column, row, (0, 0));
                self.forget_intra(column, row);
                return Ok(());
            }
            let code = self
                .inter_pattern
                .read(bits)
                .ok_or_else(|| Error::new("illegal macroblock type"))?;
            intra = code & 0x40 == 0;
            pattern = code & 0x3f;
        }
        if intra {
            self.motion[row * self.columns + column] = (0, 0);
            let predict_ac = bits.flag();
            let sides = if self.header.inter_intra {
                Some(read_sides(bits))
            } else {
                None
            };
            self.read_macroblock_table(bits, pattern);
            // The prediction reads the picture as it was before this macroblock.
            let mut blocks = [[0; 64]; 6];
            for (n, block) in blocks.iter_mut().enumerate() {
                *block = self.intra_block(bits, (column, row, n), pattern >> (5 - n) & 1 != 0, predict_ac, sides)?;
            }
            for (n, block) in blocks.iter().enumerate() {
                let (plane, x, y) = block_place(column, row, n);
                self.current.0[plane].put(x * 8, y * 8, block);
            }
        } else {
            self.read_macroblock_table(bits, pattern);
            let motion = self.read_motion(bits, column, row)?;
            self.predict(column, row, motion);
            for n in 0..6 {
                if pattern >> (5 - n) & 1 != 0 {
                    let block = self.inter_block(bits)?;
                    let (plane, x, y) = block_place(column, row, n);
                    self.current.0[plane].add(x * 8, y * 8, &block);
                }
            }
            self.forget_intra(column, row);
        }
        Ok(())
    }

    fn read_macroblock_table(&mut self, bits: &mut Bits, pattern: usize) {
        if self.header.table_per_macroblock && pattern != 0 {
            self.header.luma_table = bits.one_of_three();
            self.header.chroma_table = self.header.luma_table;
        }
    }

    /// Intra blocks next to a macroblock that is not intra find neutral values.
    fn forget_intra(&mut self, column: usize, row: usize) {
        for n in 0..6 {
            let (plane, x, y) = block_place(column, row, n);
            self.predictors[plane].dc.set(x, y, NO_DC);
            self.predictors[plane].ac.set(x, y, [0; 16]);
        }
    }

    /// Reads a motion vector: a difference to the median of the vectors to the left, above and above to the right.
    fn read_motion(&mut self, bits: &mut Bits, column: usize, row: usize) -> Result<(i32, i32), Error> {
        let at = row * self.columns + column;
        let left = if column == 0 { (0, 0) } else { self.motion[at - 1] };
        let expected = if row.is_multiple_of(self.header.slice_rows) {
            left
        } else {
            let above = self.motion[at - self.columns];
            let right = if column + 1 == self.columns {
                (0, 0)
            } else {
                self.motion[at - self.columns + 1]
            };
            (median(left.0, above.0, right.0), median(left.1, above.1, right.1))
        };
        let table = self.header.motion_table;
        let code = self.motion_codes[table]
            .read(bits)
            .ok_or_else(|| Error::new("illegal motion vector"))?;
        let (xs, ys) = [(&MOTION_0_X, &MOTION_0_Y), (&MOTION_1_X, &MOTION_1_Y)][table];
        let (x, y) = if code == xs.len() {
            (bits.read(6) as i32, bits.read(6) as i32)
        } else {
            (i32::from(xs[code]), i32::from(ys[code]))
        };
        // Not quite a modulo: -64 becomes 0.
        let wrap = |value: i32| match value {
            ..=-64 => value + 64,
            64.. => value - 64,
            _ => value,
        };
        let motion = (wrap(x + expected.0 - 32), wrap(y + expected.1 - 32));
        self.motion[at] = motion;
        Ok(motion)
    }

    /// Copies a macroblock from the previous picture, moved by a vector in half pixels.
    fn predict(&mut self, column: usize, row: usize, (x, y): (i32, i32)) {
        self.motion[row * self.columns + column] = (x, y);
        let round_down = self.header.round_down;
        let (left, top) = (column as i32 * 16 + (x >> 1), row as i32 * 16 + (y >> 1));
        let [luma, u, v] = &mut self.current.0;
        let [luma_from, u_from, v_from] = &self.previous.0;
        let half = (x & 1 != 0, y & 1 != 0);
        move_block::<16>(luma, (column * 16, row * 16), luma_from, (left, top), half, round_down);
        // Chroma vectors have quarter pixels: all but whole ones count as half.
        let half = (x & 3 != 0, y & 3 != 0);
        for (to, from) in [(u, u_from), (v, v_from)] {
            move_block::<8>(to, (column * 8, row * 8), from, (left >> 1, top >> 1), half, round_down);
        }
    }

    /// Reads and transforms a block of an intra macroblock.
    fn intra_block(
        &mut self,
        bits: &mut Bits,
        (column, row, n): (usize, usize, usize),
        coded: bool,
        predict_ac: bool,
        sides: Option<(Direction, Direction)>,
    ) -> Result<[i16; 64], Error> {
        let (plane, x, y) = block_place(column, row, n);
        let quantizer = self.header.quantizer;
        let scales = if plane == 0 { &DC_SCALE_LUMA } else { &DC_SCALE_CHROMA };
        let scale = i32::from(scales[quantizer as usize]);

        let (mut dc, direction) = self.expected_dc(plane, (x, y), n, scale, sides);
        let size = self.dc_codes.read(bits, self.header.dc_table, plane != 0)? as i32;
        if size != 0 {
            let difference = if size == DC_ESCAPE { bits.read(8) as i32 } else { size };
            dc += if bits.flag() { -difference } else { difference };
        }
        self.predictors[plane].dc.set(x, y, (dc * scale) as i16);
        if sides.is_some() {
            dc = dc.max(0);
        } else if dc > 256 * scale {
            return Err(Error::new("a DC value is too large"));
        }

        let mut block = [0i16; 64];
        block[0] = dc as i16;
        if coded {
            let table = if plane == 0 {
                self.header.luma_table
            } else {
                3 + self.header.chroma_table
            };
            let scan = match direction {
                _ if !predict_ac => &SCAN_INTRA,
                Direction::Left => &SCAN_VERTICAL,
                Direction::Above => &SCAN_HORIZONTAL,
            };
            self.read_coefficients(bits, table, scan, 1, |place, level| block[place] = level as i16)?;
        }
        let predictors = &mut self.predictors[plane].ac;
        if predict_ac {
            match direction {
                Direction::Left => {
                    let from = predictors.left(x, y);
                    (1..8).for_each(|i| block[i * 8] = block[i * 8].wrapping_add(from[i]));
                }
                Direction::Above => {
                    let from = predictors.above(x, y);
                    (1..8).for_each(|i| block[i] = block[i].wrapping_add(from[8 + i]));
                }
            }
        }
        predictors.set(
            x,
            y,
            std::array::from_fn(|i| if i < 8 { block[i * 8] } else { block[i - 8] }),
        );

        block[0] = (dc * scale) as i16;
        for level in &mut block[1..] {
            *level = dequantize(i32::from(*level), quantizer) as i16;
        }
        transform(&mut block);
        Ok(block)
    }

    /// Reads and transforms the difference of a block to the prediction.
    fn inter_block(&mut self, bits: &mut Bits) -> Result<[i16; 64], Error> {
        let (quantizer, table) = (self.header.quantizer, 3 + self.header.luma_table);
        let mut block = [0; 64];
        self.read_coefficients(bits, table, &SCAN_INTER, 0, |place, level| {
            // A plain coefficient can be 0; FFmpeg's arithmetic treats it as a negative one.
            block[place] = if level == 0 {
                -((quantizer - 1) | 1)
            } else {
                dequantize(level, quantizer)
            } as i16;
        })?;
        transform(&mut block);
        Ok(block)
    }

    /// Reads the coefficients of a block from the place `first` in the order `scan`.
    fn read_coefficients(
        &mut self,
        bits: &mut Bits,
        table: usize,
        scan: &[u8; 64],
        first: usize,
        mut set: impl FnMut(usize, i32),
    ) -> Result<(), Error> {
        let mut place = first;
        loop {
            let found = self.coefficients[table].read(bits, &mut self.escape_lengths)?;
            place += found.run;
            // Behind the block: ignored, like a value at the last place that is not marked as the last.
            if place > 63 || place == 63 && !found.last {
                return Ok(());
            }
            set(usize::from(scan[place]), found.level);
            if found.last {
                return Ok(());
            }
            place += 1;
        }
    }

    /// The DC value that is expected for a block, in steps of `scale`, and the block it comes from.
    fn expected_dc(
        &self,
        plane: usize,
        (x, y): (usize, usize),
        n: usize,
        scale: i32,
        sides: Option<(Direction, Direction)>,
    ) -> (i32, Direction) {
        let dc = &self.predictors[plane].dc;
        // The reciprocal rounds up; that shows only for negative values.
        let reciprocal = ((1i64 << 32) + i64::from(scale) - 1) / i64::from(scale);
        let steps = |value: i16| (((i64::from(value) + i64::from(scale / 2)) * reciprocal) >> 32) as i32;
        let (left, above_left, above) = (steps(dc.left(x, y)), steps(dc.above_left(x, y)), steps(dc.above(x, y)));
        let nearer = if (left - above_left).abs() < (above_left - above).abs() {
            (above, Direction::Above)
        } else {
            (left, Direction::Left)
        };
        let Some((luma_side, chroma_side)) = sides else {
            return nearer;
        };
        match n {
            1 => return (left, Direction::Left),
            2 => return (above, Direction::Above),
            3 => return nearer,
            _ => {}
        }
        // From the samples of the neighbour itself.
        let picture = &self.current.0[plane];
        let mean = |x: usize, y: usize| (picture.sum(x, y) + scale * 4) / (scale * 8);
        match if n == 0 { luma_side } else { chroma_side } {
            Direction::Left if x == 0 => ((1024 + scale / 2) / scale, Direction::Left),
            Direction::Left => (mean(x * 8 - 8, y * 8), Direction::Left),
            Direction::Above if y == 0 => ((1024 + scale / 2) / scale, Direction::Above),
            Direction::Above => (mean(x * 8, y * 8 - 8), Direction::Above),
        }
    }
}

/// The sides that the first luma block and the chroma blocks of an intra macroblock are predicted from.
fn read_sides(bits: &mut Bits) -> (Direction, Direction) {
    use Direction::{Above, Left};
    if !bits.flag() {
        (Left, Left)
    } else if !bits.flag() {
        (Above, Left)
    } else if !bits.flag() {
        (Left, Above)
    } else {
        (Above, Above)
    }
}

fn median(a: i32, b: i32, c: i32) -> i32 {
    a.min(b).max(a.max(b).min(c))
}

fn dequantize(level: i32, quantizer: i32) -> i32 {
    level * quantizer * 2 + level.signum() * ((quantizer - 1) | 1)
}

/// Copies a block of `SIZE` x `SIZE`, moved by half a pixel where `half` says so. The picture goes on behind its edges.
fn move_block<const SIZE: usize>(
    to: &mut Plane,
    (to_x, to_y): (usize, usize),
    from: &Plane,
    (from_x, from_y): (i32, i32),
    half: (bool, bool),
    round_down: bool,
) {
    let mut source = [[0u16; 17]; 17];
    for (y, row) in (from_y..).zip(&mut source[..=SIZE]) {
        let line = y.clamp(0, from.height as i32 - 1) as usize * from.width;
        let line = &from.samples[line..line + from.width];
        for (x, sample) in (from_x..).zip(&mut row[..=SIZE]) {
            *sample = u16::from(line[x.clamp(0, from.width as i32 - 1) as usize]);
        }
    }
    let down = u16::from(round_down);
    for y in 0..SIZE {
        let start = (to_y + y) * to.width + to_x;
        let (row, below) = (&source[y], &source[y + 1]);
        for (x, sample) in to.samples[start..start + SIZE].iter_mut().enumerate() {
            *sample = match half {
                (false, false) => row[x],
                (true, false) => (row[x] + row[x + 1] + 1 - down) >> 1,
                (false, true) => (row[x] + below[x] + 1 - down) >> 1,
                (true, true) => (row[x] + row[x + 1] + below[x] + below[x + 1] + 2 - down) >> 2,
            } as u8;
        }
    }
}

/// The inverse cosine transform: integers, 14 bits of fraction, rows first.
fn transform(block: &mut [i16; 64]) {
    // cos(i * pi / 16) * sqrt(2) * 2^14; the fourth is one less than 2^14.
    const W: [i32; 8] = [0, 22725, 21407, 19266, 16383, 12873, 8867, 4520];
    let butterfly = |v: [i32; 8], round: i32, shift: u32| -> [i32; 8] {
        let sum = |terms: [(i32, i32); 4]| {
            terms.iter().fold(0i32, |sum, &(weight, value)| {
                sum.wrapping_add(weight.wrapping_mul(value))
            })
        };
        let even = [
            sum([(W[4], v[0]), (W[2], v[2]), (W[4], v[4]), (W[6], v[6])]).wrapping_add(round),
            sum([(W[4], v[0]), (W[6], v[2]), (-W[4], v[4]), (-W[2], v[6])]).wrapping_add(round),
            sum([(W[4], v[0]), (-W[6], v[2]), (-W[4], v[4]), (W[2], v[6])]).wrapping_add(round),
            sum([(W[4], v[0]), (-W[2], v[2]), (W[4], v[4]), (-W[6], v[6])]).wrapping_add(round),
        ];
        let odd = [
            sum([(W[1], v[1]), (W[3], v[3]), (W[5], v[5]), (W[7], v[7])]),
            sum([(W[3], v[1]), (-W[7], v[3]), (-W[1], v[5]), (-W[5], v[7])]),
            sum([(W[5], v[1]), (-W[1], v[3]), (W[7], v[5]), (W[3], v[7])]),
            sum([(W[7], v[1]), (-W[5], v[3]), (W[3], v[5]), (-W[1], v[7])]),
        ];
        std::array::from_fn(|i| {
            let value = if i < 4 {
                even[i].wrapping_add(odd[i])
            } else {
                even[7 - i].wrapping_sub(odd[7 - i])
            };
            value >> shift
        })
    };
    for row in block.as_chunks_mut::<8>().0 {
        if row[1..].iter().all(|&value| value == 0) {
            let value = row[0].wrapping_mul(8);
            row.fill(value);
        } else {
            let out = butterfly(std::array::from_fn(|i| i32::from(row[i])), 1 << 10, 11);
            row.iter_mut().zip(out).for_each(|(value, out)| *value = out as i16);
        }
    }
    for column in 0..8 {
        // The rounding is that of the first value: 32 = 2^19 / 16383.
        let out = butterfly(std::array::from_fn(|i| i32::from(block[i * 8 + column])), W[4] * 32, 20);
        (0..8).for_each(|i| block[i * 8 + column] = out[i] as i16);
    }
}
