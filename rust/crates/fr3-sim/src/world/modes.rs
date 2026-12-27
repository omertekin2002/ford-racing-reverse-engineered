//! State blocks of the game modes, at their absolute addresses (`modes-standard.md`, `modes-special.md`). Keepers:
//! sim-modes and sim-modes-special.

use super::ids::CarId;
use fr3_base::mem::{Diff, Error, Field, Loader};
use fr3_base::original;

/// The distance line of DRAFTING (0x4f0f10).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distance {
    /// BEHIND (text 0x316) instead of AHEAD (0x315).
    pub behind: bool,
    /// Metres between the cars, not less than 0. The line shows them, or `feet`, as an integer.
    pub metres: f32,
    /// The same in feet.
    pub feet: f32,
}

/// The modes (0x590e30).
#[allow(missing_docs)]
pub mod mode {
    pub const RACING: i32 = 1;
    pub const RACING_BOOST: i32 = 2;
    pub const ELIMINATION: i32 = 3;
    pub const OVERTAKE: i32 = 4;
    pub const DUEL: i32 = 5;
    pub const DRAFTING: i32 = 6;
    pub const RACELINE: i32 = 7;
    pub const RELAY: i32 = 8;
    pub const DRIVING_SKILLS: i32 = 9;
    pub const SECONDS_OUT: i32 = 10;
    pub const TIMEATTACK: i32 = 11;
}

macro_rules! states {
    ($($f:ident: $t:ident at $a:literal if $($m:ident)|+;)*) => {
        /// The blocks of all modes. The original never clears the block of an old race, so only the running mode's block
        /// is read from an image; the others are zero, except what the boost buttons of [`BoostRules::Raceline`] use.
        #[derive(Clone, Debug)]
        #[allow(missing_docs)]
        pub struct ModeStates {
            $(pub $f: $t,)*
        }

        impl ModeStates {
            /// Reads the block of `mode`.
            pub fn load(m: &Loader, mode: i32) -> Result<Self, Error> {
                let mut states = Self { $($f: if [$(mode::$m),+].contains(&mode) { m.get($a)? } else { Field::zero() },)* };
                if mode != mode::RACELINE && BoostKeys::load(m, mode).held == BoostRules::Raceline {
                    states.raceline.charging = m.get(0x8e_1280)?;
                    states.raceline.charge = m.get(0x8e_12a0)?;
                    states.raceline.bar_state = m.get(0x8e_12b0)?;
                }
                Ok(states)
            }
        }

        impl Field for ModeStates {
            fn zero() -> Self {
                Self { $($f: Field::zero(),)* }
            }
            fn diff(&self, o: &Self, d: &mut Diff) {
                $(d.field(stringify!($f), &self.$f, &o.$f);)*
            }
        }
    };
}
states! {
    drafting: Drafting at 0x8e_1080 if DRAFTING;
    duel: Duel at 0x8e_1110 if DUEL;
    elimination: Elimination at 0x8e_11d0 if ELIMINATION;
    overtake: Overtake at 0x8e_1220 if OVERTAKE;
    raceline: Raceline at 0x8e_1280 if RACELINE;
    racing: Racing at 0x8e_12c0 if RACING | RACING_BOOST;
    relay: Relay at 0x8e_1300 if RELAY;
    seconds: SecondsOut at 0x8e_1370 if SECONDS_OUT;
    skills: Skills at 0x8e_1500 if DRIVING_SKILLS;
    time_attack: TimeAttack at 0x8e_1610 if TIMEATTACK;
}

/// The rules that a boost button asks (the original stores the address of a function for each kind of event).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoostRules {
    /// None.
    #[default]
    None,
    /// RACING_BOOST.
    Racing,
    /// RACELINE.
    Raceline,
}

fr3_base::code_enum! {
    BoostRules { None = 0, Racing = 0x4f_4050, Raceline = 0x4f_3b40, Raceline = 0x4f_3b80, Raceline = 0x4f_3bf0 }
}

/// What the boost buttons do (0x8d8c0c .. 0x8d8c14). RACING_BOOST sets the first one, RACELINE all three; the result callbacks take them away (0x4f3ea0,
/// 0x4f37a0). A race without results leaves them to the next one ([`crate::modes::carry_on`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BoostKeys {
    /// Newly pressed (0x496500).
    pub pressed: BoostRules,
    /// Still held (0x496520).
    pub held: BoostRules,
    /// Not held (0x496510).
    pub released: BoostRules,
}

impl BoostKeys {
    /// What a race of `mode` sets.
    pub fn of_mode(mode: i32) -> Self {
        match mode {
            mode::RACING_BOOST => Self {
                pressed: BoostRules::Racing,
                ..Self::default()
            },
            mode::RACELINE => Self {
                pressed: BoostRules::Raceline,
                held: BoostRules::Raceline,
                released: BoostRules::Raceline,
            },
            _ => Self::default(),
        }
    }

