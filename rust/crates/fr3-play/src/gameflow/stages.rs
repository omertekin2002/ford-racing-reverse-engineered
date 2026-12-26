//! What the gameflow does in each pass (0x49a8e0, `race-flow.md` 3).

use fr3_api::sound::{Balance, Music, SoundEvent};
use fr3_career::race_setup::{self, Race, quick_race_file};
use fr3_career::rewards::{Current, Step};
use fr3_input::Context as Keys;
use fr3_sim::replay::{self, mode, request};
use fr3_ui::Module;

use super::flow::{Show, Stage, kind, single};
use super::{Game, Page};

impl Game {
    pub(super) async fn update_flow(&mut self) -> Result<(), String> {
        self.update_demo().await?;
        if self.demo.runs() {
            return Ok(());
        }
        match self.flow.stage {
            Stage::Begin => {
                self.hear(&[SoundEvent::Balance(Balance::Ui)]);
                self.flow.show = Show::Page;
                self.flow.open(Module::Start);
                self.flow.set_kind(kind::QUICK);
                self.flow.keep_kind(kind::QUICK);
            }
            Stage::Page => self.update_page().await?,
            Stage::Race => {}
            Stage::Lobby => self.flow.open(Module::NetLobby),
            Stage::QuickRace => self.quick_race()?,
            Stage::Prepare => self.prepare_race().await,
            Stage::Load => self.load_race().await?,
            Stage::WatchReplay => {
                self.flow.go(Stage::Restart);
                self.watch = true;
                if let Some(live) = &mut self.live {
                    live.world.clock.replay_request = request::WATCH;
                }
            }
            Stage::Restart => {
                self.again = true;
                self.destroy_race();
                self.flow.show = Show::RaceAndPage;
                self.hear(&[SoundEvent::Music(Music::None)]);
                self.flow.go(Stage::Load);
            }
            Stage::RaceOver => self.show_results(),
            Stage::Leave => self.leave(),
            Stage::Rewards => self.next_reward(),
            Stage::RewardsEnd => {
                if self.flow.single == single::CHALLENGE {
                    self.flow.open(Module::RaceEnd);
                } else {
                    self.unload_race().await?;
                    self.flow.go(Stage::Leave);
                }
                self.autosave();
                self.flow.show = Show::RaceAndPage;
            }
            Stage::NextRound => {
                self.unload_race().await?;
                if self.career.cup_rounds_left() {
                    let round = self.career.cup_round();
                    self.set_round(round);
                    self.flow.open(Module::RoundIntro);
                    self.skip = true;
                } else {
                    self.flow.open(Module::CompetitionSelect);
                }
            }
            Stage::Abandoned => {
                self.flow.show = Show::RaceAndPage;
                self.unload_race().await?;
                self.flow.go(Stage::Leave);
            }
        }
        Ok(())
    }

    /// 0x49fbe0: the races of `QRACE_1` to `QRACE_6` in turn.
    fn quick_race(&mut self) -> Result<(), String> {
        self.flow.race = Race::default();
        let path = quick_race_file(self.flow.quick_race);
        self.flow.pending = self.race_file(&path)?;
        self.flow.quick_race = self.flow.quick_race % 6 + 1;
        self.flow.go(Stage::Prepare);
        self.skip = true;
        Ok(())
    }

    /// 0x51cbd0 and 0x49f590: the music fades out, then liveries and grid are decided.
    async fn prepare_race(&mut self) {
        self.fade_out().await;
        let flow = self.flow.flow();
        let mut race = std::mem::take(&mut self.flow.pending);
        race_setup::prepare(&mut self.career, &mut race, flow);
        self.flow.race = race;
        self.flow.go(Stage::Load);
        self.again = false;
    }

    /// 0x51cbd0: the last picture stays while the music fades out and the announcer ends his line (0x474330), then the menus are silent.
    pub(super) async fn fade_out(&mut self) {
        loop {
            let elapsed = self.since_mix();
            if self.sound.fade_out(self.pacing.frame_dt, elapsed) {
                return self.sound.release(0.0);
            }
            self.pacing.measure(self.host.now());
            self.wait_until(self.host.now() + 0.005).await;
        }
    }

    async fn load_race(&mut self) -> Result<(), String> {
        self.loading_picture(Module::LoadingRace).await;
        self.page = Page::Wanted;
        self.make_race().await?;
        // cars that touch something while they are set down still have the balance of the menus: they are silent
        if let Some(live) = &mut self.live {
            let sounds = &mut live.world.output.sounds;
            let bumps: Vec<_> = sounds
                .extract_if(.., |s| matches!(s, SoundEvent::Place { .. }))
                .collect();
            self.hear(&bumps);
        }
        self.hear(&[SoundEvent::Balance(Balance::InGame), SoundEvent::Music(Music::Race)]);
        self.take_output();
        let watched = self
            .live
            .as_ref()
            .is_some_and(|l| l.world.clock.replay_request == request::WATCH);
        self.set_keys(if watched { Keys::None } else { Keys::Intro });
        self.flow.show = Show::Race;
        self.skip = true;
        self.flow.go(Stage::Race);
        Ok(())
    }

    /// The race is over: the results, or after a replay the menu from which it was started.
    fn show_results(&mut self) {
        self.flow.show = Show::RaceAndPage;
        self.skip = true;
        let Some(live) = &mut self.live else { return };
        let w = &mut live.world;
        let clock = &w.clock;
        if clock.replay_mode == mode::PLAYING || clock.replay_request == request::WATCHED {
            let cup = (self.flow.kind, self.flow.single) == (kind::SINGLE_PLAYER, single::COMPETITION);
            self.flow.open(if cup { Module::EndOfRound } else { Module::RaceEnd });
        } else {
            self.flow.open(Module::RaceResults);
        }
        if w.clock.replay_mode == mode::RECORDING {
            replay::stop_recording(w);
            self.recording = Some(w.recording.clone());
        } else {
            replay::end_playing(w);
        }
    }

    /// Back to the page from which the race was started.
    fn leave(&mut self) {
        if self.flow.kind == kind::NETWORK {
            let module = self.network_page_after_race();
            return self.flow.open(module);
        }
        self.flow.open(match (self.flow.kind, self.flow.single) {
            (kind::SINGLE_PLAYER, single::COMPETITION) => Module::CompetitionSelect,
            (kind::SINGLE_PLAYER, single::CHALLENGE) => Module::ChallengeSelect,
            (kind::SINGLE_PLAYER, _) => Module::CollectionMode,
            (kind::SPLIT_SCREEN, _) => Module::MultiplayerMode,
            _ => Module::GameFlow,
        });
    }

    /// Stages 2, 3, 4, 0x15 and 0x17: one step of the chain of rewards.
    fn next_reward(&mut self) {
        let current = Current {
            single_type: self.flow.single,
            ..self.flow.choice
        };
        let Some(chain) = &mut self.rewards else {
            return self.flow.go(Stage::RewardsEnd);
        };
        match chain.step(&mut self.career, &current) {
            Step::Wait => {}
            Step::Show(first, second) => {
                self.flow.rewards = [first, second];
                self.flow.open(Module::Rewards);
            }
            Step::Status => {
                self.rewards = None;
                self.flow.show = Show::RaceAndPage;
                self.hear(&[SoundEvent::ResumeAll]);
                self.flow.open(Module::CompetitionStatus);
            }
            Step::End => {
                self.rewards = None;
                self.flow.go(Stage::RewardsEnd);
            }
        }
    }
}
