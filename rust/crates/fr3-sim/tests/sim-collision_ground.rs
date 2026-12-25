//! Ground mesh, walls and surfaces of four tracks against the loaded tracks of the original
//! (`scripts/reference/probes/sim-collision_ground.py`).

mod track;

use fr3_sim::track::ground::{Geometry, Ground};
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("data/sim-collision_ground.json")).unwrap()
}

fn number(v: &Value) -> u64 {
    v.as_u64().unwrap()
}

fn float(v: &Value) -> f32 {
    f32::from_bits(number(v) as u32)
}

#[test]
fn every_cell_is_the_same() {
    for (name, want) in data().as_object().unwrap() {
        let g = track::geometry(name, number(&want["default"]) as u8);
        let grid = &want["grid"];
        assert_eq!(
            g.grid(),
            (
                [number(&want["nx"]) as i32, number(&want["nz"]) as i32],
                [float(&grid[0]), float(&grid[1]), float(&grid[2])]
            )
        );
        let cells: Vec<_> = g.digest();
        let want_cells: Vec<Vec<u64>> = serde_json::from_value(want["cells"].clone()).unwrap();
        assert_eq!(cells.len(), want_cells.len(), "{name}");
        for (got, want) in cells.iter().zip(&want_cells) {
            assert_eq!(
                &got[..],
                &want[..],
                "{name}: column, row, walls, digest, parts, triangles, digest"
            );
        }
        for wall in want["walls"].as_array().unwrap() {
            let wall_of_kind = fr3_sim::track::ground::Wall {
                kind: number(&wall[0]) as u32,
                ..Default::default()
            };
            assert_eq!(u64::from(g.wall_material(&wall_of_kind)), number(&wall[1]), "{name}");
        }
    }
}

#[test]
fn queries_surfaces_and_colours_are_the_same() {
    for (name, want) in data().as_object().unwrap() {
        let g = track::geometry(name, number(&want["default"]) as u8);
        let surfaces = want["surfaces"].as_array().unwrap();
        let mut last = Ground::default();
        for (i, q) in want["queries"].as_array().unwrap().iter().enumerate() {
            if i % 20 == 0 {
                last = Ground::default();
            }
            let (x, z) = (float(&q[0]), float(&q[1]));
            last = g.query(x, z, &last);
            let n = last.normal;
            let got = [last.height, n.x, n.y, n.z].map(|v| u64::from(v.to_bits()));
            let wanted = [3, 4, 5, 6].map(|k| number(&q[k]));
            assert_eq!(u64::from(last.triangle.is_some()), number(&q[2]), "{name} {i}");
            assert_eq!(got, wanted, "{name} {i}: height, normal at {x} {z}");
            let Some(t) = last.triangle else { continue };
            let material = g.surface(t);
            let word = material.map_or(u32::MAX, |(texture, _)| Geometry::surface_word(texture) as u32);
            assert_eq!(u64::from(word), number(&q[7]), "{name} {i}: surface word");
            if let Some((texture, surface)) = material {
                assert_eq!(u64::from(surface), number(&surfaces[texture as usize]), "{name} {i}");
            }
            assert_eq!(u64::from(g.colour(t, x, z)), number(&q[8]), "{name} {i}: colour");
        }
    }
}
