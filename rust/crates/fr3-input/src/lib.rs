//! From devices to actions (`input-controls.md`, `addons-plugin.md` 9): the keyboard, pads and wheels of a pass become the original's action events,
//! with the bindings of the profile; vibration and wheel force go the other way.
//!
//! Platform code (winit, gilrs, a browser) stays in `fr3-play`. It
//!
//! 1. gives the list of devices once at the start ([`Input::set_devices`]; pad 1 as XInput pad always, the others when they are there);
//! 2. says with [`Input::set_context`] which bindings are active, again after every change of the profile's controller or mapping;
//! 3. fills [`Devices`] once per main-loop pass and hands the events of [`Input::poll`] to the menus or to `fr3_sim::controls::apply`, before the
//!    ticks of the pass;
//! 4. calls [`Input::feedback`] once per pass behind it and [`Input::wheel_force`] for each force of a tick, and drives the motors with
//!    [`Input::outputs`].
//!
//! | file | what |
//! |---|---|
//! | [`self`] | the polls 0x4781f0 and 0x478800, the device slots, the capture of a control |
//! | [`device`] | what a device is and what the platform reads |
//! | [`xinput`] | XInput pads as the plugin gives them to the game |
//! | [`keys`] | key numbers and names |
//! | [`rebind`] | the player's own bindings in the profile |
//! | [`calibration`] | the calibration page |
//! | `bindings` | presets, handler table, contexts |
//! | `database` | bindings of known pads |
//! | `feedback` | vibration effects, device force |
#![deny(missing_docs)]

mod bindings;
pub mod calibration;
mod database;
pub mod device;
mod feedback;
pub mod keys;
pub mod rebind;
pub mod xinput;

pub use bindings::{action, takes_axis};
pub use database::{ACTION_NAMES, Database};
pub use device::{DeviceInfo, Devices, Guid, JoyState, Port};
pub use xinput::XInputState;

use bindings::{Bound, Player};
use calibration::{CALIBRATED, Calibration, Travel};
use device::{AXES, BUTTON, POV};
use feedback::{Effects, Motor, WheelForce};
use fr3_api::input::{Action, Feedback, InputEvent, Phase, Rumble, Source};
use fr3_base::{Real, r};
use fr3_career::profile::Profile;
use fr3_formats::data::{Error, Files, vibration};

/// Sets of keys that can be active.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Context {
    /// Nothing (0x4a3940): transitions, message boxes that wait for a control.
    #[default]
    None,
    /// Menus (0x4a53d0) for a player: 1 only on the pause menu and the mapping page of player 2.
    Menu(u8),
    /// The splash picture at the start (0x51cb70): any key, button or POV direction of both players and any mouse button is an
    /// [`Action::SkipMovie`].
    Splash,
    /// The title (0x4c3650): only Return, as [`Action::Select`].
    Title,
    /// The car page (0x4ab170): also Backspace is BACK, and C is the livery key. BACK leads to the class page; the events behind it in the same
    /// pass are those of [`Context::Menu`]. The car pages without a class page, of a cup (0x591b18 = 5) and of a network game (module 0x1d), leave
    /// BACK to the menu: they use [`Context::Menu`], where C is [`Action::Cheat`] too.
    CarPage,
    /// The track page (0x4c5620), the same without C.
    TrackPage,
    /// C is held on the main menu (0x49ffe0): only the cursor keys and the end of C.
    CheatCode,
    /// The intro before a race (0x4eb6a0): Return or button 0.
    Intro,
    /// Driving (0x4969e0): the mappings of the human players and the fixed keys of player 1.
    Race {
        /// Number of human players.
        humans: u8,
    },
    /// A replay (0x5255c0): Escape, F1, F2.
    Replay,
    /// A movie (0x430110): Escape, Return or button 0 of the first pad.
    Movie,
    /// The demo (0x499d90): any key, button or POV direction of player 1 or any mouse button ends it. No profile is current then: give
    /// [`Input::poll`] none, and pad 1 counts by its keys.
    Demo,
}

