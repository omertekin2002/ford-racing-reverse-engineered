//! The attract demo (0x499f60, 0x49a110, 0x49a2c0; `race-flow.md` 10).

use fr3_api::sound::{Balance, Music, SoundEvent};
use fr3_audio::original::music::List;
use fr3_base::r;
use fr3_career::race_setup::{self, Flow, Race};
use fr3_input::Context as Keys;
use fr3_ui::Module;

use super::flow::{Show, kind};
use super::{Game, Page};

/// Seconds without input on the title until it begins (0x5523e8).
const IDLE: f32 = 60.0;
/// Seconds that it lasts.
const LENGTH: f32 = 120.0;

/// The demo.
#[derive(Clone, Debug, Default)]
pub(super) struct Demo {
    /// Seconds that are left, while it runs (0x8d977c).
    left: Option<f32>,
    /// Number of the last one, 1..=7 (0x8d9788).
    number: i32,
    /// What it put aside: the race that is being set up, the kind of game, the driver.
    race: Race,
    kind: i32,
    driver: Option<usize>,
}

impl Demo {
    pub(super) fn runs(&self) -> bool {
        self.left.is_some()
    }
}

impl Game {
    /// 0x499f60, in every pass.
    pub(super) async fn update_demo(&mut self) -> Result<(), String> {
        if self.flow.module != Some(Module::Start) || self.ui.message_open() {
            self.input.reset_idle();
        } else if let Some(left) = self.demo.left {
            let left = (r(left) - self.pacing.frame_dt).s().max(0.0);
            self.demo.left = Some(left);
            if left == 0.0 {
                self.end_demo().await?;
            }
        } else if self.live.is_none() && self.input.idle() >= IDLE {
            self.start_demo().await?;
        }
        Ok(())
    }

    /// 0x49a110: the next of the races `AM_1` to `AM_7`, seen by the cameras along the track.
    async fn start_demo(&mut self) -> Result<(), String> {
        self.demo.driver = self.career.current;
        // the demo has the volumes of the first driver
        self.career.current = Some(0);
        if let Some(volumes) = self.volumes() {
            self.sound.set_volumes(volumes);
        }
        self.fade_out().await;
        self.loading_picture(Module::LoadingAttractMode).await;
        self.demo.number = self.demo.number % 7 + 1;
        self.demo.race = std::mem::take(&mut self.flow.pending);
        self.demo.kind = self.flow.kind;
        self.flow.set_kind(kind::QUICK);
        let cars = self.flow.cars;
        let mut race = self.race_file(&format!("DATA/ASCII/GAMEPLAY/AM_{}.DAT", self.demo.number))?;
        self.flow.cars = cars;
        self.hear(&[SoundEvent::Balance(Balance::Attract)]);
        race_setup::prepare(&mut self.career, &mut race, Flow::Demo);
        self.flow.race = race;
        self.again = false;
        self.demo.left = Some(LENGTH);
        self.make_race().await?;
        self.flow.show = Show::Demo;
        self.take_output();
        self.set_keys(Keys::Demo);
        self.hear(&[SoundEvent::Music(Music::Race)]);
        self.skip = true;
        Ok(())
    }

    /// 0x49a2c0: its time is up, something was pressed, or the window has lost the focus.
    pub(super) async fn end_demo(&mut self) -> Result<(), String> {
        self.loading_picture(Module::LoadingRace).await;
        self.destroy_race();
        self.host.state_mut().renderer.unload_race();
        self.flow.race = Race::default();
        self.flow.show = Show::Page;
        self.career.current = self.demo.driver;
        match self.volumes() {
            Some(volumes) => self.sound.set_volumes(volumes),
            None => self.sound.clear_profile(),
        }
        self.input.reset_idle();
        self.flow.pending = std::mem::take(&mut self.demo.race);
        self.flow.set_kind(self.demo.kind);
        let pending = self.flow.pending.clone();
        self.flow.choose(&pending);
        self.flow.open(Module::Start);
        self.page = Page::Wanted;
        self.sound.unload_race()?;
        self.hear(&[SoundEvent::Balance(Balance::Ui)]);
        self.sound.load_music(List::Menu, &mut self.generators.engine)?;
        self.demo.left = None;
        self.set_keys(Keys::None);
        self.hear(&[SoundEvent::Music(Music::Menu)]);
        Ok(())
    }
}
