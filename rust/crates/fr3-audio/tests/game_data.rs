//! The bank selection against the real game files (skipped when `../game` is absent), checked against what the
//! TypeScript loader picks (`compare/ts_render.mjs` logs the same choices).

use std::path::PathBuf;

use fr3_audio::bank::{
    DEFAULT_ENGINE_BANK_PATH, GEN_ENGINE_SPC_PATH, MISC_SPC_PATH, TYRES_SPC_PATH, pick_boost_entry,
    pick_collision_entry, pick_gen_engine_aux_entries, pick_skid_entry, pick_wind_entry, resolve_car_engine_sound,
    resolve_engine_layer_role,
};
use fr3_audio::{
    AudioEngine, EngineLayerRole, audio_file_paths, load_engine_bank, load_engine_sounds, load_shared_audio,
};
use fr3_formats::spc::parse_spc;
use fr3_vfs::{DirVfs, Vfs};

fn game() -> Option<DirVfs> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !dir.join("SND").is_dir() {
        eprintln!("skipping: no game files at {}", dir.display());
        return None;
    }
    Some(DirVfs::open(dir).unwrap())
}

#[test]
fn shared_samples_are_the_typescript_picks() {
    let Some(vfs) = game() else { return };
    let names = |path: &str, pick: fn(&[fr3_formats::spc::SpcEntry<'_>]) -> Option<String>| {
        let bytes = vfs.read_unpacked(path).unwrap();
        pick(&parse_spc(&bytes).unwrap().entries)
    };
    assert_eq!(
        names(GEN_ENGINE_SPC_PATH, |e| pick_wind_entry(e).map(|e| e.name.to_owned())).as_deref(),
        Some("ENGINE_SAMPLE_TYPE_WIND")
    );
    assert_eq!(
        names(TYRES_SPC_PATH, |e| pick_skid_entry(e).map(|e| e.name.to_owned())).as_deref(),
        Some("TYRE_SAMPLE_TYPE_SQUEAL")
    );
    assert_eq!(
        names(MISC_SPC_PATH, |e| pick_collision_entry(e).map(|e| e.name.to_owned())).as_deref(),
        Some("ANY_SAMPLE_TYPE_MEDIUM1")
    );
    assert_eq!(
        names(MISC_SPC_PATH, |e| pick_boost_entry(e).map(|e| e.name.to_owned())).as_deref(),
        Some("ANY_SAMPLE_TYPE_BOOSTING")
    );
    let mut read = |path: &str| vfs.read_unpacked(path);
    let shared = load_shared_audio(&mut read, 48_000);
    assert!(shared.wind.is_some() && shared.skid.is_some() && shared.collision.is_some() && shared.boost.is_some());
    assert_eq!(shared.skid.unwrap().pcm.sample_rate, 48_000);
}

#[test]
fn ford_gt_bank_matches_typescript() {
    let Some(vfs) = game() else { return };
    let mut read = |path: &str| vfs.read_unpacked(path);
    let sounds = load_engine_sounds(&mut read).unwrap();
    let (path, record) = resolve_car_engine_sound(Some("ford_gt"), &sounds);
    assert_eq!(path, "SND/AI_Z06.SPC");
    let record = record.unwrap();
    let bank = load_engine_bank(&mut read, &sounds, Some("FORD_GT"), 48_000).unwrap();
    // As ts_render.mjs logs: role, reference RPM, max gain, loop.
    let summary: Vec<(EngineLayerRole, f64, Option<f64>)> = bank
        .layers
        .iter()
        .map(|l| (l.role, l.reference_rpm, l.max_gain))
        .collect();
    use EngineLayerRole::*;
    assert_eq!(
        summary,
        [
            (HighLoaded, 5802.0, Some(0.65)),
            (HighUnloaded, 5802.0, Some(0.6)),
            (LowLoaded, 5802.0, Some(0.65)),
            (LowUnloaded, 5802.0, Some(0.6)),
            (Tickover, 1800.0, Some(0.75)),
            (GearboxWhine, 4000.0, Some(0.6)),
            (Supercharger, 4000.0, Some(0.8)),
        ]
    );
    let whine = &bank.layers[5].sample;
    assert_eq!(
        whine
            .loop_points
            .map(|l| (l.loop_start_frame, l.loop_end_frame, l.sample_rate)),
        Some((0, 15_050, 22_050))
    );
    assert!(bank.layers[..5].iter().all(|l| l.sample.loop_points.is_none()));
    assert_eq!(bank.pitch_multiplier, Some(1.0));

    // The aux picks skip roles the car's own bank has.
    let gen_bytes = vfs.read_unpacked(GEN_ENGINE_SPC_PATH).unwrap();
    let gen_bank = parse_spc(&gen_bytes).unwrap();
    let all = pick_gen_engine_aux_entries(&gen_bank.entries, Some(record), &[]);
    assert_eq!(
        all.iter().map(|(role, _)| *role).collect::<Vec<_>>(),
        [GearboxWhine, Supercharger]
    );
    assert!(pick_gen_engine_aux_entries(&gen_bank.entries, Some(record), &[GearboxWhine, Supercharger]).is_empty());
    assert!(pick_gen_engine_aux_entries(&gen_bank.entries, None, &[]).is_empty());
}

#[test]
fn every_profile_and_the_fallback_load_and_play() {
    let Some(vfs) = game() else { return };
    let mut read = |path: &str| vfs.read_unpacked(path);
    let sounds = load_engine_sounds(&mut read).unwrap();
    let paths = audio_file_paths(&sounds);
    assert!(paths.iter().any(|p| p == DEFAULT_ENGINE_BANK_PATH));
    for path in &paths {
        assert!(vfs.read_unpacked(path).is_ok(), "{path} is listed but unreadable");
    }
    // An unknown sound type falls back to ENGINE1.SPC with positional roles and no aux layers.
    let fallback = load_engine_bank(&mut read, &sounds, Some("NO_SUCH_SOUND"), 44_100).unwrap();
    let engine1_bytes = vfs.read_unpacked(DEFAULT_ENGINE_BANK_PATH).unwrap();
    let engine1 = parse_spc(&engine1_bytes).unwrap();
    let expected: Vec<EngineLayerRole> = engine1
        .entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| resolve_engine_layer_role(e.name, Some(i)))
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(fallback.layers.iter().map(|l| l.role).collect::<Vec<_>>(), expected);
    assert_eq!(fallback.pitch_multiplier, Some(1.0));
    for record in sounds.values() {
        let bank = load_engine_bank(&mut read, &sounds, Some(&record.id), 22_050)
            .unwrap_or_else(|| panic!("{} has no engine bank", record.id));
        let mut engine = AudioEngine::new(22_050);
        engine.set_engine_bank(Some(bank));
        engine.update(fr3_audio::DrivingAudioState {
            rpm: 5000.0,
            idle_rpm: 900.0,
            redline_rpm: 7000.0,
            throttle: 1.0,
            ..Default::default()
        });
        let mut out = vec![0.0f32; 2 * 11_025];
        engine.render_stereo(&mut out);
        let rms = (out.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        assert!(rms > 1e-3 && rms < 1.0, "{}: rms {rms}", record.id);
    }
}

/// A resample job (what the browser's Web Worker runs) writes exactly the commands the game writes when it loads the
/// samples at the output's rate itself: every profile's engine bank, the fallback, and the shared samples whole or
/// in their two parts.
#[test]
fn resample_jobs_write_what_loading_at_the_output_rate_writes() {
    use fr3_audio::job::SOURCE_RATE;
    use fr3_audio::{
        AudioControl, CommandWriter, load_effect_samples, load_shared_loops, resample_job, run_resample_job,
    };

    let Some(vfs) = game() else { return };
    let mut read = |path: &str| vfs.read_unpacked(path);
    let sounds = load_engine_sounds(&mut read).unwrap();
    let mut profiles: Vec<Option<String>> = sounds.values().map(|r| Some(r.id.clone())).collect();
    profiles.push(None);
    profiles.push(Some("no_such_profile".to_owned()));
    let via_job = |rate: u32, write: &dyn Fn(&mut CommandWriter)| {
        let mut source = CommandWriter::default();
        write(&mut source);
        run_resample_job(&resample_job(rate, &source.take())).unwrap()
    };
    for rate in [44_100, 48_000] {
        for profile in &profiles {
            let mut direct = CommandWriter::default();
            direct.set_engine_bank(load_engine_bank(&mut read, &sounds, profile.as_deref(), rate));
            let job = via_job(rate, &|w| {
                let mut read = |path: &str| vfs.read_unpacked(path);
                w.set_engine_bank(load_engine_bank(&mut read, &sounds, profile.as_deref(), SOURCE_RATE));
            });
            assert_eq!(job, direct.take(), "profile {profile:?} at {rate} Hz");
        }
        type Read<'r> = &'r mut dyn FnMut(&str) -> Result<Vec<u8>, fr3_vfs::Error>;
        type Loader = fn(Read<'_>, u32) -> fr3_audio::SharedAudio;
        let loaders: [(&str, Loader); 3] = [
            ("whole", |mut r, rate| load_shared_audio(&mut r, rate)),
            ("loops", |mut r, rate| load_shared_loops(&mut r, rate)),
            ("effects", |mut r, rate| load_effect_samples(&mut r, rate)),
        ];
        for (name, load) in loaders {
            let mut direct = CommandWriter::default();
            direct.set_shared_audio(load(&mut read, rate));
            let job = via_job(rate, &|w| {
                let mut read = |path: &str| vfs.read_unpacked(path);
                w.set_shared_audio(load(&mut read, SOURCE_RATE));
            });
            assert_eq!(job, direct.take(), "shared {name} at {rate} Hz");
        }
    }
    // The two parts together are the whole.
    let whole = load_shared_audio(&mut read, 48_000);
    let (loops, effects) = (
        load_shared_loops(&mut read, 48_000),
        load_effect_samples(&mut read, 48_000),
    );
    assert_eq!((whole.wind, whole.skid), (loops.wind, loops.skid));
    assert_eq!((whole.collision, whole.boost), (effects.collision, effects.boost));
}
