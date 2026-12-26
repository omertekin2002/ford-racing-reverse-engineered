//! The members of a session and what they tell each other (appnet.c, netmem.c, 0x491a70..0x493bb0): cars, status, start, reports, laps, places.

use crate::garage::Garage;
use crate::search::Found;
use crate::session::{Buffers, Event, Handle, Offer, Received, Session, State, attribute};
use crate::socket::Network;
use crate::wire::{self, HEADER};
use fr3_base::r;
use fr3_sim::World;
use fr3_sim::multiplayer::packet::{self, CarReport};
use fr3_sim::multiplayer::race::{self, Lap, Message, NetworkRace, Role};
use fr3_sim::multiplayer::{self, car_of};
use fr3_sim::session as race_session;
use std::io;
use std::net::SocketAddrV4;

/// A report of the own car is sent after more than this time, s (0x551764).
const REPORT_EVERY: f32 = 0.125;
/// Length of the header of a message: session time, type, member, length.
const MESSAGE: usize = 8;

/// Values of [`Member::status`].
pub mod status {
    /// He chooses a car.
    pub const SELECT_CAR: i32 = 1;
    /// He races, or looks at his results.
    pub const RACING: i32 = 2;
    /// He wants to start.
    pub const READY: i32 = 3;
    /// The host changes the settings.
    pub const SETTINGS: i32 = 4;
    /// He is in the lobby.
    pub const WAITING: i32 = 5;
}

/// Types of the messages of the game.
mod kind {
    /// The host has changed track or class. A client does nothing with it: the new attributes make him choose another car.
    pub const INVALIDATE: u8 = 2;
    pub const PAUSE: u8 = 3;
    pub const LOAD: u8 = 4;
    pub const COUNTDOWN: u8 = 5;
    pub const START_PLACE: u8 = 8;
    pub const STATUS: u8 = 9;
    pub const REPORT: u8 = 10;
    pub const CAR: u8 = 11;
    pub const RANKINGS: u8 = 12;
    pub const LAP: u8 = 13;
    pub const PLACES: u8 = 14;
    pub const END: u8 = 15;
}

/// What the gameflow has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// 0x4a6040(2): the open menu page closes as if it were done.
    CloseMenu,
    /// Stage 0xd: load the race with the cars of [`Game::members`].
    LoadRace,
    /// Stage 7: the session is over in the middle of a race; back to the menus.
    LeaveRace,
}

/// A member of the session (0x5c bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// He is the host (+0).
    pub host: bool,
    /// He has been told to load the race (+4).
    loading: bool,
    /// A report of his car has come (+8).
    reported: bool,
    /// His computer (+0xc).
    machine: Handle,
    /// Its number.
    pub id: i32,
    /// Name of the driver.
    pub name: String,
    /// See [`status`].
    pub status: i32,
    /// Place on the grid, 0 = first (+0x14).
    pub start_place: i32,
    /// Number of his car in the database, -1 = none (+0x18).
    pub car: i32,
    /// Its livery (+0x1c).
    pub livery: i32,
    /// The last two reports of his car and their times (+0x50).
    reports: [CarReport; 2],
    times: [f32; 2],
}

/// Where the host stands (0x591354).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Host {
    #[default]
    None,
    Lobby = 1,
    Start = 2,
    Loading = 3,
    WaitForAll = 4,
    First = 5,
    Race = 6,
}

/// Where a client stands (0x591350).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Client {
    #[default]
    None,
    Joining = 1,
    // 2 is never reached
    Lobby = 3,
    Start = 4,
    Loading = 5,
    First = 6,
    WaitForHost = 7,
    Race = 8,
}

/// The network game. One for the whole program.
#[derive(Default)]
pub struct Game {
    session: Option<Session>,
    buffers: Buffers,
    /// 0x591368: the newest first.
    members: Vec<Member>,
    host: Host,
    client: Client,
    /// 0x8d0c50: time since the last report was sent, s.
    since_report: f32,
    /// 0x8d0c58: clock of the session, s.
    time: f32,
    /// 0x591348: this computer pauses.
    paused: bool,
    /// The table of the last race, while no race is loaded.
    results: NetworkRace,
    commands: Vec<Command>,
}

