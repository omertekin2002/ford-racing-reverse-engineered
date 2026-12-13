//! Packs of game files for the browser build and the downloads (see `assets` for the format).
//!
//! - `fr3-play pack` writes `race.pak`: every file one race reads (its track, its six cars, the databases, the fonts
//!   and the player car's sounds).
//! - `fr3-play packs` writes a pack set the menus race from: `base.pak` with the databases (COMP.DAT's cups too),
//!   fonts, shared sounds, the AI lineup's cars, a `PACKS.TXT` manifest and every car's measured AI limits (`AILIMITS.TXT`), then
//!   `track-<ID>.pak` per track and `car-<ID>.pak` per car (its model unless the base has it, and its engine sounds),
//!   which the browser fetches only when a race needs them, and `effects.pak` with the impact and boost sounds (misc.spc), which it fetches once the first race has
//!   started: they are not heard before an impact or a boost. Beside them goes `packs.json`, the page's list of the
//!   packs, so that it can start fetching a race's packs before the game has started.

use std::path::Path;

use fr3_audio::bank::{MISC_SPC_PATH, load_engine_sounds, used_spc_entries};
use fr3_formats::databases::resolve_car_config;
use fr3_formats::pcg::UiTextureTarget;
use fr3_formats::spc::{parse_spc, write_spc_subset};
use fr3_physics::sweep::SWEEP_LINEUP;
use fr3_vfs::Vfs;

use crate::assets::{MemVfs, RecordingVfs};
use crate::audio::GameAudio;
use crate::front::{MANIFEST, Manifest, UI_PACK, UI_TITLE_PACK};
use crate::menu::{available_cars, available_tracks};
use crate::session::{AI_LIMITS, RaceSession, RaceSetup, Tables, TrackData};

const MODEL_FILES: [&str; 5] = [
    "3dobjs.xbx",
    "3dobjsp.xbx",
    "textures.dxt",
    "bininfo.bin",
    "3dobjdb.bin",
];
const FONT_FILES: [&str; 2] = ["FONTS/fontbase.dat", "FONTS/fontdata.dat"];

fn read_model(vfs: &dyn Vfs, folder: &str) -> Result<(), String> {
    for name in MODEL_FILES {
        vfs.read(&format!("{folder}/{name}"))
            .map_err(|e| format!("{folder}/{name}: {e}"))?;
    }
    Ok(())
}

/// The player car's sounds: the shared banks and its engine bank.
fn read_car_audio(vfs: &dyn Vfs, tables: &Tables, car: &str) -> Result<(), String> {
    let config = resolve_car_config(&tables.vehicles, car).map_err(|e| e.to_string())?;
    let mut audio = GameAudio::offline(48_000);
    audio.load_for_car(vfs, car, config.car.fields.car_sound_type.as_deref());
    Ok(())
}

/// Cuts every SPC sound bank in `files` down to the entries the audio plays ([`used_spc_entries`]): TYRES.SPC is
/// 1.15 MB and the game plays one 49 kB loop of it, misc.spc 0.67 MB for two samples. A bank that does not parse is
/// left as it is.
pub fn trim_sound_banks(files: &mut MemVfs, vfs: &dyn Vfs) {
    let Ok(engine_sounds) = load_engine_sounds(&mut |path: &str| vfs.read_unpacked(path)) else {
        return;
    };
    for path in files.list("") {
        if !path.to_lowercase().ends_with(".spc") {
            continue;
        }
        let Ok(bytes) = files.read_unpacked(&path) else {
            continue;
        };
        let Ok(bank) = parse_spc(&bytes) else { continue };
        let keep = used_spc_entries(&path, &bank, &engine_sounds);
        if keep.len() < bank.entries.len()
            && let Ok(subset) = write_spc_subset(&bytes, &keep)
        {
            files.insert(&path, subset);
        }
    }
}

/// Reads, through `recording`, every file a race of `setup` reads, without a GPU.
pub fn record_race(recording: &RecordingVfs<'_>, setup: &RaceSetup) -> Result<MemVfs, String> {
    let tables = Tables::load(recording)?;
    let track = TrackData::load(recording, &tables, &setup.track.to_uppercase())?;
    let session = RaceSession::new(&tables, track, setup.clone())?;
    let mut folders = vec![format!("3DDATA/TRACKS/{}", setup.track.to_uppercase())];
    folders.extend(session.racers.iter().map(|r| r.shape_folder.clone()));
    for folder in folders {
        read_model(recording, &folder)?;
    }
    for font in FONT_FILES {
        recording.read(font).map_err(|e| e.to_string())?;
    }
    read_car_audio(recording, &tables, &setup.car)?;
    let mut files = std::mem::take(&mut *recording.read.borrow_mut());
    trim_sound_banks(&mut files, recording);
    // The race measured its cars' AI limits; the pack carries them so that loading it does not.
    files.insert(AI_LIMITS, tables.ai_limits.write().into_bytes());
    Ok(files)
}

