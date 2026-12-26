//! Particles, skid marks, sparks, snow, leaves and screen effects (`effects.md`). Keeper: sim-effects.

use super::ids::CarId;
use crate::track::ground::{Ground, GroundCache};
use fr3_base::mem::{Cell16, Diff, Error, Field, Id, Kind, Loader};
use fr3_base::{Vec3, Vec4, original};

/// Effect definition (table 0x899330), from the .PSE files.
pub use fr3_formats::data::effects::Effect as EffectDef;

macro_rules! kinds {
    ($($(#[$m:meta])* $name:ident $label:literal, $id:ident;)*) => {$(
        #[doc = concat!("Kind of [`", stringify!($id), "`].")]
        #[derive(Debug)]
        pub enum $name {}
        impl Kind for $name {
            const NAME: &'static str = $label;
        }
        $(#[$m])*
        pub type $id = Id<$name>;
    )*};
}
kinds! {
    /// A particle: its place in the pool of 1500.
    ParticleKind "particle", ParticleId;
    /// An emitter: index into [`Particles::emitters`].
    EmitterKind "emitter", EmitterId;
    /// An emitter group: index into [`Particles::groups`].
    GroupKind "emitter group", GroupId;
    /// A skid strip: 0..800.
    StripKind "skid strip", StripId;
}

/// Size of the particle pool.
pub const PARTICLES: usize = 1500;
/// Number of skid strips.
pub const STRIPS: usize = 800;
/// Emitters of a wheel in [`WheelEffects::emitters`].
#[allow(missing_docs)]
pub mod wheel_emitter {
    pub const GRASS: usize = 0;
    pub const SAND: usize = 1;
    pub const SAND_LOW: usize = 2;
    pub const MUD: usize = 3;
    pub const MUD_LOW: usize = 4;
    pub const STREAM: usize = 5;
    pub const RUBBER: usize = 6;
    pub const SNOW: usize = 7;
    pub const SNOW_LOW: usize = 8;
}

original! {
    /// Effects of one wheel, 0x3c bytes behind car +0x280.
    pub struct WheelEffects: 0x3c {
        /// 0 none, 1 black mark, 2 dent.
        0x00 skid: i32,
        0x04 skid_timer: f32,
        /// Smoke amount 0..=1.
        0x08 smoke: f32,
        0x0c strip: Option<StripId>,
        /// Cache of its ground query.
        0x10 ground: GroundCache = |m, at| Ok(ground_cache(m, m.ptr(at + 0x10)?)),
        0x14 group: Option<GroupId>,
        /// Indexed by [`wheel_emitter`].
        0x18 emitters: [Option<EmitterId>; 9],
    }

    /// Switch of the speed streaks of a player's view (0x8f7070, `modes-special.md` 1.5). The rules write it: [`crate::modes::slipstream`].
    pub struct StreakView: 0xc {
        0x0 on: i32,
        /// ARGB.
        0x4 colour: u32,
        /// 0.1..=1.
        0x8 strength: f32,
    }

    /// Emitter, 0xb0 bytes.
    pub struct Emitter: 0xb0 {
        0x00 on: i32,
        /// Index of the effect * 2 + 1.
        0x04 effect: i32,
        0x08 position: Vec3,
        0x18 previous: Vec3,
        /// Unit direction.
        0x28 direction: Vec3,
        0x38 speed: f32,
        0x3c timer: f32,
        0x40 spread: f32,
        0x44 rate: f32,
        0x48 life: [f32; 3],
        0x54 start_size: [f32; 3],
        0x60 end_size: [f32; 3],
        0x6c start_colour: [u32; 3],
        0x78 end_colour: [u32; 3],
        0x84 slot: u8,
        /// Number of sizes, colours, lives.
        0x88 counts: [i32; 3],
        /// Next entry of each list.
        0x94 next: [i32; 3],
        0xa0 has_previous: i32,
        0xa8 curves: [u8; 4],
        0xac group: Option<GroupId>,
    }

    /// Particle, 0x50 bytes.
    pub struct Particle: 0x50 {
        0x00 position: Vec3,
        0x10 velocity: Vec3,
        0x20 start_colour: u32,
        0x24 end_colour: u32,
        /// The emitter it came from: its sizes are read from there.
        0x28 emitter: Option<EmitterId> = |m, at| Ok(m.id_of(m.ptr(at + 0x28)?)),
        0x2c slot: u8,
        0x2d size_index: u8,
        /// Draw bucket.
        0x2e bucket: u8,
        /// Age as a share of the life.
        0x30 t: f32,
        0x34 life_left: f32,
        0x38 life: f32,
        0x3c birth_height: f32,
        0x40 size: f32,
        0x44 roll: f32,
        0x48 curves: [u8; 4],
    }

    /// A group of emitters and the particles that they made, 0x30 bytes.
    pub struct EmitterGroup: 0x30 {
        /// Newest first.
        0x04 particles: Vec<Option<ParticleId>> = |m, at| {
            let (mut v, mut p) = (Vec::new(), m.ptr(at + 4)?);
            while p != 0 {
                v.push(m.id_of(p));
                p = m.ptr(p + 0x4c)?;
            }
            Ok(v)
        },
        /// Bounding sphere.
        0x08 centre: Vec3,
        0x18 radius: f32,
        /// Its emitters in a row.
        0x20 emitters: Vec<Option<EmitterId>> = |m, at| {
            let first = m.ptr(at)?;
            Ok((0..m.get::<u32>(at + 0x20)?).map(|i| m.id_of(first + i * 0xb0)).collect())
        },
    }

    /// Skid strip, 0x58 bytes (0x89f4c0).
    pub struct SkidStrip: 0x58 {
        /// Bounding sphere x, y, z.
        0x00 centre: Vec3,
        0x10 box_min: Vec3,
        0x1c box_max: Vec3,
        0x28 radius: f32,
        /// Number of points: 2 a pair.
        0x30 points: i32,
        /// 1 black, 2 dent.
        0x34 kind: i32,
        0x4c first_vertex: i32,
        0x54 colour: u32,
    }

    /// Spark, 0x40 bytes.
    pub struct Spark: 0x40 {
        0x00 position: Vec3,
        0x10 velocity: Vec3,
        0x20 tail: Vec3,
        0x30 alive: i32,
        0x34 ground: f32,
        0x38 age: f32,
        /// Drawn once at program start.
        0x3c brightness: f32,
    }

    /// Ring of 600 sparks (0x590668).
    pub struct Sparks: 0x18 {
        0x00 sparks: Vec<Spark> = |m, at| m.array(m.ptr(at)?, 600),
        0x08 accumulator: f32,
        0x10 written: i32,
        0x14 allowed: i32,
    }

    /// A light, 0x5c bytes: of the track, of one of its areas, or on a car.
    pub struct Light: 0x5c {
        0x00 position: Vec3,
        /// `w` = strength of the highlight.
        0x10 direction: Vec4,
        /// `w` = strength of the shadow.
        0x30 diffuse: Vec4,
        0x40 ambient: Vec4,
    }

    /// Light on a car (view car slot 0x8f4680 + 0x13c * i, `render-cars.md` 6).
    pub struct CarLight: 0x13c {
        /// Where the blending began.
        0x00c from: Light,
        /// Where it goes to.
        0x068 to: Light,
        /// The mix.
        0x0c4 mix: Light,
        /// The light of the area that the car is in.
        0x120 area_light: Option<Box<Light>> = |m, at| Ok(m.get(at + 0x120).unwrap_or_default()),
        /// Falls from 1 to 0 while the light changes.
        0x12c left: f32,
        ;
        /// Index of the area. An image does not tell it: [`crate::effects::light::attach`].
        area: Option<usize> = None,
        /// Where the car was drawn last (render object +0x40): there the light is looked up.
        place: Vec3 = Vec3::ZERO,
    }

    /// Snow flake, 0x2c bytes.
    pub struct Flake: 0x2c {
        0x00 position: Vec3,
        0x10 velocity: Vec3,
        0x20 floor: f32,
        0x24 age: f32,
        0x28 top_alpha: f32,
    }

    /// The snow of one player (0x89b240).
    pub struct Snow: 0x2c {
        0x00 flakes: Vec<Flake> = |m, at| m.array(m.ptr(at)?, 600),
        /// Camera movement of the last tick * 45.
        0x04 camera_velocity: Vec3,
        /// Flakes in use: density * 600.
        0x18 count: i32,
        0x1c previous_camera: Vec3,
    }

    /// Leaf of a box, 0x40 bytes.
    pub struct Leaf: 0x40 {
        0x00 position: Vec3,
        0x10 velocity: Vec3,
        /// It has moved since the box was filled; only then it is drawn.
        0x30 alive: i32,
        0x38 age: f32,
    }

    /// Leaf that a wheel has thrown up, 0x40 bytes.
    pub struct ThrownLeaf: 0x40 {
        0x00 position: Vec3,
        0x20 velocity: Vec3,
        0x30 alive: i32,
        0x38 age: f32,
    }

    /// Leaves thrown up by wheels (0x89b2c0).
    pub struct ThrownLeaves: 0x30 {
        0x00 leaves: Vec<ThrownLeaf> = |m, at| m.array(m.ptr(at)?, 128),
        /// Turns the leaves.
        0x04 time: f32,
        0x08 index_time: f32,
        0x20 live: i32,
        /// Where the next handful goes.
        0x28 index: i32,
    }

    /// Box of falling leaves, 0x80 bytes (0x89b2f0).
    pub struct LeafBox: 0x80 {
        0x10 centre: Vec3,
        /// Forward, up and right in world directions, as long as the box reaches from its origin.
        0x20 axes: [Cell16; 3],
        0x50 leaves: Vec<Leaf> = |m, at| m.array(m.ptr(at + 0x50)?, 128),
        0x54 time: f32,
        0x58 time2: f32,
        0x64 near: i32,
    }
}

/// All effect pools.
#[derive(Clone, Debug)]
pub struct Effects {
    /// The definitions (0x899330), by index.
    pub defs: Vec<EffectDef>,
    /// Particle system.
    pub particles: Particles,
    /// The strips (0x89f4c0).
    pub strips: Vec<SkidStrip>,
    /// Vertices of the strips, 16 each (0x7ba550): position, ARGB, u, v.
    pub strip_vertices: Vec<StripVertex>,
    /// Next strip to be used (0x8b09a4).
    pub next_strip: i32,
    /// Sparks.
    pub sparks: Sparks,
    /// Per player.
    pub snow: Vec<Snow>,
    /// Leaves from wheels.
    pub thrown: ThrownLeaves,
    /// Falling leaves.
    pub leaf_boxes: Vec<LeafBox>,
    /// Light of the track (0x894dd8, 0x894ddc, 0x894dfc).
    pub sun: Sun,
    /// Areas of the track with a light of their own. Not read from an image.
    pub light_areas: Vec<LightArea>,
    /// Average colour of each track texture, ARGB. Not read from an image.
    pub texture_colours: Vec<u32>,
    /// Light on each car.
    pub car_lights: Vec<CarLight>,
    /// Light on the ghosts, in the order of [`World::ghosts`](super::World::ghosts).
    pub ghost_lights: Vec<CarLight>,
    /// Phase of the boost blur (0x594b70).
    pub blur_phase: f32,
    /// Speed streaks: fade direction, scroll, fade of 42 wedges (0x872d90, 0x872e38, 0x872ee0).
    pub streaks: [Streak; 42],
    /// Speed streaks of the two players' views: on, colour, strength (0x8f7070).
    pub streak_views: [StreakView; 2],
    /// Share of particle births that are kept: 1, or 0.5 with two players (0x58fef0).
    pub share: f32,
    /// Births since the last kept one (0x89c470).
    pub share_counter: f32,
    /// The program was started with `no_particles`: none are made (0x58feec is 0).
    pub no_particles: bool,
}

original! {
    /// Vertex of a skid strip.
    pub struct StripVertex: 0x18 {
        0x00 position: Vec3,
        0x0c colour: u32,
        0x10 uv: [f32; 2],
    }
}

original! {
    /// The light of a track as the exe keeps it, at absolute addresses.
    pub struct Sun: 0x89_4e10 {
        /// ARGB.
        0x89_4dd8 ambient: u32,
        /// ARGB; A = strength of the shadows.
        0x89_4ddc diffuse: u32,
        /// `w` = strength of the highlight.
        0x89_4dfc direction: Vec4,
    }
}

/// Part of a track with a light of its own: a tunnel, the shade of trees.
#[derive(Clone, Debug)]
pub struct LightArea {
    /// Its light.
    pub light: Light,
    /// Triangles: x and z of three corners.
    pub triangles: Vec<[f32; 6]>,
}

/// The 0x38 bytes of a ground query cache; zero when the image does not hold them.
fn ground_cache(m: &Loader, at: u32) -> GroundCache {
    m.note(at, 0x38);
    let read = || {
        Ok::<_, Error>(GroundCache {
            ground: Ground {
                height: m.get(at + 0x24)?,
                normal: m.get(at + 0x28)?,
                triangle: None,
            },
            x: m.get(at + 0x1c)?,
            z: m.get(at + 0x20)?,
        })
    };
    read().unwrap_or_default()
}

/// One wedge of the speed streaks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Streak {
    /// The fade rises.
    pub rising: i32,
    /// 0..=1.
    pub fade: f32,
    /// 0..=1.
    pub scroll: f32,
}

/// The particle system (`effects.md` 3).
#[derive(Clone, Debug)]
pub struct Particles {
    /// The pool of 1500 (0x590688).
    pub pool: Vec<Particle>,
    /// Free particles, the next one to be used **last** (list 0x89c4a4).
    pub free: Vec<ParticleId>,
    /// Emitters of all groups.
    pub emitters: Vec<Emitter>,
    /// The groups; [`Particles::order`] is their list.
    pub groups: Vec<EmitterGroup>,
    /// Update order: newest group first (0x590684).
    pub order: Vec<GroupId>,
}

impl Particles {
    /// Registers groups, emitters and particles. Must run before the cars are read.
    pub fn register(m: &mut Loader) -> Result<Vec<u32>, Error> {
        let mut groups = Vec::new();
        let mut emitters = 0;
        let mut g = m.ptr(0x59_0684)?;
        while g != 0 {
            m.register(g, GroupId::new(groups.len()));
            let first = m.ptr(g)?;
            for i in 0..m.get::<u32>(g + 0x20)? {
                m.register(first + i * 0xb0, EmitterId::new(emitters));
                emitters += 1;
            }
            groups.push(g);
            g = m.ptr(g + 0x2c)?;
        }
        let pool = m.ptr(0x59_0688)?;
        for i in 0..PARTICLES {
            m.register(pool + i as u32 * 0x50, ParticleId::new(i));
        }
        for i in 0..STRIPS {
            m.register(0x89_f4c0 + i as u32 * 0x58, StripId::new(i));
        }
        Ok(groups)
    }

    /// Reads the system; `groups` comes from [`Particles::register`].
    pub fn load(m: &Loader, groups: &[u32]) -> Result<Self, Error> {
        let base = m.ptr(0x59_0688)?;
        let pool = m.array(base, PARTICLES)?;
        let mut free = Vec::new();
        let mut p = m.ptr(0x89_c4a4)?;
        while let Some(id) = m.id_of::<ParticleKind>(p) {
            free.push(id);
            p = m.ptr(p + 0x4c)?;
        }
        free.reverse();
        let mut emitters = Vec::new();
        for &g in groups {
            emitters.extend(m.array::<Emitter>(m.ptr(g)?, m.get::<u32>(g + 0x20)? as usize)?);
        }
        Ok(Self {
            pool,
            free,
            emitters,
            groups: groups.iter().map(|&g| m.get(g)).collect::<Result<_, _>>()?,
            order: (0..groups.len()).map(GroupId::new).collect(),
        })
    }
}

impl Field for Particles {
    fn zero() -> Self {
        Self {
            pool: vec![Particle::zero(); PARTICLES],
            free: vec![],
            emitters: vec![],
            groups: vec![],
            order: vec![],
        }
    }
    fn diff(&self, o: &Self, d: &mut Diff) {
        let ids = |v: &Self| v.free.iter().copied().map(Some).collect::<Vec<_>>();
        d.field("groups", &self.groups, &o.groups);
        d.field("emitters", &self.emitters, &o.emitters);
        d.field("free", &ids(self), &ids(o));
        d.field("pool", &self.pool, &o.pool);
    }
}

impl Effects {
    /// Reads all pools; `groups` comes from [`Particles::register`].
    pub fn load(m: &Loader, groups: &[u32]) -> Result<Self, Error> {
        let mut streaks = [Streak::default(); 42];
        for (i, s) in streaks.iter_mut().enumerate() {
            let o = 4 * i as u32;
            *s = Streak {
                rising: m.get(0x87_2d90 + o)?,
                scroll: m.get(0x87_2e38 + o)?,
                fade: m.get(0x87_2ee0 + o)?,
            };
        }
        let mut car_lights = Vec::new();
        let mut ghost_lights = Vec::new();
        // the number of the drawn cars, ghosts included; an image may do without it
        let drawn = m.get::<u32>(0x8f_6e5c).unwrap_or_default();
        // places behind the last one can still name the cars of the race before
        for i in 0..if drawn == 0 { 6 } else { drawn.min(6) } {
            let slot = 0x8f_4680 + 0x13c * i;
            let car: Option<CarId> = m.id_of(m.ptr(slot + 8)?);
            if let Some(car) = car {
                if car_lights.len() <= car.i() {
                    car_lights.resize_with(car.i() + 1, CarLight::zero);
                }
                car_lights[car.i()] = m.get(slot)?;
            } else if i < drawn {
                ghost_lights.push(m.get(slot)?);
            }
        }
        let mut snow = Vec::new();
        for i in 0..2 {
            snow.push(m.get(m.ptr(0x89_b240 + 4 * i)?)?);
        }
        Ok(Self {
            defs: m.array(0x89_9330, m.get::<u32>(0x59_0648)? as usize)?,
            particles: Particles::load(m, groups)?,
            strips: m.array(0x89_f4c0, STRIPS)?,
            strip_vertices: m.array(0x7b_a550, STRIPS * 16)?,
            next_strip: m.get(0x8b_09a4)?,
            sparks: m.get(m.ptr(0x59_0668)?)?,
            snow,
            thrown: m.get(0x89_b2c0)?,
            leaf_boxes: m.array(0x89_b2f0, m.get::<u32>(0x59_0680)? as usize)?,
            sun: m.get(0).unwrap_or_else(|_| Sun::zero()),
            light_areas: vec![],
            texture_colours: vec![],
            car_lights,
            ghost_lights,
            blur_phase: m.get(0x59_4b70)?,
            streaks,
            streak_views: m.get(0x8f_7070)?,
            share: m.get(0x58_fef0)?,
            share_counter: m.get(0x89_c470)?,
            no_particles: false,
        })
    }
}

impl Field for Effects {
    fn zero() -> Self {
        Self {
            defs: vec![],
            particles: Field::zero(),
            strips: vec![Field::zero(); STRIPS],
            strip_vertices: vec![Field::zero(); STRIPS * 16],
            next_strip: 0,
            sparks: Sparks {
                sparks: vec![Field::zero(); 600],
                ..Field::zero()
            },
            snow: vec![],
            thrown: ThrownLeaves {
                leaves: vec![Field::zero(); 128],
                ..Field::zero()
            },
            leaf_boxes: vec![],
            sun: Sun::zero(),
            light_areas: vec![],
            texture_colours: vec![],
            car_lights: vec![],
            ghost_lights: vec![],
            blur_phase: 0.0,
            streaks: [Streak::default(); 42],
            streak_views: Field::zero(),
            share: 1.0,
            share_counter: 0.0,
            no_particles: false,
        }
    }
    fn diff(&self, o: &Self, d: &mut Diff) {
        d.field("particles", &self.particles, &o.particles);
        d.field("strips", &self.strips, &o.strips);
        d.field("strip_vertices", &self.strip_vertices, &o.strip_vertices);
        d.field("next_strip", &self.next_strip, &o.next_strip);
        d.field("sparks", &self.sparks, &o.sparks);
        d.field("snow", &self.snow, &o.snow);
        d.field("thrown", &self.thrown, &o.thrown);
        d.field("leaf_boxes", &self.leaf_boxes, &o.leaf_boxes);
        d.field("car_lights", &self.car_lights, &o.car_lights);
        d.field("ghost_lights", &self.ghost_lights, &o.ghost_lights);
        d.field("streak_views", &self.streak_views, &o.streak_views);
        d.field("blur_phase", &self.blur_phase, &o.blur_phase);
        d.field("share_counter", &self.share_counter, &o.share_counter);
        for (a, b) in self.streaks.iter().zip(&o.streaks) {
            d.field("streak", &[a.fade, a.scroll], &[b.fade, b.scroll]);
            d.field("streak_rising", &a.rising, &b.rising);
        }
    }
}
