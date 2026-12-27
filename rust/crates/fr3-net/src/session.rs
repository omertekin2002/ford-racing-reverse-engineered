//! A session (0x2c0 bytes, net.c and netses.c): who is in it, the messages of the network layer, time-outs. The host talks to everybody, the others only to the host.

use crate::machine::{Machine, Player, Stage};
use crate::socket::{GAME_PORT, Network, SEARCH_PORT, Socket};
use crate::wire::{self, Datagram, HEADER, Header, NO_SLOT, RECORD, RECORDS, kind};
use fr3_base::r;
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::net::SocketAddrV4;

/// Numbers of the ten attributes of a session (+0x24).
pub mod attribute {
    /// Track, by its number in the database.
    pub const TRACK: usize = 0;
    /// Class of the cars.
    pub const CLASS: usize = 1;
    /// Meant for the ranking.
    pub const RATING: usize = 2;
    /// Cars touch each other.
    pub const COLLISIONS: usize = 3;
    /// Laps.
    pub const LAPS: usize = 4;
    /// Meant for "the race runs"; always 0.
    pub const RACING: usize = 9;
}

/// The ten attributes.
pub type Attributes = [i32; 10];

/// After this long without a datagram a computer is given up, s.
const SILENCE: f32 = 20.0;
/// Without anything to say a [`kind::ALIVE`] is sent after this long, s.
const ALIVE_AFTER: f32 = 0.2;
/// A computer that leaves waits this long for the host's answer, s.
const LEAVE_WAIT: f32 = 1.0;
/// A computer for which more datagrams than this wait is given up.
const MOST_WAITING: usize = 0x40;
/// Computers that the original has room for (0x74e3c0). An eleventh address makes it crash; here it is not heard.
const MOST_MACHINES: usize = 10;
/// Longest message: 127 parts.
const LONGEST: usize = 0x8000;

/// State of the network (0x58f68c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The session is made, or this computer wants to join it: nothing has come back.
    Opening = 1,
    /// In the session.
    Connected = 5,
    /// On the way out.
    Leaving = 7,
    /// It is over.
    Closed = 8,
}

/// What the network layer tells the game (local messages 0x10 .. 0x16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The attributes are new (0x10).
    Attributes,
    /// This computer has joined (0x11).
    Joined,
    /// Another one has, with this number (0x12).
    Added(i32),
    /// This one has left (0x14).
    Left(i32),
    /// The session is over (0x15).
    Closed,
    /// The number of free places is new (0x16).
    Places,
}

/// What [`Session::receive`] finds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Received {
    /// A message of the network layer, which is dealt with already.
    System,
    /// A message of the game from this computer: header and length are in the buffer.
    Game(Handle, Header, usize),
    /// Something to tell.
    Event(Event),
}

/// A computer of the session, this one included. Never used twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Handle(u32);

/// Buffers that keep what is not overwritten: messages 1 and 6 are forwarded with more bytes than they have (0x431b50, 0x431960), and message 3 has records of computers
/// that have left (0x434490).
pub struct Buffers {
    /// 0x7437a0: messages that the network layer reads for itself.
    system: Vec<u8>,
    /// 0x8cec50: messages that the game reads.
    pub game: Vec<u8>,
    /// 0x751310.
    records: Vec<u8>,
}

impl Default for Buffers {
    fn default() -> Self {
        Self {
            system: vec![0; LONGEST],
            game: vec![0; LONGEST],
            records: vec![0; wire::ACCEPTED],
        }
    }
}

/// Which side this computer is on.
enum Side {
    Host {
        /// Port 2300.
        game: Box<dyn Socket>,
        /// Port 4097, for the questions of others.
        search: Box<dyn Socket>,
        /// Any port, for the answers.
        answers: Box<dyn Socket>,
    },
    Client {
        server: Handle,
        /// `None` when the address is unknown: the session then runs into its time-out.
        socket: Option<Box<dyn Socket>>,
        /// 0x74b7a4: time since this computer said that it leaves, s.
        leaving: f32,
    },
}

