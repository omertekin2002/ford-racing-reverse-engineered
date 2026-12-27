//! The picture at the start as the running original shows it (`tests/data/splash.png`: its screen 2.5 s after the start, 640x480).
#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use fr3_play::capture::{self, Draw, Script};
use fr3_play::files::GameFiles;
use fr3_play::gameflow::saves::SaveFile;
use fr3_vfs::DirVfs;

fn pixels(path: &Path) -> Vec<u8> {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type),
        (640, 480, png::ColorType::Rgb)
    );
    pixels
}

#[test]
fn the_splash_picture_is_that_of_the_original() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let game = here.join("../../../game");
    let size = [640, 480];
    let card = pollster::block_on(capture::Card::open(size));
    if !game.is_dir() || card.is_err() {
        assert!(
            std::env::var_os("CI").is_none(),
            "this test needs game/ and a graphics card in CI"
        );
        return;
    }
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("splash_{}", std::process::id()));
    // the picture comes in 15 pictures; the last one stays
    let script = Script {
        files: GameFiles::from_vfs(DirVfs::open(&game).unwrap()),
        saves: Box::new(SaveFile::at(out.join("autosave"))),
        text: (1..=15).map(|i| format!("shot {i};")).collect(),
        out: out.clone(),
        size,
        refresh_rate: 60,
        intro: true,
        draw: Draw::All,
        sound_rate: 0,
        language: 0,
        online: Default::default(),
        live: false,
    };
    capture::run_on(card.unwrap(), script).unwrap();
    let wanted = pixels(&here.join("tests/data/splash.png"));
    let largest = |name: &str| {
        let ours = pixels(&out.join(name));
        ours.iter().zip(&wanted).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
    };
    // other graphics cards may round the filter differently
    assert!(largest("15.png") <= 1, "{}", largest("15.png"));
    assert!(largest("1.png") > 200, "it does not come out of the black");
    std::fs::remove_dir_all(&out).unwrap();
}
