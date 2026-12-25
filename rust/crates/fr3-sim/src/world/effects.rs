//! Particles, skid marks, sparks, snow, leaves and screen effects (`effects.md`). Keeper: sim-effects.

use fr3_base::mem::{Cell16, Diff, Error, Field, Id, Kind, Loader, Raw};
use fr3_base::{Vec3, original};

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
        0x10 ground: Raw,
        0x14 group: Option<GroupId>,
        /// Indexed by [`wheel_emitter`].
        0x18 emitters: [Option<EmitterId>; 9],
    }

    /// Effect definition, 0xf8 bytes (table 0x899330), from the .PSE files.
    pub struct EffectDef: 0xf8 {
        0x00 name: String = |m, at| m.string(at, 128),
        0x80 start_size: [f32; 3],
        0x8c end_size: [f32; 3],
        /// ARGB.
        0x98 start_colour: [u32; 3],
        0xa4 end_colour: [u32; 3],
        0xb0 life: [f32; 3],
        0xbc inverse_life: [f32; 3],
        0xc8 gravity: f32,
        /// Radians.
        0xcc spread: f32,
        0xd0 rate: f32,
        0xd4 fade_distance: f32,
        0xd8 inverse_fade_distance: f32,
        0xdc update_radius_squared: f32,
        0xe0 slot: i32,
        /// Number of sizes, colours, lives.
        0xe4 counts: [i32; 3],
        /// Curves of growth, colour and fade, and the origin flag.
        0xf0 curves: [u8; 4],
        0xf4 bounce: u8,
        0xf5 drag: u8,
        0xf6 z_write: u8,
        0xf7 additive: u8,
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
        0x28 emitter: Raw,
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
        ;
        /// The emitter it came from; its size pair is read from there.
        source: Option<EmitterId> = None,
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
        0x30 ground: f32,
        0x34 age: f32,
        0x38 alive: i32,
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

    /// Leaf, 0x40 bytes.
    pub struct Leaf: 0x40 {
        0x00 position: Vec3,
        0x10 age: f32,
        0x20 velocity: Vec3,
    }

    /// Leaves thrown up by wheels (0x89b2c0).
    pub struct ThrownLeaves: 0x30 {
        0x00 leaves: Vec<Leaf> = |m, at| m.array(m.ptr(at)?, 128),
        0x20 live: i32,
        0x24 index_time: f32,
        0x28 index: i32,
    }

    /// Box of falling leaves, 0x70 bytes (0x89b2f0).
    pub struct LeafBox: 0x70 {
        0x10 centre: Vec3,
        /// Half axes in world directions.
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
    /// Phase of the boost blur (0x594b70).
    pub blur_phase: f32,
    /// Speed streaks: fade direction, fade, scroll of 42 wedges (0x872d90, 0x872e38, 0x872ee0).
    pub streaks: [Streak; 42],
    /// Share of particle births that are kept: 1, or 0.5 with two players (0x58fef0).
    pub share: f32,
    /// Births since the last kept one (0x89c470).
    pub share_counter: f32,
}

original! {
    /// Vertex of a skid strip.
    pub struct StripVertex: 0x18 {
        0x00 position: Vec3,
        0x0c colour: u32,
        0x10 uv: [f32; 2],
    }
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
    /// Free particles, the next one to be used first (0x89c4a4).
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
        let mut pool: Vec<Particle> = m.array(base, PARTICLES)?;
        for p in &mut pool {
            p.source = m.id_of(p.emitter.0);
        }
        let mut free = Vec::new();
        let mut p = m.ptr(0x89_c4a4)?;
        while let Some(id) = m.id_of::<ParticleKind>(p) {
            free.push(id);
            p = m.ptr(p + 0x4c)?;
        }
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
                fade: m.get(0x87_2e38 + o)?,
                scroll: m.get(0x87_2ee0 + o)?,
            };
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
            blur_phase: m.get(0x59_4b70)?,
            streaks,
            share: m.get(0x58_fef0)?,
            share_counter: m.get(0x89_c470)?,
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
            blur_phase: 0.0,
            streaks: [Streak::default(); 42],
            share: 1.0,
            share_counter: 0.0,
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
        d.field("blur_phase", &self.blur_phase, &o.blur_phase);
        d.field("share_counter", &self.share_counter, &o.share_counter);
        for (a, b) in self.streaks.iter().zip(&o.streaks) {
            d.field("streak", &[a.fade, a.scroll], &[b.fade, b.scroll]);
        }
    }
}