/// A pack's bytes: compressed (Zstandard at `level`) unless `plain`.
pub fn write_pack(files: &MemVfs, plain: bool, level: i32) -> Result<Vec<u8>, String> {
    if plain {
        Ok(files.to_pack())
    } else {
        files.to_compressed_pack(level)
    }
}

/// The late pack of a pack set: the files of the base no race waits for (see [`write_pack_set`]).
pub const LATE_PACK: &str = "effects.pak";
/// What the late pack holds: the impact and boost samples.
pub const LATE_FILES: [&str; 1] = [MISC_SPC_PATH];

/// The page's list of a pack set's packs (see `web/index.html`): the base pack, the default race's track and car,
/// and each track's and car's pack, so that a page opened straight into a race starts fetching that race's packs
/// before the game's module has arrived, instead of after it has started and read the base pack's manifest.
pub const PREFETCH_LIST: &str = "packs.json";

fn prefetch_list(manifest: &Manifest) -> String {
    let setup = RaceSetup::default();
    let list = |entries: &[(String, Option<String>)]| {
        entries
            .iter()
            .filter_map(|(id, file)| Some(format!("{id:?}:{:?}", file.as_ref()?)))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        "{{\"base\":\"base.pak\",\"track\":{:?},\"car\":{:?},\"tracks\":{{{}}},\"cars\":{{{}}}}}\n",
        setup.track,
        setup.car,
        list(&manifest.tracks),
        list(&manifest.cars)
    )
}

/// The files `recorded` read that `base` does not hold.
fn without(recorded: MemVfs, base: &MemVfs) -> MemVfs {
    let mut out = MemVfs::default();
    for path in recorded.list("") {
        if !base.exists(&path)
            && let Ok(bytes) = recorded.read(&path)
        {
            out.insert(&path, bytes);
        }
    }
    out
}

/// The tracks and cars a pack set offers by default: a spread of the game's settings and car classes that keeps the
/// set near 40 MB (every track and car is about 400 MB; pass `all`).
pub const DEFAULT_TRACKS: [&str; 10] = [
    "ENGAF", "ICEAF", "ALASAF", "DESAF", "DTOWN1F", "JAPAF", "PACAF", "WATAF", "OVAL1F", "TMONZA",
];
pub const DEFAULT_CARS: [&str; 12] = [
    "FORD_GT",
    "SHELBY_GR1",
    "MODEL_T",
    "RS200",
    "F150",
    "CHAMP_CAR",
    "MUSTANG_GT03",
    "66_GT40",
    "GT90",
    "SHELBY_GT500",
    "CAPRI_RS2600_70",
    "FOCUS_WRC",
];

fn pick(choice: Option<Vec<String>>, defaults: &[&str], available: Vec<String>) -> Vec<String> {
    match choice {
        Some(list) if list.iter().any(|x| x == "ALL") => available,
        Some(list) => list,
        None => defaults
            .iter()
            .map(|id| id.to_string())
            .filter(|id| available.contains(id))
            .collect(),
    }
}

