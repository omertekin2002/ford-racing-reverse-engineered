//! The overlay queue of the HUD: countdown digits, banners, name lists (`hud.md` 9). It lives in the simulation because
//! its clock runs once per tick, its steps play sounds, and the end of the GO digit releases the cars. Keeper: hud.

use super::ids::CarId;
use fr3_api::sound::{Speech, UiSound};

/// What a step does when its time is over (+0x5c).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepDone {
    /// Nothing.
    #[default]
    None,
    /// 0x4ecb50: the race starts.
    ReleaseCars,
    /// The two lines under a bonus word: OVERTAKE (0x531d30).
    OvertakeBonus,
    /// DRIVING_SKILLS (0x531dd0).
    CleanSection,
    /// DUEL: ask for the list of new opponents (0x4f2700).
    NewOpponents,
}

/// A piece of a message. The simulation does not know the language file: it names texts by id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word {
    /// Text id of the TLATE files.
    Id(u16),
    /// Digits, signs, spaces as they are.
    Raw(String),
    /// Short name of a car (INGAME_SHORT_TEXT_ENUM, record +0x4c).
    CarName(CarId),
}

/// A message: its pieces, joined without anything between them.
pub type Words = Vec<Word>;

/// What a step shows.
#[derive(Clone, Debug, PartialEq)]
pub enum StepContent {
    /// Entry of a `GRAPHICS/HUD` list.
    Picture(&'static str),
    /// A string.
    Text {
        /// The words.
        text: Words,
        /// Font slot.
        font: u8,
    },
}

/// One step (keyframe) of an item, 0x60 bytes in the original.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// Picture or text.
    pub content: StepContent,
    /// Anchor in the 640x480 layout. +0x10.
    pub position: [f32; 2],
    /// Alignment 1..=11 (`hud.md` 1.2).
    pub alignment: u8,
    /// ARGB.
    pub colour: u32,
    /// Time left, s. +0x18.
    pub left: f32,
    /// Duration, s. +0x1c.
    pub duration: f32,
    /// Offset that falls to 0 over the duration. +0x20.
    pub slide: [f32; 2],
    /// Scale: x from, x change, y from, y change. Behind +0x30. A picture grows about its anchor by both, a text by the larger one.
    pub scale: [f32; 4],
    /// The scale of a text counts (+0x09). Without it the text is drawn on whole pixels.
    pub scaled: bool,
    /// Panel behind a banner: its x scale is also multiplied by what makes it as wide as the widest of these lines
    /// ([`crate::overlay::panel_scale`]). The original does that when it makes the item (0x531e97, 0x5320b6).
    pub behind: Vec<Words>,
    /// Fade in the first and in the last 0.1 s.
    pub fade: [bool; 2],
    /// The two colours of a flashing step.
    pub flash: Option<[u32; 2]>,
    /// Played on the first draw. +0x38.
    pub sound: Option<UiSound>,
    /// Said on the first draw. +0x3c.
    pub speech: Option<Speech>,
    /// Runs at the end. +0x5c.
    pub done: StepDone,
}

/// An item: its steps, the present one first.
pub type Item = std::collections::VecDeque<Step>;

/// A message that a rule has asked for, not laid out yet: the arguments of the function in [`crate::overlay`] with the same name.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Message {
    Banner {
        player: usize,
        text: Words,
    },
    Banner2 {
        player: usize,
        a: Words,
        b: Words,
    },
    Bonus {
        word: Words,
        follow: StepDone,
    },
    Eliminated {
        player: usize,
        names: Vec<Words>,
        leaving: usize,
    },
    Beaten {
        names: Vec<Words>,
    },
    NewOpponents {
        player: usize,
        names: Vec<Words>,
    },
}

/// The queue. New items go to the front; both lists are drawn from the front, pictures first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    /// 0x8fbb2c.
    pub pictures: Vec<Item>,
    /// 0x8fbb28.
    pub texts: Vec<Item>,
    /// Messages of this tick in the order of the calls; the clock ([`crate::overlay::update`]) lays them out before it runs.
    pub messages: Vec<Message>,
    /// Start message of each player that waits for the next HUD frame (0x52d970): a text id.
    pub start_message: [Option<u16>; 2],
}
