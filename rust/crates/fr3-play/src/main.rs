//! `fr3-play`: the playable Rust build.
//!
//! ```sh
//! fr3-play [--game DIR]                  # the menu: pick the mode, track, car, laps, difficulty and gearbox
//! fr3-play [--game DIR] [--race] [--track ICEAF] [--car FORD_GT] [--laps 3] [--mode RACING] [--difficulty 1]
//!          [--manual] [--autopilot] [--anisotropy 1..16] [--quit-after SECONDS]   # straight into a race
//! fr3-play [--game DIR] --cup COMPETITION1 [--round 1] [--manual] [--autopilot] ...   # a COMP.DAT cup's round
//! fr3-play [--save-dir DIR] ...          # where the cup in progress is saved (cup-progress.json)
//! fr3-play capture --out DIR [--width 1280] [--height 720] [--seconds 40] [--shots 1,4,10,20] [--hold-throttle]
//!          [--camera-switches 50,55] (plus the race or cup options above)
//! fr3-play pack --out web/race.pak [--plain] [--level 19]   # the files one race reads, compressed (see assets)
//! fr3-play packs --out DIR [--tracks A,B|all] [--cars X,Y|all]   # base.pak plus a pack per track and car (see pack)
//! fr3-play --pack race.pak ...            # play from a pack (or DIR/base.pak) instead of a game directory
//! ```
//!
//! With neither `--game` nor `--pack`, a `base.pak` (or `race.pak`) next to the executable is used if there is one
//! (the downloads ship that way), else `../game`.
//!
//! The Shuffle Competition cup in progress is saved after each round in `cup-progress.json`, in `--save-dir DIR` or
//! else the per-user data directory (`$XDG_DATA_HOME/fr3-play`, `~/.local/share/fr3-play`, `~/Library/Application
//! Support/fr3-play` on macOS, `%APPDATA%\fr3-play` on Windows), in the WebGL build's format (see `cup_progress`).

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use std::path::PathBuf;

    use fr3_play::app::{App, RunOptions, UserEvent};
    use fr3_play::assets::{MemVfs, RecordingVfs};
    use fr3_play::front::{Files, MANIFEST, Manifest};
    use fr3_play::session::{RaceSetup, playable_mode};
    use fr3_vfs::DirVfs;
    use winit::event_loop::EventLoop;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let has = |name: &str| args.iter().any(|a| a == name);
    let list = |name: &str| -> Vec<f64> {
        flag(name).map_or_else(Vec::new, |v| v.split(',').filter_map(|x| x.parse().ok()).collect())
    };
    let fail = |message: String| -> ! {
        eprintln!("fr3-play: {message}");
        std::process::exit(1);
    };
    let beside_exe = std::env::current_exe().ok().and_then(|exe| {
        let dir = exe.parent()?.to_path_buf();
        ["base.pak", "race.pak"]
            .iter()
            .map(|name| dir.join(name))
            .find(|pak| pak.is_file())
    });
    let command = args.first().map(String::as_str);
    let pack_path = flag("--pack")
        .map(PathBuf::from)
        .or_else(|| beside_exe.filter(|_| flag("--game").is_none() && !matches!(command, Some("pack" | "packs"))));
    let mut files = match &pack_path {
        Some(path) => {
            let bytes = std::fs::read(path).unwrap_or_else(|e| fail(format!("{}: {e}", path.display())));
            let mut vfs = MemVfs::from_pack(&bytes).unwrap_or_else(|e| fail(format!("{}: {e}", path.display())));
            // The front end's packs beside it (a pack set's ui.pak and the title's background; the other
            // backgrounds are read when a screen shows them); without them the simple menu runs.
            let mut loaded = std::collections::BTreeSet::new();
            for name in [fr3_play::front::UI_PACK, fr3_play::front::UI_TITLE_PACK] {
                let ui = path.with_file_name(name);
                if let Ok(bytes) = std::fs::read(&ui) {
                    match MemVfs::from_pack(&bytes) {
                        Ok(pack) => {
                            vfs.extend(pack);
                            loaded.insert(name.to_owned());
                        }
                        Err(e) => eprintln!("{}: {e}", ui.display()),
                    }
                }
            }
            match fr3_vfs::Vfs::read(&vfs, MANIFEST) {
                Ok(manifest) => Files::Packs {
                    vfs,
                    manifest: Manifest::parse(&String::from_utf8_lossy(&manifest)),
                    loaded,
                    dir: path.parent().map(PathBuf::from).unwrap_or_default(),
                },
                Err(_) => Files::Whole(Box::new(vfs)),
            }
        }
        None => {
            let game_dir = PathBuf::from(flag("--game").unwrap_or_else(|| "../game".to_owned()));
            Files::Whole(Box::new(
                DirVfs::open(&game_dir).unwrap_or_else(|e| fail(format!("{}: {e}", game_dir.display()))),
            ))
        }
    };
    // Any race option (or --race) skips the menu.
    let race = [
        "--track",
        "--car",
        "--laps",
        "--mode",
        "--difficulty",
        "--opponents",
        "--field",
        "--cup",
        "--round",
    ]
    .iter()
    .any(|name| flag(name).is_some())
        || has("--race")
        || has("--autopilot");
    let mut setup = RaceSetup::default();
    if let Some(track) = flag("--track") {
        setup.track = track;
    }
    if let Some(car) = flag("--car") {
        setup.car = car;
    }
    if let Some(laps) = flag("--laps") {
        setup.laps = laps.parse().unwrap_or_else(|_| fail("--laps N".to_owned()));
    }
    if let Some(mode) = flag("--mode") {
        setup.mode = playable_mode(&mode.to_uppercase()).unwrap_or_else(|| fail(format!("unknown mode {mode}")));
    }
    if let Some(level) = flag("--difficulty") {
        setup.difficulty = level
            .parse()
            .unwrap_or_else(|_| fail("--difficulty 0, 1 or 2".to_owned()));
    }
    if let Some(count) = flag("--opponents") {
        setup.opponent_count = (count.parse().ok())
            .filter(|n| *n <= fr3_play::field::MAX_FIELD)
            .unwrap_or_else(|| fail("--opponents 0 to 5".to_owned()));
    }
    let field = flag("--field").map(|name| {
        fr3_play::ui::menu::FieldType::parse(&name)
            .unwrap_or_else(|| fail(format!("--field same or mixed, not {name}")))
    });
    let cup = fr3_play::cup::CupLaunch::parse(flag("--cup").as_deref(), flag("--round").as_deref())
        .unwrap_or_else(|e| fail(e));
    setup.automatic = !has("--manual");
    let anisotropy: u16 = flag("--anisotropy").and_then(|v| v.parse().ok()).unwrap_or(1);
    setup.autopilot = has("--autopilot");
    let level: i32 = flag("--level").and_then(|v| v.parse().ok()).unwrap_or(19);

    match command {
        Some("pack") => {
            let out = PathBuf::from(flag("--out").unwrap_or_else(|| "race.pak".to_owned()));
            let recording = RecordingVfs::new(files.vfs());
            let read = fr3_play::pack::record_race(&recording, &setup).unwrap_or_else(|e| fail(e));
            let pack = fr3_play::pack::write_pack(&read, has("--plain"), level).unwrap_or_else(|e| fail(e));
            std::fs::write(&out, &pack).unwrap_or_else(|e| fail(e.to_string()));
            println!(
                "{}: {} files, {:.1} MB",
                out.display(),
                read.len(),
                pack.len() as f64 / 1e6
            );
        }
        Some("packs") => {
            let out = PathBuf::from(flag("--out").unwrap_or_else(|| "packs".to_owned()));
            let pick = |name: &str| flag(name).map(|v| v.split(',').map(|x| x.trim().to_uppercase()).collect());
            let summary = fr3_play::pack::write_pack_set(files.vfs(), &out, pick("--tracks"), pick("--cars"), level)
                .unwrap_or_else(|e| fail(e));
            println!("{summary}");
        }
        Some("capture") => {
            files.prepare(&setup).unwrap_or_else(|e| fail(e));
            let out = PathBuf::from(flag("--out").unwrap_or_else(|| "capture".to_owned()));
            let options = fr3_play::capture::CaptureOptions {
                width: flag("--width").and_then(|v| v.parse().ok()).unwrap_or(1280),
                height: flag("--height").and_then(|v| v.parse().ok()).unwrap_or(720),
                seconds: flag("--seconds").and_then(|v| v.parse().ok()).unwrap_or(40.0),
                shots: list("--shots"),
                hold_throttle: has("--hold-throttle"),
                camera_switches: list("--camera-switches"),
                anisotropy,
                menu_keys: flag("--menu-keys"),
                audio_script: flag("--audio-script").map(PathBuf::from),
                menu_frames: flag("--menu-frames").and_then(|v| v.parse().ok()).unwrap_or(10),
                after_keys: flag("--after-keys"),
                turntable_angle: flag("--turntable-angle").and_then(|v| v.parse().ok()),
                cup: cup.clone(),
            };
            match fr3_play::capture::run(files, setup, &options, &out) {
                Ok(report) => println!("{report}"),
                Err(error) => fail(error),
            }
        }
        _ => {
            let event_loop = EventLoop::<UserEvent>::with_user_event()
                .build()
                .unwrap_or_else(|e| fail(e.to_string()));
            let limits = RunOptions {
                quit_after: flag("--quit-after").and_then(|v| v.parse().ok()),
                anisotropy,
                race,
                field,
                cup,
                save_dir: flag("--save-dir").map(PathBuf::from),
            };
            let mut app = App::new(files, setup, limits, event_loop.create_proxy());
            event_loop.run_app(&mut app).unwrap_or_else(|e| fail(e.to_string()));
        }
    }
}