/// A control that the mapping page has caught.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Captured {
    /// 0 keyboard, 2 pad.
    pub device: i32,
    /// Control id: axis 0..=7, 8 POV, 9 button; 0 for a key.
    pub control: i32,
    /// Key or button number.
    pub key: i32,
    /// 1 for keys and buttons, the value of an axis, the angle of a POV.
    pub value: f32,
}

/// The mapping page waits for a control (0x4c9d10).
#[derive(Clone, Debug)]
struct Capture {
    player: usize,
    /// First reading of each axis.
    first: [Option<f32>; AXES],
}

/// A place for a device (0x8b3210, 0x354 bytes). The first two belong to the players.
#[derive(Clone, Debug)]
struct Slot {
    info: Option<DeviceInfo>,
    /// The player uses it (+0x348).
    attached: bool,
    last: JoyState,
    motor: Motor,
    calibration: [Option<Calibration>; CALIBRATED],
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            info: None,
            attached: false,
            last: JoyState {
                axes: [0; AXES],
                pov: 0,
                buttons: 0,
            },
            motor: Motor::default(),
            calibration: [None; CALIBRATED],
        }
    }
}

impl Slot {
    fn guid(&self) -> Guid {
        self.info.as_ref().map_or([0; 16], |i| i.guid)
    }

    fn force(&mut self, strength: f32) {
        let works = self.info.as_ref().is_some_and(|i| i.force_feedback);
        self.motor.force(works, strength);
    }
}

/// What [`Input::feedback`] must know of a race.
#[derive(Clone, Copy, Debug)]
pub struct RaceFeedback {
    /// The race runs (race state 3) and is not paused.
    pub running: bool,
    /// Number of human players.
    pub humans: usize,
    /// The devices are switched on (0x498510): from the countdown (0x4ecab0) to the end of the race (0x49f120), and not while it is paused.
    pub on: bool,
    /// The car of a player is his: control type 5 and not `session.feedback_off`.
    pub own: [bool; 2],
}

/// The input system.
#[derive(Clone, Debug)]
pub struct Input {
    database: Database,
    list: Vec<DeviceInfo>,
    slots: Vec<Slot>,
    context: Context,
    bindings: [Player; 2],
    capture: Option<Capture>,
    /// The capture was asked in the last poll.
    capture_ran: bool,
    /// Player whose menu bindings come back when the page's box closes (0x5918e8).
    menu_player: u8,
    captured: Option<Captured>,
    demo: bool,
    /// Keys of the pass before (0x8b3100).
    keys: [bool; 256],
    repeat: [xinput::Repeat; 4],
    focused: bool,
    calibrating: Option<usize>,
    /// What the platform read in this pass, for the calibration page.
    read: Devices,
    idle: f32,
    effects: Effects,
    wheel: WheelForce,
    /// Vibration is sent (0x8d8c20).
    feedback_on: [bool; 2],
    /// `on` and `own` of the pass before.
    race_on: bool,
    race_own: [bool; 2],
    in_race: bool,
}

/// The events of a pass while they are formed.
struct Pass {
    events: Vec<InputEvent>,
    /// Select or Back in a menu ends the pass (0x47bc10).
    over: bool,
}

impl Input {
    /// Reads `CTRLLERS\fr3addons.cdb` and `VIBRATE\PC.DAT`.
    pub fn new(files: Files) -> Result<Self, Error> {
        let controllers = files("DATA/ASCII/CTRLLERS/FR3ADDONS.CDB").unwrap_or_default();
        let mut input = Self {
            database: Database::parse(&controllers),
            list: Vec::new(),
            slots: Vec::new(),
            context: Context::None,
            bindings: Default::default(),
            capture: None,
            capture_ran: false,
            menu_player: 0,
            captured: None,
            demo: false,
            keys: [false; 256],
            repeat: Default::default(),
            focused: true,
            calibrating: None,
            read: Devices::default(),
            idle: 0.0,
            effects: Effects::new(vibration::vibrations(files)?),
            wheel: WheelForce::default(),
            feedback_on: [true; 2],
            race_on: false,
            race_own: [false; 2],
            in_race: false,
        };
        input.set_devices(vec![DeviceInfo::xinput(0)]);
        Ok(input)
    }