    /// Old images do not hold them: then those of the running mode; 0 = its rules are gone.
    pub fn load(m: &Loader, mode: i32) -> Self {
        let own = Self::of_mode(mode);
        Self {
            pressed: m.get(0x8d_8c0c).unwrap_or(own.pressed),
            held: m.get(0x8d_8c14).unwrap_or(own.held),
            released: m.get(0x8d_8c10).unwrap_or(own.released),
        }
    }
}

impl Field for BoostKeys {
    fn zero() -> Self {
        Self::default()
    }
    fn diff(&self, o: &Self, d: &mut Diff) {
        d.field("pressed", &self.pressed, &o.pressed);
        d.field("held", &self.held, &o.held);
        d.field("released", &self.released, &o.released);
    }
}

original! {
    /// DRAFTING, 0x8e1080.
    pub struct Drafting: 0x88 {
        0x00 finished: i32,
        /// The draft was already on.
        0x04 drafting: i32,
        0x08 humans: i32,
        0x0c opponents: i32,
        0x10 caught: i32,
        0x14 cars: i32,
        /// Participant id of the target.
        0x18 target_id: i32,
        /// Time won per catch, s.
        0x1c extension: f32,
        0x20 clock: f32,
        /// Time to the next refresh of the distance line, s.
        0x24 distance_timer: f32,
        0x28 track_length: f32,
        /// Time since the last catch, s. Never read.
        0x2c time_used: f32,
        /// Seconds of draft left, 4.0 full.
        0x30 bar: f32,
        0x34 contact_cooldown: f32,
        /// Pause after a catch.
        0x38 pause: f32,
        0x7c winner: Option<CarId>,
        0x80 target: Option<CarId>,
        0x84 player: Option<CarId>,
        ;
        /// What the distance line shows until the next refresh; the original keeps the finished text (+0x3c).
        shown: Option<Distance> = None,
    }

    /// DUEL ("GAUNTLET"), 0x8e1110.
    pub struct Duel: 0xb4 {
        0x00 finished: i32,
        0x04 list_requested: i32,
        /// 1..=3; 4 after the last lap.
        0x08 stage: i32,
        /// Position in `ids`.
        0x0c cursor: i32,
        0x10 humans: i32,
        0x14 opponents: i32,
        0x18 beaten: i32,
        0x1c cars: i32,
        /// Participant ids of the opponents.
        0x20 ids: [i32; 6],
        /// Length of the lap, m. Never read.
        0x3c track_length: f32,
        0x80 winner: Option<CarId>,
        0x84 player: Option<CarId>,
        /// The opponents of the stage, as they were put in.
        0x88 rivals: [Option<CarId>; 5],
        /// The cars of the "beaten" list, by position.
        0x9c listed: [Option<CarId>; 6],
    }

    /// ELIMINATION, 0x8e11d0.
    pub struct Elimination: 0x4c {
        /// Per human: finished, or taken out.
        0x00 finished: [i32; 2],
        /// Per human: taken out.
        0x08 taken_out: [i32; 2],
        /// A cut was made in this tick.
        0x10 cut: i32,
        0x14 laps: i32,
        0x18 humans: i32,
        /// Name list that the HUD still has to show: cars left before, times to show, cars out.
        0x1c list: [i32; 3],
        0x28 cars: i32,
        0x2c out: i32,
        /// Last, winner, second last, third last car still in.
        0x30 last: Option<CarId>,
        0x34 winner: Option<CarId>,
        0x38 second_last: Option<CarId>,
        0x3c third_last: Option<CarId>,
        0x44 players: [Option<CarId>; 2],
        ;
        /// All cars, sorted by position at the last lap event (behind the pointer at +0x40, which an image does not follow).
        by_place: Vec<CarId> = Vec::new(),
    }

    /// OVERTAKE, 0x8e1220.
    pub struct Overtake: 0x5c {
        0x00 finished: i32,
        0x04 count: i32,
        0x08 needed: i32,
        0x0c humans: i32,
        0x10 streak: i32,
        /// Cars that fade out before they are put in front again.
        0x14 recycling: i32,
        0x18 cars: i32,
        0x1c clock: f32,
        0x20 penalty_cooldown: f32,
        /// OTSPC1 and OTSPC2, m.
        0x24 start_spacing: f32,
        0x28 recycle_distance: f32,
        0x2c winner: Option<CarId>,
        0x30 player: Option<CarId>,
        /// Cars by position, first to last.
        0x34 by_position: [Option<CarId>; 6],
    }

    /// RACELINE, 0x8e1280.
    pub struct Raceline: 0x3c {
        0x00 charging: i32,
        0x04 on_line: i32,
        0x08 finished: i32,
        0x0c laps: i32,
        0x10 humans: i32,
        0x14 cars: i32,
        0x18 car_width: f32,
        0x1c car_length: f32,
        /// Seconds of boost, 0..=5.
        0x20 charge: f32,
        /// Computed, never used.
        0x24 target_time: f32,
        /// 0..=0.25.
        0x28 colour_timer: f32,
        /// Colour of the drawn line, ARGB. It belongs to the drawing code (0x897188); 0 when an image does not hold it.
        0x2c colour: u32 = |m, _| Ok(m.get(0x89_7188).unwrap_or_default()),
        /// 1 has charge, 2 burning, 3 empty, 4 charging.
        0x30 bar_state: i32,
        0x34 winner: Option<CarId>,
        0x38 player: Option<CarId>,
    }

    /// RACING and RACING_BOOST, 0x8e12c0.
    pub struct Racing: 0x34 {
        0x00 boost: i32,
        /// The refill animation runs, per human.
        0x04 refilling: [i32; 2],
        0x0c finished: [i32; 2],
        0x14 laps: i32,
        0x18 humans: i32,
        0x1c cars: i32,
        /// Its value 0..=1.
        0x20 refill: [f32; 2],
        0x28 winner: Option<CarId>,
        0x2c players: [Option<CarId>; 2],
    }

    /// RELAY, 0x8e1300. Slots 0 and 1 are the two running cars.
    pub struct Relay: 0x64 {
        /// Per human.
        0x00 finished: [i32; 2],
        0x08 change_open: [i32; 2],
        0x10 drafted: [i32; 2],
        0x18 laps: i32,
        0x1c humans: i32,
        0x20 cars: i32,
        0x2c track_length: f32,
        /// 30 s, on OVAL1F 10 s.
        0x30 change_limit: f32,
        0x34 trigger_u: f32,
        /// 4.0 full.
        0x38 draft_left: [f32; 2],
        0x40 change_left: [f32; 2],
        0x48 last_change: [f32; 2],
        0x50 winner: Option<CarId>,
        0x54 runner: [Option<CarId>; 2],
        0x5c partner: [Option<CarId>; 2],
    }

    /// One flying "+1" or "-1", 0x10 bytes (`modes-special.md` 7.1).
    pub struct Flying: 0x10 {
        0x0 active: i32,
        /// Seconds since the start; negative while it waits.
        0x4 time: f32,
        /// Where it stands at first and where it flies to, fractions of the width of the screen.
        0x8 x: [f32; 2],
    }

    /// SECONDS_OUT, 0x8e1370.
    pub struct SecondsOut: 0x188 {
        /// Delay of the next flying sprite, s (0x5924e0).
        0x000 sprite_delay: f32 = |m, _| m.get(0x59_24e0),
        0x04 finished: i32,
        /// Tokens still needed.
        0x08 left: i32,
        0x0c collected: i32,
        0x10 bad: i32,
        0x14 humans: i32,
        /// Good tokens of the track.
        0x18 total: i32,
        0x1c needed: i32,
        0x20 clock: f32,
        0x24 limit: f32,
        /// Factors k1 of the time and k2 of the tokens.
        0x28 factors: [f32; 2],
        /// The sprites "-1" and "+1".
        0x78 minus: [Flying; 8],
        0xf8 plus: [Flying; 8],
        /// Next free sprite and its colour, for "-1" and "+1".
        0x178 next: [[u32; 2]; 2],
        0x70 winner: Option<CarId>,
        0x74 player: Option<CarId>,
    }

    /// DRIVING_SKILLS, 0x8e1500.
    pub struct Skills: 0x10c {
        /// Delay of the next flying sprite, s (0x5924e4).
        0x000 sprite_delay: f32 = |m, _| m.get(0x59_24e4),
        0x00 plus: [Flying; 8],
        /// Next free sprite and the colour.
        0x80 next: [u32; 2],
        0x8c finished: i32,
        /// Gates of the track.
        0x90 gates: i32,
        0x94 humans: i32,
        0x98 streak: i32,
        0x9c hits: i32,
        0xa0 missed: i32,
        0xa4 passed: i32,
        0xa8 combos: i32,
        0xac clock: f32,
        0xb0 limit: f32,
        /// Factors k1, k2 and k3.
        0xb8 factors: [f32; 3],
        0x104 winner: Option<CarId>,
        0x108 player: Option<CarId>,
    }

    /// TIMEATTACK, 0x8e1610.
    pub struct TimeAttack: 0x24 {
        0x00 finished: i32,
        /// The target is the player's own track record.
        0x04 record_mode: i32,
        0x08 laps: i32,
        0x0c humans: i32,
        0x10 target: f32,
        0x14 start_target: f32,
        0x18 best: f32,
        0x1c winner: Option<CarId>,
        0x20 player: Option<CarId>,
    }
}
