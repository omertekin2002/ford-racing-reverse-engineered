//! Engine and tyre sounds (`audio-effects.md` 3, 4).

use std::sync::Arc;

use fr3_api::sound::{CarSound, RaceSound};
use fr3_base::vec::vec3;
use fr3_base::{Real, Vec3, r};
use fr3_formats::data::cars::{Databases, EngineSample, EngineSound, TyreSounds};
use fr3_formats::data::names::{ENGINE_SAMPLES, TYRE_SAMPLES};

use super::bank::Bank;
use super::mixer::{ChannelId, EmitterId, Kind, Mixer};

/// Control type of a car the computer drives.
const AI: i32 = 1;
/// Game mode OVERTAKE.
const OVERTAKE: i32 = 4;
/// Race state of the front end.
const FRONT_END: i32 = 4;
/// Frequencies of engines and tyres are kept within these.
const FREQUENCIES: [i32; 2] = [100, 50_000];

/// Volume factor of the tyre samples (0x59141c).
const TYRE_VOLUME: [f32; 15] = [
    0.0, 0.5, 1.0, 1.0, 1.0, 0.8, 0.6, 0.6, 0.8, 0.6, 0.6, 0.45, 0.5, 0.7, 0.7,
];

/// Tyre samples by surface (0x591458): the one that skids (0: any of 1 to 4) and the one that rolls.
#[rustfmt::skip]
const SURFACE: [(usize, usize); 45] = [
    (0, 0), (1, 9), (1, 7), (1, 11), (1, 11), (1, 13), (0, 12), (14, 14), (0, 5), (1, 9), (1, 6), (1, 6), (1, 7), (0, 6), (0, 12),
    (0, 12), (1, 9), (1, 6), (0, 12), (0, 5), (1, 6), (0, 8), (1, 10), (0, 12), (1, 9), (1, 6), (1, 6), (1, 10), (1, 9), (1, 13),
    (1, 13), (1, 13), (1, 13), (0, 12), (0, 14), (0, 5), (1, 6), (1, 7), (0, 12), (1, 5), (1, 13), (0, 12), (1, 13), (0, 14), (0, 0),
];

/// What a car's sounds need of the databases.
#[derive(Clone, Debug)]
struct Record {
    sound: EngineSound,
    max_rpm: f32,
    tickover_rpm: f32,
    max_turbo_pressure: f32,
    /// GEARING_ARRAY entry that the whine uses: the last but one gear (0x4949f3).
    whine_ratio: f32,
    final_drive: f32,
    tyres: TyreSounds,
}

impl Record {
    fn new(db: &Databases, car: u16) -> Option<Self> {
        let car = db.cars.get(usize::from(car))?;
        let engine = &db.engines[car.engine?.i()];
        let setup = &db.setups[car.setup?.i()];
        // 0x5222c0: the first record along the parents that has sounds
        let mut tyre = &db.tyres[car.tyres[0]?.i()];
        let tyres = loop {
            match &tyre.sounds {
                Some(sounds) => break TyreSounds::clone(sounds),
                None => tyre = &db.tyres[tyre.parent?.i()],
            }
        };
        Some(Self {
            sound: db.sounds[car.sound?.i()].clone(),
            max_rpm: engine.max_rpm,
            tickover_rpm: engine.tickover_rpm,
            max_turbo_pressure: engine.max_turbo_pressure,
            // the ratios begin at +0x1c, the code reads +0x14 + 4 * rows
            whine_ratio: setup.ratios[usize::from(setup.gear_rows).saturating_sub(2)],
            final_drive: setup.ratios[1],
            tyres,
        })
    }
}

/// One channel for each listener.
type Channels = [Option<ChannelId>; 2];

/// 0x1b0 bytes, made by 0x4943f0.
#[derive(Debug)]
struct Voice {
    record: Record,
    engine_emitters: Vec<EmitterId>,
    engine: [Channels; 10],
    /// By tyre sample.
    tyre_emitters: Vec<Vec<EmitterId>>,
    tyres: [Channels; 15],
}

/// The sounds of all cars, by grid index.
#[derive(Debug, Default)]
pub struct Cars {
    voices: Vec<Voice>,
    listeners: usize,
}

