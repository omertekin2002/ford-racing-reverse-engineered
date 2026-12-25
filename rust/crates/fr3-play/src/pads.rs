//! Pads and wheels: what `gilrs` reads as the original's devices (`input-controls.md`, `addons-plugin.md` 9).
//!
//! Every device whose layout is known counts as an XInput pad, which is what the plugin makes of them on Windows. Any other one is a DirectInput
//! joystick with its own axes and buttons.

use fr3_api::input::Feedback;
use fr3_input::xinput::button;
use fr3_input::{DeviceInfo, Devices, JoyState, Port, XInputState};
use gilrs::{Axis, Button, Gamepad, GamepadId, Gilrs, MappingSource};

/// All pads and wheels.
pub struct Pads {
    gilrs: Option<Gilrs>,
    /// The joysticks in the order in which the game knows them.
    joysticks: Vec<GamepadId>,
    #[cfg(not(target_arch = "wasm32"))]
    motors: std::collections::HashMap<GamepadId, gilrs::ff::Effect>,
}

/// Buttons of an XInput pad.
const BUTTONS: [(Button, u16); 14] = [
    (Button::DPadUp, button::UP),
    (Button::DPadDown, button::DOWN),
    (Button::DPadLeft, button::LEFT),
    (Button::DPadRight, button::RIGHT),
    (Button::Start, button::START),
    (Button::Select, button::BACK),
    (Button::LeftThumb, button::LEFT_STICK),
    (Button::RightThumb, button::RIGHT_STICK),
    (Button::LeftTrigger, button::LEFT_SHOULDER),
    (Button::RightTrigger, button::RIGHT_SHOULDER),
    (Button::South, button::A),
    (Button::East, button::B),
    (Button::West, button::X),
    (Button::North, button::Y),
];

fn is_standard(pad: &Gamepad) -> bool {
    pad.mapping_source() != MappingSource::None
}

/// The state of a pad with the usual layout.
fn standard(pad: &Gamepad) -> XInputState {
    let stick = |axis| (pad.value(axis).clamp(-1.0, 1.0) * 32767.0) as i16;
    let trigger = |b| {
        pad.button_data(b)
            .map_or(0, |d| (d.value().clamp(0.0, 1.0) * 255.0) as u8)
    };
    XInputState {
        buttons: (BUTTONS.iter())
            .filter(|(b, _)| pad.is_pressed(*b))
            .fold(0, |all, (_, bit)| all | bit),
        triggers: [trigger(Button::LeftTrigger2), trigger(Button::RightTrigger2)],
        sticks: [
            stick(Axis::LeftStickX),
            stick(Axis::LeftStickY),
            stick(Axis::RightStickX),
            stick(Axis::RightStickY),
        ],
    }
}

/// The largest value of an axis of a joystick.
const FULL: i32 = 0xffff;

/// The state of another device: axes and buttons by the numbers that the system gives them.
fn joystick(pad: &Gamepad) -> JoyState {
    let mut axes = [FULL / 2; 8];
    let mut hat = [0.0f32; 2];
    for (code, data) in pad.state().axes() {
        let number = (code.into_u32() & 0xffff) as usize;
        match number {
            0x10 | 0x11 => hat[number - 0x10] = data.value(),
            _ if number < axes.len() => axes[number] = ((data.value() + 1.0) * 0.5 * FULL as f32) as i32,
            _ => {}
        }
    }
    let mut buttons = 0u128;
    for (code, data) in pad.state().buttons() {
        let number = code.into_u32() & 0xffff;
        // a joystick counts its buttons from 0x120, a pad from 0x130, further ones from 0x2c0 on
        let number = match number {
            0x120..0x140 => number & 0xf,
            0x2c0..0x2e8 => number - 0x2b0,
            _ => number,
        };
        if data.is_pressed() && number < 128 {
            buttons |= 1 << number;
        }
    }
    let side = |v: f32| (v > 0.5) as i32 - (v < -0.5) as i32;
    let pov = match [side(hat[0]), side(hat[1])] {
        [0, 1] => 0,
        [1, 1] => 4500,
        [1, 0] => 9000,
        [1, -1] => 13500,
        [0, -1] => 18000,
        [-1, -1] => 22500,
        [-1, 0] => 27000,
        [-1, 1] => 31500,
        _ => -1,
    };
    JoyState { axes, pov, buttons }
}

impl Default for Pads {
    fn default() -> Self {
        Self::new()
    }
}

