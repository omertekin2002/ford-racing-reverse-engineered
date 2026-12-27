//! Double-double arithmetic (about 106 bits): only used to find the correctly truncated result of the x87's
//! transcendental instructions. Ordinary round-to-nearest `f64` operations inside.

/// An unevaluated sum `hi + lo` with `|lo| <= ulp(hi) / 2`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dd {
    pub hi: f64,
    pub lo: f64,
}

/// `a + b` and its exact rounding error.
#[inline]
pub(crate) fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let t = s - a;
    (s, (a - (s - t)) + (b - t))
}

/// `a * b` and its exact rounding error (Dekker). Exact unless the product or a factor is close to the ends of the
/// exponent range; [`mul_err`] covers those.
#[inline]
fn dekker(a: f64, b: f64) -> (f64, f64) {
    const SPLIT: f64 = 134_217_729.0; // 2^27 + 1
    let p = a * b;
    let (ca, cb) = (SPLIT * a, SPLIT * b);
    let (ah, bh) = (ca - (ca - a), cb - (cb - b));
    let (al, bl) = (a - ah, b - bh);
    (p, ((ah * bh - p) + ah * bl + al * bh) + al * bl)
}

/// `a * b` and its exact rounding error. No fused multiply-add on the common path: it is a slow library call on wasm32.
#[inline]
pub(crate) fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    if p.abs() > 1e-280 && a.abs() < 1e280 && b.abs() < 1e280 && p.abs() < 1e290 {
        dekker(a, b)
    } else if a == 0.0 || b == 0.0 {
        // most zeros come here; `mul_add` is a slow function where the processor has no instruction for it
        (p, 0.0)
    } else if p.is_finite() {
        (p, a.mul_add(b, -p))
    } else {
        (p, 0.0)
    }
}

impl Dd {
    pub(crate) const fn new(hi: f64, lo: f64) -> Self {
        Self { hi, lo }
    }

    fn norm(a: f64, b: f64) -> Self {
        let s = a + b;
        Self::new(s, b - (s - a))
    }

    pub(crate) fn add(self, o: Self) -> Self {
        let (s, e) = two_sum(self.hi, o.hi);
        let (t, f) = two_sum(self.lo, o.lo);
        let a = Self::norm(s, e + t);
        Self::norm(a.hi, a.lo + f)
    }

    pub(crate) fn neg(self) -> Self {
        Self::new(-self.hi, -self.lo)
    }

    pub(crate) fn sub(self, o: Self) -> Self {
        self.add(o.neg())
    }

    pub(crate) fn mul(self, o: Self) -> Self {
        let (p, e) = two_prod(self.hi, o.hi);
        Self::norm(p, e + (self.hi * o.lo + self.lo * o.hi))
    }

    pub(crate) fn mul_f(self, b: f64) -> Self {
        let (p, e) = two_prod(self.hi, b);
        Self::norm(p, e + self.lo * b)
    }

    pub(crate) fn div(self, o: Self) -> Self {
        let q1 = self.hi / o.hi;
        let r = self.sub(o.mul_f(q1));
        let q2 = r.hi / o.hi;
        let r = r.sub(o.mul_f(q2));
        let q3 = r.hi / o.hi;
        Self::norm(q1, q2).add(Self::new(q3, 0.0))
    }

    /// The value truncated toward zero to 53 significant bits.
    pub(crate) fn chop53(self) -> f64 {
        let (h, l) = two_sum(self.hi, self.lo);
        if l != 0.0 && h != 0.0 && (l < 0.0) == (h > 0.0) {
            toward_zero(h)
        } else {
            h
        }
    }

    /// The value truncated toward zero to 64 significant bits: what a transcendental instruction leaves on the stack.
    pub(crate) fn chop64(self) -> Self {
        let (h, l) = two_sum(self.hi, self.lo);
        if l == 0.0 || h == 0.0 {
            return Self::new(h, l);
        }
        let mut q = ulp(h) / 2048.0;
        if h.to_bits() << 12 == 0 && (l < 0.0) == (h > 0.0) {
            q /= 2.0; // just below a power of two the spacing is half as wide
        }
        let k = l / q;
        Self::new(h, if h > 0.0 { k.floor() } else { k.ceil() } * q)
    }
}

/// The next `f64` toward zero. `x` is finite and not zero.
#[inline]
fn toward_zero(x: f64) -> f64 {
    f64::from_bits(x.to_bits() - 1)
}

fn ulp(x: f64) -> f64 {
    let a = x.abs();
    f64::from_bits(a.to_bits() + 1) - a
}

