//! Sounds (`audio-effects.md`, `music-speech-movies.md`).
//!
//! One-shots, loops and speech are events in the order in which they happen. Engines, tyres and ambience are functions
//! of the cars' state, computed by `fr3-audio` once per pass from [`RaceSound`].

use fr3_base::{Mat, Vec3};

/// Index into the interface samples (table 0x594bb8), 1..=17.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum UiSound {
    Accept = 1,
    Back = 2,
    BoostEmpty = 3,
    BoostOn = 4,
    Clock = 5,
    Countdown = 6,
    Go = 7,
    Horizontal = 8,
    Locked = 9,
    Negative = 10,
    Positive = 11,
    RaceIconOn = 12,
    Recharge = 13,
    Slide = 14,
    TimerSlide = 15,
    Vertical = 16,
    Warning = 17,
}

/// A line of the announcer: id of the SPEECH table 0x590ef8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Speech(pub u16);

/// The volume balance in force (VOLUMES.DAT).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Balance {
    /// The attract demo.
    Attract = 1,
    /// A race.
    InGame = 2,
    /// Menus and after a race.
    Ui = 3,
}

/// What music should play. Each starts the next track of the list that is loaded, whichever it is: at the end of a race
/// [`Music::Menu`] plays a race track with the volume of the menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Music {
    /// 0x51d440: silence, at once.
    None,
    /// 0x51d3b0: with the volume of the menu music; silent without a profile.
    Menu,
    /// 0x51d410: with the volume of the race music.
    Race,
}

/// One sound event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundEvent {
    /// 0x51ce00.
    Ui(UiSound),
    /// 0x51ce20: silent while a replay plays.
    UiInRace(UiSound),
    /// 0x51ce50 and 0x51ce70: looped interface sound on or off.
    UiLoop(UiSound, bool),
    /// 0x493f80: one-shot of the MISC bank (id 1..=17) at a place.
    Place {
        /// Sample id.
        id: u8,
        /// World position.
        position: Vec3,
        /// Its velocity.
        velocity: Vec3,
        /// 0..=1 before balance and distance.
        volume: f32,
    },
    /// The boost loop of a car (sample 6): on, moved, or off.
    Boost {
        /// Car.
        car: u8,
        /// Position and velocity while it burns.
        at: Option<(Vec3, Vec3)>,
    },
    /// 0x51d5d0 / 0x51d600: speech; `in_race` lines are dropped in replays and split screen unless `force`.
    Speech {
        /// Line.
        line: Speech,
        /// Said through the in-race call.
        in_race: bool,
        /// Also in split screen.
        force: bool,
    },
    /// Cuts speech off.
    SpeechStop,
    /// 0x51d140.
    Balance(Balance),
    /// All voices pause (0x4722c0).
    PauseAll,
    /// All voices go on (0x4722e0).
    ResumeAll,
    /// Paused interface sounds go on, the rest stays paused (0x51ce90): a file page over a race, right after its `PauseAll`.
    ResumeInterface,
    /// The mixer step 0x472a90 runs once more here, so that a pause or its end does not wait for the next pass: pause menu (0x49ef89, 0x49f274),
    /// file page opened (0x4b3557) and closed (0x4b3596).
    Mix,
    /// 0x51cf40: the AUDIO page tries a volume of engines and effects, interface sounds included.
    EffectsVolume(f32),
    /// 0x51cf90: the AUDIO page tries a volume of the menu music. It sets whatever music plays.
    MenuMusicVolume(f32),
    /// 0x51cfe0: the AUDIO page closes and the volumes of the profile count again. A race waits behind the page: that of the race music, not of
    /// the menu music.
    ProfileVolumes {
        /// The race music is what plays.
        racing: bool,
        /// Volume 2 of the profile.
        race_music: f32,
        /// Volume 3.
        menu_music: f32,
        /// Volume 4: engines, effects and interface.
        effects: f32,
        /// Volume 5.
        speech: f32,
    },
    /// Music changes.
    Music(Music),
    /// 0x475930: the pause menu opens. [`SoundEvent::PauseAll`] does not hold the music.
    MusicPause,
    /// 0x475950: it closes, and the music goes on where it was.
    MusicResume,
}

/// A wheel as the tyre sounds read it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelSound {
    /// Touches the ground.
    pub grounded: bool,
    /// Surface id.
    pub surface: u8,
    /// Slip in percent.
    pub slip: f32,
    /// Slip angle, rad.
    pub slip_angle: f32,
    /// Mount in world axes, relative to the car.
    pub offset: Vec3,
}

/// A car as the engine and tyre sounds read it (`audio-effects.md` 3, 4).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarSound {
    /// Grid index.
    pub car: u8,
    /// Database index of the car, for its sound, engine, setup and tyre records.
    pub record: u16,
    /// Control type.
    pub control: i32,
    /// The car is drawn.
    pub visible: bool,
    /// World position.
    pub position: Vec3,
    /// Velocity.
    pub velocity: Vec3,
    /// Engine rpm.
    pub rpm: f32,
    /// m/s.
    pub speed: f32,
    /// Top speed of the record.
    pub top_speed: f32,
    /// -1, 0, 1 ...
    pub gear: i8,
    /// Smoothed engine load.
    pub load: f32,
    /// Pedals in effect.
    pub throttle: f32,
    /// Foot brake.
    pub brake: f32,
    /// Handbrake.
    pub handbrake: f32,
    /// Driven axle rpm.
    pub axle_rpm: f32,
    /// Speed from the driven axle.
    pub axle_speed: f32,
    /// Turbine speed and pressure.
    pub turbo: [f32; 2],
    /// Slipstream strength.
    pub slipstream: f32,
    /// FL FR RL RR.
    pub wheels: [WheelSound; 4],
    /// Lap fraction, for ambience one-shots.
    pub u: f32,
}

/// A listener: the camera of a view with the velocity of its mounting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Listener {
    /// Grid index of the car that the view follows: ambience one-shots go by its place on the lap (0x4dbf60).
    pub car: u8,
    /// Camera axes and position.
    pub camera: Mat,
    /// +0x54 of the camera's mounting (0x4e4ba0): the car's velocity for a camera on a car.
    pub velocity: Vec3,
    /// Trackside camera: ambience is silent.
    pub trackside: bool,
    /// The view is off, as behind the results of a race for two: the ears stay where they were (0x4e57a0), and only echo zones go by the camera.
    pub off: bool,
}

/// Everything continuous that is heard in a race, once per pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaceSound {
    /// The pass had a tick, which has already updated the ambience once in the same state (0x49a7b6).
    pub ticked: bool,
    /// All cars.
    pub cars: Vec<CarSound>,
    /// One per human, at least one.
    pub listeners: Vec<Listener>,
    /// Game mode.
    pub mode: i32,
    /// Race state.
    pub race_state: i32,
    /// Positions of the animated track objects (matrix translations), in track order.
    pub animated: Vec<Vec3>,
    /// Length of the tick.
    pub tick_dt: f32,
}
