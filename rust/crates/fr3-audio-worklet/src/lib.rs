//! fr3-audio's [`AudioEngine`] for an `AudioWorkletProcessor` (`fr3-play/web/audio-worklet.js`).
//!
//! The module has no imports and no wasm-bindgen glue, so the worklet instantiates it with `WebAssembly` alone. The
//! processor calls [`fr3_audio_init`] with the context's rate, copies each message's commands
//! ([`fr3_audio::remote`]) into the buffer [`fr3_audio_input`] returns and runs them with [`fr3_audio_apply`], and
//! asks [`fr3_audio_render`] for every 128-frame quantum, which comes back planar: the left channel, then the right.
//! Rendering never allocates; the buffers grow only in `fr3_audio_input` and while commands run.
//!
//! The same module resamples the game's samples in the browser's Web Worker (`fr3-play/web/audio-decoder.js`): the
//! worker copies a resample job ([`fr3_audio::job`]) into the buffer [`fr3_decode_input`] returns, runs it with
//! [`fr3_decode_run`] and hands the commands [`fr3_decode_output`] points at back to the page, for the worklet. The
//! worklet never calls these, and the worker never renders.
//!
//! The port of the original's sound uses the other half of this module, [`device`]; what is in this file goes with `fr3_audio::engine`.
//!
//! WebAssembly runs a module on one thread, and each export runs to completion, so the state lives in a
//! thread-local.

pub mod device;

use std::cell::RefCell;

use fr3_audio::{AudioEngine, apply_commands, run_resample_job};

struct State {
    engine: AudioEngine,
    input: Vec<u8>,
    interleaved: Vec<f32>,
    planar: Vec<f32>,
    /// Commands that failed to apply, for the page to report.
    errors: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Room for this many frames per render call without growing (WebAudio renders 128).
const MAX_FRAMES: usize = 4096;

/// Starts a fresh engine at `sample_rate`.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_audio_init(sample_rate: u32) {
    STATE.with(|state| {
        *state.borrow_mut() = Some(State {
            engine: AudioEngine::new(sample_rate),
            input: Vec::new(),
            interleaved: vec![0.0; MAX_FRAMES * 2],
            planar: vec![0.0; MAX_FRAMES * 2],
            errors: 0,
        });
    });
}

fn with<R>(f: impl FnOnce(&mut State) -> R, otherwise: R) -> R {
    STATE.with(|state| state.borrow_mut().as_mut().map_or(otherwise, f))
}

/// A buffer of `len` bytes for the next commands; null before [`fr3_audio_init`].
#[unsafe(no_mangle)]
pub extern "C" fn fr3_audio_input(len: u32) -> *mut u8 {
    with(
        |s| {
            s.input.clear();
            s.input.resize(len as usize, 0);
            s.input.as_mut_ptr()
        },
        std::ptr::null_mut(),
    )
}

/// Runs the commands in the input buffer; returns how many commands batches have failed so far.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_audio_apply() -> u32 {
    with(
        |s| {
            if apply_commands(&mut s.engine, &s.input).is_err() {
                s.errors += 1;
            }
            s.input = Vec::new();
            s.errors
        },
        0,
    )
}

/// Renders `frames` (at most 4096) stereo frames and returns them planar, left then right; null before
/// [`fr3_audio_init`].
#[unsafe(no_mangle)]
pub extern "C" fn fr3_audio_render(frames: u32) -> *const f32 {
    with(
        |s| {
            let frames = (frames as usize).min(MAX_FRAMES);
            let interleaved = &mut s.interleaved[..frames * 2];
            s.engine.render_stereo(interleaved);
            let (left, right) = s.planar.split_at_mut(MAX_FRAMES);
            for (i, pair) in interleaved.as_chunks::<2>().0.iter().enumerate() {
                left[i] = pair[0];
                right[i] = pair[1];
            }
            s.planar.as_ptr()
        },
        std::ptr::null(),
    )
}

