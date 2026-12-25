//! Reading of bits, most significant first, and of variable length codes.

/// A reader over the bits of a buffer. Behind the end it reads zeros; [`Bits::left`] is negative then.
#[derive(Clone, Debug)]
pub(crate) struct Bits<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// Number of bits read so far.
    pub(crate) fn position(&self) -> usize {
        self.position
    }

    /// Number of bits not read yet.
    pub(crate) fn left(&self) -> i64 {
        self.data.len() as i64 * 8 - self.position as i64
    }

    pub(crate) fn skip(&mut self, count: usize) {
        self.position += count;
    }

    /// The next 32 bits, without reading them.
    fn peek(&self) -> u32 {
        let byte = self.position / 8;
        let mut bytes = [0; 8];
        if let Some(rest) = self.data.get(byte..) {
            let count = rest.len().min(8);
            bytes[..count].copy_from_slice(&rest[..count]);
        }
        ((u64::from_be_bytes(bytes) << (self.position % 8)) >> 32) as u32
    }

    /// The next `count` bits, 0 to 32, as a number.
    pub(crate) fn read(&mut self, count: usize) -> u32 {
        if count == 0 {
            return 0;
        }
        let value = self.peek() >> (32 - count);
        self.position += count;
        value
    }

    pub(crate) fn flag(&mut self) -> bool {
        self.read(1) != 0
    }

    /// `0`, `10` or `11`: 0, 1 or 2.
    pub(crate) fn one_of_three(&mut self) -> usize {
        if self.flag() { 1 + self.read(1) as usize } else { 0 }
    }
}

/// Codes up to this length are found in one step.
const SHORT: usize = 9;

#[derive(Clone, Copy, Debug)]
struct LongCode {
    /// The code at the top of 32 bits.
    first: u32,
    bits: u8,
    symbol: u16,
}

/// A set of variable length codes. A symbol is the index of its code.
#[derive(Clone, Debug)]
pub(crate) struct Codes {
    /// Symbol and length for each value of the next [`SHORT`] bits; length 0 for a longer or an illegal code.
    short: Vec<(u16, u8)>,
    long: Vec<LongCode>,
}

impl Codes {
    /// `codes[i]` with `bits[i]` bits stands for `i`.
    pub(crate) fn new<T: Copy + Into<u32>>(codes: &[T], bits: &[u8]) -> Self {
        assert_eq!(codes.len(), bits.len());
        let mut short = vec![(0, 0); 1 << SHORT];
        let mut long = Vec::new();
        for (symbol, (&code, &bits)) in codes.iter().zip(bits).enumerate() {
            let (first, symbol) = (code.into() << (32 - u32::from(bits)), symbol as u16);
            if usize::from(bits) <= SHORT {
                let start = (first >> (32 - SHORT)) as usize;
                short[start..start + (1 << (SHORT - usize::from(bits)))].fill((symbol, bits));
            } else {
                long.push(LongCode { first, bits, symbol });
            }
        }
        long.sort_by_key(|code| code.first);
        Self { short, long }
    }

    /// Reads one code. `None` when no code begins like this.
    pub(crate) fn read(&self, bits: &mut Bits) -> Option<usize> {
        let next = bits.peek();
        let (symbol, length) = self.short[(next >> (32 - SHORT)) as usize];
        if length != 0 {
            bits.skip(usize::from(length));
            return Some(usize::from(symbol));
        }
        let code = self
            .long
            .partition_point(|code| code.first <= next)
            .checked_sub(1)
            .map(|i| self.long[i])?;
        if (next ^ code.first) >> (32 - u32::from(code.bits)) != 0 {
            return None;
        }
        bits.skip(usize::from(code.bits));
        Some(usize::from(code.symbol))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_and_the_end() {
        let mut bits = Bits::new(&[0b1010_0101, 0xff]);
        assert_eq!(bits.read(3), 0b101);
        assert!(!bits.flag());
        assert_eq!(bits.read(8), 0b0101_1111);
        assert_eq!(bits.left(), 4);
        assert_eq!(bits.read(8), 0b1111_0000);
        assert_eq!(bits.left(), -4);
        assert_eq!(bits.read(32), 0);
    }

    #[test]
    fn short_and_long_codes() {
        let codes = Codes::new(&[0u32, 0b10, 0b1100_0000_0000, 0b1100_0000_0001], &[1, 2, 12, 12]);
        let mut bits = Bits::new(&[0b0101_1000, 0b0000_0011, 0b1100_0000, 0b0000_0000]);
        assert_eq!(codes.read(&mut bits), Some(0));
        assert_eq!(codes.read(&mut bits), Some(1));
        assert_eq!(codes.read(&mut bits), Some(3));
        assert_eq!(bits.position(), 15);
        assert_eq!(Codes::new(&[1u32], &[2]).read(&mut Bits::new(&[0x80])), None);
    }
}
