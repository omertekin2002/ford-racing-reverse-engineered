//! The tunnel reverb of the plugin (`audio-effects.md` 8): the zones and the effect itself.

use fr3_base::Vec3;
use fr3_formats::data::sounds::ReverbZone;

/// 0x4dac90: a point is in at least one of the zones.
pub fn inside(zones: &[ReverbZone], point: Vec3) -> bool {
    zones.iter().any(|z| z.centre.minus(point).length() <= z.radius)
}

/// Words of the ring that holds the four delay lines, one word of each in turn.
const LINES: usize = 0x4000;
/// Words of the rings of the two all-pass pairs.
const PASSES: usize = 0x800;

/// WavesReverb for one channel of 16-bit samples: `SVerbMonoToMonoShort` of Windows' dsdmo.dll with the parameters of the
/// plugin (input gain -1 dB, mix -8 dB, 1500 ms, high-frequency ratio 0.3). Four delay lines whose ends go through two
/// pairs of all-pass filters and, damped, back into the lines; all numbers are 15-bit fractions.
#[derive(Clone, Debug)]
pub struct Reverb {
    k: Coefficients,
    lines: Box<[i32; LINES]>,
    passes: [Box<[i32; PASSES]>; 2],
    /// Word that is written next in `lines`.
    line: usize,
    /// Word that is written next in `passes`.
    pass: usize,
}

/// `InitSVerb` and `SetSVerb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coefficients {
    /// Factor of the direct sound.
    pub dry: i32,
    /// Factor of what enters the delay lines.
    pub wet: i32,
    /// All-pass factor.
    pub pass: i32,
    /// Decay over the delay of each all-pass pair.
    pub pass_decay: [i32; 2],
    /// Damping of each line: factors of its newest and its previous word.
    pub damping: [[i32; 2]; 4],
    /// Length of each line, in words of the ring (four a frame).
    pub delays: [usize; 4],
    /// Length of the all-pass delays, in words (two a frame).
    pub pass_delays: [usize; 2],
}

impl Coefficients {
    /// For samples of `rate` Hz.
    pub fn new(rate: u32) -> Self {
        const INPUT_GAIN: f64 = -1.0;
        const MIX: f64 = -8.0;
        const TIME: f64 = 1500.0;
        const HIGH_RATIO: f32 = 0.3;
        // every variable of the original is an f32, the arithmetic between them has 53 bits
        let single = |x: f64| f64::from(x as f32);
        let round = |x: f64| (x + 0.5) as usize;
        let rate = f64::from(rate);

        let first = round(rate * 0.045);
        let step = |n: usize| round(n as f64 * f64::from(1.189_207_1_f32));
        let second = step(first);
        let third = step(second);
        let fourth = step(third);
        let share = f64::from(0.115_466_67_f32);
        let pass = [
            round((third + first) as f64 * share),
            round((fourth + second) as f64 * share),
        ];
        let delays = [first - pass[0], third - pass[0], second - pass[1], fourth - pass[1]];

        let decibels = single(-3000.0 / (single(TIME) * rate)); // of a frame, in powers of ten
        let decay = |frames: usize| single(10f64.powf(frames as f64 * decibels));
        let pass_decay = pass.map(decay);
        let high = single(1.0 - 1.0 / f64::from(HIGH_RATIO));
        let mut energy = 0.0;
        let mut damping = [[0; 2]; 4];
        for (i, &delay) in delays.iter().enumerate() {
            let own = decay(delay);
            let whole = single(own * pass_decay[i / 2]);
            let sum = single((((whole + 1.0) * whole + 1.0) * whole + 1.0) * whole + 1.0);
            energy = single(sum * sum + energy);
            let treble = single(10f64.powf(single((delay + pass[i / 2]) as f64) * decibels * -high));
            let previous = single((1.0 - treble) * 0.5);
            damping[i] = [fraction((1.0 - previous) * own), fraction(previous * own)];
        }
        let energy = single(energy.sqrt());
        let input = single(10f64.powf(INPUT_GAIN * f64::from(0.05_f32)));
        let mix = single(10f64.powf(MIX * f64::from(0.1_f32)));
        Self {
            dry: fraction(single((1.0 - mix).sqrt()) * input),
            wet: fraction(single(4.0 / energy * input) * single(mix.sqrt())),
            pass: fraction(f64::from(0.618_034_f32)),
            pass_decay: pass_decay.map(fraction),
            damping,
            delays: delays.map(|d| 4 * d),
            pass_delays: pass.map(|d| 2 * d),
        }
    }
}

/// To a 15-bit fraction, rounded.
fn fraction(x: f64) -> i32 {
    ((f64::from((f64::from(x as f32) * 32768.0) as f32) + 0.5).clamp(-32768.0, 32767.0)) as i32
}

/// Product with a 15-bit fraction, before the shift.
fn mul(a: i32, b: i32) -> i32 {
    a.wrapping_mul(b)
}

impl Reverb {
    /// A silent effect for samples of `rate` Hz.
    pub fn new(rate: u32) -> Self {
        Self {
            k: Coefficients::new(rate),
            lines: Box::new([0; LINES]),
            passes: [Box::new([0; PASSES]), Box::new([0; PASSES])],
            line: 0,
            pass: 0,
        }
    }

    /// Forgets everything it has heard (Discontinuity).
    pub fn clear(&mut self) {
        self.lines.fill(0);
        self.passes.iter_mut().for_each(|p| p.fill(0));
        (self.line, self.pass) = (0, 0);
    }

    /// One sample in, one out.
    pub fn process(&mut self, sample: i16) -> i16 {
        let Self {
            k,
            lines,
            passes,
            line,
            pass,
        } = self;
        let sample = i32::from(sample) >> 1;
        let dry = mul(sample, k.dry) >> 15;
        let wet = mul(sample, k.wet) >> 15;
        let newest: [usize; 4] = std::array::from_fn(|i| ((*line + k.delays[i]) & (LINES - 1)) + i);
        let previous: [usize; 4] = std::array::from_fn(|i| ((*line + k.delays[i] + 4) & (LINES - 1)) + i);

        // the lines meet in pairs, each pair in one all-pass; the results replace the newest words
        for (pair, ring) in passes.iter_mut().enumerate() {
            let (a, b) = (newest[2 * pair], newest[2 * pair + 1]);
            let (g, decay) = (k.pass, k.pass_decay[pair]);
            let end = (*pass + k.pass_delays[pair]) & (PASSES - 1);
            let (left, right) = (lines[a], lines[b]);
            let out_left = mul(right, g).wrapping_add(mul(ring[end], decay)) >> 15;
            let out_right = mul(ring[end + 1], decay).wrapping_sub(mul(left, g)) >> 15;
            ring[*pass] = (mul(out_right, g) >> 15).wrapping_add(left);
            ring[*pass + 1] = right.wrapping_sub(mul(out_left, g) >> 15);
            (lines[a], lines[b]) = (out_left, out_right);
        }
        let ends = newest.map(|at| lines[at]);
        for i in 0..4 {
            let [now, before] = k.damping[i];
            let fed_back = mul(ends[i], now).wrapping_add(mul(lines[previous[i]], before)) >> 15;
            lines[*line + i] = if i == 2 {
                fed_back.wrapping_sub(wet)
            } else {
                fed_back.wrapping_add(wet)
            };
        }
        *line = line.wrapping_sub(4) & (LINES - 1);
        *pass = pass.wrapping_sub(2) & (PASSES - 1);
        let sum = ends.iter().fold(dry.wrapping_mul(2), |sum, &e| sum.wrapping_add(e));
        sum.clamp(-32768, 32767) as i16
    }
}
