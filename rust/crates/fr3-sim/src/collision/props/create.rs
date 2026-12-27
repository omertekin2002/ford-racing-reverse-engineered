//! Making the props of a track and of the modes (`collision.md` 8.1).

use super::PropShape;
use crate::data::PropModel;
use crate::track::ground::{Ground, TrackFiles};
use crate::track::line;
use crate::world::props::prop_flags;
use crate::world::{BodyRecordId, MaterialId, Prop, PropId, Segment, TrackLine, World};
use fr3_api::draw::PropModel as Look;
use fr3_base::mem::Field;
use fr3_base::num::{sin_cos, wrap01};
use fr3_base::{Mat, Real, Vec3, Vec4, r, vec3};
use fr3_formats::scene::{SceneChild, SceneChildren};
use std::cmp::Ordering;

/// End of the last segment (0x3f7fffef).
const LAST: f32 = f32::from_bits(0x3f7f_ffef);
/// Subtypes of a prop.
const FROM_TRACK: i32 = 3;
const FROM_MODE: i32 = 8;
/// Bit of a mode's prop.
const MODE_PROP: u8 = 8;
/// Links from this one on are scenery, particles, animations.
const SCENERY: u32 = 0xfffc;

/// The movable objects of a track file (0x45e800, end): the records of the root `<TRACK>_OBJECTS` with a link type. A shape with `FRAGMENT`
/// children gives one prop per fragment; the first is the parent of the others.
pub fn models(track: &TrackFiles) -> Vec<PropModel> {
    let named = |name: &str| {
        let i = track.info.shapes.iter().position(|s| s.eq_ignore_ascii_case(name))?;
        track.scene.roots.get(i)
    };
    let Some(root) = named(&format!("{}_OBJECTS", track.name)) else {
        return Vec::new();
    };
    let links = &track.info.scene_link_types;
    let fragment = links.iter().position(|l| l.eq_ignore_ascii_case("FRAGMENT"));
    let word = |b: &[u8; 32], i: usize| u32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
    let pose = |b: &[u8; 32]| {
        let f = |i| f32::from_bits(word(b, i));
        Mat::from_angles(-f(5), -f(6), f(7), vec3(f(2), f(3), f(4)))
    };
    let mut out = Vec::new();
    for (number, object) in root.secondary_records.iter().enumerate() {
        let link = word(object, 1) & 0xffff;
        if link >= SCENERY {
            continue;
        }
        let matrix = pose(object);
        let shape = word(object, 0) as usize;
        let parts: Vec<&[u8; 32]> = track.scene.roots.get(shape).map_or(Vec::new(), |s| {
            s.secondary_records
                .iter()
                .filter(|b| Some((word(b, 1) & 0xffff) as usize) == fragment)
                .collect()
        });
        let first = out.len();
        let number = number as u32;
        let mut add = |shape: usize, matrix: Mat, parent: Option<usize>, look: Look| {
            let measures = super::create::shape(track, shape);
            out.push(PropModel {
                matrix,
                box_min: measures.bounds[0],
                box_max: measures.bounds[1],
                radius: measures.radius,
                link: links.get(link as usize).map_or(String::new(), |l| (*l).to_owned()),
                parent,
                look,
            });
        };
        if parts.len() < 2 {
            // a single fragment is not told apart from none
            add(shape, matrix, None, Look::Track(number));
        } else {
            for (i, part) in parts.into_iter().enumerate() {
                add(
                    word(part, 0) as usize,
                    pose(part).then(&matrix),
                    (i > 0).then_some(first),
                    Look::TrackPart(number, i as u8),
                );
            }
        }
    }
    out
}

