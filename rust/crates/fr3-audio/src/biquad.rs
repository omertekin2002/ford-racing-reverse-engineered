//! `BiquadFilterNode`'s lowpass, highpass and bandpass filters with the Web Audio spec's coefficient formulas (the
//! Audio EQ Cookbook's, with lowpass and highpass `Q` in decibels), as Chromium computes them: the frequency is
//! normalised to Nyquist and clamped, and the degenerate cutoffs pass or block the signal outright.

use std::f64::consts::PI;

/// The filter types the engine uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterType {
    Lowpass,
    Highpass,
    Bandpass,
}

/// Normalised biquad coefficients (`a0` divided out).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Coefficients {
    fn normalized(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Coefficients {
        let scale = 1.0 / a0;
        Coefficients {
            b0: b0 * scale,
            b1: b1 * scale,
            b2: b2 * scale,
            a1: a1 * scale,
            a2: a2 * scale,
        }
    }

    const PASS: Coefficients = Coefficients {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };
    const BLOCK: Coefficients = Coefficients {
        b0: 0.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    /// The coefficients for `frequency` in Hz and `q` (decibels for lowpass and highpass) at `sample_rate`.
    pub fn new(kind: FilterType, frequency: f64, q: f64, sample_rate: f64) -> Coefficients {
        let nyquist = sample_rate * 0.5;
        let normalized = (frequency / nyquist).clamp(0.0, 1.0);
        match kind {
            FilterType::Lowpass | FilterType::Highpass => {
                let lowpass = kind == FilterType::Lowpass;
                if normalized >= 1.0 {
                    return if lowpass { Self::PASS } else { Self::BLOCK };
                }
                if normalized <= 0.0 {
                    return if lowpass { Self::BLOCK } else { Self::PASS };
                }
                let resonance = 10f64.powf(q * 0.05);
                let theta = PI * normalized;
                let alpha = theta.sin() / (2.0 * resonance);
                let cosw = theta.cos();
                if lowpass {
                    let beta = (1.0 - cosw) * 0.5;
                    Self::normalized(beta, 2.0 * beta, beta, 1.0 + alpha, -2.0 * cosw, 1.0 - alpha)
                } else {
                    let beta = (1.0 + cosw) * 0.5;
                    Self::normalized(beta, -2.0 * beta, beta, 1.0 + alpha, -2.0 * cosw, 1.0 - alpha)
                }
            }
            FilterType::Bandpass => {
                if normalized <= 0.0 || normalized >= 1.0 {
                    return Self::BLOCK;
                }
                if q <= 0.0 {
                    return Self::PASS;
                }
                let w0 = PI * normalized;
                let alpha = w0.sin() / (2.0 * q);
                let k = w0.cos();
                Self::normalized(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * k, 1.0 - alpha)
            }
        }
    }
}

/// A stereo biquad that recomputes its coefficients whenever its frequency or `Q` changes (a-rate parameters under
/// automation are sample-accurate in Chromium).
#[derive(Clone, Debug)]
pub struct Biquad {
    pub kind: FilterType,
    sample_rate: f64,
    frequency: f64,
    q: f64,
    coefficients: Coefficients,
    /// Per channel: x1, x2, y1, y2.
    state: [[f64; 4]; 2],
}

impl Biquad {
    pub fn new(kind: FilterType, frequency: f64, q: f64, sample_rate: f64) -> Biquad {
        Biquad {
            kind,
            sample_rate,
            frequency,
            q,
            coefficients: Coefficients::new(kind, frequency, q, sample_rate),
            state: [[0.0; 4]; 2],
        }
    }

    /// Filters one stereo frame with the filter at `frequency` and `q`.
    #[inline]
    pub fn process(&mut self, frequency: f64, q: f64, input: [f32; 2]) -> [f32; 2] {
        if frequency != self.frequency || q != self.q {
            self.frequency = frequency;
            self.q = q;
            self.coefficients = Coefficients::new(self.kind, frequency, q, self.sample_rate);
        }
        let c = self.coefficients;
        let mut out = [0.0f32; 2];
        for (channel, state) in self.state.iter_mut().enumerate() {
            let x = input[channel] as f64;
            let [x1, x2, y1, y2] = *state;
            let y = c.b0 * x + c.b1 * x1 + c.b2 * x2 - c.a1 * y1 - c.a2 * y2;
            // Flush denormals so a silent filter stays cheap.
            let y = if y.abs() < 1e-30 { 0.0 } else { y };
            *state = [x, x1, y, y1];
            out[channel] = y as f32;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Coefficients, b: [f64; 5]) {
        let got = [a.b0, a.b1, a.b2, a.a1, a.a2];
        for (g, e) in got.iter().zip(b) {
            assert!((g - e).abs() < 1e-12, "{got:?} vs {b:?}");
        }
    }

    /// The spec's formulas written out independently: w0 = 2π·f0/Fs, α_QdB = sin(w0) / (2·10^(Q/20)), α_Q = sin(w0)/(2Q).
    fn spec(kind: FilterType, f0: f64, q: f64, fs: f64) -> [f64; 5] {
        let w0 = 2.0 * PI * f0 / fs;
        let (sin, cos) = w0.sin_cos();
        let (b0, b1, b2, a0, a1, a2) = match kind {
            FilterType::Lowpass => {
                let alpha = sin / (2.0 * 10f64.powf(q / 20.0));
                (
                    (1.0 - cos) / 2.0,
                    1.0 - cos,
                    (1.0 - cos) / 2.0,
                    1.0 + alpha,
                    -2.0 * cos,
                    1.0 - alpha,
                )
            }
            FilterType::Highpass => {
                let alpha = sin / (2.0 * 10f64.powf(q / 20.0));
                (
                    (1.0 + cos) / 2.0,
                    -(1.0 + cos),
                    (1.0 + cos) / 2.0,
                    1.0 + alpha,
                    -2.0 * cos,
                    1.0 - alpha,
                )
            }
            FilterType::Bandpass => {
                let alpha = sin / (2.0 * q);
                (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos, 1.0 - alpha)
            }
        };
        [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
    }

    #[test]
    fn coefficients_match_the_spec() {
        for (kind, f0, q, fs) in [
            (FilterType::Lowpass, 145.0, 0.8, 48_000.0),
            (FilterType::Lowpass, 3400.0, 0.65, 44_100.0),
            (FilterType::Highpass, 260.0, 1.0, 48_000.0),
            (FilterType::Highpass, 1550.0, 1.0, 22_050.0),
            (FilterType::Bandpass, 2150.0, 5.0, 48_000.0),
            (FilterType::Bandpass, 460.0, 0.6, 44_100.0),
        ] {
            close(Coefficients::new(kind, f0, q, fs), spec(kind, f0, q, fs));
        }
    }

    #[test]
    fn degenerate_cutoffs_pass_or_block() {
        assert_eq!(
            Coefficients::new(FilterType::Lowpass, 30_000.0, 1.0, 48_000.0),
            Coefficients::PASS
        );
        assert_eq!(
            Coefficients::new(FilterType::Lowpass, 0.0, 1.0, 48_000.0),
            Coefficients::BLOCK
        );
        assert_eq!(
            Coefficients::new(FilterType::Highpass, 0.0, 1.0, 48_000.0),
            Coefficients::PASS
        );
        assert_eq!(
            Coefficients::new(FilterType::Bandpass, 0.0, 1.0, 48_000.0),
            Coefficients::BLOCK
        );
        assert_eq!(
            Coefficients::new(FilterType::Bandpass, 1000.0, 0.0, 48_000.0),
            Coefficients::PASS
        );
    }

    #[test]
    fn lowpass_passes_dc_and_blocks_nyquist() {
        let mut filter = Biquad::new(FilterType::Lowpass, 1000.0, 0.0, 48_000.0);
        let mut last = [0.0; 2];
        for _ in 0..10_000 {
            last = filter.process(1000.0, 0.0, [1.0, -1.0]);
        }
        assert!((last[0] - 1.0).abs() < 1e-4 && (last[1] + 1.0).abs() < 1e-4);
        let mut filter = Biquad::new(FilterType::Lowpass, 1000.0, 0.0, 48_000.0);
        let mut peak = 0.0f32;
        for i in 0..10_000 {
            let x = if i % 2 == 0 { 1.0 } else { -1.0 };
            let y = filter.process(1000.0, 0.0, [x, x]);
            if i > 1000 {
                peak = peak.max(y[0].abs());
            }
        }
        assert!(peak < 1e-3, "{peak}");
    }
}