impl Game {
    /// 0x4b9ae0 for module 0x1e: makes a session. `offer`: the attributes, the name and places are set here. Fails when a port is taken.
    pub fn create(
        &mut self,
        network: &mut dyn Network,
        offer: Offer,
        player: &str,
        garage: &dyn Garage,
    ) -> io::Result<()> {
        self.close();
        let name = wire::cut(player);
        self.session = Some(Session::host(network, Offer { name, ..offer }, player)?);
        // 0x491af0
        self.host = Host::Lobby;
        if let Some(own) = self.session.as_ref().map(Session::own) {
            self.add_member(own, true);
            self.first_car(garage);
        }
        Ok(())
    }

    /// 0x493120 with 0x491af0: joins a session that a search has found.
    pub fn join(&mut self, network: &mut dyn Network, found: &Found, player: &str) {
        self.close();
        self.session = Some(Session::join(network, found.offer.clone(), Some(found.address), player));
        self.client = Client::Joining;
    }

    /// The same for an address that was typed on the page INTERNET: always port 2300.
    pub fn join_address(&mut self, network: &mut dyn Network, address: &str, player: &str) {
        self.close();
        let server = network.resolve(address);
        let server = server.map(|ip| SocketAddrV4::new(ip, crate::socket::GAME_PORT));
        self.session = Some(Session::join(network, Offer::default(), server, player));
        self.client = Client::Joining;
    }

    /// The question of the lobby was answered with YES: 0x430a20. The session is over some passes later ([`Game::state`]).
    pub fn leave(&mut self) {
        if let Some(s) = &mut self.session {
            s.leave(true, &mut self.buffers);
        }
    }

    /// 0x430af0; `None` without a session.
    pub fn state(&self) -> Option<State> {
        self.session.as_ref().map(Session::state)
    }

    /// 0x591358.
    pub fn role(&self) -> Role {
        match &self.session {
            None => Role::None,
            Some(s) if s.is_host() => Role::Host,
            Some(_) => Role::Client,
        }
    }

    /// The session.
    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    /// The members, the newest first: the order of the race record.
    pub fn members(&self) -> &[Member] {
        &self.members
    }

    /// The rows of the lobby (0x4badc0): the name of each driver, and his member once the game knows him.
    pub fn drivers(&self) -> impl Iterator<Item = (&str, Option<&Member>)> {
        let session = self.session.iter();
        session
            .flat_map(|s| s.seated().iter().map(move |h| (s, *h)))
            .map(|(s, h)| {
                let player = s.machine(h).and_then(|m| m.players.first());
                let member = self.members.iter().find(|m| m.machine == h);
                (player.map_or("", |p| p.name.as_str()), member)
            })
    }

    /// 0x493460: this computer's member. A client has one when the host has let him in.
    pub fn own(&self) -> Option<&Member> {
        let own = self.session.as_ref()?.own();
        self.members.iter().find(|m| m.machine == own)
    }

    /// The table of places, while no race is loaded.
    pub fn results(&self) -> &NetworkRace {
        &self.results
    }

    /// 0x49a670: the network layer, first of all in each pass of the main loop, and while something is loaded.
    pub fn network_update(&mut self, dt: f32) {
        if let Some(s) = &mut self.session {
            s.update(dt, &mut self.buffers);
        }
    }

    /// 0x491b40, before the ticks of the pass. `world`: the race, if one is loaded.
    pub fn update(&mut self, dt: f32, world: Option<&mut World>, garage: &mut dyn Garage) -> Vec<Command> {
        if self.session.is_some() {
            let mut world = world;
            self.since_report = (r(dt) + self.since_report).s();
            self.time = (r(dt) + self.time).s();
            match self.role() {
                Role::Host => self.host_step(world.as_deref_mut(), garage),
                Role::Client => self.client_step(world.as_deref_mut(), garage),
                Role::None => {}
            }
            if self.state() == Some(State::Closed) {
                self.session_ended(world.as_deref_mut());
            }
            self.flush();
            if let Some(w) = world {
                self.tell_race(w);
            }
        }
        std::mem::take(&mut self.commands)
    }

    /// After the ticks of the pass, and after the pause menu has opened or closed: what the rules of the race want to say. It goes out with the next pass, as in the
    /// original.
    pub fn after_ticks(&mut self, world: &mut World) {
        for message in std::mem::take(&mut world.network.messages) {
            self.send_for_race(message, &world.network);
        }
    }

