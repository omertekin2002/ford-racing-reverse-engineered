//! The game from its start to its end (`race-flow.md`): start-up, main loop, stages, pages, races.
//!
//! | file | what | original |
//! |---|---|---|
//! | this file | [`Game`], the main loop | 0x49a530, 0x49a6a0 |
//! | [`flow`] | the gameflow object: stage, page and the pages before it, choices | 0x5917b4 |
//! | `stages` | what each stage does | 0x49a8e0 |
//! | `pages` | what the values of a page do and which page is next | 0x49b790, 0x49cbb0 |
//! | [`race`] | the loaded race: made, stepped, paused, drawn, taken down | 0x49f610 .. 0x49f8f0 |
//! | [`load`] | its files | 0x49f610 |
//! | [`network`] | session, search and races of the network game | 0x49e9f0 .. 0x49ed5c |
//! | `demo` | the attract demo | 0x499f60 .. 0x49a2c0 |
//! | `films` | splash picture and films | 0x51c990, 0x42ffb0 |
//! | [`pacing`] | lengths of passes and ticks | 0x4f8f90 .. 0x4f9320, the plugin |
//! | [`saves`] | the save file | 0x4b37c0, 0x4b39c0 |
//! | [`status`] | the state for tests and tools | |

mod demo;
mod films;
pub mod flow;
pub mod load;
pub mod network;
pub mod pacing;
mod pages;
pub mod race;
pub mod saves;
mod stages;
pub mod status;

use fr3_api::input::{Action, InputEvent, Phase, RawInput};
use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::{DrawList, Layer, Prim};
use fr3_audio::original::device::SharedDevice;
use fr3_audio::original::music::List;
use fr3_audio::original::{Off, Sound, Volumes};
use fr3_career::Career;
use fr3_career::rewards::Chain;
use fr3_input::{Context as Keys, DeviceInfo, Input};
use fr3_sim::camera::free::FreeCamera;
use fr3_sim::create::Setup;
use fr3_sim::replay::{self, Recording};
use fr3_sim::world::race::race_state;
use fr3_sim::world::{CarId, Effects, Generators, World};
use fr3_sim::{controls, effects, session, tyres};
use fr3_ui::{Context, FlowView, Module, Outcome, Ui};

use crate::files::GameFiles;
use crate::host::{Host, Picture, Taken};
use flow::{Gameflow, Move, Show, Stage};
use load::Loader;
use pacing::Pacing;
use race::Live;
use saves::Saves;
use status::{CarStatus, Status};

/// Where the sound is mixed when that is not in this process (the browser's audio worklet).
pub trait RemoteDevice {
    /// Takes the calls of a pass.
    fn send(&mut self, message: &[u8]);
    /// Which sounds have ended since the last call.
    fn ended(&mut self) -> Vec<u8>;
}

/// Who plays the sound.
pub enum Speakers {
    /// A device of this process.
    Here(SharedDevice),
    /// Another one.
    Elsewhere(Box<dyn RemoteDevice>),
}

/// How the game starts.
pub struct Options {
    /// The files of the game.
    pub files: GameFiles,
    /// The save file.
    pub saves: Box<dyn Saves>,
    /// See [`Speakers`].
    pub speakers: Speakers,
    /// Language number: 0 English, 1 US, 2 French, 3 German, 4 Italian, 5 Spanish (`addons-plugin.md` 7).
    pub language: i32,
    /// `nomusic` or `nosound` of the command line.
    pub off: Option<Off>,
    /// Particles are made and drawn: not with `no_particles` on the command line.
    pub particles: bool,
    /// Without the splash picture and the films at the start, as in the reference harness.
    pub skip_intro: bool,
    /// The clock in milliseconds that seeds the generator of effects and music (0x42adc0).
    pub seed: u32,
    /// Pads and wheels, pad 1 first ([`Input::set_devices`]).
    pub devices: Vec<DeviceInfo>,
    /// Name and network for network games.
    pub online: network::Settings,
}

/// How the game ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// EXIT TO OS was confirmed.
    Quit,
}

/// State of the page (0x591a80).
#[derive(Clone, Debug, Default, PartialEq)]
enum Page {
    /// 3: the page of the gameflow object is to be opened.
    #[default]
    Wanted,
    /// 4: it is open.
    Open,
    /// 1 or 2: it has ended.
    Ended(Outcome),
}

