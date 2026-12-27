//! Pictures of the original on ways through the menus: made by `examples/menu_walk.rs`, compared by `tests/menus.rs`.
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::net::Ipv4Addr;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use fr3_audio::original::Off;
use fr3_audio::original::device::Device;
use fr3_input::DeviceInfo;
use fr3_net::Udp;
use fr3_play::files::GameFiles;
use fr3_play::gameflow::network::Settings;
use fr3_play::gameflow::pacing::COUNTS;
use fr3_play::gameflow::saves::SaveFile;
use fr3_play::gameflow::{Game, Options, Speakers};
use fr3_play::host::{Force, Host, Program, State, Time};
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::wgpu;
use fr3_vfs::DirVfs;

/// What a picture takes to be made, as in `fr3_play::capture` and `lockstep.py`.
const WORK: i64 = COUNTS / 10_000;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The games of this process, so that each has an address of its own.
static PLAYED: AtomicU8 = AtomicU8::new(0);

/// Every so many passes a picture is kept, and the first three of each page and of each view.
pub const EVERY: u32 = 10;
/// A picture is kept as the mean colours of so many boxes, across and down.
pub const BOXES: [usize; 2] = [32, 24];

/// The mean colours of the boxes of a picture, 0..=255. `at`: where red, green and blue are in a pixel of 4 bytes.
pub fn boxes(pixels: &[u8], [width, height]: [u32; 2], at: [usize; 3]) -> Vec<f32> {
    let (width, height) = (width as usize, height as usize);
    let mut sums = vec![0u32; BOXES[0] * BOXES[1] * 3];
    let mut counts = vec![0u32; BOXES[0] * BOXES[1]];
    for (y, row) in pixels.chunks_exact(width * 4).enumerate() {
        for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
            let k = y * BOXES[1] / height * BOXES[0] + x * BOXES[0] / width;
            counts[k] += 1;
            for c in 0..3 {
                sums[k * 3 + c] += u32::from(pixel[at[c]]);
            }
        }
    }
    let mean = |(i, &sum): (usize, &u32)| sum as f32 / counts[i / 3] as f32;
    sums.iter().enumerate().map(mean).collect()
}

/// The graphics card and the last picture of the port.
pub struct Card {
    device: wgpu::Device,
    queue: wgpu::Queue,
    size: [u32; 2],
    target: wgpu::Texture,
}

impl Card {
    pub fn open([width, height]: [u32; 2]) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).map_err(|e| e.to_string())?;
        let (device, queue) = pollster::block_on(fr3_play::window::request_device(&adapter))?;
        let target = device.create_texture(&wgpu::TextureDescriptor {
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
        });
        Ok(Self {
            device,
            queue,
            size: [width, height],
            target,
        })
    }

    pub fn pixels(&self) -> Result<Vec<u8>, String> {
        let [width, height] = self.size;
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * height),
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
            self.target.size(),
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let wait = wgpu::PollType::wait_indefinitely();
        self.device.poll(wait).map_err(|e| e.to_string())?;
        let mapped = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        Ok(mapped
            .chunks(row as usize)
            .flat_map(|r| r[..width as usize * 4].to_vec())
            .collect())
    }
}

/// Plays the game for the two closures: `wanted` tells whether the next picture is to be drawn, `watch` gets the last one that was drawn (empty before
/// the first) at the start of each pass and says whether to go on. `head`: refresh rate, seed, language.
pub fn play(
    card: &Card,
    game: &Path,
    save: &Path,
    [hz, seed, language]: [u32; 3],
    wanted: impl Fn() -> bool,
    mut watch: impl FnMut(&Game, &[u8]) -> bool + 'static,
) -> Result<(), String> {
    let mut files = GameFiles::from_vfs(DirVfs::open(game).map_err(|e| format!("{}: {e}", game.display()))?);
    // the original finds no way to play a film here and goes on at once
    let all = files.get.clone();
    files.get = Arc::new(move |path: &str| all(path).filter(|_| !path.to_ascii_lowercase().ends_with(".wmv")));
    let renderer = OriginalRenderer::new(&card.device, &card.queue, FORMAT, files.get.clone());
    let host = Host::new(renderer, card.size, Time::Virtual(0.0), hz as i32);
    let (shown, over) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(false)));
    let (last, end) = (shown.clone(), over.clone());
    host.state_mut().watch = Some(Box::new(move |game: &Game| {
        if !end.get() {
            end.set(!watch(game, &last.borrow()));
        }
    }));
    let options = Options {
        files,
        saves: Box::new(SaveFile::at(save)),
        speakers: Speakers::Here(Arc::new(Mutex::new(Device::new(48_000)))),
        language: language as i32,
        off: Some(Off::Everything),
        skip_intro: true,
        seed,
        devices: vec![DeviceInfo::xinput(0)],
        online: Settings {
            network: Udp {
                address: Ipv4Addr::new(127, 78, 0, PLAYED.fetch_add(1, Relaxed) + 1),
                broadcast: None,
            },
            ..Settings::default()
        },
        particles: true,
    };
    let mut program = Program::new(host.clone(), options);
    let beat = |n: i64| n * COUNTS / i64::from(hz);
    while !over.get() {
        match program.poll() {
            Some(Ok(_)) => break,
            Some(Err(error)) => return Err(error),
            None => {}
        }
        let now = host.now();
        let next = match host.take_picture() {
            Some(picture) => {
                if wanted() {
                    host.draw(&picture, &card.target.create_view(&Default::default()));
                    *shown.borrow_mut() = card.pixels()?;
                } else if let Some(race) = picture.race.as_ref().filter(|_| picture.new_step) {
                    // water and signs go on with the pictures, also when nobody looks
                    let eye = race.first_eye.unwrap_or(race.views[0].camera.pos);
                    let mut state = host.state_mut();
                    if let Some(world) = state.renderer.world_mut() {
                        world.animate(race.animation_dt, [eye.x, eye.y, eye.z]);
                    }
                }
                let counts = (now * COUNTS as f64).round() as i64 + WORK;
                if picture.at_once {
                    host.state_mut().time = Time::Virtual(counts as f64 / COUNTS as f64);
                    continue;
                }
                // the display takes the next picture at its next beat
                let mut n = counts * i64::from(hz) / COUNTS;
                while beat(n) <= counts {
                    n += 1;
                }
                beat(n) as f64 / COUNTS as f64
            }
            None => host.wake().max(now),
        };
        host.state_mut().time = Time::Virtual(next);
    }
    Ok(())
}

