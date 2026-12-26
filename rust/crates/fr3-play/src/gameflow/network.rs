//! The network game in the main loop: what its pages ask for, what it wants from the gameflow (`multiplayer.md` 8, 0x49e9f0 .. 0x49ed5c).

use fr3_career::Career;
use fr3_career::content::class_allowed_at;
use fr3_career::race_setup::{Race, control};
use fr3_career::unlock::Item;
use fr3_net::{Attributes, Command, Found, Garage, Member, Offer, Search, State, Udp, attribute, status};
use fr3_sim::world::modes::mode;
use fr3_sim::world::{Generators, World};
use fr3_ui::{
    Module, NetAction, NetDriver, NetFound, NetSearch, NetSession, NetSettings, NetView, NetworkPlace, Outcome,
};

use super::flow::{Stage, kind};
use super::race::Live;
use super::status::MemberStatus;
use super::{Game, Page};

/// Name of a driver who has not given one (the registry's `Player Name`).
pub const UNNAMED: &str = "Unnamed Player";
/// The class whose only car is always there (0x492c73).
const VINTAGE: i32 = 5;
const MODEL_T: &str = "MODEL_T";
/// Public places of a new session (0x591db4).
const PLACES: i32 = 6;

/// How this computer takes part in network games.
#[derive(Clone, Debug)]
pub struct Settings {
    /// Name of the driver; the others see 15 characters of it.
    pub name: String,
    /// The network.
    pub network: Udp,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: UNNAMED.into(),
            network: Udp::default(),
        }
    }
}

/// The search in hand (0x591344).
enum Looking {
    /// LAN SEARCH was chosen, but the page that waits for it is not open yet.
    Lan,
    /// It runs or is over.
    Asked(Search),
    /// A typed address. It is found in the pass after the one whose page asks for it (0x434323).
    Address(String, Typed),
}

/// How far the search for a typed address is.
#[derive(Clone, Copy, PartialEq)]
enum Typed {
    Known,
    Asked,
    Found,
}

/// The network game and what the program around it has to remember.
pub(super) struct Online {
    pub game: fr3_net::Game,
    settings: Settings,
    looking: Option<Looking>,
    /// A port could not be opened.
    pub failed: bool,
}

impl Online {
    pub fn new(settings: Settings) -> Self {
        Self {
            game: fr3_net::Game::default(),
            settings,
            looking: None,
            failed: false,
        }
    }

    /// What the pages see.
    pub fn view(&self) -> NetView {
        let session = self.game.session().map(|s| NetSession {
            host: s.is_host(),
            connected: s.state() == State::Connected,
            settings: settings(s.attributes()),
            places: s.places,
            drivers: (self.game.drivers())
                .map(|(name, m)| NetDriver {
                    name: name.to_owned(),
                    status: m.map_or(status::WAITING, |m| m.status),
                    car: m.and_then(|m| Some((usize::try_from(m.car).ok()?, m.livery as u8))),
                })
                .collect(),
        });
        let search = self.looking.as_ref().map(|l| match l {
            Looking::Lan => NetSearch::default(),
            Looking::Asked(s) => NetSearch {
                done: s.is_done(),
                found: s.found().iter().map(found).collect(),
            },
            Looking::Address(_, typed) => NetSearch {
                done: *typed == Typed::Found,
                found: vec![NetFound::default()],
            },
        });
        NetView { session, search }
    }

    /// The table of the race for RACE RESULTS. The race has it while it is loaded.
    pub fn places(&self, race: Option<&World>) -> Vec<NetworkPlace> {
        let race = race.map_or(self.game.results(), |w| &w.network);
        let place = |p: &fr3_sim::multiplayer::race::Place| NetworkPlace {
            name: p.name.clone(),
            place: p.place,
            time: p.time,
        };
        race.table.iter().map(place).collect()
    }

