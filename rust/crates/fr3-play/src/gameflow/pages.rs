//! From page to page (0x49b790) and what the values of a page do (0x49cbb0). See `race-flow.md` 4.

use fr3_api::sound::{Music, SoundEvent};
use fr3_audio::original::music::List;
use fr3_career::cup::Finisher;
use fr3_career::race_setup::{FieldType, challenge_file, read_race_file};
use fr3_career::rewards::Chain;
use fr3_career::unlock::Item;
use fr3_input::Context as Keys;
use fr3_ui::screens::front::store;
use fr3_ui::screens::setup;
use fr3_ui::{FileResult, Module, Outcome, Value};

use super::flow::{Show, Stage, kind, single};
use super::{Game, Page, saves};
use crate::host::Picture;

/// Seconds that a page of the save file waits when its work is done (0x4b39c0).
const FILE_WAIT: f64 = 0.2;

/// Kinds of values that the pages leave.
mod value {
    pub const THEME: i32 = 4;
    pub const CHALLENGE: i32 = 5;
    pub const CUP: i32 = 7;
    pub const TYPE_PAGE: i32 = 0x12;
    pub const MAPPING: i32 = 0xf;
    pub const CALIBRATE: i32 = 8;
    pub const DETAILS: i32 = 0x16;
    pub const SLOT: i32 = 0x19;
    pub const SINGLE_PLAYER: i32 = 0x1a;
    pub const GAME: i32 = 0x1b;
    pub const LEVEL: i32 = 0x1c;
    pub const NET_SETTINGS: i32 = 0x25;
    pub const NET_CAR: i32 = 0x26;
    pub const NET_CREATE: i32 = 0x27;
    pub const NET_SEARCH: i32 = 0x28;
    pub const NET_ADDRESS: i32 = 0x29;
    pub const NET_START: i32 = 0x2a;
    pub const MAIN_MENU: i32 = 0x2d;
    pub const NEXT_ROUND: i32 = 0x2e;
    pub const SAVE: i32 = 0x2f;
    pub const OPTION: i32 = 0x30;
    pub const PAUSE: i32 = 0x31;
    pub const RACE_END: i32 = 0x33;
    pub const RETIRE: i32 = 0x37;
    pub const REWARD: i32 = 0x45;
    pub const REPLAY: i32 = 0x46;
}

impl Game {
    /// 0x49b790: opens the page of the gameflow object, or goes on from the one that has ended.
    pub(super) async fn update_page(&mut self) -> Result<(), String> {
        let Some(module) = self.flow.module else { return Ok(()) };
        if std::mem::take(&mut self.online.failed) {
            self.flow.open(Module::NetMenu);
            self.page = Page::Wanted;
            return Ok(());
        }
        match std::mem::replace(&mut self.page, Page::Wanted) {
            Page::Wanted => self.open_page(module).await,
            Page::Open => self.page = Page::Open,
            Page::Ended(Outcome::Done(values)) => {
                // 0x49b8bc
                if let Some(next) = self.ui.take_forced() {
                    self.flow.open(next);
                    return Ok(());
                }
                self.interpret(module, &values).await?;
                self.next_page(module).await?;
            }
            Page::Ended(Outcome::Back) => self.page_back(module),
            Page::Ended(Outcome::Quit) => self.quit = true,
            Page::Ended(Outcome::Open) => {}
        }
        Ok(())
    }

    /// 0x4a5f70. The pages of the save file and of the two films do their work before they are left (0x4b3710, 0x4cba50).
    async fn open_page(&mut self, module: Module) {
        if !fr3_ui::screens::exists(module) {
            log::error!("page {} is not there", module as u8);
            self.page = Page::Ended(Outcome::Back);
            return;
        }
        self.with_page(self.pacing.frame_dt, |ui, cx| ui.open(module, cx, false));
        self.page = Page::Open;
        let sounds = self.ui.take_sounds();
        self.hear(&sounds);
        match module {
            // 0x49b7fa, 0x49b86a
            Module::NetCarSelect => self.network_status(fr3_net::status::SELECT_CAR),
            Module::NetAlterSettings => self.network_status(fr3_net::status::SETTINGS),
            _ => {}
        }
        match module {
            Module::CompetitionIntro | Module::RoundIntro => {
                self.hear(&[SoundEvent::Music(Music::None)]);
                let film = if module == Module::RoundIntro { "ROUND" } else { "COMP" };
                let volume = self.career.volume(4);
                self.film(&format!("ANIMS/UI/{film}.WMV"), volume, true).await;
                self.with_page(0.0, |ui, cx| ui.film_ended(cx));
                self.ask_page();
            }
            _ => self.file_page().await,
        }
    }

