//! `VIBRATE/PC.DAT` (0x497b30).

use super::names::VIBRATIONS;
use super::{Files, Result, Tag, with_file};
use fr3_base::mem::Field;
use fr3_base::original;

original! {
    /// A STEP of an effect, 0x10 bytes.
    pub struct Step: 0x10 {
        /// Motor.
        0x0 motor: i32,
        /// Seconds after the start of the effect.
        0x4 start: f32,
        /// Strength, 0..1.
        0x8 strength: f32,
        /// Seconds.
        0xc duration: f32,
    }

    /// An effect, 0xf4 bytes (table 0x8d8c74).
    pub struct Vibration: 0xf4 {
        /// Index of [`VIBRATIONS`].
        0x00 id: i32,
        /// At most 10.
        0x44 steps: Vec<Step> = |m, at| m.array(at + 0x54, m.get::<i32>(at + 0x44)? as usize),
        /// End of the last step, s.
        0x50 length: f32,
    }
}

/// The effects by index of [`VIBRATIONS`].
pub fn vibrations(files: Files) -> Result<Vec<Vibration>> {
    with_file(files, "DATA/ASCII/VIBRATE/PC.DAT", |s| {
        let mut list = vec![Vibration::zero(); VIBRATIONS.len()];
        let mut now = 0;
        loop {
            match s.tag() {
                Tag::End => return Ok(list),
                Tag::Name("BEGIN_VIBRATION") => {
                    now = s.choice(&VIBRATIONS)? as usize;
                    list[now].id = now as i32;
                }
                Tag::Name("END_VIBRATION") => {}
                Tag::Name("STEP") => {
                    let motor = s.int()?;
                    let [start, duration, strength] = s.floats()?;
                    let v = &mut list[now];
                    if v.steps.len() < 10 {
                        v.length = v.length.max((fr3_base::r(duration) + start).s());
                        v.steps.push(Step {
                            motor,
                            start,
                            strength,
                            duration,
                        });
                    }
                }
                tag => return s.unexpected(tag),
            }
        }
    })
}