/// A session.
pub struct Session {
    /// +4.
    pub name: String,
    /// +0x24.
    attributes: Attributes,
    /// +0x4c.
    changed: bool,
    /// Free and taken places, free and taken private places (+0x54).
    pub places: [i32; 4],
    state: State,
    side: Side,
    machines: BTreeMap<Handle, Machine>,
    last_handle: u32,
    /// The other computers (+0x2a4).
    remote: Vec<Handle>,
    /// Everybody who has a place, in the order in which they got it (+0x28c); this computer is the first.
    seated: Vec<Handle>,
    own: Handle,
    events: VecDeque<Event>,
}

/// What a session looks like from outside; the values of a new one (0x431de0) are 4 free places and no attributes.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// Its name, that of the host's driver.
    pub name: String,
    /// See [`attribute`].
    pub attributes: Attributes,
    /// Free and taken places, free and taken private places.
    pub places: [i32; 4],
}

impl Default for Offer {
    fn default() -> Self {
        Self {
            name: String::new(),
            attributes: [0; 10],
            places: [4, 0, 0, 0],
        }
    }
}

impl Session {
    fn new(offer: Offer, side: Side, state: State, player: &str) -> Self {
        let own = Handle(0);
        let mut machine = Machine::new();
        // 0x493060
        machine.players.push(Player {
            name: wire::cut(player),
            ..Player::default()
        });
        let mut s = Self {
            name: offer.name,
            attributes: offer.attributes,
            changed: false,
            places: offer.places,
            state,
            side,
            machines: BTreeMap::from([(own, machine)]),
            last_handle: 0,
            remote: Vec::new(),
            seated: vec![own],
            own,
            events: VecDeque::new(),
        };
        // 0x431f50
        s.places[0] -= 1;
        s.places[1] += 1;
        s
    }

    /// 0x493150, 0x430930: makes a session on this computer. Fails when one of the ports is taken.
    pub fn host(network: &mut dyn Network, offer: Offer, player: &str) -> io::Result<Self> {
        let side = Side::Host {
            game: network.open(GAME_PORT)?,
            search: network.open(SEARCH_PORT)?,
            answers: network.open(0)?,
        };
        let mut session = Self::new(offer, side, State::Connected, player);
        session.changed = true;
        Ok(session)
    }

    /// 0x493120, 0x430970: asks the host at an address to let this computer in. An unknown address is not told: the session is closed after its time-out.
    pub fn join(network: &mut dyn Network, offer: Offer, server: Option<SocketAddrV4>, player: &str) -> Self {
        let socket = server.and_then(|to| network.connect(to).ok());
        let side = Side::Client {
            server: Handle(1),
            socket,
            leaving: 0.0,
        };
        let mut s = Self::new(offer, side, State::Opening, player);
        let mut machine = Machine::new();
        machine.address = server;
        s.last_handle = 1;
        // 0x434410
        let mut record = [0; RECORD];
        write_record(&mut record, &s.machines[&s.own]);
        machine.post(true, kind::JOIN, &record, true);
        s.machines.insert(Handle(1), machine);
        s
    }

    /// 0x430af0.
    pub fn state(&self) -> State {
        self.state
    }

    /// 0x4302c0.
    pub fn is_host(&self) -> bool {
        matches!(self.side, Side::Host { .. })
    }

    /// This computer.
    pub fn own(&self) -> Handle {
        self.own
    }

    /// The host (+0x68).
    pub fn server(&self) -> Handle {
        match self.side {
            Side::Host { .. } => self.own,
            Side::Client { server, .. } => server,
        }
    }

    /// The other computers in the order of the list.
    pub fn others(&self) -> &[Handle] {
        &self.remote
    }

    /// Everybody in the session in the order of the lobby's rows: this computer first, then the others as they came (0x4321c0).
    pub fn seated(&self) -> &[Handle] {
        &self.seated
    }

    /// Everything about a computer of the session.
    pub fn machine(&self, handle: Handle) -> Option<&Machine> {
        self.machines.get(&handle)
    }

    /// See [`Session::machine`].
    pub fn machine_mut(&mut self, handle: Handle) -> Option<&mut Machine> {
        self.machines.get_mut(&handle)
    }

    /// 0x431fa0: the other computer with a number.
    pub fn by_id(&self, id: i32) -> Option<Handle> {
        self.remote.iter().copied().find(|h| self.machines[h].id == id)
    }