/// Banks that all cars share.
pub struct SharedBanks {
    /// `SND/GEN_ENG.SPC`
    pub engine: Bank,
    /// `SND/TYRES.SPC`
    pub tyres: Bank,
}

/// 0x520180: up from the first to the second point, down from the third to the fourth.
pub fn fade(x: f32, [a, b, c, d]: [f32; 4]) -> f32 {
    const QUARTER: f32 = 1.570_796_4;
    let part = |from: f32, to: f32| {
        let width = (r(to) - from).s();
        let part = if width > 0.0 {
            (Real::ONE / width * (r(x) - from)).s()
        } else {
            0.0
        };
        r(part.clamp(0.0, 1.0)) * QUARTER
    };
    if x < b {
        part(a, b).sin().s()
    } else if x < c {
        1.0
    } else if x <= d {
        part(c, d).cos().s()
    } else {
        0.0
    }
}

/// 0x522350: ten values over 0..=1.
pub fn tyre_curve(values: &[f32; 10], x: f32) -> Real {
    let x = (r(x) * 9.0).abs().s().clamp(0.0, 9.0);
    let i = r(x).to_i32().clamp(0, 8);
    let part = (r(x) - Real::int(i)).s().clamp(0.0, 1.0);
    let i = i as usize;
    (r(values[i + 1]) - values[i]) * part + values[i]
}

/// Frequency and volume before the balance of one engine sample.
fn engine_sample(record: &Record, sample: &EngineSample, car: &CarSound, mode: i32, rate: u32) -> (i32, f32) {
    let unit = |x: f32| x.clamp(0.0, 1.0);
    let ai = car.control == AI;
    let overtake = mode == OVERTAKE;
    let inverse = (Real::ONE / record.max_rpm).s();
    let revs = unit((r(car.rpm) * inverse).s());
    let load = unit(car.load);

    let mut factor = (Real::int(rate as i32) / sample.start_rpm).s();
    if car.gear == 0 {
        factor = (r(factor) * if 0.95 > load { 0.95 } else { load }).s();
    }
    let per_rpm = r(factor) * sample.rpm_to_hz;
    let frequency = r((per_rpm * car.rpm).s()).to_i32();
    // 0x520150
    let faded = |x: f32| r(fade(x, sample.points)) * sample.max_volume;
    let pitched = |frequency: i32| r((Real::int(frequency) * record.sound.pitch_modifier).s()).to_i32();
    let loaded = |points: [f32; 4]| match overtake && ai {
        true => 0.0,
        false => (r(faded(revs).s()) * fade(load, points)).s(),
    };
    let unloaded = |points: [f32; 4]| match ai && !overtake {
        true => (r(fade(load, points)) * faded(revs).s()).s(),
        false => faded(revs).s(),
    };
    let (frequency, volume) = match sample.kind {
        1 => (pitched(frequency), loaded(record.sound.high_load_in)),
        2 => (pitched(frequency), unloaded(record.sound.high_load_out)),
        3 => (pitched(frequency), loaded(record.sound.low_load_in)),
        4 => (pitched(frequency), unloaded(record.sound.low_load_out)),
        5 => {
            let rpm = if car.rpm > record.tickover_rpm {
                car.rpm
            } else {
                record.tickover_rpm
            };
            let frequency = r((r(per_rpm.s()) * rpm).s()).to_i32();
            (pitched(frequency), faded(unit((r(rpm) * inverse).s())).s())
        }
        6 => {
            let speed = r(record.whine_ratio) * record.final_drive * car.axle_rpm;
            let part = unit((speed * inverse).s());
            let frequency = Real::int(frequency) / sample.start_rpm * sample.rpm_to_hz * speed.s();
            (frequency.to_i32(), (faded(part) * part).s())
        }
        7 => (
            frequency,
            (r(load) * sample.max_volume * car.throttle * (Real::ONE - revs).s()).s(),
        ),
        8 => {
            let [turbine, pressure] = car.turbo;
            let full = record.max_turbo_pressure;
            let volume = if full > 0.0 { (r(pressure) / full).s() } else { 0.0 };
            let more = (Real::int(frequency) * 0.5 * (r(turbine) * 1e-5_f32)).to_i32();
            (frequency.wrapping_add(more), (r(volume) * sample.max_volume).s())
        }
        9 => {
            // never heard: no bank has its sample
            let speed = r(car.speed).abs().s();
            let times = r((r(speed) * 0.003_333_333_4_f32 + 1.0).s()).to_i32();
            let part = (r(speed) / car.top_speed).s();
            let volume = (Real::ONE - car.slipstream) * part * sample.max_volume;
            (frequency.wrapping_mul(times), volume.s())
        }
        _ => (frequency, 0.0),
    };
    (frequency.clamp(FREQUENCIES[0], FREQUENCIES[1]), unit(volume))
}

