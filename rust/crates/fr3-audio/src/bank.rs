//! Which samples the game plays: the bank selection of `engine/src/app.ts` (`resolveEngineLayerRole`,
//! `defaultReferenceRpmForRole`, `resolveCarEngineSound`, `resolveGenEngineRole`, `pickGenEngineAuxEntries`,
//! `pickWindEntry`, `pickSkidEntry`, `pickCollisionEntry`, `pickBoostEntry`, `surfaceToTyreSurface`,
//! `countdownStepSound`) and its loaders (`loadSharedAudioOnce`, `loadEngineBankForCar`), over a caller's file reader.

use std::fmt::Display;
use std::sync::Arc;

use fr3_formats::databases::grammar::is_js_whitespace;
use fr3_formats::databases::{Database, EngineSoundRecord, decode_database_text, parse_engine_sound_database};
use fr3_formats::spc::{SpcBank, SpcEntry, parse_spc};
use fr3_formats::text::to_lower_case;

use crate::engine::{AudioEngine, CountdownStep, Effect, EngineBank, EngineLayer, EngineLayerRole, TyreSurface};
use crate::sample::{AudioSample, Pcm, SampleLoop};

/// The engine sound profiles.
pub const ENGINE_SOUNDS_PATH: &str = "DATA/ASCII/ENGSND.DAT";
/// The bank a car without a usable `ENGSND.DAT` profile uses.
pub const DEFAULT_ENGINE_BANK_PATH: &str = "SND/ENGINE1.SPC";
/// The shared turbo / supercharger / gearbox whine / wind samples.
pub const GEN_ENGINE_SPC_PATH: &str = "SND/GEN_ENG.SPC";
/// The tyre skid samples.
pub const TYRES_SPC_PATH: &str = "SND/TYRES.SPC";
/// The impact and boost samples.
pub const MISC_SPC_PATH: &str = "SND/misc.spc";

const POSITIONAL_ROLES: [EngineLayerRole; 5] = [
    EngineLayerRole::HighLoaded,
    EngineLayerRole::HighUnloaded,
    EngineLayerRole::LowLoaded,
    EngineLayerRole::LowUnloaded,
    EngineLayerRole::Tickover,
];

/// `resolveEngineLayerRole`: matches an SPC entry name (case-insensitively) to a layer role, falling back to FR3's
/// SPC order at `index` (TypeScript passes −1, here `None`, for no fallback).
pub fn resolve_engine_layer_role(entry_name: &str, index: Option<usize>) -> Option<EngineLayerRole> {
    let upper = entry_name.to_uppercase();
    for (needle, role) in [
        ("HIGH_LOADED", EngineLayerRole::HighLoaded),
        ("HIGH_UNLOADED", EngineLayerRole::HighUnloaded),
        ("LOW_LOADED", EngineLayerRole::LowLoaded),
        ("LOW_UNLOADED", EngineLayerRole::LowUnloaded),
        ("TICKOVER", EngineLayerRole::Tickover),
        ("SUPERCHARGER", EngineLayerRole::Supercharger),
        ("TURBO", EngineLayerRole::Turbo),
        ("GEARBOX_WHINE", EngineLayerRole::GearboxWhine),
    ] {
        if upper.contains(needle) {
            return Some(role);
        }
    }
    index.and_then(|index| POSITIONAL_ROLES.get(index).copied())
}

/// `defaultReferenceRpmForRole`: the recorded RPM assumed when `ENGSND.DAT` gives no `START_RPM`.
pub fn default_reference_rpm_for_role(role: EngineLayerRole) -> f64 {
    match role {
        EngineLayerRole::Tickover => 1800.0,
        EngineLayerRole::LowUnloaded | EngineLayerRole::LowLoaded => 3500.0,
        EngineLayerRole::HighUnloaded | EngineLayerRole::HighLoaded => 6200.0,
        EngineLayerRole::Supercharger => 3000.0,
        EngineLayerRole::Turbo | EngineLayerRole::GearboxWhine => 4000.0,
    }
}