    /// 0x431e80.
    pub fn attributes(&self) -> &Attributes {
        &self.attributes
    }

    /// 0x431e90: the host changes the session; the others are told.
    pub fn set_attribute(&mut self, number: usize, value: i32) {
        self.attributes[number] = value;
        self.changed = true;
    }

    /// 0x430a20: leaves the session, or closes it. `tell` the others; without it the end is known already.
    pub fn leave(&mut self, tell: bool, buffers: &mut Buffers) {
        self.state = State::Leaving;
        let own = self.machines[&self.own].id;
        match &mut self.side {
            Side::Client { leaving, server, .. } => {
                *leaving = if tell { 0.0 } else { LEAVE_WAIT };
                if tell && let Some(m) = self.machines.get_mut(server) {
                    m.post(true, kind::LEAVE, &own.to_le_bytes(), true);
                }
            }
            Side::Host { .. } if tell => self.post_to_joined(kind::CLOSED, &[]),
            Side::Host { .. } => {}
        }
        self.update(0.0, buffers);
    }

    /// 0x430bc0, once per pass of the main loop and while something is loaded.
    pub fn update(&mut self, dt: f32, buffers: &mut Buffers) {
        if self.is_host() {
            self.update_host(dt, buffers);
        } else {
            self.update_client(dt, buffers);
        }
    }

    fn update_host(&mut self, dt: f32, buffers: &mut Buffers) {
        self.hear_all();
        for h in self.remote.clone() {
            if self.changed {
                let attributes = attribute_bytes(&self.attributes);
                buffers.system[..attributes.len()].copy_from_slice(&attributes);
                self.edit(h).post(true, kind::ATTRIBUTES, &attributes, true);
            }
            let Some(m) = self.machines.get_mut(&h) else { continue };
            let Side::Host { game, .. } = &mut self.side else {
                return;
            };
            let to = m.address;
            let mut send = |data: &[u8]| to.is_some_and(|to| game.send(data, to));
            m.resend(dt, &mut send);
            let waiting = m.flush(&mut send);
            m.put_in_order();
            if m.quiet_out > ALIVE_AFTER {
                m.send_now(kind::ALIVE, &mut send);
            }
            m.quiet_in = (r(m.quiet_in) + dt).s();
            m.quiet_out = (r(m.quiet_out) + dt).s();
            if m.quiet_in >= SILENCE || waiting > MOST_WAITING {
                self.give_up(h);
            }
            self.forget(h);
        }
        self.changed = false;
        self.read_own(buffers);
        if self.state == State::Leaving {
            self.state = State::Closed;
        }
        self.answer_searches();
    }

    fn update_client(&mut self, dt: f32, buffers: &mut Buffers) {
        let Side::Client { server, .. } = self.side else { return };
        while let Side::Client {
            socket: Some(socket), ..
        } = &mut self.side
            && let Some((data, _)) = socket.receive()
        {
            if let Some(datagram) = Datagram::from_bytes(&data) {
                self.edit(server).arrive(datagram);
            }
        }
        self.read_own(buffers);
        let mut silent = false;
        if let Side::Client { socket, leaving, .. } = &mut self.side
            && let Some(m) = self.machines.get_mut(&server)
        {
            let to = m.address;
            let mut send = |data: &[u8]| match (&mut *socket, to) {
                (Some(socket), Some(to)) => socket.send(data, to),
                // 0x433a7b: without a socket everything counts as sent
                _ => true,
            };
            m.resend(dt, &mut send);
            m.flush(&mut send);
            m.put_in_order();
            if m.quiet_out > ALIVE_AFTER {
                m.send_now(kind::ALIVE, &mut send);
            }
            m.quiet_out = (r(m.quiet_out) + dt).s();
            if self.state == State::Leaving {
                *leaving = (r(*leaving) + dt).s();
                if *leaving >= LEAVE_WAIT {
                    self.state = State::Closed;
                }
            } else {
                m.quiet_in = (r(m.quiet_in) + dt).s();
                silent = m.quiet_in >= SILENCE;
            }
        }
        if silent {
            self.host_is_gone();
        }
        for h in self.remote.clone() {
            self.forget(h);
        }
    }

