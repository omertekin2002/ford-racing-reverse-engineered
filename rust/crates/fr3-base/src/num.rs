//! The number model of the original.
//!
//! The game thread runs the x87 with 53-bit precision and rounding toward zero (control word 0x1e7f, set by 0x40a140
//! and 0x40a120). So
//!
//! 1. every `+ - * /` and square root is rounded to 53 bits **toward zero**: that is [`Real`];
//! 2. every store to a 32-bit variable **truncates**: that is [`Real::s`];
//! 3. it matters which intermediate values are stored and which stay on the stack.
//!
//! ```
//! use fr3_base::{Real, r};
//! // FLD a; FMUL b; FADD c; FSTP m32
//! let store = |a: f32, b: f32, c: f32| (r(a) * b + c).s();
//! assert_eq!(store(0.1, 3.0, 0.0).to_bits(), 0x3e99_9999); // nearest would be 0x3e99999a
//! ```
//!
//! Start an expression with [`r`]: `a * b` of two `f32` would be ordinary Rust arithmetic. A comparison compares the
//! unrounded stack value, as FCOM does. Constants that the exe keeps as `f32` are written as `f32` literals (compiled
//! constants are correctly rounded), the few 8-byte ones as [`Real::new`].
//!
//! Exactness: the basic operations, the square root, stores and conversions equal the hardware bit for bit
//! (`tests/x87_hardware.rs`). The transcendental instructions leave 64 bits on the real stack; here their result is the
//! exact value truncated to 53 bits. A direct store therefore gives the same `f32`; the exceptions are arguments for
//! which the hardware's own last bit decides (about one in 2^29). Where the code adds 1 to a sine or cosine the other
//! 11 bits show: [`Real::sin_plus_one`], [`Real::cos_plus_one`].

use crate::dd::{self, Dd, exp2m1, sin_cos_x87, two_prod, two_sum, y_log2};
use std::cmp::Ordering;
use std::ops::{Add, Div, Mul, Neg, Sub};

/// A value on the x87 stack at 53-bit precision, rounding toward zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Real(f64);

/// Loads a 32-bit variable onto the stack (FLD m32).
#[inline]
pub const fn r(x: f32) -> Real {
    Real(x as f64)
}

/// Rounds `v`, the nearest `f64` to a value with rounding error `e`, toward zero.
#[inline]
fn chop(v: f64, e: f64) -> Real {
    // whether a result was rounded up is a coin toss, so there is no branch
    let up = (e != 0.0) & (v != 0.0) & ((e < 0.0) == (v > 0.0)) & v.is_finite();
    Real(f64::from_bits(v.to_bits() - u64::from(up)))
}

/// `r(a) * b`: the product of two variables needs no rounding.
#[inline]
pub fn product(a: f32, b: f32) -> Real {
    Real(f64::from(a) * f64::from(b))
}

/// `(r(a) * b + c).s()`, the step of all products of matrices, in fewer instructions.
#[inline]
pub fn mul_add_s(a: f32, b: f32, c: f32) -> f32 {
    let (sum, error) = two_sum(f64::from(a) * f64::from(b), f64::from(c));
    let stored = sum as f32;
    // how far the nearest f32 is from the exact sum: it is one step too far from zero when both have the same sign
    let off = (f64::from(stored) - sum) - error;
    let up = ((off > 0.0) & (stored > 0.0)) | ((off < 0.0) & (stored < 0.0));
    f32::from_bits(stored.to_bits() - u32::from(up))
}

/// The exponential of a stack value of up to 64 bits.
fn exp_x87(x: Dd) -> f64 {
    // log2(e) truncated to the 64 bits of the stack
    const L2E: Dd = Dd::new(std::f64::consts::LOG2_E, 2.027_458_062_547_893_3e-17);
    if x.hi <= -709.782_712_893_383_9 {
        return 0.0;
    }
    if x.hi > 709.782_712_893_383_9 {
        return f64::INFINITY;
    }
    let t = L2E.mul(x).chop53();
    let whole = t.trunc();
    let part = t - whole;
    let m = if part == 0.0 {
        1.0
    } else {
        Dd::new(1.0, 0.0).add(exp2m1(part).chop64()).chop53()
    };
    let half = |n: i64| f64::from_bits(((n + 1023) as u64) << 52);
    let n = whole as i64;
    m * half(n / 2) * half(n - n / 2)
}