/// `resolveCarEngineSound`: a car's engine bank path and `ENGSND.DAT` profile from its `CAR_SOUND_TYPE`, falling
/// back to `SND/ENGINE1.SPC`.
pub fn resolve_car_engine_sound<'a>(
    car_sound_type: Option<&str>,
    engine_sounds: &'a Database<EngineSoundRecord>,
) -> (String, Option<&'a EngineSoundRecord>) {
    let record = car_sound_type
        .filter(|sound_type| !sound_type.is_empty())
        .and_then(|sound_type| engine_sounds.get(&to_lower_case(sound_type)));
    let bank = record
        .map(|record| record.bank.trim_matches(is_js_whitespace))
        .unwrap_or("");
    let path = if bank.is_empty() {
        DEFAULT_ENGINE_BANK_PATH.to_owned()
    } else {
        format!("SND/{bank}.SPC")
    };
    (path, record)
}

/// TypeScript's `GenEngineSampleRole`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GenEngineRole {
    Turbo,
    Supercharger,
    GearboxWhine,
    Wind,
}

impl GenEngineRole {
    /// The engine layer role of an auxiliary sample (`None` for wind).
    pub fn layer_role(self) -> Option<EngineLayerRole> {
        match self {
            GenEngineRole::Turbo => Some(EngineLayerRole::Turbo),
            GenEngineRole::Supercharger => Some(EngineLayerRole::Supercharger),
            GenEngineRole::GearboxWhine => Some(EngineLayerRole::GearboxWhine),
            GenEngineRole::Wind => None,
        }
    }
}

/// `resolveGenEngineRole`: strictly matches an SND/GEN_ENG.SPC entry name to its role, with no positional fallback.
pub fn resolve_gen_engine_role(entry_name: &str) -> Option<GenEngineRole> {
    let upper = entry_name.to_uppercase();
    if upper.contains("SUPERCHARGER") {
        Some(GenEngineRole::Supercharger)
    } else if upper.contains("TURBO") {
        Some(GenEngineRole::Turbo)
    } else if upper.contains("GEARBOX_WHINE") {
        Some(GenEngineRole::GearboxWhine)
    } else if upper.contains("WIND") {
        Some(GenEngineRole::Wind)
    } else {
        None
    }
}

/// `pickGenEngineAuxEntries`: the GEN_ENG.SPC entries (turbo, supercharger, gearbox whine) a profile asks for and
/// its own bank lacks, first match per role, in bank order.
pub fn pick_gen_engine_aux_entries<'e, 'a>(
    entries: &'e [SpcEntry<'a>],
    record: Option<&EngineSoundRecord>,
    present_roles: &[EngineLayerRole],
) -> Vec<(EngineLayerRole, &'e SpcEntry<'a>)> {
    let Some(record) = record else {
        return Vec::new();
    };
    let mut wanted: Vec<EngineLayerRole> = Vec::new();
    for sample in &record.samples {
        if let Some(role) = resolve_gen_engine_role(&sample.sample_type).and_then(GenEngineRole::layer_role)
            && !present_roles.contains(&role)
            && !wanted.contains(&role)
        {
            wanted.push(role);
        }
    }
    let mut picked = Vec::new();
    for entry in entries {
        let Some(role) = resolve_gen_engine_role(entry.name).and_then(GenEngineRole::layer_role) else {
            continue;
        };
        if let Some(at) = wanted.iter().position(|&w| w == role) {
            wanted.remove(at);
            picked.push((role, entry));
        }
    }
    picked
}

fn find_containing<'e, 'a>(entries: &'e [SpcEntry<'a>], needle: &str) -> Option<&'e SpcEntry<'a>> {
    entries.iter().find(|entry| entry.name.to_uppercase().contains(needle))
}