/// Writes a pack set into `out` and returns a summary. `tracks` and `cars` are ids, `["ALL"]`, or `None` for the
/// defaults.
pub fn write_pack_set(
    vfs: &dyn Vfs,
    out: &Path,
    tracks: Option<Vec<String>>,
    cars: Option<Vec<String>>,
    level: i32,
) -> Result<String, String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let tables = Tables::load(vfs)?;
    let tracks = pick(tracks, &DEFAULT_TRACKS, available_tracks(vfs, &tables));
    let cars = pick(cars, &DEFAULT_CARS, available_cars(vfs, &tables));

    // The base: databases, fonts, the shared sounds and the AI lineup's cars (their engine sounds go in their own
    // packs: only the player's car is heard).
    let recording = RecordingVfs::new(vfs);
    Tables::load(&recording)?;
    for font in FONT_FILES {
        recording.read(font).map_err(|e| e.to_string())?;
    }
    // The cups, for `?cup=&round=` (a game without them races no cup).
    let _ = recording.read(crate::cup::COMP_DAT);
    let mut audio = GameAudio::offline(48_000);
    audio.load_shared(&recording);
    for id in SWEEP_LINEUP {
        let config = resolve_car_config(&tables.vehicles, id).map_err(|e| e.to_string())?;
        read_model(&recording, &config.shape_folder)?;
    }
    let mut base = std::mem::take(&mut *recording.read.borrow_mut());
    trim_sound_banks(&mut base, vfs);
    // Every car's AI limits, measured once here instead of at every race load in the browser.
    for id in SWEEP_LINEUP.iter().copied().chain(cars.iter().map(String::as_str)) {
        let config = resolve_car_config(&tables.vehicles, id).map_err(|e| e.to_string())?;
        tables.ai_limits.get(&config)?;
    }
    base.insert(AI_LIMITS, tables.ai_limits.write().into_bytes());

    let mut manifest = Manifest::default();
    let mut lines = Vec::new();
    let mut total = 0usize;
    for id in &tracks {
        let recording = RecordingVfs::new(vfs);
        TrackData::load(&recording, &tables, id)?;
        read_model(&recording, &format!("3DDATA/TRACKS/{id}"))?;
        let files = without(std::mem::take(&mut *recording.read.borrow_mut()), &base);
        let name = format!("track-{}.pak", id.to_lowercase());
        let pack = write_pack(&files, false, level)?;
        std::fs::write(out.join(&name), &pack).map_err(|e| e.to_string())?;
        total += pack.len();
        lines.push(format!(
            "{name}: {} files, {:.2} MB",
            files.len(),
            pack.len() as f64 / 1e6
        ));
        manifest.tracks.push((id.clone(), Some(name)));
    }
    for id in &cars {
        let config = resolve_car_config(&tables.vehicles, id).map_err(|e| e.to_string())?;
        let recording = RecordingVfs::new(vfs);
        read_model(&recording, &config.shape_folder)?;
        read_car_audio(&recording, &tables, id)?;
        let mut files = without(std::mem::take(&mut *recording.read.borrow_mut()), &base);
        trim_sound_banks(&mut files, vfs);
        let name = format!("car-{}.pak", id.to_lowercase());
        let pack = write_pack(&files, false, level)?;
        std::fs::write(out.join(&name), &pack).map_err(|e| e.to_string())?;
        total += pack.len();
        lines.push(format!(
            "{name}: {} files, {:.2} MB",
            files.len(),
            pack.len() as f64 / 1e6
        ));
        manifest.cars.push((id.clone(), Some(name)));
    }
    // The impact and boost sounds move from the base to a pack the browser fetches once a race has started (the
    // track and car packs above were cut against the base with them, so none of them holds them either).
    let mut late = MemVfs::default();
    for path in LATE_FILES {
        if let Some(bytes) = base.remove(path) {
            late.insert(path, bytes);
        }
    }
    if !late.is_empty() {
        let pack = write_pack(&late, false, level)?;
        std::fs::write(out.join(LATE_PACK), &pack).map_err(|e| e.to_string())?;
        total += pack.len();
        lines.push(format!(
            "{LATE_PACK}: {} files, {:.2} MB, fetched once a race has started",
            late.len(),
            pack.len() as f64 / 1e6
        ));
        manifest.late.push(("EFFECTS".to_owned(), Some(LATE_PACK.to_owned())));
    }
    // The front end's scripts, text and graphics: the page fetches them beside the base, with the title's
    // background; each other background has a pack of its own.
    let (packs, keys) = write_ui_packs(vfs, &base, &tables, level)?;
    for (name, files, pack) in &packs {
        std::fs::write(out.join(name), pack).map_err(|e| e.to_string())?;
        total += pack.len();
        let what = if name == UI_PACK {
            "the menus' scripts, text and graphics"
        } else if name == UI_TITLE_PACK {
            "the title screen's background, fetched with ui.pak when the page opens on the menus"
        } else {
            "a menu background, fetched once the title is up or when a screen needs it"
        };
        lines.push(format!(
            "{name}: {} files, {:.2} MB, {what}",
            files.len(),
            pack.len() as f64 / 1e6
        ));
    }
    manifest.ui = keys
        .into_iter()
        .map(|(key, file)| (key.to_uppercase(), Some(file)))
        .collect();
    base.insert(MANIFEST, manifest.write().into_bytes());
    std::fs::write(out.join(PREFETCH_LIST), prefetch_list(&manifest)).map_err(|e| e.to_string())?;
    let pack = write_pack(&base, false, level)?;
    std::fs::write(out.join("base.pak"), &pack).map_err(|e| e.to_string())?;
    total += pack.len();
    lines.insert(
        0,
        format!("base.pak: {} files, {:.2} MB", base.len(), pack.len() as f64 / 1e6),
    );
    lines.push(format!(
        "{} tracks, {} cars, {:.1} MB in all",
        tracks.len(),
        cars.len(),
        total as f64 / 1e6
    ));
    Ok(lines.join("\n"))
}

