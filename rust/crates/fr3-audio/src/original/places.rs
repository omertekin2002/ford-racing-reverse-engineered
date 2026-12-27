//! One-shots at a place and the boost loop (`audio-effects.md` 5).

use fr3_base::Vec3;

use super::bank::Bank;
use super::mixer::{EmitterId, Kind, Mixer};

/// Samples of `SND/MISC.SPC` by id - 1 (0x591370).
#[rustfmt::skip]
const SAMPLES: [&str; 17] = [
    "EXHAUST_POP1", "EXHAUST_POP2", "EXHAUST_POP3", "EXHAUST_POP4", "EXHAUST_POP5", "BOOSTING", "WASTE_GATE1", "WASTE_GATE2",
    "CONE1", "CONE2", "CONE3", "HEAVY1", "HEAVY2", "LIGHT1", "LIGHT2", "MEDIUM1", "MEDIUM2",
];

/// Id of the boost loop.
const BOOSTING: usize = 6;

/// Voices of one sample: a new sound takes the next one, from the last made to the first.
#[derive(Debug, Default)]
struct Ring {
    /// By voice, then by listener.
    voices: Vec<Vec<EmitterId>>,
    next: usize,
}

impl Ring {
    fn take(&mut self) -> Option<usize> {
        let voice = self.next;
        self.next = voice.checked_sub(1).unwrap_or(self.voices.len().saturating_sub(1));
        (voice < self.voices.len()).then_some(voice)
    }
}

/// The MISC sounds of a race.
#[derive(Debug)]
pub struct Places {
    rings: [Ring; 17],
    /// Voice of the boost loop that each car holds.
    boosting: Vec<Option<usize>>,
}

impl Places {
    /// 0x49f610, 0x493e00.
    pub fn new(mixer: &mut Mixer, bank: &Bank, cars: usize, listeners: usize, mode: i32) -> Self {
        const RACING_BOOST: i32 = 2;
        const RACELINE: i32 = 7;
        let several = cars.clamp(1, 3);
        let rings = std::array::from_fn(|i| {
            let count = match i + 1 {
                1..=5 | 9..=11 => 1,
                BOOSTING if mode != RACING_BOOST && mode != RACELINE => 0,
                _ => several,
            };
            let Some(sample) = bank.find(&format!("ANY_SAMPLE_TYPE_{}", SAMPLES[i])) else {
                return Ring::default();
            };
            let mut voice = |listener| {
                let emitter = mixer.emitter(Some(listener));
                mixer.channel(emitter, sample, Kind::Crash);
                emitter
            };
            let voices: Vec<Vec<_>> = (0..count).map(|_| (0..listeners).map(&mut voice).collect()).collect();
            Ring {
                next: voices.len().saturating_sub(1),
                voices,
            }
        });
        Self {
            rings,
            boosting: vec![None; cars],
        }
    }

    /// 0x493f80.
    pub fn play(&mut self, mixer: &mut Mixer, id: u8, position: Vec3, velocity: Vec3, volume: f32) {
        let Some(ring) = self.rings.get_mut(usize::from(id).wrapping_sub(1)) else {
            return;
        };
        let Some(voice) = ring.take() else { return };
        for &emitter in &ring.voices[voice] {
            place(mixer, emitter, position, velocity);
            mixer.set_emitter_volume(emitter, volume);
            mixer.play(emitter, false, true);
        }
    }

    /// The boost loop of a car: 0x494030 when the burn begins, 0x4940b0 while it lasts, 0x494130 at its end.
    pub fn boost(&mut self, mixer: &mut Mixer, car: usize, at: Option<(Vec3, Vec3)>) {
        let Some(held) = self.boosting.get_mut(car) else { return };
        let ring = &mut self.rings[BOOSTING - 1];
        let Some((position, velocity)) = at else {
            if let Some(voice) = held.take() {
                for &emitter in &ring.voices[voice] {
                    mixer.set_emitter_volume(emitter, 0.0);
                    mixer.stop(emitter);
                }
            }
            return;
        };
        if held.is_none() {
            *held = ring.take();
            for &emitter in held.iter().flat_map(|&v| &ring.voices[v]) {
                mixer.set_emitter_volume(emitter, 0.0);
                mixer.play(emitter, true, false);
            }
        }
        for &emitter in held.iter().flat_map(|&v| &ring.voices[v]) {
            place(mixer, emitter, position, velocity);
            mixer.set_emitter_volume(emitter, 1.0);
        }
    }
}

fn place(mixer: &mut Mixer, emitter: EmitterId, position: Vec3, velocity: Vec3) {
    let e = mixer.emitter_mut(emitter);
    (e.position, e.velocity) = (position, velocity);
}