    /// What the network layer does when the host does not answer or has closed the session.
    fn host_is_gone(&mut self) {
        let server = self.server();
        self.drop_players(server);
        self.remote.retain(|h| *h != server);
        self.edit(server).stage = Stage::Gone;
        self.state = State::Closed;
        self.events.push_back(Event::Closed);
    }

    fn edit(&mut self, handle: Handle) -> &mut Machine {
        self.machines.entry(handle).or_default()
    }

    /// 0x431420, 0x433880: all that has come to the port of the race. An unknown address is a new computer.
    fn hear_all(&mut self) {
        while let Side::Host { game, .. } = &mut self.side
            && let Some((data, from)) = game.receive()
        {
            let known = self.remote.iter().find(|h| self.machines[h].address == Some(from));
            let handle = match known {
                Some(h) => *h,
                None if self.remote.len() + 1 >= MOST_MACHINES => continue,
                None => {
                    let mut machine = Machine::new();
                    machine.address = Some(from);
                    let handle = self.add(machine);
                    self.remote.insert(0, handle);
                    handle
                }
            };
            if let Some(datagram) = Datagram::from_bytes(&data) {
                self.edit(handle).arrive(datagram);
            }
        }
    }

    fn add(&mut self, machine: Machine) -> Handle {
        self.last_handle += 1;
        let handle = Handle(self.last_handle);
        self.machines.insert(handle, machine);
        handle
    }

    /// 0x431c80 with its event: the host has not heard of a computer for too long.
    ///
    /// The original also tells the members when that computer was none of them; its number is 0 then, that of the host (`deviations.md`).
    fn give_up(&mut self, handle: Handle) {
        let m = self.edit(handle);
        let (id, member) = (m.id, m.stage != Stage::Known);
        m.stage = Stage::Leaving;
        if !member {
            return;
        }
        self.post_to_joined(kind::LEAVE, &id.to_le_bytes());
        self.drop_players(handle);
        self.events.push_back(Event::Left(id));
    }

    /// Takes a computer that leaves off the list, and forgets it.
    fn forget(&mut self, handle: Handle) {
        let Some(m) = self.machines.get(&handle) else { return };
        if matches!(m.stage, Stage::Leaving | Stage::Gone) {
            self.remote.retain(|h| *h != handle);
            if handle == self.server() {
                self.edit(handle).stage = Stage::Gone;
            } else {
                self.machines.remove(&handle);
            }
        }
    }

    /// 0x4320b0: the places of a computer are free again.
    fn drop_players(&mut self, handle: Handle) {
        self.seated.retain(|h| *h != handle);
        let m = self.edit(handle);
        m.stage = Stage::Leaving;
        let players = std::mem::take(&mut m.players).len() as i32;
        self.places[0] += players;
        self.places[1] -= players;
    }

    /// 0x432020: a computer is a member now.
    fn admit(&mut self, handle: Handle) {
        self.seated.push(handle);
        let m = self.edit(handle);
        m.quiet_in = 0.0;
        m.stage = Stage::Joined;
        let players = m.players.len() as i32;
        self.places[0] -= players;
        self.places[1] += players;
    }

    fn post_to_joined(&mut self, kind: u8, message: &[u8]) {
        for h in &self.remote {
            if let Some(m) = self.machines.get_mut(h).filter(|m| m.stage == Stage::Joined) {
                m.post(true, kind, message, true);
            }
        }
    }

    fn read_own(&mut self, buffers: &mut Buffers) {
        let mut buffer = std::mem::take(&mut buffers.system);
        while self.receive_as(true, &mut buffer, &mut buffers.records).is_some() {}
        buffers.system = buffer;
    }

    /// 0x4305b0: the next thing that has come, for the game.
    pub fn receive(&mut self, buffers: &mut Buffers) -> Option<Received> {
        let mut buffer = std::mem::take(&mut buffers.game);
        let received = self.receive_as(false, &mut buffer, &mut buffers.records);
        buffers.game = buffer;
        received
    }

