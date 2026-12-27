//! Many races and pages in a row with random input: nothing panics, hangs or grows. The whole application runs, with a graphics card that draws nothing.
//!
//! The races come through the files of the quick races and challenges, which are replaced: every track with every mode in turn, any cars. Keys, pads,
//! the mouse, the size of the window, its focus, the refresh rate and the clock change by chance. A key of the player also takes the way through all pages.
//!
//! `FR3_SOAK="seconds=600 seed=7 draw=1"` plays longer than the test does by itself, and with `draw=1` on the real graphics card;
//! `from=100` begins with that race of the plan, and after one of `playful=3` races the player stays in the menus for a while,
//! of `sparse=4` pictures of a race one is drawn, with `long=900` each race goes on for so many seconds, with `fixed=1`
//! the window stays 640x480, and
//! with `damaged=1` every session has a save file with wrong numbers, and with `calm=1` the player only drives, so that the races of the plan follow each other quickly. After each race a line
//! tells its place in the plan, the memory, and the processor time per tick and picture.
#![cfg(target_os = "linux")]

mod common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fr3_audio::original::device::Device;
use fr3_career::content::Content;
use fr3_input::{DeviceInfo, JoyState, Port, XInputState};
use fr3_play::files::GameFiles;
use fr3_play::gameflow::saves::Saves;
use fr3_play::gameflow::{Options, Speakers};
use fr3_play::host::{Force, Host, Program, Time};
use fr3_play::keyboard::by_name;
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::wgpu;
use fr3_vfs::DirVfs;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Names of the modes in a race file, by number - 1.
const MODES: [&str; 11] = [
    "RACING",
    "RACING_BOOST",
    "ELIMINATION",
    "OVERTAKE",
    "DUEL",
    "DRAFTING",
    "RACELINE",
    "RELAY",
    "DRIVING_SKILLS",
    "SECONDS_OUT",
    "TIMEATTACK",
];
const SIZES: [[u32; 2]; 14] = [
    [640, 480],
    [1280, 720],
    [320, 200],
    [3840, 2160],
    [1920, 1080],
    [2560, 1080],
    [5120, 1440],
    [3840, 200],
    [200, 2160],
    [1080, 1920],
    [800, 600],
    [1024, 768],
    [16, 16],
    [1, 1],
];
/// xorshift64.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 >> 11
    }

    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }

    /// Once in `n` times.
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn unit(&mut self) -> f64 {
        self.below(1 << 20) as f64 / f64::from(1 << 20)
    }

    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }
}

/// The save file in memory. Now and then it cannot be read or written.
struct Memory(Arc<Mutex<Option<Vec<u8>>>>);

impl Saves for Memory {
    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(bytes.to_vec());
        Ok(())
    }
}

/// Puts numbers that do not exist into some parts of a save file. Its layout stays right, so the game reads it.
fn damage(file: &mut [u8], dice: &mut Dice) {
    const VALUES: [u32; 14] = [
        0,
        1,
        2,
        3,
        7,
        15,
        99,
        255,
        0x3f80_0000,
        0x7fff_ffff,
        0x8000_0000,
        0xffff_ffff,
        0x7fc0_0000,
        0x7f80_0000,
    ];
    let mut chunks = Vec::new();
    let mut at = 28;
    while let Some(size) = file.get(at + 4..at + 8) {
        let size = u32::from_le_bytes(size.try_into().unwrap()) as usize;
        chunks.push(at + 8..(at + 8 + size).min(file.len()));
        at += 8 + size;
    }
    for _ in 0..=dice.below(30) {
        let chunk = chunks[dice.below(chunks.len())].clone();
        let all = dice.one_in(2);
        let value = dice.pick(&VALUES);
        for word in file[chunk].chunks_mut(4).take(400) {
            if all || dice.one_in(8) {
                let value = if all { value } else { dice.pick(&VALUES) };
                word.copy_from_slice(&value.to_le_bytes()[..word.len()]);
            }
        }
    }
}