/// Frequency, volume and place of one tyre sample, before balance and smoothing.
#[derive(Clone, Copy, Debug, Default)]
struct TyreSample {
    volume: f32,
    wheels: i32,
    frequency: i32,
    place: Vec3,
}

/// The first half of 0x4951d0: what the four wheels do, averaged for each sample. `rates` is `None` for a missing sample.
fn tyre_samples(record: &TyreSounds, car: &CarSound, rates: [Option<u32>; 15]) -> [TyreSample; 15] {
    let speed = (r(car.speed).abs() / car.top_speed).s().clamp(0.0, 1.0);
    let pedals = car.throttle > 0.0 || car.brake > 0.0 || car.handbrake > 0.0;
    let mut samples = [TyreSample::default(); 15];
    let mut surface = 0;
    for wheel in &car.wheels {
        let mut slip = 0.0;
        if wheel.grounded {
            let along = if pedals { (r(wheel.slip) * 0.01_f32).s() } else { 0.0 };
            let across = if wheel.slip_angle >= 0.0 { wheel.slip_angle } else { 0.0 };
            slip = if across > along { across } else { along }.clamp(0.0, 1.0);
            surface = usize::from(wheel.surface);
        }
        if car.axle_speed.abs() <= 2.0 || slip <= 0.01 {
            continue;
        }
        let (skids, rolls) = SURFACE.get(surface).copied().unwrap_or_default();
        for (kind, out) in samples.iter_mut().enumerate().skip(1) {
            let Some(rate) = rates[kind] else { continue };
            let mut frequency = rate as i32;
            let at = match kind {
                1..=4 if skids == kind || skids == 0 => {
                    let lower = r(record.max_volume[kind]).to_i32();
                    frequency += r((r(slip) * 6000.0).s()).to_i32() - lower;
                    slip
                }
                5.. if rolls == kind => speed,
                _ => continue,
            };
            let volume = (tyre_curve(&record.volume[kind], at) * TYRE_VOLUME[kind]).s();
            if volume <= 0.0 {
                continue;
            }
            out.volume = (r(out.volume) + volume).s();
            out.wheels += 1;
            out.frequency = frequency.max(out.frequency).clamp(FREQUENCIES[0], FREQUENCIES[1]);
            out.place = out.place.plus(wheel.offset);
        }
    }
    let moving = car.speed.abs() >= 5.0 || car.throttle >= 0.25 || car.brake >= 0.25;
    for out in &mut samples {
        if out.wheels > 0 {
            let share = Real::ONE / Real::int(out.wheels);
            out.volume = (share * out.volume).s();
            out.place = out.place.times(share).plus(car.position);
        }
        if !moving {
            out.volume = 0.0;
        }
    }
    samples
}

impl Cars {
    /// 0x494180 and 0x4943f0 for each car: the channels of `(record, human)` by grid index. `bank` gives an engine bank.
    pub fn new(
        mixer: &mut Mixer,
        db: &Databases,
        shared: &SharedBanks,
        cars: &[(u16, bool)],
        listeners: usize,
        mut bank: impl FnMut(&str) -> Result<Arc<Bank>, String>,
    ) -> Result<Self, String> {
        let mut voices = Vec::new();
        // the last car is made first
        for &(record, human) in cars.iter().rev() {
            let record = Record::new(db, record).ok_or_else(|| format!("car {record} has no records"))?;
            let own = bank(&record.sound.bank)?;
            voices.push(Voice::new(mixer, record, &own, shared, human, listeners));
        }
        voices.reverse();
        Ok(Self { voices, listeners })
    }

    /// 0x4948d0, once per pass.
    pub fn update(&self, mixer: &mut Mixer, race: &RaceSound) {
        let mode = if race.race_state == FRONT_END { 0 } else { race.mode };
        for car in &race.cars {
            if let Some(voice) = self.voices.get(usize::from(car.car)) {
                voice.engine(mixer, car, mode, self.listeners);
                voice.tyres(mixer, car, self.listeners);
            }
        }
    }
}