impl Real {
    /// Zero.
    pub const ZERO: Self = Self(0.0);
    /// One.
    pub const ONE: Self = Self(1.0);

    /// An 8-byte constant or variable (FLD m64), or any exact value.
    #[inline]
    pub const fn new(x: f64) -> Self {
        Self(x)
    }

    /// An integer (FILD).
    #[inline]
    pub const fn int(x: i32) -> Self {
        Self(x as f64)
    }

    /// The stack value as an `f64`. An FST m64 stores exactly this.
    #[inline]
    pub const fn get(self) -> f64 {
        self.0
    }

    /// Stores into a 32-bit variable (FST m32): truncated toward zero.
    #[inline]
    pub fn s(self) -> f32 {
        let y = self.0 as f32;
        let up = f64::from(y).abs() > self.0.abs();
        f32::from_bits(y.to_bits() - u32::from(up))
    }

    /// FABS.
    #[inline]
    pub fn abs(self) -> Self {
        Self(self.0.abs())
    }

    /// FSQRT. A negative operand gives NaN.
    #[inline]
    pub fn sqrt(self) -> Self {
        let q = self.0.sqrt();
        if !q.is_finite() {
            return Self(q);
        }
        let (p, e) = two_prod(q, q);
        chop(q, (self.0 - p) - e)
    }

    /// `min` as the code writes it: the other operand when they compare equal or unordered.
    #[inline]
    pub fn min(self, o: impl Into<Self>) -> Self {
        let o = o.into();
        if self < o { self } else { o }
    }

    /// `max`, see [`Real::min`].
    #[inline]
    pub fn max(self, o: impl Into<Self>) -> Self {
        let o = o.into();
        if self > o { self } else { o }
    }

    /// `lo` below `lo`, `hi` above `hi`.
    #[inline]
    pub fn clamp(self, lo: impl Into<Self>, hi: impl Into<Self>) -> Self {
        let (lo, hi) = (lo.into(), hi.into());
        if self < lo {
            lo
        } else if self > hi {
            hi
        } else {
            self
        }
    }

    /// FISTP m32 with the game's rounding mode, also 0x40a070: truncates. Out of range or NaN gives `i32::MIN`, as the
    /// hardware does.
    #[inline]
    pub fn to_i32(self) -> i32 {
        let t = self.0.trunc();
        if (-2_147_483_648.0..2_147_483_648.0).contains(&t) {
            t as i32
        } else {
            i32::MIN
        }
    }

    /// FRNDINT with truncation (0x5336da).
    #[inline]
    pub fn trunc(self) -> Self {
        Self(self.0.trunc())
    }

    /// C `floor` (0x53415d).
    #[inline]
    pub fn floor(self) -> Self {
        Self(self.0.floor())
    }

    /// C `ceil` (0x5343c4).
    #[inline]
    pub fn ceil(self) -> Self {
        Self(self.0.ceil())
    }

    /// `x - trunc(x)`: negative for a negative `x` (0x42acd0, which goes through 32-bit variables: `x` is stored).
    #[inline]
    pub fn frac(self) -> f32 {
        let x = self.s();
        (r(x) - Self::int(r(x).to_i32()).s()).s()
    }

    /// FSIN. The argument is reduced with the 66-bit pi of the x87.
    pub fn sin(self) -> Self {
        if self.0 == 0.0 {
            self
        } else {
            Self(sin_cos_x87(self.0).0.chop53())
        }
    }

    /// FCOS.
    pub fn cos(self) -> Self {
        Self(sin_cos_x87(self.0).1.chop53())
    }

    /// FSIN, FLD1, FADDP. Close to 0 the bits show that the 64-bit sine has beyond 53.
    pub fn sin_plus_one(self) -> Self {
        Self(sin_cos_x87(self.0).0.chop64().add(Dd::new(1.0, 0.0)).chop53())
    }

