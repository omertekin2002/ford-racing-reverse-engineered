//! Recording and playing against the original's bits (`scripts/reference/probes/sim-core_cases.py replay`).

use fr3_base::mem::Image;
use fr3_sim::replay::{self, mode, request};
use fr3_sim::world::{CarId, World};
use serde_json::Value;

fn bits(v: &Value) -> u32 {
    u32::from_str_radix(v.as_str().unwrap(), 16).unwrap()
}

#[test]
fn a_recording_has_the_same_bits_and_plays_the_same_controls() {
    let case: Value = serde_json::from_str(include_str!("data/sim-core_replay.json")).unwrap();
    let file = include_bytes!("data/japbf_racing.bin");
    let mut w = World::load(&Image::state(file, "start").unwrap()).unwrap();
    let car = CarId::new(0);
    let int = |v: &Value| v.as_i64().unwrap() as i32;

    w.recording.new_race();
    replay::start_recording(&mut w);
    assert_eq!(w.clock.replay_mode, mode::RECORDING);
    assert_eq!(w.clock.rate_index, int(&case["start"]));
    for tick in case["ticks"].as_array().unwrap() {
        w.clock.rate_index = int(&tick["row"]);
        replay::select_rate(&mut w);
        w.models[0].input = int(&tick["input"]) as u32;
        replay::read_controls(&mut w, car);
        assert_eq!(w.recording.inputs[0].input, w.models[0].input);
        let m = &mut w.models[0];
        [m.throttle, m.brake, m.steer] = [0, 1, 2].map(|i| f32::from_bits(bits(&tick["given"][i])));
        replay::controls(&mut w, car);
        let (m, out) = (&w.models[0], &tick["out"]);
        let quantised = [m.quantised_throttle, m.quantised_brake, m.quantised_steer as u8];
        assert_eq!(quantised.map(i32::from), [0, 1, 2].map(|i| int(&out[i])));
        let given = [m.throttle, m.brake, m.steer].map(f32::to_bits);
        assert_eq!(given, [3, 4, 5].map(|i| bits(&out[i])));
    }
    replay::stop_recording(&mut w);
    assert_eq!(w.recording.entries, int(&case["entries"]));
    let hex: String = w.recording.data.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, case["data"].as_str().unwrap());

    w.recording.new_race();
    replay::start_playing(&mut w);
    assert_eq!(
        (w.clock.replay_mode, w.clock.replay_request),
        (mode::PLAYING, request::WATCH)
    );
    assert_eq!(w.clock.rate_index, int(&case["first_row"]));
    let m = &mut w.models[0];
    (m.quantised_throttle, m.quantised_brake, m.quantised_steer) = (0, 0, 0);
    let mut played = 0;
    for tick in case["played"].as_array().unwrap() {
        if int(&tick[9]) != mode::PLAYING {
            break;
        }
        replay::select_rate(&mut w);
        replay::read_controls(&mut w, car);
        let m = &w.models[0];
        let got = [
            w.clock.rate_index,
            w.recording.inputs[0].input as i32,
            m.quantised_throttle.into(),
            m.quantised_brake.into(),
            (m.quantised_steer as u8).into(),
        ];
        assert_eq!(got, [0, 1, 2, 3, 4].map(|i| int(&tick[i])), "tick {played}");
        let got = [m.ai_throttle, m.ai_brake, m.steer].map(f32::to_bits);
        assert_eq!(got, [5, 6, 7].map(|i| bits(&tick[i])), "tick {played}");
        played += 1;
    }
    // the last byte is not filled, so the reader finds zeros (nothing changed) for one more tick before the end
    assert_eq!(played, case["ticks"].as_array().unwrap().len() + 1);
}

fn crc32(mut crc: u32, bytes: &[u8]) -> u32 {
    crc = !crc;
    for &b in bytes {
        crc ^= u32::from(b);
        (0..8).for_each(|_| crc = crc >> 1 ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1)));
    }
    !crc
}

