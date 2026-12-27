//! Whole careers in the port and in the running original. `scripts/reference/probes/career_walk.py` starts the original with the clock of `lockstep.py`; this
//! program plays a plan (`tests/career/mod.rs`) in the port, gives the original the same keys, puts the same cars near the finish and changes results in the same
//! way, and compares after every pass: gameflow, clocks, generators, and all that the save file would hold (the 223 pieces of memory that the original has
//! registered for it: profiles, results, points, rating, records, cup in progress, unlocks). In a race it compares every bit of the race, every --every passes, and
//! of the pages the finished picture that the driver looks at.
//!
//! ```sh
//! career_walk --plan FILE --out DIR [--save FILE] [--pid PID --draws A:OLD:NEW,.. ] [--every 30] [--record FILE] [--blind] [--drawn]
//! ```
//! Without --pid the port alone, with its pictures. --drawn: the port draws every picture, not only those that are looked at, so that water, fans and moving textures
//! behind the pages stand as in the original.

#[cfg(target_os = "linux")]
#[path = "../tests/career/mod.rs"]
mod career;
#[cfg(target_os = "linux")]
#[path = "../tests/lockstep/mod.rs"]
mod lockstep;
#[cfg(target_os = "linux")]
#[path = "../../fr3-sim/tests/race/mod.rs"]
mod race;
#[cfg(target_os = "linux")]
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    if let Err(error) = linux::main() {
        eprintln!("career_walk: {error}");
        std::process::exit(1);
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs::File;
    use std::os::unix::fs::FileExt;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::time::Duration;

    use crate::career::{Story, Walker, career_bytes, options, play};
    use crate::{lockstep, race};
    use fr3_base::mem::{Error, Image, Loader};
    use fr3_base::num::wrap01;
    use fr3_base::r;
    use fr3_play::gameflow::Game;
    use fr3_play::gameflow::pacing::COUNTS;
    use fr3_play::host::{Force, Host, Time};
    use fr3_render::pipeline::OriginalRenderer;
    use fr3_render::wgpu;
    use fr3_sim::World;
    use fr3_sim::track::line;
    use fr3_sim::world::effects::ParticleId;

    const CAVE: u32 = 0x8f_dc00;
    /// Behind the end of the program's code: free, and may be executed.
    const FREE: u32 = 0x54_1700;
    const FLOW: u32 = 0x59_17b4;
    const SESSION: u32 = 0x59_2278;
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
    const SIZE: [u32; 2] = [640, 480];

    /// Memory of the original, which stands before a pass of its main loop.
    struct Original {
        file: File,
        pid: u32,
        ranges: Vec<(u32, u32)>,
        /// Methods of Direct3D that draw: where, and what stands there with and without drawing.
        draws: Vec<[u32; 3]>,
        drawing: bool,
        first_picture: u32,
    }

    impl Original {
        fn bytes(&self, at: u32, len: usize) -> Vec<u8> {
            let mut out = vec![0; len];
            let done = self.file.read_at(&mut out, u64::from(at)).unwrap_or(0);
            out.truncate(done);
            out
        }

        fn u32(&self, at: u32) -> u32 {
            let b = self.bytes(at, 4);
            u32::from_le_bytes(
                b.try_into()
                    .unwrap_or_else(|_| panic!("the original has no memory at {at:#x}")),
            )
        }

        fn write(&self, at: u32, words: &[u32]) {
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            self.put(at, &bytes);
        }

        fn put(&self, at: u32, bytes: &[u8]) {
            self.file.write_at(bytes, u64::from(at)).expect("the original is gone");
        }

        fn wait(&self, what: &str, done: impl Fn() -> bool) -> Result<(), String> {
            let since = std::time::Instant::now();
            while !done() {
                std::thread::sleep(Duration::from_micros(50));
                if since.elapsed().as_secs() > 90 || !Path::new(&format!("/proc/{}", self.pid)).exists() {
                    return Err(format!("the original does not finish its {what}"));
                }
            }
            Ok(())
        }

        fn pass(&self) -> Result<(), String> {
            let before = self.u32(CAVE + 4);
            self.write(CAVE, &[1]);
            self.wait("pass", || self.u32(CAVE + 4) != before)
        }

        /// Calls a function of the program: EAX, EDX.
        fn call(&self, function: u32, registers: [u32; 2]) -> Result<(), String> {
            self.write(CAVE + 0xc, &[function, registers[0], registers[1], 0, 0]);
            self.write(CAVE + 8, &[1]);
            self.wait("call", || self.u32(CAVE + 8) == 0)
        }

        /// B, G, R, X of what was drawn last.
        fn picture(&self) -> Result<Vec<u8>, String> {
            self.call(self.u32(CAVE + 0x7c), [0; 2])?;
            let (pitch, bits) = (self.u32(CAVE + 0x74), self.u32(CAVE + 0x78));
            let all = self.bytes(bits, (pitch * SIZE[1]) as usize);
            Ok(all
                .chunks(pitch as usize)
                .flat_map(|r| r[..SIZE[0] as usize * 4].to_vec())
                .collect())
        }

        fn draw(&mut self, on: bool) {
            if on != self.drawing {
                for &[at, with, without] in &self.draws {
                    self.write(at, &[if on { with } else { without }]);
                }
                self.drawing = on;
            }
        }

        /// Driver models of the race: the argument of the functions that place cars, slot in the grid, car.
        fn cars(&self) -> Vec<(u32, u32, u32)> {
            let mut out = Vec::new();
            let mut item = self.u32(self.u32(0x59_4af0) + 0x10);
            while item != 0 {
                let model = self.u32(item + 0x20);
                let slot = u32::from(self.bytes(self.u32(item + 0x20), 1)[0]);
                out.push((item + 0x20, slot, self.u32(self.u32(model + 0xc) + 4)));
                item = self.u32(item + 0x10);
            }
            out
        }

        /// What [`Force`] is in the port.
        fn force(&self, force: Force, world: Option<&World>) -> Result<(), String> {
            let results = self.u32(FLOW) + 0xc44;
            match force {
                Force::Won(v) => self.write(results, &[v as u32]),
                Force::Finished(v) => self.write(results + 4, &[v as u32]),
                Force::Place(place) => {
                    let race = self.u32(self.u32(SESSION) + 4);
                    let own = self.u32(self.u32(race + 0x1b4) + 4) + 0x1d8;
                    let now = self.bytes(own, 1);
                    let place = place as u8;
                    for car in self.cars() {
                        if now[0] != place && self.bytes(car.2 + 0x1d8, 1)[0] == place {
                            self.put(car.2 + 0x1d8, &now);
                        }
                    }
                    self.put(own, &[place]);
                }
                Force::Put(slot, laps, speed) => {
                    // 0x50b1f0(model; laps, lateral, direction, velocity)
                    let line = &world.ok_or("no race")?.line;
                    let along = line::forward(line, wrap01(laps));
                    let velocity = along.times(r(speed));
                    let (a, numbers) = (FREE, FREE + 0x40);
                    let mut code = Vec::new();
                    for word in (0..4u32).rev() {
                        code.extend([0xff, 0x35]);
                        code.extend((numbers + 4 * word).to_le_bytes());
                    }
                    code.extend([0xba, 0xf0, 0xb1, 0x50, 0x00, 0xff, 0xd2, 0xc3]);
                    self.put(a, &code);
                    self.write(numbers, &[laps.to_bits(), 0, numbers + 0x10, numbers + 0x20]);
                    self.write(numbers + 0x10, &[along.x, along.y, along.z].map(f32::to_bits));
                    self.write(numbers + 0x20, &[velocity.x, velocity.y, velocity.z].map(f32::to_bits));
                    let car = (self.cars().into_iter()).find(|c| c.1 as usize == slot);
                    self.call(a, [car.ok_or("no such car")?.0, 0])?;
                }
                _ => return Err(format!("{force:?} is not known")),
            }
            Ok(())
        }

        /// All that the save file gets, piece by piece (0x8e1d40: address, size, name).
        fn career(&self) -> Vec<u8> {
            let count = self.u32(0x59_2658) as usize;
            let table = self.bytes(0x8e_1d40, 12 * count);
            let mut out = Vec::with_capacity(340_000);
            for piece in table.as_chunks::<12>().0 {
                let word = |i: usize| u32::from_le_bytes(piece[i..i + 4].try_into().unwrap());
                out.extend(&piece[8..12]);
                out.extend(&piece[4..8]);
                out.extend(self.bytes(word(0), word(4) as usize));
            }
            out
        }

        fn world(&mut self) -> Result<World, String> {
            if !self.ranges.is_empty() {
                match World::load(&self.image(&self.ranges)) {
                    Err(Error::Missing { .. }) => {}
                    other => return other.map_err(|e| e.to_string()),
                }
            }
            let image = self.image(&self.whole()?);
            let mut loader = Loader::remembering(&image);
            let world = World::load_from(&mut loader).map_err(|e| e.to_string())?;
            let mut all = std::mem::take(&mut self.ranges);
            all.extend(loader.touched());
            all.sort_unstable();
            for (at, len) in all {
                match self.ranges.last_mut() {
                    Some((from, n)) if at <= *from + *n => *n = (*n).max(at + len - *from),
                    _ => self.ranges.push((at, len)),
                }
            }
            Ok(world)
        }

        fn image(&self, ranges: &[(u32, u32)]) -> Image {
            let mut image = Image::new();
            for &(at, len) in ranges {
                let bytes = self.bytes(at, len as usize);
                if bytes.len() == len as usize {
                    image.write(at, &bytes);
                }
            }
            image
        }

        /// All that the program can write, but for what is too large for its own data.
        fn whole(&self) -> Result<Vec<(u32, u32)>, String> {
            let maps = std::fs::read_to_string(format!("/proc/{}/maps", self.pid)).map_err(|e| e.to_string())?;
            let mut out: Vec<(u32, u32)> = Vec::new();
            for line in maps.lines() {
                let mut words = line.split_whitespace();
                let (Some(range), Some(how)) = (words.next(), words.next()) else {
                    continue;
                };
                let ends: Vec<u64> = range
                    .split('-')
                    .filter_map(|x| u64::from_str_radix(x, 16).ok())
                    .collect();
                let [from, to] = ends[..] else { continue };
                if !how.starts_with("rw") || to >= 0x8000_0000 || to - from > 0x500_0000 {
                    continue;
                }
                let (from, len) = (from as u32, (to - from) as u32);
                match out.last_mut() {
                    Some((at, n)) if *at + *n == from => *n += len,
                    _ => out.push((from, len)),
                }
            }
            Ok(out)
        }

        /// The same numbers as [`lockstep::numbers`].
        fn numbers(&self) -> lockstep::Numbers {
            let g = self.u32(FLOW);
            let session = self.u32(SESSION);
            let race = if session == 0 { 0 } else { self.u32(session + 4) };
            let bits = |at: u32| i64::from(self.u32(at));
            let whole = |at: u32| i64::from(self.u32(at) as i32);
            // the rewards are one stage in the port
            let stage = match self.u32(g + 0xba0) {
                3 | 4 | 0x15 | 0x17 => 2,
                stage => stage,
            };
            vec![
                ("stage", i64::from(stage)),
                ("module", whole(g + 0xba8)),
                ("depth", whole(g + 0xbfc)),
                ("raceState", whole(g + 0xc10)),
                ("kind", whole(g + 0xb90)),
                ("single", whole(g + 0xb98)),
                ("race", i64::from(race != 0)),
                ("demo", i64::from(self.u32(0x8d_9780) != 0)),
                ("profile", whole(0x8d_9830)),
                ("counts", bits(CAVE + 0x30) | bits(CAVE + 0x34) << 32),
                ("pictures", bits(CAVE + 0x68) - i64::from(self.first_picture)),
                ("gameTime", bits(0x59_17c4)),
                ("tickDt", bits(0x8e_3550)),
                ("frameDt", bits(0x58_79f4)),
                ("start", bits(0x8e_3548)),
                ("rng.game", bits(0x59_2620)),
                ("rng.app", bits(0x59_261c)),
                ("rng.engine", bits(0x58_f3d4)),
                ("rng.particles", bits(0x89_9220) & 0xffff),
            ]
        }

        /// Both begin with the same clock.
        fn begin(&mut self, game: &Game) {
            let counts = (game.host().now() * COUNTS as f64).round() as u64;
            let words = |v: u64| [v as u32, (v >> 32) as u32];
            self.write(CAVE + 0x30, &words(counts));
            self.write(CAVE + 0x38, &words(0));
            self.write(0x5a_d1f8, &words(counts));
            self.write(0x58_7a00, &[(counts / 10_000) as u32]);
            self.write(
                0x5a_d208,
                &[(counts / 10_000) as u32, counts as u32, (counts >> 32) as u32],
            );
            self.write(0x5a_d200, &[COUNTS as u32, 0]);
            self.first_picture = self.u32(CAVE + 0x68);
        }

        /// Loading takes its time: both go on from the same moment.
        fn set_back(&self, late: i64) {
            let long = |at: u32| i64::from(self.u32(at)) | i64::from(self.u32(at + 4)) << 32;
            let words = |v: i64| [v as u32, (v >> 32) as u32];
            for at in [CAVE + 0x30, 0x5a_d1f8, 0x5a_d20c, self.u32(CAVE + 0x6c)] {
                self.write(at, &words(long(at) - late));
            }
            self.write(CAVE + 0x38, &[0, 0]);
            self.write(CAVE + 0x48, &[0]);
            self.write(0x58_7a00, &[(long(0x5a_d1f8) / 10_000) as u32]);
            self.write(0x5a_d208, &[(long(0x5a_d20c) / 10_000) as u32]);
        }
    }

    /// The graphics card.
    struct Card {
        device: wgpu::Device,
        queue: wgpu::Queue,
        target: wgpu::Texture,
    }

    impl Card {
        fn open() -> Result<Self, String> {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
            let adapter =
                pollster::block_on(instance.request_adapter(&Default::default())).map_err(|e| e.to_string())?;
            let (device, queue) = pollster::block_on(fr3_play::window::request_device(&adapter))?;
            let target = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: SIZE[0],
                    height: SIZE[1],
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
            Ok(Self { device, queue, target })
        }

        fn pixels(&self) -> Result<Vec<u8>, String> {
            // 640 pixels are whole rows of a buffer
            let row = SIZE[0] * 4;
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(row * SIZE[1]),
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
            Ok(mapped.to_vec())
        }
    }

    /// Original, port and the difference times 8 side by side.
    fn write_pictures(path: &Path, port: &[u8], original: Option<&[u8]>) -> Result<(), String> {
        let columns = if original.is_some() { 3 } else { 1 };
        let mut rgb = Vec::new();
        for y in 0..SIZE[1] as usize {
            let row = |all: &[u8]| all[y * SIZE[0] as usize * 4..][..SIZE[0] as usize * 4].to_vec();
            let p = row(port);
            if let Some(o) = original.map(row) {
                rgb.extend(o.chunks(4).flat_map(|o| [o[2], o[1], o[0]]));
                rgb.extend(p.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
                let d = |a: u8, b: u8| a.abs_diff(b).saturating_mul(8);
                rgb.extend(
                    p.chunks(4)
                        .zip(o.chunks(4))
                        .flat_map(|(p, o)| [d(p[0], o[2]), d(p[1], o[1]), d(p[2], o[0])]),
                );
            } else {
                rgb.extend(p.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
            }
        }
        let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SIZE[0] * columns, SIZE[1]);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgb).map_err(|e| e.to_string())
    }

    /// `a[3].b: 1 2` becomes `a[].b`.
    fn kind(line: &str) -> String {
        let path = line.split(": ").next().unwrap_or(line);
        path.split('[')
            .map(|part| {
                part.split_once(']')
                    .map_or(part.to_owned(), |(_, rest)| format!("[]{rest}"))
            })
            .collect()
    }

    /// Fresh memory, and what only the renderer or the effects know; `lockstep.rs` looks at the effects.
    fn is_nothing(line: &str) -> bool {
        let fresh = line.ends_with(" -1998397200000000000") || line.ends_with(" 3722304989");
        fresh
            || ["effects.", "rng.blur", "flow.stage"]
                .iter()
                .any(|p| line.starts_with(p))
    }

    /// Particles have other places in the pool, which goes on from race to race in the original.
    fn tidy(w: &mut World) {
        let p = &mut w.effects.particles;
        let dead = std::mem::take(&mut p.pool);
        for id in p.groups.iter_mut().flat_map(|g| g.particles.iter_mut().flatten()) {
            p.pool.push(dead[id.i()].clone());
            *id = ParticleId::new(p.pool.len() - 1);
        }
        for (i, id) in p.free.iter_mut().enumerate() {
            *id = ParticleId::new(p.pool.len() + i);
        }
    }

    struct Watcher {
        walker: Walker,
        original: Option<Original>,
        started: bool,
        story: Story,
        out: PathBuf,
        every: u32,
        pass: u32,
        way: Vec<i64>,
        before: Vec<i64>,
        raced: bool,
        put: bool,
        first_picture: u64,
        look: Option<String>,
        looked: u32,
        /// Kinds of differences: how often, first pass, first line.
        differences: BTreeMap<String, (u32, u32, String)>,
        now: BTreeSet<String>,
        worlds: u32,
        careers: u32,
        pictures: [u32; 2],
        failed: Option<String>,
        blind: bool,
    }

    impl Watcher {
        fn note(&mut self, line: &str, seen: &mut BTreeSet<String>) {
            let kind = kind(line);
            let first = (0, self.pass, line.to_owned());
            self.differences.entry(kind.clone()).or_insert(first).0 += 1;
            if !self.now.contains(&kind) && seen.insert(kind.clone()) {
                println!("pass {}: {line}", self.pass);
            }
            seen.insert(kind);
        }

        fn watch(&mut self, game: &Game, port: &[u8]) -> Result<(), String> {
            self.pass += 1;
            let mut kinds = BTreeSet::new();
            if self.pass == 1 {
                self.first_picture = game.host().state().pictures;
            }
            let mut got = lockstep::numbers(game, game.host().state().pictures - self.first_picture);
            got.retain(|n| n.0 != "messages");
            let way: Vec<i64> = got[..9].iter().map(|n| n.1).collect();
            if way != self.way {
                println!("pass {} at {:.2} s: {way:?}", self.pass, game.host().now());
                self.way.clone_from(&way);
                if let Some(w) = game.world().filter(|_| got[1].1 == 58) {
                    let places: Vec<_> = w.cars.iter().map(|c| c.place).collect();
                    let r = &w.flow.results;
                    println!(
                        "results: won {} finished {:?} places by grid {places:?} best lap {}",
                        r.won, r.finished, w.cars[0].best_lap
                    );
                }
            }
            // every page and every event, and now and then
            // a car that was just put somewhere else is not where the port has seen it last
            let put = std::mem::take(&mut self.put);
            let paged =
                self.raced != game.world().is_some() || way != self.before || self.pass.is_multiple_of(self.every);
            self.before = way.clone();
            if let Some(mut original) = self.original.take() {
                if self.started {
                    original.pass()?;
                } else {
                    original.begin(game);
                    self.started = true;
                }
                let mut have = original.numbers();
                let of =
                    |numbers: &lockstep::Numbers, name: &str| numbers.iter().find(|n| n.0 == name).map_or(0, |n| n.1);
                let late = of(&have, "counts") - of(&got, "counts");
                if late != 0 && of(&have, "start") == 0 && of(&got, "start") == 0 {
                    original.set_back(late);
                    have.iter_mut().filter(|n| n.0 == "counts").for_each(|n| n.1 -= late);
                }
                if self.pass > 1 {
                    for (a, b) in got.iter().zip(&have).filter(|(a, b)| a != b) {
                        self.note(&format!("{}: {} {}", a.0, a.1, b.1), &mut kinds);
                    }
                    if got[..2] != have[..2] {
                        return Err(format!(
                            "the port is at {:?}, the original at {:?}",
                            &got[..4],
                            &have[..4]
                        ));
                    }
                }
                if paged || self.look.is_some() {
                    self.careers += 1;
                    let own = career_bytes(game);
                    let theirs = original.career();
                    if theirs != own && self.pass > 1 {
                        for line in pieces(&own, &theirs) {
                            self.note(&line, &mut kinds);
                        }
                    }
                }
                if let Some(world) = game.world() {
                    // at once when something is wrong: the race tells more
                    if !self.raced || !kinds.is_empty() || world.ticks.is_multiple_of(u64::from(self.every)) {
                        self.worlds += 1;
                        match original.world() {
                            Ok(mut want) => {
                                race::renumber(&mut want, &world.db);
                                let mut own = world.clone();
                                [&mut own, &mut want].into_iter().for_each(tidy);
                                let lines = race::compare(&own, &want, &[]);
                                if kinds.contains("rng.particles") {
                                    let effects = lines
                                        .iter()
                                        .filter(|l| l.starts_with("effects.") && !l.contains("Some(particle"));
                                    effects.take(40).for_each(|l| println!("   {l}"));
                                }
                                for line in lines
                                    .iter()
                                    .filter(|l| !is_nothing(l) && !(put && l.contains(".visible")))
                                {
                                    self.note(line, &mut kinds);
                                }
                            }
                            Err(error) => self.note(&format!("no world: {error}"), &mut kinds),
                        }
                    }
                } else {
                    original.ranges.clear();
                }
                self.original = Some(original);
            }
            if let Some(world) = game.world().filter(|_| !self.raced) {
                let line = lockstep::race_line(world);
                println!("race: {line}");
                self.story.races.push(line);
            }
            self.raced = game.world().is_some();
            self.story.pass(&got);
            let over: Vec<_> = self.now.difference(&kinds).cloned().collect();
            if !over.is_empty() {
                println!("pass {}: equal again: {}", self.pass, over.join(", "));
            }
            self.now = kinds;
            if self.differences.len() > 200 {
                return Err("too many kinds of differences".to_owned());
            }

            let acts = self.walker.pass(game);
            // the picture of the last of its passes
            if let Some(name) = self.look.take().filter(|n| acts.look.as_ref() != Some(n)) {
                self.looked += 1;
                let path = self.out.join(format!("{:04}_{name}.png", self.looked));
                match &mut self.original {
                    Some(original) => {
                        let picture = original.picture()?;
                        original.draw(false);
                        let far = |least: u8| {
                            let pairs = port.chunks(4).zip(picture.chunks(4));
                            pairs
                                .filter(|(p, o)| (0..3).any(|i| p[i].abs_diff(o[2 - i]) > least))
                                .count()
                        };
                        let (near, far) = (far(2), far(16));
                        self.pictures[0] += 1;
                        self.pictures[1] += u32::from(near == 0);
                        if near > 0 {
                            println!(
                                "pass {} picture {}: {near} pixels differ, {far} by more than 16",
                                self.pass,
                                path.display()
                            );
                            write_pictures(&path, port, Some(&picture))?;
                        }
                    }
                    None => write_pictures(&path, port, None)?,
                }
            }
            if acts.look.is_some() && !self.blind {
                self.look = acts.look;
                if let Some(o) = &mut self.original {
                    o.draw(true);
                }
            }
            if let Some(line) = acts.done {
                println!("pass {} == done: {line}", self.pass);
                self.story.end(&line, &career_bytes(game));
            }
            let mut state = game.host().state_mut();
            for &force in &acts.forces {
                if matches!(force, Force::Put(..)) {
                    self.put = true;
                    println!("pass {}: {force:?}", self.pass);
                }
                if let Some(o) = &self.original {
                    o.force(force, game.world())?;
                }
                state.forced.push(force);
            }
            for &(key, down) in &acts.keys {
                state.key(key, down);
            }
            if let Some(o) = &self.original {
                let bytes: Vec<u8> = state.keys().iter().map(|&k| if k { 0x80 } else { 0 }).collect();
                o.put(0x8b_3000, &bytes);
            }
            Ok(())
        }
    }

    /// Where two states of the career differ, by the number of the piece and the place in it.
    fn pieces(a: &[u8], b: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        let (mut at, mut number) = (0, 0);
        while at + 8 <= a.len().min(b.len()) {
            let size = u32::from_le_bytes(a[at + 4..at + 8].try_into().unwrap()) as usize;
            if a[at..at + 8] != b[at..at + 8] {
                out.push(format!("career piece {number} is another one: - -"));
                break;
            }
            let (x, y) = (&a[at + 8..][..size], &b[at + 8..][..size]);
            if let Some(i) = x.iter().zip(y).position(|(x, y)| x != y) {
                let n = x.iter().zip(y).filter(|(x, y)| x != y).count();
                let word = i / 4 * 4;
                let show = |v: &[u8]| format!("{:02x?}", &v[word..(word + 8).min(size)]);
                let slot = if number < 4 {
                    "global".to_owned()
                } else {
                    format!("slot {} part {}", (number - 4) / 69, (number - 4) % 69)
                };
                out.push(format!(
                    "career {slot} piece {number}: {n} bytes from {i}: {} {}",
                    show(x),
                    show(y)
                ));
            }
            at += 8 + size;
            number += 1;
        }
        out
    }

    pub fn main() -> Result<(), String> {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let text = |name: &str| {
            let at = arguments.iter().position(|a| a == name)?;
            arguments.get(at + 1).cloned()
        };
        let out = PathBuf::from(text("--out").ok_or("--out DIR")?);
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let path = text("--plan").ok_or("--plan FILE")?;
        let plan = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let save = out.join("autosave.port");
        let _ = std::fs::remove_file(&save);
        let start = text("--save");
        if let Some(from) = &start {
            std::fs::copy(from, &save).map_err(|e| format!("{from}: {e}"))?;
        }
        let blind = arguments.iter().any(|a| a == "--blind");
        let drawn = arguments.iter().any(|a| a == "--drawn");
        let hex = |t: &str| u32::from_str_radix(t, 16).map_err(|e| format!("{t}: {e}"));
        let original = match text("--pid") {
            None => None,
            Some(pid) => {
                let file = (File::options().read(true).write(true))
                    .open(format!("/proc/{pid}/mem"))
                    .map_err(|e| format!("process {pid}: {e}"))?;
                let mut draws = Vec::new();
                for d in text("--draws").ok_or("--draws")?.split(',') {
                    let words = d.split(':').map(hex).collect::<Result<Vec<_>, _>>()?;
                    draws.push(words.try_into().map_err(|_| "--draws A:OLD:NEW".to_owned())?);
                }
                Some(Original {
                    file,
                    pid: pid.parse().map_err(|_| "--pid")?,
                    ranges: Vec::new(),
                    draws,
                    drawing: false,
                    first_picture: 0,
                })
            }
        };
        let seed = original.as_ref().map_or(1, |o| o.u32(0x59_261c));
        let mut walker = Walker::new(&plan)?;
        walker.blind = blind;
        let card = Card::open()?;
        let game = text("--game").unwrap_or("../game".to_owned());
        let files = lockstep::files(game.as_ref());
        let renderer = OriginalRenderer::new(&card.device, &card.queue, FORMAT, files.get.clone());
        let host = Host::new(renderer, SIZE, Time::Virtual(0.0), 60);
        let shown: Rc<RefCell<Vec<u8>>> = Rc::default();
        let watcher = Rc::new(RefCell::new(Watcher {
            walker,
            original,
            started: false,
            story: Story::new(plan, seed),
            out: out.clone(),
            every: text("--every").map_or(30, |t| t.parse().expect("a number")),
            pass: 0,
            way: Vec::new(),
            before: Vec::new(),
            raced: false,
            put: false,
            first_picture: 0,
            look: None,
            looked: 0,
            differences: BTreeMap::new(),
            now: BTreeSet::new(),
            worlds: 0,
            careers: 0,
            pictures: [0; 2],
            failed: None,
            blind,
        }));
        let (watching, last) = (watcher.clone(), shown.clone());
        host.state_mut().watch = Some(Box::new(move |game: &Game| {
            let mut w = watching.borrow_mut();
            if w.failed.is_none()
                && let Err(error) = w.watch(game, &last.borrow())
            {
                println!("pass {}: {error}", w.pass);
                w.failed = Some(error);
            }
        }));
        play(
            &host,
            options(files, &save, seed),
            &|| !watcher.borrow().walker.ended() && watcher.borrow().failed.is_none(),
            &mut |picture| {
                let look = watcher.borrow().look.is_some();
                if look || drawn {
                    host.draw(picture, &card.target.create_view(&Default::default()));
                }
                if look {
                    *shown.borrow_mut() = card.pixels()?;
                }
                Ok(())
            },
        )?;
        let w = watcher.borrow();
        println!(
            "{} passes, {} races, {} worlds, {} careers, {} pictures, {} of them equal within 2 of 255; differences:",
            w.pass,
            w.story.races.len(),
            w.worlds,
            w.careers,
            w.pictures[0],
            w.pictures[1]
        );
        let mut kinds: Vec<_> = w.differences.iter().collect();
        kinds.sort_by_key(|(_, d)| d.1);
        for (kind, (count, pass, line)) in &kinds {
            println!("{count:8} x {kind}  first in pass {pass}: {line}");
        }
        let failed = w.failed.clone();
        if let (Some(to), None, true) = (text("--record"), &failed, kinds.is_empty()) {
            std::fs::write(&to, w.story.json()).map_err(|e| format!("{to}: {e}"))?;
        }
        failed.map_or(Ok(()), Err)
    }
}