    /// The list of devices (0x51c5a0). The original makes it once at its start. A new list detaches all devices: call
    /// [`Input::attach_profile`] after it.
    pub fn set_devices(&mut self, devices: Vec<DeviceInfo>) {
        self.list = devices;
        self.slots = self
            .list
            .iter()
            .map(|info| Slot {
                info: Some(info.clone()),
                // 0x479090 starts the effect
                motor: Motor {
                    on: info.force_feedback,
                    ..Motor::default()
                },
                ..Slot::default()
            })
            .collect();
        // there is a place for each player, with a device or not
        while self.slots.len() < 2 {
            self.slots.push(Slot::default());
        }
    }

    /// The list as it was given: the device page counts through it.
    pub fn devices(&self) -> &[DeviceInfo] {
        &self.list
    }

    /// The device in a player's place, attached or not.
    pub fn device(&self, player: usize) -> Option<&DeviceInfo> {
        self.slots[player].info.as_ref()
    }

    /// 0x479580: product of the device in a player's place, for [`rebind`].
    pub fn product(&self, player: usize) -> Guid {
        self.device(player).map_or([0; 16], |i| i.product)
    }

    /// The controller database, for [`rebind`].
    pub fn database(&self) -> &Database {
        &self.database
    }

    /// 0x4796e0: gives a player a device, `None` = keyboard only. False when it is not there.
    ///
    /// The device changes places with the one that the player had, and that takes its state with it: if the new one was the other player's, he
    /// gets the old one.
    pub fn attach(&mut self, player: usize, device: Option<&Guid>) -> bool {
        let Some(guid) = device else {
            self.slots[player].attached = false;
            return true;
        };
        let Some(at) = self.slots.iter().position(|s| s.guid() == *guid) else {
            return false;
        };
        self.slots.swap(player, at);
        self.slots[player].attached = true;
        true
    }

    /// 0x4a18a0, when the main menu opens: attaches the devices of the profile. A missing one becomes the keyboard; false when that happened.
    pub fn attach_profile(&mut self, profile: &mut Profile) -> bool {
        let mut all = true;
        for p in 0..2 {
            if profile.controller[p] == 1 || self.attach(p, Some(&profile.device[p])) {
                continue;
            }
            // 0x4a1920, before the other player's turn: his device may come from this place
            profile.check_controllers(&|q, _| q != p);
            self.attach(p, None);
            all = false;
        }
        all
    }

    /// Installs the bindings of a context. For a race: again after a pause, the mapping may be another one.
    pub fn set_context(&mut self, context: Context, profile: Option<&Profile>) {
        if context == Context::Movie {
            // 0x43016e: the first pad may skip it, whoever has it; it stays attached
            let first = self.slots[0].guid();
            self.attach(0, Some(&first));
        }
        self.menu_player = 0;
        self.context = context;
        self.demo = context == Context::Demo;
        self.capture = None;
        self.bindings = bindings::install(context, profile, &self.database, [self.product(0), self.product(1)]);
    }

    /// 0x4a5f9d, 0x4a53d0: a menu page opens. Its keys are those of player 1, also behind the BUTTON MAPPING of player 2: that page's own
    /// bindings are taken away first (0x477c80), which uses up the player that the last control has left (0x5918e8).
    pub fn open_menu(&mut self) {
        self.set_context(Context::Menu(0), None);
    }

    /// The active bindings.
    pub fn context(&self) -> Context {
        self.context
    }

    /// 0x4c9d10: the next control that `player` uses is caught for the mapping page, and nothing else is reported until then. The result comes
    /// from [`Input::captured`]; [`rebind::store`] puts it into the profile.
    ///
    /// Caught are a key that goes down (not left Shift, Ctrl or Alt), a button, a change of the POV, and an axis that is more than 0.1 away from
    /// where it was at first. Controls of the keyboard count for a pad's mapping too.
    pub fn begin_capture(&mut self, player: usize) {
        self.bindings = Default::default();
        self.captured = None;
        self.capture = Some(Capture {
            player,
            first: [None; AXES],
        });
    }

