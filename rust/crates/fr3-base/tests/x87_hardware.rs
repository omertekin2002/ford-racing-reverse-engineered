//! Compares the software number model with a real x87 set up as the game's thread is (control word 0x0e7f): the
//! machine that runs the tests is the reference. Only on x86-64; the software is the same on every target.
#![cfg(target_arch = "x86_64")]
#![allow(unsafe_code)]

use fr3_base::Real;
use std::arch::asm;

const GAME: u16 = 0x0e7f;

/// Runs one x87 sequence with `a` in ST0 and `b` in ST1; returns ST0 stored as f64 and as f32.
macro_rules! x87 {
    ($a:expr, $b:expr, $($op:literal),+) => {{
        let (a, b): (f64, f64) = ($a, $b);
        let (mut d, mut s, mut old) = (0f64, 0f32, 0u16);
        // SAFETY: loads two values, runs the instruction, stores and leaves the stack empty and the old control word.
        unsafe {
            asm!(
                "fnstcw word ptr [{old}]", "fldcw word ptr [{cw}]",
                "fld qword ptr [{b}]", "fld qword ptr [{a}]",
                $($op,)+
                "fst dword ptr [{s}]", "fstp qword ptr [{d}]", "ffree st(0)", "fldcw word ptr [{old}]", "fninit",
                "fldcw word ptr [{old}]",
                a = in(reg) &a, b = in(reg) &b, d = in(reg) &mut d, s = in(reg) &mut s, old = in(reg) &mut old,
                cw = in(reg) &GAME,
                out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            );
        }
        (d, s)
    }};
}

struct Rnd(u64);

impl Rnd {
    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// A number of up to 53 bits, exponents -e..e; a third have only 24 bits, as loaded variables do.
    fn number(&mut self, e: u64) -> f64 {
        let m = self.bits();
        let k = 1023 - e + self.bits() % (2 * e);
        let m = if m.is_multiple_of(3) {
            m & 0x000f_ffff_e000_0000
        } else {
            m & 0x000f_ffff_ffff_ffff
        };
        f64::from_bits((self.bits() & (1 << 63)) | k << 52 | m)
    }
}

fn same(name: &str, a: f64, b: f64, got: Real, want: (f64, f32)) {
    assert_eq!(
        got.get().to_bits(),
        want.0.to_bits(),
        "{name} {a:e} {b:e}: {:e} hardware {:e}",
        got.get(),
        want.0
    );
    assert_eq!(got.s().to_bits(), want.1.to_bits(), "{name} {a:e} {b:e}, stored");
}

#[test]
fn basic_operations_equal_the_hardware() {
    let mut q = Rnd(1);
    for i in 0..1_500_000 {
        let e = [4, 30, 120, 300][i % 4];
        let (a, mut b) = (q.number(e), q.number(e));
        if i % 7 == 0 {
            b = -a * (1.0 + b * 1e-12); // cancellation
        }
        let (x, y) = (Real::new(a), Real::new(b));
        same("add", a, b, x + y, x87!(a, b, "faddp st(1), st"));
        same("sub", a, b, x - y, x87!(a, b, "fsubrp st(1), st"));
        same("mul", a, b, x * y, x87!(a, b, "fmulp st(1), st"));
        same("div", a, b, x / y, x87!(a, b, "fdivrp st(1), st"));
        same(
            "sqrt",
            a.abs(),
            0.0,
            x.abs().sqrt(),
            x87!(a.abs(), 0.0, "fsqrt", "fstp st(1)"),
        );
    }
}

#[test]
fn stores_equal_the_hardware_down_to_denormals() {
    let mut q = Rnd(2);
    for i in 0..500_000 {
        let e = [4, 126, 150, 1000][i % 4];
        let a = q.number(e);
        let (_, s) = x87!(a, 0.0, "fstp st(1)");
        assert_eq!(Real::new(a).s().to_bits(), s.to_bits(), "{a:e}");
    }
}

/// The transcendental instructions: the stored `f32` must be equal, the f64 at most one last bit away. The hardware's
/// 64-bit results are not always exactly truncated, so a stored value may differ in very rare cases; none does here.
fn near(name: &str, a: f64, b: f64, got: Real, want: (f64, f32), off: &mut u32) {
    let d = got.get().to_bits().abs_diff(want.0.to_bits());
    assert!(d <= 1, "{name} {a:e} {b:e}: {:e} hardware {:e}", got.get(), want.0);
    *off += u32::from(d != 0);
    assert_eq!(got.s().to_bits(), want.1.to_bits(), "{name} {a:e} {b:e}, stored");
}

