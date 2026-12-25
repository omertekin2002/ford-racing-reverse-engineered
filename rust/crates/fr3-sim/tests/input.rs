//! The race's input handlers against the original's own, call by call (`scripts/reference/probes/input_controls_vectors.py`).

use fr3_api::input::{Action, InputEvent, Phase, Source};
use fr3_base::mem::Image;
use fr3_sim::controls::apply;
use fr3_sim::world::{Model, ViewRequest, World};

const IMAGE: &[u8] = include_bytes!("data/japbf_racing.bin");

fn action(n: u8) -> Action {
    use Action::*;
    match n {
        1 => Accelerator,
        2 => Brake,
        4 => GearDown,
        5 => GearUp,
        6 => Handbrake,
        8 => SteerLeft,
        9 => SteerRight,
        10 => Boost,
        _ => panic!("action {n}"),
    }
}

const PHASES: [Phase; 5] = [Phase::Axis, Phase::Pressed, Phase::Released, Phase::Held, Phase::Idle];

/// The numbers of a model that handlers write, in the order of the file.
fn fields(m: &mut Model) -> [&mut f32; 10] {
    [
        &mut m.axis,
        &mut m.accelerate_target,
        &mut m.brake_target,
        &mut m.accelerate_ramp,
        &mut m.brake_ramp,
        &mut m.ai_throttle,
        &mut m.ai_brake,
        &mut m.raw_steer,
        &mut m.steer,
        &mut m.gear_time,
    ]
}

fn bits(text: &str) -> Vec<u32> {
    text.split_whitespace()
        .map(|x| u32::from_str_radix(x, 16).unwrap())
        .collect()
}

fn world() -> World {
    World::load(&Image::state(IMAGE, "start").unwrap()).unwrap()
}

#[test]
fn handlers() {
    let mut w = world();
    let car = w.session.players[0].expect("the player's car");
    let mut tables = Vec::new();
    let (mut calls, mut wrong) = (0, Vec::new());
    // a larger run of the probe can be read from the folder named by INPUT_VECTORS
    let text = std::env::var("INPUT_VECTORS").map_or_else(
        |_| include_str!("data/input_controls.txt").into(),
        |folder| std::fs::read_to_string(folder + "/input_controls.txt").expect("the vectors"),
    );
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        if let Some(t) = line.strip_prefix("table ") {
            let (_, values) = t.split_once(' ').unwrap();
            let v: Vec<f32> = bits(values).into_iter().map(f32::from_bits).collect();
            tables.push(<[f32; 20]>::try_from(v).unwrap());
            continue;
        }
        let parts: Vec<&str> = line.split([':', '=']).collect();
        let set: Vec<i32> = parts[0].split_whitespace().map(|x| x.parse().unwrap()).collect();
        let event: Vec<&str> = parts[1].split_whitespace().collect();
        let (before, after) = (bits(parts[2]), bits(parts[3]));

        let control = w.slots[car.i()].control.unwrap();
        let table = &tables[set[0] as usize];
        let c = &mut w.db.controls[control.i()];
        c.dpad_input.copy_from_slice(&table[..10]);
        c.joypad_input.copy_from_slice(&table[10..]);
        w.settings[0].controller = set[1];
        w.settings[0].automatic = set[2] != 0;
        w.cars[car.i()].control = set[4];
        let m = &mut w.models[car.i()];
        m.hold = set[3] as u8;
        m.input = before[0];
        for (f, b) in fields(m).into_iter().zip(&before[1..]) {
            *f = f32::from_bits(*b);
        }
        let phase = PHASES[event[1].parse::<usize>().unwrap()];
        let source = match (phase, event[2]) {
            (Phase::Axis, "1") => Source::XInput,
            (Phase::Axis, _) => Source::Pad,
            _ => Source::Keyboard,
        };
        apply(
            &mut w,
            &InputEvent {
                player: 0,
                action: action(event[0].parse().unwrap()),
                phase,
                value: f32::from_bits(bits(event[4])[0]),
                source,
                control: event[3].parse().unwrap(),
            },
        );
        let m = &mut w.models[car.i()];
        let mut got = vec![m.input];
        got.extend(fields(m).map(|f| f.to_bits()));
        calls += 1;
        if got != after {
            wrong.push(format!("{line}\n got {got:x?}"));
        }
    }
    println!("{calls} calls, {} differ", wrong.len());
    assert!(
        wrong.is_empty(),
        "{}",
        wrong.iter().take(5).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(calls > 1400);
}

/// The view keys leave a request to the player's director (0x4eba00, 0x4eb970).
#[test]
fn view_keys() {
    let ask = |action, phase, value| {
        let mut w = world();
        apply(
            &mut w,
            &InputEvent {
                player: 0,
                action,
                phase,
                value,
                source: Source::Keyboard,
                control: 0,
            },
        );
        w.directors.iter().find(|d| d.player == 0).unwrap().pending
    };
    assert_eq!(ask(Action::ChangeView, Phase::Pressed, 1.0), ViewRequest::ChangeView);
    assert_eq!(ask(Action::LookBehind, Phase::Held, 1.0), ViewRequest::LookBehind);
    assert_eq!(ask(Action::LookBehind, Phase::Idle, 0.0), ViewRequest::None);
}