    /// The members for [`super::status::Status`].
    pub fn members(&self, race: Option<&World>) -> Vec<MemberStatus> {
        let table = &race.map_or(self.game.results(), |w| &w.network).table;
        let member = |m: &Member| MemberStatus {
            id: m.id,
            name: m.name.clone(),
            status: m.status,
            car: [m.car, m.livery],
            start_place: m.start_place,
            result: (table.iter().find(|p| p.id == m.id)).map_or((-1, 0.0), |p| (p.place, p.time)),
        };
        self.game.members().iter().map(member).collect()
    }

    /// 0x431e80 for attribute 1.
    pub fn class(&self) -> i32 {
        self.game.session().map_or(0, |s| s.attributes()[attribute::CLASS])
    }
}

fn settings(a: &Attributes) -> NetSettings {
    NetSettings {
        track: usize::try_from(a[attribute::TRACK]).unwrap_or(0),
        class: a[attribute::CLASS],
        collisions: a[attribute::COLLISIONS] != 0,
        laps: a[attribute::LAPS],
    }
}

fn found(f: &Found) -> NetFound {
    NetFound {
        name: f.offer.name.clone(),
        settings: settings(&f.offer.attributes),
        running: f.offer.attributes[attribute::RACING] != 0,
        places: f.offer.places,
    }
}

/// The cars of the driver in use.
struct Cars<'a> {
    career: &'a Career,
    generators: &'a mut Generators,
}

impl Garage for Cars<'_> {
    fn first_car(&self, class: i32) -> Option<(i32, i32)> {
        let slot = self.career.current.unwrap_or(0);
        let cars = &self.career.content.cars;
        let mut own = (0..cars.len()).filter(|&i| self.career.unlocks.has(slot, Item::Car, i));
        let first = own.find(|&i| cars[i].class == class);
        let model_t = || cars.iter().position(|c| class == VINTAGE && c.name == MODEL_T);
        let car = first.or_else(model_t)?;
        Some((car as i32, cars[car].first_livery().into()))
    }

    fn fits(&self, car: i32, class: i32, track: i32) -> bool {
        let content = &self.career.content;
        let car = usize::try_from(car).ok().and_then(|i| content.cars.get(i));
        let track = usize::try_from(track).ok().and_then(|i| content.tracks.get(i));
        car.is_some_and(|c| c.class == class) && track.is_none_or(|t| class_allowed_at(class, t.location))
    }

    fn random(&mut self) -> u32 {
        self.generators.app.draw()
    }

    fn menu_is_busy(&self) -> bool {
        // the page of the save file: the port does its work at once
        false
    }
}

fn in_network(live: &Live) -> bool {
    live.world.flow.flow == kind::NETWORK
}

impl Game {
    /// Lets `f` use the network game, with the race when one is loaded.
    fn with_online<T>(&mut self, f: impl FnOnce(&mut fr3_net::Game, Option<&mut World>, &mut dyn Garage) -> T) -> T {
        let mut world = self.live.as_mut().map(|l| &mut l.world);
        // the race has the generators while it is loaded
        let mut generators = world.as_ref().map_or(&self.generators, |w| &w.rng).clone();
        let mut garage = Cars {
            career: &self.career,
            generators: &mut generators,
        };
        let result = f(&mut self.online.game, world.as_deref_mut(), &mut garage);
        world.map_or(&mut self.generators, |w| &mut w.rng).app = generators.app;
        result
    }

    /// 0x4302a0 and the search, first of all in each pass.
    pub(super) fn update_network(&mut self, dt: f32) {
        self.online.game.network_update(dt);
        match &mut self.online.looking {
            Some(Looking::Asked(search)) => search.update(dt),
            Some(Looking::Address(_, typed @ Typed::Asked)) => *typed = Typed::Found,
            _ => {}
        }
    }

