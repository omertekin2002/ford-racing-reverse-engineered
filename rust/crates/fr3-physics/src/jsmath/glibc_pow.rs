//! glibc's `pow` (`sysdeps/ieee754/dbl-64/e_pow.c`, from Arm's optimized-routines, MIT OR Apache-2.0 WITH
//! LLVM-exception), exactly as glibc 2.39's x86-64 FMA build (`__ieee754_pow_fma`, the one its ifunc picks on any CPU
//! with FMA) computes it. That build is compiled with GCC's default floating-point contraction, so beyond the source's
//! own `__builtin_fma`s, GCC fused most multiply-adds; each `mul_add` here is one `vfmadd`/`vfmsub` of its machine
//! code, traced instruction by instruction, and every other operation rounds separately as there. `f64::mul_add` is
//! a correctly rounded fused multiply-add on every target (a software one where the CPU has none, as on wasm32), so
//! this gives the same bits everywhere.

use super::pow_tables::*;

const N_LOG: u64 = 128;
const N_EXP: u64 = 128;
const OFF: u64 = 0x3fe6955500000000;
const SIGN_BIAS: u64 = 0x800 << 7;

#[inline(always)]
fn d(bits: u64) -> f64 {
    f64::from_bits(bits)
}

#[inline(always)]
fn top12(x: f64) -> u32 {
    (x.to_bits() >> 52) as u32
}

/// `log(x)` as `(hi, tail)`, with `ix` normalised as `log_inline` expects.
#[inline(always)]
fn log_inline(ix: u64) -> (f64, f64) {
    let tmp = ix.wrapping_sub(OFF);
    let i = ((tmp >> (52 - 7)) % N_LOG) as usize;
    let k = (tmp as i64) >> 52;
    let iz = ix.wrapping_sub(tmp & (0xfff << 52));
    let z = d(iz);
    let kd = k as f64;
    let [invc, logc, logctail] = POW_TAB[i].map(d);
    let a = POW_POLY.map(d);
    let r = z.mul_add(invc, -1.0);
    let t1 = kd.mul_add(d(POW_LN2HI), logc);
    let t2 = t1 + r;
    let lo1 = kd.mul_add(d(POW_LN2LO), logctail);
    let lo2 = t1 - t2 + r;
    let ar = a[0] * r;
    let ar2 = r * ar;
    let ar3 = r * ar2;
    let hi = t2 + ar2;
    let lo3 = ar.mul_add(r, -ar2);
    let lo4 = t2 - hi + ar2;
    // p = ar3 * q, fused into the sum of the low parts.
    let q = ar2.mul_add(
        r.mul_add(a[6], a[5]).mul_add(ar2, r.mul_add(a[4], a[3])),
        r.mul_add(a[2], a[1]),
    );
    let lo = ar3.mul_add(q, lo1 + lo2 + lo3 + lo4);
    let y = hi + lo;
    (y, hi - y + lo)
}

#[inline(always)]
fn specialcase(tmp: f64, sbits: u64, ki: u64) -> f64 {
    if ki & 0x8000_0000 == 0 {
        // k > 0: the exponent of scale might have overflowed by <= 460.
        let scale = d(sbits.wrapping_sub(1009 << 52));
        return scale.mul_add(tmp, scale) * d(0x7f00000000000000); // 0x1p1009
    }
    // k < 0: take care in the subnormal range.
    let sbits = sbits.wrapping_add(1022 << 52);
    let scale = d(sbits);
    let mut y = scale + scale * tmp;
    if y.abs() < 1.0 {
        let one = if y < 0.0 { -1.0 } else { 1.0 };
        let mut lo = scale - y + scale * tmp;
        let hi = one + y;
        lo += one - hi + y;
        y = (hi + lo) - one;
        if y == 0.0 {
            y = d(sbits & 0x8000_0000_0000_0000);
        }
    }
    d(0x0010000000000000) * y // 0x1p-1022
}