    /// The caught control, once. The menu's bindings are active again, and the events behind the control in the same pass are theirs.
    pub fn captured(&mut self) -> Option<Captured> {
        self.captured.take()
    }

    /// Whether the last poll went to the page that waits for a control, with a control or without one. Its handler counts that as a change of the
    /// settings already (0x4c9dff).
    pub fn capture_ran(&self) -> bool {
        self.capture_ran
    }

    /// Seconds since the last key, button or axis moved (0x590784; not a POV): 60 on the title start the demo.
    pub fn idle(&self) -> f32 {
        self.idle
    }

    /// Whether a key is down, by its DirectInput number, as of the last [`Input::poll`] (0x8b3000). The plugin asks for the keys that turn the
    /// pages of the car grid itself.
    pub fn key_down(&self, key: u8) -> bool {
        self.keys[usize::from(key)]
    }

    /// All keys as the last [`Input::poll`] left them (0x8b3000): left Alt, Shift and Ctrl are up in it, whatever the player does.
    pub fn keys(&self) -> &[bool; 256] {
        &self.keys
    }

    /// 0x477f80.
    pub fn reset_idle(&mut self) {
        self.idle = 0.0;
    }

    /// One pass: the events in the original's order (0x477ec0). `dt`: frame time. `profile`: the current one, if there is one.
    pub fn poll(&mut self, devices: &Devices, profile: Option<&Profile>, dt: f32) -> Vec<InputEvent> {
        let mut pass = Pass {
            events: Vec::new(),
            over: false,
        };
        if self.focused && !devices.focused {
            // P:c880: the motors of the XInput pads stop; the game does not know it
            for slot in &mut self.slots {
                slot.motor.level = 0;
            }
        }
        self.focused = devices.focused;
        self.capture_ran = false;
        let drives = drives_with_xinput(profile);
        if devices.focused {
            self.poll_keyboard(devices, drives, &mut pass);
            self.poll_mouse(devices, &mut pass);
        }
        if self.calibrating.is_none() {
            self.poll_pads(devices, profile, drives, &mut pass);
        }
        self.read.clone_from(devices);
        self.idle = (r(dt) + self.idle).s();
        pass.events
    }

    /// 0x4781f0.
    fn poll_keyboard(&mut self, devices: &Devices, drives: bool, pass: &mut Pass) {
        let mut keys = devices.keys;
        if let Some(pad) = devices.xinput[0].filter(|_| !drives) {
            xinput::as_keys(&pad, &mut keys);
        }
        // they never act themselves, and while one is down no binding fits
        let mut muted = false;
        for k in [keys::LEFT_ALT, keys::LEFT_SHIFT, keys::LEFT_CTRL] {
            muted |= std::mem::take(&mut keys[usize::from(k)]);
        }
        for key in 0..=255u8 {
            let (now, before) = (keys[usize::from(key)], self.keys[usize::from(key)]);
            let phase = phase(now, before);
            if now != before {
                self.idle = 0.0;
            }
            for player in 0..2 {
                let captured = Captured {
                    device: 0,
                    control: 0,
                    key: key.into(),
                    value: value(phase),
                };
                let taken = self.capture(player, phase, captured, pass);
                if taken || muted {
                    continue;
                }
                let bound = self.bindings[player].keys[usize::from(key)];
                self.dispatch(player, bound, phase, value(phase), Source::Keyboard, 0, pass);
            }
        }
        self.keys = keys;
    }

    /// 0x47a4a0. A click reaches only the hooks of player 1, also when the pass is over for keys and pads (0x47aff0 does not ask). It does not
    /// touch the idle clock.
    fn poll_mouse(&mut self, devices: &Devices, pass: &mut Pass) {
        for _ in devices.clicks.iter().filter(|c| **c) {
            self.any_press(0, 1.0, Source::Mouse, pass);
        }
    }

