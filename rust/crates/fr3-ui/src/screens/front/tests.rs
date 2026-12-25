//! The pages of this group against the original's code (`scripts/reference/probes/ui-front_port.py`): after every key and every pass the
//! sounds, the end of the page with its values, the profile, everything drawn and every word of every object.

use super::store::store;
use crate::engine::tests::{common, drawn, fields, shifted};
use crate::engine::{Kind, Object, Tree};
use crate::{Context, FileResult, FlowView, Module, Outcome, Ui, Value};
use fr3_api::input::{Action, InputEvent, Phase, RawInput, Source};
use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::{Picture, Prim, Rect};
use fr3_base::mem::Image;
use fr3_career::Career;
use fr3_career::profile::Profile;
use fr3_input::{DeviceInfo, Devices, Input, JoyState, Port, XInputState};
use fr3_sim::World;
use fr3_sim::world::race::race_state;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The modules of this group and the pages of the save file.
const MODULES: [Module; 21] = [
    // the way to SAVE GAME
    Module::SingleplayerMode,
    Module::FileAutosave,
    Module::FileLoad,
    Module::FileLoadAtBootup,
    Module::FileSave,
    Module::Start,
    Module::DriverSelect,
    Module::DriverNameEntry,
    Module::DriverSettings,
    Module::OptionsGame,
    Module::GameFlow,
    Module::GameFlowMultiplayer,
    Module::Options,
    Module::OptionsAudio,
    Module::OptionsCredits,
    Module::OptionsDisplay,
    Module::OptionsControlsPlayer,
    Module::OptionsControlsType,
    Module::OptionsControlsButtonConfig,
    Module::OptionsControlsSteeringWheel,
    Module::OptionsControlsCalibration,
];

/// A field of a profile by its place in the original's memory.
fn field(p: &mut Profile, at: usize) -> Box<dyn FnMut(Option<u32>) -> u32 + '_> {
    fn int(v: &mut i32) -> Box<dyn FnMut(Option<u32>) -> u32 + '_> {
        Box::new(move |new| {
            if let Some(new) = new {
                *v = new as i32;
            }
            *v as u32
        })
    }
    fn real(v: &mut f32) -> Box<dyn FnMut(Option<u32>) -> u32 + '_> {
        Box::new(move |new| {
            if let Some(new) = new {
                *v = f32::from_bits(new);
            }
            v.to_bits()
        })
    }
    let i = at % 8 / 4;
    match at {
        0x000 => Box::new(move |new| {
            if let Some(new) = new {
                p.autosave = new != 0;
            }
            u32::from(p.autosave)
        }),
        0x088 => int(&mut p.level),
        0x08c..0x0a0 => int(&mut p.help_seen[(at - 0x8c) / 4]),
        0x0e0 => int(&mut p.automatic),
        0x0e8 => int(&mut p.track_map),
        0x0f4 => int(&mut p.units),
        0x100 => int(&mut p.audio_output),
        0x104..0x11c => real(&mut p.volumes[(at - 0x104) / 4]),
        0x168..0x170 => int(&mut p.vibration[i]),
        0x170..0x178 => int(&mut p.force_feedback[i]),
        0x178..0x180 => int(&mut p.pressure_buttons[i]),
        0x180..0x188 => real(&mut p.stick_dead_zone[i]),
        0x188..0x190 => real(&mut p.stick_linearity[i]),
        0x190..0x198 => real(&mut p.wheel_dead_zone[i]),
        0x198..0x1a0 => real(&mut p.feedback_strength[i]),
        0x1a0..0x1a8 => real(&mut p.wheel_linearity[i]),
        0x1ac..0x1b4 => int(&mut p.controller[(at - 0x1ac) / 4]),
        0x1b4..0x1bc => int(&mut p.mapping[(at - 0x1b4) / 4]),
        0x1bc..0x1dc => {
            let (player, word) = ((at - 0x1bc) / 16, (at - 0x1bc) % 16 / 4);
            let place = &mut p.device[player][word * 4..][..4];
            Box::new(move |new| {
                if let Some(new) = new {
                    place.copy_from_slice(&new.to_le_bytes());
                }
                u32::from_le_bytes(place.try_into().unwrap())
            })
        }
        _ => panic!("{at:x}"),
    }
}

