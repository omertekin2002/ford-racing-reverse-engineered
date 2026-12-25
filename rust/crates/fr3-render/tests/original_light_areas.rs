//! Which light area holds a place, beside the original's 0x465550 at 2000 places of three tracks (`scripts/reference/probes/sim-effects_vectors.py areas`).

mod common;

use std::collections::BTreeMap;

#[test]
fn areas_and_the_cells_that_forget_them() {
    let Some(mut renderer) = common::renderer() else { return };
    let mut lines = include_str!("../../fr3-sim/tests/data/sim-effects_areas.txt")
        .lines()
        .peekable();
    while let Some(track) = lines.next() {
        renderer.load_race(track, 1, &[]).unwrap();
        let world = renderer.world_mut().unwrap();
        // the file counts the areas; what they look like is another matter
        let mut lights = BTreeMap::new();
        while let Some(line) = lines.next_if(|l| l.contains(' ')) {
            let words: Vec<_> = line.split(' ').collect();
            let [x, z] = [0, 1].map(|i| f32::from_bits(u32::from_str_radix(words[i], 16).unwrap()));
            let own = world.light_at([x, 0.0, z]);
            assert_eq!(own.is_none(), words[2] == "-1", "{track}: {line}");
            if let Some(light) = own {
                assert_eq!(*lights.entry(words[2]).or_insert(light), light, "{track}: {line}");
            }
        }
        assert!(!lights.is_empty());
    }
}
