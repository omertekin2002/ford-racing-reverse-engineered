//! What the front end's screens read: the `.UI` scripts, the English translation table, the bitmap fonts and the
//! `graphics.pcg` collections their graphics come from, copied out of the game files once (`DemoAssets`' interface
//! half).

use std::cell::RefCell;
use std::collections::HashMap;

use fr3_formats::fonts::{ParsedFont, parse_fonts};
use fr3_formats::pcg::{
    PcgEntry, UiTextureTarget, decode_pcg_entry_rgba, find_pcg_entry, parse_pcg, resolve_ui_texture_ref,
};
use fr3_formats::text::measure_text_line_str;
use fr3_formats::tlate::{TranslationTable, parse_translation_table};
use fr3_vfs::{Vfs, normalize_game_path};

use super::runtime::{UiScreen, decode_script};

/// The translation table the menus read (TypeScript picks EN when it is installed).
pub const TRANSLATION: &str = "LANGUAGE/TLATE_EN.DAT";
pub const FONT_FILES: [&str; 2] = ["FONTS/fontbase.dat", "FONTS/fontdata.dat"];
/// The common templates every screen is parsed with.
/// Where the browser's packs keep each collection's big backgrounds (a path prefix).
pub const LARGE_PREFIX: &str = "uibig/";
pub const COMMON_SCRIPTS: [&str; 2] = ["UI/COMOBJ/COMOBJ.UI", "UI/STD_OBJS.UI"];

/// A UI graphic decoded for upload.
pub struct DecodedGraphic {
    pub stored_width: u32,
    pub stored_height: u32,
    pub logical_width: u32,
    pub logical_height: u32,
    /// RGBA8, `stored_width * stored_height`; opaque where the entry has no alpha.
    pub rgba: Vec<u8>,
}

pub struct UiAssets {
    scripts: HashMap<String, String>,
    pub translation: TranslationTable,
    /// Every `fontbase.dat` slot (`:FONT n` indexes them directly).
    pub fonts: Vec<ParsedFont<'static>>,
    /// `graphics.pcg` collections by normalized path.
    pcgs: HashMap<String, Vec<u8>>,
    /// Every graphic the screens and the code can show, for packing.
    used: Vec<UiTextureTarget>,
    sizes: RefCell<HashMap<String, Option<(u32, u32)>>>,
}

impl UiAssets {
    /// Copies what `screens` (`.UI` paths) and `extra_textures` (code-set graphics) need out of `vfs`.
    pub fn load(vfs: &dyn Vfs, screens: &[&str], extra_textures: &[&str]) -> Result<UiAssets, String> {
        let read = |path: &str| vfs.read_unpacked(path).map_err(|e| format!("{path}: {e}"));
        let translation = parse_translation_table(&read(TRANSLATION)?).map_err(|e| format!("{TRANSLATION}: {e}"))?;
        // The fonts borrow their files for the rest of the process (a few hundred kilobytes, shared by every screen).
        let base: &'static [u8] = Box::leak(read(FONT_FILES[0])?.into_boxed_slice());
        let data: &'static [u8] = Box::leak(read(FONT_FILES[1])?.into_boxed_slice());
        let fonts = parse_fonts(base, data).map_err(|e| format!("fonts: {e}"))?;
        let mut scripts = HashMap::new();
        for path in vfs.list("UI/") {
            if path.ends_with(".ui")
                && let Ok(bytes) = vfs.read_unpacked(&path)
            {
                scripts.insert(path, decode_script(&bytes));
            }
        }
        let mut assets = UiAssets {
            scripts,
            translation,
            fonts,
            pcgs: HashMap::new(),
            used: Vec::new(),
            sizes: RefCell::new(HashMap::new()),
        };
        let mut used: Vec<UiTextureTarget> = extra_textures
            .iter()
            .filter_map(|t| resolve_ui_texture_ref(t))
            .collect();
        for path in screens {
            let screen = UiScreen::load(&assets, path)?;
            used.extend(screen.all_texture_refs());
        }
        let mut collections: Vec<String> = used.iter().map(|t| t.pcg_path.clone()).collect();
        assets.used = used;
        collections.sort();
        collections.dedup();
        for path in collections {
            if let Ok(bytes) = vfs.read_unpacked(&path) {
                assets.pcgs.insert(normalize_game_path(&path), bytes);
            }
            // The browser's packs keep the big backgrounds of a collection apart (see `pack::write_ui_pack`).
            if let Ok(bytes) = vfs.read_unpacked(&format!("{LARGE_PREFIX}{path}")) {
                assets
                    .pcgs
                    .insert(format!("{LARGE_PREFIX}{}", normalize_game_path(&path)), bytes);
            }
        }
        Ok(assets)
    }