impl Voice {
    fn new(mixer: &mut Mixer, record: Record, own: &Bank, shared: &SharedBanks, human: bool, listeners: usize) -> Self {
        let mut tyres = [[None; 2]; 15];
        let mut tyre_emitters = Vec::new();
        for (kind, name) in TYRE_SAMPLES.iter().enumerate() {
            let emitters: Vec<_> = (0..listeners).map(|l| mixer.emitter(Some(l))).collect();
            if (human || !matches!(kind, 1..=4))
                && let Some(sample) = shared.tyres.find(name)
            {
                for (l, &emitter) in emitters.iter().enumerate() {
                    tyres[kind][l] = Some(mixer.channel(emitter, sample, Kind::Tyres));
                }
            }
            for &emitter in &emitters {
                mixer.play(emitter, true, false);
            }
            tyre_emitters.push(emitters);
        }
        let engine_emitters: Vec<_> = (0..listeners).map(|l| mixer.emitter(Some(l))).collect();
        for &emitter in &engine_emitters {
            let e = mixer.emitter_mut(emitter);
            (e.min, e.max) = (5.0, 125.0);
        }
        let mut engine = [[None; 2]; 10];
        for sample in &record.sound.samples {
            let kind = sample.kind as usize;
            let (bank, volume) = match kind {
                1..=5 => (own, Kind::Engine),
                _ if human => (&shared.engine, Kind::EngineSecondary),
                _ => continue,
            };
            if let Some(found) = ENGINE_SAMPLES.get(kind).and_then(|name| bank.find(name)) {
                for (l, &emitter) in engine_emitters.iter().enumerate() {
                    engine[kind][l] = Some(mixer.channel(emitter, found, volume));
                }
            }
        }
        for &emitter in &engine_emitters {
            mixer.play(emitter, true, false);
        }
        Self {
            record,
            engine_emitters,
            engine,
            tyre_emitters,
            tyres,
        }
    }

    fn engine(&self, mixer: &mut Mixer, car: &CarSound, mode: i32, listeners: usize) {
        for sample in &self.record.sound.samples {
            let channels = &self.engine[sample.kind as usize][..listeners];
            let Some(first) = channels[0] else { continue };
            if !car.visible {
                channels.iter().flatten().for_each(|&c| mixer.set_volume(c, 0.0));
                continue;
            }
            let (frequency, mut volume) = engine_sample(&self.record, sample, car, mode, mixer.sample_rate(first));
            for &channel in channels.iter().flatten() {
                // the second listener gets the balance twice (0x494e2f)
                volume = mixer.balanced(channel, volume);
                mixer.set_volume(channel, volume);
                mixer.set_frequency(channel, frequency);
            }
        }
        if car.visible {
            for &emitter in &self.engine_emitters {
                let e = mixer.emitter_mut(emitter);
                (e.position, e.velocity) = (car.position, car.velocity);
            }
        }
    }

    /// 0x4951d0.
    fn tyres(&self, mixer: &mut Mixer, car: &CarSound, listeners: usize) {
        if !car.visible {
            self.tyres
                .iter()
                .flatten()
                .flatten()
                .for_each(|&c| mixer.set_volume(c, 0.0));
            return;
        }
        let rates = self.tyres.map(|c| c[0].map(|c| mixer.sample_rate(c)));
        let samples = tyre_samples(&self.record.tyres, car, rates);
        for (kind, sample) in samples.iter().enumerate().skip(1) {
            let mut volume = sample.volume;
            for l in 0..listeners {
                let Some(channel) = self.tyres[kind][l] else { continue };
                // the second listener is fed with the result of the first (0x495796)
                volume = (r(mixer.volume(channel)) * 0.5 + r(volume) * 0.5).s();
                volume = mixer.balanced(channel, volume);
                mixer.set_volume(channel, volume);
                mixer.set_frequency(channel, sample.frequency);
                let place = if sample.wheels > 0 {
                    sample.place
                } else {
                    vec3(0.0, 0.0, 0.0)
                };
                let e = mixer.emitter_mut(self.tyre_emitters[kind][l]);
                (e.position, e.velocity) = (place, car.velocity);
            }
        }
    }
}
