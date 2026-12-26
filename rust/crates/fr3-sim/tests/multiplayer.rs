//! Cars of other computers and the rules of a network race against the original's code (`scripts/reference/probes/multiplayer_cars.py`): every bit of the world after one
//! call. `MULTIPLAYER_CARS` names more files, separated by commas.

mod track;

use fr3_base::Mat;
use fr3_base::mem::{Image, Loader, differences};
use fr3_formats::data::tracks;
use fr3_sim::World;
use fr3_sim::modes::Mode;
use fr3_sim::multiplayer::packet::{self, CarReport};
use fr3_sim::multiplayer::race::{Lap, Message, Network, NetworkRace, Place, Role};
use fr3_sim::multiplayer::{self, NETWORK};
use fr3_sim::session;
use fr3_sim::track::ground::Geometry;
use fr3_sim::track::progress;
use fr3_sim::world::CarId;
use fr3_sim::world::race::{event, race_state};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The probe's own memory: arguments, a packed report, what the rules said, the members.
const BLOCK: u32 = 0xe000_0000;
const OLD: u32 = BLOCK + 0x40;
const NEW: u32 = BLOCK + 0x80;
const PACKED: u32 = BLOCK + 0xc0;
const SAID: u32 = BLOCK + 0x100;
const MEMBERS: u32 = BLOCK + 0x200;
/// The render object of each car, whose pose is [`fr3_sim::world::Car::shown`].
fn shown(m: &Loader, car: usize) -> Mat {
    let mut entity = m.ptr(m.ptr(m.ptr(0x8d_b740 + 12).unwrap() + 4).unwrap()).unwrap();
    loop {
        let data = m.ptr(entity + 4).unwrap();
        let body = m.ptr(m.ptr(data + 0xc0).unwrap()).unwrap();
        if m.get::<i8>(body).unwrap() as usize == car {
            let object = m.ptr(data + 0xc4).unwrap();
            let mut pose: Mat = m.get(object + 0x10).unwrap();
            pose.pos = m.get(object + 0x40).unwrap();
            return pose;
        }
        entity = m.ptr(m.ptr(entity + 4).unwrap() + 4).unwrap();
    }
}

fn world(image: &Image, geometry: &Arc<Geometry>) -> World {
    let mut w = World::load(image).unwrap();
    track::attach(&mut w, geometry);
    let m = Loader::new(image);
    for i in 0..w.cars.len() {
        w.cars[i].shown = shown(&m, i);
        // the wheel effects need the light of the track, which these images do not hold
        w.cars[i].visible = 0;
    }
    w
}

/// The state of the rules (0x8e1640, 0x8e1760) and the members.
fn rules(m: &Loader) -> NetworkRace {
    let word = |at: u32| m.get::<i32>(at).unwrap();
    let count = word(MEMBERS) as u32;
    NetworkRace {
        role: if word(MEMBERS + 8) == 1 {
            Role::Host
        } else {
            Role::Client
        },
        own: word(MEMBERS + 4),
        time: 0.0,
        status: (0..count).map(|i| word(MEMBERS + 12 + 4 * i)).collect(),
        winner: Some(word(0x8e_1768)).filter(|w| *w != -1),
        time_left: m.get(0x8e_1774).unwrap(),
        table: (0..count)
            .map(|i| 0x8e_1640 + 0x30 * i)
            .map(|at| Place {
                name: String::new(),
                id: word(at + 0x20),
                ranking: word(at + 0x24),
                place: word(at + 0x28),
                time: m.get(at + 0x2c).unwrap(),
            })
            .collect(),
        ..NetworkRace::default()
    }
}