/// The offset of the right channel in what [`fr3_audio_render`] returns, in samples.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_audio_right_offset() -> u32 {
    MAX_FRAMES as u32
}

/// The Web Worker's resampling: the job's bytes in, the commands out.
#[derive(Default)]
struct Decoder {
    input: Vec<u8>,
    output: Vec<u8>,
}

thread_local! {
    static DECODER: RefCell<Decoder> = RefCell::new(Decoder::default());
}

/// A buffer of `len` bytes for the next resample job.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_decode_input(len: u32) -> *mut u8 {
    DECODER.with(|d| {
        let mut d = d.borrow_mut();
        d.input.clear();
        d.input.resize(len as usize, 0);
        d.input.as_mut_ptr()
    })
}

/// Runs the resample job in the input buffer; returns the length of the commands it wrote (at
/// [`fr3_decode_output`]), or `u32::MAX` when the job is malformed.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_decode_run() -> u32 {
    DECODER.with(|d| {
        let mut d = d.borrow_mut();
        let job = run_resample_job(&d.input);
        d.input = Vec::new();
        match job {
            Ok(commands) => {
                d.output = commands;
                d.output.len() as u32
            }
            Err(_) => {
                d.output = Vec::new();
                u32::MAX
            }
        }
    })
}

/// The commands the last [`fr3_decode_run`] wrote.
#[unsafe(no_mangle)]
pub extern "C" fn fr3_decode_output() -> *const u8 {
    DECODER.with(|d| d.borrow().output.as_ptr())
}

#[cfg(test)]
mod tests {
    use fr3_audio::{AudioControl, CommandWriter, MenuSound};

    use super::*;

    #[test]
    fn renders_what_the_commands_ask_for() {
        assert!(fr3_audio_render(128).is_null());
        fr3_audio_init(48_000);
        let mut writer = CommandWriter::default();
        writer.play_menu(MenuSound::Confirm);
        let bytes = writer.take();
        let input = fr3_audio_input(bytes.len() as u32);
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), input, bytes.len()) };
        assert_eq!(fr3_audio_apply(), 0);
        let mut reference = AudioEngine::new(48_000);
        reference.play_menu(MenuSound::Confirm);
        let mut expected = vec![0.0; 256];
        let mut peak = 0.0f32;
        for _ in 0..40 {
            reference.render_stereo(&mut expected);
            let out = fr3_audio_render(128);
            let planar = unsafe { std::slice::from_raw_parts(out, MAX_FRAMES * 2) };
            for i in 0..128 {
                assert_eq!(planar[i], expected[2 * i]);
                assert_eq!(planar[MAX_FRAMES + i], expected[2 * i + 1]);
                peak = peak.max(planar[i].abs());
            }
        }
        assert!(peak > 0.01);
        let input = fr3_audio_input(1);
        unsafe { *input = 250 };
        assert_eq!(fr3_audio_apply(), 1);
    }

    #[test]
    fn resamples_a_job_into_its_commands() {
        use fr3_audio::{Pcm, resample_job};
        let mut writer = CommandWriter::default();
        writer.set_shared_audio(fr3_audio::SharedAudio {
            boost: Some(std::sync::Arc::new(Pcm {
                sample_rate: 22_050,
                channels: 1,
                data: vec![0.25; 300],
            })),
            ..Default::default()
        });
        let job = resample_job(48_000, &writer.take());
        let input = fr3_decode_input(job.len() as u32);
        unsafe { std::ptr::copy_nonoverlapping(job.as_ptr(), input, job.len()) };
        let len = fr3_decode_run();
        let out = unsafe { std::slice::from_raw_parts(fr3_decode_output(), len as usize) };
        assert_eq!(out, fr3_audio::run_resample_job(&job).unwrap().as_slice());
        assert!(out.len() > 600 * 4);
        let input = fr3_decode_input(1);
        unsafe { *input = 99 };
        assert_eq!(fr3_decode_run(), u32::MAX);
    }
}
