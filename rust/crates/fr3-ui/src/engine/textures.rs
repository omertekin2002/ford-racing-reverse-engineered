//! Registered pictures of the interface (0x47e6f0, 0x47e7a0): names, numbers and natural sizes. The pixels belong to the
//! renderer.

use crate::Files;
use fr3_api::ui2d::Picture;
use fr3_base::r;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

/// A picture that objects can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Texture(pub u16);

/// What is known about a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureInfo {
    /// The name in the scripts, e.g. `GRAPHICS\GAME\COMMON\BUTTON.PSD`. Compared exactly.
    pub name: String,
    /// For the renderer: directory with `/` and entry, e.g. `GRAPHICS/GAME/COMMON` and `BUTTON`.
    pub picture: Picture,
    /// Used size in pixels (entry header +0x10, +0x14). `None`: the collection has no such picture, nothing is drawn.
    pub size: Option<[i32; 2]>,
    /// Size of the whole texture (+0x08, +0x0c).
    pub texture: [i32; 2],
}

/// All pictures known by name. The first ones are the registered textures with the original's numbers: 0 is none.
#[derive(Default)]
pub struct Textures {
    files: Option<Files>,
    known: RwLock<Known>,
}

#[derive(Default)]
struct Known {
    list: Vec<Arc<TextureInfo>>,
    /// Sizes in the collections read so far, by directory.
    collections: HashMap<String, HashMap<String, [[i32; 2]; 2]>>,
    /// How many textures TEXTURE_ENUM can name.
    registered: usize,
}

impl std::fmt::Debug for Textures {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Textures({})", self.read().list.len())
    }
}

/// Used sizes of the pictures in a `graphics.pcg` and sizes of their textures by name.
fn sizes(file: &[u8]) -> HashMap<String, [[i32; 2]; 2]> {
    let word = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let read = || -> Option<HashMap<String, [[i32; 2]; 2]>> {
        let count = word(0)? as usize;
        let base = (16 + 16 * count).next_multiple_of(128);
        let entry = |i: usize| {
            let at = 16 + 16 * i;
            let name = file.get(at + 4..at + 16)?.split(|&c| c == 0).next()?;
            let header = base + word(at)? as usize;
            let size = |at: usize| Some([word(header + at)? as i32, word(header + at + 4)? as i32]);
            let name = String::from_utf8_lossy(name).to_ascii_uppercase();
            Some((name, [size(0x10)?, size(0x08)?]))
        };
        Some((0..count).filter_map(entry).collect())
    };
    read().unwrap_or_default()
}

impl Textures {
    /// An empty list with the entry `none`.
    pub fn new(files: Files) -> Self {
        let none = TextureInfo {
            name: "none".into(),
            picture: Picture::Pcg(String::new(), String::new()),
            size: None,
            texture: [0; 2],
        };
        let known = Known {
            list: vec![Arc::new(none)],
            ..Known::default()
        };
        Self {
            files: Some(files),
            known: RwLock::new(known),
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Known> {
        self.known.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registers `NAME.PSD` for the scripts (0x47e7a0): the tag CREATE_TEXTURE_GRAPHIC. Comes before every
    /// [`Textures::load`].
    pub(crate) fn register(&self, name: &str) {
        self.load(&format!("{name}.PSD"));
        let mut known = self.known.write().unwrap_or_else(PoisonError::into_inner);
        known.registered = known.list.len();
    }

    /// A picture by the exe's kind of name, `GRAPHICS\GAME\X\PICTURE.PSD`: the known one, or loaded now.
    pub fn load(&self, name: &str) -> Texture {
        if let Some(t) = self.find(name) {
            return t;
        }
        let path = name.strip_suffix(".PSD").unwrap_or(name).replace('\\', "/");
        let (dir, entry) = path.rsplit_once('/').unwrap_or(("", &path));
        let dir = dir.to_ascii_uppercase();
        let mut known = self.known.write().unwrap_or_else(PoisonError::into_inner);
        let collection = known.collections.entry(dir.clone()).or_insert_with(|| {
            // without its pixels, where the files can be read in pieces
            let path = format!("{dir}/GRAPHICS.PCG");
            let file = (self.files.as_ref()).and_then(|f| f(&format!("{path}/")).or_else(|| f(&path)));
            sizes(&file.unwrap_or_default())
        });
        let sizes = collection.get(&entry.to_ascii_uppercase()).copied();
        known.list.push(Arc::new(TextureInfo {
            name: name.into(),
            picture: Picture::Pcg(dir, entry.into()),
            size: sizes.map(|s| s[0]),
            texture: sizes.map_or([0; 2], |s| s[1]),
        }));
        Texture(known.list.len() as u16 - 1)
    }

    /// A picture that was loaded or registered. Exact spelling.
    pub fn find(&self, name: &str) -> Option<Texture> {
        let i = self.read().list.iter().position(|t| t.name == name)?;
        Some(Texture(i as u16))
    }

    /// 0x47e8e0: number of a registered texture, 0 when there is none. Exact spelling.
    pub fn index(&self, name: &str) -> i32 {
        let known = self.read();
        let mut list = known.list.iter().take(known.registered);
        list.position(|t| t.name == name).unwrap_or(0) as i32
    }

    /// 0x47d710: the registered texture of a number.
    pub fn by_index(&self, index: i32) -> Option<Texture> {
        let i = usize::try_from(index).ok()?;
        (i > 0 && i < self.read().registered).then_some(Texture(i as u16))
    }

    /// Name, picture and size.
    pub fn info(&self, t: Texture) -> Arc<TextureInfo> {
        self.read().list[usize::from(t.0)].clone()
    }

    /// 0x4235e0: natural size on a screen of the given size, cut to whole pixels.
    pub fn natural_size(&self, t: Texture, screen: [i32; 2]) -> Option<[i32; 2]> {
        let [w, h] = self.info(t).size?;
        Some(if screen[0] == 640 {
            [w, h]
        } else {
            [
                r(super::text::scale_x(w as f32, screen)).to_i32(),
                r(super::text::scale_y(h as f32, screen)).to_i32(),
            ]
        })
    }
}
