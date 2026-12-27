//! Pictures: planes of samples, what both video decoders do with blocks, and the conversion to RGB.

/// One colour plane of a picture that is being decoded; whole macroblocks.
#[derive(Clone, Debug, Default)]
pub(crate) struct Plane {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) samples: Vec<u8>,
}

impl Plane {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            samples: vec![0; width * height],
        }
    }

    /// The upper left `width` x `height` samples.
    fn cropped(&self, width: usize, height: usize) -> Vec<u8> {
        self.samples
            .chunks_exact(self.width)
            .take(height)
            .flat_map(|row| &row[..width])
            .copied()
            .collect()
    }

    /// Writes a block of 8 x 8 values, limited to 0..=255.
    pub(crate) fn put(&mut self, x: usize, y: usize, block: &[i16; 64]) {
        for (row, values) in block.as_chunks::<8>().0.iter().enumerate() {
            let start = (y + row) * self.width + x;
            for (sample, &value) in self.samples[start..start + 8].iter_mut().zip(values) {
                *sample = value.clamp(0, 255) as u8;
            }
        }
    }

    /// Adds a block of 8 x 8 values to the samples.
    pub(crate) fn add(&mut self, x: usize, y: usize, block: &[i16; 64]) {
        for (row, values) in block.as_chunks::<8>().0.iter().enumerate() {
            let start = (y + row) * self.width + x;
            for (sample, &value) in self.samples[start..start + 8].iter_mut().zip(values) {
                *sample = (i32::from(*sample) + i32::from(value)).clamp(0, 255) as u8;
            }
        }
    }

    /// Sum of the 8 x 8 samples at a place.
    pub(crate) fn sum(&self, x: usize, y: usize) -> i32 {
        (y..y + 8)
            .flat_map(|y| &self.samples[y * self.width + x..][..8])
            .map(|&sample| i32::from(sample))
            .sum()
    }
}

/// The three planes of a picture that is being decoded.
#[derive(Clone, Debug, Default)]
pub(crate) struct Planes(pub(crate) [Plane; 3]);

impl Planes {
    /// `columns` x `rows` macroblocks.
    pub(crate) fn new(columns: usize, rows: usize) -> Self {
        let chroma = Plane::new(columns * 8, rows * 8);
        Self([Plane::new(columns * 16, rows * 16), chroma.clone(), chroma])
    }

    pub(crate) fn picture(&self, width: usize, height: usize) -> Picture {
        let [y, u, v] = &self.0;
        let chroma = |plane: &Plane| plane.cropped(width.div_ceil(2), height.div_ceil(2));
        Picture {
            width,
            height,
            planes: [y.cropped(width, height), chroma(u), chroma(v)],
        }
    }
}

/// A decoded picture: Y, U and V, 4:2:0, 16..=235 is black to white.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// The Y, U and V planes without padding. U and V have half the width and height, rounded up.
    pub planes: [Vec<u8>; 3],
}

impl Picture {
    /// The picture as R, G, B, 255 for each pixel, first row on top.
    ///
    /// BT.601 with 16 bits of fraction, rounded to the nearest; U and V count for 2 x 2 pixels. The pictures of the game are
    /// grey (but for traces of colour in `comp.wmv`), so a pixel is `(Y - 16) * 255 / 219` three times.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.width * self.height * 4);
        let half = self.width.div_ceil(2);
        let [luma, u, v] = &self.planes;
        for (y, row) in luma.chunks_exact(self.width.max(1)).enumerate() {
            let (u, v) = (&u[y / 2 * half..], &v[y / 2 * half..]);
            for (x, &sample) in row.iter().enumerate() {
                let c = 76_309 * (i32::from(sample) - 16) + (1 << 15);
                let (d, e) = (i32::from(u[x / 2]) - 128, i32::from(v[x / 2]) - 128);
                let level = |value: i32| (value >> 16).clamp(0, 255) as u8;
                out.extend([
                    level(c + 104_597 * e),
                    level(c - 25_675 * d - 53_279 * e),
                    level(c + 132_201 * d),
                    255,
                ]);
            }
        }
        out
    }
}
