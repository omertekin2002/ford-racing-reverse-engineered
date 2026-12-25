//! Race record, session, events, triggers, faders, clock. Keeper: sim-modes.

use super::ids::{CarId, CarRecordId, PropId, TriggerId};
use fr3_base::mem::{Error, Loader, Raw};
use fr3_base::rng::{Lcg, Lcg16};
use fr3_base::{Vec3, original};

/// Race states (gameflow +0xc10).
pub mod race_state {
    /// After the race; all cars drive on.
    pub const OVER: i32 = 1;
    /// Loading, and the whole attract demo.
    pub const LOADING: i32 = 2;
    /// Racing.
    pub const RACING: i32 = 3;
    /// No race.
    pub const FRONT_END: i32 = 4;
    /// Intro and countdown.
    pub const PRE_RACE: i32 = 6;
}

/// Event types of the gameplay queue; higher types are handled first (0x4f00b0).
pub mod event {
    /// END_RACE.
    pub const END_RACE: i32 = 5;
    /// Once per tick.
    pub const TICK: i32 = 7;
    /// A car completed a lap.
    pub const LAP: i32 = 8;
    /// The player's car touches a car.
    pub const CONTACT: i32 = 9;
    /// The player touches a token.
    pub const BONUS: i32 = 10;
    /// The player's car hits a prop.
    pub const PROP: i32 = 11;
    /// A car drafts another.
    pub const DRAFT: i32 = 12;
    /// A gate or another trigger is passed.
    pub const TRIGGER: i32 = 13;
}

/// The queue never holds more events than this.
pub const MAX_EVENTS: usize = 49;

/// Who or what an event is about. The original keeps entity addresses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Subject {
    /// Nothing.
    #[default]
    None,
    /// A car.
    Car(CarId),
    /// A prop.
    Prop(PropId),
    /// A token.
    Bonus(super::ids::BonusId),
    /// A trigger.
    Trigger(TriggerId),
}

/// One entry of the gameplay queue (gameplay data +0x1c, 16 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Event {
    /// [`event`].
    pub kind: i32,
    /// First subject, mostly the acting car.
    pub a: Subject,
    /// Second subject.
    pub b: Subject,
    /// Strength of a draft or speed of a hit.
    pub value: f32,
}

/// Looped vibrations of a player that run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VibrationLoops {
    /// Effect by the surface under each front wheel (0x8d8c48), 0 = none.
    pub surface: [u8; 2],
    /// The effect of the rev limiter (0x8d8c60).
    pub limiter: bool,
    /// The wheel that runs the effect of skidding (0x8d8c28).
    pub skid: [bool; 4],
}