/// Fields that the probe writes down, first and number.
const FIELDS: [(usize, usize); 8] = [
    (0x000, 1),
    (0x088, 1),
    (0x0e0, 1),
    (0x0e8, 1),
    (0x0f4, 1),
    (0x100, 7),
    (0x168, 16),
    (0x1ac, 12),
];

/// Any race: only its state and its number of humans matter here.
fn race() -> World {
    let file = include_bytes!("../../../../fr3-sim/tests/data/japbf_racing.bin");
    World::load(&Image::state(file, "start").unwrap()).unwrap()
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap()
}

fn guid(s: &str) -> [u8; 16] {
    std::array::from_fn(|i| u8::from_str_radix(&s[2 * i..][..2], 16).unwrap())
}

struct Player {
    ui: Ui,
    career: Career,
    input: Input,
    devices: Vec<DeviceInfo>,
    flow: FlowView,
    race: Option<World>,
    window: [u32; 2],
    raw: [i32; 6],
    sounds: Vec<SoundEvent>,
    seen: BTreeMap<u32, BTreeMap<String, String>>,
    ended: bool,
    module: Module,
    /// The steps are readings of the devices, not actions (`ui-front_keys.py`).
    from_devices: bool,
    now_ms: u32,
    /// Lines with the calibration that the original sent to its device; the port has it when the page is gone.
    calibration: Vec<String>,
}

impl Player {
    fn new(window: [u32; 2], career: Career, input: &Input) -> Self {
        let mut input = input.clone();
        input.set_devices(Vec::new());
        Self {
            ui: Ui::new(common::files()),
            career,
            input,
            devices: Vec::new(),
            flow: FlowView::default(),
            race: None,
            window,
            raw: [32767; 6],
            sounds: Vec::new(),
            seen: BTreeMap::new(),
            ended: false,
            module: Module::Start,
            from_devices: false,
            now_ms: 1000,
            calibration: Vec::new(),
        }
    }

    fn run<T>(&mut self, dt: f32, f: impl FnOnce(&mut Ui, &mut Context) -> T) -> T {
        let mut cx = Context {
            career: &mut self.career,
            world: self.race.as_ref(),
            flow: &self.flow,
            input: &mut self.input,
            window: self.window,
            dt,
        };
        f(&mut self.ui, &mut cx)
    }

    fn profile(&mut self) -> Vec<String> {
        let current = self.career.current;
        let mut out = vec![format!(
            "profile {} changed {} player {}",
            current.map_or(-1, |i| i as i32),
            i32::from(self.career.changed),
            self.flow.controls_player
        )];
        for (i, p) in self.career.profiles.iter_mut().enumerate() {
            if !p.is_used() && current != Some(i) {
                continue;
            }
            let words = FIELDS.iter().flat_map(|&(at, n)| (0..n).map(move |i| at + 4 * i));
            let places: Vec<usize> = words.collect();
            let words: Vec<String> = (places.into_iter())
                .map(|at| {
                    if matches!(at, 0x1a8) {
                        return "00000000".into();
                    }
                    format!("{:08x}", field(p, at)(None))
                })
                .collect();
            let name = |t: String| common::repr(Some(&t));
            out.push(format!(
                "slot {i} {} {} {}",
                name(p.name.to_string()),
                name(p.high_score_name.to_string()),
                words.join(" ")
            ));
        }
        out
    }

    /// All devices at rest but for the axes of all pads.
    fn pads(&self, axes: [i32; 6]) -> Devices {
        let state = JoyState {
            axes: std::array::from_fn(|i| axes.get(i).copied().unwrap_or(32767)),
            pov: -1,
            buttons: 0,
        };
        Devices {
            joysticks: vec![Some(state); self.devices.len()],
            ..Devices::default()
        }
    }

    fn idle(&self) -> Devices {
        self.pads([32767; 6])
    }

