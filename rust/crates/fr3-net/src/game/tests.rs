//! Whole sessions of up to seven computers, each of them the original's network code in an emulator, with a network that loses, delays and repeats datagrams
//! (`scripts/reference/probes/multiplayer_sessions.py`): the port gets what one computer got, and must send the same bytes in the same pass and show the same state.
//! `FR3_SESSIONS` names another file.

use super::*;
use crate::machine::Machine;
use crate::search::Search;
use crate::session::Attributes;
use crate::socket::{GAME_PORT, Socket};
use fr3_base::rng::Lcg;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::net::Ipv4Addr;
use std::rc::Rc;

/// The wires of a computer.
#[derive(Default)]
struct Wires {
    /// By port; 0 = the socket of a client.
    arrived: HashMap<u16, VecDeque<(SocketAddrV4, Vec<u8>)>>,
    sent: Vec<(SocketAddrV4, Vec<u8>)>,
}

#[derive(Clone, Default)]
struct Lan(Rc<RefCell<Wires>>);

struct Port(Lan, u16);

impl Socket for Port {
    fn send(&mut self, data: &[u8], to: SocketAddrV4) -> bool {
        self.0.0.borrow_mut().sent.push((to, data.to_vec()));
        true
    }
    fn receive(&mut self) -> Option<(Vec<u8>, SocketAddrV4)> {
        let mut wires = self.0.0.borrow_mut();
        wires
            .arrived
            .get_mut(&self.1)?
            .pop_front()
            .map(|(from, data)| (data, from))
    }
}

/// A free port that nothing comes to.
const FREE: u16 = 1;

impl Network for Lan {
    fn open(&mut self, port: u16) -> io::Result<Box<dyn Socket>> {
        Ok(Box::new(Port(self.clone(), if port == 0 { FREE } else { port })))
    }
    fn connect(&mut self, _: SocketAddrV4) -> io::Result<Box<dyn Socket>> {
        Ok(Box::new(Port(self.clone(), 0)))
    }
    fn broadcast(&self) -> Ipv4Addr {
        Ipv4Addr::new(10, 0, 0, 255)
    }
    fn resolve(&mut self, name: &str) -> Option<Ipv4Addr> {
        name.parse().ok()
    }
}

#[derive(Clone)]
struct Database {
    /// Number, class, first livery, the profile has it.
    cars: Vec<[i32; 4]>,
    tracks: HashMap<i32, Vec<i32>>,
    random: Lcg,
    busy: bool,
}

impl Garage for Database {
    fn first_car(&self, class: i32) -> Option<(i32, i32)> {
        let car = self.cars.iter().find(|c| c[1] == class && c[3] != 0)?;
        Some((car[0], car[2]))
    }
    fn fits(&self, car: i32, class: i32, track: i32) -> bool {
        let same = self.cars.iter().any(|c| c[0] == car && c[1] == class);
        same && self.tracks.get(&track).is_none_or(|t| t.contains(&class))
    }
    fn random(&mut self) -> u32 {
        self.random.draw()
    }
    fn menu_is_busy(&self) -> bool {
        self.busy
    }
}

struct Computer {
    number: i32,
    lan: Lan,
    game: Game,
    database: Database,
    name: String,
    search: Option<Search>,
}

impl Computer {
    fn act(&mut self, words: &[&str]) {
        let n = |i: usize| words[i].parse::<i32>().unwrap();
        let x = |i: usize| words[i].parse::<f32>().unwrap();
        let (game, lan, database) = (&mut self.game, &mut self.lan, &mut self.database);
        match words[0] {
            "host" => {
                let mut attributes: Attributes = [n(1), n(2), -1, n(3), n(4), 0, 0, 0, 0, 0];
                attributes[attribute::RACING] = 0;
                let offer = Offer {
                    attributes,
                    places: [n(5), 0, 0, 0],
                    ..Offer::default()
                };
                game.create(lan, offer, &self.name, database).unwrap();
            }
            "join" => game.join_address(lan, words[1], &self.name),
            "search" => self.search = Some(Search::start(lan).unwrap()),
            "enter" => {
                let search = self.search.take().unwrap();
                assert!(search.is_done());
                game.join(lan, &search.found()[0], &self.name);
            }
            "leave" => game.leave(),
            "status" => {
                if n(1) == status::RACING {
                    // what race::begin does
                    (game.results.winner, game.results.time_left) = (None, 0.0);
                    game.results.own = game.own().map_or(0, |m| m.id);
                }
                game.set_status(n(1), None);
            }
            "ready" => game.ready(),
            "car" => game.choose_car(n(1), n(2), database),
            "settings" => game.change_settings(n(1), n(2), n(3) != 0, n(4), database),
            "busy" => database.busy = n(1) != 0,
            "lap" => {
                let lap = Lap {
                    lap: n(1),
                    lap_time: x(2),
                    race_time: x(3),
                    finished: n(4) != 0,
                };
                game.send_for_race(Message::Lap(lap), &NetworkRace::default());
            }
            "pause" => game.send_for_race(Message::Pause, &NetworkRace::default()),
            "back" => {
                game.set_status(status::WAITING, None);
                game.forget_race();
                game.enter_lobby(database, None);
            }
            other => panic!("{other}"),
        }
    }