/// The game.
pub struct Game {
    host: Host,
    files: GameFiles,
    saves: Box<dyn Saves>,
    remote: Option<Box<dyn RemoteDevice>>,
    career: Career,
    input: Input,
    ui: Ui,
    sound: Sound,
    loader: Loader,
    flow: Gameflow,
    page: Page,
    pacing: Pacing,
    /// Length of the last tick, also in the menus (0x8e3550).
    tick_dt: f32,
    /// Seconds that were simulated (0x5917c4), while no race is loaded.
    game_time: f32,
    /// The generators but that of the game, which is the career's outside races.
    generators: Generators,
    live: Option<Live>,
    /// The HUD of the race before: RESTART keeps it.
    hud: Option<fr3_ui::hud::Hud>,
    /// The race before, from which some things go on.
    last: Option<Box<World>>,
    /// The time stands still: a paused race was taken down for RESTART (0x8e3544 is 0 until the next one is made).
    standing: bool,
    /// The effects behind the menus: what goes on from race to race.
    effects: Effects,
    /// The race that can be watched.
    recording: Option<Recording>,
    /// VIEW REPLAY was chosen: the next race is the recorded one (0x524690).
    watch: bool,
    /// The next race is the same again (0x5917d4).
    again: bool,
    rewards: Option<Chain>,
    demo: demo::Demo,
    online: network::Online,
    camera: FreeCamera,
    /// When it was asked to move last, counts (P:100c9640).
    camera_moved: Option<i64>,
    /// This pass neither steps nor draws (0x5917bc).
    skip: bool,
    /// Time of the ticks since the last picture, which the page over a race and the HUD count with.
    unseen: f32,
    /// The same by the clock of the pages ([`Pacing::frame_dt`] after each tick): 0.0165 s where a tick is 0.0166 s long.
    unseen_frames: f32,
    /// When the mixer made its last step, s.
    mixed: f64,
    /// The race has made a tick since the last picture.
    new_step: bool,
    /// The window had the focus in the last pass; it lost it while the race could only be stopped (0x499ef4).
    focused: bool,
    stopped_by_focus: bool,
    quit: bool,
    passes: u64,
}

impl Game {
    /// Reads what the menus need (0x51c760).
    pub async fn start(host: Host, options: Options) -> Result<Self, String> {
        let files = options.files;
        let get = files.get.clone();
        let mut career = Career::new(&*get, options.language)?;
        career.current = None;
        let mut input = Input::new(&*get).map_err(|e| e.to_string())?;
        input.set_devices(options.devices);
        let (mut sound, remote) = match options.speakers {
            Speakers::Here(device) => (Sound::with_device(get.clone(), device)?, None),
            Speakers::Elsewhere(remote) => (Sound::remote(get.clone())?, Some(remote)),
        };
        if let Some(off) = options.off {
            sound.switch_off(off);
        }
        sound.set_language(options.language)?;
        let refresh_rate = host.state().refresh_rate;
        let mut generators = Setup::first_generators(options.seed);
        let mut effects = effects::first(&mut generators.engine);
        effects.no_particles = !options.particles;
        let mut game = Self {
            files,
            saves: options.saves,
            remote,
            career,
            input,
            ui: Ui::new(get.clone()),
            sound,
            loader: Loader::new(get),
            flow: Gameflow::default(),
            page: Page::Wanted,
            pacing: Pacing::new(host.now(), refresh_rate),
            tick_dt: 0.0,
            game_time: 0.0,
            generators,
            live: None,
            hud: None,
            last: None,
            effects,
            standing: false,
            recording: None,
            watch: false,
            again: false,
            rewards: None,
            demo: demo::Demo::default(),
            online: network::Online::new(options.online),
            camera: FreeCamera::default(),
            camera_moved: None,
            skip: false,
            unseen: 0.0,
            unseen_frames: 0.0,
            mixed: 0.0,
            new_step: false,
            focused: true,
            stopped_by_focus: false,
            quit: false,
            passes: 0,
            host,
        };
        if !options.skip_intro {
            game.splash().await;
            for film in ["EMPIRE25", "RAZOR25", "INTRO25"] {
                game.film(&format!("ANIMS/EUROPEAN/{film}.WMV"), 1.0, false).await;
            }
        }
        // 0x51c760: the loading picture stands while the tables are read
        game.loading_picture(Module::LoadingRace).await;
        // it has no page here
        game.with_page(0.0, |ui, cx| ui.close(cx));
        game.loader.read_tables()?;
        game.sound.load_music(List::Menu, &mut game.generators.engine)?;
        game.pacing.restart(game.host.now());
        Ok(game)
    }

