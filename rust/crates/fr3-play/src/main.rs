//! `fr3-play`: Ford Racing 3.
//!
//! ```sh
//! fr3-play [--game DIR] [--save FILE] [--window WIDTHxHEIGHT] [--language N] [--no-intro] [nomusic] [nosound] [no_particles]
//!          [--name NAME] [--address A] [--broadcast A] [--another]
//! fr3-play capture --out DIR (--script FILE | --steps "key Return; ...") [--size 640x480] [--hz 60] [--fast] [--intro] [--sound]
//! fr3-play packs --game DIR --out DIR [--level 19] [--only JAPBF,COBRA,...]
//! ```
//!
//! Without `--game` the game is read from `base.pak` and the packs beside the program, if they are there, else from `../game`. The driver
//! profiles are kept in `SAVEDATA/AUTOSAVE/AUTOSAVE` of the game's directory, as the original keeps them, or beside the packs. `capture` begins
//! without a driver, or with a copy of `--save FILE`, and writes `autosave` in the folder of its output.
//!
//! `--window`: a window of this size; without it the game covers the monitor (`WindowMode=borderless`). `--language`: 0 English, 2 French,
//! 3 German, 4 Italian, 5 Spanish. `nomusic`, `nosound` and `no_particles` are the original's own arguments. On Windows language, sound, name of the driver and
//! network interface come from the registry key of the original (`settings`), if it is there. Without `--address` network games go by
//! the last interface that is not loopback, as in the original (`interfaces`). `--broadcast`: LAN SEARCH asks this address (255.255.255.255 for
//! all) and can find sessions; without it, it finds none, as in the original. `--another`: begins although another copy runs, which the original does not (`copy`).

