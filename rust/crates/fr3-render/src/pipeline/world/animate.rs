//! What moves on a track (0x464260, 0x464910, 0x462cc0): texture coordinates, frame textures, objects on paths,
//! skeletons.

use std::sync::Arc;

use fr3_base::num::{Real, r, sin_cos};

use super::Scenery;
use super::grid::Grid;
use crate::pipeline::math::M4;
use crate::pipeline::model::ModelSet;
use crate::pipeline::object::{Object, Scene, UV_IDENTITY};

/// A texture transform by name (0x45e1e0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// Falls fast.
    Waterfall,
    /// Flows.
    Water,
    /// Jumps by quarters.
    ArrowsLeft,
    /// Turns about the middle.
    Rotor,
    /// Swings.
    Surf,
    /// Rolls in.
    Waves,
    /// Rolls in slowly.
    Waves2,
}

impl Motion {
    /// By its name in the file of a track.
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            "WATERFALL" => Self::Waterfall,
            "WATER" => Self::Water,
            "ARROWSLEFT" => Self::ArrowsLeft,
            "ROTOR" => Self::Rotor,
            "SURF" => Self::Surf,
            "WAVES" => Self::Waves,
            "WAVES2" => Self::Waves2,
            _ => return None,
        })
    }

    /// The rows of the matrix for a phase: u' = row 0 * (u, v, 1), v' = row 1 * (u, v, 1).
    pub fn rows(self, phase: f32) -> [[f32; 4]; 2] {
        let turn = r(phase) * 2.0 * std::f32::consts::PI;
        let shift = |u: f32, v: f32| [[1.0, 0.0, u, 0.0], [0.0, 1.0, v, 0.0]];
        match self {
            Self::Waterfall | Self::Water | Self::Waves | Self::Waves2 => shift(0.0, phase),
            Self::ArrowsLeft => shift(((r(phase) * 4.0).to_i32() as f32) * 0.25, 0.0),
            Self::Surf => shift(0.0, -(turn.sin() * Real::new(0.075) + Real::new(0.075)).s()),
            Self::Rotor => {
                let (s, c) = sin_cos(turn.s());
                // moved by half a picture, turned and moved back
                let about = |a: f32, b: f32| (r((r(b) * -0.5 + (r(a) * -0.5).s()).s()) + 0.5).s();
                [[c, s, about(c, s), 0.0], [-s, c, about(-s, c), 0.0]]
            }
        }
    }

    /// The phase after a step.
    pub fn step(self, phase: f32, dt: f32) -> f32 {
        let (forward, speed) = match self {
            Self::Waterfall => (false, 0.6),
            Self::Water => (false, 0.3),
            Self::ArrowsLeft => (true, 1.0),
            Self::Rotor => (true, 5.0),
            Self::Surf => (true, 0.166_666_67),
            Self::Waves => (false, 0.325),
            Self::Waves2 => (false, 0.055),
        };
        let way = (r(dt) * speed).s();
        let mut p = if forward { r(phase) + way } else { r(phase) - way }.s();
        match self {
            Self::ArrowsLeft | Self::Rotor => {
                while p > 1.0 {
                    p = (r(p) - 1.0).s();
                }
            }
            _ => {
                while p < -1.0 {
                    p = (r(p) + 1.0).s();
                }
            }
        }
        p
    }
}

/// A texture that shows one picture after another.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameTexture {
    /// Number of `ANIMATED<n>`.
    pub texture: usize,
    /// Numbers of its frames; a gap in the names keeps the frame before.
    pub frames: Vec<Option<usize>>,
    /// Time of a frame, s.
    pub period: f32,
    /// Time since the last change, s.
    pub timer: f32,
    /// Present place in `frames`.
    pub index: usize,
    /// Present picture.
    pub shown: usize,
}

impl FrameTexture {
    /// Moves on by a time (0x462cc0).
    pub fn step(&mut self, dt: f32) {
        let time = r(dt) + self.timer;
        self.timer = time.s();
        if r(self.period) > time {
            return;
        }
        while self.period <= self.timer {
            self.timer = (r(self.timer) - self.period).s();
        }
        self.index += 1;
        if self.index >= self.frames.len() {
            self.index = 0;
        }
        if let Some(Some(frame)) = self.frames.get(self.index) {
            self.shown = *frame;
        }
    }
}

/// An object on a path (runtime record at 0x894d10).
#[derive(Clone, Debug)]
pub struct Mover {
    /// The object; its pose is the present one.
    pub object: Object,
    path: usize,
    /// Time on the path, s.
    pub time: f32,
    length: f32,
    /// Time of its skeleton, s, and the length of that animation.
    pub skeleton: [f32; 2],
    /// What it is, for its sound: index of `fr3_formats::data::names::ANIMATED_OBJECTS` (+0x00).
    pub kind: i32,
    /// Runs all the time; others wait for a camera in their box.
    pub endless: bool,
    /// Under way.
    pub playing: bool,
    /// The camera was in the box: it must leave before the object starts again.
    pub inside: bool,
}