impl Pads {
    /// Looks which devices are there.
    pub fn new() -> Self {
        let gilrs = Gilrs::new().inspect_err(|e| log::warn!("no pads: {e}")).ok();
        let joysticks = gilrs.iter().flat_map(|g| g.gamepads());
        Self {
            joysticks: joysticks.filter(|(_, p)| !is_standard(p)).map(|(id, _)| id).collect(),
            gilrs,
            #[cfg(not(target_arch = "wasm32"))]
            motors: Default::default(),
        }
    }

    /// The pads with the usual layout that are connected, at most four.
    fn standard_pads(gilrs: &Gilrs) -> Vec<GamepadId> {
        let pads = gilrs.gamepads().filter(|(_, p)| p.is_connected() && is_standard(p));
        pads.map(|(id, _)| id).take(4).collect()
    }

    /// The list of devices that the game makes at its start: pad 1 always, the others when they are there.
    pub fn list(&self) -> Vec<DeviceInfo> {
        let mut list = vec![DeviceInfo::xinput(0)];
        let Some(gilrs) = &self.gilrs else { return list };
        let pads = Self::standard_pads(gilrs).len();
        list.extend((1..pads as u8).map(DeviceInfo::xinput));
        for (i, &id) in self.joysticks.iter().enumerate() {
            let pad = gilrs.gamepad(id);
            let product = pad.uuid();
            let mut guid = product;
            // two devices of a kind are told apart by their order
            guid[15] ^= self.joysticks[..i]
                .iter()
                .filter(|&&j| gilrs.gamepad(j).uuid() == product)
                .count() as u8;
            let name = pad.os_name().to_owned();
            list.push(DeviceInfo {
                port: Port::Joystick(i as u8),
                guid,
                product,
                wheel: name.to_lowercase().contains("wheel"),
                name,
                force_feedback: pad.is_ff_supported(),
                ranges: [(0, FULL); 8],
            });
        }
        list
    }

    /// Reads all devices.
    pub fn read(&mut self, devices: &mut Devices) {
        let Some(gilrs) = &mut self.gilrs else { return };
        while gilrs.next_event().is_some() {}
        devices.xinput = [None; 4];
        for (place, id) in devices.xinput.iter_mut().zip(Self::standard_pads(gilrs)) {
            *place = Some(standard(&gilrs.gamepad(id)));
        }
        let state = |id: &GamepadId| gilrs.connected_gamepad(*id).map(|p| joystick(&p));
        devices.joysticks = self.joysticks.iter().map(state).collect();
    }

    /// Drives the motors.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn drive(&mut self, motors: &[(Port, Feedback)]) {
        use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Repeat};
        use std::collections::hash_map::Entry;
        let Some(gilrs) = &mut self.gilrs else { return };
        let pads = Self::standard_pads(gilrs);
        for (port, feedback) in motors {
            // a constant force cannot be given to a device this way: a wheel shakes as strongly as it would be turned
            let (id, strength) = match *port {
                Port::XInput(n) => (pads.get(usize::from(n)), feedback.rumble),
                Port::Joystick(n) => (self.joysticks.get(usize::from(n)), feedback.wheel_force.abs()),
            };
            let Some(&id) = id.filter(|&&id| gilrs.gamepad(id).is_ff_supported()) else {
                continue;
            };
            let strength = strength.clamp(0.0, 1.0);
            let effect = match self.motors.entry(id) {
                Entry::Occupied(effect) => effect.into_mut(),
                Entry::Vacant(_) if strength == 0.0 => continue,
                Entry::Vacant(place) => {
                    let base = |kind| BaseEffect {
                        kind,
                        ..Default::default()
                    };
                    let effect = EffectBuilder::new()
                        .add_effect(base(BaseEffectType::Strong { magnitude: u16::MAX }))
                        .add_effect(base(BaseEffectType::Weak { magnitude: u16::MAX }))
                        .repeat(Repeat::Infinitely)
                        .gamepads(&[id])
                        .finish(gilrs);
                    match effect.and_then(|e| e.play().map(|()| e)) {
                        Ok(effect) => place.insert(effect),
                        Err(error) => {
                            log::warn!("vibration: {error}");
                            continue;
                        }
                    }
                }
            };
            if let Err(error) = effect.set_gain(strength) {
                log::warn!("vibration: {error}");
            }
        }
    }

    /// Drives the motors: a browser runs an effect of a given length, which is started anew before it is over.
    #[cfg(target_arch = "wasm32")]
    pub fn drive(&mut self, motors: &[(Port, Feedback)]) {
        for (port, feedback) in motors {
            if let Port::XInput(n) = *port {
                crate::web::rumble(n, feedback.rumble.clamp(0.0, 1.0));
            }
        }
    }
}
