//! The original's sound system in software (`audio-effects.md`, `music-speech-movies.md`). It replaces
//! [`crate::engine`]; until `fr3-play` uses it both exist.
//!
//! | file | task |
//! |---|---|
//! | this file, [`mixer`], [`cars`], [`places`], [`ambience`], [`interface`], [`reverb`] | audio-effects |
//! | [`music`], [`speech`] | audio-music |

pub mod ambience;
pub mod cars;
pub mod interface;
pub mod mixer;
pub mod music;
pub mod places;
pub mod reverb;
pub mod speech;

use fr3_api::sound::{RaceSound, SoundEvent};

/// Gives any file of the game directory, unpacked, by its upper-case path with `/`.
pub type Files = std::sync::Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Volumes of the profile, 0..=1 (0x4a1670).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volumes {
    /// Volume 2.
    pub race_music: f32,
    /// Volume 3.
    pub menu_music: f32,
    /// Volume 4: engines and effects, also interface sounds.
    pub effects: f32,
    /// Volume 5.
    pub speech: f32,
}

/// The sound system.
pub struct Sound {}

impl Sound {
    /// Loads what the menus need. `rate` is the output rate.
    pub fn new(files: Files, rate: u32) -> Self {
        let _ = (files, rate);
        todo!("audio-effects: 0x51cbd0")
    }

    /// Profile volumes changed.
    pub fn set_volumes(&mut self, volumes: Volumes) {
        let _ = volumes;
        todo!("audio-effects: 0x4a1670")
    }

    /// Loads the banks of a race: track name, car records by grid index, number of humans, mode (0x51cc00).
    pub fn load_race(&mut self, track: &str, cars: &[u16], humans: usize, mode: i32) -> Result<(), String> {
        let _ = (track, cars, humans, mode);
        todo!("audio-effects: 0x51cc00")
    }

    /// Releases them.
    pub fn unload_race(&mut self) {
        todo!("audio-effects")
    }

    /// One main-loop pass, in the original's order: the mixer step 0x472a90 on what the last pass left, then `events`,
    /// then cars and ambience of `race`.
    pub fn pass(&mut self, events: &[SoundEvent], race: Option<&RaceSound>, replay: bool, dt: f32) {
        let _ = (events, race, replay, dt);
        todo!("audio-effects: 0x472a90")
    }

    /// The announcer speaks (0x475d60).
    pub fn is_speaking(&self) -> bool {
        todo!("audio-music: 0x475d60")
    }

    /// Mixes interleaved stereo.
    pub fn render(&mut self, out: &mut [f32]) {
        let _ = out;
        todo!("audio-effects")
    }
}
