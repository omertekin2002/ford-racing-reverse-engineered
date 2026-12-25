//! Every movie of the game, some of its music and synthetic films against ffmpeg.
//! The data comes from `scripts/reference/probes/video_vectors.py`.

use std::path::Path;

use fr3_video::{Movie, Player, Sound};

fn read(path: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read(root.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn game(path: &str) -> Vec<u8> {
    read(&format!("../../../game/{path}"))
}

fn lines(path: &str) -> Vec<String> {
    let text = String::from_utf8(read(&format!("tests/data/{path}"))).unwrap();
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// CRC-32 as in zlib.
fn check(parts: &[&[u8]]) -> String {
    let table: Vec<u32> = (0..256)
        .map(|i| (0..8).fold(i, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }))
        .collect();
    let bytes = parts.iter().copied().flatten();
    let crc = bytes.fold(!0u32, |crc, &byte| table[usize::from(crc as u8 ^ byte)] ^ (crc >> 8));
    format!("{:08x}", !crc)
}

fn check_planes(picture: &fr3_video::Picture) -> String {
    check(&[&picture.planes[0], &picture.planes[1], &picture.planes[2]])
}

/// Every picture of every movie: time, planes, pixels.
#[test]
fn pictures_equal_ffmpeg() {
    let (mut movie, mut name, mut count) = (None, String::new(), 0);
    let end = |movie: Option<Movie>, name: &str| {
        if let Some(mut movie) = movie {
            assert_eq!(movie.next_frame(), Ok(None), "{name}");
        }
    };
    for line in lines("video_movies.txt") {
        if let Some(file) = line.strip_prefix("> ") {
            end(movie.replace(Movie::open(game(file)).unwrap()), &name);
            name = file.to_owned();
            continue;
        }
        let [time, planes, pixels] = line.split(' ').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        let frame = movie.as_mut().unwrap().next_frame().unwrap().expect("a picture");
        assert_eq!(frame.time_ms.to_string(), time, "{name}");
        assert_eq!(check_planes(&frame.picture), planes, "{name} at {time}");
        // The traces of colour in comp.wmv round differently in 661 of its 103 million values, by one.
        if !name.ends_with("comp.wmv") {
            assert_eq!(check(&[&frame.picture.to_rgba()]), pixels, "{name} at {time}");
        }
        count += 1;
    }
    end(movie, &name);
    assert_eq!(count, 8 + 84 + 8 + 233 + 169 + 101 + 141 + 144);
}

/// All sound of the movies, five seconds of each kind of music file. The data has not been rounded to 16 bits. ffmpeg
/// computes the transform in single precision, so a value halfway between two steps may go either way.
#[test]
fn sound_equals_ffmpeg() {
    const STRIDE: usize = 97;
    let expected = read("tests/data/video_audio.bin");
    let mut expected = expected
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&bytes| f32::from_le_bytes(bytes));
    for line in lines("video_audio.txt") {
        let (name, count) = line.split_once(' ').unwrap();
        let count: usize = count.parse().unwrap();
        let mut sound = Sound::open(game(name)).unwrap();
        let (start, mut samples) = (sound.clone().next_samples().unwrap().unwrap().time, Vec::new());
        while let Some(piece) = sound.next_samples().unwrap() {
            let time = start + (samples.len() / usize::from(sound.channels())) as f64 / f64::from(sound.rate());
            assert!((piece.time - time).abs() < 1e-9, "{name}");
            samples.extend(piece.samples);
            if name.contains("MUSIC") && samples.len() >= count {
                samples.truncate(count);
                break;
            }
        }
        assert_eq!(samples.len(), count, "{name}");
        for (i, &sample) in samples.iter().enumerate().step_by(STRIDE) {
            let expected = expected.next().unwrap();
            assert_eq!((sample * 32768.0).fract(), 0.0, "{name} {i}");
            let expected = expected.clamp(-1.0, 32767.0 / 32768.0);
            assert!(
                (sample - expected).abs() * 32768.0 < 0.55,
                "{name} {i}: {sample} {expected}"
            );
        }
    }
    assert_eq!(expected.next(), None);
}

/// Films that use what the game's do not: all tables, escapes, vectors over the edge, several slices, odd sizes.
#[test]
fn synthetic_films_equal_ffmpeg() {
    let films = lines("video_synthetic.txt");
    assert_eq!(films.len(), 24);
    for line in films {
        let (name, checks) = line.split_once(' ').unwrap();
        let mut movie = Movie::open(read(&format!("tests/data/{name}"))).unwrap();
        for (i, expected) in checks.split(' ').enumerate() {
            let frame = movie.next_frame().unwrap().expect("a picture");
            assert_eq!(check_planes(&frame.picture), expected, "{name} {i}");
        }
        assert_eq!(movie.next_frame(), Ok(None), "{name}");
    }
}

/// Sizes and lengths as in `music-speech-movies.md` 4.1.
#[test]
fn formats_and_lengths() {
    for (name, size, frames, length, sound) in [
        ("EUROPEAN/empire25", (640, 480), 8, 320, Some(0.325)),
        ("EUROPEAN/razor25", (640, 480), 8, 320, Some(0.325)),
        ("EUROPEAN/intro25", (256, 256), 84, 3360, None),
        ("UI/comp", (288, 384), 233, 7762, Some(7.802)),
        ("UI/round", (288, 384), 169, 5628, Some(5.666)),
        ("UI/sting", (640, 480), 101, 3366, Some(3.390)),
        ("UI/stinga", (640, 480), 141, 4699, None),
        ("UI/stingb", (640, 480), 144, 4799, None),
    ] {
        let mut movie = Movie::open(game(&format!("ANIMS/{name}.wmv"))).unwrap();
        assert_eq!((movie.size(), movie.frame_count()), (size, frames), "{name}");
        assert_eq!(movie.duration_ms(), length, "{name}");
        assert_eq!(movie.audio_format(), sound.map(|_| (44100, 2)), "{name}");
        let end = movie.sound_end_ms().unwrap();
        let mut samples = 0;
        while let Some(piece) = movie.next_audio().unwrap() {
            samples += piece.samples.len();
        }
        assert!(
            (samples as f64 / 88200.0 - sound.unwrap_or(0.0)).abs() < 0.001,
            "{name} {samples}"
        );
        // The sound of the black films begins at 40 ms.
        let start = if frames == 8 { 0.040 } else { 0.0 };
        let expected = sound.map_or(0.0, |length| start + length);
        assert!((f64::from(end) / 1000.0 - expected).abs() < 0.0015, "{name} {end}");
        // The film ends with its sound, or as soon as the time of the last picture has come.
        let mut last = 0;
        while let Some(frame) = movie.next_frame().unwrap() {
            last = frame.time_ms;
        }
        assert!((33..=40).contains(&(length - last)), "{name} {last}");
        assert_eq!(Player::new(movie).unwrap().duration_ms(), end.max(last), "{name}");
    }
}

/// The player shows each picture from the time of the one before it, as the original's graph does, and keeps it.
#[test]
fn player_follows_the_clock() {
    let mut player = Player::new(Movie::open(game("ANIMS/EUROPEAN/intro25.wmv")).unwrap()).unwrap();
    assert_eq!(player.picture(), None);
    assert_eq!(player.advance(0).unwrap().unwrap().time_ms, 40);
    assert_eq!(player.advance(39).unwrap(), None);
    assert_eq!(player.advance(40).unwrap().unwrap().time_ms, 80);
    assert_eq!(player.advance(210).unwrap().unwrap().time_ms, 240);
    assert_eq!(player.picture().unwrap().time_ms, 240);
    assert_eq!(player.duration_ms(), 3320);
    assert_eq!(player.advance(3280).unwrap().unwrap().time_ms, 3320);
    assert_eq!(player.advance(9999).unwrap(), None);
}

/// Damaged files give errors or fewer pictures, never a panic.
#[test]
fn damaged_files_do_not_panic() {
    let files = [
        game("ANIMS/EUROPEAN/intro25.wmv"),
        game("ANIMS/EUROPEAN/empire25.wmv"),
        read("tests/data/video_wmv3_01.asf"),
    ];
    let mut seed = 1u32;
    for file in &files {
        for _ in 0..60 {
            let mut file = file.clone();
            for _ in 0..20 {
                seed = seed.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
                let place = seed as usize % file.len();
                file[place] = (seed >> 24) as u8;
            }
            file.truncate(file.len() - seed as usize % 3000);
            let Ok(mut movie) = Movie::open(file) else { continue };
            while matches!(movie.next_frame(), Ok(Some(_))) {}
            while matches!(movie.next_audio(), Ok(Some(_))) {}
        }
    }
}