    fn send_for_race(&mut self, message: Message, race: &NetworkRace) {
        let Some(own) = self.own().map(|m| m.id) else { return };
        match message {
            Message::Pause => {
                self.paused = !self.paused;
                self.say_to_all(kind::PAUSE, own, &[]);
            }
            Message::StartCountdown => {
                let others = self.members.iter().filter(|m| !m.host && m.status == status::RACING);
                for h in others.map(|m| m.machine).collect::<Vec<_>>() {
                    self.say(h, kind::COUNTDOWN, own, &[]);
                }
            }
            Message::Lap(lap) => {
                let mut data = Vec::with_capacity(16);
                data.extend(lap.lap.to_le_bytes());
                data.extend(lap.lap_time.to_le_bytes());
                data.extend(lap.race_time.to_le_bytes());
                data.extend(i32::from(lap.finished).to_le_bytes());
                self.say_to_all(kind::LAP, own, &data);
            }
            Message::Places => {
                // 0x4f70d0
                let mut data = [0; 0x4c];
                wire::put(&mut data, 0, race.table.len() as u32);
                for (i, p) in race.table.iter().take(race::MOST_MEMBERS).enumerate() {
                    wire::put(&mut data, 4 + 4 * i, p.id as u32);
                    wire::put(&mut data, 0x1c + 4 * i, p.place as u32);
                    wire::put(&mut data, 0x34 + 4 * i, p.time.to_bits());
                }
                self.say_to_all(kind::PLACES, own, &data);
            }
            Message::EndRace(member) => {
                if let Some(h) = self.member(member).map(|m| m.machine) {
                    self.say(h, kind::END, own, &[]);
                }
            }
        }
    }

    /// What the rules of the race look at in their ticks.
    fn tell_race(&mut self, w: &mut World) {
        w.network.time = self.time;
        w.network.status = self.members.iter().map(|m| m.status).collect();
        // 0x493620: everybody who was told to load has sent a report
        let count = |f: fn(&Member) -> bool| self.members.iter().filter(|m| !m.host && f(m)).count();
        w.session.network_ready = self.role() == Role::Host && count(|m| m.loading) == count(|m| m.reported);
    }

    /// Tells a race that was just loaded what it needs to know of the session: call it after `create_race`.
    pub fn race_loaded(&mut self, w: &mut World) {
        let Some(s) = &self.session else { return };
        let collisions = s.attributes()[attribute::COLLISIONS] != 0;
        let network = NetworkRace {
            role: self.role(),
            own: self.own().map_or(0, |m| m.id),
            time: self.time,
            ..std::mem::take(&mut self.results)
        };
        race::begin(w, network, collisions);
        self.set_status(status::RACING, Some(w));
        self.tell_race(w);
    }

    /// 0x49f8f0: the race is taken down. The host goes on sorting the times of the others.
    pub fn race_unloaded(&mut self, w: &mut World) {
        self.set_status(status::WAITING, Some(w));
        self.results = std::mem::take(&mut w.network);
        self.forget_race();
    }

    /// 0x491a90.
    fn forget_race(&mut self) {
        self.paused = false;
        (self.since_report, self.time) = (0.0, 0.0);
        for m in &mut self.members {
            (m.loading, m.reported) = (false, false);
            // 0x4937c0: the first report of the next race follows none
            (m.reports, m.times) = Default::default();
        }
    }

    /// 0x492b10: this computer is back in the lobby, or the attributes are new: a car that does not fit any more is changed, and READY is taken back.
    pub fn enter_lobby(&mut self, garage: &dyn Garage, world: Option<&mut World>) {
        if let Some((car, livery)) = self.own().map(|m| (m.car, m.livery)) {
            self.check_car(car, livery, garage);
        }
        if self.own().is_some_and(|m| m.status == status::READY) {
            self.set_status(status::WAITING, world);
        }
    }

    /// 0x4936b0: the car was chosen on the car page.
    pub fn choose_car(&mut self, car: i32, livery: i32, garage: &dyn Garage) {
        if self.own().is_some() {
            self.check_car(car, livery, garage);
            self.send_car();
        }
    }

