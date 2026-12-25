//! Movable props and tokens. Keeper: sim-collision (tokens: sim-modes-special).

use super::ids::{BodyId, BodyRecordId, BonusId, MaterialId, PropId};
use crate::collision::props::PropShape;
use fr3_api::draw::PropModel;
use fr3_base::mem::{Error, Loader};
use fr3_base::{Mat, Vec3, Vec4, original};

/// Bits of [`Prop::flags`].
pub mod prop_flags {
    /// In play.
    pub const IN_PLAY: u8 = 1;
    /// Goes back to its start pose.
    pub const RESETTABLE: u8 = 2;
    /// A car touched it; the gate modes read this.
    pub const TOUCHED: u8 = 4;
}

/// A pose whose position is stored apart from the rows.
fn pose(m: &Loader, rows: u32, pos: u32) -> Result<Mat, Error> {
    Ok(Mat {
        pos: m.get(pos)?,
        ..m.get(rows)?
    })
}

original! {
    /// Movable prop ("obstacle" entity), 0x130 bytes (`collision.md` 8).
    pub struct Prop: 0x130 {
        /// 3: from the track file; others are put by the modes.
        0x00c subtype: i32,
        /// Node of the track line; 0 for mode props until a car has hit them.
        0x012 node: i16,
        0x014 matrix: Mat = |m, at| pose(m, at + 0x14, at + 0x44),
        0x054 velocity: Vec3,
        0x064 progress: f32,
        0x068 u: f32,
        /// The dynamic body while awake.
        0x078 body: Option<BodyId>,
        /// Parts of a multi-part object: first child (the last one created), parent, next sibling.
        0x07c first_child: Option<PropId>,
        0x084 parent: Option<PropId>,
        0x088 next_sibling: Option<PropId>,
        /// [`prop_flags`].
        0x0a8 flags: u8,
        /// Time to the next upkeep, s.
        0x0ac timer: f32,
        0x0b0 lateral: f32,
        /// Least squared distance to a car it was paired with in this substep.
        0x0b4 near_squared: f32,
        0x0b8 start_u: f32,
        /// Scale x, y, z and radius scale.
        0x0bc scale: Vec4,
        0x0cc start: Mat = |m, at| pose(m, at + 0xdc, at + 0xcc),
        /// Box and radius of the model behind +0x11c; zero when an image does not hold the model table.
        0x11c shape: PropShape = |m, at| Ok(PropShape::of_model(m, m.ptr(at + 0x11c)?)),
        /// Scene node; bit 0 of its flags = drawn.
        0x120 drawn: bool = |m, at| Ok(m.get::<u32>(m.ptr(at + 0x120)? + 0x70)? & 1 != 0),
        0x124 record: Option<BodyRecordId>,
        0x128 material: Option<MaterialId>,
        /// The prop belongs to the track file.
        0x12c linked: bool = |m, at| Ok(m.ptr(at + 0x12c)? != 0),
        ;
        /// What the renderer shows for a prop of the track. An image does not tell it.
        look: PropModel = PropModel::Track(0),
    }

    /// Token of SECONDS_OUT ("bonus" entity), 0x88 bytes (`modes-special.md` 7).
    pub struct Bonus: 0x88 {
        /// 1..=3 good, 4 BAD.
        0x18 kind: i32,
        /// Bit 0 visible, bit 1 taken.
        0x1c flags: i32,
        0x20 lateral: f32,
        0x24 u: f32,
        /// Pose of the drawn token and of its collision spheres; it turns.
        0x2c matrix: Mat,
        /// Scale x, y, z and radius scale from the body record to the model.
        0x6c scale: Vec4,
        /// Bounding radius of the model behind +0x7c; zero when an image does not hold the model table.
        0x7c radius: f32 = |m, at| Ok(PropShape::of_model(m, m.ptr(at + 0x7c)?).radius),
        0x84 record: Option<BodyRecordId>,
    }
}

/// The ten lap segments that group the props (0x8db7a0): equal numbers of props, not equal lengths.
#[derive(Clone, Debug, Default)]
pub struct Segment {
    /// Lap fraction of the start and the end.
    pub range: [f32; 2],
    /// Its props in list order.
    pub props: Vec<PropId>,
}

impl fr3_base::mem::Field for Segment {
    fn zero() -> Self {
        Self::default()
    }
    fn diff(&self, o: &Self, d: &mut fr3_base::mem::Diff) {
        let all = |s: &Self| s.props.iter().copied().map(Some).collect::<Vec<_>>();
        d.field("range", &self.range, &o.range);
        d.field("props", &all(self), &all(o));
    }
}

/// The token entities in list order.
pub type BonusList = Vec<BonusId>;