    fn receive_as(&mut self, system_only: bool, buffer: &mut [u8], records: &mut [u8]) -> Option<Received> {
        if !system_only && let Some(event) = self.events.pop_front() {
            return Some(Received::Event(event));
        }
        let from = if self.is_host() {
            self.remote.clone()
        } else {
            vec![self.server()]
        };
        for h in from {
            let Some(m) = self.machines.get_mut(&h) else { continue };
            let Some((header, length)) = m.next_message(system_only, buffer) else {
                continue;
            };
            if !header.system {
                return Some(Received::Game(h, header, length));
            }
            self.system_message(h, header.kind, length, buffer, records);
            return Some(Received::System);
        }
        None
    }

    /// 0x431730: the messages of the network layer. `length` counts the header too.
    fn system_message(&mut self, from: Handle, kind: u8, length: usize, buffer: &mut [u8], records: &mut [u8]) {
        match kind {
            kind::LEAVE => self.computer_leaves(from, length, &buffer[HEADER..]),
            kind::JOIN if self.is_host() => {
                if self.let_in(from, length, &mut buffer[HEADER..], records) {
                    let id = self.machines[&from].id;
                    self.events.push_back(Event::Added(id));
                }
            }
            kind::ACCEPTED if !self.is_host() => {
                self.edit(from).stage = Stage::Joined;
                self.state = State::Connected;
                self.enter(from, &buffer[HEADER..]);
                self.read_attributes(&buffer[HEADER + wire::ACCEPTED..]);
                self.events.extend([Event::Joined, Event::Attributes]);
            }
            kind::FULL if !self.is_host() => self.host_is_gone(),
            kind::CLOSED if !self.is_host() => {
                self.drop_players(from);
                self.events.push_back(Event::Closed);
            }
            kind::JOINED if !self.is_host() => {
                let mut machine = Machine::new();
                read_record(&mut machine, &buffer[HEADER..]);
                let id = machine.id;
                let handle = self.add(machine);
                self.remote.push(handle);
                self.admit(handle);
                self.events.push_back(Event::Added(id));
            }
            kind::ATTRIBUTES if !self.is_host() => {
                self.read_attributes(&buffer[HEADER..]);
                self.events.push_back(Event::Attributes);
            }
            kind::PLACES => {
                self.places = std::array::from_fn(|i| wire::i32_at(buffer, HEADER + 4 * i));
                self.events.push_back(Event::Places);
            }
            _ => {}
        }
    }

    /// 0x431b50. Number 0 is the host, who would say something else: a computer that was never let in calls itself so when it leaves. The
    /// original takes that for the host as soon as it knows another such computer (`deviations.md`).
    fn computer_leaves(&mut self, from: Handle, length: usize, message: &[u8]) {
        let id = i32::from(message[0]);
        if id == 0 {
            return;
        }
        if self.is_host() {
            if self.by_id(id).is_none() {
                return;
            }
            self.post_to_joined(kind::LEAVE, handed_on(message, length));
            self.drop_players(from);
        } else {
            if id == self.machines[&self.own].id {
                self.state = State::Closed;
                return;
            }
            let Some(gone) = self.by_id(id) else { return };
            self.drop_players(gone);
        }
        self.events.push_back(Event::Left(wire::i32_at(message, 0)));
    }

    /// 0x431960: a computer asks to join.
    fn let_in(&mut self, from: Handle, length: usize, message: &mut [u8], records: &mut [u8]) -> bool {
        if self.state != State::Connected {
            return false;
        }
        if self.places[0] < 1 {
            let m = self.edit(from);
            m.post(true, kind::FULL, &[], false);
            m.stage = Stage::Leaving;
            return false;
        }
        // 0x4302f0: the smallest number that nobody has
        let id = (1..=0xff).find(|id| self.by_id(*id).is_none()).unwrap_or(-1);
        self.edit(from).id = id;
        wire::put(message, 4, id as u32);
        self.post_to_joined(kind::JOINED, handed_on(message, length));
        // 0x434490
        let joined = self.remote.iter().filter(|h| self.machines[h].stage == Stage::Joined);
        let members: Vec<_> = [&self.own].into_iter().chain(joined).copied().collect();
        for (record, h) in records
            .as_chunks_mut::<RECORD>()
            .0
            .iter_mut()
            .take(RECORDS)
            .zip(&members)
        {
            write_record(record, &self.machines[h]);
        }
        wire::put(records, RECORDS * RECORD, members.len() as u32);
        wire::put(records, RECORDS * RECORD + 4, id as u32);
        let answer = [&*records, &attribute_bytes(&self.attributes)].concat();
        let m = self.edit(from);
        m.post(true, kind::ACCEPTED, &answer, true);
        read_record(m, message);
        self.admit(from);
        let places: Vec<u8> = self.places.iter().flat_map(|p| p.to_le_bytes()).collect();
        self.post_to_joined(kind::PLACES, &places);
        self.events.push_back(Event::Places);
        true
    }