/// The races that are to be driven, and what the last race file was.
struct Plan {
    dice: Dice,
    races: Vec<(String, usize)>,
    next: usize,
    cars: Vec<String>,
    last: String,
}

impl Plan {
    fn new(content: &Content, get: &dyn Fn(&str) -> Option<Vec<u8>>, seed: u64) -> Self {
        let mut dice = Dice(seed);
        let mut races = Vec::new();
        for track in &content.tracks {
            for mode in 0..MODES.len() {
                // gates and tokens are not there for every track, and the menus know it
                let needs = match mode {
                    8 => format!("DATA/ASCII/GATE/MAIN/{}.DAT", track.name.to_uppercase()),
                    9 => format!("DATA/ASCII/BONUS/{}.DAT", track.name.to_uppercase()),
                    _ => String::new(),
                };
                if needs.is_empty() || get(&needs).is_some() {
                    races.push((track.name.clone(), mode));
                }
            }
        }
        for i in (1..races.len()).rev() {
            races.swap(i, dice.below(i + 1));
        }
        // every track once, then every track once more with another mode, and so on
        let mut turns = BTreeMap::new();
        races.sort_by_cached_key(|(track, _)| {
            let turn = turns.entry(track.clone()).or_insert(0);
            *turn += 1;
            *turn
        });
        Self {
            races,
            next: 0,
            cars: content.cars.iter().map(|c| c.name.clone()).collect(),
            last: String::new(),
            dice,
        }
    }

    /// The race file of the next race.
    fn write(&mut self) -> Vec<u8> {
        let (track, mode) = self.races[self.next % self.races.len()].clone();
        self.next += 1;
        let laps = self.dice.pick(&[1, 2, 3, 5, 99]);
        let level = self.dice.pick(&["EASY", "MEDIUM", "HARD"]);
        let others = match mode {
            4 => 1,
            6 | 8 | 9 | 10 => 0,
            2 | 3 | 5 => 1 + self.dice.below(5),
            _ => self.dice.below(6),
        };
        let mut text = format!(
            ":TRACK {track}\n:GAMEPLAY {}\n:NUMBER_OF_LAPS {laps}\n:DIFFICULTY_LEVEL {level}\n",
            MODES[mode]
        );
        // the modes that the menus offer two players
        let two = !matches!(mode, 4 | 10) && self.dice.one_in(4);
        let others = if two { others.min(4) } else { others };
        let mut entrant = |player: usize, team: usize, control: &str| {
            text += ":PARTICIPANT\n";
            if player > 0 {
                text += &format!(":PLAYER_INDEX PLAYER_{}\n", ["ONE", "TWO"][player - 1]);
            }
            let car = self.dice.below(self.cars.len());
            text += &format!(":TEAM {team}\n:CAR {}\n:CONTROL {control}\n", self.cars[car]);
        };
        if mode == 7 {
            for (control, waits) in [("PLAYER_ACTIVE", "PLAYER_INACTIVE"), ("AI_ACTIVE", "AI_INACTIVE")] {
                let own = control == "PLAYER_ACTIVE";
                let (player, control, waits) = match (own, two) {
                    (true, _) => (1, control, waits),
                    (false, true) => (2, "PLAYER_ACTIVE", "PLAYER_INACTIVE"),
                    (false, false) => (0, control, waits),
                };
                entrant(player, usize::from(own), control);
                entrant(0, usize::from(own), waits);
                entrant(0, usize::from(own), waits);
            }
        } else {
            entrant(1, 0, "PLAYER_ACTIVE");
            if two {
                entrant(2, 0, "PLAYER_ACTIVE");
            }
            (0..others).for_each(|_| entrant(0, 0, "AI_ACTIVE"));
        }
        self.last = text.replace(['\n', ':'], " ");
        (text + ":END\n").into_bytes()
    }
}