    /// The settings page was closed with ACCEPT (0x4b9ae0 for module 0x1c, 0x49ebe0). Only the host can do it.
    pub fn change_settings(&mut self, track: i32, class: i32, collisions: bool, laps: i32, garage: &dyn Garage) {
        let Some(s) = self.session.as_mut().filter(|s| s.is_host()) else {
            return;
        };
        let other = s.attributes()[attribute::TRACK] != track || s.attributes()[attribute::CLASS] != class;
        for (number, value) in [
            (attribute::TRACK, track),
            (attribute::CLASS, class),
            (attribute::RATING, 0),
            (attribute::COLLISIONS, collisions.into()),
            (attribute::LAPS, laps),
        ] {
            s.set_attribute(number, value);
        }
        self.enter_lobby(garage, None);
        if other {
            // 0x492e30
            let own = self.own().map_or(0, |m| m.id);
            for h in self.others() {
                self.say(h, kind::INVALIDATE, own, &[]);
            }
            if let Some((car, livery)) = self.own().map(|m| (m.car, m.livery)) {
                self.check_car(car, livery, garage);
            }
        }
    }

    /// 0x49ec80: START MATCH. The race begins when all are ready.
    pub fn ready(&mut self) {
        if self.own().is_some_and(|m| m.car != -1) {
            self.set_status(status::READY, None);
        }
    }

    /// 0x4934a0: tells the others what this computer does. Its car leaves the race when it does not race any more.
    pub fn set_status(&mut self, status: i32, world: Option<&mut World>) {
        let Some(id) = self.own().filter(|m| m.status != status).map(|m| m.id) else {
            return;
        };
        self.member_status(id, status, world);
        self.say_to_all(kind::STATUS, id, &status.to_le_bytes());
    }

    // --- members ---

    fn member(&self, id: i32) -> Option<&Member> {
        self.members.iter().find(|m| m.id == id)
    }

    fn member_mut(&mut self, id: i32) -> Option<&mut Member> {
        self.members.iter_mut().find(|m| m.id == id)
    }

    fn server(&self) -> Option<&Member> {
        self.members.iter().find(|m| m.host)
    }

    fn others(&self) -> Vec<Handle> {
        self.session.as_ref().map(|s| s.others().to_vec()).unwrap_or_default()
    }

    /// 0x493240.
    fn add_member(&mut self, machine: Handle, host: bool) {
        let Some(m) = self.session.as_ref().and_then(|s| s.machine(machine)) else {
            return;
        };
        if self.members.iter().any(|m| m.machine == machine) {
            return;
        }
        let member = Member {
            host,
            loading: false,
            reported: false,
            machine,
            id: m.id,
            name: m.players.first().map(|p| p.name.clone()).unwrap_or_default(),
            status: status::WAITING,
            start_place: 0,
            car: -1,
            livery: 0,
            reports: Default::default(),
            times: [0.0; 2],
        };
        self.members.insert(0, member);
    }

    /// 0x493300.
    fn remove_member(&mut self, id: i32, world: Option<&mut World>) {
        let Some(i) = self.members.iter().position(|m| m.id == id) else {
            return;
        };
        let racing = self.own().is_some_and(|m| m.status == status::RACING && m.id != id);
        if let Some(w) = world.filter(|_| racing)
            && let Some(car) = car_of(w, id)
        {
            multiplayer::leave(w, car);
        }
        self.members.remove(i);
    }

    /// 0x493580.
    fn member_status(&mut self, id: i32, status: i32, world: Option<&mut World>) {
        let Some(m) = self.member_mut(id) else { return };
        m.status = status;
        if status != status::RACING
            && let Some(w) = world
            && let Some(car) = car_of(w, id)
        {
            multiplayer::leave(w, car);
        }
    }

    /// 0x492c30.
    fn first_car(&mut self, garage: &dyn Garage) {
        let class = self.session.as_ref().map_or(0, |s| s.attributes()[attribute::CLASS]);
        if let Some((car, livery)) = garage.first_car(class) {
            self.set_car(car, livery);
        }
        self.send_car();
    }

