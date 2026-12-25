//! Every table that the port makes of a text file against what the original's own loader puts into memory
//! (`scripts/reference/probes/formats-content_dump.py`), bit by bit.

use fr3_base::mem::{Field, Id, Image, Kind, Loader, Original, assert_same};
use fr3_formats::data::cars::{self, Databases};
use fr3_vfs::{DirVfs, Vfs};
use std::sync::LazyLock;

static GAME: LazyLock<DirVfs> =
    LazyLock::new(|| DirVfs::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game")).expect("the game's files"));

fn files(path: &str) -> Option<Vec<u8>> {
    GAME.read_unpacked(path).ok()
}

/// Lists that keep the order of the file: cars, tracks, rules, competitions.
const IN_FILE_ORDER: [u32; 4] = [0x594c90, 0x59522c, 0x594ce4, 0x594cb4];

/// Addresses of the records of a database list (0x42ed50) in file order. Most loaders put new records first. (The numbers in
/// the nodes are no help: the loader of the tyres counts something else in the same variable.)
fn records(m: &Loader, list: u32) -> Vec<u32> {
    let mut v = Vec::new();
    let mut node = m.ptr(m.ptr(list).unwrap() + 0x10).unwrap();
    while node != 0 {
        v.push(node + 0x20);
        node = m.ptr(node + 0x10).unwrap();
    }
    if !IN_FILE_ORDER.contains(&list) {
        v.reverse();
    }
    v
}

fn register<K: Kind>(m: &mut Loader, list: u32) {
    for (i, at) in records(m, list).into_iter().enumerate() {
        m.register(at, Id::<K>::new(i));
    }
}

/// Compares a table with the original's list and tells how many records there were.
fn compare<T: Original + Field>(m: &Loader, list: u32, port: &[T]) -> usize {
    let original: Vec<T> = records(m, list).into_iter().map(|at| m.get(at).unwrap()).collect();
    assert_eq!(port.len(), original.len());
    for (a, b) in port.iter().zip(&original) {
        assert_same(a, b);
    }
    original.len()
}

#[test]
fn car_databases() {
    let image = Image::state(include_bytes!("data/databases.bin"), "start").unwrap();
    let mut m = Loader::new(&image);
    register::<cars::BodyKind>(&mut m, 0x594c78);
    register::<cars::BrakeKind>(&mut m, 0x594c8c);
    register::<cars::SoundKind>(&mut m, 0x594cb8);
    register::<cars::ControlKind>(&mut m, 0x594cbc);
    register::<cars::EngineKind>(&mut m, 0x594ce0);
    register::<cars::GearboxKind>(&mut m, 0x594d3c);
    register::<cars::TyreKind>(&mut m, 0x594d44);
    register::<cars::SetupKind>(&mut m, 0x595114);
    let db = Databases::load(&files).unwrap();
    let counts = [
        compare(&m, 0x594c8c, &db.brakes),
        compare(&m, 0x594cb8, &db.sounds),
        compare(&m, 0x594cbc, &db.controls),
        compare(&m, 0x594ce0, &db.engines),
        compare(&m, 0x594d3c, &db.gearboxes),
        compare(&m, 0x594d44, &db.tyres),
        compare(&m, 0x595114, &db.setups),
        compare(&m, 0x594c78, &db.bodies),
        compare(&m, 0x594d40, &db.materials),
        compare(&m, 0x594c90, &db.cars),
    ];
    println!("{counts:?}");
    assert_eq!(counts[9], 148);
}