    /// 0x491b40, behind the gameflow.
    pub(super) fn update_online(&mut self) {
        let dt = self.pacing.frame_dt;
        let counting = self.is_counting();
        let commands = self.with_online(|game, world, garage| game.update(dt, world, garage));
        if !counting && self.is_counting() {
            // 0x4ecc3d: the host's message has started the countdown of a guest
            self.set_race_keys();
        }
        for command in commands {
            match command {
                Command::CloseMenu => {
                    if self.page == Page::Open {
                        self.page = Page::Ended(Outcome::Done(Vec::new()));
                    }
                }
                Command::LoadRace => {
                    self.flow.pending = self.network_race();
                    self.flow.go(Stage::Prepare);
                }
                Command::LeaveRace => self.flow.go(Stage::Abandoned),
            }
        }
        self.take_output();
    }

    /// 0x492b10, 0x492ba0: the race of the session with the cars of all members.
    fn network_race(&self) -> Race {
        let Some(session) = self.online.game.session() else {
            return Race::default();
        };
        let mut race = Race {
            mode: mode::RACING,
            track: usize::try_from(session.attributes()[attribute::TRACK]).unwrap_or(0),
            laps: session.attributes()[attribute::LAPS],
            ..Race::default()
        };
        let own = self.online.game.own().map(|m| m.id);
        for m in self.racers() {
            let own = Some(m.id) == own;
            let (control, player) = if own {
                (control::PLAYER_ACTIVE, 0)
            } else {
                (control::NETWORK, -1)
            };
            let entrant = race.add(m.car as usize, control, player, 0);
            entrant.livery = m.livery as u8;
            entrant.net_slot = Some(m.start_place);
        }
        race
    }

    /// The members with a car.
    fn racers(&self) -> impl Iterator<Item = &Member> {
        let cars = self.career.content.cars.len();
        let members = self.online.game.members().iter();
        members.filter(move |m| usize::try_from(m.car).is_ok_and(|c| c < cars))
    }

    /// The race is made: each car gets the number of its member, the rules what they have to know.
    pub(super) fn enter_network_race(&mut self) {
        // each member has another place on the grid
        let id = |place: Option<i32>| self.racers().find(|m| Some(m.start_place) == place).map(|m| m.id);
        let ids: Vec<Option<i32>> = self.flow.race.entrants.iter().map(|e| id(e.net_slot)).collect();
        let Some(live) = self.live.as_mut().filter(|l| in_network(l)) else {
            return;
        };
        for (p, id) in live.world.flow.race.participants.iter_mut().zip(ids) {
            p.net_id = id.unwrap_or(-1);
        }
        self.online.game.race_loaded(&mut live.world);
    }

    /// The race is about to be taken down.
    pub(super) fn leave_network_race(&mut self) {
        if let Some(live) = self.live.as_mut().filter(|l| in_network(l)) {
            self.online.game.race_unloaded(&mut live.world);
        }
    }

    /// What the rules have to tell the others, behind the ticks and when the pause menu opens or closes.
    pub(super) fn tell_network(&mut self) {
        if let Some(live) = &mut self.live {
            self.online.game.after_ticks(&mut live.world);
        }
    }

    /// RACE RESULTS is closed (0x49bba9).
    pub(super) async fn end_network_race(&mut self) -> Result<(), String> {
        let place = self.live.as_ref().map_or(-1, |l| l.world.network.own_place());
        self.career.network_result(place);
        self.unload_race().await?;
        self.flow.go(Stage::Leave);
        Ok(())
    }

    /// 0x49b586: behind a race the lobby is open again, or the main menu when the session is over.
    pub(super) fn network_page_after_race(&mut self) -> Module {
        if self.online.game.session().is_none() {
            return Module::GameFlow;
        }
        self.with_online(|game, world, garage| game.enter_lobby(garage, world));
        Module::NetLobby
    }

    /// Does what the pages have asked for.
    pub(super) fn do_network_actions(&mut self) {
        for action in self.ui.take_network_actions() {
            if let Err(e) = self.network_action(action) {
                // The original stops with an error box. Here the page NETWORK comes back.
                log::error!("network: {e}");
                self.online.looking = None;
                self.online.failed = true;
            }
        }
    }

