//! Keys to pedals, pass by pass, as measured in the running original (`input-controls.md` 1.2, `input-controls_live.py`): Up acts from the second
//! pass on and lets go one pass after its release. A row is the input word behind a pass's poll and the ramp and throttle of the tick before it.

use fr3_base::mem::Image;
use fr3_career::content::Content;
use fr3_career::profile::Profile;
use fr3_input::{Context, Devices, Input, keys};
use fr3_sim::{World, controls, drivetrain, replay};
use fr3_vfs::{DirVfs, Vfs};

const IMAGE: &[u8] = include_bytes!("../../fr3-sim/tests/data/japbf_racing.bin");

/// Presses `down` in each pass of a race and gives the rows.
fn drive(passes: &[&[u8]]) -> Vec<(u32, f32, f32)> {
    let game = DirVfs::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../game")).expect("the game's files");
    let files = |path: &str| game.read_unpacked(path).ok();
    let mut input = Input::new(&files).unwrap();
    let profile = Profile::new(&Content::load(&files, 0).unwrap());
    let mut w = World::load(&Image::state(IMAGE, "start").unwrap()).unwrap();
    let car = w.session.players[0].unwrap();
    let m = &mut w.models[car.i()];
    (m.input, m.accelerate_ramp, m.throttle) = (1, 0.0, 0.0);
    m.ai_throttle = 0.0;
    input.set_context(Context::Race { humans: 1 }, Some(&profile));
    let mut rows = Vec::new();
    for down in passes {
        replay::read_controls(&mut w, car);
        drivetrain::pedals(&mut w, car);
        let mut d = Devices::default();
        for k in *down {
            d.keys[usize::from(*k)] = true;
        }
        for e in input.poll(&d, Some(&profile), 0.0166) {
            controls::apply(&mut w, &e);
        }
        let m = &w.models[car.i()];
        rows.push((m.input, m.accelerate_ramp, m.throttle));
    }
    rows
}

#[test]
fn up_acts_one_pass_later() {
    let up: &[u8] = &[keys::UP];
    let rows = drive(&[up, up, up, up, up, &[], &[], &[]]);
    let words: Vec<u32> = rows.iter().map(|r| r.0).collect();
    assert_eq!(words, [1, 9, 9, 9, 9, 9, 1, 1]);
    let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
    for (row, (ramp, throttle)) in rows
        .iter()
        .zip([(0.0, 0.0), (0.0, 0.0), (0.166, 0.16471), (0.332, 0.33333)])
    {
        assert!(
            near(row.1, ramp) && near(row.2, throttle),
            "{row:?} want {ramp} {throttle}"
        );
    }
    // released: the ramp goes on for the tick before the idle event
    let last = rows[7];
    assert_eq!((last.1, last.2), (0.0, 0.0));
}

/// Right Ctrl: 0x400 on the press, 0x800 while it is held and in the pass of the release.
#[test]
fn boost_word() {
    let ctrl: &[u8] = &[0x9d];
    let words: Vec<u32> = drive(&[ctrl, ctrl, ctrl, &[], &[]]).iter().map(|r| r.0).collect();
    assert_eq!(words, [0x401, 0x801, 0x801, 0x801, 1]);
}

/// Left Shift mutes all other keys: what is held stays as it is until Shift goes up.
#[test]
fn shift_freezes_the_keys() {
    let (up, shift) = (keys::UP, keys::LEFT_SHIFT);
    let words: Vec<u32> = drive(&[&[up], &[up], &[up, shift], &[shift], &[shift], &[]])
        .iter()
        .map(|r| r.0)
        .collect();
    assert_eq!(words, [1, 9, 9, 9, 9, 1]);
}