    fn step(&mut self, op: &str, look: bool) -> Vec<String> {
        let (name, rest) = op.split_once(' ').unwrap_or((op, ""));
        let f: Vec<&str> = rest.split(' ').collect();
        let int = |i: usize| f[i].parse::<i32>().unwrap();
        let before = self.profile();
        let mut outcome = Outcome::Open;
        self.sounds.clear();
        self.ui.list.prims.clear();
        match name {
            "open" => {
                let module = MODULES.into_iter().find(|m| *m as i32 == int(0)).unwrap();
                self.module = module;
                self.ended = false;
                if !self.from_devices {
                    // the pads were read all the time
                    self.input.poll(&self.idle(), None, 0.0);
                }
                self.seen.clear();
                self.run(0.0, |ui, cx| ui.open(module, cx, false));
                let sent = std::mem::take(&mut self.calibration);
                if !sent.is_empty() {
                    let ends = self.input.calibration(self.flow.controls_player);
                    let have = ends.iter().flatten().enumerate();
                    let have = have.map(|(i, c)| format!("calibration {} {} {} {}", 4 * i, c.min, c.center, c.max));
                    assert_eq!(have.collect::<Vec<_>>(), sent);
                }
            }
            "key" => {
                let action = match f[0] {
                    "up" => Action::Up,
                    "down" => Action::Down,
                    "left" => Action::Left,
                    "right" => Action::Right,
                    "select" => Action::Select,
                    "back" => Action::Back,
                    "c" => Action::Cheat,
                    other => panic!("{other}"),
                };
                let event = InputEvent {
                    action,
                    phase: match int(1) {
                        1 => Phase::Pressed,
                        2 => Phase::Released,
                        _ => Phase::Held,
                    },
                    player: 0,
                    value: 1.0,
                    source: Source::Keyboard,
                    control: 0,
                };
                if !self.ended && !self.input_waits() {
                    self.run(f32::from_bits(hex(f[2])), |ui, cx| ui.input(&[event], &[], cx));
                    outcome = self.ui.outcome();
                }
            }
            "poll" => {
                let devices = self.read(&f);
                let dt = f32::from_bits(hex(f[0]));
                let events = self.input.poll(&devices, self.career.profile(), dt);
                self.run(dt, |ui, cx| ui.input(&events, &[], cx));
                outcome = self.ui.outcome();
            }
            "char" if !self.ended || self.from_devices => {
                let c = char::from_u32(int(0) as u32).unwrap();
                self.run(0.0, |ui, cx| ui.input(&[], &[RawInput::Char(c)], cx));
                outcome = self.ui.outcome();
            }
            "char" => {}
            "control" => {
                if self.input_waits() {
                    self.control(int(0), int(1), int(2), f[3].parse().unwrap());
                }
            }
            "pass" => {
                if self.module == Module::OptionsControlsCalibration && !self.from_devices {
                    let devices = self.pads(self.raw);
                    self.input.poll(&devices, self.career.profile(), 0.0);
                }
                let mut sounds = std::mem::take(&mut self.sounds);
                outcome = self.run(f32::from_bits(hex(f[0])), |ui, cx| ui.frame(cx, &mut sounds));
                self.sounds = sounds;
            }
            "poke" => {
                let p = &mut self.career.profiles[int(0) as usize];
                for (i, v) in f[2..].iter().enumerate() {
                    field(p, hex(f[1]) as usize + 4 * i)(Some(hex(v)));
                }
                // a device in the profile is the one that the player has
                let present = |g: &[u8; 16]| self.devices.iter().any(|d| d.guid == *g);
                for (player, guid) in p.device.iter().enumerate() {
                    if present(guid) && !self.from_devices {
                        self.input.attach(player, Some(guid));
                    }
                }
            }
            "name" => {
                let (slot, name) = rest.split_once(' ').unwrap_or((rest, ""));
                let p = &mut self.career.profiles[slot.parse::<usize>().unwrap()];
                p.name.set(name);
                p.high_score_name.set(name);
            }
            "current" => self.career.current = usize::try_from(int(0)).ok(),
            "race" => {
                self.race = (int(0) != 0).then(|| {
                    let mut w = race();
                    w.flow.race_state = race_state::RACING;
                    w.flow.race.humans = int(1);
                    w
                });
            }
            "player" => self.flow.controls_player = int(0) as usize,
            "device" => {
                let n = self.devices.len() as u8;
                let port = match n {
                    0 if self.from_devices => Port::XInput(0),
                    _ => Port::Joystick(n),
                };
                self.devices.push(DeviceInfo {
                    port,
                    guid: guid(f[0]),
                    product: guid(f[1]),
                    name: f[4..].join(" "),
                    wheel: int(2) != 0,
                    force_feedback: int(3) != 0,
                    ranges: [(0, 0xffff); 8],
                });
                self.input.set_devices(self.devices.clone());
            }
            "file" => {
                // its clocks go on from the last time, which began at the start of the game, by a frame time that the game
                // measures while it opens the page: the recording tells how far they are
                let page = self.ui.loaded.iter_mut().find(|l| l.file == "UI/FILE.UI");
                let tree = &mut page.expect("open").tree;
                for o in tree.below(tree.root()) {
                    // the SCREEN itself has no position that moves
                    let from = usize::from(o == tree.root());
                    for clock in &mut tree[o].clocks[from..] {
                        clock.elapsed = f32::from_bits(hex(f[0]));
                    }
                }
                let mut sounds = Vec::new();
                self.run(0.0, |ui, cx| ui.frame(cx, &mut sounds));
                assert!(self.ui.take_file_action().is_some());
                let result = if f.contains(&"failed") {
                    FileResult::Failed
                } else {
                    FileResult::Done
                };
                self.run(0.0, |ui, cx| ui.file_done(result, cx));
                outcome = self.ui.outcome();
            }
            "ring" => {
                let page = self.ui.loaded.iter_mut().find(|l| l.file == "UI/DRSEL.UI");
                let tree = &mut page.expect("opened before").tree;
                let o = tree.below(tree.root())[int(0) as usize];
                tree.set_colour(o, hex(f[1]));
                for (i, clock) in tree[o].clocks.iter_mut().enumerate() {
                    (clock.t, clock.elapsed) = (f32::from_bits(hex(f[2 + i])), f32::from_bits(hex(f[6 + i])));
                }
            }
            "raw" => self.raw = std::array::from_fn(int),
            other => panic!("{other}"),
        }
        self.log(name, outcome, before, look)
    }