impl Mover {
    /// It is shown.
    pub fn visible(&self) -> bool {
        self.endless || self.playing
    }
}

/// The state of everything that moves.
#[derive(Clone, Debug, Default)]
pub struct Animations {
    /// For each name of the track's texture transforms its motion and phase, with the matrix of the last step.
    pub motions: Vec<Option<(Motion, f32)>>,
    rows: Vec<[[f32; 4]; 2]>,
    /// Frame textures.
    pub frames: Vec<FrameTexture>,
    /// Objects on paths, in file order.
    pub movers: Vec<Mover>,
    /// Skeletons of placed objects: shape, time, length.
    pub skeletons: Vec<(usize, f32, f32)>,
    palettes: Vec<Option<Arc<[M4]>>>,
    /// Keeps the state that a tool has set; only the start boxes work.
    pub frozen: bool,
}

/// Seconds between the frames of `ANIMATED1`...
const PERIODS: [f32; 9] = [0.25, 0.125, 0.375, 0.1, 0.06, 0.06, 0.06, 3.0, 0.1875];

impl Animations {
    /// The state at the start of a race. Skeletons among the scenery are numbered.
    pub fn new(scene: &Arc<Scene>, movers: Option<usize>, grid: &mut Grid, always: &mut [Scenery]) -> Self {
        let set = &scene.set;
        let mut skeletons = Vec::new();
        for scenery in grid.scenery_mut().chain(always) {
            let shape = scenery.object.shape;
            if !set.shapes[shape].joints.is_empty() {
                scenery.skeleton = Some(skeletons.len());
                skeletons.push((shape, 0.0, set.shapes[shape].joint_length(&set.animations)));
            }
        }
        let motions: Vec<_> = set
            .transforms
            .iter()
            .map(|name| Motion::of(name).map(|m| (m, 0.0)))
            .collect();
        let mut state = Self {
            rows: vec![UV_IDENTITY; motions.len()],
            motions,
            frames: (1..=16).filter_map(|n| frame_texture(set, n)).collect(),
            movers: movers.map(|m| read_movers(scene, m)).unwrap_or_default(),
            palettes: vec![None; skeletons.len()],
            skeletons,
            frozen: false,
        };
        state.pose_skeletons(set);
        state
    }

    /// The same race is made again (0x461920). Only the frame textures count their time anew (0x462cc0), and they keep the picture that they show; everything else
    /// goes on.
    pub fn restart(&mut self) {
        for frame in &mut self.frames {
            (frame.timer, frame.index) = (0.0, 0);
        }
    }

    /// Takes the state of `old`, which moves the same track with models on another device.
    pub fn go_on_from(&mut self, old: &Self) {
        let mut state = old.clone();
        for (mover, new) in state.movers.iter_mut().zip(&self.movers) {
            mover.object.scene = new.object.scene.clone();
        }
        *self = state;
    }

    fn pose_skeletons(&mut self, set: &ModelSet) {
        for ((shape, time, _), palette) in self.skeletons.iter().zip(&mut self.palettes) {
            *palette = Object::skeleton(set, *shape, *time);
        }
    }

    /// One drawn frame, then the start boxes. `dt` is 0 for a frame that shows no new step. The matrices of the texture
    /// transforms are made before their phases move, so such a frame shows the phase that the step before has left.
    pub fn advance(&mut self, dt: f32, camera: [f32; 3], set: &ModelSet) {
        if !self.frozen {
            for (motion, rows) in self.motions.iter_mut().zip(&mut self.rows) {
                if let Some((motion, phase)) = motion {
                    *rows = motion.rows(*phase);
                    *phase = motion.step(*phase, dt);
                }
            }
            for mover in self.movers.iter_mut().filter(|_| dt != 0.0) {
                step_mover(mover, dt, set);
            }
            self.frames.iter_mut().for_each(|f| f.step(dt));
            if dt != 0.0 {
                for (_, time, length) in &mut self.skeletons {
                    *time = (r(*time) + dt).s();
                    while *length > 0.0 && *length <= *time {
                        *time = (r(*time) - *length).s();
                    }
                }
                self.pose_skeletons(set);
            }
        }
        for mover in self.movers.iter_mut().filter(|m| !m.endless) {
            let area = set.paths[mover.path].trigger.and_then(|a| set.areas.get(a));
            let inside = area.is_some_and(|a| a.iter().any(|t| in_triangle(t, [camera[0], camera[2]])));
            if inside && !mover.inside && !mover.playing {
                mover.playing = true;
                mover.time = 0.0;
            }
            mover.inside = inside;
        }
    }

    /// Sets poses and matrices from times and phases that were written from outside. `phases` are those before the step
    /// that is on the screen.
    pub fn pose(&mut self, set: &ModelSet) {
        for (motion, rows) in self.motions.iter().zip(&mut self.rows) {
            if let Some((motion, phase)) = motion {
                *rows = motion.rows(*phase);
            }
        }
        for mover in &mut self.movers {
            pose_mover(mover, set);
        }
        self.pose_skeletons(set);
    }