    fn set_car(&mut self, car: i32, livery: i32) {
        let own = self.session.as_ref().map(Session::own);
        if let Some(m) = self.members.iter_mut().find(|m| Some(m.machine) == own) {
            (m.car, m.livery) = (car, livery);
        }
    }

    /// 0x492ce0: the car, or the first one of the class if this one does not fit.
    fn check_car(&mut self, car: i32, livery: i32, garage: &dyn Garage) {
        self.set_car(car, livery);
        let Some(attributes) = self.session.as_ref().map(|s| *s.attributes()) else {
            return;
        };
        if !garage.fits(car, attributes[attribute::CLASS], attributes[attribute::TRACK]) {
            self.first_car(garage);
        }
    }

    /// 0x492d70.
    fn send_car(&mut self) {
        if let Some((id, data)) = self.own().map(|m| (m.id, car_bytes(m))) {
            self.say_to_all(kind::CAR, id, &data);
        }
    }

    // --- sending ---

    /// 0x4924a0 for one computer.
    fn say(&mut self, to: Handle, kind: u8, member: i32, data: &[u8]) {
        let message = self.message(kind, member, data);
        self.queue(to, &message);
    }

    /// 0x4926e0: the host to all, a client to the host.
    fn say_to_all(&mut self, kind: u8, member: i32, data: &[u8]) {
        let message = self.message(kind, member, data);
        let to = match &self.session {
            Some(s) if s.is_host() => s.others().to_vec(),
            Some(s) => vec![s.server()],
            None => return,
        };
        for h in to {
            self.queue(h, &message);
        }
    }

    fn message(&self, kind: u8, member: i32, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(MESSAGE + data.len());
        out.extend(self.time.to_le_bytes());
        out.extend([kind, member as u8]);
        // 0x4925ea: only the low byte
        out.extend(u16::from(data.len() as u8).to_le_bytes());
        out.extend(data);
        out
    }

    fn queue(&mut self, to: Handle, message: &[u8]) {
        if let Some(m) = self.session.as_mut().and_then(|s| s.machine_mut(to)) {
            m.say(message);
        }
    }

    /// 0x492810: the messages of the pass go to each computer as one.
    fn flush(&mut self) {
        let Some(s) = &mut self.session else { return };
        let to = if s.is_host() {
            s.others().to_vec()
        } else {
            vec![s.server()]
        };
        for h in to {
            if let Some(m) = s.machine_mut(h) {
                m.close_outbox();
            }
        }
    }

    /// 0x492520: the report of the own car, to the others who race.
    fn send_report(&mut self, world: Option<&World>) {
        let Some(id) = self.own().map(|m| m.id) else { return };
        if let Some((w, car)) = world.and_then(|w| Some((w, car_of(w, id)?))) {
            let report = CarReport::of(w, car).to_bytes();
            if self.role() == Role::Host {
                let message = self.message(kind::REPORT, id, &report);
                let racing = self.members.iter().filter(|m| m.status == status::RACING && m.id != id);
                for h in racing.map(|m| m.machine).collect::<Vec<_>>() {
                    self.queue(h, &message);
                }
            } else {
                self.say_to_all(kind::REPORT, id, &report);
            }
        }
        self.since_report = 0.0;
    }

    /// 0x492e80: the starting grid by lot.
    fn send_start_places(&mut self, garage: &mut dyn Garage) {
        let mut places = [0, 1, 2, 3, 4, 5];
        let count = self.members.len().min(places.len());
        for i in 0..count.saturating_sub(1) {
            let with = garage.random() as usize % count;
            places.swap(i, with);
        }
        for (i, place) in places.into_iter().enumerate().take(count) {
            self.members[i].start_place = place;
            let id = self.members[i].id;
            self.say_to_all(kind::START_PLACE, id, &place.to_le_bytes());
        }
    }

    /// 0x492f30.
    fn send_load(&mut self) {
        let own = self.own().map_or(0, |m| m.id);
        for i in 0..self.members.len() {
            let m = &mut self.members[i];
            if m.status == status::READY && !m.host {
                m.loading = true;
                let to = m.machine;
                self.say(to, kind::LOAD, own, &[]);
            }
        }
    }

    // --- the two sides ---

    fn own_status(&self) -> i32 {
        self.own().map_or(0, |m| m.status)
    }