    /// 0x478800.
    fn poll_pads(&mut self, devices: &Devices, profile: Option<&Profile>, drives: bool, pass: &mut Pass) {
        for player in 0..2 {
            let slot = &self.slots[player];
            let Some(info) = slot.info.as_ref().filter(|_| slot.attached) else {
                continue;
            };
            let (ranges, port) = (info.ranges, info.port);
            let Some(state) = self.read(player, devices, drives) else {
                // the pads behind one that cannot be read are not polled either
                return;
            };
            let last = self.slots[player].last;
            let source = match port {
                Port::XInput(_) => Source::XInput,
                Port::Joystick(_) if profile.is_some_and(|p| p.controller[player] == 3) => Source::Wheel,
                Port::Joystick(_) => Source::Pad,
            };
            for axis in 0..AXES {
                if state.axes[axis] != last.axes[axis] {
                    self.idle = 0.0;
                }
                let v = axis_value(axis, state.axes[axis], ranges[axis]);
                let captured = Captured {
                    device: 2,
                    control: axis as i32,
                    key: 0,
                    value: v,
                };
                if self.capture(player, Phase::Axis, captured, pass) {
                    continue;
                }
                let bound = self.bindings[player].axes[axis];
                self.dispatch(player, bound, Phase::Axis, v, source, axis as u8, pass);
            }
            if state.pov != last.pov {
                let angle = Real::int(state.pov).s();
                let captured = Captured {
                    device: 2,
                    control: POV,
                    key: 0,
                    value: angle,
                };
                if !self.capture(player, Phase::Pressed, captured, pass) {
                    let bound = self.bindings[player].pov;
                    self.dispatch(player, bound, Phase::Pressed, angle, source, 0, pass);
                }
            }
            for button in 0..128 {
                let (now, before) = (state.buttons >> button & 1 != 0, last.buttons >> button & 1 != 0);
                let phase = phase(now, before);
                if now != before {
                    self.idle = 0.0;
                }
                let captured = Captured {
                    device: 2,
                    control: BUTTON,
                    key: button,
                    value: value(phase),
                };
                if !self.capture(player, phase, captured, pass) {
                    let bound = self.bindings[player].buttons[button as usize];
                    self.dispatch(player, bound, phase, value(phase), source, 0, pass);
                }
            }
            self.slots[player].last = state;
        }
    }

    /// The DirectInput state of the device in a place. An XInput pad can always be read: it is at rest when it is not there.
    fn read(&mut self, slot: usize, devices: &Devices, drives: bool) -> Option<JoyState> {
        let slot = &self.slots[slot];
        match slot.info.as_ref()?.port {
            Port::XInput(n) => {
                let pad = devices.xinput[usize::from(n)].filter(|_| devices.focused && (n != 0 || drives));
                Some(pad.map_or(xinput::REST, |pad| {
                    xinput::joystick(&pad, devices.race, devices.now_ms, &mut self.repeat[usize::from(n)])
                }))
            }
            Port::Joystick(i) => {
                let mut state = (*devices.joysticks.get(usize::from(i))?).filter(|_| devices.focused)?;
                if self.calibrating.is_none() {
                    calibration::apply(&mut state, &slot.calibration, &slot.info.as_ref()?.ranges);
                }
                Some(state)
            }
        }
    }

    /// The hooks that see an event before the bindings (0x47aa70). True: the bindings do not get it.
    fn capture(&mut self, player: usize, phase: Phase, c: Captured, pass: &mut Pass) -> bool {
        if pass.over {
            return true;
        }
        if phase == Phase::Pressed {
            let source = if c.device == 0 { Source::Keyboard } else { Source::Pad };
            self.any_press(player, c.value, source, pass);
        }
        let Some(capture) = self.capture.as_mut().filter(|c| c.player == player) else {
            return false;
        };
        self.capture_ran = true;
        // 0x4c9da0
        let caught = match phase {
            Phase::Pressed => true,
            Phase::Axis => {
                let first = *capture.first[c.control as usize].get_or_insert(c.value);
                r(first) - 0.1f32 > r(c.value) || r(first) + 0.1f32 < r(c.value)
            }
            _ => false,
        };
        if caught {
            self.captured = Some(c);
            // the player is told to the menu only after its bindings are back (0x4c9e73, 0x4c9e7a): those of player 1 after the first control
            // of a visit, those of the page's player after all others
            self.set_context(Context::Menu(self.menu_player), None);
            self.menu_player = player as u8;
        }
        caught
    }

