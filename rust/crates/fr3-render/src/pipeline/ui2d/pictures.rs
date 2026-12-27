//! Textures of the 2D layer: entries of the `graphics.pcg` collections, textures of model sets, the picture of a film.

use std::collections::HashMap;
use std::sync::Arc;

use fr3_api::ui2d::Picture;
use fr3_formats::pcg::{Head, PcgEncoding, PcgEntry, decode_pcg_entry_rgba, find_name, find_pcg_entry, parse_pcg};

use crate::pipeline::Files;
use crate::pipeline::gpu::{Gpu, Pixels, TexId};
use crate::pipeline::model::ModelSet;

/// A texture with a picture in its upper left corner.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    /// Texture.
    pub texture: TexId,
    /// Texture coordinates of the picture's right lower corner, and what is added after they were multiplied.
    pub part: [f32; 2],
    /// The rows are upside down.
    pub flipped: bool,
    /// Blending is on even without a tint that needs it.
    pub alpha: bool,
}

/// A file or a texture, and the list in which it was last used.
struct Kept<T> {
    what: T,
    used: u64,
    bytes: usize,
}

/// Lists after which an unpacked file is dropped.
const FILE_AGE: u64 = 120;
/// Pictures that are not in use are dropped when all together take more than this.
const MOST_BYTES: usize = 96 << 20;

/// All textures that lists have asked for.
#[derive(Default)]
pub struct Pictures {
    known: HashMap<Picture, Kept<Option<Shown>>>,
    files: HashMap<String, Kept<Option<Arc<Vec<u8>>>>>,
    /// Heads of the collections whose entries can be read one by one.
    heads: HashMap<String, Option<Head>>,
    sets: HashMap<String, Option<Arc<ModelSet>>>,
    movie: Option<Shown>,
    list: u64,
}

impl Pictures {
    /// A new list begins: what was not used for long is dropped.
    pub fn next_list(&mut self) {
        self.list += 1;
        let list = self.list;
        self.files.retain(|_, f| f.used + FILE_AGE > list);
    }

    /// Frees pictures that the last lists did not show when there are too many.
    pub fn trim(&mut self, gpu: &mut Gpu) {
        if self.known.values().map(|k| k.bytes).sum::<usize>() <= MOST_BYTES {
            return;
        }
        let list = self.list;
        let mut free = Vec::new();
        self.known.retain(|_, k| {
            let keep = k.used + 2 > list || k.bytes == 0;
            if !keep {
                free.extend(k.what.map(|s| s.texture));
            }
            keep
        });
        gpu.free_textures(&free);
    }

    /// A model set that is loaded anyway.
    pub fn keep_set(&mut self, directory: &str, set: &Arc<ModelSet>) {
        self.sets.insert(directory.to_owned(), Some(set.clone()));
        self.known.retain(|p, _| !matches!(p, Picture::Model(..)));
    }

    /// The texture of a picture; `None` when the game has no such picture.
    pub fn get(&mut self, gpu: &mut Gpu, files: &Files, picture: &Picture) -> Option<Shown> {
        if *picture == Picture::Movie {
            return self.movie;
        }
        if let Some(kept) = self.known.get_mut(picture) {
            kept.used = self.list;
            return kept.what;
        }
        let (what, bytes) = match picture {
            Picture::Pcg(directory, entry) => self.load(gpu, files, directory, entry),
            Picture::Model(directory, name) => (self.of_set(gpu, files, directory, name), 0),
            Picture::Movie => (None, 0),
        };
        let used = self.list;
        self.known.insert(picture.clone(), Kept { what, used, bytes });
        what
    }