    fn network_action(&mut self, action: NetAction) -> std::io::Result<()> {
        let mut network = self.online.settings.network;
        let name = self.online.settings.name.clone();
        match action {
            NetAction::Create(s) => {
                let mut offer = Offer {
                    places: [PLACES, 0, 0, 0],
                    ..Offer::default()
                };
                for (number, value) in [
                    (attribute::TRACK, s.track as i32),
                    (attribute::CLASS, s.class),
                    (attribute::RATING, -1),
                    (attribute::COLLISIONS, s.collisions.into()),
                    (attribute::LAPS, s.laps),
                ] {
                    offer.attributes[number] = value;
                }
                return self.with_online(|game, _, garage| game.create(&mut network, offer, &name, garage));
            }
            NetAction::Change(s) => self.with_online(|game, _, garage| {
                game.change_settings(s.track as i32, s.class, s.collisions, s.laps, garage);
            }),
            NetAction::Leave => self.online.game.leave(),
            NetAction::Search => match &mut self.online.looking {
                Some(looking @ Looking::Lan) => *looking = Looking::Asked(Search::start(&mut network)?),
                Some(Looking::Address(_, typed)) => *typed = Typed::Asked,
                _ => {}
            },
            NetAction::Forget => self.online.looking = None,
            NetAction::Address(address) => self.online.looking = Some(Looking::Address(address, Typed::Known)),
            NetAction::Join(number) => self.join(number),
        }
        Ok(())
    }

    /// 0x493120: joins a session that the search has found.
    fn join(&mut self, number: usize) {
        let Settings { name, mut network } = self.online.settings.clone();
        match &self.online.looking {
            Some(Looking::Asked(search)) => {
                if let Some(found) = search.found().get(number) {
                    self.online.game.join(&mut network, found, &name);
                }
            }
            Some(Looking::Address(address, _)) => {
                self.online.game.join_address(&mut network, address, &name);
            }
            _ => {}
        }
    }

    /// LAN SEARCH was chosen (0x49ea8d).
    pub(super) fn begin_search(&mut self) {
        self.online.looking = Some(Looking::Lan);
    }

    /// How many sessions the search has found.
    fn sessions_found(&self) -> usize {
        match &self.online.looking {
            Some(Looking::Asked(s)) => s.found().len(),
            Some(Looking::Address(..)) => 1,
            _ => 0,
        }
    }

    /// A page of the car, settings or lobby is there or is left: what the others see (0x4934a0).
    pub(super) fn network_status(&mut self, status: i32) {
        self.with_online(|game, world, _| game.set_status(status, world));
    }

    /// The pages of the network game that have ended with DONE (0x49b790).
    pub(super) fn next_network_page(&mut self, module: Module) {
        match module {
            Module::NetAlterSettings | Module::NetCarSelect => {
                self.network_status(status::WAITING);
                self.flow.open(Module::NetLobby);
            }
            Module::NetCreate => self.flow.go(Stage::Lobby),
            Module::NetQuickSearch => {
                if self.sessions_found() == 0 {
                    self.flow.open(Module::NetMenu);
                } else {
                    self.join(0);
                    self.flow.open(Module::NetConnectingToServer);
                }
            }
            Module::NetOptiSearchSettings => self.flow.open(Module::NetOptiSearch),
            Module::NetOptiSearch => self.flow.open(if self.sessions_found() == 0 {
                Module::NetMenu
            } else {
                Module::NetOptiMatchList
            }),
            Module::NetOptiMatchList => self.flow.open(Module::NetConnectingToServer),
            Module::NetConnectingToServer => {
                if self.online.game.state() == Some(State::Connected) {
                    self.flow.set_kind(kind::NETWORK);
                    self.flow.open(Module::NetLobby);
                } else {
                    self.flow.open(Module::NetMenu);
                }
            }
            _ => {}
        }
    }

    /// START MATCH (0x49ece9).
    pub(super) fn start_match(&mut self) {
        self.online.game.ready();
    }

    /// 0x4936b0: a car was chosen.
    pub(super) fn choose_network_car(&mut self, car: usize, livery: u8) {
        self.with_online(|game, _, garage| game.choose_car(car as i32, livery.into(), garage));
    }
}
