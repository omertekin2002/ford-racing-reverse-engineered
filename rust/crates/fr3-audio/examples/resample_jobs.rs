//! Writes resample jobs ([`fr3_audio::job`]) for the real game banks, each with the commands loading at the output
//! rate writes natively, for `compare/decoder_check.mjs` to run through the browser build's decoder worker
//! (`fr3-play/web/audio-decoder.js` and `fr3_audio_worklet.wasm`) and compare byte for byte.
//!
//! ```sh
//! cargo run --release -p fr3-audio --example resample_jobs -- jobs.bin [game dir]
//! ```
//!
//! The file is a list of records: a `u32` label length and the label, a `u32` job length and the job, a `u32`
//! length and the expected commands (all little-endian).

use std::path::PathBuf;

use fr3_audio::job::SOURCE_RATE;
use fr3_audio::{
    AudioControl, CommandWriter, load_effect_samples, load_engine_bank, load_engine_sounds, load_shared_audio,
    load_shared_loops, resample_job,
};
use fr3_vfs::{DirVfs, Vfs};

fn main() -> Result<(), String> {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "jobs.bin".to_owned()));
    let game = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| crate_dir.join("../../../game"));
    let vfs = DirVfs::open(&game).map_err(|e| format!("{}: {e}", game.display()))?;
    let read = || |path: &str| vfs.read_unpacked(path);
    let sounds = load_engine_sounds(&mut read())?;
    // The default car, the first few profiles in the file, the fallback bank and an unknown profile.
    let mut profiles: Vec<Option<String>> = vec![Some("ford_gt".to_owned())];
    profiles.extend(sounds.values().take(4).map(|r| Some(r.id.clone())));
    profiles.push(None);
    profiles.push(Some("no_such_profile".to_owned()));

    let mut file = Vec::new();
    let mut record = |label: String, source: &mut CommandWriter, expected: &mut CommandWriter, rate: u32| {
        let job = resample_job(rate, &source.take());
        for bytes in [label.as_bytes(), &job, &expected.take()] {
            file.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            file.extend_from_slice(bytes);
        }
    };
    for rate in [44_100, 48_000] {
        for profile in &profiles {
            let (mut source, mut expected) = (CommandWriter::default(), CommandWriter::default());
            source.set_engine_bank(load_engine_bank(&mut read(), &sounds, profile.as_deref(), SOURCE_RATE));
            expected.set_engine_bank(load_engine_bank(&mut read(), &sounds, profile.as_deref(), rate));
            record(
                format!("bank {profile:?} at {rate} Hz"),
                &mut source,
                &mut expected,
                rate,
            );
        }
        for (name, source_audio, expected_audio) in [
            (
                "whole",
                load_shared_audio(&mut read(), SOURCE_RATE),
                load_shared_audio(&mut read(), rate),
            ),
            (
                "loops",
                load_shared_loops(&mut read(), SOURCE_RATE),
                load_shared_loops(&mut read(), rate),
            ),
            (
                "effects",
                load_effect_samples(&mut read(), SOURCE_RATE),
                load_effect_samples(&mut read(), rate),
            ),
        ] {
            let (mut source, mut expected) = (CommandWriter::default(), CommandWriter::default());
            source.set_shared_audio(source_audio);
            expected.set_shared_audio(expected_audio);
            record(format!("shared {name} at {rate} Hz"), &mut source, &mut expected, rate);
        }
    }
    std::fs::write(&out, &file).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("wrote {} ({:.1} MB)", out.display(), file.len() as f64 / 1e6);
    Ok(())
}
