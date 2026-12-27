//! The port and the running original pass by pass. `scripts/reference/probes/lockstep.py` starts the original, gives it a clock that
//! stands still and stops it at each pass of its main loop; this program plays a script of `fr3-play capture` in the port, hands the
//! original the same keys and compares the state of both before each pass: gameflow, clock, generators, pictures, and every bit of the
//! race ([`World`]).
//!
//! ```sh
//! lockstep [--pid PID] --script FILE --out DIR [--save FILE] [--hz 60] [--pilot] [--every 1] [--from PASS] [--stop DIFFERENCES] [--record FILE]
//!          [--monkey SEED] [--jitter SEED] [--sound] [--show PASS]
//! ```
//!
//! `--monkey`: keys at random besides those of the script, and in most races the car is put before the finishing line again and again. `--jitter`: passes that begin late, by up to
//! half a second. `--show`: all differences of the race in this pass. `--sound`: with music and announcer, whose place in the original `sound_calls.py` has taken.
//! `# race TRACK CAR MODE LAPS CAR,CAR,..` in a script: the races that QUICK RACE starts one after the other.
//!
//! Without PID the port plays alone.

#[cfg(target_os = "linux")]
#[path = "../../fr3-sim/tests/race/mod.rs"]
mod race;
#[cfg(target_os = "linux")]
#[path = "../../fr3-sim/tests/track/mod.rs"]
mod track;

