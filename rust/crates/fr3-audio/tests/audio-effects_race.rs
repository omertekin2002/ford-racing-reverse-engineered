//! Races of the original with all their sounds: `scripts/reference/probes/audio-effects_race.py` ran the exe's main loop pass by pass and noted the state of
//! the world after each tick, the sound events and every call to a sound buffer. Here the state goes through `fr3_sim::sound::race_sound` into the
//! port, which must make the same calls. So this also proves the border between simulation and sound.

mod common;
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;

use std::collections::HashMap;

use common::{Buffers, game_files};
use fr3_api::sound::{Balance, CarSound, Listener, SoundEvent, UiSound};
use fr3_audio::original::{RaceSetup, Sound, Volumes, remote};
use fr3_base::mem::Image;
use fr3_base::{Vec3, vec3};
use fr3_formats::data::cars::Databases;
use fr3_sim::World;
use fr3_sim::effects::files::car_model;
use fr3_sim::sound::race_sound;

fn hex(word: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(word, 16).unwrap())
}

fn vector(words: &[&str]) -> Vec3 {
    vec3(hex(words[0]), hex(words[1]), hex(words[2]))
}

fn number<T: std::str::FromStr<Err: std::fmt::Debug>>(word: &str) -> T {
    word.parse().unwrap()
}

fn event(words: &[&str]) -> Option<SoundEvent> {
    Some(match words[0] {
        "place" => SoundEvent::Place {
            id: number(words[1]),
            position: vector(&words[2..]),
            velocity: vector(&words[5..]),
            volume: hex(words[8]),
        },
        "boost" => SoundEvent::Boost {
            car: number(words[1]),
            at: (words.len() > 2).then(|| (vector(&words[2..]), vector(&words[5..]))),
        },
        "ui" => SoundEvent::UiInRace(match words[1] {
            "3" => UiSound::BoostEmpty,
            "4" => UiSound::BoostOn,
            "5" => UiSound::Clock,
            "6" => UiSound::Countdown,
            "7" => UiSound::Go,
            "10" => UiSound::Negative,
            "11" => UiSound::Positive,
            "13" => UiSound::Recharge,
            other => panic!("interface sound {other}"),
        }),
        "balance" => SoundEvent::Balance(match words[1] {
            "1" => Balance::Attract,
            "2" => Balance::InGame,
            _ => Balance::Ui,
        }),
        _ => return None,
    })
}

/// The words of `car_state` of the probe.
fn car_words(c: &CarSound) -> Vec<u32> {
    let v = |v: Vec3| [v.x, v.y, v.z].map(f32::to_bits);
    let mut words = vec![c.control as u32, c.visible.into()];
    words.extend(v(c.position));
    words.extend(v(c.velocity));
    words.extend([c.rpm, c.speed, c.top_speed].map(f32::to_bits));
    words.push(i32::from(c.gear) as u32);
    let model = [c.load, c.throttle, c.brake, c.handbrake, c.axle_rpm, c.axle_speed];
    words.extend(model.map(f32::to_bits));
    words.extend([c.turbo[0], c.turbo[1], c.slipstream].map(f32::to_bits));
    for w in &c.wheels {
        words.extend([
            w.grounded.into(),
            w.surface.into(),
            w.slip.to_bits(),
            w.slip_angle.to_bits(),
        ]);
        words.extend(v(w.offset));
    }
    words.push(c.u.to_bits());
    words
}

fn listener_words(l: &Listener) -> Vec<u32> {
    let c = &l.camera;
    let rows = [c.right, c.up, c.forward, c.pos, l.velocity];
    rows.iter().flat_map(|v| [v.x, v.y, v.z].map(f32::to_bits)).collect()
}