/// What a session is to do.
#[derive(Clone, Copy)]
struct Task {
    seed: u64,
    until: Instant,
    /// No race has been driven yet.
    first: bool,
    draw: bool,
    races: usize,
    playful: usize,
    sparse: usize,
    long: f64,
    calm: bool,
    fixed: bool,
    damaged: bool,
}

/// Memory of this process now and at its peak, MB.
fn memory() -> [u64; 2] {
    let text = std::fs::read_to_string("/proc/self/status").unwrap();
    ["VmRSS:", "VmHWM:"].map(|name| {
        let line = text.lines().find(|l| l.starts_with(name)).unwrap();
        line.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() / 1024
    })
}

/// The input of a while.
struct Hands {
    /// The player plays about in the menus after one of so many races.
    playful: usize,
    /// Least length of a race, s.
    long: f64,
    /// Nothing that opens the pause menu: only the car is driven.
    calm: bool,
    /// The window stays 640x480.
    fixed: bool,
    held: BTreeMap<u8, f64>,
    /// What the player wants now: until when to play about in the menus, and when to end the race.
    play_until: f64,
    end_race: f64,
    next: f64,
    raced: bool,
    gone: bool,
    step: usize,
    /// The module before the present one.
    before: i32,
    /// The main menu remembers its row.
    home: bool,
    /// How often it has led somewhere else.
    visits: usize,
}

impl Hands {
    fn press(&mut self, host: &Host, name: &str, until: f64) {
        let (key, typed) = by_name(name).unwrap();
        let mut state = host.state_mut();
        state.key(key, true);
        typed.into_iter().for_each(|c| state.character(c));
        self.held.insert(key, until);
    }

    fn go(&mut self, host: &Host, dice: &mut Dice) {
        let now = host.now();
        let over: Vec<u8> = self.held.iter().filter(|(_, t)| **t <= now).map(|(k, _)| *k).collect();
        for key in over {
            self.held.remove(&key);
            host.state_mut().key(key, false);
        }
        if now < self.next {
            return;
        }
        let status = host.state().status.clone();
        let racing = status.race && status.stage == 15;
        if !status.race {
            self.end_race = 0.0;
        }
        if racing != self.raced {
            self.raced = racing;
            self.visits = 0;
            // a pause does not make a race longer
            if racing && self.end_race == 0.0 {
                self.end_race = now + self.long + 7.0 + dice.unit() * if dice.one_in(5) { 60.0 } else { 10.0 };
            }
            self.play_until = now + if dice.one_in(self.playful) { 40.0 } else { 0.0 };
        }
        self.surroundings(host, dice);
        if racing {
            self.next = now + 0.1 + 0.6 * dice.unit();
            self.drive(host, dice, now);
        } else {
            self.next = now + dice.pick(&[0.0, 0.05, 0.3, 0.6]);
            self.walk(host, dice, now, status.module);
        }
    }