    fn state(&self) -> String {
        let Some(s) = self.game.session() else {
            return "is none".into();
        };
        let list = |v: &[i32]| v.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
        let members = self.game.members().iter().map(|m| {
            let numbers = [m.id, m.host.into(), m.status, m.start_place, m.car, m.livery];
            // the original's member has no name of his own; that of a computer that has just left is gone before he is
            let name = s
                .machine(m.machine)
                .and_then(|c| c.players.first())
                .map_or("", |p| &p.name);
            format!(" {},{}", list(&numbers), name.replace(' ', "_"))
        });
        let table = self.game.results.table.iter();
        let table = table.map(|p| format!(" {},{},{:08x}", p.id, p.place, p.time.to_bits()));
        format!(
            "is {} {} {} {} {} |{} #{}",
            s.state() as i32,
            self.game.host as i32,
            self.game.client as i32,
            list(&s.places),
            list(s.attributes()),
            members.collect::<String>(),
            table.collect::<String>()
        )
    }

    /// One pass: what it sends, says and shows.
    fn pass(&mut self, dt: f32) -> Vec<String> {
        if let Some(search) = &mut self.search {
            search.update(dt);
        }
        self.game.network_update(dt);
        let commands = self.game.update(dt, None, &mut self.database);
        let mut wires = self.lan.0.borrow_mut();
        wires.arrived.clear();
        let mut lines: Vec<_> = (wires.sent.drain(..))
            .map(|(to, data)| {
                let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
                format!("out {to} {hex}")
            })
            .collect();
        lines.extend(commands.iter().map(|c| format!("say {c:?}")));
        lines
    }
}

fn bytes(hex: &str) -> Vec<u8> {
    let digit = |b: u8| (b as char).to_digit(16).unwrap() as u8;
    hex.as_bytes()
        .chunks(2)
        .map(|b| digit(b[0]) << 4 | digit(b[1]))
        .collect()
}

#[test]
fn sessions_of_the_original() {
    let given = std::env::var("FR3_SESSIONS").map(|path| std::fs::read_to_string(path).unwrap());
    let text = given.unwrap_or_else(|_| include_str!("../../tests/data/multiplayer_sessions.txt").to_owned());
    // names are not in the file: the number tells
    let mut database = Database {
        cars: Vec::new(),
        tracks: HashMap::new(),
        random: Lcg(0),
        busy: false,
    };
    let (mut scenario, mut passes, mut datagrams, mut states) = ("", 0, 0, 0);
    let mut computer: Option<Computer> = None;
    // the last state in the file
    let mut shown = String::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "garage" => database
                .cars
                .push(std::array::from_fn(|i| words[i + 1].parse().unwrap())),
            "track" => {
                let classes = words[2].split(',').filter(|c| !c.is_empty());
                let classes = classes.map(|c| c.parse().unwrap()).collect();
                database.tracks.insert(words[1].parse().unwrap(), classes);
            }
            "=" => scenario = words[1],
            "computer" => {
                computer = Some(Computer {
                    number: words[1].parse().unwrap(),
                    lan: Lan::default(),
                    game: Game::default(),
                    database: Database {
                        random: Lcg(words[3].parse().unwrap()),
                        ..database.clone()
                    },
                    name: words[4..].join(" "),
                    search: None,
                });
            }
            "@" => {
                let c = computer.as_mut().unwrap();
                let dt = words[1].parse().unwrap();
                let mut want = Vec::new();
                while let Some(line) = lines.next_if(|l| !l.starts_with(['@', 'c', '='])) {
                    let words: Vec<&str> = line.split(' ').collect();
                    match words[0] {
                        "do" => c.act(&words[1..]),
                        "in" => {
                            let from = words[2].parse().unwrap();
                            let mut wires = c.lan.0.borrow_mut();
                            let port = wires.arrived.entry(words[1].parse().unwrap()).or_default();
                            port.push_back((from, bytes(words[3])));
                        }
                        _ => want.push(line.to_owned()),
                    }
                }
                if let Some(new) = want.pop_if(|w| w.starts_with("is ")) {
                    shown = new;
                    states += 1;
                }
                let got = c.pass(dt);
                let place = format!("{scenario}, computer {}, pass {passes}", c.number);
                assert_eq!(c.state(), shown, "{place}");
                passes += 1;
                datagrams += want.iter().filter(|w| w.starts_with("out")).count();
                assert_eq!(got, want, "{place}");
            }
            other => panic!("{other}"),
        }
    }
    println!("{passes} passes, {datagrams} datagrams, {states} states");
    assert!(passes > 100);
}

/// 0x4937c0, called by 0x491a90 when a race is taken down: the first report of the next race goes on from nothing, not from the last one of the race before.
#[test]
fn reports_are_forgotten_with_the_race() {
    let mut game = Game::default();
    let none = Database {
        cars: Vec::new(),
        tracks: HashMap::new(),
        random: Lcg(0),
        busy: false,
    };
    game.create(&mut Lan::default(), Offer::default(), "x", &none).unwrap();
    let m = &mut game.members[0];
    (m.reported, m.times, m.reports[1].rpm) = (true, [61.0, 62.0], 900);
    game.forget_race();
    let m = &game.members[0];
    assert_eq!((m.reported, m.times, m.reports), (false, [0.0; 2], Default::default()));
}

