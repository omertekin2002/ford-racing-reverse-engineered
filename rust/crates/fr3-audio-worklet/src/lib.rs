//! The sound buffers of the original ([`fr3_audio::original::device`]) for an `AudioWorkletProcessor` (`web/device-worklet.js`).
//!
//! The page runs [`fr3_audio::original::Sound::remote`] and posts the bytes of `take_message` after each pass; the processor copies
//! them into the buffer of [`fr3_device_input`], runs them with [`fr3_device_apply`], asks [`fr3_device_render`] for each 128 frames, and
//! posts back what [`fr3_device_ended`] gives, for `Sound::receive_ended`.
//!
//! The module has no imports and no glue, so the worklet instantiates it with `WebAssembly` alone.

use std::cell::RefCell;

use fr3_audio::original::device::Device;
use fr3_audio::original::remote;

/// Most frames of one call of [`fr3_device_render`].
const MAX_FRAMES: usize = 4096;

struct State {
    device: Device,
    input: Vec<u8>,
    interleaved: Vec<f32>,
    planar: Vec<f32>,
    ended: Vec<(u32, u32)>,
    ended_bytes: Vec<u8>,
    /// Messages that were not commands.
    errors: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<R>(otherwise: R, f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| s.borrow_mut().as_mut().map_or(otherwise, f))
}

/// Starts a silent device with `rate` frames per second.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_device_init(rate: u32) {
    let state = State {
        device: Device::new(rate),
        input: Vec::new(),
        interleaved: vec![0.0; MAX_FRAMES * 2],
        planar: vec![0.0; MAX_FRAMES * 2],
        ended: Vec::with_capacity(1024),
        ended_bytes: Vec::with_capacity(8 * 1024),
        errors: 0,
    };
    STATE.with(|s| *s.borrow_mut() = Some(state));
}

/// A buffer of `len` bytes for the next message; null before [`fr3_device_init`].
#[unsafe(no_mangle)]
pub extern "C" fn fr3_device_input(len: u32) -> *mut u8 {
    with(std::ptr::null_mut(), |s| {
        s.input.clear();
        s.input.resize(len as usize, 0);
        s.input.as_mut_ptr()
    })
}

/// Carries out the message in the input buffer; returns the number of broken messages so far.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_device_apply() -> u32 {
    with(0, |s| {
        let mut bytes = &s.input[..];
        while !bytes.is_empty() {
            let Some(command) = remote::read(&mut bytes) else {
                s.errors += 1;
                break;
            };
            s.device.run(command);
        }
        s.input = Vec::new();
        s.errors
    })
}

/// Mixes `frames` (at most 4096) frames: the left channel, and [`fr3_device_right_offset`] values later the right one.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_device_render(frames: u32) -> *const f32 {
    with(std::ptr::null(), |s| {
        let interleaved = &mut s.interleaved[..(frames as usize).min(MAX_FRAMES) * 2];
        s.device.render(interleaved);
        let (left, right) = s.planar.split_at_mut(MAX_FRAMES);
        for (i, [l, r]) in interleaved.as_chunks::<2>().0.iter().enumerate() {
            (left[i], right[i]) = (*l, *r);
        }
        s.planar.as_ptr()
    })
}

/// Where the right channel begins in what [`fr3_device_render`] returns, in values.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_device_right_offset() -> u32 {
    MAX_FRAMES as u32
}

/// Number of bytes at [`fr3_device_ended_bytes`]: the one-shots that have ended since the last call.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_device_ended() -> u32 {
    with(0, |s| {
        s.device.take_ended(&mut s.ended);
        s.ended_bytes.clear();
        for (buffer, start) in s.ended.drain(..) {
            s.ended_bytes.extend(buffer.to_le_bytes());
            s.ended_bytes.extend(start.to_le_bytes());
        }
        s.ended_bytes.len() as u32
    })
}

/// See [`fr3_device_ended`].
#[unsafe(no_mangle)]
pub extern "C" fn fr3_device_ended_bytes() -> *const u8 {
    with(std::ptr::null(), |s| s.ended_bytes.as_ptr())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use fr3_audio::original::device::{Command, Sample};

    use super::*;

    #[test]
    fn plays_a_message_and_tells_when_it_has_ended() {
        assert!(fr3_device_render(128).is_null());
        fr3_device_init(48_000);
        let sample = Sample {
            rate: 48_000,
            channels: 1,
            effects: false,
            // more than the first block of 10 ms
            pcm: vec![8192; 600],
        };
        let commands = [
            Command::Sample(0, Arc::new(sample)),
            Command::Buffer(0, 0),
            Command::Pan(0, -10_000),
            Command::Play {
                buffer: 0,
                looped: false,
                rewind: true,
                start: 7,
            },
        ];
        let mut message = Vec::new();
        commands.iter().for_each(|c| remote::write(c, &mut message));
        let send = |bytes: &[u8]| {
            let input = fr3_device_input(bytes.len() as u32);
            // SAFETY: the buffer has the length that was asked for
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), input, bytes.len()) };
            fr3_device_apply()
        };
        assert_eq!(send(&message), 0);
        // SAFETY: the pointers and lengths are those of the module's own buffers
        let render = || unsafe { std::slice::from_raw_parts(fr3_device_render(128), MAX_FRAMES * 2) }.to_vec();
        let first = render();
        assert!((first[64] - 0.25).abs() < 1e-6);
        assert_eq!(first[MAX_FRAMES + 64], 0.0);
        assert_eq!(fr3_device_ended(), 0);
        (0..3).for_each(|_| drop(render()));
        assert_eq!(fr3_device_ended(), 8);
        let ended = unsafe { std::slice::from_raw_parts(fr3_device_ended_bytes(), 8) };
        assert_eq!(remote::read_ended(ended).collect::<Vec<_>>(), [(0, 7)]);
        assert_eq!(send(&[250]), 1);
    }
}
