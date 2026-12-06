//! The packs' sound banks, cut down to what the audio plays and stored filtered, give the audio exactly the samples
//! the game's own files give it: the shared samples, and every engine profile's bank, compared field by field after
//! decoding. Skipped without `game/`, except under CI.

use std::path::Path;

use fr3_audio::bank::{audio_file_paths, load_engine_bank, load_engine_sounds, load_shared_audio};
use fr3_play::assets::MemVfs;
use fr3_play::pack::trim_sound_banks;
use fr3_vfs::{DirVfs, Vfs};

#[test]
fn trimmed_filtered_banks_decode_to_the_same_samples() {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.join("SND").is_dir() {
        assert!(
            std::env::var_os("CI").is_none(),
            "the sound pack test needs game/ in CI"
        );
        eprintln!("skipping: no game/");
        return;
    }
    let vfs = DirVfs::open(game).unwrap();
    let mut read_game = |path: &str| vfs.read_unpacked(path);
    let sounds = load_engine_sounds(&mut read_game).unwrap();

    // Every sound file the audio can read, through the pack path: trimmed, compressed (filtered), read back.
    let mut files = MemVfs::default();
    for path in audio_file_paths(&sounds) {
        if let Ok(bytes) = vfs.read_unpacked(&path) {
            files.insert(&path, bytes);
        }
    }
    let raw_size: usize = files.list("").iter().map(|p| files.read(p).unwrap().len()).sum();
    trim_sound_banks(&mut files, &vfs);
    let trimmed_size: usize = files.list("").iter().map(|p| files.read(p).unwrap().len()).sum();
    let pack = files.to_compressed_pack(19).unwrap();
    let back = MemVfs::from_pack(&pack).unwrap();
    eprintln!(
        "sound files: {:.2} MB, trimmed {:.2} MB, packed {:.2} MB",
        raw_size as f64 / 1e6,
        trimmed_size as f64 / 1e6,
        pack.len() as f64 / 1e6
    );
    assert!(trimmed_size < raw_size);
    let mut read_pack = |path: &str| back.read_unpacked(path);

    for rate in [44_100, 48_000] {
        assert_eq!(
            load_shared_audio(&mut read_pack, rate),
            load_shared_audio(&mut read_game, rate)
        );
        let mut profiles: Vec<Option<String>> = sounds.values().map(|r| Some(r.id.clone())).collect();
        profiles.push(None);
        profiles.push(Some("no_such_profile".to_owned()));
        let mut banks = 0;
        for profile in &profiles {
            let ours = load_engine_bank(&mut read_pack, &sounds, profile.as_deref(), rate);
            let theirs = load_engine_bank(&mut read_game, &sounds, profile.as_deref(), rate);
            assert_eq!(ours, theirs, "profile {profile:?} at {rate} Hz");
            banks += usize::from(theirs.is_some());
        }
        assert!(banks > 10, "only {banks} banks loaded");
    }
}
