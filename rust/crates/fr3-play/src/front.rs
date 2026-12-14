//! The game around the race: the menu, loading a race (fetching its track's and car's packs first in the browser),
//! the race itself with its sound, and back to the menu at the results or on Escape. The same code runs natively and
//! in the browser; `app` hands it keys and frames and fetches the packs it asks for.

use std::collections::BTreeSet;

use fr3_audio::MenuSound;
use fr3_render::{Fog, OverlayQuad, RenderTarget, Renderer, SceneView};
use fr3_vfs::Vfs;
use web_time::{Duration, Instant};
use winit::keyboard::KeyCode;

use crate::assets::MemVfs;
use crate::audio::GameAudio;
use crate::game::{FrameTimes, Game, Library, RaceLoad, has_livery_variants};
use crate::hud::RESULTS_AFTER;
use crate::menu::{Menu, MenuAction, available_cars, available_tracks};
use crate::session::{RaceSetup, display_name};
use crate::turntable::Turntable;
use crate::ui::FrontEnd;
use crate::ui::menu::{Command, State};

/// The front end's pack, beside `base.pak` (see `pack::write_ui_packs`).
pub const UI_PACK: &str = "ui.pak";
/// The title screen's big background, fetched with `ui.pak` when the page opens on the menus. The other screens'
/// backgrounds each have a pack of their own (`ui <KEY> <file>` lines in the manifest), fetched once the title is up
/// or when a screen needs one.
pub const UI_TITLE_PACK: &str = "ui-title.pak";
/// The list of packs a pack set's base pack carries: lines of `track <ID> <file>` and `car <ID> <file>`, `-` for
/// what the base pack already holds, `late <NAME> <file>` for packs no race waits for (the impact and boost
/// sounds), which the browser fetches once a race has started, and `ui <KEY> <file>` for the pack holding the menu
/// graphic registered as KEY (the big backgrounds).
pub const MANIFEST: &str = "PACKS.TXT";

/// A pack set's packs: which file holds each track and car.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub tracks: Vec<(String, Option<String>)>,
    pub cars: Vec<(String, Option<String>)>,
    pub late: Vec<(String, Option<String>)>,
    pub ui: Vec<(String, Option<String>)>,
}

impl Manifest {
    pub fn parse(text: &str) -> Manifest {
        let mut manifest = Manifest::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let (Some(kind), Some(id), Some(file)) = (words.next(), words.next(), words.next()) else {
                continue;
            };
            let entry = (id.to_uppercase(), (file != "-").then(|| file.to_owned()));
            match kind {
                "track" => manifest.tracks.push(entry),
                "car" => manifest.cars.push(entry),
                "late" => manifest.late.push(entry),
                "ui" => manifest.ui.push(entry),
                _ => {}
            }
        }
        manifest
    }

    pub fn write(&self) -> String {
        let mut out = String::new();
        for (kind, list) in [
            ("track", &self.tracks),
            ("car", &self.cars),
            ("late", &self.late),
            ("ui", &self.ui),
        ] {
            for (id, file) in list {
                out.push_str(&format!("{kind} {id} {}\n", file.as_deref().unwrap_or("-")));
            }
        }
        out
    }

    fn pack_of<'m>(list: &'m [(String, Option<String>)], id: &str) -> Option<&'m str> {
        list.iter()
            .find(|(i, _)| i.eq_ignore_ascii_case(id))
            .and_then(|(_, file)| file.as_deref())
    }
}

/// The cars a race's AI field is picked from: the menus' cars, and from a pack set the sweep lineup's too (its base
/// pack holds them).
fn field_pool(files: &Files, cars: &[String]) -> Vec<String> {
    match files {
        Files::Packs { .. } => crate::field::pack_set_pool(cars),
        Files::Whole(_) => cars.to_vec(),
    }
}

/// The game files: a directory (everything there), or a pack set whose packs load as races need them.
pub enum Files {
    Whole(Box<dyn Vfs>),
    Packs {
        vfs: MemVfs,
        manifest: Manifest,
        loaded: BTreeSet<String>,
        /// Natively, the directory the packs are in (read at once); in the browser they are fetched.
        #[cfg(not(target_arch = "wasm32"))]
        dir: std::path::PathBuf,
    },
}

impl Files {
    pub fn vfs(&self) -> &dyn Vfs {
        match self {
            Files::Whole(vfs) => vfs.as_ref(),
            Files::Packs { vfs, .. } => vfs,
        }
    }