/// Box and radius of a shape (0x43e360, 0x43f2b0): those of its own mesh, or the box of the first of its children and the distance of the farthest corner of
/// the box around all of them, levels of detail included.
pub fn shape(files: &TrackFiles, shape: usize) -> PropShape {
    let none = PropShape::default();
    let Some(root) = files.scene.roots.get(shape) else {
        return none;
    };
    let own = |slot: u32| files.meshes.get(slot as usize).filter(|_| slot != 0);
    let bounds = |b: &[f32; 6]| [vec3(b[0], b[2], b[4]), vec3(b[1], b[3], b[5])];
    if let Some(mesh) = own(root.mesh_slot_id) {
        return PropShape {
            handle: 0,
            bounds: bounds(&mesh.bounds),
            radius: mesh.radius,
        };
    }
    let mut around = [vec3(f32::MAX, f32::MAX, f32::MAX), vec3(f32::MIN, f32::MIN, f32::MIN)];
    let mut add = |[lo, hi]: [Vec3; 2], pose: &Mat| {
        for corner in 0..8 {
            let pick = |bit: i32, lo: f32, hi: f32| if corner >> bit & 1 == 0 { lo } else { hi };
            let p = pose.point(vec3(pick(0, lo.x, hi.x), pick(1, lo.y, hi.y), pick(2, lo.z, hi.z)));
            around[0] = around[0].zip(p, f32::min);
            around[1] = around[1].zip(p, f32::max);
        }
    };
    // a child without a mesh counts as a point
    let extent = |slot: u32| own(slot).map_or([Vec3::ZERO; 2], |m| bounds(&m.bounds));
    let first = match &root.children {
        SceneChildren::Indirect(slots) => {
            slots.iter().for_each(|s| add(extent(s), &Mat::IDENTITY));
            slots.get(0)
        }
        SceneChildren::Inline(children) => {
            let mut open: Vec<(&SceneChild, Mat)> = children.iter().map(|c| (c, Mat::IDENTITY)).collect();
            while let Some((child, outer)) = open.pop() {
                let t = |i: usize| child.transform.get(i).unwrap_or(0.0);
                let pose = Mat::from_angles(-t(3), -t(4), t(5), vec3(t(0), t(1), t(2))).then(&outer);
                add(extent(child.mesh_slot_id), &pose);
                open.extend(child.children.iter().map(|c| (c, pose)));
            }
            children.first().map(|c| c.mesh_slot_id)
        }
    };
    let Some(first) = first else { return none };
    let radius = (0..8)
        .map(|corner| {
            let pick = |bit: i32| around[corner >> bit & 1];
            vec3(pick(0).x, pick(1).y, pick(2).z).length().s()
        })
        .fold(0.0, f32::max);
    PropShape {
        handle: 0,
        bounds: extent(first),
        radius,
    }
}

/// Measures of a named shape of `3DDATA/MISC`: `MARKER_CONE` for the gates, `LEADERCONE` for the leader's.
pub fn cone(misc: &TrackFiles, name: &str) -> Option<PropShape> {
    let i = misc.info.shapes.iter().position(|s| s.eq_ignore_ascii_case(name))?;
    Some(shape(misc, i))
}

/// 0x51e8a0: the body record whose dimensions have the proportions of a box, and the scale from them to it. The records are searched from
/// the last one of the file to the first.
pub(crate) fn body_record(w: &World, [lo, hi]: [Vec3; 2]) -> (Option<BodyRecordId>, Vec4) {
    let ratios = |x: f32, y: f32, z: f32| {
        let k = Real::ONE / y;
        [(r(x) / z).s(), (r(x) * k).s(), (r(z) * k).s()]
    };
    let e = hi.minus(lo);
    let own = ratios(e.x, e.y, e.z);
    let (mut best, mut found, mut scale) = (f32::MAX, None, Vec3::ZERO);
    for (i, b) in w.db.bodies.iter().enumerate().rev().filter(|(_, b)| b.generic != 0) {
        let d = b.dimensions;
        let theirs = ratios(d.x, d.y, d.z);
        let like = |i: usize| {
            let (a, b) = (own[i], theirs[i]);
            (if a < b { r(a) / b } else { r(b) / a }).s()
        };
        let all = (r(like(0)) * like(1) * like(2)).abs().s();
        let off = (1.0 - r(all)).abs();
        if off < best {
            best = off.s();
            found = Some(BodyRecordId::new(i));
            scale = e.zip(d, |e, d| (r(e) / d).s());
        }
    }
    let mean = ((r(scale.x) + scale.y + scale.z) * (1.0f32 / 3.0)).s();
    (
        found,
        Vec4 {
            x: scale.x,
            y: scale.y,
            z: scale.z,
            w: mean,
        },
    )
}

