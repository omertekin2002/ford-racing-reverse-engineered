//! What the effects need of the files of a track, [`EffectSet`], and of a car, [`CarModel`].

use super::particles;
use crate::collision::props::shape;
use crate::data::{CarModel, EffectSet};
use crate::track::ground::TrackFiles;
use crate::world::effects::{Light, LightArea, Sun};
use fr3_base::mem::Field;
use fr3_base::{Mat, Vec3, Vec4, r, vec3};
use fr3_formats::data::{Files, effects, tracks};
use fr3_formats::le::WordPairs;
use fr3_formats::scene::{SceneChild, SceneChildren, SceneRoot, SceneTransform};

/// The light of a track without one (0x462170): black shadows and a purple that shows the mistake.
pub fn no_sun() -> Sun {
    let direction = Vec4 {
        y: -1.0,
        ..Vec4::default()
    };
    Sun {
        ambient: 0x8080_0080,
        diffuse: 0x0080_0080,
        direction,
    }
}

/// A named shape of the track.
fn root<'a, 'b>(track: &'a TrackFiles<'b>, name: &str) -> Option<&'a SceneRoot<'b>> {
    let i = track.info.shapes.iter().position(|s| s.eq_ignore_ascii_case(name))?;
    track.scene.roots.get(i)
}

/// A record of placed shapes: the shape, the number of its link, and its pose.
fn placed(record: &[u8; 32]) -> (usize, usize, Mat) {
    let word = |i: usize| u32::from_le_bytes([record[4 * i], record[4 * i + 1], record[4 * i + 2], record[4 * i + 3]]);
    let f = |i| f32::from_bits(word(i));
    let pose = Mat::from_angles(-f(5), -f(6), f(7), vec3(f(2), f(3), f(4)));
    (word(0) as usize & 0xffff, word(1) as usize & 0xffff, pose)
}

/// Names of the hubs, FL FR RL RR, and of the first pair of flame meshes.
const HUBS: [&str; 4] = ["HUB_FRONT_LEFT", "HUB_FRONT_RIGHT", "HUB_BACK_LEFT", "HUB_BACK_RIGHT"];
const FLAMES: [&str; 2] = ["LEFT_EXHAUST_1", "RIGHT_EXHAUST_1"];

/// What the race needs of the model of a car, whose shape has the car's name (0x4de410, 0x43e360, 0x437060).
pub fn car_model(car: &TrackFiles) -> Option<CarModel> {
    let number = car.info.shapes.iter().position(|s| s.eq_ignore_ascii_case(car.name))?;
    let root = car.scene.roots.get(number)?;
    let nodes: &[SceneChild] = match &root.children {
        SceneChildren::Inline(nodes) => nodes,
        SceneChildren::Indirect(_) => &[],
    };
    let find = |name: &str| {
        let name = car.info.sub_objects.iter().position(|n| n.eq_ignore_ascii_case(name))?;
        named(&root.mesh_pairs, nodes, name as u32)
    };
    let all = |name: &str| {
        let name = car.info.sub_objects.iter().position(|n| n.eq_ignore_ascii_case(name));
        let mut found = Vec::new();
        if let Some(name) = name {
            every_named(&root.mesh_pairs, nodes, name as u32, &mut found);
        }
        found
    };
    let place = |c: &SceneChild| {
        let t = |i| c.transform.get(i).unwrap_or(0.0);
        vec3(t(0), t(1), t(2))
    };
    let measures = shape(car, number);
    // a car has the box of a mesh of its own, not that of its first part
    let [low, high] = root.control_words;
    let mesh = [high, low]
        .into_iter()
        .find(|&n| n != 0)
        .and_then(|n| car.meshes.get(n as usize));
    let [box_min, box_max] = mesh.map_or(measures.bounds, |m| {
        let b = m.bounds;
        [vec3(b[0], b[2], b[4]), vec3(b[1], b[3], b[5])]
    });
    let exhaust = car.info.unknown.iter().position(|n| n.eq_ignore_ascii_case("EXHAUST"));
    let point = |b: &[u8; 28]| {
        let word = |i: usize| u32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
        let three = |i| {
            vec3(
                f32::from_bits(word(i)),
                f32::from_bits(word(i + 1)),
                f32::from_bits(word(i + 2)),
            )
        };
        (Some(word(6) as usize) == exhaust).then(|| (three(0), three(3)))
    };
    Some(CarModel {
        box_min,
        box_max,
        radius: measures.radius,
        hubs: HUBS.map(|h| find(h).map_or(Vec3::ZERO, place)),
        far_hubs: HUBS.map(|h| all(h).last().map_or(Vec3::ZERO, |c| place(c))),
        exhausts: root
            .mode_boundaries
            .iter()
            .filter_map(point)
            .take(MOST_EXHAUSTS)
            .collect(),
        has_flames: FLAMES.iter().any(|f| find(f).is_some()),
        has_spoiler: find("SPOILER").is_some(),
    })
}

/// The original has room for five exhausts; no car has more than four.
const MOST_EXHAUSTS: usize = 5;

/// The first node with a name: a node names its children by pairs of name and place.
fn named<'a, 'b>(pairs: &WordPairs, nodes: &'a [SceneChild<'b>], name: u32) -> Option<&'a SceneChild<'b>> {
    let own = pairs.to_vec().into_iter().find(|p| p[0] == name);
    own.and_then(|p| nodes.get(p[1] as usize))
        .or_else(|| nodes.iter().find_map(|n| named(&n.pairs, &n.children, name)))
}