/// The messages that the original sent, as those of the port. The one to end the own race goes nowhere.
fn said(m: &Loader, race: &NetworkRace) -> Vec<Message> {
    let word = |at: u32| m.get::<i32>(at).unwrap();
    let messages = (0..word(SAID) as u32).map(|i| SAID + 4 + 0x60 * i).map(|at| {
        let data = at + 12;
        match word(at) {
            13 => {
                assert_eq!((word(at + 4), word(at + 8)), (race.own, 16));
                Message::Lap(Lap {
                    lap: word(data),
                    lap_time: m.get(data + 4).unwrap(),
                    race_time: m.get(data + 8).unwrap(),
                    finished: word(data + 12) != 0,
                })
            }
            14 => {
                assert_eq!((word(at + 8), word(data)), (0x4c, race.table.len() as i32));
                for (p, i) in race.table.iter().zip(0..) {
                    let time: f32 = m.get(data + 0x34 + 4 * i).unwrap();
                    let sent = (word(data + 4 + 4 * i), word(data + 0x1c + 4 * i), time.to_bits());
                    assert_eq!(sent, (p.id, p.place, p.time.to_bits()));
                }
                Message::Places
            }
            15 => Message::EndRace(word(at + 4)),
            other => panic!("message {other}"),
        }
    });
    messages.filter(|m| *m != Message::EndRace(race.own)).collect()
}

fn check(file: &[u8]) {
    let mut geometry = None;
    let mut port: Option<World> = None;
    let (mut done, mut bad) = (BTreeMap::<String, i32>::new(), Vec::new());
    Image::each(file, |state, image| {
        let m = Loader::new(&image);
        let geometry = geometry.get_or_insert_with(|| {
            let name = World::load(&image).unwrap().flow.race.track;
            let tracks = tracks::tracks(&track::file).unwrap();
            let surface = tracks.iter().find(|t| t.name == name).unwrap().surface;
            track::geometry(&name, surface as u8)
        });
        let mut w = world(&image, geometry);
        let words: Vec<&str> = state.split(' ').collect();
        let (what, car) = (words[1], CarId::new(words[2].parse().unwrap()));
        if words[3] == "before" {
            let report = |at| CarReport::from_bytes(m.bytes(at, packet::SIZE as u32).unwrap()).unwrap();
            match what {
                "off" => multiplayer::set_active(&mut w, car, false),
                "on" => multiplayer::set_active(&mut w, car, true),
                "receive" => {
                    let times = [m.get(BLOCK + 0x1c).unwrap(), m.get(BLOCK + 0x20).unwrap()];
                    multiplayer::receive(&mut w, car, &report(OLD), &report(NEW), times);
                }
                "update" => {
                    w.car_updates = vec![car];
                    progress::update_cars(&mut w);
                }
                "fade_out" => multiplayer::fade_out(&mut w, car),
                "fade_in" => multiplayer::fade_in(&mut w, car),
                "opacity" => {
                    w.session.collisions = false;
                    multiplayer::network_opacity(&mut w);
                }
                "pack" => {}
                "lap" | "tick" => {
                    w.flow.flow = NETWORK;
                    w.network = rules(&m);
                    if what == "lap" {
                        Network.lap(&mut w, car);
                    } else {
                        Network.tick(&mut w);
                    }
                    w.flow.flow = World::load(&image).unwrap().flow.flow;
                }
                other => panic!("{other}"),
            }
            port = Some(w);
            return;
        }
        *done.entry(what.to_owned()).or_default() += 1;
        let port = port.take().unwrap();
        let mut d = differences(&port, &w);
        // drawn parts of the wheel effects: see `sim-track_update.rs`, which has all of them
        d.retain(|d| !d.contains("wheel_effects") && !d.contains("effects.") && !d.contains("visible"));
        let (got, want) = (&port.cars[car.i()].shown, &w.cars[car.i()].shown);
        d.extend(differences(got, want).iter().map(|d| format!("shown {d}")));
        match what {
            "pack" => {
                let want = m.bytes(PACKED, packet::SIZE as u32).unwrap();
                let got = CarReport::of(&port, car).to_bytes();
                if got != want {
                    d.push(format!("{got:02x?}\n   {want:02x?}"));
                }
                let read = CarReport::from_bytes(want).unwrap();
                assert_eq!(read.to_bytes(), want);
            }
            "lap" | "tick" => {
                let want = rules(&m);
                let messages = said(&m, &want);
                assert_eq!(port.network, NetworkRace { messages, ..want }, "{state}");
                let ends = |w: &World| w.events.iter().filter(|e| e.kind == event::END_RACE).count();
                assert_eq!(ends(&port), ends(&w), "{state}");
                if what == "tick" {
                    assert_eq!(
                        port.session.network_members,
                        m.get::<i32>(0x8e_1770).unwrap(),
                        "{state}"
                    );
                }
            }
            _ => {}
        }
        if !d.is_empty() {
            let few = d[..d.len().min(12)].join("\n   ");
            bad.push(format!("{state}: {} values differ\n   {few}", d.len()));
        }
    })
    .unwrap();
    println!("{done:?}");
    assert!(
        bad.is_empty(),
        "{} calls differ\n{}",
        bad.len(),
        bad[..bad.len().min(6)].join("\n")
    );
    assert!(done.len() >= 9, "{done:?}");
}