    /// The main loop, 0x49a530.
    pub async fn run(mut self) -> Result<Exit, String> {
        while !self.quit {
            self.pass().await?;
        }
        self.sound.unload_race()?;
        self.flush();
        Ok(Exit::Quit)
    }

    /// The loaded race.
    pub fn world(&self) -> Option<&World> {
        self.live.as_ref().map(|l| &l.world)
    }

    /// The generators. That of the game is the career's outside races, and the world has all while one is loaded.
    pub fn generators(&self) -> Generators {
        self.world().map_or_else(
            || Generators {
                game: self.career.rng,
                ..self.generators.clone()
            },
            |w| w.rng.clone(),
        )
    }

    /// Seconds that were simulated.
    pub fn game_time(&self) -> f32 {
        self.world().map_or(self.game_time, |w| w.clock.game_time)
    }

    /// Length of the last tick, also in the menus.
    pub fn tick_dt(&self) -> f32 {
        self.world().map_or(self.tick_dt, |w| w.clock.tick_dt)
    }

    /// The sounds.
    pub fn sound(&self) -> &Sound {
        &self.sound
    }

    /// The gameflow object.
    pub fn flow(&self) -> &Gameflow {
        &self.flow
    }

    /// The profiles and all that they have.
    pub fn career(&self) -> &Career {
        &self.career
    }

    /// The menus.
    pub fn ui(&self) -> &Ui {
        &self.ui
    }

    /// The free camera of FR3AddOns.
    pub fn free_camera_state(&self) -> &FreeCamera {
        &self.camera
    }

    /// The clock of the main loop.
    pub fn pacing(&self) -> &Pacing {
        &self.pacing
    }

    /// The border.
    pub fn host(&self) -> &Host {
        &self.host
    }

    async fn pass(&mut self) -> Result<(), String> {
        let watch = self.host.state_mut().watch.take();
        let watched = watch.is_some();
        if let Some(mut watch) = watch {
            watch(self);
            self.host.state_mut().watch = Some(watch);
        }
        // whoever watches gives the original the keys and forces of this moment
        let taken = watched.then(|| self.host.take_input());
        self.put_cars();
        let forced = watched.then(|| std::mem::take(&mut self.host.state_mut().forced));
        let row = self.race_pictures().await;
        self.skip = false;
        self.passes += 1;
        self.pacing.refresh_rate = self.host.state().refresh_rate;
        self.update_network(self.pacing.frame_dt);
        // 0x49a565
        self.ui.load_files();
        let later = forced.map(|now| std::mem::replace(&mut self.host.state_mut().forced, now));
        self.force_results();
        self.host.state_mut().forced.extend(later.into_iter().flatten());
        self.read_input(taken).await?;
        self.rumble();
        let elapsed = self.since_mix();
        self.sound.mix(elapsed);
        self.update_flow().await?;
        let paused = self.live.as_ref().is_some_and(|l| l.world.session.paused != 0);
        if paused && self.flow.stage == Stage::Page && self.page == Page::Wanted {
            // a page of the pause menu has closed and taken its keys with it (0x477b80): until the next one opens, in the next pass, those
            // of the race are there again, and a pedal that is up by now is let go
            self.set_race_keys();
        }
        if !self.quit && !self.skip {
            // 0x49a5ba
            self.update_online();
        }
        if let Some(live) = self.live.as_mut().filter(|_| self.flow.show == Show::RaceAndPage) {
            live.world.session.overlay_ready = 1;
        }
        self.note_status();
        if self.quit {
            return Ok(());
        }
        if self.skip {
            // 0x40b010 and 0x4f9140 at 0x49a645
            self.pacing.restart(self.host.now());
            self.set_tick(self.pacing.frame_dt);
            return Ok(());
        }
        match row {
            Some(row) => self.race_pass(row).await?,
            None => self.own_pass().await,
        }
        Ok(())
    }

