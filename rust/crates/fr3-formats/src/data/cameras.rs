//! The driving cameras and the split of the screen: `CAMERAS/CAMERAS.DAT` (0x4e4770) and `CA_VPORT.DAT` (0x4e4800).

use super::names::{CAMERA_GROUPS, CAMERA_LEVELS, CAMERA_TYPES, SUBJECT_BINDINGS, VIEWPORT_ASPECTS, VIEWPORT_CONFIGS};
use super::{Files, Result, Scanner, Tag, with_file};
use fr3_base::vec::vec3;
use fr3_base::{Vec3, r};

/// CAMERA_SYSTEM_CAMERA_SHAKE or ..._MOUNTING_SHAKE: an on flag and four numbers in file order. The original keeps them in
/// a block of its own at +0x14 (bit 0), +0xc, +0, +8, +0x10.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shake {
    /// Bit 0 of the first number.
    pub on: bool,
    /// The four numbers.
    pub values: [f32; 4],
}

/// CAMERA_SYSTEM_CAMERA_TYPE_SPECIFIC; only two types of camera read it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum CameraSpecific {
    /// Nothing given.
    #[default]
    None,
    /// INTRO_PROGRAMMED.
    Intro(f32),
    /// LOOK_AHEAD (block +4, +0xc).
    LookAhead([f32; 2]),
}

/// CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC by type of camera, numbers in file order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MountingSpecific {
    /// Nothing given, or a type that has none.
    #[default]
    None,
    /// BONNET, CAR, REVERSE_BONNET: an index of [`SUBJECT_BINDINGS`] and three flags.
    Bonnet {
        /// How the eye is bound to the box of the car.
        binding: i32,
        /// The three whole numbers.
        flags: [i32; 3],
    },
    /// CHASE (block +0x18, +0x10, +4, +8, +0x14).
    Chase([f32; 5]),
    /// INTRO_PROGRAMMED.
    Intro(f32),
    /// LOOK_AHEAD (block +8, +0x10, +0xc).
    LookAhead([f32; 3]),
    /// REVERSE_CHASE (block +4, +0).
    ReverseChase([f32; 2]),
}

/// A camera of CAMERAS.DAT with its mounting. `None` is a tag that the file leaves out: the value the camera is created
/// with stays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Camera {
    /// Index of [`CAMERA_TYPES`].
    pub kind: i32,
    /// Index of [`CAMERA_GROUPS`].
    pub group: i32,
    /// Name, at most 30 letters.
    pub name: String,
    /// Index of [`CAMERA_LEVELS`].
    pub level: i32,
    /// CAMERA_FOV, degrees.
    pub fov: Option<f32>,
    /// CAMERA_INITIALISE_BASE_ATTRIBS_ON_SUBJECT_CHANGE.
    pub base_on_change: Option<i32>,
    /// CAMERA_INITIALISE_SPECIFIC_ATTRIBS_ON_SUBJECT_CHANGE.
    pub specific_on_change: Option<i32>,
    /// CAMERA_OFFSET: the point looked at.
    pub offset: Option<Vec3>,
    /// CAMERA_SECONDARY: the group shown with this camera.
    pub secondary: Option<i32>,
    /// CAMERA_SHAKE.
    pub shake: Option<Shake>,
    /// CAMERA_SUBJECT_VISIBLE.
    pub subject_visible: Option<i32>,
    /// CAMERA_TIME, s.
    pub time: Option<f32>,
    /// CAMERA_VIEWPORT_OFFSETS: left, top, right, bottom as shares of the view.
    pub viewport: Option<[f32; 4]>,
    /// CAMERA_TYPE_SPECIFIC.
    pub specific: CameraSpecific,
    /// MOUNTING_OFFSET: the eye.
    pub mounting_offset: Option<Vec3>,
    /// MOUNTING_SHAKE.
    pub mounting_shake: Option<Shake>,
    /// MOUNTING_SUBJECT_SCALE_VALUE: factors for named cars.
    pub subject_scales: Vec<(String, f32)>,
    /// MOUNTING_TYPE_SPECIFIC.
    pub mounting: MountingSpecific,
}

/// 0x4e4770: all cameras in file order.
pub fn cameras(files: Files) -> Result<Vec<Camera>> {
    with_file(files, "DATA/ASCII/CAMERAS/CAMERAS.DAT", |s| {
        let mut list = Vec::new();
        loop {
            match s.tag() {
                Tag::End => return Ok(list),
                Tag::Name("CAMERA_SYSTEM_CAMERA") => list.push(Camera::read(s)?),
                tag => return s.unexpected(tag),
            }
        }
    })
}

impl Shake {
    fn read(s: &mut Scanner) -> Result<Self> {
        let on = s.int()? & 1 != 0;
        s.floats().map(|values| Self { on, values })
    }
}