    /// Devices, window, clock.
    fn surroundings(&mut self, host: &Host, dice: &mut Dice) {
        let mut state = host.state_mut();
        if !self.fixed && dice.one_in(40) {
            state.window = dice.pick(&SIZES);
        }
        if !self.calm && dice.one_in(60) || self.gone && dice.one_in(3) {
            self.gone = !self.gone;
            let focused = !self.gone;
            state.focus(focused);
        }
        if dice.one_in(80) {
            state.refresh_rate = dice.pick(&[0, 24, 30, 30, 50, 60, 60, 60, 75, 100, 120, 144, 500]);
        }
        if dice.one_in(50) {
            state.mouse = [dice.unit() as f32 * 400.0 - 200.0, dice.unit() as f32 * 4000.0 - 2000.0];
            state.wheel = dice.unit() as f32 * 6.0 - 3.0;
            state.devices.clicks = [dice.one_in(2), dice.one_in(2)];
        }
        if !self.calm && dice.one_in(25) {
            let stick = |dice: &mut Dice| dice.pick(&[0, 0, 32767, -32768, -32767, 12000, -9000]);
            for pad in &mut state.devices.xinput {
                *pad = (!dice.one_in(3)).then(|| XInputState {
                    buttons: if dice.one_in(3) { dice.next() as u16 } else { 0 },
                    triggers: [dice.next() as u8, 0],
                    sticks: std::array::from_fn(|_| stick(dice)),
                });
            }
            let joystick = |dice: &mut Dice| {
                (!dice.one_in(3)).then(|| JoyState {
                    axes: std::array::from_fn(|_| dice.pick(&[0, 0xffff, 0x7fff, 0x7fff, 0x1234, -5, 1 << 20])),
                    pov: dice.pick(&[-1, 0, 4500, 27000, 35999, 99999]),
                    buttons: if dice.one_in(2) {
                        u128::from(dice.next()) << dice.below(80)
                    } else {
                        0
                    },
                })
            };
            state.devices.joysticks = (0..dice.below(4)).map(|_| joystick(dice)).collect();
        }
        if let (true, Time::Virtual(now)) = (dice.one_in(60), state.time) {
            state.time = Time::Virtual(now + dice.pick(&[0.0, 0.05, 0.5, 3.0]));
        }
    }

    fn drive(&mut self, host: &Host, dice: &mut Dice, now: f64) {
        if now > self.end_race {
            // to the finish, or out through the pause menu
            if dice.one_in(3) {
                self.press(host, "Escape", now + 0.1);
                self.end_race = now;
            } else {
                let laps = host.state().status.laps as f32;
                // in RELAY each car has one lap
                let way = match host.state().status.mode {
                    8 => 0.98,
                    _ => dice.pick(&[laps - 0.02, laps - 0.02, laps - 0.02, 0.98, 0.5]),
                };
                let speed = 60.0 * dice.unit() as f32;
                let mut state = host.state_mut();
                state.forced.push(Force::Way(way, speed));
                // a race for two ends when both have finished
                let second = state.status.cars.iter().position(|c| c.player == 1);
                // nobody accelerates that car
                state
                    .forced
                    .extend(second.map(|car| Force::Put(car, way + 0.015, 20.0 + speed)));
                drop(state);
                self.press(host, "Up", now + 4.0);
                self.end_race = now + 4.0;
            }
            return;
        }
        match dice.below(16) {
            0..5 => self.press(host, "Up", now + 4.0 * dice.unit()),
            5..8 => self.press(host, "Left", now + 1.5 * dice.unit()),
            8..11 => self.press(host, "Right", now + 1.5 * dice.unit()),
            11 => self.press(host, "Down", now + 2.0 * dice.unit()),
            12.. if self.calm => {}
            12 => self.press(host, "Return", now + 0.1),
            13 if dice.one_in(3) => self.press(host, "Escape", now + 0.1),
            14 if dice.one_in(2) => {
                let car = dice.below(host.state().status.cars.len().max(1));
                let way = dice.unit() as f32 * 3.0 - 0.2;
                host.state_mut()
                    .forced
                    .push(Force::Put(car, way, dice.unit() as f32 * 130.0));
            }
            _ => {
                // any key at all, also those of the free camera
                let key = dice.below(256) as u8;
                host.state_mut().key(key, true);
                self.held.insert(key, now + dice.unit());
            }
        }
    }

