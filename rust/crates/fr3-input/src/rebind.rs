//! The player's own bindings in the profile: choosing a device, storing a captured control, conflicts (`input-controls.md` 5).

use crate::bindings::{action, entry, preset, takes_axis};
use crate::database::Database;
use crate::device::{BUTTON, DeviceInfo, Guid, POV};
use crate::keys::{Label, key_name, pad_name};
use crate::{ACTION_NAMES, Captured};
use fr3_api::input::Action;
use fr3_career::profile::{Binding, Profile, UserSet};

/// The actions of the mapping page as its code numbers the rows (0x592048); the screen file places them in another order.
pub const ROWS: [Action; 10] = [
    Action::Accelerator,
    Action::Boost,
    Action::Brake,
    Action::SteerLeft,
    Action::SteerRight,
    Action::Handbrake,
    Action::ChangeView,
    Action::LookBehind,
    Action::GearUp,
    Action::GearDown,
];

/// 0x496920: the place of the player's own bindings for the controller that he has now. Those for the keyboard need no device.
pub fn find_set(profile: &Profile, player: usize) -> Option<usize> {
    let kind = profile.controller[player];
    profile.bindings[player]
        .sets
        .iter()
        .position(|s| s.controller == kind && (kind == 1 || s.device == profile.device[player]))
}

/// The mapping that goes with a controller when it is chosen: the player's own bindings, or a preset.
fn mapping(profile: &Profile, player: usize) -> i32 {
    match (find_set(profile, player), profile.controller[player]) {
        (Some(_), _) => 6,
        (None, 1) => player as i32 + 1,
        (None, _) => 4,
    }
}

/// Case 0xb of 0x49e380: the device page stores a device, `None` = keyboard. The caller also calls [`crate::Input::attach`]. The type page may
/// then choose the other controller type.
pub fn choose_device(profile: &mut Profile, player: usize, device: Option<&DeviceInfo>) {
    profile.device[player] = device.map_or([0; 16], |d| d.guid);
    profile.controller[player] = if device.is_some() { 2 } else { 1 };
    profile.mapping[player] = mapping(profile, player);
}

/// Case 0x13 of 0x49e380: the controller type of the device page: 1 keyboard, 2 pad, 3 steering wheel.
pub fn choose_type(profile: &mut Profile, player: usize, controller: i32) {
    if profile.controller[player] != controller {
        profile.controller[player] = controller;
        profile.mapping[player] = mapping(profile, player);
    }
}

/// Whether a device is the one of the other player (0x4b1970): the device page then stays.
pub fn is_taken(profile: &Profile, player: usize, device: &DeviceInfo) -> bool {
    profile.device[1 - player] == device.guid
}

/// 0x4966e0 and 0x4c9f2f: stores a captured control for an action; the mapping becomes the player's own. `product`: of the player's device
/// ([`crate::Input::product`]). False when an axis is refused, which sounds LOCKED (9).
///
/// When the very first change for a controller is refused, a place of the table is used up but does not get the controller: the preset of the
/// keyboard drives until the controller is chosen again, and the next change gets a place with only that action.
pub fn store(
    profile: &mut Profile,
    player: usize,
    action: Action,
    captured: &Captured,
    database: &Database,
    product: &Guid,
) -> bool {
    let (controller, device) = (profile.controller[player], profile.device[player]);
    let old_mapping = std::mem::replace(&mut profile.mapping[player], 6);
    let place = find_set(profile, player);
    let user = &mut profile.bindings[player];
    let place = place.unwrap_or_else(|| {
        let place = user.count as usize;
        user.count = (user.count + 1) % 10;
        place
    });
    let set = &mut user.sets[place];
    if old_mapping != 6 {
        copy_preset(set, old_mapping, controller, database, product);
    }
    if captured.device == 2 && captured.control < POV && !takes_axis(action) {
        return false;
    }
    let number = action as i32;
    let at = set
        .bindings
        .iter()
        .position(|b| b.action == number || b.action == 0)
        .unwrap_or(set.bindings.len() - 1);
    set.bindings[at] = Binding {
        device: captured.device,
        control: captured.control,
        key: captured.key,
        angle: captured.value.to_bits(),
        action: number,
        next: 0,
    };
    set.controller = controller;
    set.device = device;
    true
}

