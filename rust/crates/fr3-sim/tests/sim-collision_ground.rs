//! Queries of the ground, surfaces and colours of eight tracks against the original's functions (`scripts/reference/probes/sim-collision_ground.py`). The mesh
//! itself is compared in `sim-collision_tracks.rs`, for all tracks.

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