    /// 0x4345b0: the host has let this computer in.
    fn enter(&mut self, server: Handle, message: &[u8]) {
        let own = self.own;
        self.edit(own).id = wire::i32_at(message, RECORDS * RECORD + 4);
        let count = wire::u32_at(message, RECORDS * RECORD) as usize;
        for (i, record) in message
            .as_chunks::<RECORD>()
            .0
            .iter()
            .take(count.min(RECORDS))
            .enumerate()
        {
            let handle = if i == 0 { server } else { self.add(Machine::new()) };
            read_record(self.edit(handle), record);
            self.remote.push(handle);
            self.admit(handle);
        }
    }

    fn read_attributes(&mut self, message: &[u8]) {
        self.attributes = std::array::from_fn(|i| wire::i32_at(message, 4 * i));
    }

    /// 0x433ae0: tells who asks that there is a session here.
    fn answer_searches(&mut self) {
        let Side::Host { search, answers, .. } = &mut self.side else {
            return;
        };
        while let Some((data, mut from)) = search.receive() {
            let Some(question) = Datagram::from_bytes(&data).filter(|d| d.header.kind == kind::SEARCH) else {
                continue;
            };
            let mut answer = vec![0; wire::FOUND];
            wire::put(&mut answer, 0, GAME_PORT.into());
            wire::put_name(&mut answer, 4, &self.name);
            answer[0x24..0x4c].copy_from_slice(&attribute_bytes(&self.attributes));
            for (i, places) in self.places.iter().enumerate() {
                wire::put(&mut answer, 0x4c + 4 * i, *places as u32);
            }
            let header = Header {
                system: true,
                slot: NO_SLOT,
                length: answer.len() as u16,
                kind: kind::FOUND,
                parts: 1,
                ..question.header
            };
            from.set_port(SEARCH_PORT);
            answers.send(&Datagram { header, data: answer }.to_bytes(), from);
        }
    }
}

fn attribute_bytes(attributes: &Attributes) -> Vec<u8> {
    attributes.iter().flat_map(|a| a.to_le_bytes()).collect()
}

/// 0x4343b0.
fn write_record(record: &mut [u8], machine: &Machine) {
    wire::put(record, 4, machine.id as u32);
    wire::put(record, 8, machine.players.len() as u32);
    for (place, player) in record[0xc..].as_chunks_mut::<0x28>().0.iter_mut().zip(&machine.players) {
        wire::put(place, 0, player.words[0]);
        wire::put(place, 4, player.words[1]);
        wire::put_name(place, 8, &player.name);
    }
}

/// What the host tells the others of a message that begins at `message`. The original counts the header twice (0x431960, 0x431b50) and so hands on 24 bytes
/// more than have come; after a message that fills the buffer it reads what lies behind it, here the message ends with the buffer.
fn handed_on(message: &[u8], length: usize) -> &[u8] {
    &message[..length.min(message.len())]
}

/// 0x434520.
fn read_record(machine: &mut Machine, record: &[u8]) {
    machine.id = wire::i32_at(record, 4);
    let players = wire::i32_at(record, 8).clamp(0, 4) as usize;
    let places = record[0xc..].as_chunks::<0x28>().0.iter().take(players);
    // a new one goes to the head of the list
    machine.players = places
        .map(|place| Player {
            words: [wire::u32_at(place, 0), wire::u32_at(place, 4)],
            name: wire::name_at(place, 8),
        })
        .rev()
        .collect();
}