original! {
    /// Clock and program-wide switches, at absolute addresses.
    pub struct Clock: 0x8f_2064 {
        /// Row of the frame table for this tick (`race-flow.md` 5.2).
        0x59_2c10 rate_index: i32,
        /// Row recorded in a replay.
        0x59_2c14 replay_rate_index: i32,
        0x8e_3550 tick_dt: f32,
        0x8e_354c inverse_tick_dt: f32,
        0x59_48c8 substep: f32,
        0x59_48d0 inverse_substep: f32,
        /// dt that the model code reads: limited to 0..=0.1.
        0x59_4a7c model_dt: f32,
        0x8e_3544 time_scale: f32,
        /// Sum of `tick_dt`.
        0x59_17c4 game_time: f32,
        /// Physics frozen: the intro before the countdown.
        0x59_48a8 frozen: i32,
        /// 1 uninitialised, 2 deinitialising, 3 initialised, 4 initialising, 5 settling, 6 running.
        0x8f_2060 system_state: i32,
        /// Refresh rate of the display, Hz; 0 or -1 = unknown. The caller sets it. (0 when an image does not hold it.)
        0x5b_3488 refresh_rate: i32 = |m, at| Ok(m.get(at + 0x5b_3488).unwrap_or_default()),
        /// The attract demo is running.
        0x8d_9780 attract_demo: i32,
        /// Replay: 0 none, 1 watch, 2 watched. The request behind [0x595260].
        0x59_5260 replay_request: i32 = |m, at| m.get(m.ptr(at + 0x59_5260)? + 8),
        /// 1 idle, 2 recording, 3 playing.
        0x59_5260 replay_mode: i32 = |m, at| m.get(m.ptr(at + 0x59_5260)? + 0xc),
        ;
        /// Measured length of the last frame, s (0x5879f4), which the caller sets: the race takes it for its tick when it goes on after a pause
        /// ([`crate::session::set_time_scale`]).
        frame_dt: f32 = 0.0,
    }

    /// One row of the frame table 0x592c18.
    pub struct FrameRate: 0x10 {
        /// Physics substeps per tick.
        0x0 passes: i32,
        0x4 rate: f32,
        0x8 tick_dt: f32,
        0xc substep: f32,
    }

    /// The random generators (`race-flow.md` 11, `effects.md`).
    pub struct Generators: 0x89_9224 {
        /// Seed 1 at program start, never again.
        0x59_2620 game: Lcg,
        0x59_261c app: Lcg,
        0x58_f3d4 engine: Lcg,
        0x58_fcc0 blur: Lcg,
        0x89_9220 particles: Lcg16,
    }

    /// One difficulty row of GAMEDATA.DAT, 0x48 bytes (`ai-driver.md` 2).
    pub struct Difficulty: 0x48 {
        0x00 additional_start_power: f32,
        0x04 subtractive_start_power: f32,
        0x08 additional_power: f32,
        0x0c subtractive_power: f32,
        0x10 range_ahead: f32,
        0x14 range_behind: f32,
        0x18 start_fadeout: f32,
        0x1c stop_fadeout: f32,
        /// PACK_SPREAD, PACK_SHIFT, PACK_RATE: no effect.
        0x20 pack: [f32; 3],
        0x2c line_variation: f32,
        0x30 overtake_clearance: f32,
        0x34 base_level: f32,
        0x38 level_spread: f32,
        0x3c overtake_power: f32,
        0x40 drafting_power: f32,
        0x44 raceline_power: f32,
    }

    /// Session data, 0x1bc bytes behind [0x592278] + 4.
    pub struct Session: 0x1bc {
        0x044 running: i32,
        0x04c humans: i32,
        0x050 paused: i32,
        /// The racing line is drawn (RACELINE).
        0x054 show_line: i32,
        0x058 overlay_ready: i32,
        /// Bit 0: the countdown has started.
        0x060 flags: i32,
        /// Speed that the AI aims at when nothing limits it, 200.
        0x064 ai_speed: f32,
        /// Tuning value of the mode's table for track, class and level; 0 = none.
        0x06c tuning: f32,
        /// Pre-race timer, 2.25 s at the start.
        0x078 pre_race_timer: f32,
        /// 1 EASY, 2 MEDIUM, 3 HARD.
        0x07c level: i32,
        /// EASY, MEDIUM, HARD.
        0x0c8 difficulty: [Difficulty; 3],
        /// Two humans on one screen: added engine power of the one in front and of the other ([`crate::multiplayer::catch_up`]), GAMEDATA.DAT.
        0x1a4 leader_power: f32,
        0x1a8 loser_power: f32,
        /// Between these distances it grows, m.
        0x1ac catch_up_min: f32,
        0x1b0 catch_up_max: f32,
        0x1b4 players: [Option<CarId>; 2],
        ;
        /// Cars touch each other: attribute 3 of a network session (0x431e80), else always.
        collisions: bool = true,
        /// What the mode's `init` reads of the rule tables: `fr3_career::race_setup::Race::targets`.
        targets: Vec<f32> = Vec::new(),
        /// The host of a network race sets it when all are ready (0x493620): his countdown may start.
        network_ready: bool = false,
        /// Members of a network race who are racing or have finished (0x8e1770), the HUD shows it behind the place. All cars when the race is made
        /// (0x4f6937); then the network code counts in every tick those members whose state is 2 (0x4f6aa3, 0x4f6f10).
        network_members: i32 = 0,
        /// The mode's result callback has run and has taken all callbacks away (0x4f04c0): laps and ticks do not count any more. (Of the gameplay data: +0x33c is 0.)
        rules_gone: bool = false,
        /// Vibration and wheel force of a player are switched off (0x498510 with 0): the hand-over of RELAY and a pause do it, and only CONTINUE
        /// switches them on again (0x49f03a).
        feedback_off: [bool; 2] = [false; 2],
        /// Looped vibrations that run for each player. They stay with him when he goes on in another car (RELAY).
        vibration: [VibrationLoops; 2] = [VibrationLoops::default(); 2],
    }

    /// The race as chosen (gameflow +0, 0x48 bytes).
    pub struct RaceRecord: 0x48 {
        0x00 track: String = |m, at| m.string(at, 16),
        0x10 laps: i32,
        0x14 cones: i32,
        0x18 gates: i32,
        0x1c bonuses: i32,
        0x20 humans: i32,
        0x24 triggers: i32,
        0x28 cars: i32,
        /// 1 RACING ... 11 TIMEATTACK.
        0x30 mode: i32,
        /// Level that a round of a cup writes here, 1..=3; 0 in all other races.
        0x34 difficulty: i32,
        /// In list order; new participants go to the head.
        0x44 participants: Vec<Participant> = |m, at| m.linked_list(at + 0x44, 0x68),
    }

    /// One participant, 0x6c bytes.
    pub struct Participant: 0x6c {
        0x00 car_name: String = |m, at| m.string(at, 64),
        0x40 net_id: i32,
        /// 0, 1; -1 = AI.
        0x44 player: i32,
        /// [`super::car::control`].
        0x48 control: i32,
        0x4c livery: i32,
        0x50 team: i32,
        0x58 grid_index: i32,
        /// Start progress in laps.
        0x5c start_progress: f32,
        0x60 lateral: f32,
        0x64 car: Option<CarRecordId>,
    }

    /// Results of the race (gameflow +0xc44, 0x4c bytes; `modes-standard.md` 5, `modes-special.md` 1.9).
    pub struct Results: 0x4c {
        0x00 won: i32,
        /// Per human.
        0x04 finished: [i32; 2],
        0x0c needed: i32,
        0x10 done: i32,
        0x14 humans: i32,
        0x18 gates_hit: i32,
        /// Gates missed, or tokens needed.
        0x1c gates_missed: i32,
        /// Gates passed, tokens collected, opponents beaten.
        0x20 gates_passed: i32,
        0x24 combos: i32,
        0x28 position: [i32; 2],
        0x30 time_left: f32,
        0x34 time_limit: f32,
        0x3c best_lap: [f32; 2],
        /// Class of the driving car.
        0x44 class: i32,
        /// Player index of the winner, -1 none or an AI.
        0x48 winner: i32,
    }

    /// Gameflow object: what the simulation reads and writes of it.
    pub struct Flow: 0xca0 {
        0x000 race: RaceRecord,
        /// 1 quick race, 2 single player, 3 split screen, 4 keep, 6 network.
        0xb90 flow: i32,
        /// Single player: 1 competition, 2 challenge, 3 collection.
        0xb98 single_type: i32,
        0xba0 stage: i32,
        /// Livery letter of the car that each player had in front of him last on a car page (0x49c720), 10 and 0 at program start. The ghost of TIMEATTACK
        /// wears it (0x4e1930); the cars of the race have [`Participant::livery`].
        0xc08 menu_liveries: [i32; 2],
        /// Surface of the track for contact points that have not found their own yet (TRACKS record +0x64). 0 when the image does not hold the record.
        0xc30 default_surface: u8 = |m, at| Ok(m.ptr(at + 0xc30).and_then(|t| m.get(t + 0x64)).unwrap_or_default()),
        /// Location of the track: 1 ALASKA, 2 ARENA, 3 ENGLAND, 4 JAPAN, 5 OVAL, 6 PACIFIC (TRACKS record +0x6c). 0 when the image does not hold the record.
        0xc30 location: i32 = |m, at| Ok(m.ptr(at + 0xc30).and_then(|t| m.get(t + 0x6c)).unwrap_or_default()),
        /// TRACK_TERRAIN_TYPE: 1 OFFROAD, 2 OVAL, 3 ROAD; chooses the grip numbers (TRACKS record +0x74). See `location`.
        0xc30 terrain: i32 = |m, at| Ok(m.ptr(at + 0xc30).and_then(|t| m.get(t + 0x74)).unwrap_or_default()),
        /// [`race_state`].
        0xc10 race_state: i32,
        0xc44 results: Results,
    }

    /// Trigger, 0x48 bytes (`track-progress.md` 5). The list is in ascending lap fraction.
    pub struct Trigger: 0x48 {
        0x1c offset: f32,
        0x20 radius: f32,
        0x24 radius_squared: f32,
        /// Lap fraction.
        0x28 u: f32,
        0x2c position: Vec3,
        /// 1 GATE_LEAD, 2 GATE_MAIN, 3 RELAY_PARTNER_START, 4 START_FINISH_LINE, 5 TARGET_POINT.
        0x3c kind: i32,
        0x40 cones: [Option<PropId>; 2],
    }

    /// Fader slot, 0x30 bytes (`race-flow.md` 12).
    pub struct Fader: 0x30 {
        /// The car that fades.
        0x00 car: Option<CarId>,
        /// 1 pulse, 2 in, 3 hold, 4 out.
        0x04 kind: i32,
        0x08 active: u8,
        0x09 running: u8,
        0x0c value: f32,
        0x10 duration: f32,
        /// Turning points of a pulse.
        0x14 count: f32,
        /// Turning points passed.
        0x18 done: f32,
        /// 1 or -1.
        0x1c direction: f32,
        0x20 from: f32,
        0x24 to: f32,
        0x28 callback: FadeDone,
        0x2c argument: Raw,
    }
}

