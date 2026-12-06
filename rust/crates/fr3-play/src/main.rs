//! `fr3-play`: the playable Rust build.
//!
//! ```sh
//! fr3-play [--game DIR] [--track ICEAF] [--car FORD_GT] [--laps 3] [--mode RACING] [--difficulty 1] [--manual]
//!          [--autopilot] [--anisotropy 1..16] [--quit-after SECONDS]
//! fr3-play capture --out DIR [--width 1280] [--height 720] [--seconds 40] [--shots 1,4,10,20] [--hold-throttle]
//!          [--camera-switches 50,55] (plus the race options above)
//! fr3-play pack --out web/race.pak [--plain] [--level 19]   # the files one race reads, compressed (see assets)
//! fr3-play --pack race.pak ...            # play from a pack instead of a game directory
//! ```
//!
//! With neither `--game` nor `--pack`, a `race.pak` next to the executable is used if there is one (the downloads
//! ship that way), else `../game`.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use std::path::PathBuf;

    use fr3_physics::race::RaceMode;
    use fr3_play::app::{App, RunOptions, UserEvent};
    use fr3_play::assets::{MemVfs, RecordingVfs};
    use fr3_play::session::{RaceSetup, Tables, TrackData};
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
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("race.pak")))
        .filter(|pak| pak.is_file());
    let pack_path = flag("--pack")
        .map(PathBuf::from)
        .or_else(|| beside_exe.filter(|_| flag("--game").is_none() && args.first().is_none_or(|a| a != "pack")));
    let vfs: Box<dyn fr3_vfs::Vfs> = match &pack_path {
        Some(path) => {
            let bytes = std::fs::read(path).unwrap_or_else(|e| fail(format!("{}: {e}", path.display())));
            Box::new(MemVfs::from_pack(&bytes).unwrap_or_else(|e| fail(format!("{}: {e}", path.display()))))
        }
        None => {
            let game_dir = PathBuf::from(flag("--game").unwrap_or_else(|| "../game".to_owned()));
            Box::new(DirVfs::open(&game_dir).unwrap_or_else(|e| fail(format!("{}: {e}", game_dir.display()))))
        }
    };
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
        setup.mode = RaceMode::parse(&mode.to_uppercase()).unwrap_or_else(|| fail(format!("unknown mode {mode}")));
    }
    if let Some(level) = flag("--difficulty") {
        setup.difficulty = level
            .parse()
            .unwrap_or_else(|_| fail("--difficulty 0, 1 or 2".to_owned()));
    }
    setup.automatic = !has("--manual");
    let anisotropy: u16 = flag("--anisotropy").and_then(|v| v.parse().ok()).unwrap_or(1);
    setup.autopilot = has("--autopilot");

    match args.first().map(String::as_str) {
        Some("pack") => {
            let out = PathBuf::from(flag("--out").unwrap_or_else(|| "race.pak".to_owned()));
            let recording = RecordingVfs::new(vfs.as_ref());
            // Load everything a race reads, without a GPU: tables, track, cars, models and fonts.
            let tables = Tables::load(&recording).unwrap_or_else(|e| fail(e));
            let track = TrackData::load(&recording, &tables, &setup.track.to_uppercase()).unwrap_or_else(|e| fail(e));
            let session =
                fr3_play::session::RaceSession::new(&tables, track, setup.clone()).unwrap_or_else(|e| fail(e));
            let mut folders = vec![format!("3DDATA/TRACKS/{}", setup.track.to_uppercase())];
            folders.extend(session.racers.iter().map(|r| r.shape_folder.clone()));
            for folder in folders {
                for name in [
                    "3dobjs.xbx",
                    "3dobjsp.xbx",
                    "textures.dxt",
                    "bininfo.bin",
                    "3dobjdb.bin",
                ] {
                    fr3_vfs::Vfs::read(&recording, &format!("{folder}/{name}")).unwrap_or_else(|e| fail(e.to_string()));
                }
            }
            for font in ["FONTS/fontbase.dat", "FONTS/fontdata.dat"] {
                fr3_vfs::Vfs::read(&recording, font).unwrap_or_else(|e| fail(e.to_string()));
            }
            let pack = if has("--plain") {
                recording.read.borrow().to_pack()
            } else {
                let level = flag("--level").and_then(|v| v.parse().ok()).unwrap_or(19);
                recording
                    .read
                    .borrow()
                    .to_compressed_pack(level)
                    .unwrap_or_else(|e| fail(e))
            };
            std::fs::write(&out, &pack).unwrap_or_else(|e| fail(e.to_string()));
            println!(
                "{}: {} files, {:.1} MB",
                out.display(),
                recording.read.borrow().len(),
                pack.len() as f64 / 1e6
            );
        }
        Some("capture") => {
            let out = PathBuf::from(flag("--out").unwrap_or_else(|| "capture".to_owned()));
            let options = fr3_play::capture::CaptureOptions {
                width: flag("--width").and_then(|v| v.parse().ok()).unwrap_or(1280),
                height: flag("--height").and_then(|v| v.parse().ok()).unwrap_or(720),
                seconds: flag("--seconds").and_then(|v| v.parse().ok()).unwrap_or(40.0),
                shots: list("--shots"),
                hold_throttle: has("--hold-throttle"),
                camera_switches: list("--camera-switches"),
                anisotropy,
            };
            match fr3_play::capture::run(vfs.as_ref(), setup, &options, &out) {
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
            };
            let mut app = App::new(vfs, setup, limits, event_loop.create_proxy());
            event_loop.run_app(&mut app).unwrap_or_else(|e| fail(e.to_string()));
        }
    }
}