fn material(w: &World, name: &str) -> Option<MaterialId> {
    let i = w.db.materials.iter().position(|m| m.name.eq_ignore_ascii_case(name))?;
    Some(MaterialId::new(i))
}

/// 0x4d9670: a new prop at a pose. It goes to the head of the first segment.
fn add(w: &mut World, mut p: Prop) -> PropId {
    let id = PropId::new(w.props.len());
    p.flags |= prop_flags::IN_PLAY;
    p.drawn = true;
    (p.record, p.scale) = body_record(w, p.shape.bounds);
    w.props.push(p);
    w.prop_updates.insert(0, id);
    let first = super::segment(w, 0.0, 0).unwrap_or(0);
    w.segments[first].props.insert(0, id);
    id
}

/// The cones that a mode puts on the road, one after the other.
#[derive(Clone, Debug, Default)]
pub struct Cones {
    /// Measures of their model.
    pub shape: PropShape,
    /// Ground under the last one. Where the road has a hole or the cone stands beside the mesh, the original finds nothing and goes on with height and normal of the
    /// query before, which are still on its stack.
    pub ground: Ground,
}

/// 0x4da7a0: puts a prop of a mode (cone) at a lap fraction, `lateral` metres right of the centre, upright on the ground.
pub fn add_mode_prop(w: &mut World, cones: &mut Cones, u: f32, lateral: f32) -> PropId {
    let model = &cones.shape;
    let at = line::at_offset(&w.line, u, lateral);
    let mut p = Prop::zero();
    p.subtype = FROM_MODE;
    p.progress = u;
    p.u = wrap01(u);
    p.start_u = p.u;
    p.lateral = lateral;
    p.shape = *model;
    p.material = material(w, "RUBBER");
    p.flags = MODE_PROP | prop_flags::RESETTABLE;
    // 0x4d9770: upright on the ground, the lowest point of the box on it
    let ground = w.geometry.query(at.x, at.z, &cones.ground);
    cones.ground = ground;
    p.matrix = Mat::from_up_heading(ground.normal, 0.0);
    p.matrix.pos = vec3(at.x, (r(ground.height) - model.bounds[0].y).s(), at.z);
    p.start = p.matrix;
    add(w, p)
}

/// 0x4ead10: the ten empty lap segments, when the track is made; the cones of the modes come before the props of the track.
pub fn create_segments(w: &mut World, limits: &[f32; 10]) {
    let mut start = 0.0;
    w.segments = limits
        .iter()
        .map(|&limit| {
            let range = [start, limit];
            start = limit;
            Segment {
                range,
                props: Vec::new(),
            }
        })
        .collect();
}

/// 0x4da3a0: creates the props of the track file, and 0x4eaec0: sorts all props into the ten segments.
///
/// `limits` are the ends of the segments (0x592250). The game keeps them from race to race: a track with at most ten props has the segments of the last track that had
/// more. The first race of a session begins with [`FIRST_LIMITS`].
pub fn create(w: &mut World, models: &[PropModel], limits: &mut [f32; 10]) {
    create_segments(w, limits);
    add_track_props(w, models, limits);
}