/// `pickWindEntry`: the looped wind sample of SND/GEN_ENG.SPC.
pub fn pick_wind_entry<'e, 'a>(entries: &'e [SpcEntry<'a>]) -> Option<&'e SpcEntry<'a>> {
    entries
        .iter()
        .find(|entry| resolve_gen_engine_role(entry.name) == Some(GenEngineRole::Wind))
}

/// `pickSkidEntry`: the primary tyre skid loop of SND/TYRES.SPC.
pub fn pick_skid_entry<'e, 'a>(entries: &'e [SpcEntry<'a>]) -> Option<&'e SpcEntry<'a>> {
    ["SQUEAL", "SQUEAK", "SQUALL", "SKID"]
        .iter()
        .find_map(|needle| find_containing(entries, needle))
        .or_else(|| entries.first())
}

/// `pickCollisionEntry`: the primary impact sample of SND/misc.spc.
pub fn pick_collision_entry<'e, 'a>(entries: &'e [SpcEntry<'a>]) -> Option<&'e SpcEntry<'a>> {
    ["MEDIUM1", "HEAVY1", "MEDIUM", "HEAVY", "LIGHT", "CRASH"]
        .iter()
        .find_map(|needle| find_containing(entries, needle))
}

/// `pickBoostEntry`: the boost sample of SND/misc.spc.
pub fn pick_boost_entry<'e, 'a>(entries: &'e [SpcEntry<'a>]) -> Option<&'e SpcEntry<'a>> {
    find_containing(entries, "BOOST")
}

/// `surfaceToTyreSurface`: the skid sound for a `SURFACE.DAT` surface name.
pub fn surface_to_tyre_surface(surface_name: &str) -> TyreSurface {
    let s = surface_name.to_lowercase();
    if s.contains("grass") {
        TyreSurface::Grass
    } else if s.contains("gravel") || s.contains("stone") {
        TyreSurface::Gravel
    } else if s.contains("sand") {
        TyreSurface::Sand
    } else if s.contains("mud") || s.contains("dirt") {
        TyreSurface::Dirt
    } else if s.contains("snow") || s.contains("ice") {
        TyreSurface::Ice
    } else if s.contains("wet") || s.contains("stream") {
        TyreSurface::Wet
    } else {
        TyreSurface::Asphalt
    }
}

/// `countdownStepSound`: the sound of a countdown chain step (0 → "3", 1 → "2", 2 → "1", 3 → "GO", clamped).
pub fn countdown_step_sound(step: i32) -> CountdownStep {
    [
        CountdownStep::Three,
        CountdownStep::Two,
        CountdownStep::One,
        CountdownStep::Go,
    ][step.clamp(0, 3) as usize]
}

/// Reads and parses `ENGSND.DAT`.
pub fn load_engine_sounds<E: Display>(
    read: &mut impl FnMut(&str) -> Result<Vec<u8>, E>,
) -> Result<Database<EngineSoundRecord>, String> {
    let bytes = read(ENGINE_SOUNDS_PATH).map_err(|e| format!("{ENGINE_SOUNDS_PATH}: {e}"))?;
    parse_engine_sound_database(&decode_database_text(&bytes)).map_err(|e| format!("{ENGINE_SOUNDS_PATH}: {e}"))
}

/// Every game file the audio may read, for packing the browser build: `ENGSND.DAT`, the shared banks, the default
/// engine bank and every bank a profile names (deduplicated case-insensitively, in that order).
pub fn audio_file_paths(engine_sounds: &Database<EngineSoundRecord>) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    let mut push = |path: String| {
        if !paths.iter().any(|p| p.eq_ignore_ascii_case(&path)) {
            paths.push(path);
        }
    };
    for path in [
        ENGINE_SOUNDS_PATH,
        TYRES_SPC_PATH,
        MISC_SPC_PATH,
        GEN_ENGINE_SPC_PATH,
        DEFAULT_ENGINE_BANK_PATH,
    ] {
        push(path.to_owned());
    }
    for record in engine_sounds.values() {
        push(resolve_car_engine_sound(Some(&record.id), engine_sounds).0);
    }
    paths
}