    /// Writes what the page drew last in the lines that `fr3-render/tests/render-effects-2d_screens.rs` draws, into the directory
    /// `FR3_UI_LISTS`: for the pictures of the running game (`ui-front_walk.py`).
    fn write_list(&self, name: &str) {
        let Some(dir) = std::env::var_os("FR3_UI_LISTS") else {
            return;
        };
        let numbers = |v: &[f32]| v.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>().join(" ");
        let mut out = vec![format!("size {} {} menu", self.window[0], self.window[1])];
        for (_, p) in &self.ui.list.prims {
            out.push(match p {
                Prim::Clip(clip) => {
                    let [x1, y1] = self.window.map(|v| v as f32);
                    let c = clip.unwrap_or(Rect {
                        x0: 0.0,
                        y0: 0.0,
                        x1,
                        y1,
                    });
                    format!("clip {}", numbers(&[c.x0, c.y0, c.x1, c.y1]))
                }
                Prim::Fill { rect: c, colour } => {
                    format!("fill {colour:08x} {}", numbers(&[c.x0, c.y0, c.x1, c.y1]))
                }
                Prim::Picture {
                    picture: Picture::Pcg(dir, entry),
                    corners,
                    colour,
                    ..
                } => {
                    let corners: Vec<f32> = corners.iter().flat_map(|c| [c.x, c.y]).collect();
                    format!("picture {dir} {entry} {colour:08x} {}", numbers(&corners))
                }
                Prim::Text {
                    text,
                    x,
                    y,
                    font,
                    style,
                    colour,
                    scale,
                    about,
                } => {
                    if text.is_empty() {
                        continue;
                    }
                    let units: String = text.encode_utf16().map(|u| format!("{u:04x}")).collect();
                    let n = numbers(&[*x, *y, *scale, about[0], about[1]]);
                    format!("text {font} {style} {colour:08x} {n} {units}")
                }
                other => panic!("{other:?}"),
            });
        }
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.list")), out.join("\n")).unwrap();
    }

