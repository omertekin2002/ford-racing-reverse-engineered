//! What the gameflow does with the values of the settings pages (0x49cbb0): it writes them into the profile and notes whether something
//! changed. The gameflow calls [`store`] when a page of this group is done, before it opens the next one.

use crate::module::{Module, Value};
use fr3_base::r;
use fr3_career::Career;
use fr3_career::profile::Profile;
use fr3_input::{Input, rebind};

/// Difference from which a volume counts as changed.
const AUDIBLE: f32 = f32::from_bits(0x3a83_126f);

/// Writes a value and says whether it is a new one.
fn set<T: PartialEq>(place: &mut T, value: T) -> bool {
    let changed = *place != value;
    *place = value;
    changed
}

/// Takes over the values of DRIVER_NAME_ENTRY, DRIVER_SETTINGS and the pages of the options; other modules are left alone. `player`: whose
/// controls are shown ([`crate::FlowView::controls_player`]), chosen on OPTIONS_CONTROLS_PLAYER.
///
/// Which page comes next is the gameflow's own business (`race-flow.md` 4). Over a race it also tells the HUD the units of the profile.
pub fn store(module: Module, values: &[Value], career: &mut Career, input: &mut Input, player: &mut usize) {
    match module {
        // 0x49db40
        Module::DriverNameEntry => {
            for v in values {
                career.name_profile(&v.text);
            }
        }
        // 0x49e6c0
        Module::OptionsControlsPlayer => {
            for v in values {
                *player = usize::try_from(v.number).unwrap_or(0).min(1);
            }
        }
        _ => {
            for v in values {
                let changed = match module {
                    Module::DriverSettings | Module::OptionsGame => game(career, v),
                    Module::OptionsAudio => profile(career, |p| audio(p, v)),
                    Module::OptionsDisplay => profile(career, |p| display(p, v)),
                    Module::OptionsControlsType => profile(career, |p| controls(p, input, *player, v)),
                    Module::OptionsControlsSteeringWheel => profile(career, |p| setup(p, *player, v)),
                    _ => return,
                };
                career.changed |= changed;
            }
        }
    }
}

fn profile(career: &mut Career, f: impl FnOnce(&mut Profile) -> bool) -> bool {
    career.profile_mut().is_some_and(f)
}

/// 0x49e1f0.
fn game(career: &mut Career, v: &Value) -> bool {
    match v.kind {
        0x21 => {
            let on = v.number != 0;
            // the other drivers get it only when it is new to this one
            let changed = career.profile().is_some_and(|p| p.autosave != i32::from(on));
            if changed {
                career.set_autosave(on);
            }
            changed
        }
        0x1e => profile(career, |p| set(&mut p.automatic, v.number)),
        _ => false,
    }
}

/// 0x49ddc0.
fn audio(p: &mut Profile, v: &Value) -> bool {
    let volume = match v.kind {
        0x38 => 4,
        0x3a => 2,
        0x3b => 3,
        0x3e => 5,
        0x3c => return set(&mut p.audio_output, v.number),
        _ => return false,
    };
    let changed = (r(v.real) - p.volumes[volume]).abs() > AUDIBLE;
    if changed {
        p.volumes[volume] = v.real;
    }
    changed
}

/// 0x49e020. The screen mode (0x3f) never changes.
fn display(p: &mut Profile, v: &Value) -> bool {
    match v.kind {
        0x42 => set(&mut p.units, v.number),
        0x43 => set(&mut p.track_map, v.number),
        _ => false,
    }
}

/// 0x49e380.
fn controls(p: &mut Profile, input: &mut Input, player: usize, v: &Value) -> bool {
    match v.kind {
        0xb => {
            let devices = input.devices();
            let device = usize::try_from(v.number).ok().and_then(|i| devices.get(i)).cloned();
            let before = p.device[player];
            rebind::choose_device(p, player, device.as_ref());
            input.attach(player, device.as_ref().map(|d| &d.guid));
            before != p.device[player]
        }
        0x13 => {
            let changed = p.controller[player] != v.number;
            rebind::choose_type(p, player, v.number);
            changed
        }
        _ => false,
    }
}

/// 0x49e750.
fn setup(p: &mut Profile, player: usize, v: &Value) -> bool {
    let wheel = p.controller[player] == 3;
    let (number, real) = (v.number, v.real);
    match v.kind {
        0x14 => set(&mut p.vibration[player], number),
        0x10 => set(&mut p.pressure_buttons[player], number),
        0xc => set(&mut p.force_feedback[player], number),
        0xd => set(&mut p.feedback_strength[player], real),
        0xa if wheel => set(&mut p.wheel_dead_zone[player], real),
        0xa => set(&mut p.stick_dead_zone[player], real),
        0xe if wheel => set(&mut p.wheel_linearity[player], real),
        0xe => set(&mut p.stick_linearity[player], real),
        _ => false,
    }
}
