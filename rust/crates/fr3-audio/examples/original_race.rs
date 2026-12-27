//! Renders the original's sound for a few seconds of an invented race: six cars leave a camera beside the road.
//!
//! `cargo run --release -p fr3-audio --example original_race -- OUT.wav [SECONDS] [--messages OUT.bin] [--play]`
//!
//! `--play` plays it on the default device instead of writing the file.
//!
//! With `--messages` the calls are also written for `fr3-audio-worklet/web/device-check.mjs`: the length and bytes of the message of
//! all passes, then two seconds of the sound that a device makes of it, as `f32`.

use std::path::Path;
use std::sync::Arc;

use fr3_api::sound::{Balance, CarSound, Listener, RaceSound, SoundEvent, UiSound, WheelSound};
use fr3_audio::original::device::Device;
#[cfg(feature = "output")]
use fr3_audio::original::mixer::State;
use fr3_audio::original::{Files, RaceSetup, Sound, Volumes, remote};
use fr3_base::{Mat, vec3};
use fr3_vfs::Vfs;

const RATE: u32 = 48_000;
const DT: f32 = 1.0 / 60.0;

fn race(time: f32) -> RaceSound {
    let cars = (0..6u8).map(|i| {
        let speed = (time * (9.0 - f32::from(i) * 0.5)).min(60.0);
        let gear = 1 + (speed / 14.0) as i8;
        CarSound {
            car: i,
            control: if i == 5 { 5 } else { 1 },
            visible: true,
            position: vec3(
                f32::from(i) * 3.0 - 8.0,
                0.0,
                4.0 + speed * time * 0.5 - f32::from(i) * 6.0,
            ),
            velocity: vec3(0.0, 0.0, speed),
            rpm: 1500.0 + 5000.0 * (speed / 14.0).fract(),
            speed,
            top_speed: 80.0,
            gear,
            load: 0.9,
            throttle: 1.0,
            axle_speed: speed,
            wheels: [WheelSound {
                grounded: true,
                surface: 18,
                slip: 12.0,
                slip_angle: 0.08,
                ..WheelSound::default()
            }; 4],
            ..CarSound::default()
        }
    });
    let camera = Mat {
        pos: vec3(0.0, 1.5, 0.0),
        ..Mat::IDENTITY
    };
    RaceSound {
        cars: cars.collect(),
        listeners: vec![Listener {
            car: 5,
            camera,
            ..Listener::default()
        }],
        mode: 1,
        race_state: 3,
        ..RaceSound::default()
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let messages = args.iter().position(|a| a == "--messages").map(|i| args[i + 1].clone());
    let out = args.first().ok_or("OUT.wav is missing")?;
    let seconds: f32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let vfs = fr3_vfs::DirVfs::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game"))?;
    let files: Files = Arc::new(move |path: &str| vfs.read_unpacked(path).ok());

    let cars = [
        (40, false),
        (41, false),
        (42, false),
        (43, false),
        (44, false),
        (45, true),
    ];
    let setup = RaceSetup {
        track: "JAPAF",
        cars: &cars,
        humans: 1,
        mode: 1,
        animated: &[],
    };
    let prepare = |mut sound: Sound| -> Result<Sound, String> {
        sound.set_volumes(Volumes {
            race_music: 0.7,
            menu_music: 0.7,
            effects: 0.7,
            speech: 0.7,
        });
        sound.load_race(setup)?;
        Ok(sound)
    };
    let pass = |sound: &mut Sound, i: u32| {
        let event = match i {
            0 => Some(SoundEvent::Balance(Balance::InGame)),
            30 => Some(SoundEvent::Ui(UiSound::Go)),
            _ => None,
        };
        sound.pass(event.as_slice(), Some(&race(i as f32 * DT)), false, DT);
    };

    #[cfg(feature = "output")]
    if args.iter().any(|a| a == "--play") {
        let output = fr3_audio::original::output::Output::open()?;
        let mut sound = prepare(Sound::with_device(files, output.device())?)?;
        for i in 0..(seconds / DT) as u32 {
            pass(&mut sound, i);
            std::thread::sleep(std::time::Duration::from_secs_f32(DT));
        }
        // GO was played in pass 31 and its end has come back from the device
        let states: Vec<_> = sound.mixer().states().map(|s| s.1).collect();
        println!(
            "GO: {:?}, playing: {}",
            states[6],
            states.iter().filter(|s| **s == State::Playing).count()
        );
        return Ok(());
    }

    let mut sound = prepare(Sound::new(files.clone(), RATE)?)?;
    let mut pcm = Vec::new();
    for i in 0..(seconds / DT) as u32 {
        pass(&mut sound, i);
        let at = pcm.len();
        pcm.resize(at + RATE as usize / 60 * 2, 0.0);
        sound.render(&mut pcm[at..]);
    }
    let size = pcm.len() as u32 * 2;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(size.to_le_bytes());
    pcm.iter()
        .for_each(|x| wav.extend(((x * 32767.0) as i16).to_le_bytes()));
    std::fs::write(out, wav)?;

    if let Some(path) = messages {
        let mut far = prepare(Sound::remote(files)?)?;
        (0..90).for_each(|i| pass(&mut far, i));
        let message = far.take_message();
        let mut device = Device::new(RATE);
        let mut bytes = &message[..];
        while let Some(command) = remote::read(&mut bytes) {
            device.run(command);
        }
        let mut heard = vec![0.0; 2 * 2 * RATE as usize];
        device.render(&mut heard);
        let mut file = (message.len() as u32).to_le_bytes().to_vec();
        file.extend(&message);
        heard.iter().for_each(|x| file.extend(x.to_le_bytes()));
        std::fs::write(path, file)?;
    }
    Ok(())
}