    fn walk(&mut self, host: &Host, dice: &mut Dice, now: f64, module: i32) {
        let hold = now + dice.pick(&[0.0, 0.05, 0.1, 0.8]);
        if now > self.play_until {
            // the main menu: QUICK RACE is the first row; menus over a race: END RACE, EXIT and YES; now and then a key by chance
            let keys: &[&str] = match module {
                _ if dice.one_in(if self.calm { 100 } else { 6 }) => &["Up", "Return", "Escape", "Left"],
                19 if self.visits > 1 => &[dice.pick(&["Up", "Return"])],
                19 if self.home => &["Return", "Up"],
                19 => &["Up", "Return"],
                // RESUME, RESTART, RULES, OPTIONS, END RACE; the first has the focus, or the row whose page was open
                53 | 54 => match (self.before, now < self.end_race) {
                    (52, true) => &["Up", "Up", "Return"],
                    (42, true) => &["Up", "Up", "Up", "Return"],
                    (_, true) => &["Return"],
                    (52, false) => &["Down", "Down", "Return", "Left", "Return"],
                    (42, false) => &["Down", "Return", "Left", "Return"],
                    (_, false) => &["Up", "Return", "Left", "Return"],
                },
                56 => &["Return", "Left", "Return", "Up"],
                12 | 57..=59 | 62 | 66..=73 => &["Return"],
                _ => &["Escape", "Return", "Escape", "Left"],
            };
            let key = keys[self.step % keys.len()];
            self.step += 1;
            self.home |= module == 19 && key == "Return";
            self.visits += usize::from(module == 19 && key == "Return");
            self.next = now + 0.5;
            let hold = now + 0.05;
            return self.press(host, key, hold);
        }
        let key = match dice.below(20) {
            0..6 => "Return",
            6..8 => "Escape",
            8 => "BackSpace",
            9 => "a",
            10..13 => "Up",
            13..16 => "Down",
            16..18 => "Left",
            _ => "Right",
        };
        self.press(host, key, hold);
    }
}

fn target_of(device: &wgpu::Device, size: [u32; 2]) -> wgpu::TextureView {
    texture_of(device, size).create_view(&Default::default())
}