    /// Sets the matrix of a texture transform until the next step.
    pub fn set_rows(&mut self, transform: usize, rows: [[f32; 4]; 2]) {
        if let Some(cell) = self.rows.get_mut(transform) {
            *cell = rows;
        }
    }

    /// Hands textures and transforms to the scene.
    pub fn apply(&self, scene: &mut Arc<Scene>) {
        let mut textures = scene.textures.to_vec();
        for frame in &self.frames {
            textures[frame.texture] = frame.shown;
        }
        let scene = Arc::make_mut(scene);
        scene.textures = textures.into();
        scene.transforms = self.rows.clone().into();
    }

    /// The matrices of a numbered skeleton.
    pub fn palette(&self, skeleton: Option<usize>) -> Option<Arc<[M4]>> {
        self.palettes.get(skeleton?)?.clone()
    }

    /// The moving objects that are shown.
    pub fn objects<'a>(&'a self, scene: &'a Arc<Scene>) -> impl Iterator<Item = Object> + 'a {
        self.movers.iter().filter(|m| m.visible()).map(|m| Object {
            scene: scene.clone(),
            ..m.object.clone()
        })
    }
}

/// 0x462cc0
fn frame_texture(set: &ModelSet, n: usize) -> Option<FrameTexture> {
    let find = |name: &str| set.textures.iter().position(|t| t.name == name);
    let texture = find(&format!("ANIMATED{n}"))?;
    let mut frames: Vec<_> = (1..=32).map(|k| find(&format!("ANIMATED{n}_{k}"))).collect();
    while frames.last().is_some_and(Option::is_none) {
        frames.pop();
    }
    Some(FrameTexture {
        texture,
        frames,
        period: PERIODS.get(n - 1).copied().unwrap_or(0.25),
        timer: 0.0,
        index: 0,
        shown: texture,
    })
}

/// 0x45de00: the kind of an object by the name of its shape. A helicopter and a boat may have more letters behind.
fn kind(name: &str) -> i32 {
    match name {
        "C_CXXX" => 1,
        "F_XV" => 2,
        _ if name.starts_with("HELICOPTER") => 3,
        "AIRBOAT" => 4,
        "LIGHTAIRCRAFT" => 5,
        _ if name.starts_with("BOAT") => 6,
        "MONORAIL_TRAIN_II" => 7,
        "BA_ANI_JET" => 8,
        "TRAIN" => 9,
        "JAPCOUPEII" | "BLUECOMPACTII" | "JAPYELLOWCARII" | "BLUECOMPACT" => 10,
        "YELLOWSEDAN" | "CAR_I" => 11,
        "JAPTRUCKBIG11" | "JAPTRUCKBIG" | "TRUCKI" => 12,
        "JAPTRUCK" | "TRUCKII" => 13,
        "HIGHAIRPLANE" => 14,
        "SCOOTYBAN" => 15,
        "CARH" | "CARJ" | "CARE" | "CARD" | "CARC" | "CARA" => 16,
        _ => 0,
    }
}

fn read_movers(scene: &Arc<Scene>, movers: usize) -> Vec<Mover> {
    let set = &scene.set;
    set.shapes[movers]
        .references
        .iter()
        .filter_map(|&[name, path]| {
            let name = set.cameras.get(name as usize)?;
            let shape = set.shape(name)?;
            let path = path as usize;
            let data = set.paths.get(path)?;
            let mut mover = Mover {
                object: Object::new(scene, shape, M4::IDENTITY),
                path,
                time: 0.0,
                length: data.length(&set.animations),
                skeleton: [0.0, set.shapes[shape].joint_length(&set.animations)],
                kind: kind(name),
                endless: data.trigger.is_none(),
                playing: data.trigger.is_none(),
                inside: false,
            };
            pose_mover(&mut mover, set);
            Some(mover)
        })
        .collect()
}

fn pose_mover(mover: &mut Mover, set: &ModelSet) {
    mover.object.matrix = set.paths[mover.path].pose(&set.animations, mover.time);
    mover.object.palette = Object::skeleton(set, mover.object.shape, mover.skeleton[0]);
}

fn step_mover(mover: &mut Mover, dt: f32, set: &ModelSet) {
    if !mover.visible() {
        return;
    }
    mover.time = (r(mover.time) + dt).s();
    if mover.length < mover.time {
        if !mover.endless {
            mover.playing = false;
            mover.time = 0.0;
        } else if mover.length < 0.01 {
            mover.time = 0.0;
        } else {
            while mover.length < mover.time {
                mover.time = (r(mover.time) - mover.length).s();
            }
        }
    }
    let [time, length] = &mut mover.skeleton;
    if *length > 0.0 {
        *time = (r(*time) + dt).s();
        while *length < *time {
            *time = (r(*time) - *length).s();
        }
    }
    pose_mover(mover, set);
}

/// Whether a point on the ground lies in a triangle, its edges included (0x436bd0).
fn in_triangle(t: &[[f32; 2]; 3], p: [f32; 2]) -> bool {
    let side = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let sides = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
    sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0)
}