    /// 0x499db0, which takes its own hook away, and 0x51cb60.
    fn any_press(&mut self, player: usize, value: f32, source: Source, pass: &mut Pass) {
        let action = match self.context {
            Context::Demo if player == 0 && std::mem::take(&mut self.demo) => Action::EndDemo,
            Context::Splash => Action::SkipMovie,
            _ => return,
        };
        pass.push(player, action, Phase::Pressed, value, source, 0);
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch(
        &mut self,
        player: usize,
        bound: Option<Bound>,
        phase: Phase,
        v: f32,
        source: Source,
        control: u8,
        pass: &mut Pass,
    ) {
        let Some(bound) = bound.filter(|b| b.has(phase)) else {
            return;
        };
        pass.push(player, bound.action, phase, v, source, control);
        match (bound.action, self.context) {
            // 0x49ff80 takes its keys away at once, too: a pad that is polled behind the end of C is the menu's again
            (Action::Back, Context::CarPage | Context::TrackPage) | (Action::Cheat, Context::CheatCode) => {
                self.set_context(Context::Menu(0), None);
            }
            (Action::Back | Action::Select, _) => pass.over = true,
            _ => {}
        }
    }

    /// 0x4797f0: the calibration page opens for a player: the pads give no events any more.
    pub fn begin_calibration(&mut self, player: usize) {
        self.calibrating = Some(player);
    }

    /// 0x4a8eb0, once per pass while the page is open: the raw values of the six axes. Returns the places of the sliders.
    pub fn calibrate(&mut self, profile: Option<&Profile>, travel: &mut [Travel; CALIBRATED]) -> [f32; CALIBRATED] {
        let Some(player) = self.calibrating else {
            return [0.5; CALIBRATED];
        };
        let drives = drives_with_xinput(profile);
        let devices = self.read.clone();
        let state = self.read(player, &devices, drives);
        std::array::from_fn(|i| travel[i].read(state.map(|s| s.axes[i])))
    }

    /// 0x479890, and 0x479a50 with YES: the page closes. The device keeps the calibration until the program ends. An XInput pad takes none.
    pub fn end_calibration(&mut self, travel: Option<&[Travel; CALIBRATED]>) {
        let Some(player) = self.calibrating.take() else { return };
        let slot = &mut self.slots[player];
        if let (Some(travel), Some(Port::Joystick(_))) = (travel, slot.info.as_ref().map(|i| i.port)) {
            slot.calibration = travel.map(|t| Some(t.into()));
        }
    }

    /// The calibration of the device in a player's place, axis by axis.
    pub fn calibration(&self, player: usize) -> &[Option<Calibration>; CALIBRATED] {
        &self.slots[player].calibration
    }

    /// 0x498510: switches the vibration and the wheel force of a player on or off. It has an effect only with force feedback on in the profile and
    /// a controller other than the keyboard, while the car is his.
    fn switch_feedback(&mut self, player: usize, on: bool, own: bool, profile: Option<&Profile>) {
        self.feedback_on[player] = on;
        let on = on && own && profile.is_some_and(|p| p.force_feedback[player] != 0 && p.controller[player] != 1);
        let slot = &mut self.slots[player];
        slot.force(0.0);
        let works = slot.info.as_ref().is_some_and(|i| i.force_feedback);
        slot.motor.switch(works, on);
    }

    /// Once per pass behind [`Input::poll`], before the ticks: the vibration events (`world.output.rumble`) of the ticks before and of
    /// `tyres::surface_rumble`, then the effects of this pass (0x497ed0). `race`: `None` when no race is loaded.
    ///
    /// As in the original the device is told only of changes. After a pause it therefore stays silent until the strength changes.
    pub fn feedback(&mut self, events: &[Rumble], race: Option<RaceFeedback>, profile: Option<&Profile>, dt: f32) {
        let on = race.is_some_and(|r| r.on);
        let own = race.map_or([false; 2], |r| r.own);
        for player in 0..2 {
            if on != self.race_on {
                self.switch_feedback(player, on, own[player], profile);
            } else if on && self.race_own[player] && !own[player] {
                self.switch_feedback(player, false, false, profile);
            }
        }
        (self.race_on, self.race_own) = (on, own);
        let Some(race) = race else {
            if std::mem::take(&mut self.in_race) {
                self.race_destroyed();
            }
            return;
        };
        self.in_race = true;
        for e in events {
            // 0x497db0; the pages never switch it off
            let off = |player: u8| profile.is_some_and(|p| p.vibration[usize::from(player)] == 0);
            if !matches!(e, Rumble::Start { player, .. } if off(*player)) {
                self.effects.event(e);
            }
        }
        if race.running {
            self.play(race.humans, dt);
        }
    }

    /// 0x497a50, when a race is taken down (0x49f8f0): no effect runs any more. [`Input::feedback`] without a race does it too; call this when
    /// RESTART or RETRY makes the next race in the same pass.
    pub fn race_destroyed(&mut self) {
        self.effects.reset();
    }

    /// 0x497ed0 behind the update of the surfaces.
    fn play(&mut self, humans: usize, dt: f32) {
        self.effects.step(dt);
        for player in 0..humans.min(2) {
            // 0x4984c0
            if !self.feedback_on[player] {
                self.slots[player].force(0.0);
            } else if let Some(strength) = self.effects.change(player) {
                self.slots[player].force(strength);
            }
        }
    }

    /// 0x479210: the force of a steering wheel after a model step (`world.output.wheel_forces`), in the order in which they came.
    pub fn wheel_force(&mut self, player: usize, force: f32, now_ms: u32) {
        if !self.slots[player].motor.on {
            return;
        }
        if let Some(mean) = self.wheel.add(player, force, now_ms) {
            self.slots[player].force(mean);
        }
    }

    /// What the motors of the devices do until the next call. `rumble`: both motors of an XInput pad, 0..=1. `wheel_force`: the constant force of
    /// another device along its first axis, not limited to -1..=1; vibration is a constant force there too.
    pub fn outputs(&self) -> impl Iterator<Item = (Port, Feedback)> + '_ {
        self.slots.iter().filter_map(|s| {
            let port = s.info.as_ref()?.port;
            let feedback = match port {
                Port::XInput(_) => Feedback {
                    rumble: f32::from(s.motor.level) / 65535.0,
                    wheel_force: 0.0,
                },
                Port::Joystick(_) => Feedback {
                    rumble: 0.0,
                    wheel_force: s.motor.magnitude as f32 / 10000.0,
                },
            };
            Some((port, feedback))
        })
    }
}