    fn load(&mut self, gpu: &mut Gpu, files: &Files, directory: &str, name: &str) -> (Option<Shown>, usize) {
        let path = format!("{}/GRAPHICS.PCG", directory.to_ascii_uppercase().replace('\\', "/"));
        let bytes = |gpu: &Gpu, shown: Option<Shown>| {
            let size = shown.map(|s| gpu.texture_size(s.texture));
            size.map_or(0, |[w, h]| (w * h) as usize)
        };
        let head = (self.heads.entry(path.clone())).or_insert_with(|| files(&format!("{path}/")).and_then(Head::new));
        if let Some(head) = head {
            let index = find_name(head.names().iter().map(|n| &**n), name);
            let file = index.and_then(|i| files(&format!("{path}/{i}"))).unwrap_or_default();
            let collection = parse_pcg(&file).ok();
            let entry = collection.as_ref().and_then(|c| c.entries.first());
            let shown = entry.and_then(|entry| upload(gpu, name, entry));
            return (shown, bytes(gpu, shown));
        }
        let list = self.list;
        let file = self.files.entry(path).or_insert_with_key(|path| Kept {
            what: files(path).map(Arc::new),
            used: list,
            bytes: 0,
        });
        file.used = list;
        let Some(file) = file.what.clone() else {
            return (None, 0);
        };
        let Ok(collection) = parse_pcg(&file) else {
            return (None, 0);
        };
        let shown = find_pcg_entry(&collection, name).and_then(|entry| upload(gpu, name, entry));
        (shown, bytes(gpu, shown))
    }

    fn of_set(&mut self, gpu: &mut Gpu, files: &Files, directory: &str, name: &str) -> Option<Shown> {
        let set = (self.sets.entry(directory.to_owned()))
            .or_insert_with(|| ModelSet::load(gpu, files, directory).ok().map(Arc::new));
        let (texture, _) = set.as_ref()?.texture(&name.to_ascii_uppercase())?;
        Some(Shown {
            texture,
            part: [1.0, 1.0],
            flipped: false,
            alpha: true,
        })
    }

    /// 0x427200, 0x426e80: a picture of the film goes into a texture whose sides are powers of two, the bottom row first. The rest of it is black.
    pub fn set_movie(&mut self, gpu: &mut Gpu, picture: Option<([u32; 2], &[u8])>) {
        if let Some(old) = self.movie.take() {
            gpu.free_textures(&[old.texture]);
        }
        let Some(([w, h], rgba)) = picture else { return };
        let row = w as usize * 4;
        if row == 0 || rgba.len() < row * h as usize {
            return;
        }
        let [tw, th] = [w, h].map(|s| s.max(32).next_power_of_two());
        let mut pixels = [0, 0, 0, 255].repeat((tw * th) as usize);
        let rows = pixels.chunks_exact_mut(tw as usize * 4);
        for (to, from) in rows.zip(rgba.chunks_exact(row).take(h as usize).rev()) {
            to[..row].copy_from_slice(from);
            // Pixels of a film have no alpha.
            to[..row].iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        }
        self.movie = Some(Shown {
            texture: gpu.texture("movie", [tw, th], &Pixels::Rgba(vec![pixels])),
            part: [w as f32 / tw as f32, h as f32 / th as f32],
            flipped: true,
            alpha: false,
        });
    }
}

/// 0x422da0: all pictures of the game lie in one texture each, whose sides are powers of two.
fn upload(gpu: &mut Gpu, name: &str, entry: &PcgEntry<'_>) -> Option<Shown> {
    let size = [entry.stored_width, entry.stored_height];
    let texture = if entry.encoding == PcgEncoding::Dxt3 && gpu.block_textures() {
        gpu.texture(name, size, &Pixels::Dxt3(vec![entry.payload]))
    } else {
        let mut rgba = decode_pcg_entry_rgba(entry).ok()?;
        if entry.encoding == PcgEncoding::RawRgbInva && !entry.alpha_flag {
            // X8R8G8B8
            rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        }
        gpu.texture(name, size, &Pixels::Rgba(vec![rgba]))
    };
    let part = |shown: u32, stored: u32| (shown as f32 / stored as f32).min(1.0);
    Some(Shown {
        texture,
        part: [
            part(entry.logical_width, entry.stored_width),
            part(entry.logical_height, entry.stored_height),
        ],
        flipped: false,
        alpha: entry.alpha_flag,
    })
}