/// How fast a car is that is put on the track, m/s.
pub const SPEED: f32 = 40.0;

/// Kinds of [`Recording::events`].
#[allow(missing_docs)]
pub mod kind {
    pub const UP: u32 = 0;
    pub const DOWN: u32 = 1;
    pub const CHARACTER: u32 = 2;
    pub const WHEEL: u32 = 3;
    pub const WON: u32 = 4;
    pub const FINISHED: u32 = 5;
    pub const PLACE: u32 = 6;
    pub const FOCUS: u32 = 7;
    pub const WAY: u32 = 8;
    pub const CLICK: u32 = 9;
}

/// Lets an event of a recording happen.
pub fn event(state: &mut State, kind: u32, value: u32) {
    match kind {
        kind::UP | kind::DOWN => state.key(value as u8, kind == kind::DOWN),
        kind::CHARACTER => state.character(char::from_u32(value).unwrap()),
        kind::FOCUS => state.focus(value != 0),
        kind::CLICK => state.devices.clicks[usize::from(value != 1)] = true,
        kind::WHEEL => state.wheel += f32::from_bits(value),
        kind::WAY => state.forced.push(Force::Way(f32::from_bits(value), SPEED)),
        kind::WON => state.forced.push(Force::Won(value as i32)),
        kind::FINISHED => state.forced.push(Force::Finished(value as i32)),
        _ => state.forced.push(Force::Place(value as i32)),
    }
}

/// What the original showed on a way.
#[derive(Clone, Debug, Default)]
pub struct Recording {
    /// Refresh rate, seed of its generators, language, width, height.
    pub head: [u32; 5],
    /// What the player did: pass, [`kind`], value.
    pub events: Vec<[u32; 3]>,
    /// The save file at the start.
    pub save: Vec<u8>,
    /// Pass, module and the boxes.
    pub pictures: Vec<(u32, u32, Vec<u8>)>,
}

impl Recording {
    /// The bytes of a file. A picture is kept as its difference from the one before.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let word = |v: u32, out: &mut Vec<u8>| out.extend(v.to_le_bytes());
        self.head.iter().for_each(|&v| word(v, &mut out));
        word(self.events.len() as u32, &mut out);
        self.events.iter().flatten().for_each(|&v| word(v, &mut out));
        word(self.save.len() as u32, &mut out);
        out.extend(&self.save);
        let mut before = vec![0; BOXES[0] * BOXES[1] * 3];
        for (pass, module, boxes) in &self.pictures {
            word(*pass, &mut out);
            word(*module, &mut out);
            out.extend(boxes.iter().zip(&before).map(|(a, b): (&u8, &u8)| a.wrapping_sub(*b)));
            before.clone_from(boxes);
        }
        out
    }

    /// Reads an unpacked file.
    pub fn read(bytes: &[u8]) -> Self {
        let mut rest = bytes;
        let mut take = |n: usize| {
            let (part, more) = rest.split_at(n.min(rest.len()));
            rest = more;
            part
        };
        let number = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
        let head = std::array::from_fn(|_| number(take(4)));
        let count = number(take(4));
        let events = (0..count).map(|_| std::array::from_fn(|_| number(take(4)))).collect();
        let length = number(take(4)) as usize;
        let save = take(length).to_vec();
        let mut pictures = Vec::new();
        let mut before = vec![0u8; BOXES[0] * BOXES[1] * 3];
        loop {
            let at = take(4);
            if at.is_empty() {
                break;
            }
            let (pass, module) = (number(at), number(take(4)));
            let difference = take(before.len());
            before
                .iter_mut()
                .zip(difference)
                .for_each(|(b, d)| *b = b.wrapping_add(*d));
            pictures.push((pass, module, before.clone()));
        }
        Self {
            head,
            events,
            save,
            pictures,
        }
    }
}
