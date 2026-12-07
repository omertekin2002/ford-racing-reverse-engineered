//! The `Math` functions the TypeScript physics calls, computed as Node 24 (V8 13.6) computes them on x86-64 Linux, in
//! portable Rust, so a native build and a `wasm32-unknown-unknown` build give the same bits as each other and as the
//! TypeScript engine.
//!
//! Rust's own `f64::sin`, `cos`, `tan`, `atan2`, `powf` and `exp_m1` call the platform's C library on native targets
//! (glibc on Linux) and a port of musl's on wasm32, and V8 uses neither throughout, so each differs from V8 somewhere:
//! measured on 400,000 physics-range samples per function against Node 24, glibc's `sin`, `cos` and `tan` differed on
//! 3.6% to 4.5% of them and its `atan2` on 18%; the `libm` crate's `sin` and `cos` on 0.9% and 1.2% (its kernels
//! evaluate fdlibm's polynomials in a different order); and the `libm` crate's fdlibm-derived `pow` on 10%.
//!
//! - [`pow`] is C's `pow` as glibc 2.39's x86-64 FMA build computes it ([`glibc_pow`]); V8's `Math.pow` and `**` call
//!   the C library's `pow` after a few special cases (see [`crate::js::pow`]), and on Linux with an FMA-capable CPU,
//!   which every x86-64 CPU since 2013 is, glibc picks that build.
//! - [`sin`] and [`cos`] are V8's fdlibm ports ([`fdlibm`]).
//! - [`tan`] and [`atan2`] are the `libm` crate's, which match V8's fdlibm `tan` and `atan2` on every sample.
//! - [`hypot`] is V8's `Math.hypot` builtin.
//!
//! These are the Node 24 results the TypeScript oracles are written with. Other JavaScript engines, other C libraries
//! (macOS, Windows) and CPUs without FMA can compute `**` differently in the last bit, so the TypeScript engine itself
//! is only reproducible to the bit on the platform it was measured on; the Rust build is reproducible everywhere.

mod fdlibm;
mod glibc_pow;
mod pow_tables;

/// C's `pow(x, y)`, as glibc's x86-64 FMA build computes it (not JavaScript's `**`: see [`crate::js::pow`]).
#[inline]
pub fn c_pow(x: f64, y: f64) -> f64 {
    glibc_pow::pow(x, y)
}

/// `Math.sin`, V8's fdlibm port. Arguments beyond 2^19 π/2 (about 823,550), which no physics angle reaches, are
/// reduced by the `libm` crate instead of fdlibm's `__kernel_rem_pio2` and may differ in the last bit.
#[inline]
pub fn sin(x: f64) -> f64 {
    fdlibm::sin(x)
}

/// `Math.cos`, with [`sin`]'s caveat.
#[inline]
pub fn cos(x: f64) -> f64 {
    fdlibm::cos(x)
}

/// `Math.tan`.
#[inline]
pub fn tan(x: f64) -> f64 {
    libm::tan(x)
}

/// `Math.expm1`: the `libm` crate's, a port of the same fdlibm `expm1` V8 uses (0 of 1,000,000 samples of the AI's and
/// the collisions' arguments differ from Node 24, where `f64::exp_m1` differs on 0.16% of them).
#[inline]
pub fn expm1(x: f64) -> f64 {
    libm::expm1(x)
}

/// `Math.acos`: the `libm` crate's fdlibm port, as V8's (0 of 1,000,000 samples over [-1, 1] differ from Node 24, where
/// `f64::acos` differs on 2.2% of them).
#[inline]
pub fn acos(x: f64) -> f64 {
    libm::acos(x)
}

/// `Math.atan2(y, x)`.
#[inline]
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}

/// `Math.hypot(...values)` as V8's builtin computes it: Infinity if any value is infinite, else NaN if any is NaN,
/// else 0 if all are zero, else the square root of the sum of the squares of each absolute value divided by the
/// largest (with Kahan compensation), times the largest.
#[inline]
pub fn hypot<const N: usize>(values: [f64; N]) -> f64 {
    let values = values.map(f64::abs);
    let mut max = 0.0f64;
    let mut nan = false;
    for value in values {
        if value.is_nan() {
            nan = true;
        } else if value > max {
            max = value;
        }
    }
    if max == f64::INFINITY {
        return f64::INFINITY;
    }
    if nan {
        return f64::NAN;
    }
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0f64, 0.0f64);
    for value in values {
        let n = value / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}