/// The angles of [`angles_close_to_nothing`].
fn small_angles() -> impl Iterator<Item = f64> {
    (-200..-10).flat_map(|e: i32| {
        [1.0, 1.3, 1.999].map(|m| f64::from(m * 2f32.powi(e.max(-126))) * 2f64.powi((e + 126).min(0)))
    })
}

/// Sine and cosine of an angle by this processor.
fn sine_and_cosine(a: f64) -> [(f64, f32); 2] {
    [x87!(a, 0.0, "fsin", "fstp st(1)"), x87!(a, 0.0, "fcos", "fstp st(1)")]
}

/// Below 2^-68 the cosine is exactly 1, above it is chopped to the number before: seen in the volume of an engine whose load died away.
///
/// Processors do not agree on this: some chop the cosine of every angle but 0. The port follows the Intel processor that all recordings of the original
/// were made on, so its results are the reference (`data/x87_small_angles.txt`: per angle the bits of sine and cosine, as f64 and as f32), and on Intel
/// processors they must still be what the hardware gives. `FR3_WRITE_X87=1` writes the file.
#[test]
fn angles_close_to_nothing() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/x87_small_angles.txt");
    let intel = is_intel();
    if std::env::var_os("FR3_WRITE_X87").is_some() {
        assert!(intel, "the reference is an Intel processor");
        let text: String = small_angles()
            .map(|a| {
                let [s, c] = sine_and_cosine(a).map(|(d, s)| format!("{:016x} {:08x}", d.to_bits(), s.to_bits()));
                format!("{s} {c}\n")
            })
            .collect();
        std::fs::write(path, text).unwrap();
    }
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(text.lines().count(), small_angles().count());
    let mut off = 0;
    for (a, line) in small_angles().zip(text.lines()) {
        let words: Vec<_> = line.split(' ').map(|w| u64::from_str_radix(w, 16).unwrap()).collect();
        let recorded = |i: usize| (f64::from_bits(words[i]), f32::from_bits(words[i + 1] as u32));
        near("sin", a, 0.0, Real::new(a).sin(), recorded(0), &mut off);
        near("cos", a, 0.0, Real::new(a).cos(), recorded(2), &mut off);
        if intel {
            let bits = |(d, s): (f64, f32)| (d.to_bits(), s.to_bits());
            let here = sine_and_cosine(a).map(bits);
            assert_eq!(
                here,
                [recorded(0), recorded(2)].map(bits),
                "{a:e}: this processor and the recorded one"
            );
        }
    }
}

fn is_intel() -> bool {
    let id = std::arch::x86_64::__cpuid(0);
    [id.ebx, id.edx, id.ecx].map(u32::to_le_bytes).concat() == b"GenuineIntel"
}

#[test]
fn transcendental_instructions_store_the_hardware_value() {
    let mut q = Rnd(3);
    let mut off = [0; 8];
    let n = 60_000;
    for i in 0..n {
        let a = if i % 3 == 0 { q.number(3) } else { q.number(20) } as f32 as f64;
        let b = q.number(8) as f32 as f64;
        let (x, y) = (Real::new(a), Real::new(b));
        near("sin", a, 0.0, x.sin(), x87!(a, 0.0, "fsin", "fstp st(1)"), &mut off[0]);
        near("cos", a, 0.0, x.cos(), x87!(a, 0.0, "fcos", "fstp st(1)"), &mut off[1]);
        near(
            "tan",
            a,
            0.0,
            x.tan(),
            x87!(a, 0.0, "fptan", "fstp st(0)", "fstp st(1)"),
            &mut off[2],
        );
        near("atan2", a, b, x.atan2(y), x87!(b, a, "fpatan"), &mut off[3]);
        let u = (a % 1.0) as f32 as f64;
        near(
            "f2xm1",
            u,
            0.0,
            Real::new(u).f2xm1(),
            x87!(u, 0.0, "f2xm1", "fstp st(1)"),
            &mut off[4],
        );
        near(
            "fyl2x",
            a.abs(),
            b,
            x.abs().y_log2(y),
            x87!(a.abs(), b, "fyl2x"),
            &mut off[5],
        );
        near(
            "ln",
            a.abs(),
            0.0,
            x.abs().ln(),
            x87!(a.abs(), 0.0, "fldln2", "fxch st(1)", "fyl2x", "fstp st(1)"),
            &mut off[6],
        );
        let c = b % 80.0;
        let want = x87!(
            c,
            1.0,
            "fldl2e",
            "fmulp st(1), st",
            "fst st(1)",
            "frndint",
            "fsub st(1), st",
            "fxch st(1)",
            "f2xm1",
            "fld1",
            "faddp st(1), st",
            "fscale",
            "fstp st(1)"
        );
        near("exp", c, 0.0, Real::new(c).exp(), want, &mut off[7]);
    }
    eprintln!("f64 results one last bit away, of {n}: sin cos tan atan2 f2xm1 fyl2x ln exp {off:?}");
}