fn texture_of(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        texture_binding_view_dimension: None,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// The pixels of a picture whose width is a multiple of 64.
fn read(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Vec<[u8; 4]> {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(texture.width() * texture.height() * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(texture.width() * 4),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let range = buffer.slice(..).get_mapped_range().unwrap();
    range.as_chunks::<4>().0.to_vec()
}

fn real_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
    pollster::block_on(fr3_play::window::request_device(&adapter)).ok()
}

/// Processor time of a kind of pass.
#[derive(Default)]
struct Cost {
    sum: f64,
    most: f64,
    count: u64,
}

impl Cost {
    fn add(&mut self, time: f64) {
        self.sum += time;
        self.most = self.most.max(time);
        self.count += 1;
    }

    fn take(&mut self) -> String {
        let cost = std::mem::take(self);
        let mean = 1000.0 * cost.sum / cost.count.max(1) as f64;
        format!("{mean:.2}/{:.1}", 1000.0 * cost.most)
    }
}

/// One program from its start to EXIT TO OS or the end of the time. The number of races.
fn session(task: Task, plan: &Arc<Mutex<Plan>>, beat: &AtomicU64) -> usize {
    let game = common::game().unwrap();
    let mut dice = Dice(task.seed);
    let mut files = GameFiles::from_vfs(DirVfs::open(&game).unwrap());
    let shipped = files.get.clone();
    let planned = plan.clone();
    files.get = Arc::new(move |path: &str| {
        let name = path.strip_prefix("DATA/ASCII/GAMEPLAY/").filter(|n| *n != "RULES.DAT");
        match name {
            Some(_) => Some(planned.lock().unwrap().write()),
            None => shipped(path),
        }
    });
    let lost = Arc::new(AtomicBool::new(false));
    let open = || {
        let (device, queue) = match task.draw {
            true => real_device().expect("a graphics card"),
            false => common::no_device(),
        };
        // as in the window: after a loss nothing is valid
        let gone = lost.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            assert!(gone.load(Ordering::Relaxed), "{error}");
        }));
        (device, queue)
    };
    let (mut device, queue) = open();
    let mut size = if task.fixed { SIZES[0] } else { dice.pick(&SIZES) };
    let mut target = target_of(&device, size);
    let renderer = OriginalRenderer::new(&device, &queue, FORMAT, files.get.clone());
    let files_of_renderer = files.get.clone();
    let host = Host::new(renderer, size, Time::Virtual(0.0), 60);
    let speakers = Arc::new(Mutex::new(Device::new(48_000)));
    let mut save = common::saved(&common::data("quick"));
    let damaged = task.damaged || dice.one_in(8);
    if damaged {
        damage(&mut save, &mut dice);
    }
    let mut devices: Vec<_> = (0..1 + dice.below(4) as u8).map(DeviceInfo::xinput).collect();
    devices.extend((0..dice.below(3) as u8).map(|n| DeviceInfo {
        port: Port::Joystick(n),
        guid: [n + 1; 16],
        product: [9; 16],
        name: "Wheel of chance".to_owned(),
        wheel: n == 0,
        force_feedback: true,
        ranges: [(0, 0xffff); 8],
    }));
    let options = Options {
        files,
        saves: Box::new(Memory(Arc::new(Mutex::new((!dice.one_in(4)).then_some(save))))),
        speakers: Speakers::Here(speakers.clone()),
        language: dice.below(6) as i32,
        off: None,
        particles: !dice.one_in(8),
        skip_intro: !dice.one_in(4),
        seed: dice.next() as u32,
        devices,
        online: Default::default(),
    };
    let mut program = Program::new(host.clone(), options);
    let mut hands = Hands {
        playful: task.playful,
        long: task.long,
        calm: task.calm,
        fixed: task.fixed,
        held: BTreeMap::new(),
        // a damaged driver goes through the menus first
        play_until: if damaged { 100.0 } else { 0.0 },
        end_race: 0.0,
        next: 0.0,
        raced: false,
        gone: false,
        step: 0,
        before: 0,
        home: false,
        visits: 0,
    };
    let (mut ticks, mut drawn, mut loads) = (Cost::default(), Cost::default(), Cost::default());
    let (mut races, mut loaded) = (0, false);
    let mut told = Instant::now();
    // a machine without a sound device: nobody plays what the game hands over
    let silent = dice.one_in(4);
    let mut heard = 0;
    let (mut since, mut trail) = (0.0, Vec::new());
    let mut samples = Vec::new();
    // one race at least, however slow the machine is
    while (Instant::now() < task.until || task.first && races == 0) && races < task.races {
        beat.fetch_add(1, Ordering::Relaxed);
        hands.go(&host, &mut dice);
        if !lost.load(Ordering::Relaxed) && dice.one_in(10_000) {
            // the graphics card is lost, perhaps right before a race is loaded
            lost.store(true, Ordering::Relaxed);
            device.destroy();
        }
        let start = Instant::now();
        let before = host.state().status.clone();
        let end = program.poll();
        let time = start.elapsed().as_secs_f64();
        let status = host.state().status.clone();
        if let Some(end) = end {
            end.unwrap();
            break;
        }
        if status.module != before.module {
            hands.step = 0;
            hands.before = before.module;
            if host.now() > hands.play_until {
                // a page takes no keys while it opens, and one that is still held from the race would move the focus
                hands.held.values_mut().for_each(|until| *until = 0.0);
                hands.next = hands.next.max(host.now() + 1.5);
            }
        }
        if status.race && !loaded {
            loads.add(time);
        } else if status.ticks != before.ticks && status.race {
            ticks.add(time);
        }
        if loaded && !status.race {
            races += 1;
            let [now, most] = memory();
            let plan = plan.lock().unwrap();
            eprintln!(
                "{:4}/{} {now} MB, most {most}; ms mean/most: tick {}, picture {}, load {}; kind {}/{}, passes {}, time {:.0}, pages {trail:?}{}",
                plan.next,
                plan.races.len(),
                ticks.take(),
                drawn.take(),
                loads.take(),
                before.kind,
                before.single,
                status.passes,
                host.now(),
                if before.demo { " demo" } else { "" },
            );
            trail.clear();
        }
        loaded = status.race;
        let now = host.now();
        if told.elapsed() > Duration::from_secs(60) {
            told = Instant::now();
            eprintln!("  {now:.0} s, {:?}", host.state().status);
        }
        // far more than any way takes: the menus are locked, or the player finds no way out
        if damaged && (now - since > 200.0 || races > 1) {
            // the save file may leave the player without a key; and there are more of them
            break;
        }
        if now - since > 900.0 {
            let recent: Vec<_> = trail.iter().rev().take(30).collect();
            panic!("no race for {:.0} s: {status:?}; pages before {recent:?}", now - since);
        }
        if status.race || since == 0.0 {
            since = now;
        }
        if trail.last() != Some(&status.module) {
            trail.push(status.module);
        }
        let next = match host.take_picture() {
            Some(picture) => {
                let window = host.state().window;
                if window != size {
                    size = window;
                    target = target_of(&device, size);
                }
                let start = Instant::now();
                if lost.load(Ordering::Relaxed) {
                    // the window goes on with another graphics card
                    let (new, queue) = open();
                    let mut renderer = OriginalRenderer::new(&new, &queue, FORMAT, files_of_renderer.clone());
                    renderer.take_over(&host.state().renderer).unwrap();
                    host.state_mut().renderer = renderer;
                    target = target_of(&new, size);
                    device = new;
                    lost.store(false, Ordering::Relaxed);
                }
                let draws = picture.race.is_none() || dice.one_in(task.sparse);
                if draws {
                    host.draw(&picture, &target);
                }
                if draws && picture.race.is_some() {
                    drawn.add(start.elapsed().as_secs_f64());
                }
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                if picture.at_once {
                    now + 0.0001
                } else {
                    let rate = f64::from(host.state().refresh_rate.clamp(24, 1000));
                    ((now + 0.0001) * rate).floor() / rate + 1.0 / rate
                }
            }
            None => host.wake().max(now),
        };
        host.state_mut().time = Time::Virtual(next);
        if silent {
            continue;
        }
        let frames = (next * 48_000.0) as usize;
        // what lies far back is not played
        samples.resize((frames - heard).min(48_000) * 2, 0.0f32);
        heard = frames;
        speakers.lock().unwrap().render(&mut samples);
        assert!(samples.iter().all(|s| s.is_finite()), "sound that is no number");
    }
    races
}

