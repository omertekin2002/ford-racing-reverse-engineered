//! The race as the renderer sees it after a tick (`render-world.md`, `render-cars.md`, `effects.md`).
//!
//! `fr3-sim` fills a [`RaceDraw`] after every tick. Between two ticks `fr3-play` draws the newer one with the matrices of
//! cars and cameras interpolated by the plugin's rule (`addons-plugin.md` 3). Everything else jumps from tick to tick.

use fr3_base::{Mat, Vec3, Vec4};

/// A view on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Human player whose view it is.
    pub player: u8,
    /// Left, top, right, bottom as fractions of the window.
    pub rect: [f32; 4],
    /// Eye and axes.
    pub camera: Mat,
    /// Horizontal field of view at 4:3, degrees.
    pub fov: f32,
    /// The free camera films (`addons-plugin.md` 11): its horizontal angle in this view, degrees; the vertical one is `2 atan(tan(h / 2) height / width)`.
    /// The near plane remains that of `fov`, the far plane is 30000 m and the scenery radii are four times as large, at most 255.
    pub free: Option<f32>,
    /// The game's own camera while the free one films: the picture for reflections is still seen from there (P:b6d0 leaves its view alone).
    pub mirrored: Option<Mat>,
    /// Camera group (1 bonnet ... 0xf track).
    pub group: i32,
    /// Never set by the simulation: the plugin finds out from the matrices whether a view jumps (`fr3_sim::camera::between`).
    pub cut: bool,
    /// The car that the view follows.
    pub car: u8,
    /// Its own car is not drawn (bonnet cameras).
    pub hide_own_car: bool,
    /// Depth of field of the TV cameras.
    pub depth_of_field: bool,
    /// Boost blur strength 0..=1 (0 = off).
    pub boost_blur: f32,
    /// Speed streak strength 0..=1 (0 = off).
    pub streaks: f32,
}

/// Pose of a wheel and its hub (`render-cars.md` 3.1, 3.2).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelDraw {
    /// Wheel travel published by the model, m.
    pub travel: f32,
    /// Steering angle, rad.
    pub steer: f32,
    /// Camber, rad.
    pub camber: f32,
    /// Turn of the wheel, -pi..=pi.
    pub spin: f32,
    /// The blurred mesh is shown.
    pub moving: bool,
}

/// A car, or the ghost.
#[derive(Clone, Debug, PartialEq)]
pub struct CarDraw {
    /// Grid index; the ghost has the index of its owner.
    pub car: u8,
    /// It is the ghost.
    pub ghost: bool,
    /// Database index of the car.
    pub record: u16,
    /// Livery number.
    pub livery: u8,
    /// World pose.
    pub matrix: Mat,
    /// The car was placed in this tick: do not interpolate.
    pub cut: bool,
    /// FL FR RL RR.
    pub wheels: [WheelDraw; 4],
    /// Brake lights on.
    pub brake_lights: bool,
    /// Fade of the brake flare 0..=1.
    pub brake_flare: f32,
    /// Reverse gear.
    pub reverse_lights: bool,
    /// Exhaust flame mesh 1..=4, 0 none.
    pub exhaust_flame: u8,
    /// Angle of the moving spoiler, rad.
    pub spoiler: f32,
    /// Opacity per view 0..=1.
    pub opacity: [f32; 2],
    /// Height above the ground, for the shadow.
    pub height: f32,
    /// Marker over the car in a view: target of DRAFTING, partner of RELAY, other human.
    pub marker: Option<Marker>,
    /// Name of the driver of a car of another computer (control type 3 in a network race, car data +0x1b8). It hangs over the car (`multiplayer.md` 8.4).
    pub name: Option<String>,
}

/// Camera-facing marker over a car (`modes-special.md` 1.6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// `CAR_PLAYER_ICON` instead of `CAR_DRAFT_ICON`.
    pub player_icon: bool,
    /// View that shows it.
    pub view: u8,
    /// Phase of the bounce 1..=0.
    pub phase: f32,
}

/// A movable object.
#[derive(Clone, Debug, PartialEq)]
pub struct PropDraw {
    /// What it looks like.
    pub model: PropModel,
    /// World pose.
    pub matrix: Mat,
    /// It is drawn at all.
    pub visible: bool,
}

/// Model of a prop.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PropModel {
    /// Record of `<TRACK>_OBJECTS`, by its place in the file.
    Track(u32),
    /// Part of an object that comes apart: the record, and the number of the part among the shape's `FRAGMENT` children
    /// (0x465140, 0x465240).
    TrackPart(u32, u8),
    /// Shape of the cone set: `MARKER_CONE`, `LEADERCONE`.
    Cone(String),
    /// Good token.
    Token,
    /// Bad token.
    BadToken,
}

/// Blending of an effect quad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectBlend {
    /// SRCALPHA, INVSRCALPHA.
    Alpha,
    /// ONE, ONE; the colour is already multiplied by alpha.
    Add,
    /// SRCALPHA, ONE.
    AlphaAdd,
}