    /// The packs a race needs that are not loaded yet: its track's, the player's car's and the AI cars' (an empty
    /// field races the sweep lineup, which the base pack holds).
    pub fn missing_packs(&self, setup: &RaceSetup) -> Vec<String> {
        let Files::Packs { manifest, loaded, .. } = self else {
            return Vec::new();
        };
        let mut out: Vec<String> = Vec::new();
        let cars = std::iter::once(&setup.car).chain(&setup.opponents);
        let packs = std::iter::once(Manifest::pack_of(&manifest.tracks, &setup.track))
            .chain(cars.map(|car| Manifest::pack_of(&manifest.cars, car)));
        for file in packs.flatten() {
            if !loaded.contains(file) && !out.iter().any(|f| f == file) {
                out.push(file.to_owned());
            }
        }
        out
    }

    /// The packs holding the menu graphics registered as `keys` that are not loaded yet.
    pub fn missing_ui_packs<'k>(&self, keys: impl IntoIterator<Item = &'k str>) -> Vec<String> {
        let Files::Packs { manifest, loaded, .. } = self else {
            return Vec::new();
        };
        let mut out: Vec<String> = Vec::new();
        for key in keys {
            if let Some(file) = Manifest::pack_of(&manifest.ui, key)
                && !loaded.contains(file)
                && !out.iter().any(|f| f == file)
            {
                out.push(file.to_owned());
            }
        }
        out
    }

    /// Every menu graphic pack not loaded yet.
    pub fn all_missing_ui_packs(&self) -> Vec<String> {
        let Files::Packs { manifest, .. } = self else {
            return Vec::new();
        };
        self.missing_ui_packs(manifest.ui.iter().map(|(key, _)| key.as_str()))
    }

    /// The pack holding a car's model, when it is not loaded yet.
    pub fn missing_car_pack(&self, car: &str) -> Option<String> {
        let Files::Packs { manifest, loaded, .. } = self else {
            return None;
        };
        Manifest::pack_of(&manifest.cars, car)
            .filter(|file| !loaded.contains(*file))
            .map(str::to_owned)
    }

    /// Takes the big menu backgrounds (`uibig/...`) out of the packs' files, for the front end to keep.
    pub fn take_large(&mut self) -> Vec<(String, Vec<u8>)> {
        let Files::Packs { vfs, .. } = self else {
            return Vec::new();
        };
        vfs.list(crate::ui::assets::LARGE_PREFIX)
            .into_iter()
            .filter_map(|path| Some((path.clone(), vfs.remove(&path)?)))
            .collect()
    }

    /// The late packs not loaded yet.
    pub fn late_packs(&self) -> Vec<String> {
        let Files::Packs { manifest, loaded, .. } = self else {
            return Vec::new();
        };
        manifest
            .late
            .iter()
            .filter_map(|(_, file)| file.clone())
            .filter(|file| !loaded.contains(file))
            .collect()
    }

    pub fn add_pack(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        if let Files::Packs { vfs, loaded, .. } = self {
            vfs.merge(MemVfs::from_pack(bytes).map_err(|e| format!("{name}: {e}"))?);
            loaded.insert(name.to_owned());
        }
        Ok(())
    }

    /// Natively, loads the packs a race needs, and the late ones (for runs that skip the front end).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn prepare(&mut self, setup: &RaceSetup) -> Result<(), String> {
        let mut missing = self.missing_packs(setup);
        missing.extend(self.late_packs());
        self.read_packs(&missing)
    }

    /// Natively, reads the packs from their directory.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_packs(&mut self, names: &[String]) -> Result<(), String> {
        for name in names {
            let path = match self {
                Files::Packs { dir, .. } => dir.join(name),
                Files::Whole(_) => return Ok(()),
            };
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            self.add_pack(name, &bytes)?;
        }
        Ok(())
    }
}

/// Where the front end is.
pub enum Screen {
    Menu,
    /// Drawing "LOADING" for a frame, then loading.
    Loading(RaceSetup, u32),
    /// Waiting for packs from the network (browser).
    Fetching(RaceSetup),
    /// Loading the race a few steps a frame.
    Building(Box<RaceLoad>),
    Race,
}

/// How long a frame may spend loading a race before it draws the loading screen again: steps run until it is spent,
/// so a step that costs less than a frame's worth shares one.
const LOAD_BUDGET: Duration = Duration::from_millis(20);

/// What the front end asks the app to do.
#[derive(Debug, PartialEq)]
pub enum Request {
    None,
    Quit,
    /// Fetch these packs, then hand them to [`Front::packs_arrived`].
    Fetch(Vec<String>),
    /// Fetch these packs without holding anything up, then hand them to [`Front::late_packs_arrived`].
    FetchLate(Vec<String>),
    /// Fetch these packs for the menus (backgrounds, the turntable's car), then hand them to
    /// [`Front::menu_packs_arrived`].
    FetchMenu(Vec<String>),
}