#[test]
fn many_races_and_pages() {
    let Some(game) = common::game() else { return };
    let text = std::env::var("FR3_SOAK").unwrap_or_default();
    let words: BTreeMap<&str, &str> = text.split_whitespace().filter_map(|w| w.split_once('=')).collect();
    let number = |name: &str, usual: u64| words.get(name).map_or(usual, |v| v.parse().unwrap());
    let seed = number("seed", 1);
    let long = !text.is_empty();
    let until = Instant::now() + Duration::from_secs(number("seconds", if long { 600 } else { 45 }));
    let files = GameFiles::from_vfs(DirVfs::open(&game).unwrap());
    let content = Content::load(&*files.get, 0).unwrap();
    let mut plan = Plan::new(&content, &*files.get, seed);
    plan.next = number("from", 0) as usize;
    let plan = Arc::new(Mutex::new(plan));
    let beat = Arc::new(AtomicU64::new(0));
    // a pass of the game that takes longer than this is a hang
    let hang = Duration::from_secs(number("hang", 60));
    {
        let (beat, plan) = (beat.clone(), plan.clone());
        std::thread::spawn(move || {
            let mut last = u64::MAX;
            loop {
                let now = beat.load(Ordering::Relaxed);
                if now == last {
                    let race = plan.try_lock().map(|p| p.last.clone());
                    eprintln!("the game hangs: {race:?}");
                    std::process::abort();
                }
                last = now;
                std::thread::sleep(hang);
            }
        });
    }
    let hook = std::panic::take_hook();
    let last = plan.clone();
    std::panic::set_hook(Box::new(move |info| {
        eprintln!("race {:?}", last.try_lock().map(|p| (p.next, p.last.clone())));
        hook(info);
    }));
    let mut races = 0;
    let wanted = number("races", if long { u64::MAX } else { 4 }) as usize;
    let mut turn = 0u64;
    while races == 0 || races < wanted && Instant::now() < until {
        turn += 1;
        let task = Task {
            seed: (seed << 20) + turn * 7919,
            until,
            first: races == 0,
            draw: number("draw", 0) == 1,
            races: wanted - races,
            playful: number("playful", 3) as usize,
            sparse: number("sparse", 1) as usize,
            long: number("long", 0) as f64,
            calm: number("calm", 0) == 1,
            fixed: number("fixed", 0) == 1,
            damaged: number("damaged", 0) == 1,
        };
        eprintln!("session {turn}");
        races += session(task, &plan, &beat);
    }
    assert!(races > 0);
}

