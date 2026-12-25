//! From parsed files (`fr3-formats`) to the records and measures that the simulation uses. Owner: sim-core; the
//! databases themselves are formats-content's.

mod load;

use crate::world::{BodyRecord, Records, TrackLine};
use fr3_api::draw::PropModel as Look;
use fr3_base::{Mat, Vec3};

/// Measures of a car model, from its scene files ([`crate::effects::files::car_model`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarModel {
    /// Bounding box.
    pub box_min: Vec3,
    /// See `box_min`.
    pub box_max: Vec3,
    /// Bounding radius (model +0x48).
    pub radius: f32,
    /// Translations of HUB_FRONT_LEFT, HUB_FRONT_RIGHT, HUB_BACK_LEFT, HUB_BACK_RIGHT.
    pub hubs: [Vec3; 4],
    /// The same of the last node with each name, in the model's coarsest detail level: the tyres sound from there ([`crate::sound`]).
    pub far_hubs: [Vec3; 4],
    /// Exhaust ends: position and angles.
    pub exhausts: Vec<(Vec3, Vec3)>,
    /// The model has flame meshes.
    pub has_flames: bool,
    /// The model has a moving spoiler.
    pub has_spoiler: bool,
}

impl CarModel {
    /// 0x51e760: when the model of a car is loaded, the DIMENSIONS of its body record become the extents of the model.
    pub fn measure(&self, body: &mut BodyRecord) {
        body.dimensions = self.box_max.minus(self.box_min);
    }
}

/// A movable object of the track file (`collision.md` 8.1).
#[derive(Clone, Debug, PartialEq)]
pub struct PropModel {
    /// World pose.
    pub matrix: Mat,
    /// Bounding box of its shape.
    pub box_min: Vec3,
    /// See `box_min`.
    pub box_max: Vec3,
    /// Bounding radius.
    pub radius: f32,
    /// Name of its link type.
    pub link: String,
    /// Index of the parent part.
    pub parent: Option<usize>,
    /// Which object of the file it is.
    pub look: Look,
}

/// A camera record of a model file (`camera.md` 7.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CameraRecord {
    /// Role: `CAMERA`, `CAR_FRONT`, `BONNET` ...
    pub role: String,
    /// The words w0..=w21.
    pub words: [u32; 22],
    /// Animation curves: channel 0..=6 and keys (time, value, in x, in y, out x, out y).
    pub curves: Vec<(u8, Vec<[f32; 6]>)>,
    /// Triangles of its volume in x and z.
    pub volume: Vec<[f32; 6]>,
}

/// All cameras of a race.
#[derive(Clone, Debug, Default)]
pub struct CameraSet {
    /// CAMERAS.DAT.
    pub database: Vec<fr3_formats::data::cameras::Camera>,
    /// CA_VPORT.DAT.
    pub viewports: [fr3_formats::data::cameras::ViewportSet; 3],
    /// The track's records, file order.
    pub track: Vec<CameraRecord>,
    /// GENERIC_CAR's records, file order.
    pub car: Vec<CameraRecord>,
    /// Box of GENERIC_CAR: min, max.
    pub generic_box: [Vec3; 2],
}

/// What the effects need of files ([`crate::effects::files::effect_set`]).
#[derive(Clone, Debug, Default)]
pub struct EffectSet {
    /// The 24 .PSE effects in the order of INCLUDE.INC.
    pub defs: Vec<crate::world::effects::EffectDef>,
    /// Emitters of the track: effect index, position, direction, speed.
    pub emitters: Vec<(usize, Vec3, Vec3, f32)>,
    /// Falling leaves: centre and the axes forward, up, right in world directions.
    pub leaf_boxes: Vec<[Vec3; 4]>,
    /// Snow density 0..=1.
    pub snow: f32,
    /// Light of the track.
    pub sun: Option<crate::world::effects::Sun>,
    /// Areas with a light of their own.
    pub light_areas: Vec<crate::world::effects::LightArea>,
    /// Average colour of each track texture, ARGB.
    pub texture_colours: Vec<u32>,
}

/// The records of all vehicle databases and SURFACE.DAT, linked (0x4f9c90). `text` gives the content of a file by its upper-case path.
pub fn records(text: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Records, String> {
    load::records(text).map_err(|e| e.to_string())
}

/// 0x5283c0: the line of a track, on its ground. `text` gives the content of a file by its upper-case path.
pub fn track_line(
    text: &dyn Fn(&str) -> Option<Vec<u8>>,
    track: &str,
    geometry: &crate::track::ground::Geometry,
) -> Result<TrackLine, String> {
    let file = fr3_formats::data::tracks::line(text, track).map_err(|e| e.to_string())?;
    Ok(crate::track::load::on_ground(file, geometry))
}
