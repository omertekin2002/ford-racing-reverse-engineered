//! Every function of the shared library against the original's own code (`scripts/reference/probes/base_vectors.py`).

use fr3_base::num::{Real, r, wrap01};
use fr3_base::rng::{Lcg, Lcg16};
use fr3_base::vec::{Mat, Vec3, Vec4, catmull, catmull3, vec3};

/// `FR3_BASE_VECTORS` names another file, for a run on more rows than the crate ships.
fn vectors() -> Vec<u8> {
    let file = match std::env::var("FR3_BASE_VECTORS") {
        Ok(p) => std::fs::read(p).unwrap(),
        Err(_) => include_bytes!("data/vectors.bin").to_vec(),
    };
    fr3_vfs::unpack_fr3_resource(&file).unwrap().into_owned()
}

struct Words<'a>(&'a [u8]);

impl Words<'_> {
    fn u(&mut self) -> u32 {
        let (a, b) = self.0.split_at(4);
        self.0 = b;
        u32::from_le_bytes(a.try_into().unwrap())
    }
    fn n(&mut self, n: usize) -> Vec<u32> {
        (0..n).map(|_| self.u()).collect()
    }
}

fn v(a: &[f32]) -> Vec3 {
    vec3(a[0], a[1], a[2])
}
fn q(a: &[f32]) -> Vec4 {
    Vec4 {
        x: a[0],
        y: a[1],
        z: a[2],
        w: a[3],
    }
}
fn m(a: &[f32]) -> Mat {
    Mat {
        right: v(a),
        up: v(&a[3..]),
        forward: v(&a[6..]),
        pos: if a.len() > 9 { v(&a[9..]) } else { Vec3::ZERO },
    }
}
fn bits(a: &[f32]) -> Vec<u32> {
    a.iter().map(|x| x.to_bits()).collect()
}
fn out(a: Vec3) -> Vec<u32> {
    bits(&[a.x, a.y, a.z])
}
fn rows(a: &Mat, n: usize) -> Vec<u32> {
    (0..n).flat_map(|i| out(a.row(i))).collect()
}
fn quat(a: Vec4) -> Vec<u32> {
    bits(&[a.x, a.y, a.z, a.w])
}
fn stack(x: Real) -> Vec<u32> {
    let b = x.get().to_bits();
    vec![b as u32, (b >> 32) as u32]
}

fn port(name: &str, a: &[f32]) -> Vec<u32> {
    match name {
        "cross" => out(v(a).cross(v(&a[3..]))),
        "unit" => out(v(a).unit()),
        "unit_fast" => out(v(a).unit_fast()),
        "over" => out(v(a).over(a[3])),
        "unit_len" => out(v(a).unit_len(a[3])),
        "dot" => stack(v(a).dot(v(&a[3..]))),
        "dot_xz" => stack(v(a).dot_xz(v(&a[3..]))),
        "length" => stack(v(a).length()),
        "length2" => stack(v(a).length_squared()),
        "distance" => stack(v(a).distance(v(&a[3..]))),
        "distance2" => stack(v(a).distance_squared(v(&a[3..]))),
        "distance_xz" => stack(v(a).distance_xz(v(&a[3..]))),
        "distance_xz2" => stack(v(a).distance_xz_squared(v(&a[3..]))),
        "lerp" => out(v(a).lerp(v(&a[3..]), a[6])),
        "rotate" => out(m(&a[..9]).rotate(v(&a[9..]))),
        "unrotate" => out(m(&a[..9]).unrotate(v(&a[9..]))),
        "mul3" => rows(&m(&a[..9]).times(&m(&a[9..])), 3),
        "mul3t" => rows(&m(&a[..9]).times_transposed(&m(&a[9..])), 3),
        "mul4" => rows(&m(&a[..12]).then(&m(&a[12..])), 4),
        "ortho" => rows(&m(a).orthonormalised(), 3),
        "inverse3" => rows(&m(a).inverse3(), 3),
        "angles" => rows(&Mat::from_angles(a[0], a[1], a[2], Vec3::ZERO), 3),
        "angles_pos" => rows(&Mat::from_angles(a[0], a[1], a[2], v(&a[3..])), 4),
        "yaw_pitch" => rows(&Mat::from_yaw_pitch(a[0], a[1]), 3),
        "yaw" => rows(&Mat::from_yaw(a[0]), 3),
        "vec_yaw" => out(Vec3::from_yaw(a[0])),
        "vec_yaw_pitch" => out(Vec3::from_yaw_pitch(a[0], a[1])),
        "direction" => rows(&Mat::from_direction(v(a), a[3], Vec3::ZERO), 3),
        "up_heading" => rows(&Mat::from_up_heading(v(a), a[3]), 3),
        "axis_angle" => rows(&Mat::from_axis_angle(v(a), a[3]), 3),
        "to_yaw_pitch" => {
            let (y, p) = v(a).yaw_pitch();
            bits(&[y, p])
        }
        "from_quat" => rows(&Mat::from_quaternion(q(a)), 3),
        "to_quat" => quat(m(a).to_quaternion()),
        "slerp" => quat(q(a).slerp(q(&a[4..]), a[8])),
        "skew" => rows(&Mat::skew(v(a)), 3),
        "catmull3" => out(catmull3([v(a), v(&a[3..]), v(&a[6..]), v(&a[9..])], a[12])),
        "catmull" => bits(&[catmull([a[0], a[1], a[2], a[3]], a[4])]),
        "wrap01" => stack(r(wrap01(a[0]))),
        "frac" => stack(r(r(a[0]).frac())),
        "floor" => stack(r(a[0]).floor()),
        "ceil" => stack(r(a[0]).ceil()),
        "exp" => stack(r(a[0]).exp()),
        "asin" => stack(r(a[0]).asin()),
        "acos" => stack(r(a[0]).acos()),
        "atan" => stack(r(a[0]).atan()),
        "atan2" => stack(r(a[0]).atan2(a[1])),
        "pow" | "pow_whole" => stack(r(a[0]).powf(a[1])),
        _ => panic!("no port of {name}"),
    }
}