    /// A page that wants the save file read or written: its picture is shown, the file is done, 0.2 s pass. 0x4b37ea: when there is no file to
    /// read, all this is left out.
    async fn file_page(&mut self) {
        let Some(action) = self.ui.take_file_action() else {
            return;
        };
        if action == fr3_ui::FileAction::Load && matches!(self.saves.read(), Ok(None)) {
            self.with_page(0.0, |ui, cx| ui.file_done(FileResult::NoFile, cx));
            self.ask_page();
            return;
        }
        let mut picture = Picture {
            race: self.live.as_ref().map(|l| l.draw.clone()),
            // 0x4b3a01: only the menus draw, so nothing clears the window: the page comes over the last picture, also behind a race
            over_last: true,
            ..Picture::default()
        };
        self.page_pass(self.pacing.frame_dt, &mut picture.list);
        self.show(picture).await;
        let result = saves::run(action, &*self.saves, &mut self.career);
        if result == FileResult::Done && action == fr3_ui::FileAction::Save {
            // 0x4b3aa7
            self.flow.save_asked = false;
        }
        self.wait_until(self.host.now() + FILE_WAIT).await;
        self.with_page(0.0, |ui, cx| ui.file_done(result, cx));
        self.ask_page();
    }

    /// Whether the page has ended by what was just told to it.
    fn ask_page(&mut self) {
        let outcome = self.ui.outcome();
        if outcome != Outcome::Open {
            self.page = Page::Ended(outcome);
        }
        let sounds = self.ui.take_sounds();
        self.hear(&sounds);
    }

    /// 0x49c3f0: writes the save file when the driver has AUTOSAVE on. Then the game goes on from where it is now.
    pub(super) fn autosave(&mut self) {
        self.flow.after_file = (self.flow.stage, self.flow.module);
        if self.career.profile().is_some_and(|p| p.autosave != 0) {
            self.flow.open(Module::FileAutosave);
        }
    }

    /// 0x49c430.
    fn save(&mut self) {
        self.flow.after_file = (self.flow.stage, self.flow.module);
        self.flow.open(Module::FileSave);
    }

    /// The end of a page with BACK.
    fn page_back(&mut self, module: Module) {
        match module {
            // 0x49c25e
            Module::GameFlow => self.flow.open(Module::Start),
            // 0x49c158
            Module::NetAlterSettings | Module::NetCarSelect => {
                self.network_status(fr3_net::status::WAITING);
                self.flow.back(Stage::Page);
            }
            Module::Options => {
                self.flow.back(Stage::Page);
                if self.career.changed {
                    self.autosave();
                }
                self.flow.restore_kind();
            }
            _ => self.flow.back(Stage::Page),
        }
    }

    /// 0x49cbb0.
    async fn interpret(&mut self, module: Module, values: &[Value]) -> Result<(), String> {
        store::store(
            module,
            values,
            &mut self.career,
            &mut self.input,
            &mut self.flow.controls_player,
        );
        for v in values {
            self.value(module, v).await?;
        }
        self.controls_page(module, values);
        if module == Module::RaceOptions {
            // 0x49d6b0: the field is filled when laps, level and count are known
            let of = |kind: i32| values.iter().find(|v| v.kind == kind).map(|v| v.number);
            let field = match of(setup::FIELD) {
                Some(2) => FieldType::Match,
                _ => FieldType::Mixed,
            };
            let count = of(setup::OPPONENTS).unwrap_or(0).max(0);
            let career = &mut self.career;
            (self.flow.pending).fill_opponents(&career.content, &mut career.rng, count, field);
        }
        Ok(())
    }

