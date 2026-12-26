//! `fr3-play capture`: plays a script through the whole game without a window, as `fr3ref.py` and `gameflow_script.py` do with the original.
//!
//! The clock stands still while the game computes: a picture takes a tenth of a millisecond and lasts until the next beat of the display, so a script gives the same on every machine
//! (`--live`: it follows the real one).
//! In the folder of the output are the pictures, the states, every change of the way through the game in `way.jsonl`, and all that was heard in
//! `sound.wav`.
//!
//! A script has one step in a line or between semicolons; `#` begins a remark:
//!
//! | step | what |
//! |---|---|
//! | `key Return Down:2.5 ...` | presses keys one after the other: 0.08 s down or the time given, 0.35 s from one to the next |
//! | `down Up`, `up Up` | a key goes down and stays, or up |
//! | `type Name` | types letters |
//! | `sleep 1.5` | waits |
//! | `at 12.5` | waits until this time since the start |
//! | `wait module=19 raceState=3 [timeout=60]` | waits until the state is so; `ticks>=100` and `<=` too |
//! | `press Return 3 until module=56` | presses a key every 3 s until the state is so; `press Return,Left,Return 2 until ...` several in turn |
//! | `shot name` | writes the next picture as `name.png` |
//! | `dump name` | writes the state as `name.json` |
//! | `focus off`, `focus on` | the window loses or gets the focus |
//! | `click` | the left mouse button |
//! | `wheel 1` | the mouse wheel, above 0 is up |
//! | `size 1280x720` | another size of the window |
//! | `no_particles` | the game is started with this argument |
//! | `force won 1` | changes the result of the race that is over: `won`, `finished`, or `place` of player 1, who changes places with that car. For the ways behind a race that a script cannot win |
//! | `force way 0.99 30` | puts the car of player 1 on the track: laps since the start, m/s |
//! | `force left 0.5` | the time that the host of a network race still gives the others, s |

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use fr3_audio::original::Off;
use fr3_audio::original::device::{Device, SharedDevice};
use fr3_input::DeviceInfo;
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::wgpu;
use serde_json::{Value, json};

use crate::files::GameFiles;
use crate::gameflow::network::Settings;
use crate::gameflow::pacing::COUNTS;
use crate::gameflow::saves::Saves;
use crate::gameflow::status::Status;
use crate::gameflow::{Exit, Options, Speakers};
use crate::host::{Force, Host, Picture, Program, Time, Watch};
use crate::keyboard::by_name;

/// Format of the pictures: the bytes of the game as they are.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Seconds that a key is held, and from one key to the next (`fr3ref.py`).
const PRESS: f64 = 0.08;
const GAP: f64 = 0.35;
/// How long the game takes for a picture, in counts of the processor's clock: a tenth of a millisecond.
const WORK: i64 = COUNTS / 10_000;
/// Seconds after which a condition that does not come true ends the script.
const TIMEOUT: f64 = 120.0;

/// What to play and where to.
pub struct Script {
    /// The files of the game.
    pub files: GameFiles,
    /// The save file.
    pub saves: Box<dyn Saves>,
    /// The steps.
    pub text: String,
    /// Folder for pictures and states.
    pub out: PathBuf,
    /// Size of the picture.
    pub size: [u32; 2],
    /// Refresh rate of the display, Hz.
    pub refresh_rate: u32,
    /// With the splash picture and the films at the start.
    pub intro: bool,
    /// Which pictures are drawn.
    pub draw: Draw,
    /// Rate of the sound that is written, 0 for none.
    pub sound_rate: u32,
    /// Language number.
    pub language: i32,
    /// Name and network for network games.
    pub online: Settings,
    /// The clock follows the real one, for a race against other programs.
    pub live: bool,
}

/// Which pictures a script draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    /// All.
    All,
    /// Those of the last second before each `shot`.
    BeforeShots,
    /// None: for a graphics card that is not there. A `shot` is left out.
    None,
}

/// A step of a script.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    Key(u8, bool),
    Type(char),
    Sleep(f64),
    At(f64),
    Wait(Vec<Condition>, f64),
    Shot(String),
    Dump(String),
    Focus(bool),
    Click,
    NoParticles,
    Wheel(f32),
    Size([u32; 2]),
    Force(Force),
    /// Keys and what they type, seconds between two presses, until.
    Press(Vec<(u8, Option<char>)>, f64, Vec<Condition>),
}