#[test]
fn functions_equal_the_original() {
    let data = vectors();
    let mut w = Words(&data);
    let mut bad = Vec::new();
    for _ in 0..w.u() {
        let (name, rest) = w.0.split_at(16);
        w.0 = rest;
        let name = std::str::from_utf8(name).unwrap().trim_end_matches('\0');
        let (n, inputs, outputs) = (w.u(), w.u() as usize, w.u() as usize);
        let mut wrong = 0;
        for _ in 0..n {
            let a: Vec<f32> = w.n(inputs).into_iter().map(f32::from_bits).collect();
            let want = w.n(outputs);
            let got = port(name, &a);
            // -0 and 0 count as equal: the original's zero cells are written as integers
            let same = |g: u32, w: u32| g == w || (g | w) == 0x8000_0000;
            // The emulator's transcendental functions leave 64 bits, some from a library with 53: a value that stays on
            // the stack may differ in its last bit, a stored one must not.
            // Unicorn's FYL2X is less exact than a real x87 (`x87_hardware.rs` has the exact
            // comparisons), and acos subtracts from pi/2.
            let near = match name {
                "exp" | "asin" | "atan" | "atan2" => 1,
                "acos" | "pow" => 64,
                _ => 0,
            };
            let f = |v: &[u32]| u64::from(v[0]) | u64::from(*v.get(1).unwrap_or(&0)) << 32;
            let ok =
                got.iter().zip(&want).all(|(&g, &w)| same(g, w)) || (near > 0 && f(&got).abs_diff(f(&want)) <= near);
            if !ok {
                wrong += 1;
                if wrong <= 2 {
                    let show = |v: &[u32]| v.iter().map(|&x| f32::from_bits(x)).collect::<Vec<_>>();
                    bad.push(format!(
                        "{name} {a:?}\n   port {:?} {got:08x?}\n   orig {:?} {want:08x?}",
                        show(&got),
                        show(&want)
                    ));
                }
            }
        }
        if wrong > 0 {
            bad.push(format!("{name}: {wrong} of {n} rows differ"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    for i in 0..w.u() {
        let n = w.0.iter().position(|&c| c == 0).unwrap();
        let text = w.0[..n].to_vec();
        w.0 = &w.0[n + 1..];
        let want = w.u();
        let got = fr3_base::text::parse_f32(&text).to_bits();
        assert!(
            got == want || (got | want) == 0x8000_0000,
            "{i} {:?} {got:x} {want:x}",
            String::from_utf8_lossy(&text)
        );
    }
}

#[test]
fn generators_give_the_original_sequence() {
    let mut g = Lcg(1);
    let want = [16838, 5758, 10113, 17515, 31051, 5627, 23010, 7419, 16212, 4086]; // race-flow.md 11
    assert_eq!(want.map(|_| g.draw()), want);
    let mut g = Lcg16(1);
    assert_eq!([0; 4].map(|_| g.draw()), [22896, 33743, 11806, 63325]); // effects.md
}
