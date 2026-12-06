//! V8's fdlibm `Math.sin` and `Math.cos` (`src/base/ieee754.cc`): fdlibm 5.3's `__kernel_sin`, `__kernel_cos` and
//! `__ieee754_rem_pio2`. (Node 24's V8 is built without `V8_USE_LIBM_TRIG_FUNCTIONS`, so these, not its bundled
//! glibc copy, are what `Math.sin` and `Math.cos` run.)

#[inline(always)]
fn high(x: f64) -> i32 {
    (x.to_bits() >> 32) as u32 as i32
}

fn kernel_cos(x: f64, y: f64) -> f64 {
    const C1: f64 = f64::from_bits(0x3fa555555555554c); // 4.16666666666666019037e-02
    const C2: f64 = f64::from_bits(0xbf56c16c16c15177); // -1.38888888888741095749e-03
    const C3: f64 = f64::from_bits(0x3efa01a019cb1590); // 2.48015872894767294178e-05
    const C4: f64 = f64::from_bits(0xbe927e4f809c52ad); // -2.75573143513906633035e-07
    const C5: f64 = f64::from_bits(0x3e21ee9ebdb4b1c4); // 2.08757232129817482790e-09
    const C6: f64 = f64::from_bits(0xbda8fae9be8838d4); // -1.13596475577881948265e-11
    let ix = high(x) & 0x7FFF_FFFF;
    if ix < 0x3E40_0000 && x as i32 == 0 {
        return 1.0;
    }
    let z = x * x;
    let r = z * (C1 + z * (C2 + z * (C3 + z * (C4 + z * (C5 + z * C6)))));
    if ix < 0x3FD3_3333 {
        1.0 - (0.5 * z - (z * r - x * y))
    } else {
        let qx = if ix > 0x3FE9_0000 {
            0.28125
        } else {
            f64::from_bits(((ix - 0x0020_0000) as u32 as u64) << 32)
        };
        let iz = 0.5 * z - qx;
        let a = 1.0 - qx;
        a - (iz - (z * r - x * y))
    }
}

fn kernel_sin(x: f64, y: f64, iy: bool) -> f64 {
    const S1: f64 = f64::from_bits(0xbfc5555555555549); // -1.66666666666666324348e-01
    const S2: f64 = f64::from_bits(0x3f8111111110f8a6); // 8.33333333332248946124e-03
    const S3: f64 = f64::from_bits(0xbf2a01a019c161d5); // -1.98412698298579493134e-04
    const S4: f64 = f64::from_bits(0x3ec71de357b1fe7d); // 2.75573137070700676789e-06
    const S5: f64 = f64::from_bits(0xbe5ae5e68a2b9ceb); // -2.50507602534068634195e-08
    const S6: f64 = f64::from_bits(0x3de5d93a5acfd57c); // 1.58969099521155010221e-10
    let ix = high(x) & 0x7FFF_FFFF;
    if ix < 0x3E40_0000 && x as i32 == 0 {
        return x;
    }
    let z = x * x;
    let v = z * x;
    let r = S2 + z * (S3 + z * (S4 + z * (S5 + z * S6)));
    if !iy {
        x + v * (S1 + z * r)
    } else {
        x - ((z * (0.5 * y - v * r) - y) - v * S1)
    }
}