fn nothing() -> Database {
    Database {
        cars: vec![[0, 0, 0, 1]],
        tracks: HashMap::new(),
        random: Lcg(0),
        busy: false,
    }
}

const STRANGER: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 9), 4000);

/// A computer that says what it likes to a host.
struct Stranger {
    lan: Lan,
    host: Game,
    database: Database,
    machine: Machine,
}

impl Stranger {
    fn new() -> Self {
        let (mut lan, mut host, database) = (Lan::default(), Game::default(), nothing());
        let offer = Offer {
            places: [6, 0, 0, 0],
            ..Offer::default()
        };
        host.create(&mut lan, offer, "host", &database).unwrap();
        Self {
            lan,
            host,
            database,
            machine: Machine::new(),
        }
    }

    /// Both computers for some passes, until all parts have come.
    fn passes(&mut self, count: usize) {
        for _ in 0..count {
            self.machine.put_in_order();
            let mut out = Vec::new();
            let mut send = |data: &[u8]| {
                out.push((STRANGER, data.to_vec()));
                true
            };
            self.machine.flush(&mut send);
            self.machine.resend(0.1, &mut send);
            // also without anything to say: what has come is acknowledged
            self.machine.send_now(wire::kind::ALIVE, &mut send);
            (self.lan.0.borrow_mut().arrived.entry(GAME_PORT).or_default()).extend(out);
            self.host.network_update(0.1);
            self.host.update(0.1, None, &mut self.database);
            for (_, data) in self.lan.0.borrow_mut().sent.drain(..) {
                self.machine.arrive(wire::Datagram::from_bytes(&data).unwrap());
            }
        }
    }
}

/// The original counts the header twice when it hands on JOIN and LEAVE (0x431960, 0x431b50) and reads behind its buffer of 32768 bytes when the message fills it.
#[test]
fn messages_as_long_as_the_buffer() {
    let mut s = Stranger::new();
    s.machine.post(true, wire::kind::JOIN, &[0; 0x8000 - HEADER], true);
    s.passes(20);
    assert_eq!(s.host.members().len(), 2, "let in");
    let id = s.host.members().iter().find(|m| !m.host).unwrap().id;
    let mut message = [0; 0x8000 - HEADER];
    wire::put(&mut message, 0, id as u32);
    s.machine.post(true, wire::kind::LEAVE, &message, true);
    s.passes(20);
    assert_eq!(s.host.members().len(), 1, "gone");
}

/// Messages without sense, of a computer that is let in and of one that is not, and to a computer that joins.
#[test]
fn messages_without_sense() {
    let mut random = Lcg(1);
    let mut below = |n: usize| (random.draw() as usize >> 4) % n;
    for round in 0..60 {
        let mut s = Stranger::new();
        if round % 2 == 0 {
            s.machine.post(true, wire::kind::JOIN, &[0; wire::RECORD], true);
            s.passes(4);
        }
        for _ in 0..40 {
            let length = [0, 4, 30, 0xac, 0x300, 0x2000][below(6)];
            let mut message: Vec<u8> = (0..below(length + 1)).map(|_| below(256) as u8).collect();
            let system = below(2) == 0;
            if !system && message.len() >= MESSAGE {
                (message[4], message[5]) = (below(16) as u8, below(4) as u8);
                let rest = message.len() - MESSAGE;
                message[6..8].copy_from_slice(&(rest as u16).to_le_bytes());
            }
            s.machine.post(system, below(17) as u8, &message, below(4) != 0);
            s.passes(1);
        }
    }
    // datagrams with any header, to a host and to a computer that joins
    for _ in 0..60 {
        let mut s = Stranger::new();
        let (mut lan, mut guest) = (Lan::default(), Game::default());
        guest.join_address(&mut lan, "10.0.0.9", "guest");
        for _ in 0..200 {
            let mut data: Vec<u8> = (0..HEADER + below(wire::PART + 1)).map(|_| below(256) as u8).collect();
            let (slot, length) = ([below(32), 0xfff][below(2)], data.len() - HEADER);
            data[0x10..0x12].copy_from_slice(&((slot << 1 | below(2)) as u16).to_le_bytes());
            data[0x12..0x14].copy_from_slice(&(length as u16).to_le_bytes());
            data[0x14] = below(17) as u8;
            if below(8) != 0 {
                (data[0x15], data[0x16], data[0x17]) = (below(3) as u8, 0, 1);
            }
            (s.lan.0.borrow_mut().arrived.entry(GAME_PORT).or_default()).push_back((STRANGER, data.clone()));
            (lan.0.borrow_mut().arrived.entry(0).or_default()).push_back((STRANGER, data));
            s.host.network_update(0.1);
            s.host.update(0.1, None, &mut s.database);
            guest.network_update(0.1);
            guest.update(0.1, None, &mut s.database);
        }
    }
}
