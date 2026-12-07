//! WebAudio `AudioParam` automation, as the TypeScript engine uses it.
//!
//! [`Param`] is a parameter the engine only ever moves with `smooth()` (`cancelScheduledValues(now)` then
//! `setTargetAtTime(value, now, 0.035)`): from `now` on, the value approaches the target exponentially from wherever
//! the previous curve had it, `v(t) = target + (v(now) − target)·e^−(t−now)/τ`. Advancing that once per sample frame
//! with `v += (target − v)·(1 − e^−1/(τ·rate))` gives exactly the spec's curve at every frame.
//!
//! [`Automation`] is a parameter of a one-shot voice: a short list of `setValueAtTime`, `linearRampToValueAtTime`
//! and `exponentialRampToValueAtTime` events, evaluated in closed form at each frame's time as the spec defines them.

/// The time constant of `smooth()` in `audioEngine.ts`.
pub const SMOOTHING_TIME_CONSTANT: f64 = 0.035;

/// A parameter moved only by `setTargetAtTime`.
#[derive(Clone, Debug)]
pub struct Param {
    value: f64,
    /// The value at the previous frame.
    previous: f64,
    target: f64,
    /// `1 − e^(−1/(τ·rate))`.
    step: f64,
}

impl Param {
    /// A parameter at `value`, holding it until the first [`Param::set_target`].
    pub fn new(value: f64, sample_rate: f64) -> Param {
        Param {
            value,
            previous: value,
            target: value,
            step: 1.0 - (-1.0 / (SMOOTHING_TIME_CONSTANT * sample_rate)).exp(),
        }
    }

    /// `cancelScheduledValues(now); setTargetAtTime(target, now, 0.035)`.
    pub fn set_target(&mut self, target: f64) {
        self.target = target;
    }

    /// [`Param::set_target`] for an event whose time lies just before the current frame: Chromium converts the
    /// event's time (`currentTime`, `frame / rate` as a double) back to a frame, and when that rounds below the
    /// current frame the new curve starts from the last value it computed, the previous frame's, rather than the
    /// current one's.
    pub fn set_target_after(&mut self, target: f64, start: f64) {
        self.value = start;
        self.target = target;
    }

    /// The value at the previous frame (the current one's before any frame was rendered).
    pub fn previous(&self) -> f64 {
        self.previous
    }

    /// `cancelScheduledValues(now); setTargetAtTime(target, now, 0.035)` at `now`; `late` when `now` maps to just
    /// before the current frame (see [`Param::set_target_after`]).
    pub fn smooth(&mut self, target: f64, late: bool) {
        if late {
            self.set_target_after(target, self.previous);
        } else {
            self.set_target(target);
        }
    }

    /// The value at the current frame.
    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn target(&self) -> f64 {
        self.target
    }

    /// The value at the current frame, then advances one frame.
    #[inline]
    pub fn tick(&mut self) -> f64 {
        let value = self.value;
        self.previous = value;
        if value != self.target {
            let next = value + (self.target - value) * self.step;
            // Settled to within rounding: hold the target exactly (Chromium snaps setTarget curves the same way).
            self.value = if (next - self.target).abs() <= 1e-9 * self.target.abs().max(1e-3) {
                self.target
            } else {
                next
            };
        }
        value
    }
}

/// How an [`Automation`] event reaches its value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ramp {
    /// `setValueAtTime`.
    Set,
    /// `linearRampToValueAtTime`.
    Linear,
    /// `exponentialRampToValueAtTime`.
    Exponential,
}

/// Up to three automation events, in time order, after a default value.
#[derive(Clone, Copy, Debug)]
pub struct Automation {
    default: f64,
    events: [(Ramp, f64, f64); 3],
    len: usize,
}

impl Automation {
    pub fn new(default: f64) -> Automation {
        Automation {
            default,
            events: [(Ramp::Set, 0.0, 0.0); 3],
            len: 0,
        }
    }

    /// Adds an event at `time` seconds. Events must come in time order; a fourth is ignored.
    pub fn push(mut self, ramp: Ramp, value: f64, time: f64) -> Automation {
        if self.len < self.events.len() {
            self.events[self.len] = (ramp, time, value);
            self.len += 1;
        }
        self
    }

    /// The value at `time` seconds, per the Web Audio spec's event timeline.
    pub fn value_at(&self, time: f64) -> f64 {
        let mut previous_time = 0.0;
        let mut previous_value = self.default;
        for &(ramp, event_time, value) in &self.events[..self.len] {
            if time < event_time {
                return match ramp {
                    // Before a setValueAtTime the previous value holds.
                    Ramp::Set => previous_value,
                    Ramp::Linear => {
                        let span = event_time - previous_time;
                        if span <= 0.0 {
                            value
                        } else {
                            previous_value + (value - previous_value) * (time - previous_time) / span
                        }
                    }
                    Ramp::Exponential => {
                        let span = event_time - previous_time;
                        // The spec holds the previous value when the ramp cannot be exponential.
                        if previous_value == 0.0 || previous_value * value < 0.0 {
                            previous_value
                        } else if span <= 0.0 {
                            value
                        } else {
                            previous_value * (value / previous_value).powf((time - previous_time) / span)
                        }
                    }
                };
            }
            previous_time = event_time;
            previous_value = value;
        }
        previous_value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_target_follows_the_spec_curve() {
        let rate = 48_000.0;
        let mut param = Param::new(1.0, rate);
        param.set_target(0.25);
        let mut value = 0.0;
        for _ in 0..=4_800 {
            value = param.tick();
        }
        // 4800 frames after the event: target + (start − target)·e^(−0.1/0.035).
        let expected = 0.25 + 0.75 * (-0.1f64 / 0.035).exp();
        assert!((value - expected).abs() < 1e-9, "{value} vs {expected}");
    }

    #[test]
    fn retargeting_continues_from_the_current_value() {
        let rate = 44_100.0;
        let mut param = Param::new(0.0, rate);
        param.set_target(1.0);
        for _ in 0..441 {
            param.tick();
        }
        let at_switch = param.value();
        param.set_target(0.0);
        assert_eq!(param.tick(), at_switch);
        let next = param.tick();
        let expected = at_switch * (-1.0 / (0.035 * rate)).exp();
        assert!((next - expected).abs() < 1e-12);
    }

    #[test]
    fn envelope_matches_the_spec_ramps() {
        // playEnvelope: setValueAtTime(0, 1), linearRamp(0.5, 1.01), exponentialRamp(0.0001, 1.2).
        let env = Automation::new(0.0)
            .push(Ramp::Set, 0.0, 1.0)
            .push(Ramp::Linear, 0.5, 1.01)
            .push(Ramp::Exponential, 0.0001, 1.2);
        assert_eq!(env.value_at(0.5), 0.0);
        assert!((env.value_at(1.005) - 0.25).abs() < 1e-12);
        let mid = env.value_at(1.105);
        assert!((mid - 0.5 * (0.0001f64 / 0.5).powf(0.5)).abs() < 1e-12);
        assert_eq!(env.value_at(2.0), 0.0001);
    }
}