    async fn value(&mut self, module: Module, v: &Value) -> Result<(), String> {
        let n = v.number;
        let index = usize::try_from(n).unwrap_or(0);
        match (module, v.kind) {
            // 0x49d450
            (Module::GameFlow, value::GAME) => {
                self.flow.set_kind(n);
                match n {
                    1 => self.flow.go(Stage::QuickRace),
                    2 => self.flow.open(Module::SingleplayerMode),
                    3 => self.flow.open(Module::GameFlowMultiplayer),
                    4 => self.flow.open(Module::Options),
                    5 => self.flow.open(Module::DriverSelect),
                    _ => self.flow.open(Module::NetMenu),
                }
            }
            // 0x49d570
            (Module::GameFlowMultiplayer, value::GAME) => {
                self.flow.set_kind(n);
                self.flow.open(if n == kind::NETWORK {
                    Module::NetMenu
                } else {
                    Module::MultiplayerMode
                });
            }
            // 0x49d340
            (Module::SingleplayerMode, value::SINGLE_PLAYER) => {
                self.flow.single = n;
                match n {
                    single::COMPETITION => self.flow.open(Module::CompetitionSelect),
                    single::CHALLENGE => self.flow.open(Module::ChallengeSelect),
                    single::COLLECTION => self.flow.open(Module::CollectionMode),
                    4 => self.flow.open(Module::DriverDetails),
                    _ => self.save(),
                }
            }
            // 0x49da70
            (Module::DriverDetails, value::DETAILS) => self.flow.open(match n {
                1 => Module::DriverStats,
                4 => Module::DriverpHighScores,
                _ => Module::TrophyCollection,
            }),
            // 0x49dbc0
            (Module::DriverSelect, value::SLOT) => self.choose_driver(n),
            // 0x49dcb0
            (Module::Options, value::OPTION) => self.flow.open(match n {
                1 => Module::OptionsAudio,
                3 => Module::OptionsControlsPlayer,
                4 => Module::OptionsCredits,
                5 => Module::OptionsDisplay,
                _ => Module::OptionsGame,
            }),
            // 0x49cf30
            (Module::CollectionMode | Module::MultiplayerMode, setup::MODE) => {
                self.flow.choice.mode = n;
                self.flow.pending = fr3_career::race_setup::Race {
                    mode: n,
                    ..Default::default()
                };
            }
            // 0x49cd70
            (Module::CarSelect | Module::CompetitionCarSelect, setup::CAR | setup::CAR_2) => {
                let player = usize::from(v.kind == setup::CAR_2);
                self.flow.set_car(player, index);
                let livery = self.career.profile().map_or(0, |p| p.liveries[player][index]);
                self.flow.pending.add_player(player as i32, index, livery);
                if module == Module::CompetitionCarSelect {
                    self.career.choose_cup_car(index, livery);
                }
            }
            // 0x49e9f0
            (Module::NetMenu, value::NET_CREATE) => self.flow.open(Module::NetCreate),
            (Module::NetMenu, value::NET_SEARCH) => {
                self.begin_search();
                self.flow.open(Module::NetOptiSearchSettings);
            }
            (Module::NetMenu, value::NET_ADDRESS) => self.flow.open(Module::EnterGameServer),
            (Module::NetCarSelect, setup::CAR) => {
                let livery = self.career.profile().map_or(0, |p| p.liveries[0][index]);
                self.flow.set_car(0, index);
                self.choose_network_car(index, livery);
            }
            // 0x49ec80
            (Module::NetLobby, value::NET_SETTINGS) => {
                self.network_status(fr3_net::status::SETTINGS);
                self.flow.open(Module::NetAlterSettings);
            }
            (Module::NetLobby, value::NET_CAR) => {
                self.network_status(fr3_net::status::SELECT_CAR);
                self.flow.open(Module::NetCarSelect);
            }
            (Module::NetLobby, value::NET_START) => self.start_match(),
            // 0x49ceb0
            (Module::TrackSelect, setup::TRACK) => {
                (self.flow.choice.track, self.flow.pending.track) = (index, index);
            }
            // 0x49d6b0: this level does not count as a change of the settings
            (Module::RaceOptions, setup::LEVEL) => {
                if let Some(p) = self.career.profile_mut() {
                    p.level = n;
                }
            }
            (Module::RaceOptions, setup::LAPS) => self.flow.pending.laps = n,
            // 0x49cff0
            (Module::ChallengeSelect, value::CHALLENGE) => {
                self.flow.set_car(0, index);
                let path = challenge_file(&self.career.content, index);
                self.flow.pending = self.race_file(&path)?;
            }
            (Module::ChallengeSelect, value::THEME) => {}
            // 0x49d630
            (Module::Instructions, value::LEVEL) => {
                if let Some(p) = self.career.profile_mut().filter(|p| p.level != n) {
                    p.level = n;
                    self.career.changed = true;
                }
            }
            // 0x49d0b0
            (Module::CompetitionSelect, value::CUP) => {
                self.flow.choice.cup = n;
                let round = self.career.choose_cup(n);
                self.set_round(round);
            }
            // 0x49d7a0
            (Module::RaceEnd, value::RACE_END) => match n {
                1 => self.flow.go(Stage::WatchReplay),
                2 => self.restart(),
                _ => {
                    self.unload_race().await?;
                    self.flow.go(Stage::Leave);
                }
            },
            // 0x49d160
            (Module::EndOfRound, value::MAIN_MENU) => {
                self.unload_race().await?;
                self.flow.open(Module::CompetitionSelect);
            }
            (Module::EndOfRound, value::NEXT_ROUND) => {
                self.hear(&[SoundEvent::PauseAll]);
                if self.career.cup_rounds_left() {
                    self.flow.go(Stage::NextRound);
                } else {
                    self.flow.open(Module::EndOfCompetitionSequence);
                }
            }
            (Module::EndOfRound, value::SAVE) => self.flow.save_asked = true,
            (Module::EndOfRound, value::RETIRE) => {
                self.career.changed = true;
                self.unload_race().await?;
                let round = self.career.retire_cup();
                self.set_round(round);
                self.flow.open(Module::CompetitionSelect);
            }
            (Module::EndOfRound, value::REPLAY) => self.flow.go(Stage::WatchReplay),
            // 0x49d8f0
            (Module::Rewards, value::REWARD) => {
                if let Some(chain) = &mut self.rewards {
                    chain.choose(index);
                }
            }
            // 0x49d960
            (Module::PauseOptionsPlayer1 | Module::PauseOptionsPlayer2, value::PAUSE) => match n {
                1 => self.resume(),
                2 => {
                    self.write_results();
                    self.restart();
                }
                3 => self.flow.open(Module::PauseInstructions),
                4 => {
                    self.flow.open(Module::Options);
                    self.flow.set_kind(kind::OPTIONS);
                }
                _ => self.give_up(),
            },
            _ => {}
        }
        Ok(())
    }

