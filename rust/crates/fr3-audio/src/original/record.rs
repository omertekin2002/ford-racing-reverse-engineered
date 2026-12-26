//! A list of everything that is called, to be compared with what the running original calls (`scripts/reference/probes/sound_calls.py`).

use std::cell::RefCell;

use fr3_api::sound::SoundEvent;

use super::device::Command;

/// One call.
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    /// 0x472a90: the mixer step.
    Mix,
    /// What input, menus and simulation have triggered, also when it is not heard.
    Event(SoundEvent),
    /// 0x4742e0.
    EffectsVolume(f32),
    /// 0x4759a0, balance included.
    MusicVolume(f32),
    /// 0x475de0, balance included.
    SpeechVolume(f32),
    /// 0x4758f0: the next track of the list starts.
    Track,
    /// A call to a sound buffer, or a new one.
    Buffer(Command),
}

/// The list. It is empty until somebody wants it.
#[derive(Debug, Default)]
pub(super) struct Record(RefCell<Option<Vec<Call>>>);

impl Record {
    pub(super) fn start(&self, on: bool) {
        *self.0.borrow_mut() = on.then(Vec::new);
    }

    pub(super) fn note(&self, call: Call) {
        if let Some(calls) = &mut *self.0.borrow_mut() {
            calls.push(call);
        }
    }

    pub(super) fn buffers(&self, commands: &[Command]) {
        if let Some(calls) = &mut *self.0.borrow_mut() {
            let of_effects = |c: &&Command| !matches!(c, Command::Stream(..));
            calls.extend(commands.iter().filter(of_effects).cloned().map(Call::Buffer));
        }
    }

    pub(super) fn take(&self) -> Vec<Call> {
        self.0.borrow_mut().as_mut().map(std::mem::take).unwrap_or_default()
    }
}
