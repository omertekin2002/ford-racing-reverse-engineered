//! What each key, button and axis does: the tables of the original (`input-controls.md` 2) and the bindings that they install.

use crate::database::Database;
use crate::device::{AXES, BUTTON, Guid, POV};
use crate::{Context, keys, rebind};
use fr3_api::input::{Action, Phase};
use fr3_career::profile::{Binding, Profile};

/// All actions that a list or a user's binding can name.
pub(crate) const ACTIONS: [Action; 21] = {
    use Action::*;
    [
        Accelerator,
        Brake,
        ChangeView,
        GearDown,
        GearUp,
        Handbrake,
        LookBehind,
        SteerLeft,
        SteerRight,
        Boost,
        Back,
        Cheat,
        Down,
        Exit,
        Left,
        Pause,
        Right,
        Select,
        Up,
        Pov,
        DebugBorder,
    ]
};

/// The action with a number of the original.
pub fn action(number: i32) -> Option<Action> {
    ACTIONS.into_iter().find(|a| *a as i32 == number)
}

/// 0x4963d0, table 0x8d8a20: the events that an action has a handler for.
pub(crate) fn phases(action: Action) -> &'static [Phase] {
    use Phase::*;
    match action {
        Action::Accelerator | Action::Brake | Action::SteerLeft | Action::SteerRight => &[Axis, Held, Idle],
        Action::GearDown | Action::GearUp => &[Pressed, Idle],
        Action::Handbrake | Action::LookBehind => &[Held, Idle],
        Action::Boost => &[Pressed, Held, Idle],
        Action::Cheat => &[Pressed, Released],
        Action::Down | Action::Left | Action::Right | Action::Up => &[Axis, Pressed, Held],
        Action::Pov => &[Pressed, Held],
        _ => &[Pressed],
    }
}

/// Whether an axis can be bound to an action (0x49684d).
pub fn takes_axis(action: Action) -> bool {
    phases(action).contains(&Phase::Axis)
}

/// Lists 0x8d8bf0 made by 0x495ad0, in the order in which they are installed: (action, device, control, key).
pub(crate) fn preset(number: i32) -> &'static [(Action, i32, i32, i32)] {
    use Action::*;
    match number {
        1 => &[
            (Boost, 0, 0, 0x9d),
            (SteerRight, 0, 0, 0xcd),
            (SteerLeft, 0, 0, 0xcb),
            (LookBehind, 0, 0, 0x0e),
            (Handbrake, 0, 0, 0x39),
            (GearUp, 0, 0, 0x34),
            (GearDown, 0, 0, 0x33),
            (ChangeView, 0, 0, 0x1c),
            (Brake, 0, 0, 0xd0),
            (Accelerator, 0, 0, 0xc8),
        ],
        2 => &[
            (Boost, 0, 0, 0x11),
            (SteerRight, 0, 0, 0x2d),
            (SteerLeft, 0, 0, 0x2c),
            (LookBehind, 0, 0, 0x0f),
            (Handbrake, 0, 0, 0x1f),
            (GearUp, 0, 0, 0x2f),
            (GearDown, 0, 0, 0x2e),
            (ChangeView, 0, 0, 0x02),
            (Brake, 0, 0, 0x1e),
            (Accelerator, 0, 0, 0x10),
        ],
        3 => &[
            (DebugBorder, 0, 0, keys::B as i32),
            (Pause, 0, 0, keys::ESCAPE as i32),
            (Pause, 0, 0, 0x19),
        ],
        4 => &[
            (GearDown, 2, BUTTON, 6),
            (GearUp, 2, BUTTON, 5),
            (Boost, 2, BUTTON, 4),
            (ChangeView, 2, BUTTON, 2),
            (LookBehind, 2, BUTTON, 1),
            (Handbrake, 2, BUTTON, 0),
            (SteerRight, 2, 0, 0),
            (SteerLeft, 2, 0, 0),
            (Brake, 2, 1, 0),
            (Accelerator, 2, 1, 0),
        ],
        5 => &[
            (DebugBorder, 0, 0, keys::B as i32),
            (Pov, 2, POV, 0),
            (Select, 2, BUTTON, 0),
            (Back, 2, BUTTON, 1),
            (Right, 0, 0, keys::RIGHT as i32),
            (Left, 0, 0, keys::LEFT as i32),
            (Down, 0, 0, keys::DOWN as i32),
            (Up, 0, 0, keys::UP as i32),
            (Cheat, 0, 0, keys::C as i32),
            (Select, 0, 0, keys::RETURN as i32),
            (Back, 0, 0, keys::ESCAPE as i32),
        ],
        _ => &[],
    }
}

/// A bound control. (All bindings of the game want no Shift, Ctrl or Alt.)
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bound {
    pub action: Action,
    phases: &'static [Phase],
}

impl Bound {
    pub(crate) fn has(&self, phase: Phase) -> bool {
        self.phases.contains(&phase)
    }
}