#[cfg(target_os = "linux")]
#[path = "../tests/lockstep/mod.rs"]
mod lockstep;
#[cfg(target_os = "linux")]
#[path = "../tests/sounds/mod.rs"]
mod sounds;

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    if let Err(error) = linux::main() {
        eprintln!("lockstep: {error}");
        std::process::exit(1);
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::fs::File;
    use std::os::unix::fs::FileExt;
    use std::path::PathBuf;
    use std::rc::Rc;

    use crate::lockstep::{self, Numbers, Recording};
    use crate::{race, sounds};
    use fr3_audio::original::Off;
    use fr3_base::mem::{Error, Field, Image, Loader};
    use fr3_base::num::wrap01;
    use fr3_base::r;
    use fr3_play::capture::{self, Card, Draw, Script};
    use fr3_play::gameflow::Game;
    use fr3_play::gameflow::saves::SaveFile;
    use fr3_play::host::{Force, Time};
    use fr3_sim::World;
    use fr3_sim::track::line;
    use fr3_sim::world::car::control;
    use fr3_sim::world::effects::{ParticleId, SkidStrip};
    use fr3_sim::world::race::race_state;
    use serde_json::json;

    /// Where `lockstep.py` put its numbers.
    const CAVE: u32 = 0x8f_dc00;
    const FLOW: u32 = 0x59_17b4;
    const SESSION: u32 = 0x59_2278;

    /// Memory of the original.
    struct Memory(File);

    impl Memory {
        fn bytes(&self, at: u32, len: usize) -> Vec<u8> {
            let mut out = vec![0; len];
            let done = self.0.read_at(&mut out, u64::from(at)).unwrap_or(0);
            out.truncate(done);
            out
        }

        fn u32(&self, at: u32) -> u32 {
            self.bytes(at, 4)
                .try_into()
                .map(u32::from_le_bytes)
                .unwrap_or_else(|_| panic!("the original has no memory at {at:#x}"))
        }

        fn i32(&self, at: u32) -> i32 {
            self.u32(at) as i32
        }

        fn write(&self, at: u32, words: &[u32]) {
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            self.0.write_at(&bytes, u64::from(at)).expect("the original is gone");
        }
    }

    /// The original, stopped before a pass.
    struct Original {
        memory: Memory,
        pid: u32,
        /// What a world was read from last.
        ranges: Vec<(u32, u32)>,
        started: bool,
    }

    impl Original {
        /// Lets it make a pass and waits until it stands again.
        fn pass(&self) -> Result<(), String> {
            let before = self.memory.u32(CAVE + 4);
            self.memory.write(CAVE, &[1]);
            let since = std::time::Instant::now();
            while self.memory.u32(CAVE + 4) == before {
                std::thread::sleep(std::time::Duration::from_micros(60));
                if since.elapsed().as_secs() > 60 || !std::path::Path::new(&format!("/proc/{}", self.pid)).exists() {
                    return Err("the original does not finish its pass".to_owned());
                }
            }
            Ok(())
        }

        /// 0x50b1f0 for the car of player 1: laps, distance from the middle, direction, velocity.
        fn place(&self, world: &World, laps: f32, speed: f32) {
            const CODE: u32 = CAVE + 0x380;
            let m = &self.memory;
            let along = line::forward(&world.line, wrap01(laps));
            let velocity = along.times(r(speed));
            let numbers = CODE + 0x28;
            let mut code: Vec<u8> = (0..4u32)
                .rev()
                .flat_map(|word| [vec![0xff, 0x35], (numbers + 4 * word).to_le_bytes().to_vec()].concat())
                .collect();
            code.extend([0xba, 0xf0, 0xb1, 0x50, 0x00, 0xff, 0xd2, 0xc3]);
            m.0.write_all_at(&code, u64::from(CODE)).expect("the original is gone");
            m.write(numbers, &[laps.to_bits(), 0, numbers + 0x10, numbers + 0x20]);
            m.write(numbers + 0x10, &[along.x, along.y, along.z].map(f32::to_bits));
            m.write(numbers + 0x20, &[velocity.x, velocity.y, velocity.z].map(f32::to_bits));
            let own = m.u32(m.u32(m.u32(m.u32(SESSION) + 4) + 0x1b4) + 4);
            let mut model = m.u32(m.u32(0x59_4af0) + 0x10);
            while model != 0 {
                if m.u32(m.u32(m.u32(model + 0x20) + 0xc) + 4) == own {
                    m.write(CAVE + 0xc, &[CODE, model + 0x20, 0, 0, 0]);
                    m.write(CAVE + 8, &[1]);
                    while m.u32(CAVE + 8) != 0 {}
                }
                model = m.u32(model + 0x10);
            }
        }

        /// The race.
        fn world(&mut self) -> Result<World, String> {
            if !self.ranges.is_empty() {
                match World::load(&self.image(&self.ranges)) {
                    Err(Error::Missing { .. }) => {}
                    other => return other.map_err(|e| e.to_string()),
                }
            }
            self.whole_world()
        }

        /// The race out of the whole memory. The loader tells what it reads: that is enough for the next time.
        fn whole_world(&mut self) -> Result<World, String> {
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
                let bytes = self.memory.bytes(at, len as usize);
                if bytes.len() == len as usize {
                    image.write(at, &bytes);
                }
            }
            image
        }

        /// All that the program can write, but for what is too large for its own data. Parts that touch are one.
        fn whole(&self) -> Result<Vec<(u32, u32)>, String> {
            let maps = std::fs::read_to_string(format!("/proc/{}/maps", self.pid)).map_err(|e| e.to_string())?;
            let mut out: Vec<(u32, u32)> = Vec::new();
            for line in maps.lines() {
                let mut words = line.split_whitespace();
                let (Some(range), Some(how)) = (words.next(), words.next()) else {
                    continue;
                };
                let ends: Vec<u64> = (range.split('-'))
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
    }

    /// Arrow keys by which a simple pilot drives the car of player 1 along the racing line.
    fn drive(w: &World) -> [(u8, bool); 4] {
        const UP: u8 = 0xc8;
        const DOWN: u8 = 0xd0;
        const LEFT: u8 = 0xcb;
        const RIGHT: u8 = 0xcd;
        let own = w.session.players[0].map(|c| &w.cars[c.i()]).filter(|c| {
            c.control == control::PLAYER_ACTIVE && w.flow.race_state == race_state::RACING && w.session.paused == 0
        });
        let Some(car) = own else {
            return [UP, DOWN, LEFT, RIGHT].map(|k| (k, false));
        };
        let angle = |metres: f32| {
            let u = (car.progress + metres / w.line.length).rem_euclid(1.0);
            let to = line::racing_line(&w.line, u);
            let way = [to.x - car.matrix.pos.x, to.z - car.matrix.pos.z];
            let (right, forward) = (car.matrix.right, car.matrix.forward);
            let side = way[0] * right.x + way[1] * right.z;
            side.atan2(way[0] * forward.x + way[1] * forward.z)
        };
        let (near, far) = (angle(8.0 + car.speed * 0.5), angle(20.0 + car.speed * 1.6));
        let fast = car.speed > 18.0 && far.abs() * car.speed > 22.0;
        [(UP, !fast), (DOWN, fast), (LEFT, near < -0.03), (RIGHT, near > 0.03)]
    }

    /// Presses the keys of the pilot, and tells every 2000 passes how far he is.
    fn steer(game: &Game, pass: u64) {
        let Some(world) = game.world() else { return };
        for (key, down) in drive(world) {
            game.host().state_mut().key(key, down);
        }
        if let Some(own) = world.session.players[0].filter(|_| pass.is_multiple_of(2000)) {
            let car = &world.cars[own.i()];
            println!(
                "pass {pass}: {:.3} laps, place {}, {:.0} m/s",
                car.progress, car.place, car.speed
            );
        }
    }

    /// Numbers at random.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) % n
        }

        fn one<T: Copy>(&mut self, of: &[T]) -> T {
            of[self.below(of.len() as u64) as usize]
        }
    }

    /// Presses keys at random.
    struct Monkey {
        dice: Dice,
        /// Keys that are down, and until which pass.
        held: Vec<(u8, u64)>,
        next: u64,
        /// Whether the car is put before the line again and again until it finishes, decided for each race.
        hurry: Option<bool>,
    }

    impl Monkey {
        fn new(seed: u64) -> Self {
            Self {
                dice: Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
                held: Vec::new(),
                next: 60,
                hurry: None,
            }
        }

        fn play(&mut self, game: &Game, pass: u64) {
            const ESCAPE: u8 = 0x01;
            const RETURN: u8 = 0x1c;
            // Return, space, Backspace, comma, full stop, b, c, v, Shift, Control, Tab, F1, F2, F7, F9, F10, F11, Page Up and Down, w, a, z
            const DRIVING: [u8; 22] = [
                0x1c, 0x39, 0x0e, 0x33, 0x34, 0x30, 0x2e, 0x2f, 0x2a, 0x1d, 0x0f, 0x3b, 0x3c, 0x41, 0x43, 0x44, 0x57,
                0xc9, 0xd1, 0x11, 0x1e, 0x2c,
            ];
            let mut state = game.host().state_mut();
            if !state.devices.focused {
                if self.dice.below(60) == 0 {
                    state.focus(true);
                }
                return;
            }
            if self.dice.below(1500) == 0 {
                println!("pass {pass}: the window loses the focus");
                state.focus(false);
                self.held.clear();
                return;
            }
            self.held.retain(|&(key, until)| {
                if until <= pass {
                    state.key(key, false);
                }
                until > pass
            });
            let module = state.status.module;
            let racing = game
                .world()
                .filter(|w| w.flow.race_state == race_state::RACING && w.session.paused == 0);
            if game.world().is_none() {
                self.hurry = None;
            }
            if let Some(world) = racing {
                let hurry = *self.hurry.get_or_insert_with(|| self.dice.below(10) < 7);
                if let Some(own) = world.session.players[0].filter(|_| hurry && self.dice.below(500) == 0) {
                    let way = Force::Way(
                        f32::from(world.cars[own.i()].lap) - 0.02,
                        25.0 + self.dice.below(30) as f32,
                    );
                    println!("pass {pass}: {way:?}");
                    state.forced.push(way);
                }
                if self.dice.below(45) == 0 {
                    let key = if self.dice.below(25) == 0 {
                        ESCAPE
                    } else {
                        self.dice.one(&DRIVING)
                    };
                    state.key(key, true);
                    self.held.push((key, pass + 1 + self.dice.below(50)));
                }
            } else if pass >= self.next {
                let menu = [RETURN, RETURN, RETURN, RETURN, 0xcd, 0xcb, 0xd0, 0xc8, 0xcd, 0xd0];
                let key = match self.dice.below(20) {
                    // no way out of the game
                    0 if module != 62 => ESCAPE,
                    1 if module != 62 => self.dice.one(&DRIVING),
                    _ if module == 62 => RETURN,
                    _ => self.dice.one(&menu),
                };
                state.key(key, true);
                self.held.push((key, pass + 1 + self.dice.below(12)));
                self.next = pass + 3 + self.dice.below(60);
            }
        }
    }

    /// See [`lockstep::numbers`].
    fn of_original(m: &Memory) -> Numbers {
        let g = m.u32(FLOW);
        let session = m.u32(SESSION);
        let race = if session == 0 { 0 } else { m.u32(session + 4) };
        let bits = |at: u32| i64::from(m.u32(at));
        // the rewards are one stage in the port
        let stage = match m.i32(g + 0xba0) {
            3 | 4 | 0x15 | 0x17 => 2,
            stage => stage,
        };
        vec![
            ("stage", i64::from(stage)),
            ("module", i64::from(m.i32(g + 0xba8))),
            ("depth", i64::from(m.i32(g + 0xbfc))),
            ("raceState", i64::from(m.i32(g + 0xc10))),
            ("kind", i64::from(m.i32(g + 0xb90))),
            ("single", i64::from(m.i32(g + 0xb98))),
            ("race", i64::from(race != 0)),
            ("demo", i64::from(m.u32(0x8d_9780) != 0)),
            ("profile", i64::from(m.i32(0x8d_9830))),
            ("counts", bits(CAVE + 0x30) | bits(CAVE + 0x34) << 32),
            ("pictures", bits(CAVE + 0x68)),
            ("gameTime", bits(0x59_17c4)),
            ("tickDt", bits(0x8e_3550)),
            ("frameDt", bits(0x58_79f4)),
            ("start", bits(0x8e_3548)),
            ("rng.game", bits(0x59_2620)),
            ("rng.app", bits(0x59_261c)),
            ("rng.engine", bits(0x58_f3d4)),
            ("rng.particles", bits(0x89_9220) & 0xffff),
            (
                "messages",
                i64::from(lockstep::digest_of_messages(&messages(m, race != 0))),
            ),
        ]
    }

    /// See [`lockstep::messages`]: the lists 0x8fbb2c and 0x8fbb28.
    fn messages(m: &Memory, race: bool) -> Vec<[f32; 6]> {
        let mut out = Vec::new();
        for head in [0x8f_bb2c, 0x8f_bb28] {
            let mut item = if race { m.u32(head) } else { 0 };
            while item != 0 {
                let words = m.bytes(item + 0x10, 24);
                // the offset counts with its flag; else it is that of an older message
                let slides = m.bytes(item + 0xa, 1) != [0];
                out.push(std::array::from_fn(|i| {
                    let value = f32::from_le_bytes(words[4 * i..4 * i + 4].try_into().unwrap());
                    if i < 4 || slides { value } else { 0.0 }
                }));
                item = m.u32(item + 0x54);
            }
        }
        out
    }

    /// Leaves out what is over but still in the memory: pools go on from race to race in the original, so dead particles and strips of the race
    /// before lie there, and the live ones have other places.
    fn tidy(w: &mut World) {
        let e = &mut w.effects;
        let p = &mut e.particles;
        let dead = std::mem::take(&mut p.pool);
        for id in p.groups.iter_mut().flat_map(|g| g.particles.iter_mut().flatten()) {
            p.pool.push(dead[id.i()].clone());
            *id = ParticleId::new(p.pool.len() - 1);
        }
        for (i, id) in p.free.iter_mut().enumerate() {
            *id = ParticleId::new(p.pool.len() + i);
        }
        for s in &mut e.strips {
            let first = s.first_vertex as usize;
            for v in &mut e.strip_vertices[first + s.points as usize..first + 16] {
                *v = Field::zero();
            }
            if s.points == 0 {
                *s = SkidStrip {
                    first_vertex: s.first_vertex,
                    ..Field::zero()
                };
            }
        }
        // no change of light goes on: what the last one went from and to is not read again
        for l in e
            .car_lights
            .iter_mut()
            .chain(&mut e.ghost_lights)
            .filter(|l| l.left == 0.0)
        {
            (l.from, l.to, l.mix) = (Field::zero(), Field::zero(), Field::zero());
        }
    }

    /// What the original has never written, or only its renderer.
    fn is_nothing(line: &str) -> bool {
        // fresh memory is filled with 0xdd
        let fresh = line.ends_with(" -1998397200000000000") || line.ends_with(" 3722304989");
        // the place of an area light in the light that changes is not used, and stays from an earlier race
        let place = line.starts_with("effects.car_lights") && line.contains(".position[");
        // stage and kind are those of the gameflow, which are compared by themselves
        fresh
            || place
            || line.starts_with("rng.blur")
            || line.starts_with("flow.stage")
            || line.starts_with("flow.flow:")
    }

    /// `a[3].b[2]: 1 2` becomes `a[].b[]`.
    fn kind(line: &str) -> String {
        let path = line.split(": ").next().unwrap_or(line);
        let mut out = String::new();
        let mut inside = false;
        for c in path.chars() {
            match c {
                '[' => {
                    inside = true;
                    out.push('[');
                }
                ']' => {
                    inside = false;
                    out.push(']');
                }
                _ if !inside => out.push(c),
                _ => {}
            }
        }
        out
    }

    /// Everything that was seen.
    #[derive(Default)]
    struct Report {
        passes: u64,
        ticks: u64,
        worlds: u64,
        races: u32,
        /// How often each kind of difference was seen, in which pass first, and how it looked then.
        differences: BTreeMap<String, (u64, u64, String)>,
        /// Which kinds are different now.
        now: std::collections::BTreeSet<String>,
        failed: Option<String>,
        /// The first numbers of the original in the last pass.
        way: Vec<i64>,
        /// Seconds that went into passes of the original, and into comparing worlds.
        spent: [f64; 2],
    }

    impl Report {
        fn note(&mut self, line: &str, seen: &mut std::collections::BTreeSet<String>) {
            let kind = kind(line);
            let e = self
                .differences
                .entry(kind.clone())
                .or_insert_with(|| (0, self.passes, line.to_owned()));
            e.0 += 1;
            if !self.now.contains(&kind) && !seen.contains(&kind) {
                println!("pass {} tick {}: {line}", self.passes, self.ticks);
            }
            seen.insert(kind);
        }
    }

    pub fn main() -> Result<(), String> {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let text = |name: &str| {
            let at = arguments.iter().position(|a| a == name)?;
            arguments.get(at + 1).cloned()
        };
        let number = |name: &str, otherwise: u64| text(name).map_or(otherwise, |t| t.parse().expect("a number"));
        let pid = number("--pid", 0) as u32;
        let out = PathBuf::from(text("--out").ok_or("--out DIR")?);
        let path = text("--script").ok_or("--script FILE")?;
        let steps = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let save = out.join("autosave.port");
        let _ = std::fs::remove_file(&save);
        if let Some(from) = text("--save") {
            std::fs::copy(&from, &save).map_err(|e| format!("{from}: {e}"))?;
        }
        let hz = number("--hz", 60) as u32;
        let (every, from, stop) = (number("--every", 1), number("--from", 0), number("--stop", 400));
        let shown = number("--show", 0);
        let pilot = arguments.iter().any(|a| a == "--pilot");
        let sound = arguments.iter().any(|a| a == "--sound");
        let off = (!sound).then_some(Off::Everything);
        let mut monkey = text("--monkey").map(|s| Monkey::new(s.parse().expect("a number")));
        let mut jitter = text("--jitter").map(|s| Monkey::new(s.parse().expect("a number")).dice);
        let game = text("--game").unwrap_or("../game".to_owned());
        if pid == 0 {
            // to try a script and the pilot
            let (mut pass, mut raced) = (0, false);
            let watch = Box::new(move |game: &Game| {
                pass += 1;
                if let Some(world) = game.world().filter(|_| !raced) {
                    println!("pass {pass}: race: {}", lockstep::race_line(world));
                }
                raced = game.world().is_some();
                if pilot {
                    steer(game, pass);
                }
                if let Some(monkey) = &mut monkey {
                    monkey.play(game, pass);
                }
            });
            let script = script(&game, &save, steps, &out, hz);
            let card = pollster::block_on(Card::open(script.size))?;
            let result = capture::run_watched(card, script, 1, off, Some(watch))?;
            println!("{} {}", result["end"], result["state"]["module"]);
            return Ok(());
        }
        let memory = File::options()
            .read(true)
            .write(true)
            .open(format!("/proc/{pid}/mem"))
            .map_err(|e| format!("process {pid}: {e}"))?;
        let mut original = Original {
            memory: Memory(memory),
            pid,
            ranges: Vec::new(),
            started: false,
        };
        // the original has seeded this generator with its clock and not used it yet
        let seed = original.memory.u32(0x59_261c);
        let report = Rc::new(RefCell::new(Report::default()));
        let seen = report.clone();
        let (mut first_picture, mut raced, mut held) = ((0, 0), false, [false; 256]);
        let recorded = Rc::new(RefCell::new(Recording {
            hz,
            seed,
            quick: steps
                .lines()
                .filter(|l| l.starts_with("# race "))
                .collect::<Vec<_>>()
                .join("\n"),
            ..Recording::default()
        }));
        let recording = recorded.clone();
        let watch = Box::new(move |game: &Game| {
            let (mut report, mut recording) = (seen.borrow_mut(), recording.borrow_mut());
            if report.failed.is_some() {
                return;
            }
            let m = &original.memory;
            let since = std::time::Instant::now();
            if original.started {
                if let Err(error) = original.pass() {
                    println!("{error}");
                    report.failed = Some(error);
                    return;
                }
            } else {
                begin(m, game);
                if sound {
                    // the original has not drawn its playlist
                    let rng = game.generators();
                    m.write(0x59_261c, &[rng.app.0]);
                    m.write(0x58_f3d4, &[rng.engine.0]);
                }
                first_picture = (game.host().state().pictures, u64::from(m.u32(CAVE + 0x68)));
                original.started = true;
            }
            report.spent[0] += since.elapsed().as_secs_f64();
            report.passes += 1;
            report.ticks = game.world().map_or(0, |w| w.ticks);
            let mut kinds = Default::default();
            let mut have = of_original(m);
            have.iter_mut()
                .filter(|n| n.0 == "pictures")
                .for_each(|n| n.1 -= first_picture.1 as i64);
            let got = lockstep::numbers(game, game.host().state().pictures - first_picture.0);
            let way: Vec<i64> = have[..9].iter().map(|n| n.1).collect();
            if way != report.way {
                let now = have[9].1 as f64 / 1e7;
                println!(
                    "pass {} at {now:.4} s: stage, module, depth, race state, kind, single, race, demo, profile {way:?}",
                    report.passes
                );
                report.way = way;
            }
            // loading takes its time: both go on from the same moment
            let of = |numbers: &Numbers, name: &str| numbers.iter().find(|n| n.0 == name).map_or(0, |n| n.1);
            let late = of(&have, "counts") - of(&got, "counts");
            if late != 0 && of(&have, "start") == 0 && of(&got, "start") == 0 {
                println!(
                    "pass {}: the original took {} ms more",
                    report.passes,
                    late as f64 / 1e4
                );
                set_back(m, late);
                have.iter_mut().filter(|n| n.0 == "counts").for_each(|n| n.1 -= late);
            }
            recording.passes.push(lockstep::digest_of_numbers(&have));
            for ((name, have), (_, got)) in have.iter().zip(&got) {
                if have != got && report.passes > 1 {
                    let float = |v: i64| f32::from_bits(v as u32);
                    let line = if name.ends_with("Dt") || name.ends_with("Time") {
                        format!("{name}: {} {}", float(*got), float(*have))
                    } else {
                        format!("{name}: {got} {have}")
                    };
                    report.note(&line, &mut kinds);
                    if *name == "messages" && report.differences["messages"].0 < 4 {
                        println!("   port     {:?}", lockstep::messages(game));
                        println!("   original {:?}", messages(m, true));
                    }
                }
            }
            if let Some(got) = lockstep::free_camera(game) {
                // P:100c9690, its rows with four numbers each; the plugin's P:100c7fb0 is in the cave
                let words = m.bytes(m.u32(CAVE + 0x6c) - 0xc_7fb0 + 0xc_9690, 64);
                let have: [f32; 12] = std::array::from_fn(|i| {
                    let at = i / 3 * 16 + i % 3 * 4;
                    f32::from_le_bytes(words[at..at + 4].try_into().unwrap())
                });
                let pass = report.passes as u32;
                recording.cameras.push((pass, lockstep::digest_of_camera(&have)));
                for (i, (got, have)) in got.iter().zip(&have).enumerate().filter(|(_, (a, b))| a != b) {
                    report.note(&format!("free camera[{i}]: {got} {have}"), &mut kinds);
                }
            }
            if let Some(world) = game.world() {
                // of each car in the views (0x8f4680): phase of the marker, opacity in both; an image does not hold them
                for (i, car) in world.cars.iter().enumerate() {
                    let words = m.bytes(0x8f_4680 + 0x13c * i as u32 + 0x130, 12);
                    let have = [0, 4, 8].map(|n| f32::from_le_bytes(words[n..n + 4].try_into().unwrap()));
                    let got = [car.marker_phase, car.view_opacity[0], car.view_opacity[1]];
                    if have != got {
                        report.note(&format!("in the views[{i}]: {got:?} {have:?}"), &mut kinds);
                    }
                }
                report.races += u32::from(!raced);
                if !raced {
                    let line = lockstep::race_line(world);
                    println!("race: {line}");
                    recording.races.push(line);
                }
                raced = true;
                let since = std::time::Instant::now();
                if report.passes >= from && world.ticks % every == 0 {
                    let mut own = world.clone();
                    tidy(&mut own);
                    let differences = |want: Result<World, String>| {
                        want.map(|mut want| {
                            race::renumber(&mut want, &world.db);
                            tidy(&mut want);
                            (race::compare(&own, &want, &[]), lockstep::digest_of_world(&want))
                        })
                    };
                    let mut result = differences(original.world());
                    // light that was not there before lies where nobody has looked yet; the loader takes it for none
                    if (result.iter().flat_map(|r| &r.0)).any(|l| l.ends_with("area_light: present absent")) {
                        result = differences(original.whole_world());
                    }
                    match result {
                        Ok((lines, digest)) => {
                            report.worlds += 1;
                            recording.worlds.push((report.passes as u32, digest));
                            if lines.iter().all(|l| is_nothing(l)) && digest != lockstep::digest_of_world(&own) {
                                report.note("digest: of worlds without a difference", &mut kinds);
                            }
                            for line in lines.iter().filter(|l| !is_nothing(l)) {
                                if report.passes == shown {
                                    println!("   {line}");
                                }
                                report.note(line, &mut kinds);
                            }
                        }
                        Err(error) => report.note(&format!("no world: {error}"), &mut kinds),
                    }
                }
                report.spent[1] += since.elapsed().as_secs_f64();
            } else {
                raced = false;
                original.ranges.clear();
            }
            let over = report.now.difference(&kinds).cloned().collect::<Vec<_>>();
            if !over.is_empty() {
                println!(
                    "pass {} tick {}: equal again: {}",
                    report.passes,
                    report.ticks,
                    over.join(", ")
                );
            }
            report.now = kinds;
            if report.differences.len() as u64 > stop {
                report.failed = Some("too many kinds of differences".to_owned());
            }
            let focused = game.host().state().devices.focused;
            let racing = |w: &World| focused && w.flow.race_state == race_state::RACING && w.session.paused == 0;
            // his keys are up in the menus, where the monkey may hold them
            if pilot && (monkey.is_none() || game.world().is_some_and(racing)) {
                steer(game, report.passes);
            }
            if let Some(monkey) = &mut monkey {
                monkey.play(game, report.passes);
            }
            for force in &game.host().state().forced {
                if let (Force::Way(laps, speed), Some(world)) = (*force, game.world()) {
                    original.place(world, laps, speed);
                    recording.ways.push((report.passes as u32, laps, speed));
                }
            }
            // Windows tells the game of it by this word (0x5878ac)
            give_focus(&original.memory, game.host().state().devices.focused);
            if let Some(dice) = &mut jitter {
                let late = match dice.below(400) {
                    0 => dice.below(5_000_000),
                    1..=12 => dice.below(600_000),
                    13..=60 => dice.below(100_000),
                    _ => 0,
                } as i64;
                let m = &original.memory;
                let words = [m.u32(CAVE + 0x30), m.u32(CAVE + 0x34)];
                let now = (i64::from(words[0]) | i64::from(words[1]) << 32) + late;
                m.write(CAVE + 0x30, &[now as u32, (now >> 32) as u32]);
                let mut state = game.host().state_mut();
                state.time = Time::Virtual(((state.now() * 1e7).round() as i64 + late) as f64 / 1e7);
            }
            // the original gets the keys that the port is about to take, when it asks for them: FR3AddOns looks into the buffer before that
            let keys = game.host().state().keys();
            let mut bits = [0u32; 8];
            for k in (0..256).filter(|&k| keys[k]) {
                bits[k / 32] |= 1 << (k % 32);
            }
            for (k, (&now, before)) in keys.iter().zip(&mut held).enumerate() {
                if now != std::mem::replace(before, now) {
                    recording.keys.push((report.passes as u32, k as u8, now));
                }
            }
            original.memory.write(CAVE + 0x2c, &[1]);
            original.memory.write(CAVE + 0x80, &bits);
        });
        let script = script(&game, &save, steps, &out, hz);
        let card = pollster::block_on(Card::open(script.size))?;
        // the original has no device for its announcer without --sound: he never speaks
        let result = capture::run_watched(card, script, seed, off, Some(watch));
        let report = report.borrow();
        println!(
            "{} passes, {} races, {} worlds compared; {:.0?} s for the original and the worlds",
            report.passes, report.races, report.worlds, report.spent
        );
        let mut kinds: Vec<_> = report.differences.iter().collect();
        kinds.sort_by_key(|(_, d)| d.1);
        for (kind, (count, pass, line)) in &kinds {
            println!("{count:8} x {kind}  first in pass {pass}: {line}");
        }
        let summary = json!({
            "passes": report.passes, "races": report.races, "worlds": report.worlds, "kinds": kinds.len(), "failed": report.failed,
        });
        std::fs::write(out.join("report.json"), summary.to_string()).map_err(|e| e.to_string())?;
        if let (Some(to), None) = (text("--record"), &report.failed) {
            // lockstep.py adds the save file of the original and packs it
            std::fs::write(&to, recorded.borrow().bytes()).map_err(|e| format!("{to}: {e}"))?;
        }
        result.map(|r| println!("{}", r["end"]))
    }

    fn give_focus(m: &Memory, focused: bool) {
        if m.u32(0x58_78ac) != u32::from(focused) {
            m.write(0x58_78ac, &[u32::from(focused)]);
        }
    }

    /// Sets the clock of the original back, and all times that it remembers from the start of a pass.
    fn set_back(m: &Memory, late: i64) {
        let long = |at: u32| i64::from(m.u32(at)) | i64::from(m.u32(at + 4)) << 32;
        let words = |v: i64| [v as u32, (v >> 32) as u32];
        let vsync = m.u32(CAVE + 0x6c);
        for at in [CAVE + 0x30, 0x5a_d1f8, 0x5a_d20c, vsync] {
            m.write(at, &words(long(at) - late));
        }
        // the beats are counted again from the first one
        m.write(CAVE + 0x38, &[0, 0]);
        m.write(CAVE + 0x48, &[0]);
        m.write(0x58_7a00, &[(long(0x5a_d1f8) / 10_000) as u32]);
        m.write(0x5a_d208, &[(long(0x5a_d20c) / 10_000) as u32]);
    }

    fn script(game: &str, save: &std::path::Path, text: String, out: &std::path::Path, hz: u32) -> Script {
        let mut files = lockstep::files(game.as_ref());
        sounds::quick_race(&mut files, &text);
        Script {
            files,
            saves: Box::new(SaveFile::at(save)),
            text,
            out: out.to_owned(),
            size: [640, 480],
            refresh_rate: hz,
            intro: false,
            draw: Draw::None,
            sound_rate: 0,
            language: 0,
            online: Default::default(),
            live: false,
        }
    }

    /// Both begin with the same clock and the same generators.
    fn begin(m: &Memory, game: &Game) {
        let counts = (game.host().now() * 1e7).round() as u64;
        let words = |v: u64| [v as u32, (v >> 32) as u32];
        m.write(CAVE + 0x30, &words(counts));
        m.write(CAVE + 0x38, &words(0));
        m.write(0x5a_d1f8, &words(counts));
        m.write(0x58_7a00, &[(counts / 10_000) as u32]);
        m.write(
            0x5a_d208,
            &[(counts / 10_000) as u32, counts as u32, (counts >> 32) as u32],
        );
        m.write(0x5a_d200, &[10_000_000, 0]);
        println!(
            "music {:#x}, announcer {:#x}, sound {:#x}",
            m.u32(0x8b_2cc0),
            m.u32(0x8b_2cd0),
            m.u32(0x59_06e4)
        );
    }
}