    /// 0x492ba0, 0x49f550.
    fn load_race(&mut self) {
        self.commands.push(Command::LoadRace);
    }

    /// 0x492930: the cars of the others.
    fn show_others(&self, w: &mut World, active: bool) {
        let own = self.own().map(|m| m.id);
        for id in self.members.iter().map(|m| m.id).filter(|id| Some(*id) != own) {
            if let Some(car) = car_of(w, id) {
                multiplayer::set_active(w, car, active);
            }
        }
    }

    /// 0x491bc0.
    fn host_step(&mut self, mut world: Option<&mut World>, garage: &mut dyn Garage) {
        if self.host == Host::Race && self.own_status() == status::WAITING {
            self.host = Host::Lobby;
            return;
        }
        if !self.poll(world.as_deref_mut(), garage) {
            return;
        }
        match self.host {
            Host::None => {}
            Host::Lobby => {
                // 0x4935c0
                let ready = self.members.iter().filter(|m| !m.host && m.status == status::READY);
                let ready = ready.count();
                if self.own_status() == status::READY && ready != 0 && ready + 1 == self.members.len() {
                    self.commands.push(Command::CloseMenu);
                    self.host = Host::Start;
                }
            }
            Host::Start if garage.menu_is_busy() => {
                self.set_status(status::WAITING, world);
                self.host = Host::Lobby;
            }
            Host::Start => {
                self.send_start_places(garage);
                self.send_load();
                self.load_race();
                self.new_table();
                self.host = Host::Loading;
            }
            Host::Loading => {
                if self.own_status() == status::RACING {
                    if let Some(w) = world {
                        self.show_others(w, false);
                    }
                    self.host = Host::WaitForAll;
                }
            }
            Host::WaitForAll => {
                let count = |f: fn(&Member) -> bool| self.members.iter().filter(|m| !m.host && f(m)).count();
                if count(|m| m.loading) == count(|m| m.reported) {
                    self.host = Host::First;
                }
            }
            Host::First => {
                self.send_report(world.as_deref());
                self.host = Host::Race;
            }
            Host::Race => self.report_in_time(world),
        }
    }

    /// 0x491de0.
    fn client_step(&mut self, mut world: Option<&mut World>, garage: &mut dyn Garage) {
        if self.client == Client::Race && self.own_status() == status::WAITING {
            self.client = Client::Lobby;
            return;
        }
        // what a message changes takes effect in the next pass
        let state = self.client;
        if state == Client::None || !self.poll(world.as_deref_mut(), garage) {
            return;
        }
        match state {
            Client::Start => {
                self.load_race();
                self.client = Client::Loading;
            }
            Client::Loading => {
                if self.own_status() == status::RACING {
                    if let Some(w) = world {
                        self.show_others(w, false);
                    }
                    self.client = Client::First;
                }
            }
            Client::First => {
                if self.server().is_some_and(|m| m.status == status::RACING) {
                    self.send_report(world.as_deref());
                    self.client = Client::WaitForHost;
                }
            }
            Client::WaitForHost => {
                if self.server().is_some_and(|m| m.reported) {
                    if let Some(w) = world {
                        self.show_others(w, true);
                    }
                    self.client = Client::Race;
                }
            }
            Client::Race => self.report_in_time(world),
            Client::None | Client::Joining | Client::Lobby => {}
        }
    }

    fn report_in_time(&mut self, world: Option<&mut World>) {
        if self.since_report > REPORT_EVERY && !self.paused {
            self.send_report(world.as_deref());
        }
    }

    /// 0x4f6f50.
    fn new_table(&mut self) {
        self.results
            .new_table(self.members.iter().map(|m| (m.id, m.name.clone())));
    }

    /// 0x491f90: the session is over.
    fn session_ended(&mut self, world: Option<&mut World>) {
        if self.own_status() == status::RACING {
            self.commands.push(Command::LeaveRace);
        }
        self.remove_members(world);
        self.close();
    }

    /// 0x4933a0.
    fn remove_members(&mut self, mut world: Option<&mut World>) {
        while let Some(id) = self.members.first().map(|m| m.id) {
            self.remove_member(id, world.as_deref_mut());
        }
    }

    /// 0x493180.
    fn close(&mut self) {
        self.session = None;
        self.members.clear();
        (self.host, self.client) = (Host::None, Client::None);
    }