/// 1 + sine and 1 + cosine, also where they are nearly 0: the revving engines of the grid (0x4e83d6), the pulse of an opacity (0x4f749e).
#[test]
fn one_and_a_sine_equal_the_hardware() {
    let mut q = Rnd(6);
    let mut off = [0; 2];
    for i in 0..60_000 {
        let a = q.number(12);
        // near the places where the sine and the cosine are -1
        let turn = (a / std::f64::consts::TAU).trunc() * std::f64::consts::TAU;
        let some = q.number(30) % 1e-3;
        let [s, c] = if i % 3 == 0 {
            [a; 2]
        } else {
            [1.5, 1.0].map(|h| turn + h * std::f64::consts::PI + some)
        };
        let c = if i == 1 { f64::from(-std::f32::consts::PI) } else { c };
        let pairs = [
            (
                s,
                Real::new(s).sin_plus_one(),
                x87!(s, 0.0, "fsin", "fld1", "faddp st(1), st", "fstp st(1)"),
            ),
            (
                c,
                Real::new(c).cos_plus_one(),
                x87!(c, 0.0, "fcos", "fld1", "faddp st(1), st", "fstp st(1)"),
            ),
        ];
        for (k, (x, got, want)) in pairs.into_iter().enumerate() {
            // the processor's last bit of the 64, which may also lead over a border of the 53
            let bits = got.get().to_bits().abs_diff(want.0.to_bits());
            assert!(
                bits <= 1 || (got.get() - want.0).abs() <= 2f64.powi(-63),
                "{x:e}: {:e} hardware {:e}",
                got.get(),
                want.0
            );
            off[k] += u32::from(got.s().to_bits() != want.1.to_bits());
        }
    }
    eprintln!("stored values that differ, of 60000: {off:?}");
    assert!(off.iter().all(|&n| n < 30), "{off:?}");
}

#[test]
fn power_equals_the_hardware() {
    let mut q = Rnd(4);
    let mut off = 0;
    for _ in 0..60_000 {
        let (x, y) = (q.number(12).abs() as f32 as f64, (q.number(6) % 9.0) as f32 as f64);
        if y.fract() == 0.0 {
            continue;
        }
        #[rustfmt::skip]
        let want = x87!(x, y,
            "fldln2", "fmul st, st(2)", "fxch st(1)", "fabs", "fyl2x", // the C library's pow
            "fldl2e", "fmulp st(1), st", "fld st(0)", "frndint", "fxch st(1)", "fsub st, st(1)", "f2xm1", "fld1",
            "faddp st(1), st", "fscale", "fstp st(1)", "fstp st(1)");
        // a last bit of the logarithm can move the result by some last bits: rare, and never in a stored value here
        let got = Real::new(x).powf(Real::new(y));
        off += u32::from(got.get().to_bits() != want.0.to_bits());
        assert_eq!(got.s().to_bits(), want.1.to_bits(), "pow {x:e} {y:e}, stored");
    }
    assert!(off < 6, "{off} f64 results differ");
}

#[test]
fn arc_cosine_equals_the_hardware() {
    let mut q = Rnd(5);
    let mut off = 0;
    for _ in 0..60_000 {
        let x = (q.number(12) % 1.0) as f32 as f64;
        #[rustfmt::skip]
        let want = x87!(x, std::f64::consts::FRAC_PI_2,
            "fld st(0)", "fmul st, st(0)", "fld1", "fsubrp st(1), st", "fsqrt", "fpatan", "fsubp st(1), st");
        let got = Real::new(x).acos();
        off += u32::from(got.get().to_bits() != want.0.to_bits());
        assert_eq!(got.s().to_bits(), want.1.to_bits(), "acos {x:e}, stored");
    }
    assert!(off < 100, "{off} f64 results differ");
}

/// The sign of a zero goes through FPATAN: a road whose edges are at +0 and -0 has the camber -0.
#[test]
fn arctangent_of_zero() {
    for y in [0.0, -0.0] {
        for x in [1.0, 0.25] {
            let want = x87!(x, y, "fpatan");
            assert_eq!(Real::new(y).atan2(Real::new(x)).get().to_bits(), want.0.to_bits());
        }
        assert_eq!(Real::new(y).asin().s().to_bits(), (y as f32).to_bits());
    }
}
