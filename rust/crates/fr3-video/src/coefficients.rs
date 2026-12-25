//! What WMV1 and WMV3 share: the code tables of transform coefficients and of DC differences.

use crate::Error;
use crate::bits::{Bits, Codes};
use crate::wmv1_tables::{
    DC_CHROMA_0_BITS, DC_CHROMA_0_CODES, DC_CHROMA_1_BITS, DC_CHROMA_1_CODES, DC_LUMA_0_BITS, DC_LUMA_0_CODES,
    DC_LUMA_1_BITS, DC_LUMA_1_CODES,
};

/// One coefficient of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Coefficient {
    /// Number of zeros before it.
    pub(crate) run: usize,
    /// Its quantized value with the sign.
    pub(crate) level: i32,
    /// Nothing but zeros follows.
    pub(crate) last: bool,
}

/// Codes for a value with the zeros before it; the last code is the escape.
#[derive(Clone, Debug)]
pub(crate) struct CoefficientCodes {
    codes: Codes,
    runs: &'static [u8],
    levels: &'static [u8],
    /// First code with `last`.
    first_last: usize,
    /// Largest value with a code, for each run; `[last]`.
    max_level: [[u8; 64]; 2],
    /// Most zeros with a code, for each value; `[last]`.
    max_run: [[u8; 64]; 2],
}

impl CoefficientCodes {
    pub(crate) fn new<T: Copy + Into<u32>>(
        codes: &[T],
        bits: &[u8],
        runs: &'static [u8],
        levels: &'static [u8],
        first_last: usize,
    ) -> Self {
        let (mut max_level, mut max_run) = ([[0; 64]; 2], [[0; 64]; 2]);
        for (i, (&run, &level)) in runs.iter().zip(levels).enumerate() {
            let last = usize::from(i >= first_last);
            let most = &mut max_level[last][usize::from(run)];
            *most = level.max(*most);
            let most = &mut max_run[last][usize::from(level)];
            *most = run.max(*most);
        }
        Self {
            codes: Codes::new(codes, bits),
            runs,
            levels,
            first_last,
            max_level,
            max_run,
        }
    }

    /// Reads a code; `None` is the escape.
    fn code(&self, bits: &mut Bits) -> Result<Option<(usize, usize, bool)>, Error> {
        let code = self
            .codes
            .read(bits)
            .ok_or_else(|| Error::new("illegal coefficient code"))?;
        Ok((code < self.runs.len()).then(|| {
            (
                usize::from(self.runs[code]),
                usize::from(self.levels[code]),
                code >= self.first_last,
            )
        }))
    }

    /// Reads a coefficient.
    pub(crate) fn read(&self, bits: &mut Bits, lengths: &mut EscapeLengths) -> Result<Coefficient, Error> {
        let (run, level, last) = if let Some(found) = self.code(bits)? {
            found
        } else {
            // Without a code of its own: a larger value, more zeros, or plain numbers.
            let (larger, longer) = if bits.flag() {
                (true, false)
            } else {
                (false, bits.flag())
            };
            if !larger && !longer {
                return Ok(lengths.read_coefficient(bits));
            }
            let (run, level, last) = self
                .code(bits)?
                .ok_or_else(|| Error::new("two escape codes in a row"))?;
            if larger {
                (run, level + usize::from(self.max_level[usize::from(last)][run]), last)
            } else {
                (
                    run + usize::from(self.max_run[usize::from(last)][level]) + 1,
                    level,
                    last,
                )
            }
        };
        let level = level as i32;
        Ok(Coefficient {
            run,
            level: if bits.flag() { -level } else { level },
            last,
        })
    }
}

/// The lengths of the numbers of a plain coefficient. The first one in a picture brings them along.
#[derive(Clone, Debug)]
pub(crate) struct EscapeLengths {
    quantizer: i32,
    /// Number of bits for values longer than 8 bits: 1 in WMV1, 2 in WMV3.
    long: usize,
    /// Bits of the run and of the value.
    lengths: Option<(usize, usize)>,
}

