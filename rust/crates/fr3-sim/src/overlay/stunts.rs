//! Drift, jump and wheel spin of a human's car (0x52e950, `hud.md` 7). The original counts them while it draws; the HUD of `fr3-ui` draws what
//! [`advance`] returns.

use crate::drivetrain::driven_contact;
use crate::world::car::control;
use crate::world::race::race_state;
use crate::world::{CarId, World};
use fr3_base::{Real, r};

/// Seconds that a result stays from the end of the stunt on. Until [`HELD`] is left the count can go on.
const STAY: f32 = 3.0;
const HELD: f32 = 2.0;
/// Results of [`driven_contact`]: a wheel spins, both are in the air.
const SPINS: i32 = 1;
const AIRBORNE: i32 = 2;
/// Bit of [`crate::world::Model::flags`]: the body slides.
const SLIDING: u8 = 2;

/// The three counters, in the order of the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Metres.
    Drift,
    /// Metres.
    Air,
    /// Seconds.
    Spin,
}

impl Kind {
    /// All of them.
    pub const ALL: [Self; 3] = [Self::Drift, Self::Air, Self::Spin];

    /// From here on it is shown.
    fn least(self) -> f32 {
        match self {
            Self::Drift => 50.0,
            Self::Air => 10.0,
            Self::Spin => 1.0,
        }
    }

    fn most(self) -> f32 {
        match self {
            Self::Drift | Self::Air => 999.0,
            Self::Spin => 99.0,
        }
    }
}

/// What a row shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown {
    /// The stunt goes on.
    Running(f32),
    /// It is over.
    Result {
        /// This time.
        last: f32,
        /// The best of the race.
        best: f32,
        /// In the first second, while the count can still go on: the yellow colour.
        fresh: bool,
    },
}

/// What a picture shows, and what the profile gets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rows {
    /// The rows.
    pub shown: [Option<Shown>; 3],
    /// Bests of the race that were reached now. The profile takes them although its own may be higher (`save-profile.md` 5).
    pub bests: [Option<f32>; 3],
}

/// Counts for `dt` seconds. Only cars that a human drives, only while the race runs.
pub fn advance(w: &mut World, car: CarId, dt: f32) -> Rows {
    let mut rows = Rows::default();
    if w.flow.race_state != race_state::RACING || w.cars[car.i()].control != control::PLAYER_ACTIVE {
        return rows;
    }
    let record = w.cars[car.i()].record.and_then(|c| w.db.cars[c.i()].gearbox);
    let traction_control = record.is_some_and(|g| w.db.gearboxes[g.i()].anti_wheelspin != 0);
    for (i, kind) in Kind::ALL.into_iter().enumerate() {
        if kind == Kind::Spin && traction_control {
            break;
        }
        let gain = gain(w, car, kind);
        let model = &mut w.models[car.i()];
        let counter = match kind {
            Kind::Drift => &mut model.drift,
            Kind::Air => &mut model.air_time,
            Kind::Spin => &mut model.wheelspin,
        };
        (rows.shown[i], rows.bests[i]) = count(counter, kind, gain, dt);
    }
    rows
}

/// What a second of the stunt counts; `None` when the car does nothing of the kind.
fn gain(w: &World, car: CarId, kind: Kind) -> Option<Real> {
    let (m, body) = (&w.models[car.i()], w.body(car));
    // nothing is near
    let alone = body.contact_flags == 1;
    let sliding = m.flags & SLIDING != 0;
    match kind {
        Kind::Drift => (sliding && alone).then_some(r(m.axle_speed)),
        Kind::Air => (driven_contact(w, car) == AIRBORNE).then(|| {
            let velocity = body.state.velocity[0];
            velocity.dot(body.state.attitude[0].forward).abs()
        }),
        Kind::Spin => {
            let spins = !sliding && m.throttle > 0.25 && driven_contact(w, car) == SPINS && m.gear <= 2 && alone;
            spins.then_some(Real::ONE)
        }
    }
}

/// One counter: running value, best, last result, timer.
fn count(
    [run, best, last, timer]: &mut [f32; 4],
    kind: Kind,
    gain: Option<Real>,
    dt: f32,
) -> (Option<Shown>, Option<f32>) {
    let least = kind.least();
    if let Some(gain) = gain {
        // the picture has the value before this step
        let shown = (*run >= least).then_some(Shown::Running(*run));
        let sum = (gain * dt + *run).s();
        *run = if sum < 0.0 { 0.0 } else { sum.min(kind.most()) };
        (*last, *timer) = (*run, STAY);
        return (shown, None);
    }
    *timer = (r(*timer) - dt).s();
    let fresh = *timer >= HELD;
    if !fresh {
        *run = 0.0;
    }
    if *last < least {
        return (None, None);
    }
    let better = *last > *best;
    if better {
        *best = *last;
    }
    let shown = (*timer > 0.0).then_some(Shown::Result {
        last: *last,
        best: *best,
        fresh,
    });
    (shown, better.then_some(*best))
}