    /// 0x527770: the round that comes next, and its car, mode and track become the chosen ones when it is loaded.
    pub(super) fn set_round(&mut self, round: Option<fr3_career::race_setup::Race>) {
        let Some(race) = round else { return };
        for e in race.entrants.iter().filter(|e| e.player >= 0) {
            self.flow.set_car(e.player as usize, e.car);
        }
        self.flow.pending = race;
    }

    /// 0x526990: a race of `DATA/ASCII/GAMEPLAY`. Its cars do not become the chosen ones: only a car page, a challenge and a cup's round call 0x49c780.
    pub(super) fn race_file(&mut self, path: &str) -> Result<fr3_career::race_setup::Race, String> {
        let text = (self.files.get)(&path.to_uppercase()).ok_or_else(|| format!("{path} is missing"))?;
        read_race_file(&self.career.content, &text)
    }

    /// 0x49dbc0: a driver is chosen, with his records and volumes.
    fn choose_driver(&mut self, slot: i32) {
        let Ok(slot) = usize::try_from(slot) else {
            return self.save();
        };
        if slot > 2 {
            return self.flow.open(Module::FileLoad);
        }
        self.career.current = Some(slot);
        if let Some(volumes) = self.volumes() {
            self.sound.set_volumes(volumes);
            self.sound.apply_volumes(volumes, false);
        }
        if self.career.profiles[slot].is_used() {
            self.flow.open(Module::GameFlow);
        } else {
            self.flow.open(Module::DriverNameEntry);
        }
        self.hear(&[SoundEvent::Music(Music::Menu)]);
    }

