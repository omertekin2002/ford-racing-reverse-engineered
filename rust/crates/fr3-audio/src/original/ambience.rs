//! Static and animated track ambience (`audio-effects.md` 6).

use std::sync::Arc;

use fr3_api::sound::RaceSound;
use fr3_base::{Real, r};
use fr3_formats::data::sounds::{Ambience as Files, ReverbZone, StaticSound};

use super::bank::Bank;
use super::device::Sample;
use super::mixer::{EmitterId, Kind, Mixer};
use super::reverb;

/// A one-shot plays when the car is this close before its point, as a fraction of a lap.
const NEAR: f32 = 0.001;

#[derive(Debug)]
struct Static {
    sound: StaticSound,
    emitters: Vec<EmitterId>,
    /// The one-shot has played and the car is still in its window. One flag for both players.
    played: bool,
}

#[derive(Debug)]
struct Animated {
    /// Index of the animated object of the track.
    object: usize,
    volume: f32,
    emitters: Vec<EmitterId>,
}

/// The sounds of a track.
#[derive(Debug, Default)]
pub struct Ambience {
    statics: Vec<Static>,
    animated: Vec<Animated>,
    zones: Vec<ReverbZone>,
}

/// 0x4da9e0: a sound gets its distances and its place when it is played.
fn place(mixer: &mut Mixer, emitter: EmitterId, sound: &StaticSound) {
    let e = mixer.emitter_mut(emitter);
    (e.min, e.max, e.position) = (sound.min_distance, sound.max_distance, sound.position);
}

/// 0x4daaf0: the lap fraction `u` is less than [`NEAR`] before `point`. Not wrapped at the line.
fn near(point: f32, u: f32) -> bool {
    let before = (r(point) - u).s();
    before > 0.0 && {
        let round = Real::ONE - u + point;
        let least = if round < r(before) { round.s() } else { before };
        least < NEAR
    }
}

impl Ambience {
    /// 0x4db7b0 and the entities it makes: `objects` holds the kind of each animated object of the track, in track order.
    ///
    /// A name that is not in the bank stands for `first`, the first sample that was loaded for the race: the number that means "not found" (0x59070c, 15)
    /// is used without a look (0x4db169), and it leads to sample 0 of bank 0. So a TYRE_SQUEAK flies with the C130 of DESA.
    pub fn new(
        mixer: &mut Mixer,
        files: Files,
        static_bank: &Bank,
        animated_bank: &Bank,
        first: Option<&Arc<Sample>>,
        objects: &[i32],
        listeners: usize,
    ) -> Self {
        let mut animated = Vec::new();
        for sound in &files.animated {
            for (object, _) in objects.iter().enumerate().filter(|(_, kind)| **kind == sound.object) {
                let emitters: Vec<_> = (0..listeners).map(|l| mixer.emitter(Some(l))).collect();
                for &emitter in &emitters {
                    let e = mixer.emitter_mut(emitter);
                    (e.min, e.max) = (sound.min_distance, sound.max_distance);
                    if let Some(sample) = animated_bank.find(&sound.sample).or(first) {
                        let channel = mixer.channel(emitter, sample, Kind::AmbientAnimated);
                        mixer.set_frequency(channel, sample.rate as i32); // 0x4db1a2
                        // 0x4da9e0: the volume of the file without the balance, until the first update
                        mixer.set_volume(channel, sound.volume);
                    }
                    mixer.play(emitter, true, false);
                }
                animated.push(Animated {
                    object,
                    volume: sound.volume,
                    emitters,
                });
            }
        }
        let mut statics = Vec::new();
        for sound in files.sounds {
            let emitters: Vec<_> = (0..listeners).map(|l| mixer.emitter(Some(l))).collect();
            for &emitter in &emitters {
                if sound.looped == 1 {
                    place(mixer, emitter, &sound);
                }
                if let Some(sample) = static_bank.find(&sound.sample).or(first) {
                    let channel = mixer.channel(emitter, sample, Kind::Ambient);
                    mixer.set_frequency(channel, sample.rate as i32);
                    if sound.looped == 1 {
                        mixer.set_volume(channel, sound.volume);
                    }
                }
                if sound.looped == 1 {
                    mixer.play(emitter, true, false);
                }
            }
            statics.push(Static {
                sound,
                emitters,
                played: false,
            });
        }
        Self {
            statics,
            animated,
            zones: files.reverb,
        }
    }

    /// The update of the sound entities (0x4dc100, 0x4dc050, 0x4dbee0) before the cars, at the end of a tick and once more at the end of the pass.
    pub fn update(&mut self, mixer: &mut Mixer, race: &RaceSound) {
        // silent under trackside cameras (0x4dad70)
        let volume = |listener: usize, volume: f32| match race.listeners.get(listener) {
            Some(l) if !l.trackside => Some(volume),
            _ => None,
        };
        let set =
            |mixer: &mut Mixer, emitter, volume: Option<f32>| mixer.set_emitter_volume(emitter, volume.unwrap_or(0.0));
        for (ear, listener) in mixer.ears.iter_mut().zip(&race.listeners) {
            ear.reverb = reverb::inside(&self.zones, listener.camera.pos);
        }
        for a in &self.animated {
            for (l, &emitter) in a.emitters.iter().enumerate() {
                if let Some(&place) = race.animated.get(a.object) {
                    mixer.emitter_mut(emitter).position = place;
                }
                set(mixer, emitter, volume(l, a.volume));
            }
        }
        // the original's list has the last line of the file first
        for s in self.statics.iter_mut().rev() {
            if s.sound.looped == 0 {
                // the second player's director comes first in the original's list
                for (l, listener) in race.listeners.iter().enumerate().take(s.emitters.len()).rev() {
                    let car = race.cars.iter().find(|c| c.car == listener.car);
                    let Some(car) = car.filter(|_| !listener.off) else {
                        continue;
                    };
                    if !near(s.sound.progress, car.u) {
                        s.played = false;
                    } else if !s.played {
                        place(mixer, s.emitters[l], &s.sound);
                        // PLAY_TYPE is worked out and then not used (0x4dc00b)
                        if !listener.trackside {
                            mixer.play(s.emitters[l], false, true); // 0x4daa60
                        }
                        s.played = true;
                    }
                }
            }
            for (l, &emitter) in s.emitters.iter().enumerate() {
                set(mixer, emitter, volume(l, s.sound.volume));
            }
        }
    }
}
