//! The sum of all sounds of a race against Windows: `scripts/reference/probes/audio-effects_mix.py` gave the calls of a moving race to the voices of
//! dsound.dll itself (converter, matrix, effect), block by block of 10 ms. The port's device gets the same calls at the same places.

mod common;

use std::collections::HashMap;
use std::sync::Arc;

use fr3_audio::original::bank::Bank;
use fr3_audio::original::device::{Command, Device, Sample};
use fr3_audio::original::remote;

const RATE: u32 = 48_000;
/// The device of Windows mixes 10 ms at once.
const BLOCK: usize = 480;

/// Time and calls of each pass: 255, seconds as f64, the calls as bytes.
fn passes(mut bytes: &[u8]) -> Vec<(f64, Vec<Command>)> {
    let mut passes = Vec::new();
    while let Some((&tag, rest)) = bytes.split_first() {
        if tag == 255 {
            let (time, rest) = rest.split_first_chunk().unwrap();
            passes.push((f64::from_le_bytes(*time), Vec::new()));
            bytes = rest;
        } else {
            let command = remote::read(&mut bytes).unwrap();
            // music and announcer do not pass through these buffers
            if !matches!(command, Command::Stream(..)) {
                passes.last_mut().unwrap().1.push(command);
            }
        }
    }
    passes
}

/// What the port makes of the calls, as long as `frames`.
fn mixed(passes: Vec<(f64, Vec<Command>)>, frames: usize) -> Vec<[f32; 2]> {
    let start = passes[0].0;
    let mut passes = passes.into_iter().peekable();
    let mut device = Device::new(RATE);
    let mut out = vec![0.0; 2 * frames];
    for (block, out) in out.chunks_mut(2 * BLOCK).enumerate() {
        let now = (block * BLOCK) as f64;
        while let Some((_, calls)) = passes.next_if(|p| ((p.0 - start) * f64::from(RATE)).round() <= now) {
            calls.into_iter().for_each(|c| device.run(c));
        }
        device.render(out);
    }
    out.as_chunks::<2>().0.to_vec()
}

/// FNV-1a.
fn hash(bytes: impl Iterator<Item = u8>) -> u32 {
    bytes.fold(0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// Eight seconds of a race through the tunnels of JUNGC: 90 buffers, bumps, reverb that goes on and off. Every block of the sum has the bits of that of Windows.
#[test]
fn the_sum_of_a_race_is_that_of_windows() {
    let data = include_bytes!("data/audio-effects_mix.bin");
    let (length, rest) = data.split_first_chunk::<4>().unwrap();
    let (calls, want) = rest.split_at(u32::from_le_bytes(*length) as usize);
    let want = want.as_chunks::<4>().0;
    // the samples are those of the game's banks: a hash stands in their place
    let files = common::game_files();
    let mut samples: HashMap<u32, Arc<Sample>> = HashMap::new();
    let track = "SND/TRACK/PACIFIC/JUNGC";
    let mut banks: Vec<String> = [
        "UI", "GEN_ENG", "TYRES", "MISC", "AI_Z06", "BNG_V8D", "ENGINE4", "ENGINE6", "ENGINE9", "MODELT",
    ]
    .map(|name| format!("SND/{name}.SPC"))
    .into();
    banks.push(format!("{track}/STATIC/STATIC.SPC"));
    banks.push(format!("{track}/ANIMATED/ANIMATED.SPC"));
    for path in banks {
        for entry in Bank::load(&files, &path).unwrap().entries() {
            let sample = &entry.sample;
            samples.insert(hash(sample.pcm.iter().flat_map(|x| x.to_le_bytes())), sample.clone());
        }
    }
    let mut passes = passes(calls);
    for command in passes.iter_mut().flat_map(|p| &mut p.1) {
        if let Command::Sample(_, sample) = command {
            let [low, high] = sample.pcm[..] else { panic!("no hash") };
            let hash = u32::from(low as u16) | u32::from(high as u16) << 16;
            *sample = samples[&hash].clone();
        }
    }
    let got = mixed(passes, want.len() * BLOCK);
    let loud = got.iter().flatten().fold(0.0f32, |a, x| a.max(x.abs()));
    assert!((0.1..1.0).contains(&loud), "{loud}");
    for (n, (block, want)) in got.chunks(BLOCK).zip(want).enumerate() {
        let got = hash(block.iter().flatten().flat_map(|x| x.to_le_bytes()));
        assert_eq!(got, u32::from_le_bytes(*want), "block {n}");
    }
}

/// A longer race: `AUDIO_EFFECTS_MIX` is the path of the calls and that of the probe's sum, with `:` between them. The port's sum goes into a file beside it.
#[test]
fn another_race_of_the_probe() {
    let Ok(paths) = std::env::var("AUDIO_EFFECTS_MIX") else {
        return;
    };
    let (calls, sum) = paths.split_once(':').unwrap();
    let want: Vec<f32> = (std::fs::read(sum).unwrap().as_chunks::<4>().0.iter())
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let want = want.as_chunks::<2>().0;
    let got = mixed(passes(&std::fs::read(calls).unwrap()), want.len());
    let bytes: Vec<u8> = got.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
    std::fs::write(format!("{sum}.port"), bytes).unwrap();
    let (mut worst, mut at, mut rest, mut power) = (0.0f32, 0, 0.0f64, 0.0f64);
    let mut second = 0.0f32;
    for (i, (got, want)) in got.iter().zip(want).enumerate() {
        for (got, want) in got.iter().zip(want) {
            let off = (got - want.clamp(-1.0, 1.0)).abs();
            rest += f64::from(off).powi(2);
            power += f64::from(*want).powi(2);
            second = second.max(off);
            if off > worst {
                (worst, at) = (off, i);
            }
        }
        if i % RATE as usize == RATE as usize - 1 {
            println!(
                "second {}: worst {:.1} steps of 16 bits",
                i / RATE as usize,
                second * 32768.0
            );
            second = 0.0;
        }
    }
    println!(
        "{} frames, worst {:.2} steps of 16 bits at {at}, rest {:.1} dB",
        want.len(),
        worst * 32768.0,
        10.0 * (rest / power).log10()
    );
}
