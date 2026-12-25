//! Menus and HUD (`ui-engine.md`, `ui-front.md`, `ui-race-setup.md`, `ui-career.md`, `hud.md`).
//!
//! | folder | task |
//! |---|---|
//! | [`engine`] | ui-engine: objects, scripts, animation, drawing, focus, text, message boxes, the FILE screens |
//! | [`screens::front`] | ui-front |
//! | [`screens::setup`] | ui-race-setup |
//! | [`screens::career`] | ui-career |
//! | [`screens::network`] | multiplayer |
//! | [`hud`] | hud |
//!
//! [`Ui`] is what `fr3-play` drives: [`Ui::open`] a module, feed [`Ui::input`], call [`Ui::frame`] once per main-loop pass
//! and react to its [`Outcome`]. A screen never decides which screen comes next: like the original it ends with DONE
//! and a list of values, or with BACK, and the gameflow of `fr3-play` routes (`race-flow.md` 4).
#![deny(missing_docs)]

pub mod engine;
pub mod hud;
pub mod module;
pub mod screens;

use fr3_api::input::{InputEvent, RawInput};
use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::DrawList;
use fr3_career::Career;
use fr3_sim::World;
pub use module::{Module, Outcome, Value};

/// Gives any file of the game directory, unpacked, by its upper-case path with `/`.
pub type Files = std::sync::Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// What the screens can see and change.
pub struct Context<'a> {
    /// Profiles, content, progress. Screens change settings here.
    pub career: &'a mut Career,
    /// The race behind the screen, if one is loaded.
    pub world: Option<&'a World>,
    /// The race being set up or just finished.
    pub flow: &'a FlowView,
    /// Window size in pixels.
    pub window: [u32; 2],
    /// Seconds since the last pass; in a drawn frame of a race the length of the steps made since the last one.
    pub dt: f32,
}

/// What gameflow tells the screens (gameflow object, `race-flow.md` 2).
#[derive(Clone, Debug, Default)]
pub struct FlowView {
    /// 1 quick race, 2 single player, 3 split screen, 4 options over a race, 6 network.
    pub flow: i32,
    /// 1 competition, 2 challenge, 3 collection.
    pub single_type: i32,
    /// The choices so far.
    pub race: fr3_career::race_setup::Race,
    /// A replay can be watched.
    pub replay_valid: bool,
    /// The reward that REWARDS shows.
    pub reward: Option<fr3_career::rewards::Reward>,
}

/// The menu system.
pub struct Ui {}

impl Ui {
    /// Loads what all screens share.
    pub fn new(files: Files) -> Self {
        let _ = files;
        todo!("ui-engine: 0x4a5230")
    }

    /// Opens a module (0x4a5d50) over what is open when `overlay`.
    pub fn open(&mut self, module: Module, cx: &mut Context, overlay: bool) {
        let _ = (module, cx, overlay);
        todo!("ui-engine: 0x4a5d50")
    }

    /// Input of this pass.
    pub fn input(&mut self, events: &[InputEvent], raw: &[RawInput], cx: &mut Context) {
        let _ = (events, raw, cx);
        todo!("ui-engine: 0x4a53f0")
    }

    /// One pass: animations, handlers. Sounds are appended in the order in which they start.
    pub fn frame(&mut self, cx: &mut Context, sounds: &mut Vec<SoundEvent>) -> Outcome {
        let _ = (cx, sounds);
        todo!("ui-engine: 0x4a59a0")
    }

    /// Appends the open screens, bottom to top (0x47c5c0).
    pub fn draw(&self, cx: &Context, out: &mut DrawList) {
        let _ = (cx, out);
        todo!("ui-engine: 0x47c5c0")
    }
}