impl Camera {
    /// 0x4d36e0.
    fn read(s: &mut Scanner) -> Result<Self> {
        let mut c = Self {
            kind: s.choice(&CAMERA_TYPES)?,
            group: s.choice(&CAMERA_GROUPS)?,
            name: s.text(0x20)?,
            level: s.choice(&CAMERA_LEVELS)?,
            ..Self::default()
        };
        // 0x4d37d0.
        loop {
            match s.tag() {
                Tag::Name("CAMERA_SYSTEM_CAMERA_CREATE") => break,
                Tag::Name("CAMERA_SYSTEM_CAMERA_FOV") => c.fov = Some(s.float()?),
                Tag::Name("CAMERA_SYSTEM_CAMERA_INITIALISE_BASE_ATTRIBS_ON_SUBJECT_CHANGE") => {
                    c.base_on_change = Some(s.int()?);
                }
                Tag::Name("CAMERA_SYSTEM_CAMERA_INITIALISE_SPECIFIC_ATTRIBS_ON_SUBJECT_CHANGE") => {
                    c.specific_on_change = Some(s.int()?);
                }
                Tag::Name("CAMERA_SYSTEM_CAMERA_OFFSET") => {
                    c.offset = Some(s.floats().map(|[x, y, z]| vec3(x, y, z))?);
                }
                Tag::Name("CAMERA_SYSTEM_CAMERA_SECONDARY") => c.secondary = Some(s.choice(&CAMERA_GROUPS)?),
                Tag::Name("CAMERA_SYSTEM_CAMERA_SHAKE") => c.shake = Some(Shake::read(s)?),
                Tag::Name("CAMERA_SYSTEM_CAMERA_SUBJECT_VISIBLE") => c.subject_visible = Some(s.int()?),
                Tag::Name("CAMERA_SYSTEM_CAMERA_TIME") => c.time = Some(s.float()?),
                Tag::Name("CAMERA_SYSTEM_CAMERA_TYPE_SPECIFIC") => match c.kind {
                    7 => c.specific = CameraSpecific::Intro(s.float()?),
                    8 => c.specific = CameraSpecific::LookAhead(s.floats()?),
                    _ => {}
                },
                Tag::Name("CAMERA_SYSTEM_CAMERA_VIEWPORT_OFFSETS") => c.viewport = Some(s.floats()?),
                tag => return s.unexpected(tag),
            }
        }
        // 0x4d7050.
        loop {
            match s.tag() {
                Tag::Name("CAMERA_SYSTEM_MOUNTING_CREATE") => return Ok(c),
                Tag::Name("CAMERA_SYSTEM_MOUNTING_OFFSET") => {
                    c.mounting_offset = Some(s.floats().map(|[x, y, z]| vec3(x, y, z))?);
                }
                Tag::Name("CAMERA_SYSTEM_MOUNTING_SHAKE") => c.mounting_shake = Some(Shake::read(s)?),
                Tag::Name("CAMERA_SYSTEM_MOUNTING_SUBJECT_SCALE_VALUE") => {
                    c.subject_scales = (0..s.int()?)
                        .map(|_| Ok((s.text(0x20)?, s.float()?)))
                        .collect::<Result<_>>()?;
                }
                Tag::Name("CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC") => {
                    c.mounting = match c.kind {
                        3 | 4 | 12 => MountingSpecific::Bonnet {
                            binding: s.choice(&SUBJECT_BINDINGS)?,
                            flags: [s.int()?, s.int()?, s.int()?],
                        },
                        5 => MountingSpecific::Chase(s.floats()?),
                        7 => MountingSpecific::Intro(s.float()?),
                        8 => MountingSpecific::LookAhead(s.floats()?),
                        13 => MountingSpecific::ReverseChase(s.floats()?),
                        _ => MountingSpecific::None,
                    };
                }
                tag => return s.unexpected(tag),
            }
        }
    }
}

/// Place of a view on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    /// Height and width in units of the screen's shape: 3 and 4, or 9 and 16, times the shares (+0, +4).
    pub shape: [f32; 2],
    /// Left, top, right, bottom as shares of the screen.
    pub edges: [f32; 4],
}

/// The views of one VIEWPORT_CONFIG by screen shape - 1 (4:3, 16:9), number of players - 1, player.
pub type ViewportSet = [[[Viewport; 2]; 2]; 2];

/// 0x4e4800: `CA_VPORT.DAT` by index of [`VIEWPORT_CONFIGS`].
pub fn viewports(files: Files) -> Result<[ViewportSet; 3]> {
    with_file(files, "DATA/ASCII/CAMERAS/CA_VPORT.DAT", |s| {
        let mut sets = [ViewportSet::default(); 3];
        loop {
            match s.tag() {
                Tag::End => return Ok(sets),
                Tag::Name("CAMERA_SYSTEM_DIRECTOR_VIEWPORT") => {
                    let config = s.choice(&VIEWPORT_CONFIGS)? as usize;
                    for (shape, [high, wide]) in sets[config].iter_mut().zip([[3.0f32, 4.0f32], [9.0, 16.0]]) {
                        // The order counts, not the word.
                        s.choice(&VIEWPORT_ASPECTS)?;
                        let [one, two] = shape;
                        for view in one[..1].iter_mut().chain(two) {
                            let edges: [f32; 4] = s.floats()?;
                            let [x0, y0, x1, y1] = edges;
                            let shape = [((r(y1) - y0) * high).s(), ((r(x1) - x0) * wide).s()];
                            *view = Viewport { shape, edges };
                        }
                    }
                }
                tag => return s.unexpected(tag),
            }
        }
    })
}
