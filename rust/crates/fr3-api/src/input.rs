//! Input after bindings: the original's actions and events (`input-controls.md` 1, 2).
//!
//! The order of the events of a pass is part of the behaviour (with both steering keys held the later one wins), so
//! they travel as a list and are applied in order.

/// Actions (names 0x5916b0, handler table 0x8d8a20). The numbers are the original's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Action {
    Accelerator = 1,
    Brake = 2,
    ChangeView = 3,
    GearDown = 4,
    GearUp = 5,
    Handbrake = 6,
    LookBehind = 7,
    SteerLeft = 8,
    SteerRight = 9,
    Boost = 10,
    Back = 11,
    Cheat = 12,
    Down = 13,
    Exit = 14,
    Left = 15,
    Pause = 16,
    Right = 17,
    Select = 18,
    Up = 19,
    Pov = 20,
    DebugBorder = 21,
    /// Next camera of a replay (F2).
    ReplayView = 32,
    /// The other player's car in a replay (F1).
    ReplayPlayer = 33,
    /// Ends the intro (Enter, pad button 0).
    SkipIntro = 34,
    /// Ends a movie (Escape, Enter, pad button 0) or the splash picture at the start (anything).
    SkipMovie = 35,
    /// Any key, button or POV direction of player 1, or a mouse button, while the demo runs.
    EndDemo = 36,
}

/// The four events of a key or button and the one of an axis (`input-controls.md` 1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Phase {
    /// An axis: every pass.
    Axis = 0,
    /// Up to down, that pass only.
    Pressed = 1,
    /// Down to up, that pass only.
    Released = 2,
    /// Down and was down.
    Held = 3,
    /// Up and was up.
    Idle = 4,
}

/// Where an event comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// The keyboard (also a touch key).
    Keyboard,
    /// A pad read through DirectInput's rules.
    Pad,
    /// An XInput pad: the plugin's trigger rule applies.
    XInput,
    /// A steering wheel.
    Wheel,
    /// A mouse button: only for the demo and the splash picture.
    Mouse,
}

/// One event for one player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputEvent {
    /// 0 or 1.
    pub player: u8,
    /// What the key or axis is bound to.
    pub action: Action,
    /// Kind of event.
    pub phase: Phase,
    /// 0..=1; axes with their centre at 0.5; the POV angle in hundredths of a degree.
    pub value: f32,
    /// Device.
    pub source: Source,
    /// Control id of an axis (0 X, 1 Y, 2 Z, 3 RX, 4 RY, 5 RZ, 6, 7 sliders), else 0.
    pub control: u8,
}

/// A raw press for the binding pages and the typed names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RawInput {
    /// DirectInput key number.
    Key(u8),
    /// Pad button.
    Button(u8),
    /// Pad axis and its value 0..=1.
    Axis(u8, f32),
    /// A typed character as Windows reports it (WM_CHAR); Backspace is U+0008.
    Char(char),
    /// The mouse wheel turned in this pass; above 0 is up (0x590804). It turns the pages of the car grid.
    MouseWheel(f32),
    /// Pointer in window pixels, and whether its button was pressed in this pass.
    Pointer {
        /// Pixels from the left.
        x: f32,
        /// Pixels from the top.
        y: f32,
        /// Button went down.
        pressed: bool,
    },
}

/// Vibration for a player in this pass, 0..=1 (`input-controls.md` 6), and wheel force -1..=1 (7).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feedback {
    /// Vibration strength; not limited by the original.
    pub rumble: f32,
    /// Constant force of a steering wheel.
    pub wheel_force: f32,
}

/// Starts and stops of vibration effects, from the simulation to `fr3-input`'s player of effects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rumble {
    /// 0x497db0: starts effect `id` (1..=10) for a player.
    Start {
        /// 0 or 1.
        player: u8,
        /// Effect of `vibrate\pc.dat`.
        id: u8,
        /// Repeats until stopped.
        looped: bool,
    },
    /// 0x497e50.
    Stop {
        /// 0 or 1.
        player: u8,
        /// Effect.
        id: u8,
    },
    /// 0x497eb0.
    Scale {
        /// 0 or 1.
        player: u8,
        /// Effect.
        id: u8,
        /// Factor.
        scale: f32,
    },
}