    /// A script's text by game path (any case and slashes).
    pub fn read_script(&self, path: &str) -> Option<String> {
        self.scripts.get(&normalize_game_path(path)).cloned()
    }

    /// The `graphics.pcg` collections the screens read, by path (for packing).
    pub fn collections(&self) -> impl Iterator<Item = (&String, &Vec<u8>)> {
        self.pcgs.iter()
    }

    /// Every graphic the screens and the code can show.
    pub fn used_textures(&self) -> &[UiTextureTarget] {
        &self.used
    }

    /// A graphic's logical pixel size by registered key (`graphics/game/common/pause.psd`).
    pub fn texture_size(&self, key: &str) -> Option<(u32, u32)> {
        if let Some(size) = self.sizes.borrow().get(key) {
            return *size;
        }
        let size = resolve_ui_texture_ref(key)
            .and_then(|target| self.with_entry(&target, |entry| (entry.logical_width, entry.logical_height)));
        self.sizes.borrow_mut().insert(key.to_owned(), size);
        size
    }

    /// Decodes a graphic by registered key.
    pub fn decode(&self, key: &str) -> Option<DecodedGraphic> {
        let target = resolve_ui_texture_ref(key)?;
        self.with_entry(&target, Self::decode_entry).flatten()
    }

    /// Runs `f` on a graphic's entry: by exact name in its collection or in the collection's big half, then by
    /// `findPcgEntry`'s rules in each.
    fn with_entry<R>(&self, target: &UiTextureTarget, f: impl Fn(&PcgEntry<'_>) -> R) -> Option<R> {
        let parsed: Vec<_> = [target.pcg_path.clone(), format!("{LARGE_PREFIX}{}", target.pcg_path)]
            .iter()
            .filter_map(|path| parse_pcg(self.pcgs.get(path)?).ok())
            .collect();
        let exact = parsed.iter().find_map(|pcg| {
            pcg.entries
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(&target.entry_name))
        });
        let entry = exact.or_else(|| parsed.iter().find_map(|pcg| find_pcg_entry(pcg, &target.entry_name)))?;
        Some(f(entry))
    }

    fn decode_entry(entry: &PcgEntry<'_>) -> Option<DecodedGraphic> {
        let mut rgba = decode_pcg_entry_rgba(entry).ok()?;
        // `textureAlpha` off: the texel's alpha is 1 (UI_FRAGMENT), whatever the decoder wrote.
        if !entry.alpha_flag {
            for px in rgba.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }
        Some(DecodedGraphic {
            stored_width: entry.stored_width,
            stored_height: entry.stored_height,
            logical_width: entry.logical_width,
            logical_height: entry.logical_height,
            rgba,
        })
    }

    /// One line's width in 640-wide pixels, unscaled (`uiTextMeasurer`).
    pub fn measure_text(&self, font: usize, text: &str) -> Option<f64> {
        self.fonts.get(font).map(|f| measure_text_line_str(f, text))
    }

    pub fn font_line_height(&self, font: usize) -> Option<f64> {
        self.fonts.get(font).map(|f| f64::from(f.descriptor.cell_height))
    }

    pub fn tr<'a>(&'a self, key: &'a str) -> &'a str {
        fr3_formats::tlate::lookup_translation(&self.translation, key).unwrap_or(key)
    }

    pub fn lookup(&self, key: &str) -> Option<&str> {
        fr3_formats::tlate::lookup_translation(&self.translation, key)
    }
}
