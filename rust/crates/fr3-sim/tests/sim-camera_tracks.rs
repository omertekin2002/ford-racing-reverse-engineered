//! The cameras stored in the model files of all tracks against the original's pose function (`scripts/reference/probes/sim-camera_tracks.py`).

mod track;

use fr3_base::Vec3;
use fr3_formats::scene::StoredCamera;
use fr3_sim::data::CameraRecord;
use std::fmt::Write;

const TIMES: [f32; 9] = [0.0, 0.0166, 0.37, 1.1, 1.93, 2.9, 5.03, 7.7, 21.0];

/// Folders of `3DDATA/TRACKS` with a scene, and MISC with the cameras of the car.
fn places() -> Vec<String> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game/3DDATA/TRACKS");
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .flatten()
        .filter(|e| {
            let files = std::fs::read_dir(e.path());
            files.is_ok_and(|mut f| f.any(|f| f.unwrap().file_name().eq_ignore_ascii_case("3dobjdb.BIN")))
        })
        .map(|e| e.file_name().into_string().unwrap().to_uppercase())
        .collect();
    names.sort();
    names.push("MISC".to_owned());
    names
}

fn cameras(place: &str) -> Vec<CameraRecord> {
    let shape = match place {
        "MISC" => "GENERIC_CAR".to_owned(),
        track => format!("{track}_OBJECTS"),
    };
    track::with_files(place, |f| {
        let list = f.scene.stored_cameras(f.info, &shape).into_iter();
        // the original has another kind of curve, which no camera uses
        let plain = |c: &StoredCamera| {
            let group = f.scene.animation_groups.get(c.words[0] as usize);
            group.is_none_or(|curves| curves.iter().all(|c| c.option0 & 1 == 0))
        };
        let list = list.inspect(|c| assert!(plain(c)));
        list.map(|c| CameraRecord {
            role: c.role.to_owned(),
            words: c.words,
            curves: c.curves,
            volume: c.volume,
        })
        .collect()
    })
}

/// The records as the probe reads them: words, then for each curve its channel and keys.
fn text(place: &str, list: &[CameraRecord]) -> String {
    let mut out = format!("{place} {}\n", list.len());
    for c in list {
        let words = c.words.iter().map(|w| format!("{w:x}")).collect::<Vec<_>>().join(" ");
        write!(out, "{words}").unwrap();
        for (channel, keys) in &c.curves {
            write!(out, "|{channel}").unwrap();
            for v in keys.iter().flatten() {
                write!(out, " {:x}", v.to_bits()).unwrap();
            }
        }
        out.push('\n');
    }
    out
}

/// Every stored camera of the game at nine times, all bits: a checksum for each camera.
#[test]
fn all_stored_cameras() {
    let places: Vec<_> = places().into_iter().map(|p| (cameras(&p), p)).collect();
    if let Some(path) = std::env::var_os("FR3_CAMERA_RECORDS") {
        let all: String = places.iter().map(|(list, place)| text(place, list)).collect();
        std::fs::write(path, all).unwrap();
        return;
    }
    let mut lines = include_str!("data/sim-camera_tracks.txt").lines();
    let mut count = 0;
    for (list, place) in &places {
        let line = lines.next().unwrap();
        let mut sums = line.split(' ');
        assert_eq!(sums.next(), Some(place.as_str()));
        let mut bad = Vec::new();
        for (i, c) in list.iter().enumerate() {
            let mut sum = 0x811c_9dc5u32;
            let mut add = |v: f32| sum = (sum ^ v.to_bits()).wrapping_mul(0x0100_0193);
            for t in TIMES {
                let (m, fov) = c.pose(t);
                for Vec3 { x, y, z } in [m.right, m.up, m.forward, m.pos] {
                    [x, y, z].into_iter().for_each(&mut add);
                }
                add(fov);
            }
            if format!("{sum:x}") != sums.next().unwrap() {
                bad.push(i);
            }
        }
        assert!(bad.is_empty(), "{place}: {bad:?} of {}", list.len());
        assert!(sums.next().is_none());
        count += list.len();
    }
    println!("{count} cameras equal");
}