#[inline(always)]
fn exp_inline(x: f64, xtail: f64, sign_bias: u64) -> f64 {
    let mut abstop = top12(x) & 0x7ff;
    if abstop.wrapping_sub(top12(d(0x3c90000000000000))) >= top12(512.0).wrapping_sub(top12(d(0x3c90000000000000))) {
        if abstop.wrapping_sub(top12(d(0x3c90000000000000))) >= 0x8000_0000 {
            // Tiny x: 1 + x, which rounds to ±1.
            let one = 1.0 + x;
            return if sign_bias != 0 { -one } else { one };
        }
        if abstop >= top12(1024.0) {
            let tiny = if sign_bias != 0 { -0.0 } else { 0.0 };
            let huge = if sign_bias != 0 {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            };
            return if x.to_bits() >> 63 != 0 { tiny } else { huge };
        }
        abstop = 0;
    }
    let shift = d(EXP_SHIFT);
    let mut kd = x.mul_add(d(EXP_INVLN2N), shift);
    let ki = kd.to_bits();
    kd -= shift;
    let r = kd.mul_add(d(EXP_NEGLN2LON), kd.mul_add(d(EXP_NEGLN2HIN), x)) + xtail;
    let idx = (2 * (ki % N_EXP)) as usize;
    let top = ki.wrapping_add(sign_bias) << (52 - 7);
    let tail = d(EXP_TAB[idx]);
    let sbits = EXP_TAB[idx + 1].wrapping_add(top);
    let [c2, c3, c4, c5] = EXP_POLY.map(d);
    let r2 = r * r;
    let tmp = r
        .mul_add(c5, c4)
        .mul_add(r2 * r2, r.mul_add(c3, c2).mul_add(r2, tail + r));
    if abstop == 0 {
        return specialcase(tmp, sbits, ki);
    }
    let scale = d(sbits);
    tmp.mul_add(scale, scale)
}

/// 0 if not an integer, 1 if odd, 2 if even (`iy` a nonzero finite value's bits).
#[inline(always)]
fn checkint(iy: u64) -> u32 {
    let e = (iy >> 52 & 0x7ff) as i32;
    if e < 0x3ff {
        return 0;
    }
    if e > 0x3ff + 52 {
        return 2;
    }
    let bit = 1u64 << (0x3ff + 52 - e);
    if iy & (bit - 1) != 0 {
        0
    } else if iy & bit != 0 {
        1
    } else {
        2
    }
}

#[inline(always)]
fn zeroinfnan(i: u64) -> bool {
    (2u64.wrapping_mul(i)).wrapping_sub(1) >= 2u64.wrapping_mul(f64::INFINITY.to_bits()).wrapping_sub(1)
}

/// C's `pow(x, y)` as glibc's x86-64 FMA build computes it.
pub(super) fn pow(x: f64, y: f64) -> f64 {
    let mut sign_bias = 0;
    let mut ix = x.to_bits();
    let iy = y.to_bits();
    let mut topx = top12(x);
    let topy = top12(y);
    if topx.wrapping_sub(0x001) >= 0x7ff - 0x001 || (topy & 0x7ff).wrapping_sub(0x3be) >= 0x43e - 0x3be {
        if zeroinfnan(iy) {
            if 2u64.wrapping_mul(iy) == 0 {
                return 1.0;
            }
            if ix == 1f64.to_bits() {
                return 1.0;
            }
            if 2u64.wrapping_mul(ix) > 2u64.wrapping_mul(f64::INFINITY.to_bits())
                || 2u64.wrapping_mul(iy) > 2u64.wrapping_mul(f64::INFINITY.to_bits())
            {
                return x + y;
            }
            if 2u64.wrapping_mul(ix) == 2u64.wrapping_mul(1f64.to_bits()) {
                return 1.0;
            }
            if (2u64.wrapping_mul(ix) < 2u64.wrapping_mul(1f64.to_bits())) == (iy >> 63 == 0) {
                return 0.0;
            }
            return y * y;
        }
        if zeroinfnan(ix) {
            let mut x2 = x * x;
            if ix >> 63 != 0 && checkint(iy) == 1 {
                x2 = -x2;
            }
            return if iy >> 63 != 0 { 1.0 / x2 } else { x2 };
        }
        // x and y are nonzero finite.
        if ix >> 63 != 0 {
            let yint = checkint(iy);
            if yint == 0 {
                return f64::NAN;
            }
            if yint == 1 {
                sign_bias = SIGN_BIAS;
            }
            ix &= 0x7fff_ffff_ffff_ffff;
            topx &= 0x7ff;
        }
        if (topy & 0x7ff).wrapping_sub(0x3be) >= 0x43e - 0x3be {
            if ix == 1f64.to_bits() {
                return 1.0;
            }
            if (topy & 0x7ff) < 0x3be {
                return if ix > 1f64.to_bits() { 1.0 + y } else { 1.0 - y };
            }
            return if (ix > 1f64.to_bits()) == (topy < 0x800) {
                f64::INFINITY
            } else {
                0.0
            };
        }
        if topx == 0 {
            // Normalise a subnormal x so its exponent becomes negative.
            ix = (x * d(0x4330000000000000)).to_bits(); // 0x1p52
            ix &= 0x7fff_ffff_ffff_ffff;
            ix = ix.wrapping_sub(52 << 52);
        }
    }
    let (hi, lo) = log_inline(ix);
    let ehi = y * hi;
    let elo = y.mul_add(lo, hi.mul_add(y, -ehi));
    exp_inline(ehi, elo, sign_bias)
}