    /// What the devices give in a step `poll`: time, milliseconds, focus of the window, keys that are down, and each pad.
    fn read(&mut self, f: &[&str]) -> Devices {
        self.now_ms += f[1].parse::<u32>().unwrap();
        let mut now = Devices {
            focused: f[2] == "1",
            race: self.race.is_some(),
            now_ms: self.now_ms,
            joysticks: vec![None; self.devices.len()],
            ..Devices::default()
        };
        for key in f[3].split(',').filter(|k| *k != "-") {
            now.keys[hex(key) as usize] = true;
        }
        for (i, state) in f[4..].iter().enumerate().filter(|s| *s.1 != "-") {
            if i == 0 {
                let b: Vec<u8> = (0..12).map(|k| hex(&state[2 * k..][..2]) as u8).collect();
                let stick = |k: usize| i16::from_le_bytes([b[k], b[k + 1]]);
                now.xinput[0] = Some(XInputState {
                    buttons: u16::from_le_bytes([b[0], b[1]]),
                    triggers: [b[2], b[3]],
                    sticks: [4, 6, 8, 10].map(stick),
                });
                continue;
            }
            let v: Vec<&str> = state.split(',').collect();
            now.joysticks[i] = Some(JoyState {
                axes: std::array::from_fn(|k| v[k].parse().unwrap()),
                pov: v[8].parse().unwrap(),
                buttons: u128::from_str_radix(v[9], 16).unwrap(),
            });
        }
        now
    }

    /// The mapping page waits for a control.
    fn input_waits(&self) -> bool {
        let Some(&top) = self.ui.stack.last() else { return false };
        let tree = &self.ui.loaded[top].tree;
        // the only box without a button
        let button = |o: &Object| tree[*o].id.as_deref() == Some("MSGBX_BUTTON_OBJECT") && tree[*o].drawable;
        self.ui.ctl.message.is_open() && !tree.objects().any(|o| button(&o))
    }

    /// Lets the input system catch a control as the running game would.
    fn control(&mut self, device: i32, control: i32, key: i32, value: f32) {
        let player = self.flow.controls_player;
        let place = self
            .devices
            .iter()
            .position(|d| self.input.device(player).is_some_and(|have| have.guid == d.guid));
        let mut now = self.idle();
        let profile = self.career.profile().cloned();
        self.input.poll(&now, profile.as_ref(), 0.0);
        if device == 0 {
            now.keys[key as usize] = true;
        } else {
            let state = now.joysticks[place.expect("a device")].as_mut().unwrap();
            match control {
                0..=7 => {
                    let falls = !matches!(control, 0 | 3 | 4);
                    state.axes[control as usize] = if (value == 1.0) != falls { 65535 } else { 0 };
                }
                8 => state.pov = value as i32,
                _ => state.buttons = 1 << key,
            }
        }
        self.input.poll(&now, profile.as_ref(), 0.0);
        self.run(0.0, |ui, cx| ui.input(&[], &[], cx));
        // everything is let go
        self.input.poll(&self.idle(), profile.as_ref(), 0.0);
    }