/// Number of the calls that were compared.
fn replay(name: &str, image: &[u8], text: &str) -> usize {
    let (head, passes) = text.split_once("pass\n").unwrap();
    let head: Vec<Vec<&str>> = head.lines().map(|l| l.split_whitespace().collect()).collect();
    let cars: Vec<(u16, bool)> = head
        .iter()
        .filter(|l| l[0] == "car")
        .map(|l| (number(l[1]), l[2] == "1"))
        .collect();
    let objects = head.iter().find(|l| l[0] == "objects").unwrap();
    let animated: Vec<i32> = objects[1..].iter().map(|w| number(w)).collect();

    let mut sound = Sound::remote(game_files()).unwrap();
    let setup = RaceSetup {
        track: head[0][1],
        cars: &cars,
        humans: number(head[0][2]),
        mode: number(head[0][3]),
        animated: &animated,
    };
    sound.load_race(setup).unwrap();
    sound.take_message();
    let buffer: Vec<u32> = sound.mixer().states().map(|s| s.0).collect();
    let place: HashMap<u32, u32> = buffer.iter().copied().zip(0..).collect();
    // the probe begins with silent loops: nobody is near them before the first update
    let mut away = Listener::default();
    away.camera.pos.x = 1e6;
    sound.first_listeners(&[away, away]);
    sound.events(&[SoundEvent::Balance(Balance::InGame)], false);
    sound.set_volumes(Volumes {
        race_music: 0.0,
        menu_music: 0.0,
        effects: 0.7,
        speech: 0.0,
    });

    // the coarse hubs are no part of an image; the model files have them
    let databases = Databases::load(&*game_files()).unwrap();
    let far_hubs: Vec<[Vec3; 4]> = cars
        .iter()
        .map(|(record, _)| {
            let folder = format!("CARS/{}", databases.shape(&databases.cars[usize::from(*record)]));
            track::with_files(&folder, |f| car_model(f).unwrap().far_hubs)
        })
        .collect();

    let mut buffers = Buffers::default();
    let mut compared = 0;
    for (n, pass) in passes.split("pass\n").enumerate() {
        let lines: Vec<Vec<&str>> = pass.lines().map(|l| l.split_whitespace().collect()).collect();
        let of = |kind: &'static str| lines.iter().filter(move |l| l[0] == kind);
        for ended in of("ended") {
            let channel = buffer[number::<usize>(ended[1])];
            buffers.playing.insert(channel, false);
            let words = [channel, number(ended[2])];
            sound.receive_ended(&words.map(u32::to_le_bytes).concat());
        }
        sound.mix(0.0166);
        let events: Vec<_> = lines.iter().filter_map(|l| event(l)).collect();
        sound.events(&events, false);
        let mut world = World::load(&Image::state(image, &n.to_string()).unwrap()).unwrap();
        for (car, hubs) in world.cars.iter_mut().zip(&far_hubs) {
            car.far_hubs = *hubs;
        }
        let mut race = race_sound(&world);
        race.animated = of("object").map(|l| vector(&l[1..])).collect();
        for (i, (car, want)) in race.cars.iter().zip(of("state")).enumerate() {
            // the probe has written these bytes as they lie in memory
            let want: Vec<u32> = want[1..]
                .iter()
                .map(|w| u32::from_str_radix(w, 16).unwrap().swap_bytes())
                .collect();
            assert_eq!(car_words(car), want, "{name}: pass {n}, car {i}");
        }
        for (listener, want) in race.listeners.iter().zip(of("listener")) {
            let want: Vec<u32> = want[1..].iter().map(|w| u32::from_str_radix(w, 16).unwrap()).collect();
            assert_eq!(listener_words(listener), want, "{name}: pass {n}, listener");
        }
        sound.race(&race);

        let message = sound.take_message();
        let mut bytes = &message[..];
        let mut got = Vec::new();
        while !bytes.is_empty() {
            let calls = buffers.calls(&remote::read(&mut bytes).unwrap());
            got.extend(calls.into_iter().map(|[op, b, value]| [op, place[&b], value]));
        }
        let want: Vec<[u32; 3]> = of("call").map(|l| [number(l[1]), number(l[2]), number(l[3])]).collect();
        for (i, (got, want)) in got.iter().zip(&want).enumerate() {
            assert_eq!(got, want, "{name}: pass {n}, call {i} (operation, channel, value)");
        }
        assert_eq!(got.len(), want.len(), "{name}: pass {n}, number of calls");
        compared += want.len();
    }
    println!("{name}: {compared} calls equal");
    compared
}

macro_rules! race {
    ($name:literal) => {
        replay(
            $name,
            include_bytes!(concat!("data/audio-effects_race_", $name, ".bin")),
            include_str!(concat!("data/audio-effects_race_", $name, ".txt")),
        )
    };
}

#[test]
fn races_sound_like_the_original_s() {
    // RACING_BOOST with a boost and six cars; split screen; RACELINE on snow
    let compared = race!("boost") + race!("split") + race!("line");
    assert!(compared > 1500, "{compared}");
}

/// More races, not kept: `AUDIO_EFFECTS_RACES` is a list of names of the probe's files without `.bin` and `.txt`, separated by `:`.
#[test]
fn other_races_of_the_probe() {
    for name in std::env::var("AUDIO_EFFECTS_RACES").iter().flat_map(|l| l.split(':')) {
        let image = std::fs::read(format!("{name}.bin")).unwrap();
        replay(name, &image, &std::fs::read_to_string(format!("{name}.txt")).unwrap());
    }
}
