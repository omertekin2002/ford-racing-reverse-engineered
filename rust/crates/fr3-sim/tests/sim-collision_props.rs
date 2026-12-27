//! Making props: measures of shapes, the props of a track, their order in the lap segments (`collision.md` 8.1).

mod track;

use fr3_base::mem::{Image, assert_same};
use fr3_sim::collision::props;
use fr3_sim::data::records;
use fr3_sim::world::{Prop, PropId, World};
use serde_json::Value;

/// Every shape of two tracks and of `MISC` (`scripts/reference/probes/sim-collision_shapes.py`).
#[test]
fn every_shape_has_the_box_and_radius_of_the_original() {
    let data: Value = serde_json::from_str(include_str!("data/sim-collision_shapes.json")).unwrap();
    for (name, shapes) in data.as_object().unwrap() {
        track::with_files(name, |files| {
            for (i, want) in shapes.as_array().unwrap().iter().enumerate() {
                let want: Vec<u32> = serde_json::from_value(want.clone()).unwrap();
                let got = props::shape(files, i);
                let [lo, hi] = got.bounds;
                let bits = [got.radius, lo.x, hi.x, lo.y, hi.y, lo.z, hi.z].map(f32::to_bits);
                assert_eq!(bits[..want.len()], want[..], "{name} {}: {got:?}", files.info.shapes[i]);
            }
        });
    }
}

/// All props of a track, made from its files, against a race of the original in which nobody has touched any.
#[test]
fn the_props_of_a_track_are_made_as_in_the_original() {
    // FLORB and PACAF have more than ten props, so that neither takes over anything from the race before
    let mut limits = props::FIRST_LIMITS;
    for (name, image) in [
        ("FLORB", &include_bytes!("data/sim-collision_florb.bin")[..]),
        ("PACAF", include_bytes!("data/sim-collision_pacaf.bin")),
    ] {
        let want = World::load(&Image::state(image, "start").unwrap()).unwrap();
        let mut w = want.clone();
        w.db = records(&file).unwrap();
        (w.props, w.prop_updates, w.segments) = Default::default();
        props::create(&mut w, &track::prop_models(name), &mut limits);
        assert_eq!(w.props.len(), want.props.len());
        // the image numbers the props in the order of the updates
        let there = |id: PropId| w.prop_updates.iter().position(|&p| p == id).map(PropId::new);
        for (i, want_prop) in want.props.iter().enumerate() {
            let p = &w.props[w.prop_updates[i].i()];
            let name = |w: &World, p: &Prop| {
                let (body, material) = (p.record.unwrap().i(), p.material.unwrap().i());
                (w.db.bodies[body].name.clone(), w.db.materials[material].name.clone())
            };
            assert_eq!(name(&w, p), name(&want, want_prop));
            let link = |id: Option<PropId>| id.and_then(there);
            let mut got = p.clone();
            (got.record, got.material) = (want_prop.record, want_prop.material);
            (got.first_child, got.parent, got.next_sibling) =
                (link(p.first_child), link(p.parent), link(p.next_sibling));
            // the snapshot was taken some seconds into the race
            got.timer = want_prop.timer;
            assert_same(&got, want_prop);
        }
        for s in &mut w.segments {
            s.props = s
                .props
                .iter()
                .filter_map(|&p| w.prop_updates.iter().position(|&q| q == p).map(PropId::new))
                .collect();
        }
        assert_same(&w.segments, &want.segments);
        assert_eq!(limits.map(f32::to_bits), limits_after(name));
    }
    // a track without props keeps the segments of PACAF
    let mut w = World::load(&Image::state(include_bytes!("data/sim-collision_alasbf.bin"), "start").unwrap()).unwrap();
    assert!(w.props.is_empty());
    let ends = |w: &World| w.segments.iter().map(|s| s.range[1].to_bits()).collect::<Vec<_>>();
    props::create(&mut w, &[], &mut props::FIRST_LIMITS.clone());
    let first = World::load(&Image::state(include_bytes!("data/sim-collision_alasbf.bin"), "start").unwrap()).unwrap();
    assert_same(&w.segments, &first.segments);
    props::create(&mut w, &[], &mut limits);
    assert_eq!(ends(&w), limits_after("PACAF"));
}

fn file(path: &str) -> Option<Vec<u8>> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game/");
    std::fs::read(format!("{root}{path}")).ok()
}

/// 0x592250 in races of the original on these tracks.
fn limits_after(track: &str) -> [u32; 10] {
    match track {
        "FLORB" => [
            0x3ea5_0186,
            0x3eb5_f8ee,
            0x3ecb_4cfc,
            0x3edd_6591,
            0x3ee1_ae87,
            0x3efe_d00d,
            0x3f0d_8e9e,
            0x3f0f_47a2,
            0x3f10_f7e3,
            0x3f80_0000,
        ],
        _ => [
            0x3eca_2ef4,
            0x3eef_b9d6,
            0x3f1c_3662,
            0x3f1c_4a31,
            0x3f26_4156,
            0x3f2d_e772,
            0x3f33_aead,
            0x3f69_fab9,
            0x3f6a_0026,
            0x3f80_0000,
        ],
    }
}
