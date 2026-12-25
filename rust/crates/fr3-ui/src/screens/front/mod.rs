//! Title, profiles, main menu, options, controls (`ui-front.md`).
//!
//! | file | modules | pages |
//! |---|---|---|
//! | `start` | 0x3e | START |
//! | `profile` | 0x0c, 0x09 | DRSEL, KEYBD |
//! | `menus` | 0x13, 0x14, 0x2a, 0x2e | GAMEF, MULTI, OPTS, PLAYR: rows that lead to other pages |
//! | `game` | 0x0d, 0x33 | GMOPT |
//! | `audio` | 0x2b | AUDIO |
//! | `display` | 0x32 | DISP |
//! | `credits` | 0x31 | CRED |
//! | `device` | 0x30 | CTRLS |
//! | `mapping` | 0x2c | PCCON |
//! | `wheel` | 0x2f | WHEEL |
//! | `calibration` | 0x2d | CALIB |
//! | [`store`] | | what the gameflow does with the values of these pages |
//!
//! LANGUAGE (0x18) and SCREEN FREQUENCY (0x3c) exist in the original, but nothing on a PC opens them; they are not here.

mod audio;
mod calibration;
mod credits;
mod device;
mod display;
mod game;
mod mapping;
mod menus;
mod profile;
mod slider;
mod start;
pub mod store;
#[cfg(test)]
mod tests;
mod wheel;

use crate::Module;
use crate::engine::{Callback, Handle, Object, Screen, Tree};
use fr3_base::r;
use fr3_career::profile::Profile;
use fr3_sim::world::race::race_state;

/// The screen of a module of this group.
pub fn screen(module: Module) -> Option<Box<dyn Screen>> {
    Some(match module {
        Module::Start => Box::new(start::Start::default()),
        Module::DriverSelect => Box::new(profile::DriverSelect::default()),
        Module::DriverNameEntry => Box::new(profile::NameEntry::default()),
        Module::DriverSettings | Module::OptionsGame => Box::new(game::GameOptions::default()),
        Module::GameFlow => Box::new(menus::MainMenu::default()),
        Module::GameFlowMultiplayer => Box::new(menus::Multiplayer::default()),
        Module::Options => Box::new(menus::Options::default()),
        Module::OptionsControlsPlayer => Box::new(menus::ControlsPlayer::default()),
        Module::OptionsAudio => Box::new(audio::Audio::default()),
        Module::OptionsDisplay => Box::new(display::Display::default()),
        Module::OptionsCredits => Box::new(credits::Credits),
        Module::OptionsControlsType => Box::new(device::ControlsDevice::default()),
        Module::OptionsControlsButtonConfig => Box::new(mapping::Mapping::default()),
        Module::OptionsControlsSteeringWheel => Box::new(wheel::ControllerSetup::default()),
        Module::OptionsControlsCalibration => Box::new(calibration::CalibrationPage::default()),
        _ => return None,
    })
}

/// 0x49c960: the page was opened from the pause menu: there is a player's car, and the race is not over.
fn in_race(h: &Handle) -> bool {
    h.cx.world
        .is_some_and(|w| matches!(w.flow.race_state, race_state::RACING | race_state::PRE_RACE))
}

/// 0x49c9a0: the player whose controls are shown.
fn player(h: &Handle) -> usize {
    h.cx.flow.controls_player
}

/// The profile in use. All pages that ask for it come behind DRIVER SELECT.
fn settings<'a>(h: &'a Handle) -> &'a Profile {
    h.cx.career.profile().expect("a profile is in use")
}

/// Whether the profile keeps a flag, as the pages count.
fn on(flag: bool) -> i32 {
    i32::from(flag)
}

/// Enter and focus of an object go to the screen, which knows it by a number.
fn row(t: &mut Tree, o: Object, item: i32) {
    t[o].item = item;
    t[o].on_activate = Callback::Screen;
    t[o].on_event = Callback::Screen;
}

/// Lets objects start where they end, so that they do not slide in with the page.
fn stay(t: &mut Tree, objects: &[Object]) {
    for &o in objects {
        for axis in 0..2 {
            let end = t.position_end(o, axis);
            t.move_start(o, axis, end);
        }
    }
}

/// End and start of y.
fn move_y(t: &mut Tree, id: &str, y: f32) {
    let o = t.get(id);
    t.set_y(o, y);
}

/// Bar and arrows of a page whose rows have values.
#[derive(Clone, Copy, Debug)]
struct ValueBar {
    bar: Object,
    left: Object,
    right: Object,
}

impl ValueBar {
    fn find(t: &Tree) -> Self {
        Self {
            bar: t.get("MENUBAR"),
            left: t.get("LEFTARROW"),
            right: t.get("RIGHTARROW"),
        }
    }

    fn parts(&self) -> [Object; 3] {
        [self.bar, self.left, self.right]
    }

    /// 0x4b4d8c, 0x4a7df8, 0x4b1e50: bar and arrows slide to a row. The bar's right end becomes that of the right arrow, which stands
    /// already where it belongs: its place is the end of its own way.
    fn slide(&self, h: &mut Handle, row: Object) {
        let Self { bar, left, right } = *self;
        let icon = h.tree.get("MENUBAR_ICON");
        let t = &mut *h.tree;
        let icon_x = t.start_fraction(icon, 0);
        let height = t.size_fraction(bar, 1);
        let below = ((r(height) - t.size_fraction(left, 1)) * 0.5).s();
        stay(t, &[bar]);
        for arrow in [left, right] {
            let y = (r(t.position_end(bar, 1)) + below).s();
            t.move_start(arrow, 1, y);
        }
        let x = t.position_end(right, 0);
        let end = (r(t.size_end(right, 0)) + x + -1.0).s();
        t.move_end(bar, 0, (r(end) + icon_x).s());
        let y = t.position_end(row, 1);
        t.move_end(bar, 1, y);
        for arrow in [left, right] {
            t.move_end(arrow, 1, (r(y) + below).s());
        }
        for o in self.parts() {
            t.restart_channel(o, crate::engine::Channel::Position);
        }
    }

    /// The arrows stand beside the text of the row with the focus. The right one slides there from its old end.
    fn beside_text(&self, h: &mut Handle, value: Object) {
        let from = h.tree.position_end(self.right, 0);
        h.arrows_at_label(value, self.left, self.right);
        h.tree.move_start(self.right, 0, from);
    }
}