/// Particle in world space. The renderer sorts, projects and fades them (`effects.md` 3.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleDraw {
    /// Emitter group it belongs to, for the sorting.
    pub group: u32,
    /// Centre.
    pub position: Vec3,
    /// Half width, m.
    pub size: f32,
    /// ARGB after the colour and fade curves.
    pub colour: u32,
    /// Texture slot.
    pub slot: u8,
    /// Additive.
    pub additive: bool,
    /// Fades nearer than this distance, 0 = never.
    pub fade_distance: f32,
}

/// Bounding sphere of a group of particles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupSphere {
    /// Centre.
    pub centre: Vec3,
    /// Radius.
    pub radius: f32,
}

/// A vertex of an effect that the simulation builds itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EffectVertex {
    /// World position.
    pub position: Vec3,
    /// ARGB.
    pub colour: u32,
    /// Texture coordinates.
    pub uv: [f32; 2],
}

/// A skid strip (triangle strip). It is drawn when its cell of the track is (`effects.md` 5): first all of kind 1, then all of kind 2.
#[derive(Clone, Debug, PartialEq)]
pub struct StripDraw {
    /// 1 `TYRE_SKID`, 2 `TYRE_DENT`.
    pub kind: u8,
    /// Column and row of the cell of the track that it belongs to.
    pub cell: [i32; 2],
    /// Its box for the test against the view: smallest and largest corner.
    pub bounds: [Vec3; 2],
    /// Two vertices a pair.
    pub vertices: Vec<EffectVertex>,
}

/// A spark (`effects.md` 6); the renderer builds the quad that faces the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SparkDraw {
    /// Place in the ring: decides flicker and length.
    pub index: u16,
    /// Position.
    pub position: Vec3,
    /// Tail vector.
    pub tail: Vec3,
    /// Age, s.
    pub age: f32,
    /// Brightness.
    pub brightness: f32,
}

/// Leaves that turn with the same clock: those of a falling box, or those that wheels have thrown up.
#[derive(Clone, Debug, PartialEq)]
pub struct LeavesDraw {
    /// Turns the leaves, s.
    pub time: f32,
    /// Middle of the box: beyond 90 m from the eye, over the ground, the leaves fade until 120 m. `None`: thrown leaves, always in full.
    pub centre: Option<Vec3>,
    /// The leaves.
    pub leaves: Vec<FlakeDraw>,
}

/// The light on a car (`render-cars.md` 6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarLight {
    /// Unit vector; `w` = strength of the highlight.
    pub direction: Vec4,
    /// 0..=1; `w` = strength of the shadow.
    pub diffuse: Vec4,
    /// 0..=1.
    pub ambient: Vec4,
}

/// A snow flake or a leaf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlakeDraw {
    /// Place in its ring.
    pub index: u16,
    /// Position.
    pub position: Vec3,
    /// Alpha 0..=1.
    pub alpha: f32,
}

/// The effects of a race.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectsDraw {
    /// Groups, in the order in which `ParticleDraw::group` counts them.
    pub groups: Vec<GroupSphere>,
    /// Live particles, group by group, the newest of each group first.
    pub particles: Vec<ParticleDraw>,
    /// Skid marks, the newest first.
    pub strips: Vec<StripDraw>,
    /// Sparks.
    pub sparks: Vec<SparkDraw>,
    /// Snow per player.
    pub snow: [Vec<FlakeDraw>; 2],
    /// Leaves of the wheels, then of the falling boxes that are near a camera.
    pub leaves: Vec<LeavesDraw>,
    /// Phase of the boost blur, s.
    pub blur_phase: f32,
    /// Fade and scroll of the 42 speed streaks.
    pub streaks: Vec<[f32; 2]>,
    /// Light on each car by grid index; `None` = the light of the track.
    pub car_lights: Vec<Option<CarLight>>,
    /// The same for the ghosts: grid index of the ghost's car, and its light.
    pub ghost_lights: Vec<(u8, Option<CarLight>)>,
}

/// Everything the renderer needs of the race after a tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaceDraw {
    /// Number of the tick, counted from the start of the race.
    pub tick: u64,
    /// Length of the step for animated textures and objects: `passes * tick_dt`.
    pub animation_dt: f32,
    /// The game is paused (session +0x50): the boost blur keeps its last picture.
    pub paused: bool,
    /// One or two.
    pub views: Vec<View>,
    /// Where the camera of player 1 is while only the view of player 2 is on.
    pub first_eye: Option<Vec3>,
    /// Cars in list order, then the ghost.
    pub cars: Vec<CarDraw>,
    /// Props of the track and of the mode.
    pub props: Vec<PropDraw>,
    /// Effects.
    pub effects: EffectsDraw,
    /// RACELINE: the line on the road for each view: each pair of vertices makes a quad with the next pair (`modes-special.md` 4.1). Empty in other modes.
    pub racing_line: [Vec<[EffectVertex; 2]>; 2],
}