/// 0x496530: the entries of the preset or of the controller database.
fn copy_preset(set: &mut UserSet, mapping: i32, controller: i32, database: &Database, product: &Guid) {
    for b in &mut set.bindings {
        b.action = 0;
    }
    let entries: Vec<Binding> = if matches!(controller, 2 | 3) && database.knows(product) {
        (0..ACTION_NAMES.len() as i32)
            .filter_map(|n| {
                let (control, key) = database.control(product, action(n)?)?;
                Some(entry(n, 2, control, key))
            })
            .collect()
    } else {
        preset(mapping)
            .iter()
            .map(|&(a, device, control, key)| entry(a as i32, device, control, key))
            .collect()
    };
    for (to, from) in set.bindings.iter_mut().zip(entries) {
        *to = from;
    }
}

/// 0x4c9f50, 0x4962e0: the control that the mapping page shows for an action.
pub fn control(
    profile: &Profile,
    player: usize,
    action: Action,
    database: &Database,
    product: &Guid,
) -> Option<Binding> {
    let number = action as i32;
    match profile.mapping[player] {
        6 => {
            let place = find_set(profile, player).unwrap_or(profile.bindings[player].count as usize);
            let set = &profile.bindings[player].sets[place];
            // without an entry the original shows the last one
            Some(
                *set.bindings
                    .iter()
                    .find(|b| b.action == number)
                    .unwrap_or(&set.bindings[19]),
            )
        }
        4 if database.knows(product) => {
            let (control, key) = database.control(product, action)?;
            Some(entry(number, 2, control, key))
        }
        mapping => preset(mapping)
            .iter()
            .find(|e| e.0 == action)
            .map(|&(_, device, control, key)| entry(number, device, control, key)),
    }
}

/// 0x4c9f50: what the mapping page writes for an action: `-` when the controller database has no control for it.
pub fn text(profile: &Profile, player: usize, action: Action, database: &Database, product: &Guid) -> Label {
    match control(profile, player, action, database, product) {
        Some(b) => label(&b).unwrap_or(Label::Literal(String::new())),
        None => Label::Literal("-".into()),
    }
}

/// Text for a control ([`control`]). `None`: nothing is written, for a binding that no device has.
fn label(b: &Binding) -> Option<Label> {
    match b.device {
        0 if b.control == 0 => Some(key_name(b.key)),
        2 => Some(pad_name(b.control, b.key, f32::from_bits(b.angle))),
        _ => None,
    }
}

/// 0x4ca100: rows that share a pad button or a POV direction. Leaving the page is refused while there are any and something was bound in this
/// visit. The same key or the same axis twice is no conflict. Only for the player's own mapping.
pub fn conflicts(profile: &Profile, player: usize) -> Vec<Action> {
    if profile.mapping[player] != 6 {
        return Vec::new();
    }
    let (database, product) = (Database::default(), [0; 16]);
    let controls = ROWS.map(|a| control(profile, player, a, &database, &product));
    let same = |a: &Binding, b: &Binding| {
        (a.device, a.control, a.key) == (b.device, b.control, b.key)
            && (a.control >= BUTTON || a.control == POV && f32::from_bits(a.angle) == f32::from_bits(b.angle))
    };
    let clash = |i: usize| {
        let mine = controls[i].as_ref()?;
        (0..ROWS.len())
            .filter(|&j| j != i)
            .find(|&j| controls[j].as_ref().is_some_and(|c| same(mine, c)))
    };
    (0..ROWS.len())
        .filter(|&i| clash(i).is_some())
        .map(|i| ROWS[i])
        .collect()
}