/// The race that a script of keys has reached, when the window's graphics card is lost: on another one the same picture comes again, and the game goes on.
#[test]
fn a_lost_graphics_card() {
    let (Some(game), Some((device, queue))) = (common::game(), real_device()) else {
        return;
    };
    let files = GameFiles::from_vfs(DirVfs::open(&game).unwrap());
    let get = files.get.clone();
    let size = [640, 480];
    let renderer = OriginalRenderer::new(&device, &queue, FORMAT, get.clone());
    let host = Host::new(renderer, size, Time::Virtual(0.0), 60);
    let options = Options {
        files,
        saves: Box::new(Memory(Arc::new(Mutex::new(Some(common::saved(&common::data(
            "quick",
        ))))))),
        speakers: Speakers::Here(Arc::new(Mutex::new(Device::new(48_000)))),
        language: 0,
        off: None,
        particles: true,
        skip_intro: true,
        seed: 1,
        devices: Vec::new(),
        online: Default::default(),
    };
    let mut program = Program::new(host.clone(), options);
    let mut next = || loop {
        assert!(program.poll().is_none());
        let picture = host.take_picture();
        let wait = picture
            .as_ref()
            .map_or(0.0, |p| if p.at_once { 0.0001 } else { 1.0 / 60.0 });
        let now = (host.now() + wait).max(if picture.is_none() { host.wake() } else { 0.0 });
        host.state_mut().time = Time::Virtual(now);
        if let Some(picture) = picture {
            return picture;
        }
    };
    let status = || host.state().status.clone();
    let mut presses = 0;
    while status().race_state != 3 {
        // Up in the main menu, else Return
        let key = if status().module == 19 && presses % 2 == 0 {
            0xc8
        } else {
            0x1c
        };
        presses += 1;
        host.state_mut().key(key, true);
        (0..5).for_each(|_| _ = next());
        host.state_mut().key(key, false);
        (0..40).for_each(|_| _ = next());
        assert!(presses < 200, "{:?}", status());
    }
    (0..200).for_each(|_| _ = next());
    let picture = next();
    let again = fr3_play::host::Picture {
        new_step: false,
        ..picture
    };
    let draw = |device: &wgpu::Device, queue: &wgpu::Queue| {
        let texture = texture_of(device, size);
        host.draw(&again, &texture.create_view(&Default::default()));
        host.draw(&again, &texture.create_view(&Default::default()));
        read(device, queue, &texture)
    };
    let before = draw(&device, &queue);
    device.destroy();
    // nothing of the old card is asked again
    let (new, new_queue) = real_device().unwrap();
    let mut renderer = OriginalRenderer::new(&new, &new_queue, FORMAT, get);
    renderer.take_over(&host.state().renderer).unwrap();
    host.state_mut().renderer = renderer;
    let after = draw(&new, &new_queue);
    let colours: std::collections::BTreeSet<_> = before.iter().collect();
    assert!(colours.len() > 1000, "a picture of a race");
    let differ = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "pixels differ on the new card");
    let ticks = status().ticks;
    (0..100).for_each(|_| _ = next());
    assert!(status().ticks > ticks + 90);
}
