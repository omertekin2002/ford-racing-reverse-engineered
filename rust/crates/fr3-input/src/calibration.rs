//! The CALIBRATION page (`input-controls.md` 5.1): what it reads from the device and what it stores in it.

use crate::device::{AXES, JoyState};
use fr3_base::{Real, r};

/// Axes of the page: X, Y, Z, RX, RY, RZ. The sliders are not calibrated.
pub const CALIBRATED: usize = 6;

/// An axis on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Travel {
    /// Smallest value seen.
    pub min: i32,
    /// Largest value seen.
    pub max: i32,
    /// Value now.
    pub now: i32,
}

impl Default for Travel {
    /// 0x4a8d70.
    fn default() -> Self {
        Self {
            min: 99999,
            max: -99999,
            now: 0,
        }
    }
}

impl Travel {
    /// 0x479920: takes the raw value of this pass, `None` when the device cannot be read. Returns the place of the slider, 0..=1.
    pub fn read(&mut self, raw: Option<i32>) -> f32 {
        let Some(raw) = raw else { return 0.5 };
        self.min = self.min.min(raw);
        self.max = self.max.max(raw);
        self.now = raw;
        let width = Real::int(self.max.wrapping_sub(self.min)).abs().s();
        if width == 0.0 {
            return 0.5;
        }
        let part = (Real::ONE / width).s();
        let way = (r(Real::int(raw).s()) - Real::int(self.min).s()).s();
        if r(way) * part < 0.0 {
            return 0.0;
        }
        (r(way) * part).s().min(1.0)
    }
}

/// DIPROP_CALIBRATION of an axis as 0x479a50 sets it: the values that become the lower end, the middle and the upper end of its range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calibration {
    /// Raw value of the lower end.
    pub min: i32,
    /// Raw value of the middle.
    pub center: i32,
    /// Raw value of the upper end.
    pub max: i32,
}

impl From<Travel> for Calibration {
    fn from(t: Travel) -> Self {
        Self {
            min: t.min,
            center: t.min.wrapping_add(t.max) / 2,
            max: t.max,
        }
    }
}

impl Calibration {
    /// What DirectInput makes of a raw value: straight lines from the lower end to the middle and from there to the upper end.
    pub fn apply(&self, raw: i32, range: (i32, i32)) -> i32 {
        let [raw, min, center, max] = [raw, self.min, self.center, self.max].map(i64::from);
        let (low, high) = (i64::from(range.0), i64::from(range.1));
        let middle = low + (high - low) / 2;
        let line = |x: i64, from: i64, to: i64, a: i64, b: i64| {
            if to > from {
                a + (x - from) * (b - a) / (to - from)
            } else {
                a
            }
        };
        let v = if raw < center {
            line(raw.max(min), min, center, low, middle)
        } else {
            line(raw.min(max), center, max, middle, high)
        };
        v as i32
    }
}

/// Applies the calibration of a device, axis by axis.
pub(crate) fn apply(
    state: &mut JoyState,
    calibration: &[Option<Calibration>; CALIBRATED],
    ranges: &[(i32, i32); AXES],
) {
    for (i, c) in calibration.iter().enumerate() {
        if let Some(c) = c {
            state.axes[i] = c.apply(state.axes[i], ranges[i]);
        }
    }
}