    /// FCOS, FLD1, FADDP.
    pub fn cos_plus_one(self) -> Self {
        Self(sin_cos_x87(self.0).1.chop64().add(Dd::new(1.0, 0.0)).chop53())
    }

    /// FPTAN.
    pub fn tan(self) -> Self {
        if self.0 == 0.0 {
            return self;
        }
        let (s, c) = sin_cos_x87(self.0);
        Self(s.div(c).chop53())
    }

    /// FPATAN, the C library's `atan2(self, x)` (0x534393).
    pub fn atan2(self, x: impl Into<Self>) -> Self {
        let x = x.into();
        if self.0 == 0.0 && x.0 > 0.0 {
            return self; // with its sign, which the two-part numbers lose
        }
        Self(dd::atan2(self.0, x.0).chop53())
    }

    /// C `atan` (0x53437e).
    pub fn atan(self) -> Self {
        self.atan2(Self::ONE)
    }

    /// C `asin` (0x534420): `atan2(x, sqrt(1 - x * x))`, no protection against |x| > 1 (gives NaN).
    pub fn asin(self) -> Self {
        self.atan2((Self::ONE - self * self).sqrt())
    }

    /// C `acos` (0x534448): pi/2 - asin(x), exactly 0 or pi when `1 - x * x` is 0.
    pub fn acos(self) -> Self {
        let q = Self::ONE - self * self;
        if q.0 == 0.0 {
            return if self.0 < 0.0 {
                Self(std::f64::consts::PI)
            } else {
                Self::ZERO
            };
        }
        // the pi/2 it subtracts from (0x595328) is an 80-bit constant with the value of the f64
        let a = dd::atan2(self.0, q.sqrt().0).chop64();
        Self(Dd::new(std::f64::consts::FRAC_PI_2, 0.0).sub(a).chop53())
    }

    /// F2XM1: 2^x - 1, |x| <= 1.
    pub fn f2xm1(self) -> Self {
        if self.0 == 0.0 {
            self
        } else {
            Self(exp2m1(self.0).chop53())
        }
    }

    /// FYL2X: `y * log2(self)` for a positive number.
    pub fn y_log2(self, y: impl Into<Self>) -> Self {
        if self.0 == 1.0 {
            Self::ZERO
        } else {
            Self(y_log2(y.into().0, self.0).chop53())
        }
    }

    /// Natural logarithm as the exe forms it (FLDLN2, FYL2X). ln 2 comes from the stack's 64-bit constant.
    pub fn ln(self) -> Self {
        if self.0 == 1.0 {
            return Self::ZERO;
        }
        Self(y_log2(1.0, self.0).mul(dd::LN2.chop64()).chop53())
    }

    /// e^x: the C library's `exp` (0x538faa) and the inline form of 0x504c75: FLDL2E, FMUL, split into whole and
    /// fractional part, F2XM1, + 1, FSCALE. Exactly 0 from -709.78 downwards.
    pub fn exp(self) -> Self {
        Self(exp_x87(Dd::new(self.0, 0.0)))
    }

    /// C `pow(self, y)` (0x5342f9): repeated squaring for a whole `y` below 65536, else `exp(y * ln|x|)`.
    pub fn powf(self, y: impl Into<Self>) -> Self {
        let (x, y) = (self, y.into());
        if y.0 == 0.0 {
            return Self::ONE;
        }
        if x.0 == 0.0 {
            return if y.0 > 0.0 { Self::ZERO } else { Self(f64::INFINITY) };
        }
        let whole = y.0.trunc() == y.0;
        // the library squares only when |y| is whole and below 65536 (0x534222 .. 0x534258)
        if whole && y.0.abs() < 65536.0 {
            let p = x.powi(y.0.abs() as u32);
            return if y.0 < 0.0 { Self::ONE / p } else { p };
        }
        let odd = whole && (y.0 % 2.0).abs() == 1.0;
        let ln = y_log2(dd::LN2.chop64().mul_f(y.0).chop53(), x.0.abs()).chop64();
        let v = Self(exp_x87(ln));
        if x.0 < 0.0 && odd { -v } else { v }
    }