    /// The page after one that ended with DONE.
    async fn next_page(&mut self, module: Module) -> Result<(), String> {
        let flow = &mut self.flow;
        match module {
            Module::CarSelect => flow.open(Module::TrackSelect),
            Module::ChallengeSelect => flow.open(Module::Instructions),
            Module::CollectionMode | Module::MultiplayerMode => flow.open(Module::CarSelect),
            Module::CollectionStatus | Module::DriverRecords | Module::DriverStats | Module::TrophyCollection => {
                flow.open(Module::DriverDetails);
            }
            Module::CompetitionCarSelect => flow.open(Module::CompetitionIntro),
            Module::CompetitionDescription => {
                let raced = self.career.cup().map_or(0, |c| c.rounds_raced);
                flow.open(if raced < 1 {
                    Module::CompetitionCarSelect
                } else {
                    Module::RoundIntro
                });
            }
            Module::CompetitionIntro => flow.open(Module::RoundIntro),
            Module::CompetitionSelect => flow.open(Module::CompetitionDescription),
            Module::DriverNameEntry => flow.open(Module::DriverSettings),
            Module::DriverRating => {
                self.hear(&[SoundEvent::ResumeAll]);
                self.begin_rewards();
            }
            // 0x49b936: the driver that was just chosen
            Module::DriverSelect => {
                if self.career.profile().is_some_and(|p| p.is_used()) {
                    self.career.mark_done_choices();
                }
            }
            Module::DriverSettings => {
                flow.open(Module::GameFlow);
                self.autosave();
            }
            Module::FileAutosave | Module::FileSave => {
                let (stage, _) = flow.after_file;
                flow.back(stage);
            }
            Module::FileLoad | Module::FileLoadAtBootup => flow.replace(Module::DriverSelect),
            Module::GameFlow if self.career.changed => self.autosave(),
            Module::HighScoreNameEntry => flow.open(Module::HighScoreTable),
            Module::HighScoreTable => self.after_records(),
            Module::Instructions | Module::RaceOptions | Module::RoundIntro => {
                flow.go(Stage::Prepare);
                self.skip = true;
            }
            Module::Language | Module::ScreenFrequency => flow.open(Module::Start),
            Module::OptionsAudio | Module::OptionsCredits | Module::OptionsGame | Module::OptionsDisplay => {
                flow.open(Module::Options);
            }
            Module::OptionsControlsButtonConfig => flow.open(Module::OptionsControlsPlayer),
            Module::OptionsControlsCalibration => flow.open(Module::OptionsControlsSteeringWheel),
            Module::OptionsControlsPlayer => flow.open(Module::OptionsControlsType),
            Module::RaceResults if flow.kind == kind::NETWORK => self.end_network_race().await?,
            Module::RaceResults => self.after_results(),
            Module::Rewards => flow.go(Stage::Rewards),
            Module::Start => {
                flow.set_kind(kind::SINGLE_PLAYER);
                flow.clear_history();
                flow.open(if self.career.current.is_none() {
                    Module::FileLoadAtBootup
                } else {
                    Module::GameFlow
                });
            }
            Module::TrackSelect => flow.open(Module::RaceOptions),
            Module::RoundResults => {
                self.rewards = Some(Chain::round(&self.career));
                self.show_rewards();
            }
            Module::CompetitionStatus => {
                if flow.has_record_table() {
                    flow.open(Module::HighScoreTable);
                } else {
                    flow.open(Module::EndOfRound);
                    self.autosave();
                }
            }
            Module::CompetitionResults => {
                flow.open(Module::EndOfCompetitionSequence);
                self.hear(&[SoundEvent::PauseAll]);
            }
            Module::EndOfRound => {
                if self.career.changed {
                    self.autosave();
                }
                if self.flow.save_asked {
                    self.save();
                }
            }
            Module::EndOfCompetitionSequence => {
                // The size counts the unused place 0, too: the page for all cups never comes (0x49c015).
                let slot = self.career.current.unwrap_or(0);
                let unlocks = &self.career.unlocks;
                if unlocks.count(slot, Item::Competition) == unlocks.size(Item::Competition) {
                    flow.open(Module::EndOfAllCompetitions);
                } else {
                    self.after_cup(SoundEvent::ResumeAll);
                }
            }
            Module::EndOfAllCompetitions => self.after_cup(SoundEvent::PauseAll),
            _ => self.next_network_page(module),
        }
        Ok(())
    }

    /// 0x49e380, 0x49e750: which page of the controls comes behind the page of a controller.
    fn controls_page(&mut self, module: Module, values: &[Value]) {
        let has = |kind: i32| values.iter().any(|v| v.kind == kind);
        match module {
            Module::OptionsControlsType => self.flow.open(if has(value::MAPPING) {
                Module::OptionsControlsButtonConfig
            } else if has(value::TYPE_PAGE) {
                Module::OptionsControlsSteeringWheel
            } else {
                Module::OptionsControlsPlayer
            }),
            Module::OptionsControlsSteeringWheel => self.flow.open(if has(value::CALIBRATE) {
                Module::OptionsControlsCalibration
            } else {
                Module::OptionsControlsType
            }),
            _ => {}
        }
    }