/// `sim-core_cases.py replay_long`: 30000 ticks, and 80000, of which the last do not fit into the recording. Its replay ends there.
#[test]
fn a_recording_that_is_too_long_ends_where_the_original_ends() {
    let cases: Value = serde_json::from_str(include_str!("data/sim-core_replay_long.json")).unwrap();
    let file = include_bytes!("data/japbf_racing.bin");
    let mut w = World::load(&Image::state(file, "start").unwrap()).unwrap();
    let car = CarId::new(0);
    let mut x = 1u32;
    let mut dice = |n: u32| {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
        (x >> 12) % n
    };
    for case in cases.as_array().unwrap() {
        w.recording.new_race();
        replay::start_recording(&mut w);
        let (mut word, mut v) = (1, [0; 3]);
        for _ in 0..case["ticks"].as_u64().unwrap() {
            if dice(8) == 0 {
                let words = [0, 8, 0x10, 0x28, 0x48, 0x80, 0x102, 0x4, 0x408, 0x808, 0x200];
                word = 1 | words[dice(11) as usize];
            }
            v[dice(3) as usize] = dice(256);
            if dice(20) == 0 {
                w.clock.rate_index = [1, 13, 14, 23, 34][dice(5) as usize];
            }
            replay::select_rate(&mut w);
            w.models[0].input = word;
            replay::read_controls(&mut w, car);
            let m = &mut w.models[0];
            [m.throttle, m.brake] = [v[0] as f32 / 256.0, v[1] as f32 / 256.0];
            m.steer = v[2] as f32 / 128.0 - 1.0;
            replay::controls(&mut w, car);
        }
        replay::stop_recording(&mut w);
        let got = [
            w.recording.entries as u32,
            w.recording.data.len() as u32,
            crc32(0, &w.recording.data),
        ];
        assert_eq!(
            got.map(u64::from),
            ["entries", "size", "data"].map(|k| case[k].as_u64().unwrap())
        );

        w.recording.new_race();
        replay::start_playing(&mut w);
        let m = &mut w.models[0];
        (m.quantised_throttle, m.quantised_brake, m.quantised_steer) = (0, 0, 0);
        let (mut played, mut crc, mut row) = (0u64, 0, [0; 7]);
        while w.clock.replay_request == request::WATCH {
            replay::select_rate(&mut w);
            replay::read_controls(&mut w, car);
            let m = &w.models[0];
            row = [
                w.clock.rate_index as u32,
                w.recording.inputs[0].input,
                m.quantised_throttle.into(),
                m.quantised_brake.into(),
                (m.quantised_steer as u8).into(),
                w.clock.replay_request as u32,
                w.clock.replay_mode as u32,
            ];
            crc = row.iter().fold(crc, |crc, v| crc32(crc, &v.to_le_bytes()));
            played += 1;
        }
        let last: Vec<u32> = case["last"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u32)
            .collect();
        assert_eq!((played, &row[..]), (case["played"].as_u64().unwrap(), &last[..]));
        assert_eq!(u64::from(crc), case["crc"].as_u64().unwrap());
    }
}

/// A replay whose race goes another way than the recorded one reads its bits at the wrong places, and with them numbers that the frame table does not have.
/// The original stands still then (`deviations.md`); here the replay ends.
#[test]
fn a_row_that_does_not_exist_ends_the_replay() {
    let file = include_bytes!("data/japbf_racing.bin");
    let mut w = World::load(&Image::state(file, "start").unwrap()).unwrap();
    w.recording.new_race();
    replay::start_recording(&mut w);
    let start = w.clock.rate_index;
    replay::select_rate(&mut w);
    replay::stop_recording(&mut w);
    // the first row as it was, "the same" once, then ones: a change to row 63
    w.recording.data = vec![w.recording.data[0], 0xff, 0xff];
    w.recording.entries = 9;
    replay::start_playing(&mut w);
    assert_eq!(w.clock.rate_index, start);
    replay::select_rate(&mut w);
    assert_eq!((w.clock.rate_index, w.clock.replay_request), (start, request::WATCH));
    replay::select_rate(&mut w);
    assert_eq!((w.clock.rate_index, w.clock.replay_request), (0, request::WATCHED));
}
