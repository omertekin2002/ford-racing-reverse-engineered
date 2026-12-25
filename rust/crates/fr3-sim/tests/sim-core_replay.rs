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