    fn log(&mut self, name: &str, outcome: Outcome, before: Vec<String>, look: bool) -> Vec<String> {
        let mut out = Vec::new();
        let mut sounds = std::mem::take(&mut self.sounds);
        sounds.append(&mut self.ui.sounds);
        for s in sounds {
            out.push(match s {
                SoundEvent::Ui(s) => format!("sound {}", s as i32),
                SoundEvent::Speech { line, .. } => format!("speech {}", line.0),
                SoundEvent::EffectsVolume(v) => format!("effects {:08x}", v.to_bits()),
                SoundEvent::MenuMusicVolume(v) => format!("menu music {:08x}", v.to_bits()),
                SoundEvent::ProfileVolumes { .. } => "volumes".into(),
                other => format!("sound {other:?}"),
            });
        }
        match outcome {
            Outcome::Open => {}
            Outcome::Quit => out.push("quit".into()),
            Outcome::Back => {
                self.ended = true;
                out.push("ended back".into());
            }
            Outcome::Done(values) => {
                self.ended = true;
                let show = |v: &Value| match v.kind {
                    0x17 => format!("{}=t{}", v.kind, v.text),
                    0x38 | 0x3a | 0x3b | 0x3e | 0xd | 0xe | 0xa => format!("{}=r{:08x}", v.kind, v.real.to_bits()),
                    _ => format!("{}=i{}", v.kind, v.number),
                };
                let shown: Vec<_> = values.iter().map(show).collect();
                out.push(format!("ended done {}", shown.join("|")));
                // what the gameflow does itself: the choice of the driver
                if let Some(slot) = values.iter().find(|v| v.kind == 0x19) {
                    self.career.current = Some(slot.number as usize);
                }
                for v in &values {
                    match v.kind {
                        0x1b => self.flow.flow = v.number,
                        0x1a => self.flow.single_type = v.number,
                        _ => {}
                    }
                }
                let player = &mut self.flow.controls_player;
                store(self.module, &values, &mut self.career, &mut self.input, player);
            }
        }
        if let Some(&top) = self.ui.stack.last() {
            let assets = self.ui.loaded[top].tree.assets.clone();
            let window = self.window.map(|v| v as i32);
            drawn(&self.ui, &assets, &mut out, window);
        }
        let after = self.profile();
        if after != before {
            out.extend(after);
        }
        let quiet = matches!(
            name,
            "poke" | "name" | "current" | "race" | "device" | "raw" | "player" | "ring"
        );
        if look && !quiet {
            out.extend(self.changes());
        }
        out
    }

    fn changes(&mut self) -> Vec<String> {
        let top = *self.ui.stack.last().unwrap();
        let tree: &Tree = &self.ui.loaded[top].tree;
        let order = tree.below(tree.root());
        let numbers: BTreeMap<u32, usize> = order.iter().enumerate().map(|(i, o)| (o.0, i)).collect();
        let number = |o: Object| numbers.get(&o.0).map_or("?".into(), usize::to_string);
        let mut now = BTreeMap::new();
        for &o in &order {
            let mut words = fields(tree, o, &tree.assets, &number);
            if tree[o].kind == Kind::Screen {
                words.remove("100");
            }
            now.insert(numbers[&o.0] as u32, words);
        }
        let mut out = Vec::new();
        let none = BTreeMap::new();
        for (o, w) in &now {
            let old = self.seen.get(o).unwrap_or(&none);
            if w == old {
                continue;
            }
            let new = w.iter().filter(|(k, v)| old.get(*k) != Some(v));
            let mut new: Vec<_> = new.map(|(k, v)| format!("{k}={v}")).collect();
            new.sort();
            let mut gone: Vec<_> = old
                .keys()
                .filter(|k| !w.contains_key(*k))
                .map(|k| format!("-{k}"))
                .collect();
            gone.sort();
            new.extend(gone);
            out.push(format!("~ #{o} {}", new.join(" ")));
        }
        self.seen = now;
        out
    }
}

/// The order counts among the sounds and among the primitives.
fn group(l: &str) -> usize {
    let groups: [&[&str]; 4] = [
        &["sound ", "speech ", "effects ", "menu music ", "volumes"],
        &["ended ", "quit", "profile ", "slot "],
        &["fill ", "picture ", "text "],
        &["~ "],
    ];
    let of = |g: &&[&str]| g.iter().any(|p| l.starts_with(p));
    groups.iter().position(of).map_or(0, |i| i + 1)
}