#[test]
fn cars_and_rules() {
    check(include_bytes!("data/multiplayer_cars.bin"));
}

#[test]
fn files_given_by_hand() {
    for path in std::env::var("MULTIPLAYER_CARS").iter().flat_map(|l| l.split(',')) {
        println!("{path}");
        check(&std::fs::read(path).unwrap());
    }
}

fn network_race() -> World {
    let image = Image::state(include_bytes!("data/japbf_racing.bin"), "60").unwrap();
    let mut w = World::load(&image).unwrap();
    w.flow.flow = NETWORK;
    w.output.sounds.clear();
    w
}

/// 0x499eee calls the pause of a race of one computer, also in a network race (seen live, `multiplayer_ends.py focus`): the time stands still, and nobody is told. The
/// original never lets it go on; the port does.
#[test]
fn without_the_focus_the_race_stops() {
    let mut w = network_race();
    let own = w.session.players[0].unwrap();
    assert!(session::stop(&mut w));
    assert!(!session::stop(&mut w));
    assert_eq!((w.session.paused, w.clock.time_scale), (1, 0.0));
    assert_ne!(w.body(own).active, 0);
    session::resume(&mut w);
    assert_eq!((w.session.paused, w.clock.time_scale), (0, 1.0));
    assert_eq!((w.flow.stage, w.network.messages.len()), (session::stage::RACE, 0));
}

/// The end of the race behind the pause menu of the network game: the original leaves the menu open for good (`multiplayer_ends.py time`), the port takes the pause back.
#[test]
fn a_race_ends_behind_the_pause_menu() {
    let mut w = network_race();
    let own = w.session.players[0].unwrap();
    assert!(session::pause(&mut w));
    assert_eq!((w.session.paused, w.clock.time_scale), (1, 1.0));
    assert_eq!(w.body(own).active, 0);
    session::end_race(&mut w);
    assert_eq!((w.session.paused, w.flow.race_state), (0, race_state::OVER));
    assert_eq!(w.flow.stage, session::stage::RACE_OVER);
    assert_ne!(w.body(own).active, 0);
    assert_eq!(w.network.messages, [Message::Pause, Message::Pause]);
}

/// 0x4e0950, 0x4e0aa0, 0x4e0b50 (`multiplayer_pedals.py`). A steering that has changed its side since the report before is 0 until the next one.
#[test]
fn a_report_steers_only_to_the_side_of_the_one_before() {
    let rows: Vec<[u32; 5]> = serde_json::from_str(include_str!("data/multiplayer_pedals.json")).unwrap();
    let mut w = network_race();
    let car = CarId::new(0);
    for row in &rows {
        let [now, before, want @ ..] = row.map(f32::from_bits);
        let c = &mut w.cars[0];
        (c.remote_pedals, c.remote_pedals_before) = ([now; 3], [before; 3]);
        c.remote_silence = 0.0;
        multiplayer::remote_car(&mut w, car);
        let m = &w.models[0];
        let got = [m.steer, m.throttle, m.brake];
        assert_eq!(
            got.map(f32::to_bits),
            want.map(f32::to_bits),
            "{now} after {before}: {got:?}"
        );
    }
    assert_eq!(rows.len(), 64);
}