/// A `graphics.pcg` collection cut down to the entries named in `keep` (lowercase names; the rest are dropped). The
/// layout is the one [`fr3_formats::pcg::parse_pcg`] reads: the header, the directory, padding to 128 bytes, then
/// each kept entry's span.
pub fn trim_pcg(
    bytes: &[u8],
    keep: &[String],
    take: impl Fn(&fr3_formats::pcg::PcgEntry<'_>) -> bool,
) -> Result<Vec<u8>, String> {
    let pcg = fr3_formats::pcg::parse_pcg(bytes).map_err(|e| e.to_string())?;
    let kept: Vec<_> = pcg
        .entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| take(entry) && keep.iter().any(|name| name.eq_ignore_ascii_case(&entry.name)))
        .collect();
    let directory_end = 16 + 16 * kept.len();
    let count = kept.len() as u32;
    let payload_base = (directory_end + 127) & !127;
    let mut out = bytes[..16].to_vec();
    out[..4].copy_from_slice(&count.to_le_bytes());
    let mut payload = Vec::new();
    for (index, entry) in kept {
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&bytes[16 + 16 * index + 4..16 + 16 * index + 16]);
        // The header and the first plane: the bytes after it (a second 2048² plane in each big background, as
        // big again) are never read.
        payload.extend_from_slice(&bytes[entry.offset..entry.offset + entry.span_size - entry.extra_bytes]);
    }
    out.resize(payload_base, 0);
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Whether a UI graphic goes in [`UI_LARGE_PACK`]: the 2048² uncompressed backgrounds (16 MB each unpacked, 1.6 MB
/// packed), which only the menus show.
fn large_graphic(entry: &fr3_formats::pcg::PcgEntry<'_>) -> bool {
    entry.encoding == fr3_formats::pcg::PcgEncoding::RawBgrInva
        && entry.stored_width * entry.stored_height >= 1024 * 1024
}

/// The front end's packs, by file name: `ui.pak` with what it reads beyond the base (the `.UI` scripts, the English
/// text and the graphics the screens show, each collection cut down to those graphics), [`UI_TITLE_PACK`] with the
/// title screen's big background and `ui-bg-<entry>.pak` with each other one, each under
/// [`crate::ui::assets::large_path`]; and which pack holds each big background, by registered key.
#[allow(clippy::type_complexity, reason = "names, files and bytes; keys and files")]
pub fn write_ui_packs(
    vfs: &dyn Vfs,
    base: &MemVfs,
    tables: &Tables,
    level: i32,
) -> Result<(Vec<(String, MemVfs, Vec<u8>)>, Vec<(String, String)>), String> {
    let recording = RecordingVfs::new(vfs);
    let cars = available_cars(vfs, tables);
    let tracks = available_tracks(vfs, tables);
    let ui = crate::ui::FrontEnd::new(&recording, tables, &cars, &tracks, "")?;
    // The front end opens on the title screen.
    let title: Vec<String> = ui.screen_textures();
    let mut files = without(std::mem::take(&mut *recording.read.borrow_mut()), base);
    let mut keep: std::collections::HashMap<String, Vec<String>> = Default::default();
    for target in ui.assets.used_textures() {
        keep.entry(target.pcg_path.clone())
            .or_default()
            .push(target.entry_name.clone());
    }
    // Big backgrounds by pack name, and the keys each pack serves.
    let mut large: std::collections::BTreeMap<String, MemVfs> = Default::default();
    let mut keys: Vec<(String, String)> = Vec::new();
    for path in files.list("") {
        let Some(names) = keep.get(&fr3_vfs::normalize_game_path(&path)) else {
            continue;
        };
        let bytes = files.read_unpacked(&path).map_err(|e| e.to_string())?;
        files.insert(&path, trim_pcg(&bytes, names, |e| !large_graphic(e))?);
        let pcg = fr3_formats::pcg::parse_pcg(&bytes).map_err(|e| e.to_string())?;
        for entry in pcg.entries.iter().filter(|e| large_graphic(e)) {
            let wanted: Vec<&UiTextureTarget> = ui
                .assets
                .used_textures()
                .iter()
                .filter(|t| {
                    t.pcg_path == fr3_vfs::normalize_game_path(&path) && t.entry_name.eq_ignore_ascii_case(&entry.name)
                })
                .collect();
            if wanted.is_empty() {
                continue;
            }
            let pack = if wanted.iter().any(|t| title.contains(&t.registered_key)) {
                UI_TITLE_PACK.to_owned()
            } else {
                format!("ui-bg-{}.pak", entry.name.to_lowercase())
            };
            let one = trim_pcg(&bytes, &[entry.name.to_string()], large_graphic)?;
            large
                .entry(pack.clone())
                .or_default()
                .insert(&crate::ui::assets::large_path(&entry.name, &path), one);
            for target in wanted {
                keys.push((target.registered_key.clone(), pack.clone()));
            }
        }
    }
    let mut out = vec![(UI_PACK.to_owned(), write_pack(&files, false, level)?, files)];
    for (name, files) in large {
        out.push((name, write_pack(&files, false, level)?, files));
    }
    keys.sort();
    keys.dedup();
    Ok((
        out.into_iter().map(|(name, pack, files)| (name, files, pack)).collect(),
        keys,
    ))
}