/// The controls of a player (0x8b6b40, 0x8b7b40): each has one binding, a second one replaces it (0x479b60).
#[derive(Clone, Debug)]
pub(crate) struct Player {
    pub keys: Box<[Option<Bound>; 256]>,
    pub axes: [Option<Bound>; AXES],
    pub pov: Option<Bound>,
    pub buttons: Box<[Option<Bound>; 128]>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            keys: Box::new([None; 256]),
            axes: [None; AXES],
            pov: None,
            buttons: Box::new([None; 128]),
        }
    }
}

impl Player {
    fn place(&mut self, device: i32, control: i32, key: i32) -> Option<&mut Option<Bound>> {
        let key = usize::try_from(key).ok()?;
        match (device, control) {
            (0, _) => self.keys.get_mut(key),
            (2, POV) => Some(&mut self.pov),
            (2, BUTTON) => self.buttons.get_mut(key),
            (2, axis) => self.axes.get_mut(usize::try_from(axis).ok()?),
            _ => None,
        }
    }

    /// 0x4963f0: an axis gets the axis handler, everything else the four of a key.
    fn bind(&mut self, action: Action, device: i32, control: i32, key: i32) {
        let phases = phases(action);
        if let Some(place) = self.place(device, control, key) {
            *place = Some(Bound { action, phases });
        }
    }

    /// A key or button that does one thing when it is pressed.
    fn press(&mut self, action: Action, device: i32, control: i32, key: i32) {
        if let Some(place) = self.place(device, control, key) {
            *place = Some(Bound {
                action,
                phases: &[Phase::Pressed],
            });
        }
    }

    fn list(&mut self, number: i32) {
        for &(action, device, control, key) in preset(number) {
            self.bind(action, device, control, key);
        }
    }

    /// 0x496100: installs a mapping: 1, 2 keyboard, 4 pad, 6 the player's own.
    fn install(&mut self, player: usize, mapping: i32, profile: Option<&Profile>, database: &Database, product: &Guid) {
        if mapping == 6 {
            let own = profile.and_then(|p| {
                let place = rebind::find_set(p, player)?;
                Some(&p.bindings[player].sets[place].bindings)
            });
            let Some(own) = own else {
                return self.list(player as i32 + 1);
            };
            for b in own {
                if let Some(action) = action(b.action) {
                    self.bind(action, b.device, b.control, b.key);
                }
            }
        } else if mapping == 4 && database.knows(product) {
            for action in ACTIONS {
                if let Some((control, key)) = database.control(product, action)
                    && (control > 7 || takes_axis(action))
                {
                    self.bind(action, 2, control, key);
                }
            }
        } else {
            self.list(mapping);
        }
    }
}

/// The bindings of a context for both players.
pub(crate) fn install(
    context: Context,
    profile: Option<&Profile>,
    database: &Database,
    products: [Guid; 2],
) -> [Player; 2] {
    let mut p = [Player::default(), Player::default()];
    match context {
        Context::Menu(player) => p[usize::from(player & 1)].list(5),
        Context::CarPage | Context::TrackPage => {
            p[0].list(5);
            for (device, control, key) in [(0, 0, keys::ESCAPE), (2, BUTTON, 1), (0, 0, keys::BACKSPACE)] {
                p[0].press(Action::Back, device, control, key.into());
            }
            if context == Context::CarPage {
                p[0].press(Action::Cheat, 0, 0, keys::C.into());
            }
        }
        // 0x4969e0
        Context::Race { humans } => {
            for i in 0..usize::from(humans.min(2)) {
                let mapping = profile.map_or(0, |p| p.mapping[i]);
                p[i].install(i, mapping, profile, database, &products[i]);
            }
            p[0].list(3);
        }
        Context::Intro => {
            p[0].press(Action::SkipIntro, 0, 0, keys::RETURN.into());
            p[0].press(Action::SkipIntro, 2, BUTTON, 0);
        }
        Context::Replay => {
            p[0].press(Action::Pause, 0, 0, keys::ESCAPE.into());
            p[0].press(Action::ReplayView, 0, 0, keys::F2.into());
            p[0].press(Action::ReplayPlayer, 0, 0, keys::F1.into());
        }
        Context::Movie => {
            p[0].press(Action::SkipMovie, 0, 0, keys::ESCAPE.into());
            p[0].press(Action::SkipMovie, 0, 0, keys::RETURN.into());
            p[0].press(Action::SkipMovie, 2, BUTTON, 0);
        }
        Context::CheatCode => {
            for (action, key) in [
                (Action::Up, keys::UP),
                (Action::Down, keys::DOWN),
                (Action::Left, keys::LEFT),
                (Action::Right, keys::RIGHT),
            ] {
                p[0].keys[usize::from(key)] = Some(Bound {
                    action,
                    phases: &[Phase::Pressed, Phase::Held],
                });
            }
            p[0].keys[usize::from(keys::C)] = Some(Bound {
                action: Action::Cheat,
                phases: &[Phase::Released],
            });
        }
        Context::Title => p[0].press(Action::Select, 0, 0, keys::RETURN.into()),
        Context::Demo | Context::Splash | Context::None => {}
    }
    p
}

/// An entry of a list in the form of the save file.
pub(crate) fn entry(action: i32, device: i32, control: i32, key: i32) -> Binding {
    Binding {
        device,
        control,
        key,
        angle: 0,
        action,
        next: 0,
    }
}