/// What a fader does when it is finished (+0x28; the original stores the address of a function).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FadeDone {
    /// Nothing.
    #[default]
    None,
    /// The car is not drawn any more (0x4f0b30).
    Hide,
    /// An overturned car stands on the road again ([`crate::collision::put_back`]).
    PutBack,
    /// OVERTAKE: the overtaken car goes in front of the others again (0x4f3480).
    OvertakeRecycle,
    /// OVERTAKE: the overtaken car is out (0x4f0d20).
    OvertakeOut,
    /// A network car is there again (0x4e0ca0).
    NetworkBack,
}

fr3_base::code_enum! {
    FadeDone { None = 0, Hide = 0x4f_0b30, PutBack = 0x51_27b0, OvertakeRecycle = 0x4f_3480, OvertakeOut = 0x4f_0d20, NetworkBack = 0x4e_0ca0 }
}

/// The settings of the profiles that act in a race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerSettings {
    /// Automatic gears (profile +0xe0).
    pub automatic: bool,
    /// Camera setting 1 bonnet, 2 high, 3 low (+0xec). Changing the view in a race writes it.
    pub camera: i32,
    /// Two-player catch-up (+0x05).
    pub catch_up: bool,
    /// Strength of the wheel force (+0x198).
    pub wheel_strength: f32,
    /// Wheel linearity (+0x1a0).
    pub wheel_linearity: f32,
    /// Controller type: 1 keyboard, 2 pad, 3 steering wheel (+0x1ac).
    pub controller: i32,
    /// Vibration on (+0x168).
    pub vibration: bool,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            automatic: true,
            camera: 3,
            catch_up: true,
            wheel_strength: f32::from_bits(0x3f2a_aa9f),
            wheel_linearity: 0.8,
            controller: 1,
            vibration: true,
        }
    }
}

impl PlayerSettings {
    /// Reads the settings of `player` from the current profile (or the defaults without one).
    pub fn load(m: &Loader, player: u32) -> Result<Self, Error> {
        let profile = m.get::<i32>(0x8d_9830)?;
        if profile < 0 {
            return Ok(Self::default());
        }
        let p = 0x8d_9960 + profile as u32 * 0x1dc;
        Ok(Self {
            automatic: m.get::<i32>(p + 0xe0)? != 0,
            camera: m.get(p + 0xec + 4 * player)?,
            catch_up: m.get::<u8>(p + 0x05)? != 0,
            wheel_strength: m.get(p + 0x198 + 4 * player)?,
            wheel_linearity: m.get(p + 0x1a0 + 4 * player)?,
            controller: m.get(p + 0x1ac + 4 * player)?,
            vibration: m.get::<i32>(p + 0x168 + 4 * player)? != 0,
        })
    }
}
