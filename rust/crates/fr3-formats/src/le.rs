//! Little-endian arrays borrowed from a parser's input, like TypeScript's typed-array views of it.

use std::fmt;

macro_rules! le_array {
    ($(#[$doc:meta])* $name:ident, $word:ty, $size:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Default)]
        pub struct $name<'a>(pub(crate) &'a [u8]);

        impl<'a> $name<'a> {
            /// The little-endian bytes, `len() * size_of::<word>()` of them.
            pub fn as_bytes(self) -> &'a [u8] {
                self.0
            }

            pub fn len(self) -> usize {
                self.0.len() / $size
            }

            pub fn is_empty(self) -> bool {
                self.0.is_empty()
            }

            pub fn get(self, index: usize) -> Option<$word> {
                let start = index.checked_mul($size)?;
                let word = self.0.get(start..)?.first_chunk::<$size>()?;
                Some(<$word>::from_le_bytes(*word))
            }

            pub fn iter(self) -> impl ExactSizeIterator<Item = $word> + 'a {
                self.0.as_chunks::<$size>().0.iter().map(|word| <$word>::from_le_bytes(*word))
            }

            pub fn to_vec(self) -> Vec<$word> {
                self.iter().collect()
            }
        }

        impl fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_list().entries(self.iter()).finish()
            }
        }
    };
}

le_array!(
    /// Little-endian `u16`s borrowed from the input, like a `Uint16Array` view of it.
    U16s,
    u16,
    2
);
le_array!(
    /// Little-endian `u32`s borrowed from the input, like a `Uint32Array` view of it.
    U32s,
    u32,
    4
);
le_array!(
    /// Little-endian `f32`s borrowed from the input, like a `Float32Array` view of it. Equality compares the bytes,
    /// so it is bitwise: `NaN`s with the same bits are equal, and `0.0` and `-0.0` are not.
    F32s,
    f32,
    4
);

/// Pairs of little-endian `u32`s borrowed from the input, like TypeScript's `[number, number][]`.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct WordPairs<'a>(pub(crate) &'a [u8]);

impl<'a> WordPairs<'a> {
    /// The little-endian bytes, eight per pair.
    pub fn as_bytes(self) -> &'a [u8] {
        self.0
    }

    pub fn len(self) -> usize {
        self.0.len() / 8
    }

    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    pub fn get(self, index: usize) -> Option<[u32; 2]> {
        let words = U32s(self.0);
        Some([words.get(index.checked_mul(2)?)?, words.get(index * 2 + 1)?])
    }

    pub fn iter(self) -> impl ExactSizeIterator<Item = [u32; 2]> + 'a {
        self.0.as_chunks::<8>().0.iter().map(|pair| {
            let (first, second) = pair.split_at(4);
            [first, second].map(|word| u32::from_le_bytes(word.try_into().expect("4 bytes")))
        })
    }

    pub fn to_vec(self) -> Vec<[u32; 2]> {
        self.iter().collect()
    }
}

impl fmt::Debug for WordPairs<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrowed_floats_and_pairs_read_little_endian_words() {
        let bytes = [0, 0, 0x80, 0x3f, 2, 0, 0, 0];
        let floats = F32s(&bytes);
        assert_eq!((floats.len(), floats.get(0), floats.get(2)), (2, Some(1.0), None));
        assert_eq!(floats.get(1).map(f32::to_bits), Some(2));
        let pairs = WordPairs(&bytes);
        assert_eq!(
            (pairs.len(), pairs.get(0), pairs.get(1), pairs.get(usize::MAX)),
            (1, Some([0x3f80_0000, 2]), None, None)
        );
        assert_eq!(pairs.to_vec(), [[0x3f80_0000, 2]]);
        assert_eq!(format!("{pairs:?}"), "[[1065353216, 2]]");
        assert!(WordPairs::default().is_empty() && F32s::default().is_empty());
    }
}
