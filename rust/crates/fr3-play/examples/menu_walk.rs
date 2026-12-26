//! The finished pictures of the port and of the running original, pass by pass, on a way through the menus. `scripts/reference/probes/menu_walk.py` starts the
//! original with the clock of `lockstep.py`; this program plays a script in the port, gives the original the same keys and compares what both show after
//! every pass of the main loop.
//!
//! ```sh
//! menu_walk --pid PID --script FILE --out DIR [--save FILE] [--size 640x480] [--hz 60] [--language 0] [--display :1] [--every 1]
//! menu_walk --script FILE --out DIR ..               the port alone; writes a picture for each @NAME, as it is at the end of that part
//! menu_walk --make new|half|half7|last|many|all --out FILE           a save file
//! ```
//!
//! A script is words; `#` begins a remark. `Down` presses a key for 3 passes and waits 24 more; `Down:3+5` says both numbers. `x1c` is a key by its number. `30` waits 30 passes.
//! `@NAME` names what follows in the report. `module=19` waits until this page is open. `'text'` types into a name box. `wheel=1` turns the mouse wheel up.
//! `+c`, `-c`: the key stays down, goes up. `race=0`: waits until no race is loaded; also `stage` and `raceState`.
//! `focus=0`, `focus=1`: the window loses the focus, gets it. `click=1`, `click=3`: a mouse button, `point=NUMBER`: the pointer goes to pixel NUMBER / 10000, NUMBER % 10000.
//! `dark` .. `light`: neither draws in between, which saves the time of a race that is not looked at.
//! `pilot=1`, `pilot=0`: the arrow keys follow the racing line, or not; `way=1.98`: the car of player 1 is put there, laps from the start, with 40 m/s.
//! `won=1`, `finished=1`, `place=1`: the result of the race while RACE RESULTS is open, as `force` of `fr3-play capture`.

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    if let Err(error) = linux::main() {
        eprintln!("menu_walk: {error}");
        std::process::exit(1);
    }
}

#[cfg(target_os = "linux")]
#[path = "../tests/menus/mod.rs"]
mod menus;

