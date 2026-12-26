//! The sound buffers against Windows' own code: vectors of dsound.dll and dsdmo.dll made by
//! `scripts/reference/probes/audio-effects_windows.py`.

use std::collections::HashMap;
use std::sync::Arc;

use fr3_audio::original::device::{Command, Device, Sample, amplitude};
use fr3_audio::original::reverb::{Coefficients, Reverb};

/// Sections: length of the name, name, `i` or `f`, count, values. The bits of an `f32` are kept as `i32`.
fn vectors() -> HashMap<String, Vec<i32>> {
    let mut rest: &[u8] = include_bytes!("data/audio-effects_windows.bin");
    let mut sections = HashMap::new();
    while let Some((&len, tail)) = rest.split_first() {
        let (name, tail) = tail.split_at(usize::from(len));
        let (count, tail) = tail[1..].split_first_chunk::<4>().unwrap();
        let (values, tail) = tail.split_at(4 * u32::from_le_bytes(*count) as usize);
        let values = values
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| i32::from_le_bytes(b))
            .collect();
        sections.insert(String::from_utf8(name.to_vec()).unwrap(), values);
        rest = tail;
    }
    sections
}

fn pcm(values: &[i32]) -> Vec<i16> {
    values.iter().map(|&x| x as i16).collect()
}

#[test]
fn levels_have_the_factors_of_the_table() {
    for (level, &want) in (-10_000..=0).zip(&vectors()["amplitude"]) {
        assert_eq!((amplitude(level) * 65535.0).round() as i32, want, "level {level}");
    }
}

#[test]
fn reverb_is_the_same_in_every_bit() {
    let v = vectors();
    let noise = pcm(&v["noise"]);
    for rate in [22_050, 27_000, 32_000, 41_000, 44_100, 48_000] {
        let k = Coefficients::new(rate);
        let mut words = vec![k.dry, k.wet, k.pass];
        words.extend(k.pass_decay);
        words.extend(k.damping.as_flattened());
        words.extend(k.delays.iter().chain(&k.pass_delays).map(|&d| d as i32));
        assert_eq!(words, v[&format!("coefficients {rate}")], "coefficients at {rate}");
        let mut reverb = Reverb::new(rate);
        let got: Vec<i32> = noise.iter().map(|&x| i32::from(reverb.process(x))).collect();
        assert_eq!(got, v[&format!("reverb {rate}")], "output at {rate}");
    }
}

/// Plays the test sound through the port and gives the largest difference from `want` (`frames` of 1 or 2 channels). `again`: stopped after
/// so many frames and played from its beginning.
fn converted(v: &HashMap<String, Vec<i32>>, name: &str, want: &[i32], again: Option<usize>) -> f32 {
    let numbers: Vec<u32> = name.split(' ').skip(1).map(|n| n.parse().unwrap()).collect();
    let [channels, frequency, rate] = numbers[..] else {
        panic!("{name}")
    };
    let sample = Sample {
        rate: 22_050,
        channels: channels as u8,
        effects: false,
        pcm: pcm(&v["pcm"]),
    };
    let play = |start| Command::Play {
        buffer: 0,
        looped: true,
        rewind: true,
        start,
    };
    let mut device = Device::new(rate);
    device.run(Command::Sample(0, Arc::new(sample)));
    device.run(Command::Buffer(0, 0));
    device.run(play(1));
    device.run(Command::Frequency(0, frequency));
    let mut out = vec![0.0; want.len() / channels as usize * 2];
    let (first, second) = out.split_at_mut(2 * again.unwrap_or(0));
    if again.is_some() {
        device.render(first);
        device.run(Command::Stop(0));
        device.run(play(2));
    }
    device.render(second);
    let side = |frame: &[f32; 2]| if channels == 1 { vec![frame[0]] } else { frame.to_vec() };
    let got: Vec<f32> = out.as_chunks::<2>().0.iter().flat_map(side).collect();
    let worst = got
        .iter()
        .zip(want)
        .map(|(a, &b)| (a - f32::from_bits(b as u32)).abs())
        .fold(0.0, f32::max);
    println!("{name}: worst difference {worst}");
    worst
}

#[test]
fn rate_conversion_follows_the_mixer_of_windows() {
    let v = vectors();
    let cases: Vec<_> = v.iter().filter(|(name, _)| name.starts_with("src")).collect();
    assert_eq!(cases.len(), 7);
    for (name, want) in cases {
        assert_eq!(converted(&v, name, want, None), 0.0, "{name}");
    }
}

#[test]
fn a_sound_that_starts_again_follows_on_its_last_frames() {
    let v = vectors();
    let cases: Vec<_> = v.iter().filter(|(name, _)| name.starts_with("again")).collect();
    assert_eq!(cases.len(), 3);
    for (name, want) in cases {
        assert_eq!(converted(&v, name, want, Some(960)), 0.0, "{name}");
    }
}

/// 0x3924e, 0x59990: without the focus of the window a buffer goes on in silence, and is heard again where it is then.
#[test]
fn a_window_without_the_focus_is_silent() {
    let sample = Sample {
        rate: 48_000,
        channels: 1,
        effects: false,
        pcm: pcm(&vectors()["pcm"]),
    };
    let render = |focus: &[(usize, bool)]| {
        let mut device = Device::new(48_000);
        device.run(Command::Sample(0, Arc::new(sample.clone())));
        device.run(Command::Buffer(0, 0));
        device.run(Command::Play {
            buffer: 0,
            looped: true,
            rewind: true,
            start: 1,
        });
        let mut out = vec![0.0; 2 * 480 * 200];
        for (n, block) in out.chunks_mut(2 * 480).enumerate() {
            for &(_, on) in focus.iter().filter(|f| f.0 == n) {
                device.run(Command::Focus(on));
            }
            device.render(block);
        }
        out
    };
    let (with, without) = (render(&[]), render(&[(20, false), (120, true)]));
    // Windows looks every 500 ms, and a change takes 4 ms
    let [silent, heard] = [2 * (50 * 480 + 192), 2 * (150 * 480 + 192)];
    assert_eq!(with[..2 * 50 * 480], without[..2 * 50 * 480]);
    assert!(without[silent..2 * 150 * 480].iter().all(|&x| x == 0.0));
    assert_eq!(with[heard..], without[heard..]);
}
