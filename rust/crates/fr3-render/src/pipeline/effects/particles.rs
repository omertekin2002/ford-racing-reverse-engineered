//! Particles (0x46faa0, 0x470180): quads in pixels, far ones first, normal ones after the additive ones.

use fr3_api::draw::EffectsDraw;
use fr3_base::{Real, Vec3, r};

use super::{Material, screen_quads};
use crate::pipeline::gpu::{Frame, ScreenVertex, State};
use crate::pipeline::view::View;

/// Groups of emitters that a view shows at most.
const GROUPS: usize = 128;
/// Particles that a view shows at most.
const PARTICLES: usize = 512;

/// The camera and the picture of a view in the original's own numbers.
#[derive(Clone, Copy)]
pub struct Projector {
    /// Eye and axes.
    pub camera: fr3_base::Mat,
    /// Pixels at a distance of 1 m for 1 m across and up (0x58f6b0).
    pub focal: [f32; 2],
    /// Left, top, right, bottom (0x73a470).
    pub rect: [f32; 4],
    near: f32,
    depth: [Real; 2],
    /// Pixel in the middle of the picture.
    middle: [f32; 2],
}

/// A square that faces the camera.
#[derive(Clone, Copy)]
pub struct Square {
    /// Left, top, right, bottom in pixels.
    pub edges: [f32; 4],
    /// Value for the depth buffer.
    pub depth: f32,
    /// 1 / distance.
    pub rhw: f32,
}

impl Projector {
    /// Of a view.
    pub fn new(view: &View) -> Self {
        let [_, _, w, h] = view.rect.map(|v| v as f32);
        let [left, top, right, bottom] = view.area;
        let middle = |from: f32, to: f32| ((r(to) - from) * 0.5 + from).s();
        // 0x425ab0
        let [near, far] = view.range;
        let each = Real::ONE / (r(far) - near);
        let row = |i: usize| Vec3::new(view.camera.0[i][0], view.camera.0[i][1], view.camera.0[i][2]);
        // 0x4359ee
        let focal = |size: f32, angle: f32| (r(size) / ((r(angle) * 0.5).tan() * 2.0)).s();
        Self {
            camera: fr3_base::Mat {
                right: row(0),
                up: row(1),
                forward: row(2),
                pos: row(3),
            },
            focal: [focal(w, view.angles[0]), focal(h, view.angles[1])],
            middle: [middle(left, right), middle(top, bottom)],
            rect: view.area,
            near,
            depth: [-(each * (r(far) * near)), r(far) * each],
        }
    }

    /// A world position in the axes of the camera (0x43ee40).
    pub fn to_view(&self, p: Vec3) -> Vec3 {
        self.camera.transposed().rotate(p.minus(self.camera.pos))
    }

    /// Pixels, depth and 1 / distance of a point in the axes of the camera.
    pub fn point(&self, at: Vec3) -> [f32; 4] {
        let rhw = r((Real::ONE / at.z).s());
        let x = r(self.focal[0]) * at.x * rhw + self.middle[0];
        let y = r(self.middle[1]) - r(self.focal[1]) * at.y * rhw;
        [x.s(), y.s(), (rhw * self.depth[0] + self.depth[1]).s(), rhw.s()]
    }

    /// Pixels and depth of a point in the axes of the camera, and the square with this half width about it. `None` when
    /// it is nearer than the near plane or outside the picture.
    pub fn square(&self, at: Vec3, half: f32) -> Option<Square> {
        let z = if at.z == 0.0 { 0.001 } else { at.z };
        let [x, y, depth, rhw] = self.point(Vec3 { z, ..at });
        let half = (r(self.focal[1]) * half * rhw).s();
        let [left, top, right, bottom] = self.rect;
        let edges = [
            (r(x) - half).s(),
            (r(y) - half).s(),
            (r(x) + half).s(),
            (r(y) + half).s(),
        ];
        let across = r(x) + half < left || r(x) - half > right;
        let outside = z < self.near || across || r(y) + half < top || r(y) - half > bottom;
        (!outside).then_some(Square { edges, depth, rhw })
    }
}

impl Square {
    /// The corners from the top left, clockwise, with the whole picture on them and one colour for the upper and one for
    /// the lower ones.
    pub fn corners(&self, upper: u32, lower: u32) -> [ScreenVertex; 4] {
        let [x0, y0, x1, y1] = self.edges;
        [
            (x0, y0, upper, [0.0, 0.0]),
            (x1, y0, upper, [1.0, 0.0]),
            (x1, y1, lower, [1.0, 1.0]),
            (x0, y1, lower, [0.0, 1.0]),
        ]
        .map(|(x, y, colour, uv)| ScreenVertex {
            position: [x, y, self.depth, self.rhw],
            colour,
            uv,
        })
    }
}

/// A list that stays sorted by distance while things are put in: near ones first. A new entry looks for its place from
/// the one that came before it, which decides the order of things at the same distance.
struct Sorted<T> {
    items: Vec<(f32, T)>,
    last: usize,
}

impl<T> Sorted<T> {
    const fn new() -> Self {
        Self {
            items: Vec::new(),
            last: 0,
        }
    }