    /// RACE RESULTS is closed.
    fn after_results(&mut self) {
        let flow = self.flow.flow();
        let table = self.flow.has_record_table();
        match (self.flow.kind, self.flow.single) {
            (kind::SINGLE_PLAYER, single::COMPETITION) => {
                self.record_round();
                self.flow.open(Module::RoundResults);
            }
            (kind::SINGLE_PLAYER, single::CHALLENGE) => {
                if table {
                    self.flow.open(Module::HighScoreTable);
                } else {
                    self.after_challenge();
                }
            }
            (kind::SINGLE_PLAYER, _) if table => self.flow.open(Module::HighScoreTable),
            _ => {
                self.flow.open(Module::RaceEnd);
                self.autosave();
            }
        }
        self.career.results_seen(flow);
    }

    /// TRACK RECORDS behind a race is closed.
    fn after_records(&mut self) {
        match self.flow.single {
            single::COMPETITION => {
                self.flow.open(Module::EndOfRound);
                self.autosave();
            }
            single::CHALLENGE => self.after_challenge(),
            _ => {
                self.flow.open(Module::RaceEnd);
                self.autosave();
            }
        }
    }

    fn won(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.world.flow.results.won != 0)
    }

    /// 0x4a28d0: a better result than before is shown with DRIVER RATING, which stores it.
    fn after_challenge(&mut self) {
        let (car, won) = (self.flow.choice.car, self.won());
        if self.career.challenge_is_better(car, won) {
            self.hear(&[SoundEvent::ResumeAll]);
            self.flow.open(Module::DriverRating);
        } else {
            self.career.finish_challenge(car, won);
            self.begin_rewards();
        }
    }

    /// The same for the place in a cup.
    fn after_cup(&mut self, better: SoundEvent) {
        if self.career.cup_is_better() {
            self.hear(&[better]);
            self.flow.open(Module::DriverRating);
        } else {
            self.career.store_cup_result();
            self.begin_rewards();
        }
    }

    /// 0x49c240, 0x49c2b0: the rewards of a challenge or a cup.
    fn begin_rewards(&mut self) {
        self.rewards = Some(if self.flow.single == single::COMPETITION {
            Chain::competition(&self.career)
        } else {
            let level = self.live.as_ref().map_or(1, |l| l.world.session.level);
            Chain::challenge(self.won(), level)
        });
        self.show_rewards();
    }

    fn show_rewards(&mut self) {
        self.flow.show = Show::Page;
        self.hear(&[SoundEvent::PauseAll]);
        self.flow.go(Stage::Rewards);
    }

    /// 0x5274d0: the places of a round. A driver who did not finish is put behind the others.
    fn record_round(&mut self) {
        let Some(live) = &mut self.live else { return };
        let race = &self.flow.race;
        let mut cars: Vec<_> = (race.entrants.iter())
            .map(|e| Finisher {
                entrant: e.cup_entrant as usize,
                human: e.player >= 0,
                position: live.world.cars[e.grid_index as usize].place.into(),
            })
            .collect();
        let finished = live.world.flow.results.finished[0] != 0;
        self.career.record_cup_round(&mut cars, finished);
        for car in cars {
            let entrant = race.entrants.iter().find(|e| e.cup_entrant as usize == car.entrant);
            if let Some(e) = entrant {
                live.world.cars[e.grid_index as usize].place = car.position as u8;
            }
        }
    }

    /// The letter of the car that a car page shows stays when the page is left (0x49c720).
    pub(super) fn remember_liveries(&mut self) {
        self.flow.menu_liveries = self.ui.menu_liveries();
    }

    /// 0x49c360: a race is taken down behind the loading picture, and the menus have their sound again.
    pub(super) async fn unload_race(&mut self) -> Result<(), String> {
        self.hear(&[SoundEvent::Music(Music::None)]);
        self.again = false;
        self.loading_picture(Module::LoadingRace).await;
        self.page = Page::Wanted;
        self.leave_network_race();
        self.destroy_race();
        self.host.state_mut().renderer.unload_race();
        self.set_keys(Keys::None);
        self.sound.unload_race()?;
        self.sound.load_music(List::Menu, &mut self.generators.engine)?;
        self.hear(&[SoundEvent::Music(Music::Menu)]);
        Ok(())
    }
}
