//! What the comparisons with the original share.
#![allow(dead_code)] // not every test needs everything

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use fr3_audio::original::Files;
use fr3_audio::original::device::Command;

/// The files of the game.
pub fn game_files() -> Files {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    let vfs = fr3_vfs::DirVfs::open(&game).expect("the game's files");
    Arc::new(move |path: &str| fr3_vfs::Vfs::read_unpacked(&vfs, path).ok())
}

/// The buffers as the original sees them: turns the port's commands into the calls that reach DirectSound.
#[derive(Default)]
pub struct Buffers {
    pub playing: HashMap<u32, bool>,
    looped: HashMap<u32, bool>,
    frequency: HashMap<u32, u32>,
}

impl Buffers {
    /// Operation, buffer and value of each call that a command makes.
    pub fn calls(&mut self, command: &Command) -> Vec<[u32; 3]> {
        let mut calls = Vec::new();
        match *command {
            Command::Play {
                buffer, looped, rewind, ..
            } => {
                if rewind && !self.playing.get(&buffer).is_some_and(|p| *p) {
                    calls.push([0, buffer, 0]);
                }
                if self.frequency.get(&buffer).is_some_and(|&f| f != 0 && f < 1000) {
                    calls.push([1, buffer, 0]);
                    self.frequency.insert(buffer, 0);
                }
                self.playing.insert(buffer, true);
                self.looped.insert(buffer, looped);
                calls.push([2, buffer, u32::from(looped)]);
            }
            Command::Stop(b) => {
                self.playing.insert(b, false);
                calls.push([3, b, 0]);
            }
            Command::Rewind(b) => calls.push([0, b, 0]),
            Command::Volume(b, level) => calls.push([4, b, level as u32]),
            Command::Pan(b, level) => calls.push([5, b, level as u32]),
            Command::Frequency(b, f) => {
                self.frequency.insert(b, f);
                calls.push([1, b, f]);
            }
            // the plugin stops a sounding buffer for the change (P:bc30)
            Command::Reverb(b, on) if self.playing.get(&b).is_some_and(|p| *p) => {
                calls.extend([[3, b, 0], [6, b, u32::from(on)], [2, b, u32::from(self.looped[&b])]]);
            }
            Command::Reverb(b, on) => calls.push([6, b, u32::from(on)]),
            Command::Focus(_) => {}
            Command::Sample(..) | Command::Buffer(..) | Command::Clear | Command::Stream(..) => {}
        }
        calls
    }
}