    fn insert(&mut self, z: f32, item: T) {
        let at = match self.items.get(self.last) {
            None => 0,
            Some((last, _)) if *last <= z => {
                let farther = self.items[self.last + 1..].iter().position(|(other, _)| *other >= z);
                farther.map_or(self.items.len(), |i| self.last + 1 + i)
            }
            Some(_) => {
                let nearer = self.items[..self.last].iter().rposition(|(other, _)| *other <= z);
                nearer.map_or(0, |i| i + 1)
            }
        };
        self.items.insert(at, (z, item));
        self.last = at;
    }

    fn far_first(self) -> impl Iterator<Item = T> {
        self.items.into_iter().rev().map(|(_, item)| item)
    }
}

/// The groups that a view shows, near ones first: the nearest get their particles drawn when there are too many.
///
/// A group that is farther than the one before it goes *behind* the first one that is not nearer, not in front of it, so the order is not quite right.
fn visible_groups(effects: &EffectsDraw, view: &View, projector: &Projector) -> Vec<u32> {
    let mut list: Vec<(f32, u32)> = Vec::new();
    let mut last = 0;
    for (number, group) in effects.groups.iter().enumerate() {
        let centre = projector.to_view(group.centre);
        if list.len() >= GROUPS || !view.sees([centre.x, centre.y, centre.z], group.radius) {
            continue;
        }
        let z = centre.z;
        let at = match list.get(last) {
            None => 0,
            Some((before, _)) if z <= *before => {
                let nearer = list[..last].iter().rposition(|(other, _)| *other <= z);
                nearer.map_or(0, |i| i + 1)
            }
            Some(_) => {
                let farther = list[last + 1..].iter().position(|(other, _)| *other >= z);
                farther.map_or(list.len(), |i| last + 2 + i)
            }
        };
        list.insert(at, (z, number as u32));
        last = at;
    }
    list.into_iter().map(|(_, number)| number).collect()
}

/// A particle that is drawn.
struct Shown {
    square: Option<Square>,
    colour: u32,
    slot: u8,
}

/// The alpha of a particle near the camera, or `None` when it is not drawn (0x47027c .. 0x4703f0 of 0x46faa0).
fn alpha(alpha: u8, size: f32, z: f32, fade_distance: f32, projector: &Projector) -> Option<u8> {
    let [left, _, right, _] = projector.rect;
    let width = (r(right) - left).ceil();
    let pixels = (r(size) * 2.0 * projector.focal[0] / z).s();
    let mut a = i32::from(alpha);
    if pixels > width.s() {
        return None;
    }
    let most = (width * 0.75).s();
    if pixels > most {
        let share = ((r(width.s()) - pixels) / (r(width.s()) - most)).s();
        a = (r(share) * a as f32).to_i32();
    }
    if fade_distance != 0.0 && z < fade_distance {
        let near = (r(z) * (1.0 / r(fade_distance)).s()).s().clamp(0.0, 1.0);
        a = (r(near) * a as f32).to_i32();
    }
    (a >= 8).then_some(a as u8)
}

/// Colours at the top and at the bottom: smoke is lit from above. Additive ones are multiplied by alpha.
fn shades(colour: u32, additive: bool) -> [u32; 2] {
    let [b, g, r_, a] = colour.to_le_bytes();
    let factor = if additive {
        (r(f32::from(a)) * 0.003_921_569f32).s()
    } else {
        1.0
    };
    [1.0f32, 0.5].map(|half| {
        let cut = |c: u8| (r(f32::from(c)) * factor * half).to_i32() as u8;
        u32::from_le_bytes([cut(b), cut(g), cut(r_), a])
    })
}

/// Draws the particles of a view; `materials` by slot.
pub fn draw(frame: &mut Frame<'_>, view: &View, effects: &EffectsDraw, materials: &[Option<Material>]) {
    let projector = Projector::new(view);
    let mut buckets = [Sorted::new(), Sorted::new()];
    let mut shown = 0;
    for group in visible_groups(effects, view, &projector) {
        let first = effects.particles.partition_point(|p| p.group < group);
        for p in effects.particles[first..].iter().take_while(|p| p.group == group) {
            if shown >= PARTICLES {
                break;
            }
            let at = projector.to_view(p.position);
            let [b, g, red, a] = p.colour.to_le_bytes();
            let Some(a) = alpha(a, p.size, at.z, p.fade_distance, &projector) else {
                continue;
            };
            shown += 1;
            let particle = Shown {
                square: projector.square(at, p.size),
                colour: u32::from_le_bytes([b, g, red, a]),
                slot: p.slot,
            };
            buckets[usize::from(!p.additive)].insert(at.z, particle);
        }
    }
    for (bucket, additive) in buckets.into_iter().zip([true, false]) {
        let state = if additive {
            State::OPAQUE.add()
        } else {
            State::OPAQUE.alpha()
        };
        let mut run: (u8, Vec<ScreenVertex>) = (u8::MAX, Vec::new());
        let flush = |frame: &mut Frame<'_>, slot: u8, corners: &mut Vec<ScreenVertex>| {
            if let Some(material) = materials.get(usize::from(slot)).copied().flatten() {
                screen_quads(frame, corners, state, material);
            }
            corners.clear();
        };
        for particle in bucket.far_first() {
            if particle.slot != run.0 {
                flush(frame, run.0, &mut run.1);
                run.0 = particle.slot;
            }
            if let Some(square) = particle.square {
                let [upper, lower] = shades(particle.colour, additive);
                run.1.extend(square.corners(upper, lower));
            }
        }
        flush(frame, run.0, &mut run.1);
    }
}