    /// Whole power by repeated squaring in the library's order (0x5342d6).
    pub fn powi(self, mut n: u32) -> Self {
        if n == 0 {
            return Self::ONE;
        }
        let mut x = self;
        while n & 1 == 0 {
            x = x * x;
            n >>= 1;
        }
        let mut p = x;
        n >>= 1;
        while n != 0 {
            x = x * x;
            if n & 1 == 1 {
                p = p * x;
            }
            n >>= 1;
        }
        p
    }

    /// Order of two values, `None` with a NaN.
    pub fn compare(self, o: impl Into<Self>) -> Option<Ordering> {
        self.partial_cmp(&o.into())
    }
}

impl From<f32> for Real {
    #[inline]
    fn from(x: f32) -> Self {
        r(x)
    }
}

impl PartialEq<f32> for Real {
    #[inline]
    fn eq(&self, o: &f32) -> bool {
        self.0 == *o as f64
    }
}

impl PartialOrd<f32> for Real {
    #[inline]
    fn partial_cmp(&self, o: &f32) -> Option<Ordering> {
        self.0.partial_cmp(&(*o as f64))
    }
}

impl Neg for Real {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl Add for Real {
    type Output = Self;
    #[inline]
    fn add(self, o: Self) -> Self {
        let (s, e) = two_sum(self.0, o.0);
        chop(s, e)
    }
}

impl Sub for Real {
    type Output = Self;
    #[inline]
    fn sub(self, o: Self) -> Self {
        let (s, e) = two_sum(self.0, -o.0);
        chop(s, e)
    }
}

impl Mul for Real {
    type Output = Self;
    #[inline]
    fn mul(self, o: Self) -> Self {
        let (p, e) = two_prod(self.0, o.0);
        chop(p, e)
    }
}

impl Div for Real {
    type Output = Self;
    #[inline]
    fn div(self, o: Self) -> Self {
        let q = self.0 / o.0;
        if !q.is_finite() {
            return Self(q);
        }
        let (p, e) = two_prod(q, o.0);
        let rest = (self.0 - p) - e;
        chop(q, if o.0 < 0.0 { -rest } else { rest })
    }
}

macro_rules! mixed {
    ($($op:ident $f:ident),*) => {$(
        impl $op<f32> for Real {
            type Output = Real;
            #[inline]
            fn $f(self, o: f32) -> Real {
                self.$f(r(o))
            }
        }
        impl $op<Real> for f32 {
            type Output = Real;
            #[inline]
            fn $f(self, o: Real) -> Real {
                r(self).$f(o)
            }
        }
    )*};
}
mixed!(Add add, Sub sub, Mul mul, Div div);

/// `clamp` on stored values: `lo` below `lo`, `hi` above `hi`.
#[inline]
pub fn clamp(x: f32, lo: f32, hi: f32) -> f32 {
    r(x).clamp(lo, hi).s()
}

/// Sign as the original writes it: -1 below zero, else 1 (0 gives 1).
#[inline]
pub fn sgn(x: impl Into<Real>) -> f32 {
    if x.into().get() < 0.0 { -1.0 } else { 1.0 }
}

/// FSINCOS into two variables: `(sin, cos)` (0x42cf90).
pub fn sin_cos(a: f32) -> (f32, f32) {
    if a == 0.0 {
        return (a, 1.0);
    }
    let (s, c) = sin_cos_x87(a as f64);
    (Real(s.chop53()).s(), Real(c.chop53()).s())
}

/// Brings a lap fraction into 0..1 by whole steps, each stored (0x42b070). A negative number smaller than about 3e-8
/// gives exactly 1.0.
pub fn wrap01(mut x: f32) -> f32 {
    while x >= 1.0 {
        x = (r(x) - 1.0).s();
    }
    while x < 0.0 {
        x = (r(x) + 1.0).s();
    }
    x
}
