//! What lies in the picture (0x43f300, 0x43f470, 0x43eed0), the matrices of joints (0x4350c0, 0x434750, 0x435470) and of moving textures (0x464260), bit for bit as the original's code gives them. The
//! lines come from `scripts/reference/probes/render-world_borders.py`. With `RENDER_WORLD_BORDERS=FILE` another file of it is compared.

use fr3_render::pipeline::curve::{joint_matrix, rest_inverse};
use fr3_render::pipeline::math::M4;
use fr3_render::pipeline::view::Borders;
use fr3_render::pipeline::world::animate::Motion;

fn matrix(axes: &[f32], place: &[f32]) -> M4 {
    let mut m = M4::IDENTITY;
    for (row, three) in m.0.iter_mut().zip(axes.chunks(3).chain([place])) {
        row[..3].copy_from_slice(three);
    }
    m
}

#[test]
fn borders_and_joints() {
    let text = match std::env::var_os("RENDER_WORLD_BORDERS") {
        Some(path) => std::fs::read_to_string(path).unwrap(),
        None => include_str!("data/render-world-borders.txt").to_owned(),
    };
    const NOWHERE: [f32; 3] = [0.0; 3];
    let mut borders = None;
    let (mut lines, mut wrong) = (0, Vec::new());
    for line in text.lines() {
        let (given, expected) = line.split_once(" = ").unwrap();
        let (kind, given) = given.split_once(' ').unwrap();
        let (order, given) = match kind {
            "joint" | "motion" => given.split_once(' ').unwrap(),
            _ => ("", given),
        };
        let n: Vec<f32> = given
            .split(' ')
            .map(|w| f32::from_bits(u32::from_str_radix(w, 16).unwrap()))
            .collect();
        let four = |m: M4| m.0.as_flattened().to_vec();
        let three = |m: M4| m.0[..3].iter().flat_map(|row| row[..3].to_vec()).collect();
        let numbers: Vec<f32> = match kind {
            "view" => {
                let area = n[..4].try_into().unwrap();
                let new = Borders::new(area, [n[4], n[5]], n[6], &matrix(&n[7..], &NOWHERE));
                borders = Some(new);
                new.planes.to_vec()
            }
            "joint" => three(joint_matrix(order.parse().unwrap(), n[..].try_into().unwrap(), NOWHERE)),
            "motion" => {
                let motion = Motion::of(order).unwrap();
                let [u, v] = motion.rows(n[0]);
                [&u[..3], &v[..3], &[motion.step(n[0], n[1])]].concat()
            }
            "rest" => four(rest_inverse(&matrix(&n[..9], &n[9..]))),
            "inverse" => four(M4(std::array::from_fn(|r| n[4 * r..4 * r + 4].try_into().unwrap())).inverse()),
            _ => Vec::new(),
        };
        let place = |at: usize| n[at..at + 3].try_into().unwrap();
        let mine = match kind {
            "sphere" => u8::from(borders.unwrap().sees(place(0), n[3])).to_string(),
            "box" => {
                let bounds = n[12..18].try_into().unwrap();
                u8::from(
                    borders
                        .unwrap()
                        .sees_box(&matrix(&n[..9], &NOWHERE), place(9), bounds, n[18]),
                )
                .to_string()
            }
            // a zero has no sign that anybody sees
            _ => {
                let words = numbers.iter().map(|x| format!("{:08x}", (x + 0.0).to_bits()));
                words.collect::<Vec<_>>().join(" ")
            }
        };
        if mine != expected.replace("80000000", "00000000") {
            wrong.push(format!("{line}\n   {mine}"));
        }
        lines += 1;
    }
    println!("{lines} lines, {} wrong", wrong.len());
    assert!(
        lines > 1000 && wrong.is_empty(),
        "{}",
        wrong[..wrong.len().min(8)].join("\n")
    );
}