impl Pass {
    fn push(&mut self, player: usize, action: Action, phase: Phase, value: f32, source: Source, control: u8) {
        self.events.push(InputEvent {
            player: player as u8,
            action,
            phase,
            value,
            source,
            control,
        });
    }
}

/// P:3de0: player 1 drives with an XInput pad, as a pad. Until then pad 1 is a second keyboard, also when he has chosen it as a steering wheel.
fn drives_with_xinput(profile: Option<&Profile>) -> bool {
    profile.is_some_and(|p| p.controller[0] == 2 && xinput::is_xinput(&p.device[0]))
}

/// The event of a key or button.
fn phase(now: bool, before: bool) -> Phase {
    match (now, before) {
        (true, false) => Phase::Pressed,
        (false, true) => Phase::Released,
        (true, true) => Phase::Held,
        (false, false) => Phase::Idle,
    }
}

fn value(phase: Phase) -> f32 {
    if matches!(phase, Phase::Pressed | Phase::Held) {
        1.0
    } else {
        0.0
    }
}

/// Value of an axis, 0..=1 over its range. Y, Z, RZ and the sliders run the other way.
fn axis_value(axis: usize, raw: i32, (min, max): (i32, i32)) -> f32 {
    let low = Real::int(min);
    let part = (Real::int(raw) - low) / (Real::int(max) - low);
    if matches!(axis, 0 | 3 | 4) {
        part.s()
    } else {
        (Real::ONE - part.s()).s()
    }
}

#[cfg(test)]
mod tests;