    // --- receiving ---

    /// 0x491fe0: everything that has come. False when the session has ended.
    fn poll(&mut self, mut world: Option<&mut World>, garage: &mut dyn Garage) -> bool {
        loop {
            let Some(received) = self.session.as_mut().and_then(|s| s.receive(&mut self.buffers)) else {
                return true;
            };
            match received {
                Received::System => {}
                Received::Game(from, header, _) => {
                    self.read_messages(from, header.length.into(), world.as_deref_mut(), garage)
                }
                Received::Event(Event::Closed) => {
                    if self.own_status() == status::RACING {
                        self.commands.push(Command::LeaveRace);
                    }
                    self.remove_members(world);
                    if let Some(s) = &mut self.session {
                        s.leave(false, &mut self.buffers);
                    }
                    self.close();
                    return false;
                }
                Received::Event(event) => self.event(event, world.as_deref_mut(), garage),
            }
        }
    }

    fn event(&mut self, event: Event, world: Option<&mut World>, garage: &dyn Garage) {
        match event {
            Event::Attributes => self.enter_lobby(garage, world),
            Event::Joined => {
                let Some((server, own)) = self.session.as_ref().map(|s| (s.server(), s.own())) else {
                    return;
                };
                self.add_member(server, true);
                self.add_member(own, false);
                self.first_car(garage);
                for h in self.others() {
                    self.add_member(h, false);
                }
                self.enter_lobby(garage, world);
                self.client = Client::Lobby;
            }
            Event::Added(id) => {
                let Some(new) = self.session.as_ref().and_then(|s| s.by_id(id)) else {
                    return;
                };
                self.add_member(new, false);
                // 0x492dc0
                let known: Vec<_> = (self.members.iter())
                    .filter(|m| m.machine != new)
                    .map(|m| (m.id, car_bytes(m), m.status))
                    .collect();
                for (id, car, status) in known {
                    self.say(new, kind::CAR, id, &car);
                    self.say(new, kind::STATUS, id, &status.to_le_bytes());
                }
            }
            Event::Left(id) => self.remove_member(id, world),
            Event::Closed | Event::Places => {}
        }
    }

    /// The messages of one pass of another computer. Of a message in several parts only what begins in the first 768 bytes is read, as in the original (0x4920b1).
    fn read_messages(&mut self, from: Handle, length: usize, mut world: Option<&mut World>, garage: &mut dyn Garage) {
        let mut at = 0;
        while at < length {
            let head = HEADER + at;
            let size = usize::from(u16::from_le_bytes([
                self.buffers.game[head + 6],
                self.buffers.game[head + 7],
            ])) + MESSAGE;
            let Some(message) = self.buffers.game.get(head..head + size).map(<[u8]>::to_vec) else {
                return;
            };
            at += size;
            if self.role() == Role::Host {
                self.forward(from, &message);
            }
            self.read_message(&message, world.as_deref_mut(), garage);
        }
    }

    /// 0x492680, 0x492750: the host hands on what a client says.
    fn forward(&mut self, from: Handle, message: &[u8]) {
        let to: Vec<_> = match message[4] {
            kind::REPORT | kind::PAUSE => (self.members.iter())
                .filter(|m| m.status == status::RACING && !m.host && m.machine != from)
                .map(|m| m.machine)
                .collect(),
            kind::CAR | kind::STATUS => self.others().into_iter().filter(|h| *h != from).collect(),
            _ => return,
        };
        for h in to {
            self.queue(h, message);
        }
    }