/// All nodes with a name, as 0x43ca50 walks through them.
fn every_named<'a, 'b>(pairs: &WordPairs, nodes: &'a [SceneChild<'b>], name: u32, into: &mut Vec<&'a SceneChild<'b>>) {
    let own = pairs.to_vec().into_iter().filter(|p| p[0] == name);
    into.extend(own.filter_map(|p| nodes.get(p[1] as usize)));
    nodes
        .iter()
        .for_each(|n| every_named(&n.pairs, &n.children, name, into));
}

/// Collects everything. `colours`: the colour word of each texture of the track's `textures.DXT`, file order (+0x34 of a loaded texture, 0x4181b0):
/// its average, ARGB.
pub fn effect_set(files: Files, track: &TrackFiles, colours: Vec<u32>) -> Result<EffectSet, String> {
    let defs = effects::effects(files).map_err(|e| e.to_string())?;
    let kinds = effects::track_effects(files).map_err(|e| e.to_string())?;
    let emitters = emitters(track, &defs, &kinds)?;
    let lights = root(track, &format!("{}_OBJECTS", track.name)).map_or(&[][..], |r| &r.transforms);
    Ok(EffectSet {
        emitters,
        defs,
        leaf_boxes: leaf_boxes(track),
        snow: tracks::config(files, track.name).snow,
        sun: sun(track, lights),
        light_areas: lights.iter().filter_map(|l| light_area(track, l)).collect(),
        texture_colours: colours,
    })
}

/// 0x469110: the records of the shapes in `<TRACK>_PARTICLES` whose group TRK_PART.TPE knows: effect, position, direction, speed.
fn emitters(
    track: &TrackFiles,
    defs: &[effects::Effect],
    kinds: &[effects::TrackEffect],
) -> Result<Vec<(usize, Vec3, Vec3, f32)>, String> {
    let mut out = Vec::new();
    for group in root(track, &format!("{}_PARTICLES", track.name)).map_or(&[][..], |r| r.secondary_records) {
        let Some(shape) = track.scene.roots.get(placed(group).0) else {
            continue;
        };
        for record in shape.secondary_records {
            let (_, link, pose) = placed(record);
            let Some(name) = track.info.scene_link_types.get(link) else {
                continue;
            };
            let Some(kind) = kinds.iter().find(|k| k.group.eq_ignore_ascii_case(name)) else {
                continue;
            };
            let effect = particles::find(defs, &kind.effect).ok_or(format!("no effect {}", kind.effect))?;
            let v = pose.up.times(r(kind.speed));
            let speed = v.length().s();
            out.push((effect, pose.pos, v.unit_len(speed), speed));
        }
    }
    Ok(out)
}

/// 0x463120: the boxes of `<TRACK>_FALLING_LEAVES`: centre and the axes forward, up, right.
fn leaf_boxes(track: &TrackFiles) -> Vec<[Vec3; 4]> {
    let records = root(track, &format!("{}_FALLING_LEAVES", track.name)).map_or(&[][..], |r| r.secondary_records);
    let one = |record: &[u8; 32]| {
        let (number, _, pose) = placed(record);
        let [low, high] = shape(track, number).bounds;
        let middle = low.zip(high, |a, b| ((r(a) + b) * 0.5f32).s());
        [
            pose.pos.plus(pose.rotate(middle)),
            pose.rotate(vec3(0.0, 0.0, high.z)),
            pose.rotate(vec3(0.0, high.y, 0.0)),
            pose.rotate(vec3(high.x, 0.0, 0.0)),
        ]
    };
    records.iter().map(one).collect()
}

fn light(l: &SceneTransform) -> Light {
    let word = |i| f32::from_bits(l.words.get(i).unwrap_or(0));
    let four = |i| Vec4 {
        x: word(i),
        y: word(i + 1),
        z: word(i + 2),
        w: word(i + 3),
    };
    let three = |v: fr3_formats::le::F32s| {
        vec3(
            v.get(0).unwrap_or(0.0),
            v.get(1).unwrap_or(0.0),
            v.get(2).unwrap_or(0.0),
        )
    };
    let d = three(l.second);
    Light {
        position: three(l.first),
        direction: Vec4 {
            x: d.x,
            y: d.y,
            z: d.z,
            w: word(8),
        },
        diffuse: four(0),
        ambient: four(4),
    }
}

/// 0x462170: `SUNLIGHT` of the track's objects. Its colours are kept as bytes.
fn sun(track: &TrackFiles, lights: &[SceneTransform]) -> Option<Sun> {
    let kind = track
        .info
        .lights
        .iter()
        .position(|n| n.eq_ignore_ascii_case("SUNLIGHT"))?;
    let l = light(lights.iter().find(|l| l.words.get(9) == Some(kind as u32))?);
    let argb = |c: Vec4| u32::from_be_bytes([c.w, c.x, c.y, c.z].map(|x| (r(x) * 255.0f32).to_i32() as u8));
    Some(Sun {
        ambient: argb(l.ambient),
        diffuse: argb(l.diffuse),
        direction: l.direction,
    })
}

/// 0x461c30: a light that names a group of triangles.
fn light_area(track: &TrackFiles, l: &SceneTransform) -> Option<LightArea> {
    let group = track.scene.boundary_groups.get(l.words.get(10)? as usize)?;
    let triangle =
        |t: &fr3_formats::scene::ScenePlanarBoundary| std::array::from_fn(|i| t.points.get(i).unwrap_or(0.0));
    Some(LightArea {
        light: light(l),
        triangles: group.iter().map(triangle).collect(),
    })
}

/// A set without a track: for scenes of one's own.
impl EffectSet {
    /// The effects of the files alone.
    pub fn without_track(files: Files) -> Result<Self, String> {
        Ok(Self {
            defs: effects::effects(files).map_err(|e| e.to_string())?,
            ..Self::default()
        })
    }
}

/// Zero for the comparison of lights that a car does not have yet.
impl Default for Light {
    fn default() -> Self {
        Self::zero()
    }
}
