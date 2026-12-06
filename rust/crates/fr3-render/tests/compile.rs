//! Compiles real models from `game/`: a track with its merged static batches and a car with its named nodes, and
//! checks the batches against the geometry they index. Skipped without `game/`, except under CI.

use std::path::Path;

use fr3_formats::dxt::parse_textures_dxt;
use fr3_formats::scene::{parse_3dobjdb, parse_bininfo};
use fr3_formats::xbx::{XbxVertexOptions, parse_xbx};
use fr3_render::geometry::{CompiledGeometry, Pass, STRIDE};
use fr3_render::math::normal_matrix;
use fr3_render::{CompileOptions, compile_model_geometry};
use fr3_vfs::{DirVfs, Vfs};

fn game() -> Option<DirVfs> {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "the compile test needs game/ in CI");
        eprintln!("skipping: no game/");
        return None;
    }
    Some(DirVfs::open(game).unwrap())
}

fn compile(vfs: &DirVfs, dir: &str, options: &CompileOptions<'_>) -> CompiledGeometry {
    let read = |name: &str| vfs.read_unpacked(&format!("{dir}/{name}")).unwrap();
    let (objects, vertices, textures, info, scene) = (
        read("3dobjs.xbx"),
        read("3dobjsp.xbx"),
        read("textures.dxt"),
        read("bininfo.bin"),
        read("3dobjdb.bin"),
    );
    let model = parse_xbx(&objects, &vertices, XbxVertexOptions::default()).unwrap();
    let archive = parse_textures_dxt(&textures).unwrap();
    let info = parse_bininfo(&info).unwrap();
    let scene = parse_3dobjdb(&scene, Some(&info)).unwrap();
    let geometry = compile_model_geometry(&model, &archive, &info, &scene, options).unwrap();
    let vertex_count = (geometry.vertices.len() / STRIDE) as u32;
    assert_eq!(geometry.vertices.len() % STRIDE, 0);
    assert!(
        geometry.indices.iter().all(|&i| i < vertex_count),
        "{dir}: index past the vertices"
    );
    for batch in &geometry.batches {
        assert!(batch.index_count > 0 && batch.index_count % 3 == 0);
        assert!((batch.first_index + batch.index_count) as usize <= geometry.indices.len());
        for texture in [batch.material.texture, batch.material.detail, batch.material.dark]
            .into_iter()
            .flatten()
        {
            assert!(texture < archive.textures.len());
        }
    }
    assert!(geometry.bounds.is_finite());
    geometry
}

#[test]
fn compiles_a_track_and_merges_its_static_batches() {
    let Some(vfs) = game() else { return };
    let options = CompileOptions {
        merge_static: true,
        ..CompileOptions::default()
    };
    let track = compile(&vfs, "3DDATA/TRACKS/ENGAF", &options);
    let merged = track.merged.as_ref().expect("a track has opaque batches");
    let vertex_count = ((track.vertices.len() + merged.vertices.len()) / STRIDE) as u32;
    assert!(merged.indices.iter().all(|&i| i < vertex_count));
    // Every opaque and cutout triangle of a drawable node is in the merged batches, once.
    let expected: u32 = track
        .batches
        .iter()
        .filter(|b| matches!(b.material.pass, Pass::Opaque | Pass::Cutout))
        .filter(|b| normal_matrix(&track.nodes[b.node].world).is_some())
        .map(|b| b.index_count)
        .sum();
    let got: u32 = merged.batches.iter().map(|b| b.index_count).sum();
    assert_eq!(got, expected);
    assert_eq!(got as usize, merged.indices.len());
    assert!(
        merged.batches.len() < track.batches.len(),
        "merging should reduce the draws"
    );
    let size = track.bounds.max - track.bounds.min;
    assert!(size.x > 500.0 && size.z > 500.0, "ENGAF spans {size}");
    eprintln!(
        "ENGAF: {} nodes, {} batches, {} merged batches, {} triangles",
        track.nodes.len(),
        track.batches.len(),
        merged.batches.len(),
        track.indices.len() / 3
    );
}

#[test]
fn compiles_a_car_with_its_wheels_and_liveries() {
    let Some(vfs) = game() else { return };
    let car = compile(&vfs, "3DDATA/CARS/FORDGT", &CompileOptions::default());
    for wheel in [
        "WHEEL_FRONT_LEFT",
        "WHEEL_FRONT_RIGHT",
        "WHEEL_BACK_LEFT",
        "WHEEL_BACK_RIGHT",
    ] {
        assert!(
            car.sub_objects.contains_key(wheel),
            "no {wheel} in {:?}",
            car.sub_objects.keys()
        );
    }
    let size = car.bounds.max - car.bounds.min;
    assert!(
        size.z > 3.5 && size.z < 6.0 && size.x > 1.5 && size.x < 2.5,
        "a Ford GT is {size}"
    );
    assert!(car.merged.is_none());
}
