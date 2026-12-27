//! Every track of the game: walls, ground mesh, surfaces and movable props, made from the files, against what the running original had loaded
//! (`scripts/reference/probes/sim-collision_tracks.py`).

mod track;

use fr3_base::mem::Image;
use fr3_sim::collision::props;
use fr3_sim::data::{records, track_line};
use fr3_sim::track::ground::Wall;
use fr3_sim::world::{PropId, World};
use std::sync::atomic::{AtomicUsize, Ordering};

/// CRC-32 of zlib.
fn crc(bytes: impl IntoIterator<Item = u8>) -> String {
    let c = bytes.into_iter().fold(u32::MAX, |c, b| {
        (0..8).fold(c ^ u32::from(b), |c, _| {
            c >> 1 ^ if c & 1 != 0 { 0xedb8_8320 } else { 0 }
        })
    });
    format!("{:x}", !c)
}

fn floats(v: impl IntoIterator<Item = f32>) -> impl Iterator<Item = u8> {
    v.into_iter().flat_map(f32::to_le_bytes)
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap()
}

/// The differences on one track. `limits`: the ends of the lap segments that the race before has left.
fn check(row: &str, w: &mut World, limits: [f32; 10]) -> Vec<String> {
    let columns: Vec<&str> = row.split('|').collect();
    let [head, cells, surfaces, kinds, ends, segments, all] = columns[..] else {
        panic!("{row}")
    };
    let name = head.split(' ').next().unwrap();
    let mut bad = Vec::new();
    let mut same = |what: &str, got: &str, want: &str| {
        if got != want {
            bad.push(format!("{name} {what}: port {got}, original {want}"));
        }
    };
    let (default, surfaces) = surfaces.split_once(' ').unwrap();
    let geometry = track::geometry(name, default.parse().unwrap());
    let ([nx, nz], corner) = geometry.grid();
    let corner = corner.map(|x| format!("{:x}", x.to_bits())).join(" ");
    same(
        "grid",
        &format!("{nx} {nz} {corner}"),
        head.splitn(3, ' ').nth(2).unwrap(),
    );
    let digest = geometry.digest();
    let bytes = digest.iter().flatten().flat_map(|&x| (x as u32).to_le_bytes());
    same("cells", &format!("{} {}", digest.len(), crc(bytes)), cells);
    let types: Vec<u8> = (0..256).map(|t| geometry.surface_of_texture(t)).collect();
    same("surfaces", &crc(types), surfaces);
    for kind in kinds.split(' ').filter(|k| !k.is_empty()) {
        let (kind, material) = kind.split_once(':').unwrap();
        let wall = Wall {
            kind: kind.parse().unwrap(),
            ..Default::default()
        };
        same("wall kind", &geometry.wall_material(&wall).to_string(), material);
    }

    w.line = track_line(&track::file, name, &geometry).unwrap();
    w.geometry = geometry;
    (w.props, w.prop_updates, w.segments) = Default::default();
    let mut limits = limits;
    props::create(w, &track::prop_models(name), &mut limits);
    let number = |id: PropId| w.prop_updates.iter().position(|&p| p == id).unwrap();
    let got: Vec<String> = w
        .segments
        .iter()
        .map(|s| format!("{:x}", s.range[1].to_bits()))
        .collect();
    same("ends of the segments", &got.join(" "), ends);
    let got: Vec<String> = w
        .segments
        .iter()
        .map(|s| {
            let ids: Vec<_> = s.props.iter().map(|&p| number(p).to_string()).collect();
            if ids.is_empty() { "-".to_owned() } else { ids.join(",") }
        })
        .collect();
    same("segments", &got.join(" "), segments);
    let want: Vec<&str> = all.split(';').filter(|p| !p.is_empty()).collect();
    same(
        "number of props",
        &w.prop_updates.len().to_string(),
        &want.len().to_string(),
    );
    for (i, (&id, want)) in w.prop_updates.iter().zip(want).enumerate() {
        let p = &w.props[id.i()];
        let row = |m: &fr3_base::Mat| [m.right, m.up, m.forward, m.pos].map(|v| [v.x, v.y, v.z]);
        let (scale, [lo, hi]) = (p.scale, p.shape.bounds);
        let numbers = row(&p.matrix)
            .concat()
            .into_iter()
            .chain([p.progress, p.u, p.start_u, scale.x, scale.y, scale.z, scale.w])
            .chain(row(&p.start).concat());
        let shape = [lo.x, hi.x, lo.y, hi.y, lo.z, hi.z, p.shape.radius];
        let numbers = floats(numbers).chain(p.node.to_le_bytes()).chain(floats(shape));
        let link = |id: Option<PropId>| id.map_or("-".to_owned(), |id| number(id).to_string());
        let got = [
            w.db.bodies[p.record.unwrap().i()].name.clone(),
            w.db.materials[p.material.unwrap().i()].name.clone(),
            p.flags.to_string(),
            link(p.first_child),
            link(p.parent),
            link(p.next_sibling),
            crc(numbers),
        ];
        same(&format!("prop {i}"), &got.join(","), want);
    }
    bad
}

#[test]
fn all_tracks_are_loaded_as_in_the_original() {
    let rows: Vec<&str> = include_str!("data/sim-collision_tracks.txt").lines().collect();
    // what each race finds in 0x592250
    let mut limits = Vec::new();
    let mut now = props::FIRST_LIMITS;
    for row in &rows {
        if row.split(' ').nth(1) == Some("new") {
            now = props::FIRST_LIMITS;
        }
        limits.push(now);
        let ends = row.split('|').nth(4).unwrap().split(' ');
        for (limit, end) in now[..9].iter_mut().zip(ends) {
            *limit = f32::from_bits(hex(end));
        }
    }
    let mut world = World::load(&Image::state(include_bytes!("data/japbf_racing.bin"), "start").unwrap()).unwrap();
    world.db = records(&track::file).unwrap();
    let next = AtomicUsize::new(0);
    let bad: Vec<String> = std::thread::scope(|s| {
        let work = || {
            let (mut w, mut bad) = (world.clone(), Vec::new());
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(row) = rows.get(i) else { return bad };
                bad.extend(check(row, &mut w, limits[i]));
            }
        };
        let workers: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(
        bad.is_empty(),
        "{} differences\n{}",
        bad.len(),
        bad[..bad.len().min(40)].join("\n")
    );
    assert_eq!(rows.len(), 123);
}