    /// A race is loaded and its time runs: the plugin takes over the pacing (P:93c0).
    fn runs(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.world.clock.time_scale == 1.0)
    }

    /// The plugin's part at the start of a pass (P:bad0): while a race runs, pictures until the next tick is due. So the input that the tick gets is
    /// read right before it. The result is the row of the tick, or `None` when the exe's own loop has this pass, also if the race goes on in it.
    async fn race_pictures(&mut self) -> Option<i32> {
        if !self.runs() || self.skip {
            self.pacing.end_ticks();
            return None;
        }
        if self.pacing.begin_ticks(self.host.now()) {
            while !self.pacing.is_due(self.host.now()) {
                let (part, wait) = self.pacing.between(self.host.now());
                self.draw((part, wait)).await;
            }
        } else {
            (self.unseen, self.unseen_frames, self.new_step) = (0.0, 0.0, false);
        }
        Some(self.pacing.begin_tick(self.host.now()))
    }

    /// The rest of such a pass: the tick, or a picture without one when the race was stopped by the input just now.
    async fn race_pass(&mut self, row: i32) -> Result<(), String> {
        let ticked = self.runs();
        if self.live.is_none() {
            // the race was taken down in this pass; the plugin leaves out the picture of the menu
            self.idle(self.pacing.tick_dt(row as usize));
        } else if ticked {
            self.tick(row);
        } else {
            // the plugin leaves out the picture; the next pass makes one
            self.set_tick(0.0);
            let mut unseen = self.scenes(0.0, None);
            // the page that has opened goes on by the time of the tick before
            let page = matches!(self.flow.show, Show::Page | Show::RaceAndPage);
            let dt = if page { self.pacing.frame_dt } else { 0.0 };
            self.overlay(dt, &mut unseen);
            self.stand(row as usize);
        }
        self.race_sounds(ticked);
        self.pacing.end_tick(self.host.now(), self.replayed_row());
        self.unseen_frames += self.pacing.frame_dt;
        if self.demo_is_over() {
            self.end_demo().await?;
        }
        Ok(())
    }

    /// A pass of the exe's own loop: menus, a race that stands still, and the first tick after a pause.
    async fn own_pass(&mut self) {
        let mut tick = None;
        if self.live.is_none() {
            let (_, dt) = self.pacing.menu_tick();
            if self.standing {
                self.set_tick(0.0);
            } else {
                self.idle(dt);
            }
            self.new_step = false;
        } else {
            // 0x49a6a0 draws before it ticks; the picture has the time of the tick already
            tick = self.runs().then(|| self.pacing.menu_tick().0 as i32);
            let world = self.live.as_ref().map(|l| &l.world);
            let dt = tick.zip(world).map_or(0.0, |(row, w)| replay::coming_tick(w, row));
            self.set_tick(dt);
            (self.unseen, self.new_step) = (dt, tick.is_some());
            if let Some(live) = &mut self.live {
                live.draw.animation_dt = dt;
            }
        }
        // pages go on by the real time, the HUD of a race by that of the race: not at all while it stands still (a countdown without the focus)
        let page = matches!(self.flow.show, Show::Page | Show::RaceAndPage);
        let dt = if page { self.pacing.frame_dt } else { self.unseen };
        let mut picture = self.scenes(self.unseen, None);
        if let Some(row) = tick {
            // the HUD comes after the tick, over the race of before
            self.tick(row);
        }
        self.overlay(dt, &mut picture);
        if tick.is_none() {
            self.stand(self.pacing.menu_tick().0);
        }
        self.show(picture).await;
        self.race_sounds(tick.is_some());
        let length = self.pacing.end_of_pass(self.host.now(), self.replayed_row());
        while let Some(until) = self.pacing.sleep(self.host.now(), length) {
            self.wait_until(until).await;
        }
        self.pacing.measure(self.host.now());
    }

    /// The recorded row of the tick of this pass (0x592c14), 0 without a replay: a pass lasts as long as that at least (0x4f926b, P:b91b).
    fn replayed_row(&self) -> i32 {
        self.live.as_ref().map_or(0, |l| match l.world.clock.replay_mode {
            replay::mode::PLAYING => l.world.clock.replay_rate_index,
            _ => 0,
        })
    }

    /// 0x49a6a0 without a race.
    fn idle(&mut self, dt: f32) {
        self.set_tick(dt);
        self.game_time = (fr3_base::r(self.game_time) + dt).s();
        effects::idle(&mut self.effects, &mut self.generators.particles, dt);
    }

    /// The end of a pass in which the loaded race stands still.
    fn stand(&mut self, row: usize) {
        if let Some(live) = &mut self.live {
            // 0x4f9210
            live.world.clock.replay_rate_index = 0;
            fr3_sim::tick::standing_pass(&mut live.world, row);
            live.draw.views = fr3_sim::camera::views(&live.world);
        }
    }

    fn set_tick(&mut self, dt: f32) {
        self.tick_dt = dt;
        if let Some(live) = &mut self.live {
            live.world.clock.set_tick(dt);
        }
    }

    /// P:8590 and 0x5257e0: a picture between two ticks, with the menus' own pass in it (0x47c5c0). The race and its HUD go on by the ticks since the last
    /// picture, a page over it by the time that was planned for them. `between`: the part of the way from tick to tick at which the race is seen.
    async fn draw(&mut self, between: (f32, u32)) {
        let page = matches!(self.flow.show, Show::Page | Show::RaceAndPage);
        let dt = if page { self.unseen_frames } else { self.unseen };
        let mut picture = self.scenes(self.unseen, Some(between));
        let tick_dt = std::mem::replace(&mut self.tick_dt, self.unseen);
        self.overlay(dt, &mut picture);
        self.tick_dt = tick_dt;
        self.show_between(picture).await;
    }

    /// The race of a picture (0x5257e0 with 1).
    fn scenes(&mut self, dt: f32, between: Option<(f32, u32)>) -> Picture {
        let mut picture = Picture::default();
        let list = &mut picture.list;
        let scenes = self.flow.show != Show::Page;
        // only a race clears the window (0x5257e0): in the pass in which RESTART has taken it down the menu comes over its last picture
        picture.over_last = !scenes || self.live.is_none();
        // the time of a race that stands still does not go on, whatever page is over it
        let seen_dt = if between.is_some() || self.new_step { dt } else { 0.0 };
        if let Some(live) = self.live.as_mut().filter(|_| scenes) {
            let mut race = live.picture(between, &mut self.camera, seen_dt);
            if self.flow.kind == flow::kind::OPTIONS {
                // 0x4dd740 and 0x4dd860 ask for the kind of game, and that of the options is another one: no names over the cars of a network race
                // behind them, and in split screen no sign over the car of the other player
                for car in &mut race.cars {
                    car.name = None;
                    car.marker.take_if(|m| m.player_icon);
                }
            }
            picture.race = Some(race);
            picture.new_step = self.new_step;
            for view in 0..live.draw.views.len() as u8 {
                list.push(Layer::Raw, Prim::Scene(view));
            }
        }
        picture
    }

    /// The page or the HUD over it (0x5257e0 with 2).
    fn overlay(&mut self, dt: f32, picture: &mut Picture) {
        let list = &mut picture.list;
        if matches!(self.flow.show, Show::Page | Show::RaceAndPage) {
            self.page_pass(dt, list);
        } else {
            self.draw_hud(dt, list);
            let window = self.host.state().window;
            self.ui.draw_safe_area(window, list);
        }
        (self.unseen, self.unseen_frames, self.new_step) = (0.0, 0.0, false);
    }

    /// The open page: animations, handlers, picture.
    fn page_pass(&mut self, dt: f32, list: &mut DrawList) {
        if matches!(self.ui.module(), Some(Module::LoadingRace | Module::LoadingAttractMode)) {
            return list.push(Layer::Raw, films::empty_page(self.host.state().window));
        }
        let mut sounds = Vec::new();
        let outcome = self.with_page(dt, |ui, cx| {
            let outcome = ui.frame(cx, &mut sounds);
            ui.draw(cx, list);
            outcome
        });
        self.hear(&sounds);
        if outcome != Outcome::Open {
            self.page = Page::Ended(outcome);
        }
    }

    /// Gives a page what it can see and change.
    fn with_page<T>(&mut self, dt: f32, f: impl FnOnce(&mut Ui, &mut Context) -> T) -> T {
        let view = self.view();
        let window = self.host.state().window;
        let mut cx = Context {
            career: &mut self.career,
            world: self.live.as_ref().map(|l| &l.world),
            flow: &view,
            input: &mut self.input,
            window,
            dt,
        };
        let result = f(&mut self.ui, &mut cx);
        self.do_network_actions();
        result
    }

    fn view(&self) -> FlowView {
        let f = &self.flow;
        FlowView {
            flow: f.kind,
            single_type: f.single,
            race: if self.live.is_some() { &f.race } else { &f.pending }.clone(),
            controls_player: f.controls_player,
            replay_valid: self.recording.is_some(),
            cars: f.cars,
            network_class: self.online.class(),
            reward: f.rewards[0],
            other_reward: f.rewards[1],
            network: self.online.places(self.live.as_ref().map(|l| &l.world)),
            online: self.online.view(),
            from_back: f.moved == Move::Back,
            current: fr3_career::rewards::Current {
                single_type: f.single,
                ..f.choice
            },
            tick_dt: Some(self.tick_dt),
        }
    }

    /// Input of a pass and what it does (0x477ec0).
    async fn read_input(&mut self, taken: Option<Taken>) -> Result<(), String> {
        let mut taken = taken.unwrap_or_else(|| self.host.take_input());
        taken.devices.race = self.live.is_some();
        taken.devices.now_ms = (self.host.now() * 1000.0) as u64 as u32;
        // FR3AddOns comes at the start of the exe's function (P:c880): the free camera, with the keys that the last pass has left, then the focus
        let keys = *self.input.keys();
        self.free_camera(&keys, taken.mouse);
        self.sound.set_focus(taken.devices.focused);
        self.follow_focus(taken.devices.focused).await?;
        let profile = self.career.profile().filter(|_| !self.demo.runs());
        let events = self.input.poll(&taken.devices, profile, self.pacing.frame_dt);
        self.give(&events, &taken.raw);
        if events.iter().any(|e| e.action == Action::EndDemo) && self.demo.runs() {
            self.end_demo().await?;
        }
        Ok(())
    }

    /// Gives the events to the page or the race.
    fn give(&mut self, events: &[InputEvent], raw: &[RawInput]) {
        if self.page_is_open() {
            let outcome = self.with_page(self.pacing.frame_dt, |ui, cx| {
                ui.input(events, raw, cx);
                ui.outcome()
            });
            let sounds = self.ui.take_sounds();
            self.hear(&sounds);
            if outcome != Outcome::Open {
                self.page = Page::Ended(outcome);
            }
            self.remember_liveries();
            return;
        }
        for e in events {
            let pressed = e.phase == Phase::Pressed;
            match e.action {
                Action::Pause if pressed => self.pause(usize::from(e.player), session::pause),
                Action::SkipIntro if pressed => {
                    if let Some(live) = &mut self.live {
                        session::skip_intro(&mut live.world);
                    }
                }
                Action::DebugBorder if pressed => self.ui.toggle_safe_area(),
                _ => {
                    if let Some(live) = &mut self.live {
                        controls::apply(&mut live.world, e);
                    }
                }
            }
        }
        self.take_output();
    }

    /// A page takes the input: it is open or has just ended.
    fn page_is_open(&self) -> bool {
        self.flow.stage == Stage::Page && self.page != Page::Wanted && !self.demo.runs()
    }

    /// Vibration and wheel force (0x497ed0).
    fn rumble(&mut self) {
        let mut feedback = None;
        let mut events = Vec::new();
        if let Some(live) = &mut self.live {
            let w = &mut live.world;
            let running = w.flow.race_state == race_state::RACING && w.session.paused == 0;
            if running {
                tyres::surface_rumble(w);
            }
            events = std::mem::take(&mut w.output.rumble);
            let own = |p: usize| {
                let car = w.session.players[p];
                car.is_some_and(|c| w.cars[c.i()].control == fr3_sim::world::car::control::PLAYER_ACTIVE)
                    && !w.session.feedback_off[p]
            };
            let counting = w.session.flags & 1 != 0;
            feedback = Some(fr3_input::RaceFeedback {
                running,
                humans: w.flow.race.humans.max(0) as usize,
                on: counting && w.flow.race_state != race_state::OVER && w.session.paused == 0,
                own: [own(0), own(1)],
            });
        }
        let profile = self.career.profile();
        self.input.feedback(&events, feedback, profile, self.pacing.frame_dt);
        self.host.state_mut().motors = self.input.outputs().collect();
    }

    /// Plays sounds of input, pages and race.
    fn hear(&mut self, events: &[SoundEvent]) {
        if !events.is_empty() {
            let playing = |l: &Live| l.world.clock.replay_mode == replay::mode::PLAYING;
            let replay = self.live.as_ref().is_some_and(playing);
            self.sound.events(events, replay);
        }
    }

    /// The real time since the last step of the mixer, which the announcer lives by.
    fn since_mix(&mut self) -> f32 {
        let now = self.host.now();
        (now - std::mem::replace(&mut self.mixed, now)) as f32
    }

    /// Hands the calls of the pass to a device elsewhere.
    fn flush(&mut self) {
        if let Some(remote) = &mut self.remote {
            let message = self.sound.take_message();
            if !message.is_empty() {
                remote.send(&message);
            }
            self.sound.receive_ended(&remote.ended());
        }
    }

    async fn show(&mut self, mut picture: Picture) {
        picture.at_once = self.pacing.ticks();
        self.show_between(picture).await;
    }

    /// A picture that waits for the display in any pass.
    async fn show_between(&mut self, picture: Picture) {
        self.flush();
        let waits = !picture.at_once;
        self.host.present(picture).await;
        if waits {
            self.pacing.picture_shown(self.host.now());
        }
    }

    async fn wait_until(&mut self, time: f64) {
        self.flush();
        self.host.wait_until(time).await;
    }

    /// The volumes of the profile in use.
    fn volumes(&self) -> Option<Volumes> {
        self.career.profile().map(|p| Volumes {
            race_music: p.volumes[2],
            menu_music: p.volumes[3],
            effects: p.volumes[4],
            speech: p.volumes[5],
        })
    }

    /// Makes the bindings of a context the active ones.
    fn set_keys(&mut self, keys: Keys) {
        self.input.set_context(keys, self.career.profile());
    }

    fn note_status(&mut self) {
        let f = &self.flow;
        let mut status = Status {
            stage: f.stage as i32,
            module: f.module.map_or(0, |m| m as i32),
            depth: f.depth(),
            race_state: race_state::FRONT_END,
            kind: f.kind,
            single: f.single,
            show: f.show as i32,
            race: self.live.is_some(),
            scale: 1.0,
            demo: self.demo.runs(),
            game_time: self.game_time,
            frame_dt: self.pacing.frame_dt,
            rng: self.career.rng.0,
            profile: self.career.current,
            passes: self.passes,
            session: self.online.game.state().map_or(0, |s| s as i32),
            members: self.online.members(self.live.as_ref().map(|l| &l.world)),
            ..Status::default()
        };
        if let Some(live) = &self.live {
            let w = &live.world;
            status.race_state = w.flow.race_state;
            status.paused = w.session.paused != 0;
            status.scale = w.clock.time_scale;
            status.replay = w.clock.replay_mode;
            status.track.clone_from(&w.flow.race.track);
            (status.mode, status.laps, status.level) = (w.flow.race.mode, w.flow.race.laps, w.session.level);
            (status.game_time, status.ticks, status.row) = (w.clock.game_time, w.ticks as u32, w.clock.rate_index);
            status.rng = w.rng.game.0;
            status.cars = (w.flow.race.participants.iter())
                .map(|p| {
                    let car = &w.cars[p.grid_index as usize];
                    CarStatus {
                        grid: p.grid_index,
                        name: p.car_name.clone(),
                        livery: p.livery,
                        player: p.player,
                        control: car.control,
                        progress: car.progress,
                        lap: car.lap.into(),
                        position: car.place.into(),
                        speed: car.speed,
                        place: [car.matrix.pos.x, car.matrix.pos.y, car.matrix.pos.z],
                        opacity: car.network_opacity[0],
                        solid: w.body(CarId::new(p.grid_index as usize)).active != 0,
                        rpm: car.rpm,
                    }
                })
                .collect();
        }
        self.host.state_mut().status = status;
    }
}
