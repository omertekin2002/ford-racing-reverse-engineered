//! What the port and the running original call to make a sound, pass by pass. `scripts/reference/probes/sound_calls.py` starts the original
//! with the clock of `lockstep.py` and puts a log into it (`sound_calls.c`); this program plays a script of `fr3-play capture` in the port, gives
//! the original the same keys and compares the calls of each pass: which buffers play, stop, change volume, side, frequency and reverb,
//! one-shots and their places, interface sounds, lines of the announcer, music, volumes, balances and pauses, all in their order.
//!
//! ```sh
//! sound_calls --pid PID --script FILE --out PATH [--save FILE] [--hz 60] [--language 0] [--most 40] [--each 1]
//! ```
//!
//! Writes PATH.txt and PATH.port.txt with all calls, and prints what differs: how often, where first. PATH.json is test data for
//! `tests/sound_calls.rs`: a hash of the original's calls in each pass.

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    match linux::main() {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(error) => {
            eprintln!("sound_calls: {error}");
            std::process::exit(2);
        }
    }
}

#[cfg(target_os = "linux")]
#[path = "../tests/sounds/mod.rs"]
mod sounds;

#[cfg(target_os = "linux")]
mod linux {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, HashMap};
    use std::fs::File;
    use std::io::Write;
    use std::os::unix::fs::FileExt;
    use std::path::PathBuf;
    use std::rc::Rc;

    use fr3_base::num::wrap01;
    use fr3_base::r;
    use fr3_play::capture::{self, Draw, Script};
    use fr3_play::files::GameFiles;
    use fr3_play::gameflow::Game;
    use fr3_play::gameflow::saves::SaveFile;
    use fr3_play::host::Force;
    use fr3_sim::World;
    use fr3_sim::track::line;
    use fr3_vfs::DirVfs;

    use crate::sounds::{self, Port};

    /// Numbers of `lockstep.py`.
    const CAVE: u32 = 0x8f_dc00;
    /// `sound_calls.c`: number of records so far, the records, their number in the ring and their length in words.
    const NEXT: u32 = 0x6000_0000;
    const RECORDS: u32 = 0x6002_0000;
    const RING: u32 = 1 << 17;
    const WORDS: usize = 24;

    struct Memory(File);

    impl Memory {
        fn bytes(&self, at: u32, len: usize) -> Vec<u8> {
            let mut out = vec![0; len];
            self.0
                .read_exact_at(&mut out, u64::from(at))
                .unwrap_or_else(|e| panic!("the original has no memory at {at:#x}: {e}"));
            out
        }

        fn words(&self, at: u32, len: usize) -> Vec<u32> {
            let bytes = self.bytes(at, len * 4);
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| u32::from_le_bytes(*b))
                .collect()
        }

        fn u32(&self, at: u32) -> u32 {
            self.words(at, 1)[0]
        }

        fn write(&self, at: u32, words: &[u32]) {
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            self.0
                .write_all_at(&bytes, u64::from(at))
                .expect("the original is gone");
        }
    }

    /// The original, stopped before a pass.
    struct Original {
        memory: Memory,
        started: bool,
        read: u32,
        /// Name of each buffer by its address: number in the order of creation, name of the sample.
        buffers: HashMap<u32, String>,
        /// The channels in the same order.
        list: Vec<u32>,
        /// The list of FR3AddOns of buffers that go on after a pause (P:100a7710, 256).
        resumed: u32,
        forced: Vec<Force>,
    }

    impl Original {
        fn pass(&self) -> Result<(), String> {
            let before = self.memory.u32(CAVE + 4);
            self.memory.write(CAVE, &[1]);
            let since = std::time::Instant::now();
            while self.memory.u32(CAVE + 4) == before {
                std::thread::sleep(std::time::Duration::from_micros(60));
                if since.elapsed().as_secs() > 90 {
                    return Err("the original does not finish its pass".to_owned());
                }
            }
            Ok(())
        }

        /// The channels as the original has them now: the lists have the newest first.
        fn channels(&mut self) -> HashMap<u32, String> {
            let m = &self.memory;
            let mut all = Vec::new();
            self.list.clear();
            let mut emitter = m.u32(0x59_06cc);
            while emitter != 0 {
                let mut channel = m.u32(m.u32(emitter) + 0x30);
                while channel != 0 {
                    let name = m.bytes(channel + 8, 64);
                    let name = name.split(|&c| c == 0).next().unwrap_or_default();
                    all.push((m.u32(channel), String::from_utf8_lossy(name).into_owned()));
                    self.list.push(channel);
                    channel = m.u32(channel + 0x9c);
                }
                emitter = m.u32(emitter + 8);
            }
            self.list.reverse();
            let number = |(i, (buffer, name)): (usize, (u32, String))| {
                let name = name.replace("SOUND_SAMPLE_", "").replace("_SAMPLE_TYPE", "");
                (buffer, format!("{i}:{name}"))
            };
            all.into_iter().rev().enumerate().map(number).collect()
        }

        /// What the channels are now: number, state, volume that is wanted, frequency that is wanted, both as bits.
        fn wanted(&self) -> Vec<[u32; 4]> {
            let of = |(i, &c): (usize, &u32)| {
                let w = self.memory.words(c + 0x54, 11);
                [i as u32, w[0], w[10], w[5]]
            };
            self.list.iter().enumerate().map(of).collect()
        }

        /// Place, speed and listener of each channel, and the listeners.
        fn places(&self) -> Vec<(Vec<u32>, u32)> {
            let of = |&c: &u32| {
                let w = self.memory.words(self.memory.u32(c + 0x94), 12);
                ([&w[..3], &w[4..7]].concat(), w[11])
            };
            self.list.iter().map(of).collect()
        }

        fn listener(&self, at: u32) -> Vec<u32> {
            let w = self.memory.words(at, 20);
            [&w[..3], &w[12..15], &w[16..19]].concat()
        }

        /// What was called since the last time, as [`Port`] writes it.
        fn calls(&mut self) -> Vec<String> {
            let next = self.memory.u32(NEXT);
            let mut records = Vec::new();
            while self.read != next {
                let at = self.read % RING;
                let count = (next - self.read).min(RING - at);
                let words = self
                    .memory
                    .words(RECORDS + at * 4 * WORDS as u32, count as usize * WORDS);
                records.extend(words.as_chunks::<WORDS>().0.iter().copied());
                self.read += count;
            }
            const CREATE: u32 = 2;
            const DESTROY: u32 = 7;
            let mut out = Vec::new();
            for (i, r) in records.iter().enumerate() {
                let [number, _, _, _, _, eax, edx, _, _, a @ ..] = *r;
                let first = |n: u32| f32::from_bits(n);
                let place = |at: usize| {
                    let v: Vec<String> = r[at..at + 6].iter().map(|&w| first(w).to_string()).collect();
                    v.join(" ")
                };
                let line = match number {
                    1 => "mix".to_owned(),
                    CREATE => {
                        if i == 0 || records[..i].iter().all(|r| r[0] != CREATE) {
                            self.buffers = self.channels();
                            // Buffers of races before stay in this list when nobody heard them since a pause, until it is full: then all loops begin anew
                            // after a pause. How soon depends on the addresses that Windows gives to buffers, so it is emptied here.
                            self.memory.write(self.resumed, &[0; 256]);
                        }
                        continue;
                    }
                    3 => format!("say {eax}"),
                    4 => format!("say in race {eax} {edx}"),
                    5 => format!("place {eax} {} {}", place(13), first(a[0])),
                    6 => format!("boost {}", place(13)),
                    8 => format!("interface {eax}"),
                    9 => format!("interface in race {eax}"),
                    10 => format!("loop {eax} on"),
                    11 => format!("loop {eax} off"),
                    12 => format!("balance {eax}"),
                    13 => "pause all".to_owned(),
                    14 => "resume all".to_owned(),
                    15 => "resume interface".to_owned(),
                    16 => "music: next track".to_owned(),
                    17 => "music: stop".to_owned(),
                    18 => "music: pause".to_owned(),
                    19 => "music: go on".to_owned(),
                    20 => format!("music: volume {:.4}", first(a[0])),
                    21 => format!("announcer: volume {}", first(a[0])),
                    22 => format!("effects: volume {}", first(a[0])),
                    // a line that starts stops the one before by itself
                    23 if records.get(i + 1).is_some_and(|r| r[0] == 24) => continue,
                    23 => "announcer: stop".to_owned(),
                    25 if eax != 0 => "boost off".to_owned(),
                    40.. => {
                        let Some(name) = self.buffers.get(&a[0]) else { continue };
                        let what = match number {
                            40 => format!("play {}", a[3] & 1),
                            41 => "stop".to_owned(),
                            42 => "rewind".to_owned(),
                            43 => format!("frequency {}", a[1]),
                            44 => format!("volume {}", a[1] as i32),
                            45 => format!("pan {}", a[1] as i32),
                            _ => format!("reverb {}", a[1]),
                        };
                        format!("{name} {what}")
                    }
                    _ => continue,
                };
                out.push(line);
            }
            let last = records.iter().rev().find(|r| matches!(r[0], CREATE | DESTROY));
            if last.is_some_and(|r| r[0] == DESTROY) {
                self.buffers.clear();
                self.list.clear();
            }
            out
        }
    }

    /// What a script changes ([`Force`]).
    impl Original {
        /// 0x50b1f0 for the car of player 1: laps, distance from the middle, direction, velocity.
        fn place(&self, world: &World, laps: f32, speed: f32) {
            const CODE: u32 = 0x6001_f000;
            let m = &self.memory;
            let along = line::forward(&world.line, wrap01(laps));
            let velocity = along.times(r(speed));
            let numbers = CODE + 0x40;
            let mut code: Vec<u8> = (0..4u32)
                .rev()
                .flat_map(|word| [vec![0xff, 0x35], (numbers + 4 * word).to_le_bytes().to_vec()].concat())
                .collect();
            code.extend([0xba, 0xf0, 0xb1, 0x50, 0x00, 0xff, 0xd2, 0xc3]);
            m.0.write_all_at(&code, u64::from(CODE)).expect("the original is gone");
            m.write(numbers, &[laps.to_bits(), 0, numbers + 0x10, numbers + 0x20]);
            m.write(numbers + 0x10, &[along.x, along.y, along.z].map(f32::to_bits));
            m.write(numbers + 0x20, &[velocity.x, velocity.y, velocity.z].map(f32::to_bits));
            let own = m.u32(m.u32(m.u32(m.u32(0x59_2278) + 4) + 0x1b4) + 4);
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

        fn force(&mut self, game: &Game) {
            let state = game.host().state();
            for force in &state.forced {
                if let (Force::Way(laps, speed), Some(world)) = (*force, game.world()) {
                    self.place(world, laps, speed);
                }
            }
            self.forced.clone_from(&state.forced);
            if state.status.module != 58 {
                return self.forced.clear();
            }
            let m = &self.memory;
            let results = m.u32(0x59_17b4) + 0xc44;
            for force in &self.forced {
                match *force {
                    Force::Won(won) => m.write(results, &[won as u32]),
                    Force::Finished(finished) => m.write(results + 4, &[finished as u32]),
                    Force::Place(place) => {
                        let session = m.u32(m.u32(0x59_2278) + 4);
                        let own = m.u32(m.u32(session + 0x1b4) + 4) + 0x1d8;
                        let (now, place) = (m.bytes(own, 1)[0], place as u8);
                        let mut model = m.u32(m.u32(0x59_4af0) + 0x10);
                        while model != 0 && now != place {
                            let car = m.u32(m.u32(m.u32(model + 0x20) + 0xc) + 4) + 0x1d8;
                            if m.bytes(car, 1)[0] == place {
                                m.0.write_all_at(&[now], u64::from(car)).expect("the original is gone");
                            }
                            model = m.u32(model + 0x10);
                        }
                        m.0.write_all_at(&[place], u64::from(own))
                            .expect("the original is gone");
                    }
                    _ => {}
                }
            }
        }
    }

    /// Everything that was seen.
    #[derive(Default)]
    struct Report {
        /// So many differences of a kind are printed as they happen.
        each: u64,
        passes: u64,
        calls: u64,
        different_passes: u64,
        /// How often each kind of difference was seen, and how it looked first.
        kinds: BTreeMap<String, (u64, String)>,
        failed: Option<String>,
    }

    impl Report {
        fn note(&mut self, who: &str, line: &str, tick: u64) {
            let pass = self.passes;
            let e = (self.kinds.entry(format!("{who}: {}", kind(line))))
                .or_insert_with(|| (0, format!("pass {pass} tick {tick}: {line}")));
            e.0 += 1;
            if e.0 <= self.each {
                println!("pass {pass} tick {tick}: {who}: {line}");
            }
        }
    }

    /// `12:HIGH_LOADED volume -5` becomes `HIGH_LOADED volume`.
    fn kind(line: &str) -> String {
        let line = line
            .split_once(':')
            .filter(|(n, _)| n.parse::<u32>().is_ok())
            .map_or(line, |l| l.1);
        let words = line.split(' ').filter(|w| w.parse::<f64>().is_err());
        words.collect::<Vec<_>>().join(" ")
    }

    fn compare(report: &mut Report, tick: u64, ours: &[String], theirs: &[String]) {
        report.calls += theirs.len() as u64;
        if ours == theirs {
            return;
        }
        report.different_passes += 1;
        let mut left: HashMap<&str, i64> = HashMap::new();
        ours.iter().for_each(|l| *left.entry(l).or_default() += 1);
        theirs.iter().for_each(|l| *left.entry(l).or_default() -= 1);
        let mut same = true;
        for (lines, who, sign) in [(ours, "only port", 1), (theirs, "only original", -1)] {
            for line in lines {
                let n = left.get_mut(line.as_str()).expect("counted");
                if *n * sign > 0 {
                    *n -= sign;
                    same = false;
                    report.note(who, line, tick);
                }
            }
        }
        if same {
            let at = ours.iter().zip(theirs).position(|(a, b)| a != b).unwrap_or(0);
            report.note("order", &format!("{} instead of {}", ours[at], theirs[at]), tick);
        }
    }

    /// Where FR3AddOns is.
    fn plugin(pid: u32) -> Result<u32, String> {
        let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).map_err(|e| e.to_string())?;
        let line = maps.lines().find(|l| l.ends_with("FR3AddOns.asi")).ok_or("no plugin")?;
        let from = line.split('-').next().unwrap_or_default();
        u32::from_str_radix(from, 16).map_err(|e| e.to_string())
    }

    fn create_file(name: String) -> Result<std::io::BufWriter<File>, String> {
        File::create(&name)
            .map(std::io::BufWriter::new)
            .map_err(|e| format!("{name}: {e}"))
    }

    pub fn main() -> Result<bool, String> {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let text = |name: &str| {
            let at = arguments.iter().position(|a| a == name)?;
            arguments.get(at + 1).cloned()
        };
        let number = |name: &str, otherwise: u32| text(name).map_or(otherwise, |t| t.parse().expect("a number"));
        let out = text("--out").ok_or("--out PATH")?;
        let path = text("--script").ok_or("--script FILE")?;
        let steps = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let folder = PathBuf::from(format!("{out}.d"));
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let save = folder.join("autosave");
        let _ = std::fs::remove_file(&save);
        if let Some(from) = text("--save") {
            std::fs::copy(&from, &save).map_err(|e| format!("{from}: {e}"))?;
        }
        let game = text("--game").unwrap_or("../game".to_owned());
        let pid = number("--pid", 0);
        let memory = File::options()
            .read(true)
            .write(true)
            .open(format!("/proc/{pid}/mem"))
            .map_err(|e| format!("process {pid}: {e}"))?;
        let mut original = Original {
            memory: Memory(memory),
            started: false,
            read: 0,
            buffers: HashMap::new(),
            list: Vec::new(),
            resumed: plugin(pid)? + 0xa_7710,
            forced: Vec::new(),
        };
        original.buffers = original.channels();
        let (mut file, mut own_file) = (
            create_file(format!("{out}.txt"))?,
            create_file(format!("{out}.port.txt"))?,
        );
        let mut golden = create_file(format!("{out}.json"))?;
        let head = serde_json::json!(steps).to_string();
        write!(golden, "{{\"script\": {head},\n\"passes\": \"").map_err(|e| e.to_string())?;
        let golden = Rc::new(RefCell::new(golden));
        let kept = golden.clone();
        let report = Rc::new(RefCell::new(Report {
            each: number("--each", 1).into(),
            ..Report::default()
        }));
        let seen = report.clone();
        let mut port = Port::default();
        let mut quiet = sounds::Quiet::default();
        let mut names: HashMap<u32, String> = HashMap::new();
        let watch = Box::new(move |game: &Game| {
            let mut report = seen.borrow_mut();
            if report.failed.is_some() {
                return;
            }
            if original.started {
                if let Err(error) = original.pass() {
                    println!("{error}");
                    report.failed = Some(error);
                    return;
                }
            } else {
                begin(&original.memory, game);
                game.sound().record(true);
                original.started = true;
            }
            report.passes += 1;
            let world = game.world();
            let tick = world.map_or(0, |w| w.ticks);
            let mut theirs = original.calls();
            quiet.filter(&mut theirs);
            let known: HashMap<u32, String> = (original.buffers.values())
                .filter_map(|n| Some((n.split(':').next()?.parse().ok()?, n.clone())))
                .collect();
            let old = std::mem::replace(&mut names, sounds::names(game, |i| known.get(&i).cloned()));
            let ours = port.calls(&game.sound().take_record(), &old, &names);
            let bits = |v: &[fr3_base::Vec3]| -> Vec<u32> {
                v.iter().flat_map(|v| [v.x, v.y, v.z]).map(f32::to_bits).collect()
            };
            let text = |w: &[u32]| {
                w.iter()
                    .map(|&w| f32::from_bits(w).to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let m = &original.memory;
            for (name, own, at) in [
                ("time of the game", game.game_time(), 0x59_17c4),
                ("tick", game.tick_dt(), 0x8e_3550),
                ("frame", game.pacing().frame_dt, 0x58_79f4),
            ] {
                let want = f32::from_bits(m.u32(at));
                if own != want {
                    report.note("clock", &format!("{name} {own} instead of {want}"), tick);
                }
            }
            let mut heard = std::collections::BTreeMap::new();
            for (i, (e, (want, listener))) in game.sound().mixer().sources().zip(original.places()).enumerate() {
                let own = bits(&[e.position, e.velocity]);
                if own != want {
                    let name = known.get(&(i as u32)).cloned().unwrap_or_default();
                    report.note(
                        "source",
                        &format!("{name} at {} instead of {}", text(&own), text(&want)),
                        tick,
                    );
                }
                if let Some(l) = e.listener.filter(|_| listener != 0) {
                    heard.insert(l, listener);
                }
            }
            for (l, at) in heard {
                let ear = &game.sound().mixer().ears[l];
                let (own, want) = (
                    bits(&[ear.camera.right, ear.camera.pos, ear.velocity]),
                    original.listener(at),
                );
                if own != want {
                    report.note(
                        "listener",
                        &format!("{l} at {} instead of {}", text(&own), text(&want)),
                        tick,
                    );
                }
            }
            let status = &game.host().state().status;
            let head = format!(
                "pass {} tick {tick} stage {} module {} state {}",
                report.passes, status.stage, status.module, status.race_state
            );
            for (file, lines) in [(&mut file, &theirs), (&mut own_file, &ours)] {
                if lines.iter().any(|l| l != "mix") {
                    writeln!(file, "{head}\n  {}", lines.join("\n  ")).expect("the file can be written");
                }
            }
            write!(kept.borrow_mut(), "{:04x}", sounds::hash(&theirs)).expect("the file can be written");
            compare(&mut report, tick, &ours, &theirs);
            let states = game.sound().mixer().states();
            for ((id, state, volume, frequency), want) in states.zip(original.wanted()) {
                let own = [want[0], state as u32, volume.to_bits(), frequency as u32];
                // the original finds out at its next step that a one-shot has ended
                if own != want {
                    let name = names.get(&id).cloned().unwrap_or_default();
                    let text = |[_, state, volume, frequency]: [u32; 4]| {
                        format!("{state} {} {frequency}", f32::from_bits(volume))
                    };
                    let line = format!("{name} channel {} instead of {}", text(own), text(want));
                    report.note("state", &line, tick);
                }
            }
            follow(&original.memory, game);
            original.force(game);
            // the original gets the focus and the keys that the port is about to take (as in `lockstep.rs`)
            original
                .memory
                .write(0x58_78ac, &[game.host().state().devices.focused.into()]);
            let keys = game.host().state().keys();
            let mut bits = [0u32; 8];
            for k in (0..256).filter(|&k| keys[k]) {
                bits[k / 32] |= 1 << (k % 32);
            }
            original.memory.write(CAVE + 0x2c, &[1]);
            original.memory.write(CAVE + 0x80, &bits);
        });
        let size = [640, 480];
        let mut files = GameFiles::from_vfs(DirVfs::open(&game).map_err(|e| format!("{game}: {e}"))?);
        sounds::quick_race(&mut files, &steps);
        let script = Script {
            files,
            saves: Box::new(SaveFile::at(&save)),
            text: steps,
            out: folder,
            size,
            refresh_rate: number("--hz", 60),
            intro: false,
            // the animated objects of a track move when they are drawn
            draw: Draw::All,
            sound_rate: 48_000,
            language: number("--language", 0) as i32,
            online: Default::default(),
            live: false,
        };
        let result = capture::run_watched(sounds::card(size), script, 1, None, Some(watch));
        writeln!(golden.borrow_mut(), "\"}}").map_err(|e| e.to_string())?;
        let report = report.borrow();
        println!(
            "{} passes, {} calls of the original, {} passes different",
            report.passes, report.calls, report.different_passes
        );
        let mut kinds: Vec<_> = report.kinds.iter().collect();
        kinds.sort_by_key(|(_, k)| std::cmp::Reverse(k.0));
        for (kind, (count, first)) in kinds.iter().take(number("--most", 40) as usize) {
            println!("{count:8} x {kind}  first in {first}");
        }
        result?;
        Ok(report.kinds.is_empty() && report.failed.is_none())
    }

    /// The films of a cup are left out in the original here: its clock goes on by the time that the port has shown one.
    fn follow(m: &Memory, game: &Game) {
        let now = (game.host().now() * 1e7).round() as u64;
        let wide = |at: u32| u64::from(m.u32(at)) | u64::from(m.u32(at + 4)) << 32;
        let words = |v: u64| [v as u32, (v >> 32) as u32];
        let late = now.saturating_sub(wide(CAVE + 0x30));
        if late < 5_000_000 {
            return;
        }
        println!("the clock of the original goes on by {} s", late as f64 / 1e7);
        m.write(CAVE + 0x30, &words(now));
        m.write(CAVE + 0x38, &words(0));
        m.write(0x5a_d1f8, &words(wide(0x5a_d1f8) + late));
        m.write(0x58_7a00, &[m.u32(0x58_7a00) + (late / 10_000) as u32]);
        m.write(0x8e_3548, &[m.u32(0x8e_3548) + (late / 1000) as u32]);
    }

    /// Both begin with the same clock and the same generators (as `lockstep.rs`).
    fn begin(m: &Memory, game: &Game) {
        let counts = (game.host().now() * 1e7).round() as u64;
        let words = |v: u64| [v as u32, (v >> 32) as u32];
        m.write(CAVE + 0x30, &words(counts));
        m.write(CAVE + 0x38, &words(0));
        m.write(0x5a_d1f8, &words(counts));
        m.write(0x58_7a00, &[(counts / 10_000) as u32]);
        // the limiter counts its units from here
        m.write(
            0x5a_d208,
            &[(counts / 10_000) as u32, counts as u32, (counts >> 32) as u32],
        );
        m.write(0x5a_d200, &[10_000_000, 0]);
        m.write(0x8e_3548, &[game.pacing().start() as u32]);
        let rng = game.generators();
        m.write(0x59_261c, &[rng.app.0]);
        m.write(0x58_f3d4, &[rng.engine.0]);
    }
}
