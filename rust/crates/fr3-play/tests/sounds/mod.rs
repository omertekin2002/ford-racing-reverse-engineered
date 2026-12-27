//! What the port calls to make a sound, as lines of text: those of the running original look the same (`examples/sound_calls.rs`).
#![allow(dead_code)] // not every user needs everything

use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

use fr3_api::sound::{Music, SoundEvent, UiSound};
use fr3_audio::original::device::Command;
use fr3_audio::original::record::Call;
use fr3_base::Vec3;
use fr3_play::files::GameFiles;
use fr3_play::gameflow::Game;

#[path = "../common/mod.rs"]
mod common;
#[path = "../../../fr3-audio/tests/common/mod.rs"]
mod device;

#[allow(unused_imports)] // the same
pub use common::*;

/// Lines `# race TRACK CAR MODE LAPS CAR,CAR,..` in a script (up to six) are the races that QUICK RACE starts one after the other.
pub fn quick_race(files: &mut GameFiles, script: &str) {
    let races: Vec<String> = script
        .lines()
        .filter_map(|l| l.strip_prefix("# race "))
        .map(race)
        .collect();
    let real = files.get.clone();
    files.get = Arc::new(move |path| {
        let number = path
            .split_once("GAMEPLAY/QRACE_")
            .and_then(|(_, n)| n.strip_suffix(".DAT")?.parse::<usize>().ok());
        match number.and_then(|n| races.get(n - 1)) {
            Some(race) => Some(race.clone().into_bytes()),
            None => real(path),
        }
    });
}

/// The text of a race file.
fn race(line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let [track, car, mode, laps, others] = words[..] else {
        panic!("{line}")
    };
    let mut text = format!(":TRACK {track}\n:GAMEPLAY {mode}\n:NUMBER_OF_LAPS {laps}\n");
    let _ = writeln!(
        text,
        ":PARTICIPANT\n:PLAYER_INDEX PLAYER_ONE\n:CAR {car}\n:CONTROL PLAYER_ACTIVE"
    );
    for car in others.split(',').filter(|c| *c != "-") {
        let _ = writeln!(text, ":PARTICIPANT\n:CAR {car}\n:CONTROL AI_ACTIVE");
    }
    text + ":END\n"
}

/// What is kept of the calls of a pass: the lower half of their FNV-1a hash. The names of samples do not count, only the numbers of the buffers.
pub fn hash(lines: &[String]) -> u16 {
    let without_name = |l: &String| match l.split_once(':') {
        Some((number, rest)) if number.parse::<u32>().is_ok() => {
            format!("{number}:{}", rest.find(' ').map_or("", |at| &rest[at..]))
        }
        _ => l.clone(),
    };
    let lines: Vec<String> = lines.iter().map(without_name).collect();
    let bytes = lines.iter().flat_map(|l| l.bytes().chain(*b"\n"));
    bytes.fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)) as u16
}

/// The names of the port's buffers by their number. The original's are counted emitter by emitter: with two players that is not the order in which they were
/// made. `name` gives that of a place in this order.
pub fn names(game: &Game, name: impl Fn(u32) -> Option<String>) -> HashMap<u32, String> {
    let states = game.sound().mixer().states();
    (0..)
        .zip(states)
        .map(|(i, (id, ..))| (id, name(i).unwrap_or(format!("{i}:"))))
        .collect()
}

/// Turns records into lines.
#[derive(Default)]
pub struct Port {
    quiet: Quiet,
    buffers: device::Buffers,
}

impl Port {
    /// One line for each call. `names`: those of the buffers by their number, `new_names`: those behind a new set of channels.
    pub fn calls(
        &mut self,
        record: &[Call],
        names: &HashMap<u32, String>,
        new_names: &HashMap<u32, String>,
    ) -> Vec<String> {
        let mut names = names;
        let mut out = Vec::new();
        for call in record {
            let line = match call {
                Call::Mix => "mix".to_owned(),
                Call::EffectsVolume(v) => format!("effects: volume {v}"),
                Call::MusicVolume(v) => format!("music: volume {v:.4}"),
                Call::SpeechVolume(v) => format!("announcer: volume {v}"),
                Call::Track => "music: next track".to_owned(),
                Call::Event(event) => match text(event) {
                    Some(line) => line,
                    None => continue,
                },
                Call::Buffer(command) => {
                    if let Command::Clear = command {
                        self.buffers = device::Buffers::default();
                        names = new_names;
                    }
                    for [what, buffer, value] in self.buffers.calls(command) {
                        let mut line = names.get(&buffer).cloned().unwrap_or(format!("{buffer}:"));
                        let what = ["rewind", "frequency", "play", "stop", "volume", "pan", "reverb"][what as usize];
                        let _ = write!(line, " {what}");
                        if !matches!(what, "rewind" | "stop") {
                            let _ = write!(line, " {}", value as i32);
                        }
                        out.push(line);
                    }
                    continue;
                }
            };
            out.push(line);
        }
        self.quiet.filter(&mut out);
        out
    }
}

/// Leaves out what makes no difference: music that is stopped when none plays, the end of a boost when none burns.
#[derive(Default)]
pub struct Quiet {
    plays: bool,
    burns: bool,
}

impl Quiet {
    pub fn filter(&mut self, lines: &mut Vec<String>) {
        lines.retain(|line| {
            let stop = line == "music: stop";
            let kept = !stop || self.plays;
            self.plays = !stop && (self.plays || line == "music: next track");
            let burnt = self.burns;
            if line.starts_with("boost ") {
                self.burns = line != "boost off";
            }
            kept && (burnt || line != "boost off")
        });
    }
}

fn place([a, b]: [&Vec3; 2]) -> String {
    [a.x, a.y, a.z, b.x, b.y, b.z].map(|v| v.to_string()).join(" ")
}

fn number(sound: UiSound) -> u8 {
    sound as u8
}

fn text(event: &SoundEvent) -> Option<String> {
    Some(match event {
        SoundEvent::Ui(sound) => format!("interface {}", number(*sound)),
        SoundEvent::UiInRace(sound) => format!("interface in race {}", number(*sound)),
        SoundEvent::UiLoop(sound, on) => format!("loop {} {}", number(*sound), if *on { "on" } else { "off" }),
        SoundEvent::Place {
            id,
            position,
            velocity,
            volume,
        } => format!("place {id} {} {volume}", place([position, velocity])),
        SoundEvent::Boost { at: Some((p, v)), .. } => format!("boost {}", place([p, v])),
        SoundEvent::Boost { at: None, .. } => "boost off".to_owned(),
        SoundEvent::Speech { line, in_race, force } => {
            if *in_race {
                format!("say in race {} {}", line.0, u8::from(*force))
            } else {
                format!("say {}", line.0)
            }
        }
        SoundEvent::SpeechStop => "announcer: stop".to_owned(),
        SoundEvent::Balance(balance) => format!("balance {}", *balance as u8),
        SoundEvent::PauseAll => "pause all".to_owned(),
        SoundEvent::ResumeAll => "resume all".to_owned(),
        SoundEvent::ResumeInterface => "resume interface".to_owned(),
        SoundEvent::Music(Music::None) => "music: stop".to_owned(),
        SoundEvent::MusicPause => "music: pause".to_owned(),
        SoundEvent::MusicResume => "music: go on".to_owned(),
        // they have calls of their own
        SoundEvent::Music(_)
        | SoundEvent::Mix
        | SoundEvent::EffectsVolume(_)
        | SoundEvent::MenuMusicVolume(_)
        | SoundEvent::ProfileVolumes { .. } => return None,
    })
}