/// A number of the state and what it must be.
#[derive(Clone, Debug, PartialEq)]
struct Condition {
    name: String,
    how: std::cmp::Ordering,
    value: f64,
}

impl Condition {
    fn read(text: &str) -> Result<Self, String> {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let found = [(">=", Greater), ("<=", Less), ("=", Equal)]
            .into_iter()
            .find_map(|(sign, how)| text.split_once(sign).map(|(name, value)| (name, how, value)));
        let (name, how, value) = found.ok_or_else(|| format!("{text} is no condition"))?;
        Ok(Self {
            name: name.to_owned(),
            how,
            value: value.parse().map_err(|_| format!("{text}: no number"))?,
        })
    }

    fn holds(&self, state: &Value) -> bool {
        let value = match &state[self.name.as_str()] {
            Value::Bool(b) => f64::from(u8::from(*b)),
            other => other.as_f64().unwrap_or(-1.0),
        };
        match self.how {
            std::cmp::Ordering::Equal => value == self.value,
            std::cmp::Ordering::Greater => value >= self.value,
            std::cmp::Ordering::Less => value <= self.value,
        }
    }
}

/// Reads a script.
fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    let lines = text.lines().map(|l| l.split('#').next().unwrap_or_default());
    for line in lines
        .flat_map(|l| l.split(';'))
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let number = || rest.parse::<f64>().map_err(|_| format!("{line}: no number"));
        let key = |name: &str| by_name(name).ok_or_else(|| format!("no key {name}"));
        match word {
            "key" => {
                for name in rest.split_whitespace() {
                    let (name, hold) = match name.split_once(':') {
                        Some((name, hold)) => (name, hold.parse().map_err(|_| format!("{line}: no time"))?),
                        None => (name, PRESS),
                    };
                    let (number, typed) = key(name)?;
                    steps.push(Step::Key(number, true));
                    steps.extend(typed.map(Step::Type));
                    steps.push(Step::Sleep(hold));
                    steps.push(Step::Key(number, false));
                    steps.push(Step::Sleep(GAP));
                }
            }
            "down" => steps.push(Step::Key(key(rest)?.0, true)),
            "up" => steps.push(Step::Key(key(rest)?.0, false)),
            "type" => {
                for c in rest.chars() {
                    steps.push(Step::Type(c));
                    steps.push(Step::Sleep(PRESS));
                }
            }
            "sleep" => steps.push(Step::Sleep(number()?)),
            "at" => steps.push(Step::At(number()?)),
            "wait" => {
                let mut timeout = TIMEOUT;
                let mut conditions = Vec::new();
                for part in rest.split_whitespace() {
                    if let Some(t) = part.strip_prefix("timeout=") {
                        timeout = t.parse().map_err(|_| format!("{line}: no time"))?;
                    } else {
                        conditions.push(Condition::read(part)?);
                    }
                }
                steps.push(Step::Wait(conditions, timeout));
            }
            "shot" => steps.push(Step::Shot(rest.to_owned())),
            "dump" => steps.push(Step::Dump(rest.to_owned())),
            "focus" => steps.push(Step::Focus(rest != "off")),
            "click" => steps.push(Step::Click),
            "no_particles" => steps.push(Step::NoParticles),
            "wheel" => steps.push(Step::Wheel(number()? as f32)),
            "press" => {
                let mut words = rest.split_whitespace();
                let (names, gap) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
                let keys: Result<Vec<_>, _> = names.split(',').map(key).collect();
                let gap = gap.parse().map_err(|_| format!("{line}: no time"))?;
                let conditions: Result<Vec<_>, _> = words.skip(1).map(Condition::read).collect();
                steps.push(Step::Press(keys?, gap, conditions?));
            }
            "force" => {
                let (what, value) = rest.split_once(' ').unwrap_or((rest, "1"));
                if what == "way" {
                    let (laps, speed) = value.split_once(' ').unwrap_or((value, "0"));
                    let number = |t: &str| t.trim().parse().map_err(|_| format!("{line}: no number"));
                    steps.push(Step::Force(Force::Way(number(laps)?, number(speed)?)));
                    continue;
                }
                if what == "left" {
                    let left = value.trim().parse().map_err(|_| format!("{line}: no number"))?;
                    steps.push(Step::Force(Force::Left(left)));
                    continue;
                }
                let value = value.trim().parse().map_err(|_| format!("{line}: no number"))?;
                steps.push(Step::Force(match what {
                    "won" => Force::Won(value),
                    "finished" => Force::Finished(value),
                    "place" => Force::Place(value),
                    _ => return Err(format!("{line}: won, finished, place, way or left")),
                }));
            }
            "size" => {
                let size = rest
                    .split_once('x')
                    .and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
                steps.push(Step::Size(size.ok_or_else(|| format!("{line}: no size"))?));
            }
            _ => return Err(format!("no step {word}")),
        }
    }
    Ok(steps)
}

