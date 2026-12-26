//! Interface sounds (`audio-effects.md` 7).

use fr3_api::sound::UiSound;

use super::bank::Bank;
use super::mixer::{EmitterId, Kind, Mixer};

/// Samples of `SND/UI.SPC` by [`UiSound`] - 1 (0x594bb8).
#[rustfmt::skip]
const SAMPLES: [&str; 17] = [
    "ACCEPT", "BACK", "BOOST_EMPTY", "BOOST_ON", "CLOCK", "COUNTDOWN", "GO", "HORIZONTAL", "LOCKED", "NEGATIVE", "POSITIVE",
    "RACE_ICON_ON", "RECHARGE", "SLIDE", "TIMER_SLIDE", "VERTICAL", "WARNING",
];

/// One voice for each sound, in the middle and at its own rate. None while a race is made or taken down (0x51cdc0).
#[derive(Debug, Default)]
pub struct Interface {
    voices: Vec<EmitterId>,
}

impl Interface {
    /// 0x51ccd0.
    pub fn new(mixer: &mut Mixer, bank: &Bank) -> Self {
        let voices = SAMPLES.map(|name| {
            let emitter = mixer.emitter(None);
            if let Some(sample) = bank.find(&format!("SOUND_SAMPLE_UI_{name}")) {
                let channel = mixer.channel(emitter, sample, Kind::Interface);
                mixer.set_frequency(channel, sample.rate as i32);
                mixer.set_volume(channel, 1.0);
            }
            emitter
        });
        Self { voices: voices.into() }
    }

    fn voice(&self, sound: UiSound) -> Option<EmitterId> {
        self.voices.get(sound as usize - 1).copied()
    }

    /// 0x51ce00.
    pub fn play(&self, mixer: &mut Mixer, sound: UiSound) {
        if let Some(voice) = self.voice(sound) {
            mixer.play(voice, false, true);
        }
    }

    /// 0x51ce50 and 0x51ce70.
    pub fn set_loop(&self, mixer: &mut Mixer, sound: UiSound, on: bool) {
        match self.voice(sound) {
            Some(voice) if on => mixer.play(voice, true, false),
            Some(voice) => mixer.stop(voice),
            None => {}
        }
    }

    /// 0x51d140: a new balance is in force.
    pub fn rebalance(&self, mixer: &mut Mixer) {
        self.voices.iter().for_each(|&v| mixer.set_emitter_volume(v, 1.0));
    }

    /// 0x51ce90: the interface goes on while all else stays paused.
    pub fn resume(&self, mixer: &mut Mixer) {
        self.voices.iter().for_each(|&v| mixer.resume(v));
    }
}
