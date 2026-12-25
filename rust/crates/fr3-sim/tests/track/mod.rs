//! Walls, ground, props and model measures from the files of the game, for tests. They are not in a memory image.
#![allow(dead_code)]

use fr3_formats::{dxt, scene, xbx};
use fr3_sim::World;
use fr3_sim::collision::props;
use fr3_sim::data::PropModel;
use fr3_sim::track::ground::{Geometry, SURFACE_NAMES, TrackFiles};
use std::sync::Arc;

/// Reads a file of a track, unpacked. The case of the names differs between the folders.
fn read(track: &str, name: &str) -> Vec<u8> {
    let folder = if track == "MISC" || track.starts_with("CARS/") {
        track.to_owned()
    } else {
        format!("TRACKS/{track}")
    };
    let folder = format!("{}/../../../game/3DDATA/{folder}", env!("CARGO_MANIFEST_DIR"));
    let mut files = std::fs::read_dir(&folder)
        .unwrap_or_else(|e| panic!("{folder}: {e}"))
        .flatten();
    let file = files.find(|f| f.file_name().eq_ignore_ascii_case(name));
    let bytes = std::fs::read(file.unwrap_or_else(|| panic!("{folder}/{name}")).path()).unwrap();
    fr3_vfs::unpack_fr3_resource(&bytes).unwrap().to_vec()
}

/// Hands the parsed files of a track, of `MISC` or of a car (`CARS/COBRA`) to `f`.
pub fn with_files<T>(track: &str, f: impl FnOnce(&TrackFiles) -> T) -> T {
    let [info, database, meshes, vertices, textures] = [
        "bininfo.BIN",
        "3dobjdb.BIN",
        "3dobjs.XBX",
        "3dobjsp.XBX",
        "textures.DXT",
    ]
    .map(|n| read(track, n));
    let info = scene::parse_bininfo(&info).unwrap();
    let database = scene::parse_3dobjdb(&database, Some(&info)).unwrap();
    let options = xbx::XbxVertexOptions {
        apply_slot_offsets: false,
    };
    let meshes = xbx::parse_xbx(&meshes, &vertices, options).unwrap();
    let archive = dxt::parse_textures_dxt(&textures).unwrap();
    let textures: Vec<&str> = archive.textures.iter().map(|t| t.name()).collect();
    f(&TrackFiles {
        name: track.trim_start_matches("CARS/"),
        info: &info,
        scene: &database,
        meshes: &meshes,
        textures: &textures,
    })
}

/// Walls and ground of a track; `default`: DEFAULT_TRACK_SURFACE.
pub fn geometry(track: &str, default: u8) -> Arc<Geometry> {
    Arc::new(with_files(track, |files| {
        Geometry::new(files, &SURFACE_NAMES, default).unwrap()
    }))
}

/// Movable objects of a track.
pub fn prop_models(track: &str) -> Vec<PropModel> {
    with_files(track, props::models)
}

/// Gives a world from an image its geometry and finds the triangles again that its contact points remember.
pub fn attach(w: &mut World, geometry: &Arc<Geometry>) {
    w.geometry = geometry.clone();
    for body in w.bodies.iter_mut().flatten() {
        for p in &mut body.points {
            geometry.recall(&mut p.cache);
        }
    }
}

/// A file of the game by its upper-case path, unpacked.
pub fn file(path: &str) -> Option<Vec<u8>> {
    let mut at = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game"));
    for part in path.split('/') {
        let mut entries = std::fs::read_dir(&at).ok()?.flatten();
        at = entries.find(|f| f.file_name().eq_ignore_ascii_case(part))?.path();
    }
    let bytes = std::fs::read(at).ok()?;
    Some(fr3_vfs::unpack_fr3_resource(&bytes).ok()?.to_vec())
}

/// The colour word of each texture of a track.
pub fn texture_colours(track: &str) -> Vec<u32> {
    let textures = read(track, "textures.DXT");
    let archive = dxt::parse_textures_dxt(&textures).unwrap();
    let colour = |t: &dxt::TextureRecord| match t {
        dxt::TextureRecord::Texture(t) => t.color_metadata,
        dxt::TextureRecord::Reference { .. } => u32::MAX,
    };
    archive.textures.iter().map(colour).collect()
}

/// The names of the textures of a track.
pub fn texture_names(track: &str) -> Vec<String> {
    let textures = read(track, "textures.DXT");
    let archive = dxt::parse_textures_dxt(&textures).unwrap();
    archive.textures.iter().map(|t| t.name().to_owned()).collect()
}