/// pi/2 with 66 significant bits, as the x87's argument reduction uses it, in two exact parts.
const X87_PIO2: [f64; 2] = [
    0xC90F_DAA2_u32 as f64 / 2_147_483_648.0,
    0x2_168C_234C_u64 as f64 / 1.475_739_525_896_764_1e20,
];
/// pi/2 with about 160 bits.
const PIO2: [f64; 3] = [
    std::f64::consts::FRAC_PI_2,
    6.123_233_995_736_766e-17,
    -1.497_384_904_859_183_3e-33,
];
pub(crate) const LN2: Dd = Dd::new(std::f64::consts::LN_2, 2.319_046_813_846_299_6e-17);

/// Sine and cosine of a reduced argument, |x| <= pi/4.
fn kernel(x: Dd) -> (Dd, Dd) {
    let xx = x.mul(x);
    let (mut s, mut c) = (x, Dd::new(1.0, 0.0));
    let (mut ts, mut tc) = (x, Dd::new(1.0, 0.0));
    let mut n = 1.0;
    while n < 32.0 {
        tc = tc.mul(xx).div(Dd::new(-(n * (n + 1.0)), 0.0));
        ts = ts.mul(xx).div(Dd::new(-((n + 1.0) * (n + 2.0)), 0.0));
        c = c.add(tc);
        s = s.add(ts);
        if tc.hi.abs() < 1e-34 {
            break;
        }
        n += 2.0;
    }
    (s, c)
}

fn quadrant(k: f64, x: Dd) -> (Dd, Dd) {
    let (s, c) = kernel(x);
    match k.rem_euclid(4.0) as u32 {
        0 => (s, c),
        1 => (c, s.neg()),
        2 => (s.neg(), c.neg()),
        _ => (c.neg(), s),
    }
}

/// Sine and cosine as the x87 forms them: the argument is reduced with its 66-bit pi.
/// Below 2^-68 the processor gives the argument and exactly 1.
pub(crate) fn sin_cos_x87(x: f64) -> (Dd, Dd) {
    const TINY: f64 = f64::from_bits((1023 - 68) << 52);
    if x.abs() < TINY {
        return (Dd::new(x, 0.0), Dd::new(1.0, 0.0));
    }
    let k = (x * std::f64::consts::FRAC_2_PI).round();
    let mut r = Dd::new(x, 0.0);
    if k != 0.0 {
        for p in X87_PIO2 {
            let (h, l) = two_prod(k, p);
            r = r.sub(Dd::new(h, l));
        }
    }
    quadrant(k, r)
}

/// Sine and cosine of |x| <= 2 pi with the true pi.
fn sin_cos(x: f64) -> (Dd, Dd) {
    let k = (x * std::f64::consts::FRAC_2_PI).round();
    let mut r = Dd::new(x, 0.0);
    for p in PIO2 {
        let (h, l) = two_prod(k, p);
        r = r.sub(Dd::new(h, l));
    }
    quadrant(k, r)
}

/// atan2(y, x): the library's value and one Newton step.
pub(crate) fn atan2(y: f64, x: f64) -> Dd {
    let a = y.atan2(x);
    if y == 0.0 && (x > 0.0 || (x == 0.0 && x.is_sign_positive())) {
        return Dd::new(a, 0.0);
    }
    if !a.is_finite() || !x.is_finite() || !y.is_finite() || (x == 0.0 && y == 0.0) {
        return Dd::new(a, 0.0);
    }
    let (s, c) = sin_cos(a);
    let num = c.mul_f(y).sub(s.mul_f(x));
    let den = c.mul_f(x).add(s.mul_f(y));
    Dd::new(a, 0.0).add(num.div(den))
}

/// e^x - 1 for |x| < 1.
fn expm1(x: Dd) -> Dd {
    let (mut t, mut s) = (x, x);
    let mut n = 2.0;
    while n < 40.0 && t.hi.abs() > 1e-34 {
        t = t.mul(x).div(Dd::new(n, 0.0));
        s = s.add(t);
        n += 1.0;
    }
    s
}

/// 2^x - 1 for |x| <= 1 (F2XM1).
pub(crate) fn exp2m1(x: f64) -> Dd {
    expm1(LN2.mul_f(x))
}

/// y * log2(x) for x > 0 (FYL2X).
pub(crate) fn y_log2(y: f64, x: f64) -> Dd {
    // x = m * 2^n with m in 0.75 .. 1.5
    let mut n = ((x.to_bits() >> 52) as i64 - 1023) as f64;
    let mut m = f64::from_bits((x.to_bits() & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m >= 1.5 {
        m /= 2.0;
        n += 1.0;
    }
    // ln m = l + ln(m e^-l), the argument of the second logarithm is 1 + tiny
    let l = m.ln();
    let e = expm1(Dd::new(-l, 0.0)).mul_f(m).add(Dd::new(m - 1.0, 0.0));
    let half = e.mul(e).mul_f(0.5);
    let ln = Dd::new(l, 0.0).add(e).sub(half);
    ln.div(LN2).add(Dd::new(n, 0.0)).mul_f(y)
}