impl EscapeLengths {
    pub(crate) fn new(quantizer: i32, long: usize) -> Self {
        Self {
            quantizer,
            long,
            lengths: None,
        }
    }

    fn read_coefficient(&mut self, bits: &mut Bits) -> Coefficient {
        let last = bits.flag();
        let (run_bits, level_bits) = *self.lengths.get_or_insert_with(|| {
            let level = if self.quantizer < 8 {
                match bits.read(3) {
                    0 => 8 + bits.read(self.long) as usize,
                    length => length as usize,
                }
            } else {
                let mut length = 2;
                while length < 8 && !bits.flag() {
                    length += 1;
                }
                length
            };
            (3 + bits.read(2) as usize, level)
        });
        let run = bits.read(run_bits) as usize;
        let negative = bits.flag();
        let level = bits.read(level_bits) as i32;
        Coefficient {
            run,
            level: if negative { -level } else { level },
            last,
        }
    }
}

/// The number that says that a DC difference follows as a plain number.
pub(crate) const DC_ESCAPE: i32 = 119;

/// Codes of the sizes of DC differences.
#[derive(Clone, Debug)]
pub(crate) struct DcCodes([[Codes; 2]; 2]);

impl DcCodes {
    pub(crate) fn new() -> Self {
        Self([
            [
                Codes::new(&DC_LUMA_0_CODES, &DC_LUMA_0_BITS),
                Codes::new(&DC_CHROMA_0_CODES, &DC_CHROMA_0_BITS),
            ],
            [
                Codes::new(&DC_LUMA_1_CODES, &DC_LUMA_1_BITS),
                Codes::new(&DC_CHROMA_1_CODES, &DC_CHROMA_1_BITS),
            ],
        ])
    }

    pub(crate) fn read(&self, bits: &mut Bits, table: usize, chroma: bool) -> Result<usize, Error> {
        self.0[table][usize::from(chroma)]
            .read(bits)
            .ok_or_else(|| Error::new("illegal DC code"))
    }
}

/// Values of the 8 x 8 blocks of a plane that later blocks are predicted from, with a border to the left and on top.
#[derive(Clone, Debug)]
pub(crate) struct BlockGrid<T> {
    stride: usize,
    values: Vec<T>,
}

impl<T: Copy> BlockGrid<T> {
    pub(crate) fn new(columns: usize, rows: usize, border: T) -> Self {
        Self {
            stride: columns + 1,
            values: vec![border; (columns + 1) * (rows + 1)],
        }
    }

    pub(crate) fn set(&mut self, x: usize, y: usize, value: T) {
        self.values[(y + 1) * self.stride + x + 1] = value;
    }

    pub(crate) fn left(&self, x: usize, y: usize) -> T {
        self.values[(y + 1) * self.stride + x]
    }

    pub(crate) fn above(&self, x: usize, y: usize) -> T {
        self.values[y * self.stride + x + 1]
    }

    pub(crate) fn above_left(&self, x: usize, y: usize) -> T {
        self.values[y * self.stride + x]
    }
}

/// The coded flag that is expected for a luma block of an intra picture.
pub(crate) fn expected_coded(grid: &BlockGrid<bool>, x: usize, y: usize) -> bool {
    if grid.above_left(x, y) == grid.above(x, y) {
        grid.left(x, y)
    } else {
        grid.above(x, y)
    }
}

/// Place of block `n` (0..4 luma, 4 and 5 chroma) of a macroblock in its plane, in blocks, and the plane.
pub(crate) fn block_place(column: usize, row: usize, n: usize) -> (usize, usize, usize) {
    if n < 4 {
        (0, column * 2 + n % 2, row * 2 + n / 2)
    } else {
        (n - 3, column, row)
    }
}
