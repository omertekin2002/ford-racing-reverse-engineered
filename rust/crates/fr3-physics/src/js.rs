//! JavaScript's number semantics, as the TypeScript physics relies on them.
//!
//! Rust's `f64::min`/`f64::max` ignore NaN and may return either zero for `min(0.0, -0.0)`, `f64::signum` returns 1
//! for +0 and `powi` rounds differently from V8, so the ports use these instead.

/// `Math.max(a, b)`: NaN if either is NaN, and +0 over -0.
#[inline]
pub fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        // Equal values differ only in the sign of a zero; +0 wins.
        if a.is_sign_positive() { a } else { b }
    } else if a > b {
        a
    } else {
        b
    }
}

/// `Math.min(a, b)`: NaN if either is NaN, and -0 over +0.
#[inline]
pub fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_negative() { a } else { b }
    } else if a < b {
        a
    } else {
        b
    }
}

/// `clamp` from `engine/src/math/mat4.ts`: `Math.min(max, Math.max(min, value))`, so a NaN anywhere is NaN, and a
/// `min` above `max` returns `max`.
#[inline]
pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    js_min(max, js_max(min, value))
}

/// `lerp` from `engine/src/math/mat4.ts`: `start + (end - start) * t`.
#[inline]
pub fn lerp(start: f64, end: f64, t: f64) -> f64 {
    start + (end - start) * t
}

/// `Math.sign`: -1, -0, +0, 1 or NaN.
#[inline]
pub fn sign(value: f64) -> f64 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        // ±0 and NaN return themselves.
        value
    }
}

/// `x ** y`.
///
/// V8 13.6 (Node 24) computes `**` and `Math.pow` exactly as glibc's `pow` does, and `f64::powf` calls the C
/// library's `pow`, which is glibc's on Linux: 400,000 samples of each of the physics' `x ** 54` and `x ** 3` agreed
/// bit for bit, while `powi`, binary exponentiation and the fdlibm-derived `libm` crate each differed from V8 on 6% to
/// 64% of them. (V8 12.4, in Node 22, uses yet another `pow`, so the oracle is written with Node 24.) Off Linux,
/// including `wasm32-unknown-unknown`, `powf` is another implementation and may differ in the last bit; a web build
/// that must match the TypeScript engine there needs a port of glibc's `pow`.
///
/// JavaScript's `**` differs from C's `pow` only where `y` is NaN (always NaN) or `x` is ±1 and `y` infinite (NaN,
/// where C returns 1), which are handled here.
#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    if y.is_nan() || (y.is_infinite() && x.abs() == 1.0) {
        f64::NAN
    } else {
        x.powf(y)
    }
}

/// `array[index]` for a number `index`: the element when `index` is an integer in range (`-0` reads element 0, as
/// JavaScript's `ToString(-0)` is `"0"`), otherwise `None` (`undefined`), including NaN, fractions and negatives.
#[inline]
pub fn element<T: Copy>(array: &[T], index: f64) -> Option<T> {
    // `index >= 0.0` is false for NaN; `fract` is NaN for infinities, which fail `== 0.0`.
    if index >= 0.0 && index.fract() == 0.0 && index < array.len() as f64 {
        Some(array[index as usize])
    } else {
        None
    }
}

/// `array[index]` used as a number: an element missing from a numeric array is `undefined`, which arithmetic and
/// comparisons treat exactly as NaN.
#[inline]
pub fn number_at(array: &[f64], index: f64) -> f64 {
    element(array, index).unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(a: f64, b: f64) -> bool {
        a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
    }

    #[test]
    fn min_and_max_follow_javascript() {
        assert!(same(js_max(0.0, -0.0), 0.0));
        assert!(same(js_max(-0.0, 0.0), 0.0));
        assert!(same(js_min(0.0, -0.0), -0.0));
        assert!(same(js_min(-0.0, 0.0), -0.0));
        assert!(js_max(f64::NAN, 1.0).is_nan());
        assert!(js_max(1.0, f64::NAN).is_nan());
        assert!(js_min(f64::NAN, 1.0).is_nan());
        assert!(same(js_max(-1.0, 2.0), 2.0));
        assert!(same(js_min(-1.0, 2.0), -1.0));
    }

    #[test]
    fn clamp_matches_mat4() {
        assert!(same(clamp(-0.0, 0.0, 1.0), 0.0));
        assert!(same(clamp(0.5, 0.0, 1.0), 0.5));
        assert!(same(clamp(5.0, 0.0, 1.0), 1.0));
        // min above max returns max, as Math.min(max, ...) runs last.
        assert!(same(clamp(3.0, 0.0, -1.0), -1.0));
        assert!(clamp(f64::NAN, 0.0, 1.0).is_nan());
        assert!(clamp(0.5, 0.0, f64::NAN).is_nan());
        assert!(same(lerp(1.0, 3.0, 0.5), 2.0));
        assert!(lerp(f64::NAN, 3.0, 0.0).is_nan());
    }

    #[test]
    fn sign_keeps_zeros_and_nan() {
        assert!(same(sign(0.0), 0.0));
        assert!(same(sign(-0.0), -0.0));
        assert!(sign(f64::NAN).is_nan());
        assert!(same(sign(-3.0), -1.0));
        assert!(same(sign(f64::INFINITY), 1.0));
        assert!(same(sign(5e-324), 1.0));
    }

    #[test]
    fn pow_has_javascript_special_cases() {
        assert!(pow(1.0, f64::INFINITY).is_nan());
        assert!(pow(-1.0, f64::NEG_INFINITY).is_nan());
        assert!(pow(1.0, f64::NAN).is_nan());
        assert!(same(pow(f64::NAN, 0.0), 1.0));
        assert!(same(pow(2.0, 3.0), 8.0));
        assert!(same(pow(-0.0, 3.0), -0.0));
        assert!(same(pow(0.0, 54.0), 0.0));
    }

    #[test]
    fn elements_are_read_like_javascript_properties() {
        let array = [1.0, 2.0, 3.0];
        assert_eq!(element(&array, 0.0), Some(1.0));
        assert_eq!(element(&array, -0.0), Some(1.0));
        assert_eq!(element(&array, 2.0), Some(3.0));
        assert_eq!(element(&array, 3.0), None);
        assert_eq!(element(&array, -1.0), None);
        assert_eq!(element(&array, 0.5), None);
        assert_eq!(element(&array, f64::NAN), None);
        assert_eq!(element(&array, f64::INFINITY), None);
        assert!(number_at(&array, 7.0).is_nan());
    }
}