pub struct Front {
    pub files: Files,
    pub library: Library,
    pub menu: Menu,
    pub game: Option<Game>,
    pub audio: GameAudio,
    pub screen: Screen,
    pub frame_times: FrameTimes,
    pub show_fps: bool,
    /// The car autopilot setting the races start with (unattended runs).
    pub autopilot: bool,
    /// Whether the late packs have been asked for (browser).
    late_requested: bool,
    /// The loading screen last drawn (its race and the window's size), which stays up until something changes.
    loading_drawn: Option<(RaceSetup, u32, u32)>,
    /// The game's own front end (its `.UI` screens), when the game files have it; else the simple [`Menu`].
    pub ui: Option<Box<FrontEnd>>,
    /// CAR.UI's spinning car.
    pub turntable: Turntable,
    /// Menu packs asked for and not in yet (browser).
    menu_pending: BTreeSet<String>,
    /// Whether a menu has been drawn, so the other screens' backgrounds may be fetched (browser).
    menu_drawn: bool,
    /// Whether they have been asked for.
    menu_prefetched: bool,
}

impl Front {
    /// Keep the cup between rounds in `store` (see [`crate::cup_progress`]), and resume the one it holds on CMPSL.
    /// Without the front end (the simple menu) there are no cups to keep.
    pub fn set_cup_store(&mut self, store: Option<Box<dyn crate::cup_progress::CupStore>>) {
        if let (Some(ui), Some(store)) = (self.ui.as_mut(), store) {
            ui.menu.set_cup_store(store);
        }
    }

    /// The menu over `files`, or straight into `race` when one is given; `field` picks that race's AI as the menus'
    /// ROPT.UI FIELD would (`opponent_count` of them), where `None` races the sweep lineup. A `cup` races that COMP.DAT
    /// cup round instead ([`crate::cup::cup_round_setup`]), or fails with why it cannot.
    pub fn new(
        files: Files,
        renderer: &mut Renderer,
        audio: GameAudio,
        mut initial: RaceSetup,
        race: bool,
        field: Option<crate::ui::menu::FieldType>,
        cup: Option<&crate::cup::CupLaunch>,
    ) -> Result<Front, String> {
        let race = race || cup.is_some();
        let library = Library::load(files.vfs(), renderer)?;
        let (tracks, cars) = match &files {
            Files::Packs { manifest, .. } if !manifest.tracks.is_empty() => (
                manifest.tracks.iter().map(|(id, _)| id.clone()).collect(),
                manifest.cars.iter().map(|(id, _)| id.clone()).collect(),
            ),
            _ => (
                available_tracks(files.vfs(), &library.tables),
                available_cars(files.vfs(), &library.tables),
            ),
        };
        if let Some(launch) = cup {
            let text = crate::session::read_text(files.vfs(), crate::cup::COMP_DAT)?;
            let competitions =
                fr3_formats::databases::parse_competitions(&text).map_err(|e| format!("COMP.DAT: {e}"))?;
            let definitions = crate::cup::cup_definitions(&competitions);
            let pool = field_pool(&files, &cars);
            initial =
                crate::cup::cup_round_setup(&definitions, launch, &library.tables, &cars, &pool, &tracks, &initial)?;
        } else if let Some(field) = field
            && initial.opponents.is_empty()
        {
            let request = crate::field::FieldRequest {
                mode: initial.mode,
                opponents: initial.opponent_count.min(crate::field::MAX_FIELD) as u32,
                field,
                preset: &[],
                fixed: false,
            };
            let pool = field_pool(&files, &cars);
            initial.opponents = crate::field::menu_field(&library.tables, &pool, &initial.car, request);
            initial.opponent_count = initial.opponents.len();
        }
        let ui = match FrontEnd::new(files.vfs(), &library.tables, &cars, &tracks, &initial.track) {
            Ok(mut ui) => {
                // CMPSL's cups lock as their rounds would: a pack set's rivals may also be the sweep lineup's cars.
                let definitions: Vec<_> = ui.menu.cups().iter().map(|c| c.definition.clone()).collect();
                let pool = field_pool(&files, &cars);
                ui.menu
                    .set_cups(crate::ui::menu_cups(&definitions, &cars, &pool, &tracks));
                if race {
                    let field = field.unwrap_or(crate::ui::menu::FieldType::Mix);
                    ui.menu.external_launch(&ui.assets, &initial, field);
                }
                Some(Box::new(ui))
            }
            Err(error) => {
                log::warn!("front end: {error}; using the simple menu");
                None
            }
        };
        let menu = Menu::new(tracks, cars, &initial);
        let autopilot = initial.autopilot;
        let mut files = files;
        // The front end keeps the big backgrounds it read; the packs' copies go.
        files.take_large();
        Ok(Front {
            ui,
            turntable: Turntable::default(),
            menu_pending: BTreeSet::new(),
            menu_drawn: false,
            menu_prefetched: false,
            files,
            library,
            menu,
            game: None,
            audio,
            screen: if race {
                Screen::Loading(initial, 0)
            } else {
                Screen::Menu
            },
            frame_times: FrameTimes::default(),
            show_fps: false,
            autopilot,
            late_requested: false,
            loading_drawn: None,
        })
    }

