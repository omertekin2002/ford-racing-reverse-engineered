//! XInput pads as FR3AddOns gives them to the game (`addons-plugin.md` 9). The plugin computes with SSE: single precision, rounded to nearest,
//! which is Rust's own `f32` arithmetic.

use crate::device::{Guid, JoyState};
use crate::keys;

/// `StickDeadZone` of the shipped ini: 0.05, which the plugin reads with the game's truncating number mode.
const STICK_DEAD_ZONE: f32 = f32::from_bits(0x3d4c_cccc);
/// A stick beyond this is a direction.
const DIRECTION: f32 = 0.5;

/// Buttons of [`XInputState::buttons`] (XINPUT_GAMEPAD_*).
#[allow(missing_docs)]
pub mod button {
    pub const UP: u16 = 0x0001;
    pub const DOWN: u16 = 0x0002;
    pub const LEFT: u16 = 0x0004;
    pub const RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const LEFT_STICK: u16 = 0x0040;
    pub const RIGHT_STICK: u16 = 0x0080;
    pub const LEFT_SHOULDER: u16 = 0x0100;
    pub const RIGHT_SHOULDER: u16 = 0x0200;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;
}

/// State of a pad (XINPUT_GAMEPAD).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XInputState {
    /// Bits of [`button`].
    pub buttons: u16,
    /// Left and right trigger, 0..=255.
    pub triggers: [u8; 2],
    /// Left x, left y, right x, right y; up and right are positive.
    pub sticks: [i16; 4],
}

/// GUID of a pad of the plugin; 0 is the product.
pub(crate) fn guid(number: u8) -> Guid {
    let mut g = *b"PNIX\0\0\0\0\0\0PIDVID";
    g[4] = number;
    g
}

/// P:3d30: whether a device GUID is that of an XInput pad.
pub fn is_xinput(g: &Guid) -> bool {
    (1..=4).any(|n| *g == guid(n))
}

/// P:8fe0: a stick with its round dead zone, each axis -1..=1.
fn stick(x: i16, y: i16) -> [f32; 2] {
    let [x, y] = [x, y].map(|v| (f32::from(v) / 32767.0).max(-1.0));
    let length = f64::from(x * x + y * y).sqrt() as f32;
    let factor = if length <= STICK_DEAD_ZONE {
        0.0
    } else {
        ((length - STICK_DEAD_ZONE) / (1.0 - STICK_DEAD_ZONE)).min(1.0) / length
    };
    [x * factor, y * factor]
}

/// D-pad repeat of a pad (P:3e40).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Repeat {
    direction: Option<usize>,
    since: u32,
}

impl Repeat {
    /// The POV angle, or -1. A direction is there for 470 ms and then goes and comes every 70 ms.
    fn pov(&mut self, direction: Option<usize>, now: u32) -> i32 {
        if direction != self.direction {
            self.direction = direction;
            self.since = now;
        }
        let held = now.wrapping_sub(self.since);
        match direction {
            Some(d) if held <= 400 || ((held - 400) / 70) & 1 == 0 => [0, 18000, 27000, 9000][d],
            _ => -1,
        }
    }
}

/// A pad at rest: what a pad gives that is not connected, or that works the menus as keys.
pub(crate) const REST: JoyState = JoyState {
    axes: [0x7fff, 0x7fff, 0xffff, 0x7fff, 0x7fff, 0xffff, 0xffff, 0xffff],
    pov: -1,
    buttons: 0,
};

/// P:3e40: the DirectInput state of a pad. X, Y are the left stick, RX, RY the right one, Z and RZ the triggers.
pub(crate) fn joystick(s: &XInputState, race: bool, now: u32, repeat: &mut Repeat) -> JoyState {
    let centred = |v: f32| ((v + 1.0) * 32767.5) as i32;
    let trigger = |t: u8| (0xff - i32::from(t)) * 0x101;
    let [x, y] = stick(s.sticks[0], s.sticks[1]);
    let [rx, ry] = stick(s.sticks[2], s.sticks[3]);
    let up = |v: f32| ((1.0 - v) * 32767.5) as i32;

    use button::*;
    let digital = [
        A,
        B,
        X,
        Y,
        LEFT_SHOULDER,
        RIGHT_SHOULDER,
        BACK,
        START,
        LEFT_STICK,
        RIGHT_STICK,
        0,
        0,
        UP,
        DOWN,
        LEFT,
        RIGHT,
    ];
    let mut buttons = 0;
    for (i, mask) in digital.into_iter().enumerate() {
        let down = match i {
            10 | 11 => s.triggers[i - 10] > 0x7f,
            _ => s.buttons & mask != 0,
        };
        buttons |= u128::from(down) << i;
    }

    let mut direction = [UP, DOWN, LEFT, RIGHT].iter().position(|b| s.buttons & b != 0);
    if direction.is_none() && !race && (x.abs() > DIRECTION || y.abs() > DIRECTION) {
        direction = Some(if y.abs() >= x.abs() {
            usize::from(y <= 0.0)
        } else {
            2 + usize::from(x >= 0.0)
        });
    }
    JoyState {
        axes: [
            centred(x),
            up(y),
            trigger(s.triggers[0]),
            centred(rx),
            up(ry),
            trigger(s.triggers[1]),
            0xffff,
            0xffff,
        ],
        pov: repeat.pov(direction, now),
        buttons,
    }
}

/// P:a0d0: pad 1 as Enter, Escape and the cursor keys.
pub(crate) fn as_keys(s: &XInputState, down: &mut [bool; 256]) {
    let [x, y] = stick(s.sticks[0], s.sticks[1]);
    let b = |mask: u16| s.buttons & mask != 0;
    for (key, on) in [
        (keys::RETURN, b(button::A)),
        (keys::ESCAPE, b(button::B | button::START)),
        (keys::UP, b(button::UP) || y > DIRECTION),
        (keys::DOWN, b(button::DOWN) || y < -DIRECTION),
        (keys::LEFT, b(button::LEFT) || x < -DIRECTION),
        (keys::RIGHT, b(button::RIGHT) || x > DIRECTION),
    ] {
        down[usize::from(key)] |= on;
    }
}