/// The graphics card without a window.
pub struct Card {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target: wgpu::Texture,
    adapter: String,
}

impl Card {
    pub async fn open(size: [u32; 2]) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .map_err(|e| format!("no GPU adapter: {e}"))?;
        let info = adapter.get_info();
        let (device, queue) = crate::window::request_device(&adapter).await?;
        let name = format!("{} ({:?})", info.name, info.backend);
        Ok(Self::new(device, queue, name, size))
    }

    /// A card that is open already.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, adapter: String, size: [u32; 2]) -> Self {
        Self {
            target: Self::target(&device, size),
            device,
            queue,
            adapter,
        }
    }

    fn target(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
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

    /// The pixels of the picture, R, G, B, A, the top row first.
    fn pixels(&self) -> Result<Vec<u8>, String> {
        let size = self.target.size();
        let row = (size.width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture"),
            size: u64::from(row) * u64::from(size.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        let mapped = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        let rows = mapped.chunks(row as usize);
        Ok(rows.flat_map(|r| r[..size.width as usize * 4].to_vec()).collect())
    }
}

/// Writes a picture, without its alpha: the window does not show it.
fn write_png(path: &std::path::Path, [width, height]: [u32; 2], pixels: &[u8]) -> Result<(), String> {
    let text = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = std::fs::File::create(path).map_err(|e| text(&e))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| text(&e))?;
    let rgb: Vec<u8> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    writer.write_image_data(&rgb).map_err(|e| text(&e))
}

/// Writes 16-bit stereo sound.
fn write_wav(path: &std::path::Path, rate: u32, samples: &[f32]) -> Result<(), String> {
    let bytes = samples.len() as u32 * 2;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    out.extend(rate.to_le_bytes());
    out.extend((rate * 4).to_le_bytes());
    out.extend(b"\x04\0\x10\0data");
    out.extend(bytes.to_le_bytes());
    for s in samples {
        out.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

/// The script while it runs.
struct Player {
    host: Host,
    steps: std::collections::VecDeque<Step>,
    /// Since when [`Step::Press`] presses.
    presses: Option<f64>,
    /// The step that waits, and since when.
    waits: Option<(Step, f64)>,
    out: PathBuf,
    shots: Vec<String>,
    done: Vec<String>,
}

impl Player {
    fn state(&self) -> Value {
        let mut state = self.host.state().status.json();
        state["time"] = json!(self.host.now());
        state
    }

    /// Carries out steps until one waits. False at the end of the script.
    fn go(&mut self) -> Result<bool, String> {
        loop {
            let now = self.host.now();
            if let Some((step, since)) = &self.waits {
                let over = match step {
                    Step::Sleep(time) => now - since >= *time,
                    Step::At(time) => now >= *time,
                    Step::Wait(conditions, timeout) => {
                        let state = self.state();
                        let holds = conditions.iter().all(|c| c.holds(&state));
                        if !holds && now - since > *timeout {
                            return Err(format!("{step:?} did not come true; the state is {state}"));
                        }
                        holds
                    }
                    _ => true,
                };
                if !over {
                    return Ok(true);
                }
                self.waits = None;
            }
            if !self.shots.is_empty() {
                return Ok(true);
            }
            let Some(step) = self.steps.pop_front() else {
                return Ok(false);
            };
            let host = self.host.clone();
            match step {
                Step::Key(key, down) => host.state_mut().key(key, down),
                Step::Type(c) => host.state_mut().character(c),
                Step::Focus(focused) => host.state_mut().focus(focused),
                Step::Click => host.state_mut().devices.clicks[0] = true,
                // the program has been started so
                Step::NoParticles => {}
                Step::Wheel(steps) => host.state_mut().wheel += steps,
                Step::Size(size) => host.state_mut().window = size,
                Step::Force(force) => host.state_mut().forced.push(force),
                Step::Shot(name) => self.shots.push(name),
                Step::Dump(name) => {
                    let text = serde_json::to_string_pretty(&self.state()).map_err(|e| e.to_string())?;
                    let path = self.out.join(format!("{name}.json"));
                    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
                }
                Step::Press(mut keys, gap, conditions) => {
                    let state = self.state();
                    if conditions.iter().all(|c| c.holds(&state)) {
                        self.presses = None;
                        continue;
                    }
                    if now - *self.presses.get_or_insert(now) > TIMEOUT {
                        return Err(format!("{conditions:?} did not come true; the state is {state}"));
                    }
                    let (key, typed) = keys[0];
                    keys.rotate_left(1);
                    let mut again = vec![Step::Key(key, true)];
                    again.extend(typed.map(Step::Type));
                    again.extend([Step::Sleep(PRESS), Step::Key(key, false), Step::Sleep(gap)]);
                    again.push(Step::Press(keys, gap, conditions));
                    again.into_iter().rev().for_each(|s| self.steps.push_front(s));
                }
                wait => self.waits = Some((wait, now)),
            }
        }
    }

    /// Whether a picture is wanted within the next second, as far as the script tells.
    fn needs_pictures(&self) -> bool {
        if !self.shots.is_empty() {
            return true;
        }
        let mut time = match &self.waits {
            Some((Step::Sleep(t), since)) => t - (self.host.now() - since),
            Some((Step::At(t), _)) => t - self.host.now(),
            _ => 0.0,
        };
        for step in &self.steps {
            match step {
                Step::Shot(_) => return time <= 1.0,
                Step::Sleep(t) => time += t,
                Step::Wait(..) | Step::At(_) | Step::Press(..) => return false,
                _ => {}
            }
        }
        false
    }
}

/// Plays a script to its end, or until the game is left. Returns a report.
pub fn run(script: Script) -> Result<Value, String> {
    let card = pollster::block_on(Card::open(script.size))?;
    run_on(card, script)
}

/// The same with a card of the caller.
pub fn run_on(card: Card, script: Script) -> Result<Value, String> {
    run_watched(card, script, 1, None, None)
}

/// The same; `seed` and `off` are those of [`Options`], `watch` looks at the game at the start of each pass.
pub fn run_watched(
    mut card: Card,
    script: Script,
    seed: u32,
    off: Option<Off>,
    watch: Option<Watch>,
) -> Result<Value, String> {
    let steps = parse(&script.text)?;
    std::fs::create_dir_all(&script.out).map_err(|e| format!("{}: {e}", script.out.display()))?;
    let renderer = OriginalRenderer::new(&card.device, &card.queue, FORMAT, script.files.get.clone());
    // the beats of the display, in counts of the processor's clock
    let beat = |n: i64| n * COUNTS / i64::from(script.refresh_rate);
    let host = Host::new(renderer, script.size, Time::Virtual(0.0), script.refresh_rate as i32);
    host.state_mut().watch = watch;
    let rate = if script.sound_rate == 0 {
        48_000
    } else {
        script.sound_rate
    };
    let speakers: SharedDevice = Arc::new(Mutex::new(Device::new(rate)));
    let options = Options {
        files: script.files,
        saves: script.saves,
        speakers: Speakers::Here(speakers.clone()),
        language: script.language,
        off,
        particles: !steps.contains(&Step::NoParticles),
        skip_intro: !script.intro,
        seed,
        devices: vec![DeviceInfo::xinput(0)],
        online: script.online,
    };
    let mut program = Program::new(host.clone(), options);
    let mut player = Player {
        host: host.clone(),
        steps: steps.into(),
        presses: None,
        waits: None,
        out: script.out.clone(),
        shots: Vec::new(),
        done: Vec::new(),
    };
    let path = script.out.join("way.jsonl");
    let file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut way = std::io::BufWriter::new(file);
    let mut last: Option<[i32; 7]> = None;
    let mut heard: Vec<f32> = Vec::new();
    let mut pictures = 0u64;
    let mut end = "script";
    let start = web_time::Instant::now();
    loop {
        if !player.go()? {
            break;
        }
        match program.poll() {
            Some(Ok(Exit::Quit)) => {
                end = "quit";
                break;
            }
            Some(Err(error)) => return Err(error),
            None => {}
        }
        let status: Status = host.state().status.clone();
        if last != Some(status.way()) {
            last = Some(status.way());
            let mut line = player.state();
            line.as_object_mut().map(|o| o.remove("cars"));
            writeln!(way, "{line}").map_err(|e| e.to_string())?;
        }
        let now = host.now();
        let next = match host.take_picture() {
            Some(picture) => {
                pictures += 1;
                match script.draw {
                    Draw::BeforeShots if !player.needs_pictures() => {}
                    Draw::None => player.shots.clear(),
                    _ => show(&host, &mut card, &mut player, &picture)?,
                }
                let counts = (now * COUNTS as f64).round() as i64 + WORK;
                if picture.at_once {
                    host.state_mut().time = Time::Virtual(counts as f64 / COUNTS as f64);
                    continue;
                }
                // the display takes the next picture at its next beat
                let mut n = counts * i64::from(script.refresh_rate) / COUNTS;
                while beat(n) <= counts {
                    n += 1;
                }
                beat(n) as f64 / COUNTS as f64
            }
            None => host.wake().max(now),
        };
        let next = if script.live {
            let real = start.elapsed().as_secs_f64();
            std::thread::sleep(std::time::Duration::from_secs_f64((next - real).max(0.0)));
            next.max(real)
        } else {
            next
        };
        host.state_mut().time = Time::Virtual(next);
        if script.sound_rate > 0 {
            let frames = (next * f64::from(rate)) as usize - heard.len() / 2;
            let from = heard.len();
            heard.resize(from + frames * 2, 0.0);
            let mut speakers = speakers.lock().unwrap_or_else(PoisonError::into_inner);
            speakers.render(&mut heard[from..]);
        }
    }
    way.flush().map_err(|e| e.to_string())?;
    let mut report = json!({
        "adapter": card.adapter, "end": end, "pictures": pictures, "shots": player.done, "state": player.state(),
    });
    if script.sound_rate > 0 {
        write_wav(&script.out.join("sound.wav"), rate, &heard)?;
        let power: f64 = heard.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
        let mean = power / heard.len().max(1) as f64;
        report["soundRmsDb"] = json!(10.0 * mean.max(1e-12).log10());
    }
    Ok(report)
}

fn show(host: &Host, card: &mut Card, player: &mut Player, picture: &Picture) -> Result<(), String> {
    let size = host.state().window;
    let old = card.target.size();
    if [old.width, old.height] != size {
        card.target = Card::target(&card.device, size);
    }
    host.draw(picture, &card.target.create_view(&Default::default()));
    card.device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| e.to_string())?;
    if !player.shots.is_empty() {
        let pixels = card.pixels()?;
        for name in std::mem::take(&mut player.shots) {
            write_png(&player.out.join(format!("{name}.png")), size, &pixels)?;
            player.done.push(name);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_read() {
        let steps = parse("key Return Up:1.5 # go\nwait module=19 ticks>=5 timeout=3; shot menu").unwrap();
        assert_eq!(steps[0], Step::Key(0x1c, true));
        assert_eq!(steps[1], Step::Type('\r'));
        assert_eq!(steps[6], Step::Sleep(1.5));
        let Step::Wait(conditions, timeout) = &steps[9] else {
            panic!("{steps:?}")
        };
        assert_eq!((conditions.len(), *timeout), (2, 3.0));
        assert!(conditions[1].holds(&json!({ "ticks": 6 })) && !conditions[0].holds(&json!({ "module": 1 })));
        assert_eq!(steps[10], Step::Shot("menu".to_owned()));
        assert!(parse("jump").is_err() && parse("key Nothing").is_err() && parse("size 3").is_err());
    }
}