// no window of a console beside the game, as the original
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    fr3_play::copy::use_console();
    if let Err(error) = native::main() {
        eprintln!("fr3-play: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::net::Ipv4Addr;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use fr3_audio::original::device::Device;
    use fr3_audio::original::output::Output;
    use fr3_net::Network;
    use fr3_play::capture::{self, Draw};
    use fr3_play::files::packs::{self, BASE};
    use fr3_play::files::{GameFiles, PackSet};
    use fr3_play::gameflow::network::Settings;
    use fr3_play::gameflow::saves::SaveFile;
    use fr3_play::gameflow::{Options, Speakers};
    use fr3_play::settings::{Registry, Settings as Original};
    use fr3_play::window::{App, Start};
    use fr3_play::{copy, interfaces, window};
    use fr3_vfs::DirVfs;
    use winit::event_loop::EventLoop;

    /// The arguments of the command line.
    struct Arguments(Vec<String>);

    impl Arguments {
        fn has(&self, name: &str) -> bool {
            self.0.iter().any(|a| a == name)
        }

        fn text(&self, name: &str) -> Option<&str> {
            let at = self.0.iter().position(|a| a == name)?;
            self.0.get(at + 1).map(String::as_str)
        }

        fn number<T: std::str::FromStr>(&self, name: &str, otherwise: T) -> Result<T, String> {
            match self.text(name) {
                Some(text) => text.parse().map_err(|_| format!("{name} {text}: no number")),
                None => Ok(otherwise),
            }
        }

        fn size(&self, name: &str) -> Result<Option<[u32; 2]>, String> {
            let Some(text) = self.text(name) else { return Ok(None) };
            let size = text
                .split_once('x')
                .and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
            size.map(Some)
                .ok_or_else(|| format!("{name} {text}: WIDTHxHEIGHT is wanted"))
        }
    }

    /// The files of the game, and the directory in which the save file lies.
    fn open_files(arguments: &Arguments) -> Result<(GameFiles, PathBuf), String> {
        let beside = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.to_owned()));
        let packs = beside.filter(|dir| arguments.text("--game").is_none() && dir.join(BASE).is_file());
        if let Some(dir) = packs {
            let base = std::fs::read(dir.join(BASE)).map_err(|e| format!("{BASE}: {e}"))?;
            let from = dir.clone();
            let set = PackSet::new(&base, Box::new(move |name| std::fs::read(from.join(name)).ok()))?;
            return Ok((GameFiles::from_packs(set), dir));
        }
        let dir = PathBuf::from(arguments.text("--game").unwrap_or("../game"));
        let vfs = DirVfs::open(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok((GameFiles::from_vfs(vfs), dir))
    }

    /// Warnings and errors go to the console.
    struct Console;

    impl log::Log for Console {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Warn && metadata.target().starts_with("fr3")
        }

        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) {
                eprintln!("fr3-play: {}", record.args());
            }
        }

        fn flush(&self) {}
    }

    pub fn main() -> Result<(), String> {
        if log::set_logger(&Console).is_ok() {
            log::set_max_level(log::LevelFilter::Warn);
        }
        let arguments = Arguments(std::env::args().skip(1).collect());
        match arguments.0.first().map(String::as_str) {
            Some("capture") => run_capture(&arguments),
            Some("packs") => write_packs(&arguments),
            // whoever starts the game from the desktop has no console
            _ => play(&arguments).inspect_err(|error| {
                if cfg!(windows) {
                    copy::say(error);
                }
            }),
        }
    }

    /// Network games: `--name` of the driver, `--address` of the interface, `--broadcast` address of its network.
    fn network(arguments: &Arguments, original: Option<&Original>) -> Result<Settings, String> {
        let mut online = Settings::default();
        if let Some(original) = original {
            online.name.clone_from(&original.name);
            let mut udp = online.network;
            let wanted = original.interface.as_deref();
            online.network.address = interfaces::choose(wanted, &interfaces::own(), |name| udp.resolve(name));
        }
        if let Some(name) = arguments.text("--name") {
            online.name = name.to_owned();
        }
        online.network.address = arguments.number("--address", online.network.address)?;
        if arguments.has("--broadcast") {
            online.network.broadcast = Some(arguments.number("--broadcast", Ipv4Addr::BROADCAST)?);
        }
        Ok(online)
    }

    fn save_file(arguments: &Arguments, dir: &Path) -> SaveFile {
        arguments
            .text("--save")
            .map_or_else(|| SaveFile::of_game(dir), SaveFile::at)
    }

    fn play(arguments: &Arguments) -> Result<(), String> {
        let original = Original::new(&Registry::read(), arguments.0.iter().map(String::as_str));
        let language = arguments.number("--language", original.language)?;
        let only = copy::Only::claim("fr3-play.lock");
        if only.is_none() && !arguments.has("--another") {
            copy::say(&copy::already_running(language));
            return Ok(());
        }
        let (files, dir) = open_files(arguments)?;
        let saves = Box::new(save_file(arguments, &dir));
        let output = Output::open()
            .inspect_err(|e| eprintln!("fr3-play: no sound: {e}"))
            .ok();
        let device = output
            .as_ref()
            .map_or_else(|| Arc::new(Mutex::new(Device::new(48_000))), Output::device);
        let skip_intro = arguments.has("--no-intro");
        let online = network(arguments, Some(&original))?;
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let seed = since.map_or(1, |t| t.as_millis() as u32);
        let size = arguments.size("--window")?;
        let start = Start {
            files: files.get.clone(),
            size,
            options: Box::new(move |pads| {
                Ok(Options {
                    files,
                    saves,
                    speakers: Speakers::Here(device),
                    language,
                    off: original.off,
                    particles: original.particles,
                    skip_intro,
                    seed,
                    devices: pads.list(),
                    online,
                })
            }),
        };
        let event_loop = EventLoop::<window::Event>::with_user_event()
            .build()
            .map_err(|e| e.to_string())?;
        let mut app = App::new(start, event_loop.create_proxy());
        event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
        app.error.map_or(Ok(()), Err)
    }

    fn run_capture(arguments: &Arguments) -> Result<(), String> {
        let (files, _) = open_files(arguments)?;
        let out = PathBuf::from(arguments.text("--out").unwrap_or("capture"));
        let text = match (arguments.text("--script"), arguments.text("--steps")) {
            (Some(path), _) => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
            (None, Some(steps)) => steps.to_owned(),
            _ => return Err("capture needs --script FILE or --steps \"...\"".to_owned()),
        };
        let error = |e: std::io::Error| format!("{}: {e}", out.display());
        std::fs::create_dir_all(&out).map_err(error)?;
        let save = out.join("autosave");
        match arguments.text("--save") {
            Some(from) => drop(std::fs::copy(from, &save).map_err(|e| format!("{from}: {e}"))?),
            None if save.exists() => std::fs::remove_file(&save).map_err(error)?,
            None => {}
        }
        let report = capture::run(capture::Script {
            files,
            saves: Box::new(SaveFile::at(save)),
            text,
            size: arguments.size("--size")?.unwrap_or([640, 480]),
            refresh_rate: arguments.number("--hz", 60)?,
            intro: arguments.has("--intro"),
            draw: if arguments.has("--fast") {
                Draw::BeforeShots
            } else {
                Draw::All
            },
            sound_rate: if arguments.has("--sound") { 48_000 } else { 0 },
            language: arguments.number("--language", 0)?,
            online: network(arguments, None)?,
            live: arguments.has("--live"),
            out,
        })?;
        println!("{report}");
        Ok(())
    }

    fn write_packs(arguments: &Arguments) -> Result<(), String> {
        let dir = PathBuf::from(arguments.text("--game").unwrap_or("../game"));
        let vfs = DirVfs::open(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let out = PathBuf::from(arguments.text("--out").ok_or("packs needs --out DIR")?);
        let level = arguments.number("--level", 19)?;
        let only: Option<Vec<String>> = arguments
            .text("--only")
            .map(|names| names.split(',').map(str::to_lowercase).collect());
        // tracks and cars that are left out are not offered: the others stay
        let wanted = |pack: &str| {
            let name = pack.strip_prefix("track-").or(pack.strip_prefix("car-"));
            let (Some(name), Some(only)) = (name, &only) else {
                return true;
            };
            only.iter().any(|o| name.trim_end_matches(".pak") == o)
        };
        let (count, bytes) = packs::write_all(&vfs, &out, level, &wanted)?;
        println!("{count} packs, {bytes} bytes in {}", out.display());
        Ok(())
    }
}
