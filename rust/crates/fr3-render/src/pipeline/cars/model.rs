//! A car model with its liveries (0x43da80, 0x43db10, 0x43e290; `render-cars.md` 12) and its moving parts.

use std::sync::Arc;

use super::parts::Parts;
use crate::pipeline::model::{ModelSet, SetTexture};
use crate::pipeline::object::{Lighting, Scene};

/// Livery names by number (0x590ab0).
const LIVERIES: [&str; 13] = [
    "INVALID", "A", "A1", "A2", "B", "B1", "B2", "C", "C1", "C2", "DEFAULT", "D1", "D2",
];

/// File flag of a texture that others follow, which replace it in some liveries.
const HAS_VARIANTS: u32 = 0x1000;

/// Number of the livery in the set's list for which a texture is made.
fn livery_of(texture: &SetTexture) -> u32 {
    texture.flags >> 24
}

/// The shown texture for each texture of a set in a livery, or `None` when the shape has no such livery: then the model
/// stays as it is, in its `DEFAULT` one.
fn paint(set: &ModelSet, shape: usize, livery: u8) -> Option<Arc<[usize]>> {
    let name = LIVERIES.get(usize::from(livery))?;
    let wanted = set.liveries.iter().position(|l| l == name)? as u32;
    let mut shown: Vec<usize> = (0..set.textures.len()).collect();
    let mut known = false;
    for &base in &set.shapes[shape].painted {
        let Some(texture) = set.textures.get(base) else {
            continue;
        };
        let variants = (texture.flags >> 16 & 0xff) as usize;
        let group = base..=(base + variants).min(set.textures.len() - 1);
        let found = group.clone().find(|&t| livery_of(&set.textures[t]) == wanted);
        known |= found.is_some();
        if texture.flags & HAS_VARIANTS != 0
            && variants != 0
            && let Some(found) = found
        {
            shown[base] = found;
        }
    }
    known.then(|| shown.into())
}

/// A shape of a set that can wear liveries and whose parts move.
pub struct CarModel {
    /// The set.
    pub scene: Arc<Scene>,
    /// The main shape.
    pub shape: usize,
    /// Its parts.
    pub parts: Parts,
    /// Textures of each livery.
    liveries: Vec<Option<Arc<[usize]>>>,
}

impl CarModel {
    /// The shape of a set; the light is that of objects without one of their own.
    pub fn new(set: Arc<ModelSet>, shape: usize, light: Lighting, first_slot: usize) -> Self {
        let liveries = (0..LIVERIES.len() as u8).map(|l| paint(&set, shape, l)).collect();
        let parts = Parts::new(&set, &set.shapes[shape]);
        let mut scene = Scene::new(set);
        scene.light = light;
        scene.first_slot = first_slot;
        Self {
            scene: Arc::new(scene),
            shape,
            parts,
            liveries,
        }
    }

    /// The textures of a livery for [`crate::pipeline::object::Object::textures`].
    pub fn livery(&self, number: u8) -> Option<Arc<[usize]>> {
        self.liveries.get(usize::from(number)).cloned().flatten()
    }
}