/// 0x4da3a0 alone, when the segments are there and perhaps hold the cones of a mode.
pub fn add_track_props(w: &mut World, models: &[PropModel], limits: &mut [f32; 10]) {
    let mut before = 0.0;
    let first = w.props.len();
    for m in models {
        let mut p = Prop::zero();
        p.subtype = FROM_TRACK;
        p.matrix = m.matrix;
        p.start = m.matrix;
        p.shape = PropShape {
            handle: 0,
            bounds: [m.box_min, m.box_max],
            radius: m.radius,
        };
        let resettable = material(w, &m.link).is_none() && m.link.to_ascii_uppercase().ends_with(RESETTABLE);
        let name = if resettable {
            &m.link[..m.link.len() - RESETTABLE.len()]
        } else {
            &m.link
        };
        p.material = material(w, name).or_else(|| material(w, "WOOD"));
        if resettable && material(w, name).is_some() {
            p.flags |= prop_flags::RESETTABLE;
        }
        p.linked = true;
        p.look = m.look.clone();
        // the total of the prop before (sic)
        p.progress = before;
        p.u = nearest(&w.line, m.matrix.pos);
        p.start_u = p.u;
        p.node = line::node(&w.line, p.u) as i16;
        before = p.u;
        let id = add(w, p);
        if let Some(parent) = m.parent {
            let parent = PropId::new(first + parent);
            let next = w.props[parent.i()].first_child.replace(id);
            let p = &mut w.props[id.i()];
            p.parent = Some(parent);
            p.next_sibling = next;
        }
    }
    if build_segments(w) {
        // the end of the last segment is not written there
        for (limit, s) in limits.iter_mut().zip(&w.segments[..9]) {
            *limit = s.range[1];
        }
    }
}

/// Ends of the segments when the game starts (0x592250).
pub const FIRST_LIMITS: [f32; 10] = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
/// Name ending of the materials whose props go back to their place.
const RESETTABLE: &str = "_RESETTABLE";

/// 0x4eaec0: more than ten props are cut into ten groups of equal number, fewer go to the segments as they are. `true`: the limits of the segments are new ones (more than ten props).
pub fn build_segments(w: &mut World) -> bool {
    let all = std::mem::take(&mut w.segments[0].props);
    if all.len() <= 10 {
        w.segments[0].props = all.clone();
        for p in all {
            if let Some(new) = super::segment(w, w.props[p.i()].u, 0) {
                w.segments[0].props.retain(|&q| q != p);
                w.segments[new].props.insert(0, p);
            }
        }
        return false;
    }
    let mut sorted = all;
    let u = |p: PropId| w.props[p.i()].u;
    sort(&mut sorted, &|&a, &b| {
        u(a).partial_cmp(&u(b)).unwrap_or(Ordering::Equal)
    });
    let share = (Real::int(sorted.len() as i32) * 0.1f32).s();
    let (mut left, mut i) = (share, 0);
    w.segments[0].range[0] = 0.0;
    for (n, &p) in sorted.iter().enumerate() {
        w.segments[i.min(9)].props.insert(0, p);
        left = (r(left) - 1.0).s();
        if left < 0.0 {
            if i < 9 {
                let end = w.props[sorted[n - 1].i()].u;
                w.segments[i].range[1] = end;
                w.segments[i + 1].range[0] = end;
            }
            left = (r(left) + share).s();
            i += 1;
        }
    }
    w.segments[9].range[1] = LAST;
    true
}

/// 0x529fa0: lap fraction of the point of the line next to a position: on the segment between the two nearest points.
pub(crate) fn nearest(line: &TrackLine, at: Vec3) -> f32 {
    let (mut d0, mut d1) = (f32::MAX, f32::MAX);
    let (mut first, mut second) = (None, None);
    for (i, p) in line.points.iter().enumerate() {
        let d = at.distance_squared(p.0);
        if d < d0 {
            (d1, second) = (d0, first);
            (d0, first) = (d.s(), Some(i));
        } else if d.s() < d1 {
            (d1, second) = (d.s(), Some(i));
        }
    }
    let (Some(first), Some(second)) = (first, second) else {
        return 0.0;
    };
    let (u0, u1) = (line.u[first], line.u[second]);
    let swap = if (r(u0) - u1).abs() < 0.5 { u1 <= u0 } else { u0 < u1 };
    let (from, to) = if swap { (second, first) } else { (first, second) };
    let a = line.points[from].0;
    let point = foot(a, line.points[to].0, at);
    let along = point.minus(a).length().s().clamp(0.0, line.spacing);
    (r(along) * line.inverse_length + line.u[from]).s()
}

