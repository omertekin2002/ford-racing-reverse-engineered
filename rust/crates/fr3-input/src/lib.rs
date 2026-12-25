//! From devices to actions (`input-controls.md`). Task: input. Platform code (winit, browser) stays in `fr3-play`: it
//! fills [`Devices`] once per main-loop pass.
#![deny(missing_docs)]

use fr3_api::input::{Feedback, InputEvent, RawInput, Rumble};

/// State of a pad (DIJOYSTATE2 as the original reads it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadState {
    /// An XInput pad.
    pub xinput: bool,
    /// DirectInput product id, for the controller database.
    pub product: u32,
    /// X, Y, Z, RX, RY, RZ, slider 1, 2: raw value inside the device's range, 0..=1.
    pub axes: [f32; 8],
    /// Hundredths of a degree, -1 centred.
    pub pov: i32,
    /// Buttons 0..=127.
    pub buttons: u128,
}

/// What the platform read in this pass.
#[derive(Clone, Debug, Default)]
pub struct Devices {
    /// DirectInput key numbers that are down.
    pub keys: Vec<u8>,
    /// Pads attached to player 1 and 2.
    pub pads: [Option<PadState>; 2],
    /// Presses and characters for the binding pages and the name entry, in order.
    pub raw: Vec<RawInput>,
}

/// Sets of keys that can be active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    /// Menus (context 5) for a player.
    Menu(u8),
    /// The intro before a race: only the skip keys.
    Intro,
    /// Driving, with the fixed race keys (context 3).
    Race,
    /// A replay.
    Replay,
    /// Nothing.
    None,
}

/// A player's bindings: the profile's settings.
#[derive(Clone, Debug, Default)]
pub struct PlayerBindings {
    /// 1, 2 keyboard presets, 4 other controllers, 6 user defined.
    pub mapping: i32,
    /// User defined: action, device, control, key.
    pub user: Vec<[i32; 4]>,
    /// Vibration on.
    pub vibration: bool,
    /// Force feedback on and its strength.
    pub force_feedback: (bool, f32),
}

/// The input system.
#[derive(Clone, Debug, Default)]
pub struct Input {}

impl Input {
    /// `controllers`: `fr3addons.cdb`; `effects`: `vibrate\pc.dat`.
    pub fn new(controllers: &[u8], effects: &[u8]) -> Self {
        let _ = (controllers, effects);
        todo!("input")
    }

    /// Installs the bindings of a context (0x4969e0, 0x4a53d0).
    pub fn set_context(&mut self, context: Context, players: &[PlayerBindings]) {
        let _ = (context, players);
        todo!("input: 0x4969e0")
    }

    /// One pass: the events in the original's order (0x477ec0).
    pub fn poll(&mut self, devices: &Devices) -> Vec<InputEvent> {
        let _ = devices;
        todo!("input: 0x477ec0")
    }

    /// Applies the vibration events of the tick and advances the effects by the frame time (0x497ed0).
    pub fn feedback(&mut self, events: &[Rumble], wheel_force: [f32; 2], dt: f32) -> [Feedback; 2] {
        let _ = (events, wheel_force, dt);
        todo!("input: 0x497ed0")
    }
}