#[cfg(target_os = "linux")]
mod linux {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, VecDeque};
    use std::fs::File;
    use std::os::unix::fs::FileExt;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::time::Duration;

    use crate::menus::{self, Card, EVERY, Recording, SPEED, kind};
    use fr3_base::num::wrap01;
    use fr3_base::r;
    use fr3_career::Career;
    use fr3_career::unlock::Item;
    use fr3_play::files::GameFiles;
    use fr3_play::gameflow::Game;
    use fr3_play::host::{Force, Host};
    use fr3_play::keyboard::by_name;
    use fr3_sim::World;
    use fr3_sim::track::line;
    use fr3_sim::world::car::control;
    use fr3_sim::world::race::race_state;
    use fr3_vfs::DirVfs;

    const CAVE: u32 = 0x8f_dc00;
    const FLOW: u32 = 0x59_17b4;

    struct Memory(File, u32);

    impl Memory {
        fn bytes(&self, at: u32, len: usize) -> Vec<u8> {
            let mut out = vec![0; len];
            self.0
                .read_exact_at(&mut out, u64::from(at))
                .expect("the original is gone");
            out
        }

        fn u32(&self, at: u32) -> u32 {
            u32::from_le_bytes(self.bytes(at, 4).try_into().expect("4 bytes"))
        }

        fn write(&self, at: u32, words: &[u32]) {
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            self.0.write_at(&bytes, u64::from(at)).expect("the original is gone");
        }

        fn wait(&self, what: &str, done: impl Fn() -> bool) -> Result<(), String> {
            let since = std::time::Instant::now();
            while !done() {
                std::thread::sleep(Duration::from_micros(60));
                if since.elapsed().as_secs() > 60 || !Path::new(&format!("/proc/{}", self.1)).exists() {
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

        /// What Direct3D has drawn last: B, G, R, X.
        fn picture(&self, [width, height]: [u32; 2]) -> Result<Vec<u8>, String> {
            self.write(CAVE + 0xc, &[self.u32(CAVE + 0x7c)]);
            self.write(CAVE + 8, &[1]);
            self.wait("picture", || self.u32(CAVE + 8) == 0)?;
            let (pitch, bits) = (self.u32(CAVE + 0x74), self.u32(CAVE + 0x78));
            let all = self.bytes(bits, (pitch * height) as usize);
            Ok(all
                .chunks(pitch as usize)
                .flat_map(|r| r[..width as usize * 4].to_vec())
                .collect())
        }

        /// Changes the results record or the race positions.
        fn force(&self, force: Force) {
            let results = self.u32(FLOW) + 0xc44;
            let place = match force {
                Force::Won(v) => return self.write(results, &[v as u32]),
                Force::Finished(v) => return self.write(results + 4, &[v as u32]),
                Force::Place(place) => place as u8,
                _ => return,
            };
            let race = self.u32(self.u32(0x59_2278) + 4);
            let own = self.u32(self.u32(race + 0x1b4) + 4) + 0x1d8;
            let now = self.bytes(own, 1);
            let mut model = self.u32(self.u32(0x59_4af0) + 0x10);
            while model != 0 {
                let car = self.u32(self.u32(self.u32(model + 0x20) + 0xc) + 4) + 0x1d8;
                if now[0] != place && self.bytes(car, 1)[0] == place {
                    self.0.write_at(&now, u64::from(car)).expect("the original is gone");
                }
                model = self.u32(model + 0x10);
            }
            self.0.write_at(&[place], u64::from(own)).expect("the original is gone");
        }

        /// Puts player 1 on the track (0x50b1f0), as [`Force::Way`] does in the port.
        fn place(&self, world: &World, laps: f32, speed: f32) -> Result<(), String> {
            const CODE: u32 = CAVE + 0x380;
            let along = line::forward(&world.line, wrap01(laps));
            let velocity = along.times(r(speed));
            let numbers = CODE + 0x28;
            let mut code: Vec<u8> = (0..4u32)
                .rev()
                .flat_map(|word| [vec![0xff, 0x35], (numbers + 4 * word).to_le_bytes().to_vec()].concat())
                .collect();
            code.extend([0xba, 0xf0, 0xb1, 0x50, 0x00, 0xff, 0xd2, 0xc3]);
            self.0.write_all_at(&code, u64::from(CODE)).map_err(|e| e.to_string())?;
            self.write(numbers, &[laps.to_bits(), 0, numbers + 0x10, numbers + 0x20]);
            self.write(numbers + 0x10, &[along.x, along.y, along.z].map(f32::to_bits));
            self.write(numbers + 0x20, &[velocity.x, velocity.y, velocity.z].map(f32::to_bits));
            let own = self.u32(self.u32(self.u32(self.u32(0x59_2278) + 4) + 0x1b4) + 4);
            let mut model = self.u32(self.u32(0x59_4af0) + 0x10);
            while model != 0 {
                if self.u32(self.u32(self.u32(model + 0x20) + 0xc) + 4) == own {
                    self.write(CAVE + 0xc, &[CODE, model + 0x20, 0, 0, 0]);
                    self.write(CAVE + 8, &[1]);
                    self.wait("call", || self.u32(CAVE + 8) == 0)?;
                }
                model = self.u32(model + 0x10);
            }
            Ok(())
        }

        /// Takes the four calls that draw triangles out of Direct3D (as `lockstep.py`), or puts them back.
        fn draw(&self, dark: &mut Option<[u32; 4]>, light: bool) {
            let methods = self.u32(self.u32(0x5b_36f4)) + 4 * 81;
            match dark.take() {
                None if !light => {
                    *dark = Some(std::array::from_fn(|i| self.u32(methods + 4 * i as u32)));
                    // `nothing4`, `nothing7`, `nothing5`, `nothing9` in its table
                    let nothing = [5, 7, 6, 8].map(|i| self.u32(CAVE + 0x100 + 4 * i));
                    self.write(methods, &nothing);
                }
                Some(old) if light => self.write(methods, &old),
                same => *dark = same,
            }
        }

        fn flow(&self, at: u32) -> i32 {
            self.u32(self.u32(FLOW) + at) as i32
        }
    }

    #[derive(Clone, Debug)]
    enum Step {
        Key(u8, bool),
        Passes(u32),
        Name(String),
        Until(String, i32),
        Type(char),
        Wheel(f32),
        Force(Force),
        Light(bool),
        Pilot(bool),
        Way(f32),
        Focus(bool),
        Click(u8),
        Point(i32),
    }

    fn read_script(text: &str) -> Result<VecDeque<Step>, String> {
        let mut out = VecDeque::new();
        let words = text
            .lines()
            .map(|l| l.split('#').next().unwrap_or_default())
            .flat_map(str::split_whitespace);
        for word in words {
            if word == "dark" || word == "light" {
                out.push_back(Step::Light(word == "light"));
            } else if let Ok(n) = word.parse() {
                out.push_back(Step::Passes(n));
            } else if let Some(name) = word.strip_prefix('@') {
                out.push_back(Step::Name(name.to_owned()));
            } else if let Some(text) = word.strip_prefix('\'') {
                for c in text.trim_end_matches('\'').chars() {
                    out.extend([Step::Type(c), Step::Passes(3)]);
                }
            } else if let Some(laps) = word.strip_prefix("way=") {
                out.push_back(Step::Way(laps.parse().map_err(|_| format!("{word}: no number"))?));
            } else if let Some((name, value)) = word.split_once('=') {
                let number = value.parse::<i32>().map_err(|_| format!("{word}: no number"))?;
                out.push_back(match name {
                    "wheel" => Step::Wheel(number as f32),
                    "won" => Step::Force(Force::Won(number)),
                    "finished" => Step::Force(Force::Finished(number)),
                    "place" => Step::Force(Force::Place(number)),
                    "pilot" => Step::Pilot(number != 0),
                    "focus" => Step::Focus(number != 0),
                    "click" => Step::Click(number as u8),
                    "point" => Step::Point(number),
                    _ => Step::Until(name.to_owned(), number),
                });
            } else {
                let key = |name: &str| {
                    let number = name.strip_prefix('x').filter(|n| n.len() == 2);
                    let number = number.and_then(|n| u8::from_str_radix(n, 16).ok());
                    let number = number.or_else(|| by_name(name).map(|k| k.0));
                    number.ok_or_else(|| format!("no key {name}"))
                };
                match (word.strip_prefix('+'), word.strip_prefix('-')) {
                    (Some(name), _) => out.push_back(Step::Key(key(name)?, true)),
                    (_, Some(name)) => out.push_back(Step::Key(key(name)?, false)),
                    _ => {
                        let (name, times) = word.split_once(':').unwrap_or((word, "3+24"));
                        let (down, gap) = times.split_once('+').unwrap_or((times, "24"));
                        let number = |t: &str| t.parse().map_err(|_| format!("{word}: no number"));
                        let key = key(name)?;
                        out.extend([Step::Key(key, true), Step::Passes(number(down)?)]);
                        out.extend([Step::Key(key, false), Step::Passes(number(gap)?)]);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Arrow keys by which a simple pilot drives the car of player 1 along the racing line (as in `lockstep.rs`).
    fn drive(world: Option<&World>) -> [(u8, bool); 4] {
        const KEYS: [u8; 4] = [0xc8, 0xd0, 0xcb, 0xcd];
        let racing = |w: &&World| w.flow.race_state == race_state::RACING && w.session.paused == 0;
        let car = world.filter(racing).and_then(|w| {
            let car = &w.cars[w.session.players[0]?.i()];
            (car.control == control::PLAYER_ACTIVE).then_some((w, car))
        });
        let Some((w, car)) = car else {
            return KEYS.map(|k| (k, false));
        };
        let angle = |metres: f32| {
            let u = (car.progress + metres / w.line.length).rem_euclid(1.0);
            let to = line::racing_line(&w.line, u);
            let way = [to.x - car.matrix.pos.x, to.z - car.matrix.pos.z];
            let (right, forward) = (car.matrix.right, car.matrix.forward);
            (way[0] * right.x + way[1] * right.z).atan2(way[0] * forward.x + way[1] * forward.z)
        };
        let (near, far) = (angle(8.0 + car.speed * 0.5), angle(20.0 + car.speed * 1.6));
        let fast = car.speed > 18.0 && far.abs() * car.speed > 22.0;
        let down = [!fast, fast, near < -0.03, near > 0.03];
        std::array::from_fn(|i| (KEYS[i], down[i]))
    }

    /// What was seen of one named part of the way.
    #[derive(Default)]
    struct Part {
        passes: u32,
        equal: u32,
        /// Passes with a pixel that differs by more than 16 of 255.
        far: u32,
        /// Most pixels that differ by more than 2, more than 16, and where.
        worst: (usize, usize, u32),
    }

    struct Walk {
        steps: VecDeque<Step>,
        left: u32,
        waited: u32,
        part: String,
        parts: BTreeMap<(u32, String), Part>,
        order: u32,
        pass: u32,
        started: bool,
        forced: Vec<Force>,
        /// Without light: what the original draws with.
        dark: Option<[u32; 4]>,
        is_dark: bool,
        pilot: bool,
        bad: usize,
        saved: usize,
        first_picture: [u32; 2],
        /// Pictures of the original so far.
        pictures: u32,
        /// How the clocks were in the last pass.
        times: String,
        way: Vec<i32>,
        /// Whose views are shown.
        shown: Option<Vec<i32>>,
        /// Above 0 in the first three passes of another page, another state of the race or other views.
        changed: u32,
        failed: Option<String>,
        done: bool,
        recording: Recording,
    }

    fn write_png(path: &Path, [width, height]: [u32; 2], rgb: &[u8]) -> Result<(), String> {
        let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgb).map_err(|e| e.to_string())
    }

    /// Original, port, and the difference times 8, one below the other.
    fn write_pictures(path: &Path, [width, height]: [u32; 2], port: &[u8], original: &[u8]) -> Result<(), String> {
        let mut rgb = Vec::with_capacity((width * height * 9) as usize);
        let (p, o) = (port.as_chunks::<4>().0, original.as_chunks::<4>().0);
        rgb.extend(o.iter().flat_map(|o| [o[2], o[1], o[0]]));
        rgb.extend(p.iter().flat_map(|p| [p[0], p[1], p[2]]));
        let d = |a: u8, b: u8| (a.abs_diff(b)).saturating_mul(8);
        rgb.extend(
            p.iter()
                .zip(o)
                .flat_map(|(p, o)| [d(p[0], o[2]), d(p[1], o[1]), d(p[2], o[0])]),
        );
        write_png(path, [width, height * 3], &rgb)
    }

    fn compare(port: &[u8], original: &[u8]) -> (usize, usize) {
        let pairs = port.as_chunks::<4>().0.iter().zip(original.as_chunks::<4>().0);
        let mut counts = (0, 0);
        for (p, o) in pairs {
            let d = p[0].abs_diff(o[2]).max(p[1].abs_diff(o[1])).max(p[2].abs_diff(o[0]));
            counts.0 += usize::from(d > 2);
            counts.1 += usize::from(d > 16);
        }
        counts
    }

    /// A save file with a driver: `half` has a part of everything (with a number another one), `all` is unlocked by the cheat, `many` has a driver in each place.
    fn make(kind: &str, game: &str, language: i32) -> Result<Vec<u8>, String> {
        let files = GameFiles::from_vfs(DirVfs::open(game).map_err(|e| e.to_string())?);
        let get = files.get.clone();
        let mut career = Career::new(&*get, language)?;
        career.current = Some(0);
        career.name_profile("ANNA");
        let (kind, mut number) = match kind.strip_prefix("half") {
            Some(n) if !n.is_empty() => ("half", n.parse().map_err(|_| format!("half{n}: no number"))?),
            _ => (kind, 1u32),
        };
        let mut of = |n: u32| {
            number = number.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (number >> 16) % n
        };
        match kind {
            "new" => {}
            "all" => career.unlock_everything(),
            "many" => {
                let names = [
                    "WWWWWWWWWWWW",
                    "i",
                    "Jean-Pierre",
                    "M. O'Hara",
                    "0123456789",
                    "aaaaaaaaaaaa",
                ];
                for slot in 0..career.profiles.len() {
                    career.reset_profile(slot);
                    career.current = Some(slot);
                    career.name_profile(names[slot % names.len()]);
                    for car in career.content.challenges().into_iter().take(slot * 4) {
                        career.store_challenge_result(car, 3);
                    }
                    career.update_rating();
                }
                career.current = Some(0);
            }
            "half" => {
                for car in career.content.challenges() {
                    if of(2) == 0 {
                        career.store_challenge_result(car, 1 + of(3) as i32);
                        career.unlocks.set(0, Item::Token, car, true);
                    }
                }
                for item in [
                    Item::Car,
                    Item::Track,
                    Item::Cup,
                    Item::GameMode,
                    Item::Competition,
                    Item::Challenge,
                    Item::Shield,
                ] {
                    for i in item.first_index()..career.unlocks.lists[item as usize].len() {
                        if of(5) < 2 {
                            career.unlocks.set(0, item, i, true);
                        }
                    }
                }
                for result in career.profiles[0].cup_results[1..].iter_mut() {
                    *result = of(7) as i32;
                }
                career.cups[0].active = 1;
                career.cups[0].cup = 2;
                career.cups[0].car = career.content.car_by_name("MUSTANG_GT").map_or(0, |c| c as i32);
                career.cups[0].rounds_raced = 1;
                for (entrant, place) in [2, 1, 3, 4, 6, 5].into_iter().enumerate() {
                    career.cups[0].places[entrant][0] = place;
                }
                career.profiles[0].help_seen = [0, 1, 0, 1, 0];
                career.profiles[0].best_drift = 31.5;
                career.profiles[0].best_air = 12.25;
                career.profiles[0].best_wheelspin = 3.75;
                career.offer_lap(3, 5, 41.234);
                career.update_rating();
                career.reset_profile(1);
                career.profiles[1].name.set("Bob Long-Name");
                career.profiles[1].high_score_name.set("Bob Long-Name");
            }
            // one challenge and one round are missing
            "last" => {
                let all = career.content.challenges();
                let open = fr3_career::challenge::cars_of_theme(&career.content, 6);
                for car in all.into_iter().filter(|c| Some(c) != open.first()) {
                    career.store_challenge_result(car, 3);
                    career.unlocks.set(0, Item::Token, car, true);
                }
                for theme in [1, 2, 3, 4, 5, 7] {
                    career.unlocks.set(0, Item::Shield, theme, true);
                }
                career.profiles[0].cup_results[2..].fill(1);
                let first = career.content.cups[0].clone();
                career.cups[0].active = 1;
                career.cups[0].cup = 1;
                career.cups[0].car = career.content.car_by_name("COBRA").map_or(0, |c| c as i32);
                career.cups[0].rounds_raced = first.rounds.len() as i32 - 1;
                for (entrant, places) in career.cups[0].places.iter_mut().enumerate() {
                    places[..first.rounds.len() - 1].fill(entrant as i32 + 1);
                }
                career.profiles[0].help_seen = [1; 5];
                career.update_rating();
            }
            _ => return Err(format!("no save file {kind}")),
        }
        Ok(fr3_career::save::save(&career))
    }

    pub fn main() -> Result<(), String> {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let text = |name: &str| {
            let at = arguments.iter().position(|a| a == name)?;
            arguments.get(at + 1).cloned()
        };
        let number = |name: &str, otherwise: u32| text(name).map_or(otherwise, |t| t.parse().expect("a number"));
        let game = text("--game").unwrap_or("../game".to_owned());
        let out = PathBuf::from(text("--out").ok_or("--out")?);
        let language = number("--language", 0) as i32;
        if let Some(kind) = text("--make") {
            return std::fs::write(&out, make(&kind, &game, language)?).map_err(|e| e.to_string());
        }
        let path = text("--script").ok_or("--script FILE")?;
        let steps = read_script(&std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?)?;
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let save = out.join("autosave.port");
        let _ = std::fs::remove_file(&save);
        if let Some(from) = text("--save") {
            std::fs::copy(&from, &save).map_err(|e| format!("{from}: {e}"))?;
        }
        let (pid, hz, every) = (number("--pid", 0), number("--hz", 60), number("--every", 1));
        let size = text("--size").unwrap_or("640x480".to_owned());
        let (width, height) = size.split_once('x').ok_or("--size WIDTHxHEIGHT")?;
        let size = [width, height].map(|n| n.parse::<u32>().expect("a number"));
        let display = text("--display").unwrap_or_default();
        let most = number("--pictures", 60) as usize;
        let memory = match pid {
            0 => None,
            _ => Some(Memory(
                (File::options().read(true).write(true))
                    .open(format!("/proc/{pid}/mem"))
                    .map_err(|e| format!("process {pid}: {e}"))?,
                pid,
            )),
        };
        let seed = memory.as_ref().map_or(1, |m| m.u32(0x59_261c));

        let walk = Rc::new(RefCell::new(Walk {
            steps,
            left: 0,
            waited: 0,
            part: "start".to_owned(),
            parts: BTreeMap::new(),
            order: 0,
            pass: 0,
            started: false,
            forced: Vec::new(),
            dark: None,
            is_dark: false,
            pilot: false,
            bad: 0,
            saved: 0,
            first_picture: [0; 2],
            pictures: 0,
            times: String::new(),
            way: Vec::new(),
            shown: None,
            changed: 0,
            failed: None,
            done: false,
            recording: Recording {
                head: [hz, seed, language as u32, size[0], size[1]],
                save: std::fs::read(&save).unwrap_or_default(),
                ..Recording::default()
            },
        }));
        let (walking, folder) = (walk.clone(), out.clone());
        let watch = move |game: &Game, picture: &[u8]| {
            let mut w = walking.borrow_mut();
            if let Err(error) = w.pass(game, memory.as_ref(), picture, &folder, size, every, &display, most) {
                println!("pass {}: {error}", w.pass);
                w.failed = Some(error);
            }
            !w.done && w.failed.is_none()
        };
        // alone only the pictures that are written
        let wanted = || {
            let w = walk.borrow();
            !w.is_dark && (pid != 0 || w.left <= 1)
        };
        menus::play(
            &Card::open(size)?,
            Path::new(&game),
            &save,
            [hz, seed, language as u32],
            wanted,
            watch,
        )?;
        let w = walk.borrow();
        if pid != 0 {
            std::fs::write(out.join("recording"), w.recording.bytes()).map_err(|e| e.to_string())?;
        }
        println!(
            "{:24} {:>6} {:>6} {:>6} {:>8} {:>8} pass",
            "part", "passes", "equal", "far", ">2", ">16"
        );
        let (mut all, mut equal) = (0, 0);
        for ((_, name), p) in &w.parts {
            println!(
                "{name:24} {:6} {:6} {:6} {:8} {:8} {}",
                p.passes, p.equal, p.far, p.worst.0, p.worst.1, p.worst.2
            );
            all += p.passes;
            equal += p.equal;
        }
        println!("all: {all} pictures, {equal} equal within 2 of 255");
        w.failed.clone().map_or(Ok(()), Err)
    }

    impl Walk {
        #[allow(clippy::too_many_arguments)]
        fn pass(
            &mut self,
            game: &Game,
            m: Option<&Memory>,
            port: &[u8],
            out: &Path,
            size: [u32; 2],
            every: u32,
            display: &str,
            most: usize,
        ) -> Result<(), String> {
            let host = game.host();
            self.pass += 1;
            let status = host.state().status.clone();
            let race_state = game.world().map_or(status.race_state, |w| w.flow.race_state);
            // the race may have ended behind the status
            let stage = game.flow().stage as i32;
            let have = [stage, status.module, status.depth as i32, race_state];
            let shown = game.world().map(|w| w.directors.iter().map(|d| d.enabled).collect());
            if have[..] != self.way[..] || shown != self.shown {
                self.changed = 3;
                self.shown = shown;
            }
            if have[..] != self.way[..] {
                println!(
                    "pass {} {}: stage, module, depth, race state {have:?}",
                    self.pass, self.part
                );
                self.way = have.to_vec();
            }
            if let Some(m) = m {
                self.compare(host, m, have, game.pacing().frame_dt, port, out, size, every, most)?;
            }
            self.changed = self.changed.saturating_sub(1);
            if self.left > 0 {
                self.left -= 1;
            }
            while self.left == 0 {
                let Some(step) = self.steps.front().cloned() else {
                    self.done = true;
                    break;
                };
                match step {
                    Step::Until(name, value) => {
                        let is = match name.as_str() {
                            "module" => have[1],
                            "stage" => have[0],
                            "raceState" => have[3],
                            "race" => i32::from(game.world().is_some()),
                            _ => return Err(format!("no number {name}")),
                        };
                        if is != value {
                            self.waited += 1;
                            if self.waited > 3000 {
                                return Err(format!("{name}={value} did not come true: {have:?}"));
                            }
                            break;
                        }
                        self.waited = 0;
                    }
                    Step::Passes(n) => self.left = n,
                    Step::Light(light) => {
                        self.is_dark = !light;
                        if let Some(m) = m {
                            m.draw(&mut self.dark, light);
                        }
                    }
                    Step::Pilot(on) => {
                        self.pilot = on;
                        self.keys(host, drive(None));
                    }
                    Step::Way(laps) => {
                        let world = game.world().ok_or("no race")?;
                        self.note([kind::WAY, laps.to_bits()]);
                        host.state_mut().forced.push(Force::Way(laps, SPEED));
                        if let Some(m) = m {
                            m.place(world, laps, SPEED)?;
                        }
                    }
                    Step::Focus(focused) => {
                        self.note([kind::FOCUS, u32::from(focused)]);
                        host.state_mut().focus(focused);
                        if let Some(m) = m {
                            m.write(0x58_78ac, &[u32::from(focused)]);
                        }
                    }
                    Step::Click(button) => {
                        self.note([kind::CLICK, u32::from(button)]);
                        host.state_mut().devices.clicks[usize::from(button != 1)] = true;
                        if m.is_some() {
                            x_event(display, &["click", &button.to_string()]);
                        }
                    }
                    // the port has nothing that asks for it
                    Step::Point(to) => {
                        if m.is_some() {
                            let (x, y) = (to / 10_000, to % 10_000);
                            x_event(display, &["mousemove", &x.to_string(), &y.to_string()]);
                        }
                    }
                    Step::Force(force) => {
                        self.note(match force {
                            Force::Won(v) => [kind::WON, v as u32],
                            Force::Finished(v) => [kind::FINISHED, v as u32],
                            Force::Place(v) => [kind::PLACE, v as u32],
                            _ => return Err("no such force".to_owned()),
                        });
                        host.state_mut().forced.push(force);
                        self.forced.push(force);
                    }
                    Step::Key(key, down) => {
                        self.note([if down { kind::DOWN } else { kind::UP }, u32::from(key)]);
                        host.state_mut().key(key, down);
                    }
                    Step::Name(name) => {
                        if m.is_none() && !port.is_empty() {
                            let rgb: Vec<u8> = port
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .flat_map(|p| [p[0], p[1], p[2]])
                                .collect();
                            write_png(&out.join(format!("{:03}_{}.png", self.order, self.part)), size, &rgb)?;
                        }
                        if let Some(m) = m.filter(|_| !port.is_empty()) {
                            let path = out.join(format!("part_{:03}_{}.png", self.order, self.part));
                            write_pictures(&path, size, port, &m.picture(size)?)?;
                        }
                        self.order += 1;
                        self.part = name;
                    }
                    Step::Type(c) => {
                        self.note([kind::CHARACTER, u32::from(c)]);
                        host.state_mut().character(c);
                        if m.is_some() {
                            x_event(display, &["type", &c.to_string()]);
                        }
                    }
                    Step::Wheel(n) => {
                        self.note([kind::WHEEL, n.to_bits()]);
                        host.state_mut().wheel += n;
                        if m.is_some() {
                            x_event(display, &["click", if n > 0.0 { "4" } else { "5" }]);
                        }
                    }
                }
                self.steps.pop_front();
            }
            if have[1] != 58 {
                self.forced.clear();
            }
            if let Some(m) = m {
                self.forced.iter().for_each(|&f| m.force(f));
            }
            if self.pilot {
                self.keys(host, drive(game.world()));
            }
            let keys = host.state().keys();
            if let Some(m) = m {
                // it gets them when it asks for them (`lockstep.py`): FR3AddOns looks into the buffer before that
                let mut bits = [0u32; 8];
                for k in (0..256).filter(|&k| keys[k]) {
                    bits[k / 32] |= 1 << (k % 32);
                }
                m.write(CAVE + 0x2c, &[1]);
                m.write(CAVE + 0x80, &bits);
            }
            Ok(())
        }

        /// The keys of the pilot.
        fn keys(&mut self, host: &Host, keys: [(u8, bool); 4]) {
            for (key, down) in keys {
                if host.state().devices.keys[usize::from(key)] != down {
                    self.note([if down { kind::DOWN } else { kind::UP }, u32::from(key)]);
                    host.state_mut().key(key, down);
                }
            }
        }

        fn note(&mut self, [kind, value]: [u32; 2]) {
            self.recording.events.push([self.pass, kind, value]);
        }

        /// Lets the original make the pass that the port has made, and compares.
        #[allow(clippy::too_many_arguments)]
        fn compare(
            &mut self,
            host: &Host,
            m: &Memory,
            got: [i32; 4],
            frame_dt: f32,
            port: &[u8],
            out: &Path,
            size: [u32; 2],
            every: u32,
            most: usize,
        ) -> Result<(), String> {
            let pictures = |host: &Host| [host.state().pictures as u32, m.u32(CAVE + 0x68)];
            if self.started {
                m.pass()?;
            } else {
                begin(m, host.now());
                self.first_picture = pictures(host);
                self.started = true;
            }
            let mut have = [0xba0, 0xba8, 0xbfc, 0xc10].map(|at| m.flow(at));
            if matches!(have[0], 2 | 3 | 4 | 0x15 | 0x17) {
                // the steps of the rewards are one stage in the port
                have[0] = 2;
            }
            if self.pass > 1 && have != got {
                let path = out.join(format!("lost_{}.png", self.pass));
                write_pictures(&path, size, port, &m.picture(size)?)?;
                return Err(format!("the port is at {got:?}, the original at {have:?}"));
            }
            let [a, b] = pictures(host);
            let clock = u64::from(m.u32(CAVE + 0x30)) | u64::from(m.u32(CAVE + 0x34)) << 32;
            let times = format!(
                "pass {}: pictures {} {}, clocks {:.4} {:.4}, length of the pass {:.4} {:.4}",
                self.pass,
                a - self.first_picture[0],
                b - self.first_picture[1],
                host.now(),
                clock as f64 / 1e7,
                frame_dt,
                f32::from_bits(m.u32(0x58_79f4)),
            );
            if a - self.first_picture[0] != b - self.first_picture[1] {
                println!("{}\n{times}", self.times);
                self.first_picture = [a, b];
            }
            self.times = times;
            // what is in Direct3D's buffer in a pass without a picture nobody sees
            let shown = std::mem::replace(&mut self.pictures, b) != b;
            if shown && self.pass > 1 && self.pass.is_multiple_of(every) && !port.is_empty() && !self.is_dark {
                let original = m.picture(size)?;
                if self.pass.is_multiple_of(EVERY) || self.changed > 0 {
                    let boxes = menus::boxes(&original, size, [2, 1, 0]);
                    let boxes = boxes.iter().map(|m| m.round() as u8).collect();
                    (self.recording.pictures).push((self.pass, have[1] as u32, boxes));
                }
                let (near, far) = compare(port, &original);
                let key = (self.order, self.part.clone());
                let part = self.parts.entry(key).or_default();
                part.passes += 1;
                part.equal += u32::from(near == 0);
                part.far += u32::from(far > 0);
                if (far, near) > (part.worst.1, part.worst.0) {
                    part.worst = (near, far, self.pass);
                }
                let bad = far * 4 + near;
                let changed = bad > self.bad * 2 + 8;
                if near >= 60 && (changed || have[0] == 2) && self.saved < most {
                    self.saved += 1;
                    let name = format!("{:05}_{}.png", self.pass, self.part);
                    write_pictures(&out.join(name), size, port, &original)?;
                }
                if changed || self.bad > 0 && bad == 0 {
                    println!(
                        "pass {} {} module {}: {near} pixels differ, {far} by more than 16",
                        self.pass, self.part, have[1]
                    );
                    self.bad = bad;
                } else if bad < self.bad / 2 {
                    self.bad = bad;
                }
            }
            Ok(())
        }
    }

    /// What reaches the original as a message of its window; it needs a moment on its way through the X server and Wine.
    fn x_event(display: &str, words: &[&str]) {
        let _ = std::process::Command::new("xdotool")
            .env("DISPLAY", display)
            .args(words)
            .status();
        std::thread::sleep(Duration::from_millis(250));
    }

    /// Both begin with the same clock.
    fn begin(m: &Memory, now: f64) {
        let counts = (now * 1e7).round() as u64;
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
    }
}
