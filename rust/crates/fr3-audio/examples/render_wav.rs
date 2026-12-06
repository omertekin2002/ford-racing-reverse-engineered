//! Renders the scripted drive of `compare/drive_script.json` with the real game banks to a 32-bit float stereo WAV,
//! offline, as `compare/ts_render.mjs` renders it with the TypeScript engine in Chromium.
//!
//! ```sh
//! cargo run --release -p fr3-audio --example render_wav -- [--procedural] [out.wav] [game dir] [script.json]
//! ```
//!
//! `--procedural` sets no samples, so every voice takes its procedural fallback (motor oscillators, filtered-noise
//! wind and skid, synthesized boost and impact).
//!
//! Updates apply at the same frames as the TypeScript harness's `OfflineAudioContext.suspend(k / updateHz)`, which
//! Chromium rounds to a 128-frame render quantum.

use std::path::PathBuf;

use fr3_audio::{
    AudioControl, AudioEngine, CommandWriter, CountdownStep, DrivingAudioState, TyreSurface, load_engine_bank,
    load_engine_sounds, load_shared_audio,
};
use fr3_vfs::{DirVfs, Vfs};
use serde_json::Value;

/// The render quantum Chromium aligns `suspend()` to.
const RENDER_QUANTUM: u64 = 128;

/// Linear interpolation over `[[time, value], ...]`, held outside the keyframes.
fn track(keys: &Value, time: f64) -> f64 {
    let keys: Vec<(f64, f64)> = keys
        .as_array()
        .expect("track array")
        .iter()
        .map(|k| (k[0].as_f64().unwrap(), k[1].as_f64().unwrap()))
        .collect();
    if time <= keys[0].0 {
        return keys[0].1;
    }
    for pair in keys.windows(2) {
        let ((t0, v0), (t1, v1)) = (pair[0], pair[1]);
        if time < t1 {
            return v0 + (v1 - v0) * (time - t0) / (t1 - t0);
        }
    }
    keys[keys.len() - 1].1
}

fn surface(steps: &Value, time: f64) -> TyreSurface {
    let mut name = "asphalt";
    for step in steps.as_array().expect("surface array") {
        if step[0].as_f64().unwrap() <= time {
            name = step[1].as_str().unwrap();
        }
    }
    TyreSurface::from_name(name).expect("surface name")
}

/// The first frame at or after `time` on a render quantum boundary.
pub fn quantized_frame(time: f64, sample_rate: f64) -> u64 {
    let frame = (time * sample_rate).round() as u64;
    frame.div_ceil(RENDER_QUANTUM) * RENDER_QUANTUM
}

fn write_wav(path: &PathBuf, sample_rate: u32, samples: &[f32]) -> std::io::Result<()> {
    let data_len = (samples.len() * 4) as u32;
    let mut bytes = Vec::with_capacity(44 + samples.len() * 4);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 8).to_le_bytes());
    bytes.extend_from_slice(&8u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, bytes)
}