/// The entries of the SPC bank at `path` that the audio can play, as table indexes in bank order: the skid loop of
/// TYRES.SPC, the impact and boost samples of misc.spc, the wind and the first turbo, supercharger and gearbox whine
/// of GEN_ENG.SPC, and, in any bank a profile (or the default) names, every entry that gets a layer role. A bank with
/// several of these uses keeps the union. Every pick is by name except two fallbacks, the skid's first entry and the
/// first five layers' positions, and those entries stay first, so [`load_shared_audio`] and [`load_engine_bank`] pick
/// the same samples from a bank cut down to these entries (with `fr3_formats::spc::write_spc_subset`).
pub fn used_spc_entries(path: &str, bank: &SpcBank<'_>, engine_sounds: &Database<EngineSoundRecord>) -> Vec<usize> {
    let entries = &bank.entries;
    let index_of = |entry: &SpcEntry<'_>| entries.iter().position(|e| std::ptr::eq(e, entry));
    let mut keep: Vec<usize> = Vec::new();
    if path.eq_ignore_ascii_case(TYRES_SPC_PATH) {
        keep.extend(pick_skid_entry(entries).and_then(index_of));
    }
    if path.eq_ignore_ascii_case(MISC_SPC_PATH) {
        keep.extend(pick_collision_entry(entries).and_then(index_of));
        keep.extend(pick_boost_entry(entries).and_then(index_of));
    }
    if path.eq_ignore_ascii_case(GEN_ENGINE_SPC_PATH) {
        keep.extend(pick_wind_entry(entries).and_then(index_of));
        for role in [
            GenEngineRole::Turbo,
            GenEngineRole::Supercharger,
            GenEngineRole::GearboxWhine,
        ] {
            keep.extend(
                entries
                    .iter()
                    .position(|e| resolve_gen_engine_role(e.name) == Some(role)),
            );
        }
    }
    let engine_bank = path.eq_ignore_ascii_case(DEFAULT_ENGINE_BANK_PATH)
        || engine_sounds.values().any(|record| {
            resolve_car_engine_sound(Some(&record.id), engine_sounds)
                .0
                .eq_ignore_ascii_case(path)
        });
    if engine_bank {
        keep.extend(
            entries
                .iter()
                .enumerate()
                .filter(|(index, entry)| resolve_engine_layer_role(entry.name, Some(*index)).is_some())
                .map(|(index, _)| index),
        );
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// The shared samples `loadSharedAudioOnce` sets: wind (GEN_ENG.SPC), tyre skid (TYRES.SPC), and the collision and
/// boost one-shots (misc.spc). A missing or unreadable bank leaves its sounds procedural.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SharedAudio {
    pub wind: Option<AudioSample>,
    pub skid: Option<AudioSample>,
    pub collision: Option<Arc<Pcm>>,
    pub boost: Option<Arc<Pcm>>,
}

fn with_bank<T, E>(
    read: &mut impl FnMut(&str) -> Result<Vec<u8>, E>,
    path: &str,
    use_bank: impl FnOnce(&SpcBank<'_>) -> T,
) -> Option<T> {
    let bytes = read(path).ok()?;
    let bank = parse_spc(&bytes).ok()?;
    Some(use_bank(&bank))
}

/// `loadSharedAudioOnce`'s sample selection, decoded at `sample_rate` (the output's, as `decodeAudioData` decodes at
/// its context's rate): [`load_shared_loops`] and [`load_effect_samples`] together.
pub fn load_shared_audio<E>(read: &mut impl FnMut(&str) -> Result<Vec<u8>, E>, sample_rate: u32) -> SharedAudio {
    let loops = load_shared_loops(read, sample_rate);
    SharedAudio {
        wind: loops.wind,
        skid: loops.skid,
        ..load_effect_samples(read, sample_rate)
    }
}

/// The looped shared samples: wind (GEN_ENG.SPC) and tyre skid (TYRES.SPC).
pub fn load_shared_loops<E>(read: &mut impl FnMut(&str) -> Result<Vec<u8>, E>, sample_rate: u32) -> SharedAudio {
    let wind = with_bank(read, GEN_ENGINE_SPC_PATH, |bank| {
        pick_wind_entry(&bank.entries).and_then(|entry| decode_sample(entry, sample_rate))
    })
    .flatten();
    let skid = with_bank(read, TYRES_SPC_PATH, |bank| {
        pick_skid_entry(&bank.entries).and_then(|entry| decode_sample(entry, sample_rate))
    })
    .flatten();
    SharedAudio {
        wind,
        skid,
        ..SharedAudio::default()
    }
}

/// The one-shot shared samples: the collision and boost of misc.spc. The browser fetches misc.spc after the race has
/// started (it is only heard on an impact or a boost), so these load on their own.
pub fn load_effect_samples<E>(read: &mut impl FnMut(&str) -> Result<Vec<u8>, E>, sample_rate: u32) -> SharedAudio {
    let (collision, boost) = with_bank(read, MISC_SPC_PATH, |bank| {
        let decode = |entry: Option<&SpcEntry<'_>>| {
            entry
                .and_then(|entry| Pcm::decode(&entry.wave))
                .map(|pcm| Arc::new(pcm.resampled(sample_rate)))
        };
        (
            decode(pick_collision_entry(&bank.entries)),
            decode(pick_boost_entry(&bank.entries)),
        )
    })
    .unwrap_or_default();
    SharedAudio {
        collision,
        boost,
        ..SharedAudio::default()
    }
}

/// An entry's sample with its first `smpl` loop, decoded at `sample_rate`.
fn decode_sample(entry: &SpcEntry<'_>, sample_rate: u32) -> Option<AudioSample> {
    let pcm = Pcm::decode(&entry.wave)?.resampled(sample_rate);
    Some(AudioSample {
        pcm: Arc::new(pcm),
        loop_points: SampleLoop::from_wave(&entry.wave),
    })
}

/// One layer as `loadEngineBankForCar` builds it: `START_RPM` and `SOUND_SAMPLE_MAX_VOLUME` from the profile's
/// sample of the same role (the last one, as a `Map` keeps it), else the role's default and full volume.
fn engine_layer(
    role: EngineLayerRole,
    entry: &SpcEntry<'_>,
    record: Option<&EngineSoundRecord>,
    sample_rate: u32,
) -> Option<EngineLayer> {
    let sample = decode_sample(entry, sample_rate)?;
    let info = record.and_then(|record| {
        record
            .samples
            .iter()
            .rev()
            .find(|s| resolve_engine_layer_role(&s.sample_type, None) == Some(role))
    });
    let reference_rpm = match info {
        Some(info) if info.start_rpm.is_finite() && info.start_rpm > 0.0 => info.start_rpm,
        _ => default_reference_rpm_for_role(role),
    };
    let max_gain = match info {
        Some(info) if info.max_volume.is_finite() => info.max_volume.clamp(0.0, 1.0),
        _ => 1.0,
    };
    Some(EngineLayer {
        role,
        sample,
        reference_rpm,
        max_gain: Some(max_gain),
    })
}

/// `loadEngineBankForCar`: the car's engine bank (or `SND/ENGINE1.SPC` when its bank cannot be read), each entry as
/// the layer its name or position says, plus the GEN_ENG.SPC turbo / supercharger / gearbox whine samples its profile
/// asks for and its bank lacks, decoded at `sample_rate`. `None` when no layer could be built.
pub fn load_engine_bank<E>(
    read: &mut impl FnMut(&str) -> Result<Vec<u8>, E>,
    engine_sounds: &Database<EngineSoundRecord>,
    car_sound_type: Option<&str>,
    sample_rate: u32,
) -> Option<EngineBank> {
    let (bank_path, record) = resolve_car_engine_sound(car_sound_type, engine_sounds);
    let mut read_bank = |path: &str| read(path).ok().filter(|bytes| parse_spc(bytes).is_ok());
    let bytes = read_bank(&bank_path).or_else(|| {
        if bank_path.eq_ignore_ascii_case(DEFAULT_ENGINE_BANK_PATH) {
            None
        } else {
            read_bank(DEFAULT_ENGINE_BANK_PATH)
        }
    })?;
    let bank = parse_spc(&bytes).ok()?;
    let mut layers: Vec<EngineLayer> = bank
        .entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let role = resolve_engine_layer_role(entry.name, Some(index))?;
            engine_layer(role, entry, record, sample_rate)
        })
        .collect();
    if !layers.is_empty() && record.is_some() {
        let present: Vec<EngineLayerRole> = layers.iter().map(|layer| layer.role).collect();
        if let Some(extra) = with_bank(read, GEN_ENGINE_SPC_PATH, |gen_bank| {
            pick_gen_engine_aux_entries(&gen_bank.entries, record, &present)
                .into_iter()
                .filter_map(|(role, entry)| engine_layer(role, entry, record, sample_rate))
                .collect::<Vec<_>>()
        }) {
            layers.extend(extra);
        }
    }
    if layers.is_empty() {
        return None;
    }
    let pitch = record
        .map(|record| record.pitch_modifier)
        .filter(|pitch| pitch.is_finite() && *pitch > 0.0)
        .unwrap_or(1.0);
    Some(EngineBank {
        layers,
        pitch_multiplier: Some(pitch),
    })
}