/// One sequence, up to its first difference: steps and lines compared, and whether all were equal.
fn play_one(golden: &[&str], live: bool, career: Career, input: &Input) -> (usize, usize, bool) {
    let mut lines = golden[1..].iter().copied().peekable();
    let (title, size) = golden[0].strip_prefix("= ").unwrap().split_once(" | ").unwrap();
    let size: Vec<u32> = size.split(' ').map(|v| v.parse().unwrap()).collect();
    let mut p = Player::new([size[0], size[1]], career, input);
    p.from_devices = title.starts_with("keys");
    let (mut steps, mut compared) = (0, 0);
    while let Some(op) = lines.next() {
        if let Some(name) = op.strip_prefix("> shot ") {
            p.write_list(name);
            continue;
        }
        let mut original = Vec::new();
        while let Some(l) = lines.next_if(|l| !l.starts_with("> ")) {
            original.push(shifted(l));
        }
        p.calibration
            .extend(original.extract_if(.., |l| l.starts_with("calibration ")));
        let unseen = live && original.is_empty();
        let mut ours = p.step(&op[2..], !unseen);
        if live {
            ours.retain(|l| l.starts_with("~ "));
            if unseen || p.module == Module::GameFlow {
                // the page was open while the game started
                continue;
            }
        }
        ours.sort_by_key(|l| group(l));
        original.sort_by_key(|l| group(l));
        steps += 1;
        compared += original.len();
        if ours != original {
            println!("{title} {size:?}, step {steps}: {op}");
            let only = |who: &str, a: &[String], b: &[String]| {
                let different = a.iter().filter(|l| !b.contains(l)).take(6);
                different.for_each(|l| println!("  {who} {}", l.chars().take(600).collect::<String>()));
            };
            only("port    ", &ours, &original);
            only("original", &original, &ours);
            // one difference leads to others
            return (steps, compared, false);
        }
    }
    (steps, compared, true)
}

/// `live`: made by the running game, which only writes the objects. The last pass of a page is not written.
fn play(golden: &str, live: bool) -> (usize, usize) {
    let career = Career::new(&common::game, 0).unwrap();
    let input = Input::new(&*common::files()).unwrap();
    let lines: Vec<&str> = golden.lines().collect();
    let sequences: Vec<&[&str]> = lines.chunk_by(|_, next| !next.starts_with("= ")).collect();
    let next = AtomicUsize::new(0);
    let results: Vec<_> = std::thread::scope(|scope| {
        let work = || {
            let mut results = Vec::new();
            while let Some(s) = sequences.get(next.fetch_add(1, Ordering::Relaxed)) {
                results.push(play_one(s, live, career.clone(), &input));
            }
            results
        };
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(results.len(), sequences.len());
    let steps = results.iter().map(|r| r.0).sum();
    let compared = results.iter().map(|r| r.1).sum();
    let bad = results.iter().filter(|r| !r.2).count();
    println!("{steps} steps, {compared} lines, {bad} sequences with differences");
    assert_eq!(bad, 0, "sequences with differences");
    (steps, compared)
}

/// Every page with every key.
#[test]
fn pages_like_the_original() {
    let (steps, lines) = play(&common::data("ui-front_pages.bin"), false);
    assert!(steps > 1000 && lines > 30_000, "{steps} {lines}");
}

/// Random keys and pads from the readings of the devices to the picture, poll and bindings included (`ui-front_keys.py`).
#[test]
fn devices_like_the_original() {
    let (steps, lines) = play(&common::data("ui-front_keys.bin"), false);
    assert!(steps > 1000 && lines > 10_000, "{steps} {lines}");
}

/// Longer runs of the probes, which are not kept: `FR3_UI_FRONT` names their files.
#[test]
fn further_runs() {
    for file in std::env::var("FR3_UI_FRONT").unwrap_or_default().split_whitespace() {
        play(&std::fs::read_to_string(file).unwrap(), file.contains("live"));
    }
}

/// Walks through all pages with random keys, profiles and devices.
#[test]
fn walks_like_the_original() {
    let (steps, lines) = play(&common::data("ui-front_random.bin"), false);
    assert!(steps > 1000 && lines > 30_000, "{steps} {lines}");
}

/// The running game, page after page as its gameflow leads, the pages of the save file included (`ui-front_walk.py`).
#[test]
fn pages_like_the_running_original() {
    let (steps, lines) = play(&common::data("ui-front_live.bin"), true);
    assert!(steps > 500 && lines > 10_000, "{steps} {lines}");
}