/// `__ieee754_rem_pio2` for |x| ≤ 2^19 π/2: `(n, y0, y1)` with x ≈ n π/2 + y0 + y1. `None` beyond.
fn rem_pio2(x: f64) -> Option<(i32, f64, f64)> {
    const NPIO2_HW: [i32; 32] = [
        0x3FF921FB, 0x400921FB, 0x4012D97C, 0x401921FB, 0x401F6A7A, 0x4022D97C, 0x4025FDBB, 0x402921FB, 0x402C463A,
        0x402F6A7A, 0x4031475C, 0x4032D97C, 0x40346B9C, 0x4035FDBB, 0x40378FDB, 0x403921FB, 0x403AB41B, 0x403C463A,
        0x403DD85A, 0x403F6A7A, 0x40407E4C, 0x4041475C, 0x4042106C, 0x4042D97C, 0x4043A28C, 0x40446B9C, 0x404534AC,
        0x4045FDBB, 0x4046C6CB, 0x40478FDB, 0x404858EB, 0x404921FB,
    ];
    const INVPIO2: f64 = f64::from_bits(0x3fe45f306dc9c883); // 6.36619772367581382433e-01
    const PIO2_1: f64 = f64::from_bits(0x3ff921fb54400000); // 1.57079632673412561417e+00
    const PIO2_1T: f64 = f64::from_bits(0x3dd0b4611a626331); // 6.07710050650619224932e-11
    const PIO2_2: f64 = f64::from_bits(0x3dd0b4611a600000); // 6.07710050630396597660e-11
    const PIO2_2T: f64 = f64::from_bits(0x3ba3198a2e037073); // 2.02226624879595063154e-21
    const PIO2_3: f64 = f64::from_bits(0x3ba3198a2e000000); // 2.02226624871116645580e-21
    const PIO2_3T: f64 = f64::from_bits(0x397b839a252049c1); // 8.47842766036889956997e-32
    let hx = high(x);
    let ix = hx & 0x7FFF_FFFF;
    if ix <= 0x3FE9_21FB {
        return Some((0, x, 0.0));
    }
    if ix < 0x4002_D97C {
        return Some(if hx > 0 {
            let mut z = x - PIO2_1;
            if ix != 0x3FF9_21FB {
                let y0 = z - PIO2_1T;
                (1, y0, (z - y0) - PIO2_1T)
            } else {
                z -= PIO2_2;
                let y0 = z - PIO2_2T;
                (1, y0, (z - y0) - PIO2_2T)
            }
        } else {
            let mut z = x + PIO2_1;
            if ix != 0x3FF9_21FB {
                let y0 = z + PIO2_1T;
                (-1, y0, (z - y0) + PIO2_1T)
            } else {
                z += PIO2_2;
                let y0 = z + PIO2_2T;
                (-1, y0, (z - y0) + PIO2_2T)
            }
        });
    }
    if ix > 0x4139_21FB {
        return None;
    }
    let t = x.abs();
    let n = (t * INVPIO2 + 0.5) as i32;
    let fn_ = f64::from(n);
    let mut r = t - fn_ * PIO2_1;
    let mut w = fn_ * PIO2_1T;
    let mut y0;
    if n < 32 && ix != NPIO2_HW[(n - 1) as usize] {
        y0 = r - w;
    } else {
        let j = ix >> 20;
        y0 = r - w;
        let i = j - ((high(y0) >> 20) & 0x7FF);
        if i > 16 {
            let t = r;
            w = fn_ * PIO2_2;
            r = t - w;
            w = fn_ * PIO2_2T - ((t - r) - w);
            y0 = r - w;
            let i = j - ((high(y0) >> 20) & 0x7FF);
            if i > 49 {
                let t = r;
                w = fn_ * PIO2_3;
                r = t - w;
                w = fn_ * PIO2_3T - ((t - r) - w);
                y0 = r - w;
            }
        }
    }
    let y1 = (r - y0) - w;
    Some(if hx < 0 { (-n, -y0, -y1) } else { (n, y0, y1) })
}

/// `Math.sin`. Beyond |x| = 2^19 π/2, where fdlibm switches to `__kernel_rem_pio2` (no physics angle comes near),
/// this falls back to the `libm` crate, which may differ in the last bit.
pub(super) fn sin(x: f64) -> f64 {
    let ix = high(x) & 0x7FFF_FFFF;
    if ix <= 0x3FE9_21FB {
        return kernel_sin(x, 0.0, false);
    }
    if ix >= 0x7FF0_0000 {
        return f64::NAN; // fdlibm's x - x
    }
    let Some((n, y0, y1)) = rem_pio2(x) else {
        return libm::sin(x);
    };
    match n & 3 {
        0 => kernel_sin(y0, y1, true),
        1 => kernel_cos(y0, y1),
        2 => -kernel_sin(y0, y1, true),
        _ => -kernel_cos(y0, y1),
    }
}

/// `Math.cos`, with [`sin`]'s fallback beyond 2^19 π/2.
pub(super) fn cos(x: f64) -> f64 {
    let ix = high(x) & 0x7FFF_FFFF;
    if ix <= 0x3FE9_21FB {
        return kernel_cos(x, 0.0);
    }
    if ix >= 0x7FF0_0000 {
        return f64::NAN; // fdlibm's x - x
    }
    let Some((n, y0, y1)) = rem_pio2(x) else {
        return libm::cos(x);
    };
    match n & 3 {
        0 => kernel_cos(y0, y1),
        1 => -kernel_sin(y0, y1, true),
        2 => -kernel_cos(y0, y1),
        _ => kernel_sin(y0, y1, true),
    }
}
