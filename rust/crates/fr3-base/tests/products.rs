//! The short forms of a product of two variables, and of such a product with a sum behind it, give the bits of the ordinary operations of [`Real`], which
//! `x87_hardware.rs` compares with a processor.

use fr3_base::num::{mul_add_s, product};
use fr3_base::r;

struct Rnd(u64);

impl Rnd {
    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Any bits, a number near 1, a number with few digits, or one of the special ones.
    fn number(&mut self) -> f32 {
        const SPECIAL: [f32; 12] = [
            0.0,
            -0.0,
            1.0,
            -1.0,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            f32::MAX,
            f32::MIN,
            f32::MIN_POSITIVE,
            -f32::MIN_POSITIVE,
            1e-45,
        ];
        let bits = self.bits();
        let sign = (bits >> 63) as u32;
        match bits % 8 {
            0 => f32::from_bits((bits >> 16) as u32),
            1 => SPECIAL[(bits >> 8) as usize % SPECIAL.len()],
            2 | 3 => (((bits >> 8) as i32) >> 20) as f32 / 16.0,
            _ => f32::from_bits(sign << 31 | (120 + (bits >> 40) as u32 % 14) << 23 | (bits >> 8) as u32 & 0x7f_ffff),
        }
    }
}

#[test]
fn short_forms_have_the_same_bits() {
    let mut q = Rnd(3);
    for i in 0..20_000_000 {
        let (a, b, mut c) = (q.number(), q.number(), q.number());
        match i % 5 {
            // almost nothing is left
            0 => c = -(r(a) * b).s(),
            // the sum is far smaller or larger than the product
            1 => c *= 1e-9,
            2 => c *= 1e9,
            _ => {}
        }
        let want = r(a) * b;
        let same = product(a, b).get().to_bits() == want.get().to_bits();
        // which of two NaN comes out is the compiler's choice
        assert!(
            same || want.get().is_nan() && product(a, b).get().is_nan(),
            "{a:e} * {b:e}"
        );
        let (got, want) = (mul_add_s(a, b, c), (want + c).s());
        let same = got.to_bits() == want.to_bits() || got.is_nan() && want.is_nan();
        assert!(same, "{a:e} * {b:e} + {c:e}: {got:e}, {want:e}");
    }
}
