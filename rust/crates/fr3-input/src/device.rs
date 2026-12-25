//! Pads as DirectInput and the plugin show them to the game, and what the platform reads from them.

use crate::xinput::{self, XInputState};

/// A DirectInput GUID as it lies in memory and in the save file.
pub type Guid = [u8; 16];

/// Number of axes: X, Y, Z, RX, RY, RZ, slider 1, slider 2 (control ids 0..=7).
pub const AXES: usize = 8;
/// Control id of the POV.
pub const POV: i32 = 8;
/// Control id of all buttons.
pub const BUTTON: i32 = 9;

/// Where the platform reads a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    /// An XInput pad, 0..=3: every pad with the standard layout. The plugin turns it into a DirectInput device.
    XInput(u8),
    /// Any other pad or wheel: index in [`Devices::joysticks`].
    Joystick(u8),
}

/// A device of the list that the original makes at its start (0x51c5a0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Where to read it.
    pub port: Port,
    /// Instance: the profile stores it.
    pub guid: Guid,
    /// Product: key of the controller database.
    pub product: Guid,
    /// Shown on the device page.
    pub name: String,
    /// A driving device (DI8DEVTYPE_DRIVING).
    pub wheel: bool,
    /// It has a force feedback motor.
    pub force_feedback: bool,
    /// Smallest and largest value of each axis.
    pub ranges: [(i32, i32); AXES],
}

impl DeviceInfo {
    /// The device that the plugin makes of XInput pad `n` (0..=3). Pad 0 is always in the list, connected or not; the others when they are
    /// connected at the start.
    pub fn xinput(n: u8) -> Self {
        Self {
            port: Port::XInput(n),
            guid: xinput::guid(n + 1),
            product: xinput::guid(0),
            name: format!("XInput Controller {}", n + 1),
            wheel: false,
            force_feedback: true,
            ranges: [(0, 0xffff); AXES],
        }
    }

    /// 0x4795d0: the controller type that choosing the device sets: 2 pad, 3 steering wheel.
    pub fn controller_type(&self) -> i32 {
        if self.wheel { 3 } else { 2 }
    }
}

/// State of a pad or wheel (DIJOYSTATE2): raw values within its ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoyState {
    /// X, Y, Z, RX, RY, RZ, slider 1, 2.
    pub axes: [i32; AXES],
    /// Hundredths of a degree clockwise from the top, -1 centred.
    pub pov: i32,
    /// Buttons 0..=127.
    pub buttons: u128,
}

/// What the platform read in this pass.
#[derive(Clone, Debug)]
pub struct Devices {
    /// The window has the focus. Without it no device gives anything and all keys stay as they were.
    pub focused: bool,
    /// By DirectInput key number: the key is down.
    pub keys: [bool; 256],
    /// The left and the right mouse button went down since the pass before. (Nothing of the game is bound to the mouse, but a click ends the demo and
    /// the splash picture.)
    pub clicks: [bool; 2],
    /// XInput pads, `None` when not connected.
    pub xinput: [Option<XInputState>; 4],
    /// Other devices, `None` when they cannot be read (unplugged).
    pub joysticks: Vec<Option<JoyState>>,
    /// A race is loaded, paused or not: the left stick is then no D-pad.
    pub race: bool,
    /// A clock in milliseconds.
    pub now_ms: u32,
}

impl Default for Devices {
    fn default() -> Self {
        Self {
            focused: true,
            keys: [false; 256],
            clicks: [false; 2],
            xinput: [None; 4],
            joysticks: Vec::new(),
            race: false,
            now_ms: 0,
        }
    }
}
