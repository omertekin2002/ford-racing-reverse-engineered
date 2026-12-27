//! Against the original's own code: `scripts/reference/probes/input_vectors.py` runs its polls, its rebinding, its player of effects and its device
//! calls, with the plugin's XInput device, on random devices, profiles and passes. Larger runs of the same kind can be read from the folder named by
//! `INPUT_VECTORS`.

use super::*;
use crate::rebind::{conflicts, find_set, store};
use fr3_career::profile::Binding;
use fr3_vfs::{DirVfs, Vfs};
use std::fmt::Write;

fn data(name: &str) -> String {
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data").to_string();
    let folder = std::env::var("INPUT_VECTORS").unwrap_or(own);
    std::fs::read_to_string(format!("{folder}/input_{name}.txt")).expect("the vectors")
}

fn input() -> Input {
    let game = DirVfs::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game")).expect("the game's files");
    Input::new(&|path| game.read_unpacked(path).ok()).expect("PC.DAT")
}

/// A profile whose input settings are those after a reset.
fn profile() -> Profile {
    let game = DirVfs::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game")).expect("the game's files");
    let content = fr3_career::content::Content::load(&|path| game.read_unpacked(path).ok(), 0).expect("content");
    Profile::new(&content)
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn guid(s: &str) -> Guid {
    hex(s).try_into().unwrap()
}

fn num<T: std::str::FromStr>(s: &str) -> T {
    s.parse().unwrap_or_else(|_| panic!("number {s}"))
}

fn float(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

/// `x0 guid product type feedback min max ...`; joysticks are numbered in their order.
fn device(w: &[&str], joysticks: &mut u8) -> DeviceInfo {
    let port = match w[0].strip_prefix('x') {
        Some(n) => Port::XInput(num(n)),
        None => {
            *joysticks += 1;
            Port::Joystick(*joysticks - 1)
        }
    };
    let info = DeviceInfo {
        port,
        guid: guid(w[1]),
        product: guid(w[2]),
        name: match port {
            Port::XInput(n) => format!("XInput Controller {}", n + 1),
            Port::Joystick(_) => String::new(),
        },
        wheel: w[3] == "3",
        force_feedback: w[4] == "1",
        ranges: std::array::from_fn(|i| (num(w[5 + 2 * i]), num(w[6 + 2 * i]))),
    };
    if let Port::XInput(n) = port {
        assert_eq!(info, DeviceInfo::xinput(n));
    }
    info
}

fn context(name: &str) -> Context {
    match name {
        "race1" => Context::Race { humans: 1 },
        "race2" => Context::Race { humans: 2 },
        "menu0" => Context::Menu(0),
        "menu1" => Context::Menu(1),
        "car" => Context::CarPage,
        "track" => Context::TrackPage,
        "intro" => Context::Intro,
        "replay" => Context::Replay,
        "movie" => Context::Movie,
        "cheat" => Context::CheatCode,
        "none" => Context::None,
        "demo" => Context::Demo,
        "splash" => Context::Splash,
        "title" => Context::Title,
        "carcup" => Context::Menu(0),
        _ => panic!("{name}"),
    }
}

/// The original's handler for an event.
fn handler(e: &InputEvent, page_back: bool, cheat: bool) -> &'static str {
    use Action::*;
    use Phase::*;
    match (e.action, e.phase) {
        (Accelerator | Brake, Axis) => "pedal",
        (Accelerator, Held) => "accelerate_on",
        (Accelerator, Idle) => "accelerate_off",
        (Brake, Held) => "brake_on",
        (Brake, Idle) => "brake_off",
        (ChangeView | ReplayView, _) => "view",
        (GearDown, Pressed) => "down_on",
        (GearDown, _) => "down_off",
        (GearUp, Pressed) => "up_on",
        (GearUp, _) => "up_off",
        (Handbrake, Held) => "handbrake_on",
        (Handbrake, _) => "handbrake_off",
        (LookBehind, _) => "look",
        (SteerLeft | SteerRight, Axis) => "steer",
        (SteerLeft, Held) => "left_on",
        (SteerLeft, _) => "left_off",
        (SteerRight, Held) => "right_on",
        (SteerRight, _) => "right_off",
        (Boost, Pressed) => "boost_on",
        (Boost, Held) => "boost_held",
        (Boost, _) => "boost_off",
        (Up | Down | Left | Right, Pressed) if cheat => "cheat_key",
        (Up | Down | Left | Right, Held) if cheat => "cheat_key_held",
        (Up, _) => "menu_up",
        (Down, _) => "menu_down",
        (Left, _) => "menu_left",
        (Right, _) => "menu_right",
        (Back, _) if page_back => "page_back",
        (Back, _) => "back",
        (Select, _) => "select",
        (Cheat, Pressed) => "cheat_on",
        (Cheat, _) => "cheat_off",
        (Pause, _) => "pause",
        (Pov, _) => "pov",
        (DebugBorder, _) => "border",
        (SkipIntro, _) => "skip",
        (SkipMovie, _) => "movie",
        (ReplayPlayer, _) => "replay_player",
        (EndDemo, _) => "any",
        (Accelerator | Brake | Exit, _) => "none",
    }
}

#[test]
fn passes() {
    assert!(run_passes("passes") > 4000);
}

/// The mapping page: Enter waits for a control of the player, which 0x4c9da0 catches.
#[test]
fn captures() {
    assert!(run_passes("capture") > 300);
}

fn run_passes(file: &str) -> usize {
    let text = data(file);
    let mut input = input();
    let mut p = profile();
    let mut devices = Vec::new();
    let mut joysticks = 0;
    let (mut passes, mut events, mut wrong) = (0, 0, Vec::new());
    let (mut page, mut name) = (None, "");
    for (n, line) in text.lines().enumerate().filter(|l| !l.1.starts_with('#')) {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w[0] {
            "case" => {
                input.repeat = Default::default();
                (devices, joysticks) = (Vec::new(), 0);
                p.bindings = Default::default();
            }
            "device" => devices.push(device(&w[1..], &mut joysticks)),
            "profile" => {
                input.set_devices(devices.clone());
                input.keys = [false; 256];
                input.focused = true;
                for i in 0..2 {
                    p.mapping[i] = num(w[1 + 3 * i]);
                    p.controller[i] = num(w[2 + 3 * i]);
                    p.device[i] = guid(w[3 + 3 * i]);
                }
            }
            "set" => {
                let set = &mut p.bindings[num::<usize>(w[1])].sets[num::<usize>(w[2])];
                set.controller = num(w[3]);
                set.device = guid(w[4]);
                for (b, text) in set.bindings.iter_mut().zip(&w[5..]) {
                    *b = binding(text);
                }
            }
            "attach" => {
                let g = (w[2] != "-").then(|| guid(w[2]));
                let done = input.attach(num(w[1]), g.as_ref());
                assert_eq!(u8::from(done).to_string(), w[3], "line {}", n + 1);
            }
            "check" => {
                let mut got = vec![u8::from(input.attach_profile(&mut p)).to_string()];
                let text = |g: &Guid| g.iter().map(|b| format!("{b:02x}")).collect::<String>();
                for i in 0..2 {
                    got.push(format!("{} {} {}", p.controller[i], p.mapping[i], text(&p.device[i])));
                }
                let slots = input.slots.iter();
                got.extend(slots.map(|s| format!("{}:{}", text(&s.guid()), u8::from(s.attached))));
                if got.join(" ") != line.split_once(" = ").unwrap().1 {
                    wrong.push(format!("line {}: {line}\n got {}", n + 1, got.join(" ")));
                }
            }
            "context" => {
                name = w[1];
                page = w[1].strip_prefix("map").map(num::<u8>);
                input.set_context(page.map_or_else(|| context(w[1]), Context::Menu), Some(&p));
            }
            "pass" => {
                let end = w.iter().position(|x| *x == "=").unwrap();
                let mut d = Devices {
                    now_ms: num(w[1]),
                    race: w[2] == "1",
                    focused: w[3] == "1",
                    clicks: [0, 1].map(|i| num::<u8>(w[4]) >> i & 1 != 0),
                    ..Devices::default()
                };
                if w[5] != "-" {
                    for k in hex(w[5]) {
                        d.keys[usize::from(k)] = true;
                    }
                }
                for (info, state) in devices.iter().zip(&w[6..end]) {
                    match info.port {
                        Port::XInput(i) => d.xinput[usize::from(i)] = (*state != "-").then(|| xinput_state(state)),
                        Port::Joystick(_) => d.joysticks.push((*state != "-").then(|| joystick(state))),
                    }
                }
                input.idle = 5.0;
                let mut page_back = matches!(input.context(), Context::CarPage | Context::TrackPage);
                let mut cheat = input.context() == Context::CheatCode;
                let got = input.poll(&d, Some(&p), 0.25);
                let accept = got.iter().any(|e| e.action == Action::Select);
                let got: Vec<String> = got
                    .iter()
                    // C is only pressed on a cup's car page
                    .filter(|e| name != "carcup" || (e.action, e.phase) != (Action::Cheat, Phase::Released))
                    .map(|e| {
                        let name = match name {
                            "splash" => "splash",
                            "title" => "title",
                            _ => handler(e, page_back, cheat),
                        };
                        page_back &= name != "page_back";
                        cheat &= name != "cheat_off";
                        let source = match e.source {
                            Source::Keyboard => 0,
                            Source::Mouse => 1,
                            _ => 2,
                        };
                        let axis = if e.phase == Phase::Axis { e.control } else { 0 };
                        format!(
                            "{name}:{}:{}:{source}:{axis}:{:08x}",
                            e.player,
                            e.phase as u8,
                            e.value.to_bits()
                        )
                    })
                    .collect();
                let mut stored = String::new();
                if let Some(c) = input.captured() {
                    stored = format!(
                        "store:{}:{}:{}:{}:{:08x}",
                        page.unwrap(),
                        c.device,
                        c.control,
                        c.key,
                        c.value.to_bits()
                    );
                }
                let mut want_stored = String::new();
                let want: Vec<String> = w[end + 1..w.len() - 1]
                    .iter()
                    .filter_map(|x| {
                        let f: Vec<&str> = x.split(':').collect();
                        if f[0] == "store" {
                            want_stored = [f[0], f[1], f[3], f[4], f[5], f[6]].join(":");
                            return None;
                        }
                        let axis = if f[2] == "0" { f[4] } else { "0" };
                        Some([f[0], f[1], f[2], f[3], axis, f[6]].join(":"))
                    })
                    .collect();
                passes += 1;
                events += want.len();
                if let Some(p) = page.filter(|_| accept) {
                    input.begin_capture(p.into());
                }
                if stored != want_stored {
                    wrong.push(format!("line {}: caught {stored}, want {want_stored}", n + 1));
                }
                if got != want {
                    wrong.push(format!("line {}\n got {got:?}\nwant {want:?}", n + 1));
                }
                let idle: f32 = num(w[w.len() - 1]);
                if input.idle() != idle {
                    wrong.push(format!("line {}: idle {} want {idle}", n + 1, input.idle()));
                }
            }
            _ => panic!("{line}"),
        }
    }
    println!(
        "{file}: {passes} passes with {events} calls of handlers, {} differ",
        wrong.len()
    );
    assert!(
        wrong.is_empty(),
        "{}",
        wrong.iter().take(4).cloned().collect::<Vec<_>>().join("\n")
    );
    events
}

fn binding(text: &str) -> Binding {
    let f: Vec<i32> = text.split(':').map(|x| num::<u32>(x) as i32).collect();
    Binding {
        device: f[0],
        control: f[1],
        key: f[2],
        angle: f[3] as u32,
        action: f[4],
        next: 0,
    }
}

fn xinput_state(text: &str) -> XInputState {
    let b = hex(text);
    let word = |i: usize| i16::from_le_bytes([b[i], b[i + 1]]);
    XInputState {
        buttons: word(0) as u16,
        triggers: [b[2], b[3]],
        sticks: [word(4), word(6), word(8), word(10)],
    }
}

fn joystick(text: &str) -> JoyState {
    let f: Vec<&str> = text.split(',').collect();
    JoyState {
        axes: std::array::from_fn(|i| num(f[i])),
        pov: num(f[8]),
        buttons: u128::from_str_radix(f[9], 16).unwrap(),
    }
}

/// The sets that are not empty, as the probe writes them.
fn table(p: &Profile, player: usize, places: std::ops::Range<usize>) -> String {
    let mut out = Vec::new();
    for i in places {
        let set = &p.bindings[player].sets[i];
        if *set == Default::default() {
            continue;
        }
        let mut text = format!("{i}/{}/", set.controller);
        for b in set.device {
            write!(text, "{b:02x}").unwrap();
        }
        let entries: Vec<String> = set
            .bindings
            .iter()
            .enumerate()
            .filter(|(_, b)| **b != Binding::default())
            .map(|(k, b)| format!("{k}:{}:{}:{}:{}:{}", b.device, b.control, b.key, b.angle, b.action))
            .collect();
        out.push(format!("{text}/{}", entries.join(",")));
    }
    if out.is_empty() { "-".into() } else { out.join(" ") }
}

fn label(l: keys::Label) -> String {
    match l {
        keys::Label::Literal(s) => s,
        keys::Label::Text(n) => format!("text:{n:x}"),
    }
}

#[test]
fn rebinding() {
    let text = data("rebind");
    let mut input = input();
    let mut p = profile();
    let mut devices = Vec::new();
    let mut joysticks = 0;
    let (mut binds, mut refused, mut wrong) = (0, 0, Vec::new());
    for (n, line) in text.lines().enumerate().filter(|l| !l.1.starts_with('#')) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let got = match w[0] {
            "case" => {
                (devices, joysticks) = (Vec::new(), 0);
                p = Profile {
                    controller: [1; 2],
                    mapping: [1, 2],
                    device: [[0; 16]; 2],
                    bindings: Default::default(),
                    ..p
                };
                continue;
            }
            "device" => {
                devices.push(device(&w[1..], &mut joysticks));
                input.set_devices(devices.clone());
                continue;
            }
            "choose" => {
                let player = num(w[1]);
                let device = num::<i32>(w[2]).try_into().ok().map(|i: usize| &devices[i]);
                rebind::choose_device(&mut p, player, device);
                input.attach(player, device.map(|d| &d.guid));
                rebind::choose_type(&mut p, player, num(w[3]));
                format!("{} {}", p.controller[player], p.mapping[player])
            }
            "bind" => {
                let player = num(w[1]);
                let c = Captured {
                    device: num(w[3]),
                    control: num(w[4]),
                    key: num(w[5]),
                    value: float(w[6]),
                };
                let ok = store(
                    &mut p,
                    player,
                    action(num(w[2])).unwrap(),
                    &c,
                    input.database(),
                    &input.product(player),
                );
                binds += 1;
                refused += u32::from(!ok);
                let found = find_set(&p, player);
                let place = found.unwrap_or(p.bindings[player].count as usize);
                let clash: Vec<String> = conflicts(&p, player).iter().map(|a| (*a as i32).to_string()).collect();
                format!(
                    "{} {} {} {}:{} | {}",
                    u8::from(!ok),
                    p.bindings[player].count,
                    found.map_or(-1, |f| f as i32),
                    u8::from(!clash.is_empty()),
                    clash.join(","),
                    table(&p, player, place..place + 1)
                )
            }
            "texts" => {
                let player = num(w[1]);
                let text = |a| rebind::text(&p, player, a, input.database(), &input.product(player));
                rebind::ROWS.map(|a| label(text(a))).join("/")
            }
            "table" => {
                let player = num(w[1]);
                let got = table(&p, player, 0..10);
                assert_eq!(got, line.splitn(3, ' ').nth(2).unwrap(), "line {}", n + 1);
                continue;
            }
            _ => panic!("{line}"),
        };
        let want = line.split_once(" = ").unwrap().1;
        if got != want {
            wrong.push(format!("line {}: {line}\n got {got}", n + 1));
        }
    }
    println!(
        "{binds} captured controls stored, {refused} refused, {} differ",
        wrong.len()
    );
    assert!(
        wrong.is_empty(),
        "{}",
        wrong.iter().take(4).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(binds > 500 && refused > 20);
}

#[test]
fn vibration_and_force() {
    let text = data("feedback");
    let mut input = input();
    let mut p = profile();
    let mut devices = Vec::new();
    let mut joysticks = 0;
    let (mut steps, mut wrong) = (0, Vec::new());
    for (n, line) in text.lines().enumerate().filter(|l| !l.1.starts_with('#')) {
        let (what, levels) = line.split_once(" ; ").unwrap_or((line, ""));
        let (call, want) = what.split_once(" = ").unwrap_or((what, ""));
        let w: Vec<&str> = call.split_whitespace().collect();
        let mut got = String::new();
        match w[0] {
            "case" => {
                (devices, joysticks) = (Vec::new(), 0);
                input.effects.reset();
                input.wheel = WheelForce::default();
                input.feedback_on = [true; 2];
                continue;
            }
            "device" => {
                devices.push(device(&w[1..], &mut joysticks));
                input.set_devices(devices.clone());
                for (i, d) in devices.iter().enumerate() {
                    input.attach(i, Some(&d.guid));
                }
                continue;
            }
            "on" => {
                let player: usize = num(w[1]);
                p.force_feedback[player] = num(w[3]);
                p.controller[player] = num(w[4]);
                input.switch_feedback(player, w[2] == "1", w[5] == "5", Some(&p));
            }
            "start" => {
                let done = input.effects.start(num(w[1]), num(w[2]), w[3] == "1");
                got = u8::from(done).to_string();
            }
            "stop" => input.effects.event(&Rumble::Stop {
                player: num(w[1]),
                id: num(w[2]),
            }),
            "scale" => input.effects.event(&Rumble::Scale {
                player: num(w[1]),
                id: num(w[2]),
                scale: float(w[3]),
            }),
            "wheel" => input.wheel_force(num(w[1]), float(w[2]), num(w[3])),
            "pass" => {
                input.play(num(w[2]), float(w[1]));
                let [a, b] = input.effects.strength.map(f32::to_bits);
                got = format!("{a:08x} {b:08x}");
            }
            _ => panic!("{line}"),
        }
        steps += 1;
        let motors: Vec<String> = input
            .slots
            .iter()
            .map(|s| match s.info.as_ref().unwrap().port {
                Port::XInput(_) => s.motor.level.to_string(),
                Port::Joystick(_) => s.motor.magnitude.to_string(),
            })
            .collect();
        if got != want || motors.join(" ") != levels {
            wrong.push(format!("line {}: {line}\n got {got} ; {motors:?}", n + 1));
        }
    }
    println!("{steps} calls, {} differ", wrong.len());
    assert!(
        wrong.is_empty(),
        "{}",
        wrong.iter().take(4).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(steps > 1000);
}

#[test]
fn tables() {
    let text = data("tables");
    let mut lists: [Vec<(Action, i32, i32, i32)>; 7] = Default::default();
    let mut travel = Travel::default();
    let mut reads = 0;
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w[0] {
            "list" => {
                let entry = (action(num(w[2])).unwrap(), num(w[3]), num(w[4]), num(w[5]));
                lists[num::<usize>(w[1])].push(entry);
            }
            "handlers" => {
                let phases = bindings::phases(action(num(w[1])).unwrap());
                let slots: String = (0..5)
                    .map(|i| if phases.iter().any(|p| *p as u8 == i) { '1' } else { '0' })
                    .collect();
                assert_eq!(slots, w[2], "{line}");
            }
            "key" => assert_eq!(label(keys::key_name(num(w[1]))), w[2], "{line}"),
            "pad" => {
                let name = label(keys::pad_name(num(w[1]), num(w[2]), float(w[3])));
                assert_eq!(name, line.splitn(5, ' ').nth(4).unwrap(), "{line}");
            }
            "travel" => travel = Travel::default(),
            "read" => {
                let raw = (w[1] != "-").then(|| num(w[1]));
                let v = travel.read(raw);
                reads += 1;
                if raw.is_some() {
                    let got = format!("{:08x} {} {} {}", v.to_bits(), travel.min, travel.max, travel.now);
                    assert_eq!(got, w[3..].join(" "), "{line}");
                } else {
                    assert_eq!(v, 0.5);
                }
            }
            _ => panic!("{line}"),
        }
    }
    for (n, list) in lists.iter().enumerate() {
        assert_eq!(bindings::preset(n as i32), list, "list {n}");
    }
    assert_eq!(reads, 320);
}

/// Keys that go down and up, one set per pass.
fn press(input: &mut Input, keys: &[u8]) -> Vec<(Action, Phase)> {
    let mut d = Devices::default();
    for k in keys {
        d.keys[usize::from(*k)] = true;
    }
    input.poll(&d, None, 0.01).iter().map(|e| (e.action, e.phase)).collect()
}

/// The mapping page 0x4c9da0 as a whole: Enter opens the box, the next key is caught, also Escape, and the keys behind it are the menu's again.
#[test]
fn capture() {
    let mut input = input();
    input.set_context(Context::Menu(0), None);
    assert_eq!(press(&mut input, &[keys::RETURN]), [(Action::Select, Phase::Pressed)]);
    assert!(!input.capture_ran());
    input.begin_capture(0);
    assert_eq!(press(&mut input, &[keys::RETURN]), []);
    // the page's handler ran: that alone marks the settings as changed (live)
    assert!(input.capture_ran());
    assert_eq!(press(&mut input, &[keys::LEFT_SHIFT]), []);
    assert_eq!(input.captured(), None);
    assert_eq!(
        press(&mut input, &[keys::ESCAPE, keys::UP]),
        [(Action::Up, Phase::Pressed)]
    );
    let c = input.captured().unwrap();
    assert_eq!((c.device, c.control, c.key, c.value), (0, 0, 1, 1.0));
    assert_eq!(input.context(), Context::Menu(0));
    press(&mut input, &[]);
    assert!(!input.capture_ran());
}

/// The mapping page of player 2: the first control gives the menu back to player 1, a further one to player 2, and the next page belongs to
/// player 1 again (live: tables 0x8b6b40, 0x8b7b40).
#[test]
fn menu_behind_the_mapping_of_player_2() {
    let mut input = input();
    input.set_context(Context::Menu(1), None);
    for owner in [0, 1] {
        input.begin_capture(1);
        press(&mut input, &[]);
        press(&mut input, &[keys::B]);
        assert!(input.captured().is_some());
        assert_eq!(input.context(), Context::Menu(owner));
    }
    input.open_menu();
    assert_eq!(input.context(), Context::Menu(0));
}

/// 0x497ed0 and 0x498510 around a pause: the device is told of changes only, so the vibration that goes on after it is not felt.
#[test]
fn pause_silences_the_vibration() {
    let mut input = input();
    let mut p = profile();
    let pad = DeviceInfo::xinput(0);
    rebind::choose_device(&mut p, 0, Some(&pad));
    assert!(input.attach_profile(&mut p));
    let race = |on| {
        Some(RaceFeedback {
            running: on,
            humans: 1,
            on,
            own: [true, false],
        })
    };
    let start = [Rumble::Start {
        player: 0,
        id: 3,
        looped: false,
    }];
    let rumble = |i: &Input| i.outputs().next().unwrap().1.rumble;
    input.feedback(&start, race(true), Some(&p), 0.01);
    assert_eq!(rumble(&input), 1.0);
    input.feedback(&[], race(false), Some(&p), 0.01);
    assert_eq!(rumble(&input), 0.0);
    input.feedback(&[], race(true), Some(&p), 0.01);
    assert_eq!(rumble(&input), 0.0);
}

/// The calibration page: the pads give no events while it is open, and its values stretch the axes of a joystick afterwards.
#[test]
fn calibration_page() {
    let mut input = input();
    let info = DeviceInfo {
        port: Port::Joystick(0),
        guid: [7; 16],
        product: [1; 16],
        name: "STICK".into(),
        wheel: false,
        force_feedback: false,
        ranges: [(0, 1000); 8],
    };
    input.set_devices(vec![DeviceInfo::xinput(0), info.clone()]);
    let mut p = profile();
    rebind::choose_device(&mut p, 0, Some(&info));
    assert!(input.attach_profile(&mut p));
    input.set_context(Context::Race { humans: 1 }, Some(&p));
    let state = |x| Devices {
        joysticks: vec![Some(JoyState {
            axes: [x, 500, 0, 0, 0, 0, 0, 0],
            pov: -1,
            buttons: 0,
        })],
        ..Devices::default()
    };
    let steer = |input: &mut Input, p: &Profile, x| {
        let events = input.poll(&state(x), Some(p), 0.01);
        events.iter().find(|e| e.action == Action::SteerLeft).map(|e| e.value)
    };
    assert_eq!(steer(&mut input, &p, 800), Some((Real::int(800) / Real::int(1000)).s()));
    input.begin_calibration(0);
    let mut travel = [Travel::default(); CALIBRATED];
    for x in [500, 200, 800] {
        assert_eq!(steer(&mut input, &p, x), None);
        input.calibrate(Some(&p), &mut travel);
    }
    assert_eq!((travel[0].min, travel[0].max), (200, 800));
    input.end_calibration(Some(&travel));
    assert_eq!(steer(&mut input, &p, 800), Some(1.0));
    assert_eq!(steer(&mut input, &p, 500), Some(0.5));
}