    pub fn screen_name(&self) -> &'static str {
        match self.screen {
            Screen::Menu => "menu",
            Screen::Loading(..) | Screen::Fetching(_) | Screen::Building(_) => "loading",
            Screen::Race => "race",
        }
    }

    /// The screen's name, with the front end's state (`menu-main_menu`, `race-results`...).
    pub fn state_name(&self) -> String {
        match &self.ui {
            Some(ui) => format!("{}-{:?}", self.screen_name(), ui.state()),
            None => self.screen_name().to_owned(),
        }
    }

    fn results_showing(&self) -> bool {
        self.game
            .as_ref()
            .is_some_and(|g| g.finished() && g.session.race.phase_elapsed() >= RESULTS_AFTER)
    }

    fn back_to_menu(&mut self) {
        self.game = None;
        self.screen = Screen::Menu;
        self.audio.silence();
    }

    pub fn key(&mut self, key: KeyCode, down: bool) -> Request {
        if down {
            self.audio.resume();
            match key {
                KeyCode::KeyM => {
                    self.audio.set_muted(!self.audio.muted());
                    return Request::None;
                }
                KeyCode::KeyF => self.show_fps = !self.show_fps,
                _ => {}
            }
        }
        if let Some(ui) = &mut self.ui {
            match self.screen {
                Screen::Menu if down => ui.key(key),
                Screen::Race if ui.state() == State::InGame => {
                    if down && matches!(key, KeyCode::Escape | KeyCode::KeyP) {
                        ui.key(key);
                    } else if let Some(game) = &mut self.game {
                        game.key(key, down);
                    }
                }
                Screen::Race if down => ui.key(key),
                // A key let go over the pause menu still reaches the race, so it is not held when the race resumes.
                Screen::Race => {
                    if let Some(game) = &mut self.game {
                        game.key(key, false);
                    }
                }
                _ => {}
            }
            return Request::None;
        }
        match self.screen {
            Screen::Menu if down => match self.menu.key(key) {
                MenuAction::None => {}
                MenuAction::Moved => self.audio.menu(MenuSound::Navigate),
                MenuAction::Start(mut setup) => {
                    self.audio.menu(MenuSound::Confirm);
                    setup.autopilot = self.autopilot;
                    self.menu.message = None;
                    self.screen = Screen::Loading(setup, 0);
                }
                MenuAction::Quit => return Request::Quit,
            },
            Screen::Race => {
                let back = down
                    && (key == KeyCode::Escape
                        || (self.results_showing() && matches!(key, KeyCode::Enter | KeyCode::NumpadEnter)));
                if back {
                    self.audio.menu(MenuSound::Back);
                    self.back_to_menu();
                } else if let Some(game) = &mut self.game {
                    game.key(key, down);
                }
            }
            _ => {}
        }
        Request::None
    }

    /// A click at a point in normalized window coordinates (the front end's buttons).
    pub fn click(&mut self, x: f64, y: f64) {
        self.audio.resume();
        if let Some(ui) = &mut self.ui
            && matches!(self.screen, Screen::Menu | Screen::Race)
            && ui.state() != State::InGame
        {
            ui.click(x, y);
        }
    }

    /// The pointer moved to a point in normalized window coordinates.
    pub fn pointer(&mut self, x: f64, y: f64) {
        if let Some(ui) = &mut self.ui {
            ui.pointer(x, y);
        }
    }

    /// Runs the front end's frame and does what it asks.
    fn update_ui(&mut self, elapsed: f64) -> Request {
        let Some(ui) = &mut self.ui else { return Request::None };
        // The menus run while no race loads (a launch waits for its race).
        if !matches!(self.screen, Screen::Menu | Screen::Race) {
            return Request::None;
        }
        let was_in_game = ui.state() == State::InGame;
        let commands = ui.update(elapsed.min(0.1));
        let autopilot = self.autopilot;
        let mut request = Request::None;
        for command in commands {
            match command {
                Command::Sound(sound) => self.audio.menu(sound),
                Command::Settings(settings) => {
                    // `applySettings`: ENGINE / EFFECTS drives both the engine and the effects buses.
                    self.audio
                        .set_volume(fr3_audio::AudioBus::Engine, settings.engine_volume);
                    self.audio.set_volume(fr3_audio::AudioBus::Sfx, settings.engine_volume);
                    self.library.hud.kph = settings.kph;
                    if let Some(game) = &mut self.game {
                        game.session.racers[0].step.physics.setup.automatic = settings.automatic;
                    }
                }
                Command::Launch(launch) | Command::Restart(launch) => {
                    self.game = None;
                    self.audio.silence();
                    let pool = field_pool(&self.files, &self.menu.cars);
                    let cups: Vec<_> = ui.menu.cups().iter().map(|c| c.definition.clone()).collect();
                    let setup = crate::ui::launch_setup(
                        &launch,
                        autopilot,
                        &self.library.tables,
                        &cups,
                        &self.menu.cars,
                        &pool,
                        &self.menu.tracks,
                    );
                    match setup {
                        Ok(setup) => self.screen = Screen::Loading(setup, 0),
                        Err(error) => {
                            log::warn!("race: {error}");
                            self.menu.message = Some(error);
                            self.screen = Screen::Menu;
                            ui.menu.race_failed(&ui.assets);
                        }
                    }
                }
                Command::Resume => {}
                Command::QuitToMenu => {
                    self.game = None;
                    self.audio.silence();
                    self.screen = Screen::Menu;
                }
                Command::Quit => request = Request::Quit,
            }
        }
        let Some(ui) = &self.ui else { return request };
        if was_in_game && ui.state() != State::InGame {
            // Paused: the race and its sound stop until RESUME.
            self.audio.silence();
        }
        request
    }

    /// Hands a finished race's results to the front end once the finish banner has had its time.
    fn report_results(&mut self) {
        if !self.results_showing() {
            return;
        }
        let (Some(ui), Some(game)) = (&mut self.ui, &self.game) else {
            return;
        };
        if ui.state() != State::InGame {
            return;
        }
        let assets = &ui.assets;
        let tables = &self.library.tables;
        let name = |car: &str| {
            crate::ui::menu_lists(assets, tables, &[car.to_owned()], &[])
                .0
                .first()
                .map_or_else(|| display_name(car), |c| c.name.clone())
        };
        let eliminated = assets
            .lookup("TXT_INRACE_ELIMINATED")
            .unwrap_or("ELIMINATED")
            .to_owned();
        let (rows, player, timed) = crate::ui::race_results(&game.session, &name, &eliminated);
        let mode = game.session.setup.mode;
        ui.menu.finish_race(&ui.assets, rows, player, mode, timed);
        self.audio.silence();
    }

    pub fn focus_lost(&mut self) {
        if let Some(game) = &mut self.game {
            game.keys.clear();
        }
    }

    /// The packs a fetch brought; the race they were for loads next.
    pub fn packs_arrived(&mut self, packs: Result<Vec<(String, Vec<u8>)>, String>) {
        let Screen::Fetching(setup) = std::mem::replace(&mut self.screen, Screen::Menu) else {
            return;
        };
        let added = packs.and_then(|packs| {
            packs
                .iter()
                .try_for_each(|(name, bytes)| self.files.add_pack(name, bytes))
        });
        match added {
            Ok(()) => self.screen = Screen::Loading(setup, 1),
            Err(error) => {
                self.menu.message = Some(error);
                if let Some(ui) = &mut self.ui {
                    ui.menu.race_failed(&ui.assets);
                }
            }
        }
    }

    /// The late packs a fetch brought (the impact and boost sounds): the audio picks them up at once.
    pub fn late_packs_arrived(&mut self, packs: Result<Vec<(String, Vec<u8>)>, String>) {
        let added = packs.and_then(|packs| {
            packs
                .iter()
                .try_for_each(|(name, bytes)| self.files.add_pack(name, bytes))
        });
        match added {
            Ok(()) => self.audio.load_shared(self.files.vfs()),
            Err(error) => log::warn!("late packs: {error}"),
        }
    }

    /// The packs the menus brought (backgrounds, the turntable's car): the screens and the turntable use them from
    /// the next frame.
    /// Packs that fail are not asked for again.
    pub fn menu_packs_arrived(&mut self, packs: Result<Vec<(String, Vec<u8>)>, String>) {
        let added = packs.and_then(|packs| {
            packs
                .iter()
                .try_for_each(|(name, bytes)| self.files.add_pack(name, bytes))
        });
        if let Err(error) = added {
            log::warn!("menu packs: {error}");
        }
        let large = self.files.take_large();
        if let Some(ui) = &mut self.ui
            && !large.is_empty()
        {
            ui.add_large(large);
        }
    }

    /// Gets the menu packs `names`: natively read at once, in the browser asked for (once each).
    fn get_menu_packs(&mut self, names: Vec<String>) -> Request {
        let names: Vec<String> = names.into_iter().filter(|n| !self.menu_pending.contains(n)).collect();
        if names.is_empty() {
            return Request::None;
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.menu_pending.extend(names.iter().cloned());
            Request::FetchMenu(names)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let read = self.files.read_packs(&names);
            if let Err(error) = &read {
                log::warn!("menu packs: {error}");
                // Not asked for again.
                self.menu_pending.extend(names.iter().cloned());
            }
            self.menu_packs_arrived(Ok(Vec::new()));
            Request::None
        }
    }

    /// The packs the menus need now: the backgrounds of the screen on show (and any graphic it missed), then, in the
    /// browser once a menu has been drawn, every other screen's; and the turntable car's.
    fn menu_needs(&mut self, renderer: &mut Renderer, elapsed: f64) -> Request {
        let Some(ui) = &mut self.ui else { return Request::None };
        if !matches!(self.screen, Screen::Menu | Screen::Race) {
            return Request::None;
        }
        let mut keys = ui.screen_textures();
        keys.append(&mut ui.painter.missing);
        let mut packs = self.files.missing_ui_packs(keys.iter().map(String::as_str));
        if cfg!(target_arch = "wasm32") && self.menu_drawn && !self.menu_prefetched {
            self.menu_prefetched = true;
            for pack in self.files.all_missing_ui_packs() {
                if !packs.contains(&pack) {
                    packs.push(pack);
                }
            }
        }
        if let Some(pack) = self.turntable_needs(renderer, elapsed)
            && !packs.contains(&pack)
        {
            packs.push(pack);
        }
        self.get_menu_packs(packs)
    }

    /// Spins the turntable while the car page shows and loads its car, unless its pack has to come first (returned).
    fn turntable_needs(&mut self, renderer: &mut Renderer, elapsed: f64) -> Option<String> {
        let ui = self.ui.as_ref()?;
        if !matches!(self.screen, Screen::Menu) {
            return None;
        }
        let (car, livery) = ui.menu.turntable_car()?;
        let several_liveries = car.liveries.len() > 1;
        self.turntable.spin(elapsed.min(0.1));
        let wanted = (car.id.clone(), livery.cloned());
        if self.turntable.wanted.as_ref() == Some(&wanted) {
            return None;
        }
        let Ok(config) = fr3_formats::databases::resolve_car_config(&self.library.tables.vehicles, &wanted.0) else {
            self.turntable.wanted = Some(wanted);
            return None;
        };
        let folder = config.shape_folder.clone();
        if several_liveries
            && self.files.missing_car_pack(&wanted.0).is_none()
            && !has_livery_variants(self.files.vfs(), &folder)
            && let Some(ui) = &mut self.ui
        {
            // `dedupeCarLiveries`: liveries that all look the same are offered as one; the next frame shows it.
            ui.menu.single_livery(&ui.assets, &wanted.0);
            return None;
        }
        if let Some(model) = self.library.car_model(&folder, wanted.1.as_deref()) {
            self.turntable.model = Some(model);
            self.turntable.wanted = Some(wanted);
            return None;
        }
        if let Some(pack) = self.files.missing_car_pack(&wanted.0) {
            // Asked for (or being fetched): the car loads once it is in. A pack that failed is not asked for again.
            if self.menu_pending.contains(&pack) {
                return None;
            }
            return Some(pack);
        }
        match self
            .library
            .load_car_model(self.files.vfs(), renderer, &folder, wanted.1.as_deref())
        {
            Ok(model) => self.turntable.model = Some(model),
            Err(error) => log::warn!("turntable: {error}"),
        }
        self.turntable.wanted = Some(wanted);
        None
    }

    /// Advances the screen by `elapsed` seconds.
    pub fn update(&mut self, renderer: &mut Renderer, elapsed: f64, aspect: f64) -> Request {
        if elapsed > 0.0 {
            self.frame_times.push(elapsed);
        }
        if let Request::Quit = self.update_ui(elapsed) {
            return Request::Quit;
        }
        let menu_request = self.menu_needs(renderer, elapsed);
        match &mut self.screen {
            Screen::Menu | Screen::Fetching(_) => menu_request,
            Screen::Loading(_, frames) if *frames == 0 => {
                // Draw the loading screen once before the load blocks.
                *frames += 1;
                Request::None
            }
            Screen::Loading(setup, _) => {
                let setup = setup.clone();
                // Have the GPU compile what the race draws with now, after the loading screen is up: while the race's
                // packs download and its steps load, nothing is drawn (`needs_draw`), so the GPU's work there runs
                // alongside, rather than in the race's first frame.
                renderer.warm_up();
                #[allow(unused_mut, reason = "natively the late packs are read with the race's")]
                let mut missing = self.files.missing_packs(&setup);
                #[cfg(not(target_arch = "wasm32"))]
                missing.extend(self.files.late_packs());
                if !missing.is_empty() {
                    #[cfg(target_arch = "wasm32")]
                    {
                        self.screen = Screen::Fetching(setup);
                        return Request::Fetch(missing);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Err(error) = self.files.read_packs(&missing) {
                        self.menu.message = Some(error);
                        self.screen = Screen::Menu;
                        if let Some(ui) = &mut self.ui {
                            ui.menu.race_failed(&ui.assets);
                        }
                        return Request::None;
                    }
                }
                self.start_race(setup);
                Request::None
            }
            Screen::Building(load) => {
                // Load steps until this frame has spent its budget, then draw the loading screen again.
                let started = Instant::now();
                let loaded = loop {
                    match load.step(self.files.vfs(), renderer, &mut self.library) {
                        Ok(None) if started.elapsed() < LOAD_BUDGET => {}
                        Ok(None) => return Request::None,
                        result => break result,
                    }
                };
                match loaded {
                    Ok(game) => {
                        self.game = game;
                        self.screen = Screen::Race;
                        if let Some(ui) = &mut self.ui {
                            ui.menu.race_started(&ui.assets);
                        }
                    }
                    Err(error) => {
                        log::warn!("race: {error}");
                        self.menu.message = Some(error.to_uppercase());
                        self.screen = Screen::Menu;
                        if let Some(ui) = &mut self.ui {
                            ui.menu.race_failed(&ui.assets);
                        }
                        return Request::None;
                    }
                }
                // The race is on: now fetch what no race waits for.
                let late = self.files.late_packs();
                if !late.is_empty() && !self.late_requested {
                    self.late_requested = true;
                    return Request::FetchLate(late);
                }
                Request::None
            }
            Screen::Race => {
                let running = self.ui.as_ref().is_none_or(|ui| ui.state() == State::InGame);
                if running && let Some(game) = &mut self.game {
                    game.update(elapsed.min(0.1), aspect);
                    self.audio.race_frame(game);
                }
                self.report_results();
                menu_request
            }
        }
    }

    /// Starts loading the race: its car's sounds first (in the browser they decode in a worker while the race
    /// loads here), then the race's steps over the next frames.
    fn start_race(&mut self, setup: RaceSetup) {
        let car = setup.car.clone();
        if let Ok(config) = fr3_formats::databases::resolve_car_config(&self.library.tables.vehicles, &car) {
            self.audio
                .load_for_car(self.files.vfs(), &car, config.car.fields.car_sound_type.as_deref());
        }
        self.screen = Screen::Building(Box::new(RaceLoad::new(setup)));
    }

    /// Whether this frame has anything new to draw. The loading screen does not change while a race downloads and
    /// loads, so it is drawn once (again when the window's size changes): a frame that draws waits for the GPU's
    /// earlier work, here the race's warm-up (`Renderer::warm_up`), and a frame that does not lets the load go on.
    pub fn needs_draw(&mut self, width: u32, height: u32) -> bool {
        let setup = match &self.screen {
            Screen::Loading(setup, _) | Screen::Fetching(setup) => setup,
            Screen::Building(load) => &load.setup,
            Screen::Menu | Screen::Race => {
                self.loading_drawn = None;
                return true;
            }
        };
        let key = (setup.clone(), width, height);
        if self.loading_drawn.as_ref() == Some(&key) {
            return false;
        }
        self.loading_drawn = Some(key);
        true
    }

    /// Forgets the loading screen drawn last, so the next frame draws it again: the frame that was to draw it got
    /// no surface texture.
    pub fn draw_again(&mut self) {
        self.loading_drawn = None;
    }

    /// Draws the screen into `target`.
    pub fn render(&mut self, renderer: &mut Renderer, target: &fr3_render::wgpu::TextureView, width: u32, height: u32) {
        let fps = self.show_fps.then_some(self.frame_times.fps);
        if let (Screen::Race, Some(game)) = (&self.screen, &mut self.game) {
            match &mut self.ui {
                Some(ui) if ui.state() != State::InGame => {
                    ui.paint(renderer, width, height);
                    game.render_with(renderer, &ui.painter.quads, target, width, height);
                }
                _ => game.render(renderer, &mut self.library.hud, target, width, height, fps),
            }
            return;
        }
        if let (Screen::Menu, Some(ui)) = (&self.screen, &mut self.ui) {
            ui.paint(renderer, width, height);
            self.menu_drawn = true;
            let target = RenderTarget {
                view: target,
                width,
                height,
            };
            if ui.menu.turntable_car().is_some()
                && let Some(model) = self.turntable.model
                && let Some((scene, car)) = self.turntable.scene(renderer, model, width, height)
            {
                renderer.render_inset(
                    &target,
                    &scene,
                    &[car],
                    &ui.painter.quads,
                    Turntable::viewport(width, height),
                );
                return;
            }
            renderer.render(
                &target,
                &SceneView {
                    view: glam::Mat4::IDENTITY,
                    projection: glam::Mat4::IDENTITY,
                    fog: Fog {
                        sky: [0.0, 0.0, 0.0],
                        ..Fog::default()
                    },
                },
                None,
                &[],
                &ui.painter.quads,
            );
            return;
        }
        let hud = &mut self.library.hud;
        match &self.screen {
            Screen::Loading(setup, _) | Screen::Fetching(setup) => hud.loading(setup, width, height),
            Screen::Building(load) => hud.loading(&load.setup, width, height),
            _ => hud.menu(&self.menu, self.audio.muted(), width, height),
        }
        let quads: &[OverlayQuad] = &hud.quads;
        renderer.render(
            &RenderTarget {
                view: target,
                width,
                height,
            },
            &SceneView {
                view: glam::Mat4::IDENTITY,
                projection: glam::Mat4::IDENTITY,
                fog: Fog {
                    sky: [14.0, 22.0, 44.0],
                    ..Fog::default()
                },
            },
            None,
            &[],
            quads,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_list_late_packs_and_round_trip() {
        let text = "track ENGAF track-engaf.pak\ncar FORD_GT -\nlate EFFECTS effects.pak\nfuture KIND x.pak\n";
        let manifest = Manifest::parse(text);
        assert_eq!(
            manifest.late,
            vec![("EFFECTS".to_owned(), Some("effects.pak".to_owned()))]
        );
        assert_eq!(Manifest::parse(&manifest.write()), manifest);
        let mut files = Files::Packs {
            vfs: MemVfs::default(),
            manifest,
            loaded: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            dir: Default::default(),
        };
        assert_eq!(files.late_packs(), vec!["effects.pak".to_owned()]);
        let mut late = MemVfs::default();
        late.insert("SND/misc.spc", vec![1, 2, 3]);
        files.add_pack("effects.pak", &late.to_pack()).unwrap();
        assert!(files.late_packs().is_empty());
        assert!(files.vfs().exists("snd/MISC.SPC"));
    }

    #[test]
    fn a_race_waits_for_its_ai_cars_packs() {
        let text = "track ENGAF track-engaf.pak\ncar FORD_GT car-ford_gt.pak\ncar GT90 car-gt90.pak\n\
                    car COBRA car-cobra.pak\ncar MODEL_T -\n";
        let mut files = Files::Packs {
            vfs: MemVfs::default(),
            manifest: Manifest::parse(text),
            loaded: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            dir: Default::default(),
        };
        let setup = RaceSetup {
            track: "ENGAF".to_owned(),
            car: "FORD_GT".to_owned(),
            opponents: ["GT90", "MODEL_T", "cobra", "GT90"].map(str::to_owned).to_vec(),
            ..RaceSetup::default()
        };
        let all = ["track-engaf.pak", "car-ford_gt.pak", "car-gt90.pak", "car-cobra.pak"];
        assert_eq!(files.missing_packs(&setup), all.map(str::to_owned).to_vec());
        files.add_pack("car-gt90.pak", &MemVfs::default().to_pack()).unwrap();
        assert_eq!(
            files.missing_packs(&setup),
            ["track-engaf.pak", "car-ford_gt.pak", "car-cobra.pak"]
                .map(str::to_owned)
                .to_vec()
        );
        // The sweep lineup races from the base pack.
        let sweep = RaceSetup {
            opponents: Vec::new(),
            ..setup
        };
        assert_eq!(files.missing_packs(&sweep).len(), 2);
        // A pack set's races may also pick the sweep lineup's cars, which its base pack holds; a directory's only
        // its own.
        let pool = field_pool(&files, &["GT90".to_owned()]);
        assert_eq!(pool.len(), 1 + fr3_physics::sweep::SWEEP_LINEUP.len());
        let whole = Files::Whole(Box::new(MemVfs::default()));
        assert_eq!(field_pool(&whole, &["GT90".to_owned()]), vec!["GT90".to_owned()]);
    }
}