impl AudioEngine {
    /// Sets what [`load_shared_audio`] found, as `loadSharedAudioOnce` does.
    pub fn set_shared_audio(&mut self, shared: SharedAudio) {
        if shared.wind.is_some() {
            self.set_wind_sample(shared.wind);
        }
        if shared.skid.is_some() {
            self.set_skid_sample(shared.skid);
        }
        if shared.collision.is_some() {
            self.set_effect_sample(Effect::Collision, shared.collision);
        }
        if shared.boost.is_some() {
            self.set_effect_sample(Effect::Boost, shared.boost);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_roles_by_name_then_position() {
        assert_eq!(
            resolve_engine_layer_role("ENGINE_SAMPLE_TYPE_low_loaded", Some(0)),
            Some(EngineLayerRole::LowLoaded)
        );
        assert_eq!(
            resolve_engine_layer_role("whatever", Some(4)),
            Some(EngineLayerRole::Tickover)
        );
        assert_eq!(resolve_engine_layer_role("whatever", Some(5)), None);
        assert_eq!(resolve_engine_layer_role("whatever", None), None);
        // HIGH_LOADED is tested before TURBO, as in TypeScript.
        assert_eq!(
            resolve_engine_layer_role("TURBO_HIGH_LOADED", None),
            Some(EngineLayerRole::HighLoaded)
        );
        assert_eq!(
            resolve_gen_engine_role("turbo_supercharger"),
            Some(GenEngineRole::Supercharger)
        );
        assert_eq!(resolve_gen_engine_role("tickover"), None);
    }

    #[test]
    fn surfaces_and_countdown() {
        assert_eq!(surface_to_tyre_surface("GRASS_VERGE"), TyreSurface::Grass);
        assert_eq!(surface_to_tyre_surface("Stone"), TyreSurface::Gravel);
        assert_eq!(surface_to_tyre_surface("mud"), TyreSurface::Dirt);
        assert_eq!(surface_to_tyre_surface("snowbank"), TyreSurface::Ice);
        assert_eq!(surface_to_tyre_surface("streambed"), TyreSurface::Wet);
        assert_eq!(surface_to_tyre_surface("tarmac"), TyreSurface::Asphalt);
        assert_eq!(countdown_step_sound(-3), CountdownStep::Three);
        assert_eq!(countdown_step_sound(2), CountdownStep::One);
        assert_eq!(countdown_step_sound(9), CountdownStep::Go);
    }
}