    /// 0x492250 of the host, 0x492350 of a client.
    fn read_message(&mut self, message: &[u8], world: Option<&mut World>, garage: &mut dyn Garage) {
        let host = self.role() == Role::Host;
        let (kind, id) = (message[4], i32::from(message[5]));
        let time = wire::f32_at(message, 0);
        let data = &message[MESSAGE..];
        match kind {
            kind::PAUSE => {
                if let Some(w) = world
                    && let Some(car) = car_of(w, id)
                {
                    multiplayer::member_paused(w, car);
                }
            }
            kind::STATUS => self.member_status(id, wire::i32_at(data, 0), world),
            kind::REPORT => self.car_report(id, time, data, world),
            kind::CAR => {
                if let Some(m) = self.member_mut(id) {
                    (m.car, m.livery) = (wire::i32_at(data, 0), wire::i32_at(data, 4));
                }
            }
            kind::LAP if host => {
                let lap = Lap {
                    lap: wire::i32_at(data, 0),
                    lap_time: wire::f32_at(data, 4),
                    race_time: wire::f32_at(data, 8),
                    finished: wire::i32_at(data, 12) == 1,
                };
                self.lap_done(id, &lap, world);
            }
            _ if host => {}
            kind::LOAD if garage.menu_is_busy() => {
                self.set_status(status::WAITING, world);
                self.client = Client::Lobby;
            }
            kind::LOAD => {
                self.commands.push(Command::CloseMenu);
                self.new_table();
                self.client = Client::Start;
            }
            kind::COUNTDOWN => {
                if let Some(w) = world {
                    if race_session::intro_runs(w) {
                        race_session::skip_intro(w);
                    }
                    race_session::start_countdown(w);
                }
            }
            kind::START_PLACE => {
                if let Some(m) = self.member_mut(id) {
                    m.start_place = wire::i32_at(data, 0);
                }
            }
            kind::RANKINGS => {
                let count = wire::u32_at(data, 0) as usize;
                let table = match world {
                    Some(w) => &mut w.network.table,
                    None => &mut self.results.table,
                };
                for i in 0..count.min(race::MOST_MEMBERS) {
                    let id = wire::i32_at(data, 4 + 4 * i);
                    if let Some(p) = table.iter_mut().find(|p| p.id == id) {
                        p.ranking = wire::i32_at(data, 0x1c + 4 * i);
                    }
                }
            }
            kind::PLACES => {
                let count = (wire::u32_at(data, 0) as usize).min(race::MOST_MEMBERS);
                let places = (0..count).map(|i| {
                    let (id, place) = (wire::i32_at(data, 4 + 4 * i), wire::i32_at(data, 0x1c + 4 * i));
                    (id, place, wire::f32_at(data, 0x34 + 4 * i))
                });
                match world {
                    Some(w) => {
                        w.network.places(places);
                        w.network.show_winner(&mut w.flow.results);
                    }
                    None => self.results.places(places),
                }
            }
            kind::END => {
                if let Some(w) = world {
                    fr3_sim::modes::end(w);
                }
            }
            _ => {}
        }
    }

    /// 0x493a80 with 0x4dee80: the car of a member.
    fn car_report(&mut self, id: i32, time: f32, data: &[u8], world: Option<&mut World>) {
        let expected = match self.role() {
            Role::Host => matches!(self.host, Host::WaitForAll | Host::Race),
            _ => matches!(self.client, Client::WaitForHost | Client::Race),
        };
        let Some(w) = world.filter(|_| expected && data.len() >= packet::SIZE) else {
            return;
        };
        let (Some(car), Some(report)) = (car_of(w, id), CarReport::from_bytes(data)) else {
            return;
        };
        let Some(m) = self.member_mut(id) else { return };
        m.times = [m.times[1], time];
        m.reports = [m.reports[1], report];
        if !m.reported {
            m.reports[0] = report;
            m.reported = true;
            multiplayer::set_active(w, car, true);
        }
        multiplayer::receive(w, car, &m.reports[0], &m.reports[1], m.times);
    }

    /// 0x4f6ea0: a member tells the host of a lap, also when the host's own race is over.
    fn lap_done(&mut self, id: i32, lap: &Lap, world: Option<&mut World>) {
        match world {
            Some(w) => {
                race::lap_done(w, id, lap);
                self.after_ticks(w);
            }
            None => {
                self.results.lap_done(id, lap);
                let messages = std::mem::take(&mut self.results.messages);
                let race = std::mem::take(&mut self.results);
                for message in messages {
                    self.send_for_race(message, &race);
                }
                self.results = race;
            }
        }
    }
}

/// Contents of the message [`kind::CAR`].
fn car_bytes(m: &Member) -> [u8; 8] {
    let mut out = [0; 8];
    wire::put(&mut out, 0, m.car as u32);
    wire::put(&mut out, 4, m.livery as u32);
    out
}

#[cfg(test)]
mod tests;