fn main() -> Result<(), String> {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // `--procedural` loads no samples, so every sound takes the engine's procedural fallback.
    let procedural = std::env::args().any(|arg| arg == "--procedural");
    // `--commands FILE` also writes the same calls as `fr3_audio::remote` command batches, each after the frame it
    // applies at (`u32` frame, `u32` length, the bytes), for `compare/worklet_render.mjs` to play through the
    // browser build's audio worklet.
    let all: Vec<String> = std::env::args().skip(1).collect();
    let commands_path = all
        .iter()
        .position(|a| a == "--commands")
        .and_then(|i| all.get(i + 1))
        .map(PathBuf::from);
    let mut args = all
        .clone()
        .into_iter()
        .enumerate()
        .filter(|(i, arg)| arg != "--procedural" && arg != "--commands" && !(*i > 0 && all[i - 1] == "--commands"))
        .map(|(_, arg)| arg);
    let out = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("rust-drive.wav"));
    let game = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| crate_dir.join("../../../game"));
    let script_path = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| crate_dir.join("compare/drive_script.json"));

    let script: Value = serde_json::from_str(
        &std::fs::read_to_string(&script_path).map_err(|e| format!("{}: {e}", script_path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", script_path.display()))?;
    let sample_rate = script["sampleRate"].as_u64().unwrap() as u32;
    let rate = f64::from(sample_rate);
    let duration = script["duration"].as_f64().unwrap();
    let update_hz = script["updateHz"].as_f64().unwrap();
    let sound_type = script["carSoundType"].as_str().unwrap();

    let vfs = DirVfs::open(&game).map_err(|e| format!("{}: {e}", game.display()))?;
    let mut read = |path: &str| vfs.read_unpacked(path);
    let engine_sounds = load_engine_sounds(&mut read)?;
    let bank = load_engine_bank(&mut read, &engine_sounds, Some(sound_type), sample_rate).ok_or("no engine bank")?;
    let shared = load_shared_audio(&mut read, sample_rate);
    for layer in &bank.layers {
        eprintln!(
            "layer {:?}: {} Hz × {} ch, {} frames, reference {} rpm, max gain {:?}, loop {:?}",
            layer.role,
            layer.sample.pcm.sample_rate,
            layer.sample.pcm.channels,
            layer.sample.pcm.frames(),
            layer.reference_rpm,
            layer.max_gain,
            layer.sample.loop_seconds()
        );
    }
    eprintln!(
        "wind {}, skid {}, collision {}, boost {}",
        shared.wind.is_some(),
        shared.skid.is_some(),
        shared.collision.is_some(),
        shared.boost.is_some()
    );

    let started = std::time::Instant::now();
    let mut engine = AudioEngine::new(sample_rate);
    let mut writer = CommandWriter::default();
    let mut batches: Vec<u8> = Vec::new();
    let mut flush = |writer: &mut CommandWriter, frame: u64| {
        let bytes = writer.take();
        if !bytes.is_empty() {
            batches.extend_from_slice(&(frame as u32).to_le_bytes());
            batches.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            batches.extend_from_slice(&bytes);
        }
    };
    if !procedural {
        for target in [&mut engine as &mut dyn AudioControl, &mut writer] {
            target.set_shared_audio(shared.clone());
            target.set_engine_bank(Some(bank.clone()));
        }
        flush(&mut writer, 0);
    }

    let total_frames = (duration * rate).round() as u64;
    let updates = (duration * update_hz).round() as u64;
    let mut output = vec![0.0f32; total_frames as usize * 2];
    let mut rendered = 0u64;
    let tracks = &script["tracks"];
    let events = script["events"].as_array().expect("events");
    for k in 0..updates {
        let time = k as f64 / update_hz;
        let at = quantized_frame(time, rate).min(total_frames);
        engine.render_stereo(&mut output[rendered as usize * 2..at as usize * 2]);
        rendered = at;
        for target in [&mut engine as &mut dyn AudioControl, &mut writer] {
            target.update(DrivingAudioState {
                rpm: track(&tracks["rpm"], time),
                idle_rpm: script["idleRpm"].as_f64().unwrap(),
                redline_rpm: script["redlineRpm"].as_f64().unwrap(),
                throttle: track(&tracks["throttle"], time),
                speed_mps: track(&tracks["speedMps"], time),
                tyre_slip: track(&tracks["tyreSlip"], time),
                surface: surface(&script["surface"], time),
            });
            for event in events {
                if (event["time"].as_f64().unwrap() * update_hz).round() as u64 != k {
                    continue;
                }
                match event["type"].as_str().unwrap() {
                    "countdown" => target.play_countdown(match event["step"].as_str().unwrap() {
                        "3" => CountdownStep::Three,
                        "2" => CountdownStep::Two,
                        "1" => CountdownStep::One,
                        _ => CountdownStep::Go,
                    }),
                    "gearShift" => target.play_gear_shift(),
                    "boost" => target.play_boost(),
                    "collision" => target.play_collision(event["impulse"].as_f64().unwrap()),
                    other => return Err(format!("unknown event {other}")),
                }
            }
        }
        flush(&mut writer, at);
    }
    engine.render_stereo(&mut output[rendered as usize * 2..]);
    let elapsed = started.elapsed();
    write_wav(&out, sample_rate, &output).map_err(|e| format!("{}: {e}", out.display()))?;
    if let Some(path) = &commands_path {
        std::fs::write(path, &batches).map_err(|e| format!("{}: {e}", path.display()))?;
        eprintln!(
            "wrote {} ({:.2} MB of commands)",
            path.display(),
            batches.len() as f64 / 1e6
        );
    }
    let peak = output.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    eprintln!(
        "wrote {} ({total_frames} frames, peak {peak:.3}); rendered {duration} s in {:.1} ms",
        out.display(),
        elapsed.as_secs_f64() * 1e3
    );
    Ok(())
}