/// 0x429a50: the point of the line `a`-`b` next to `p`, seen from above.
fn foot(a: Vec3, b: Vec3, p: Vec3) -> Vec3 {
    let d = b.minus(a);
    let (sin, cos) = sin_cos((-r(d.x).atan2(d.z)).s());
    let length = (r(d.z) * cos + -r(d.x) * sin).s();
    let q = p.minus(a);
    let along = (r(q.z) * cos + -r(q.x) * sin).s();
    let t = if length == 0.0 { along } else { (r(along) / length).s() };
    a.plus(d.times(r(t)))
}

type Compare<'a, T> = &'a dyn Fn(&T, &T) -> Ordering;

/// 0x5347e0.
fn middle<T>(v: &[T], [a, b, c]: [usize; 3], cmp: Compare<T>) -> usize {
    let order = |i: usize, j: usize| cmp(&v[i], &v[j]);
    if order(a, b).is_le() {
        if order(a, c).is_ge() {
            a
        } else if order(b, c).is_gt() {
            c
        } else {
            b
        }
    } else if order(a, c).is_le() {
        a
    } else if order(b, c).is_le() {
        c
    } else {
        b
    }
}

/// 0x534858: `qsort` of the C library. It is not stable, and props at the same place of the lap (the two cones of a gate, the parts of an
/// object) come out in its own order.
pub(super) fn sort<T: Copy>(all: &mut [T], cmp: Compare<T>) {
    let mut open = vec![(0, all.len())];
    while let Some((start, n)) = open.pop() {
        let (mut start, mut n) = (start, n);
        while n > 15 {
            let v = &mut all[start..start + n];
            let mut pivot = n / 2;
            if n > 29 {
                let (mut lo, mut hi) = (0, n - 1);
                if n > 42 {
                    let s = n / 8;
                    lo = middle(v, [lo, s, 2 * s], cmp);
                    pivot = middle(v, [pivot - s, pivot, pivot + s], cmp);
                    hi = middle(v, [hi - 2 * s, hi - s, hi], cmp);
                }
                pivot = middle(v, [lo, pivot, hi], cmp);
            }
            let (left, right) = partition(v, pivot, cmp);
            let end = start + n;
            if right < left {
                if left <= 1 {
                    n = 0;
                    continue;
                }
                open.push((start, left));
                (start, n) = (end - right, right);
            } else {
                open.push((end - right, right));
                n = left;
            }
        }
        let v = &mut all[start..start + n];
        for gap in [3, 1] {
            for i in (gap..n).step_by(gap) {
                let mut k = i;
                while k > 0 && cmp(&v[k - gap], &v[k]).is_gt() {
                    v.swap(k - gap, k);
                    k -= gap;
                }
            }
        }
    }
}

/// Three-way partition: equal elements gather at both ends first and are then swapped into the middle. Returns the numbers of smaller and
/// greater ones.
fn partition<T: Copy>(v: &mut [T], pivot: usize, cmp: Compare<T>) -> (usize, usize) {
    let (n, pivot) = (v.len(), v[pivot]);
    let (mut equal_left, mut i) = (0usize, 0usize);
    // one past the element, so that they never go below 0
    let (mut equal_right, mut j) = (n, n);
    let mut count = n;
    loop {
        while count != 0 {
            let order = cmp(&v[i], &pivot);
            if order.is_gt() {
                break;
            }
            if order.is_eq() {
                v.swap(equal_left, i);
                equal_left += 1;
            }
            i += 1;
            count -= 1;
        }
        while count != 0 {
            let order = cmp(&v[j - 1], &pivot);
            if order.is_lt() {
                break;
            }
            if order.is_eq() {
                v.swap(j - 1, equal_right - 1);
                equal_right -= 1;
            }
            j -= 1;
            count -= 1;
        }
        if count == 0 {
            break;
        }
        v.swap(i, j - 1);
        i += 1;
        if count == 1 {
            break;
        }
        count -= 2;
        j -= 1;
    }
    let (smaller, greater) = (i - equal_left, equal_right - j);
    let k = smaller.min(equal_left);
    for x in 0..k {
        v.swap(x, i - k + x);
    }
    let k = (n - equal_right).min(greater);
    for x in 0..k {
        v.swap(i + x, n - k + x);
    }
    (smaller, greater)
}
