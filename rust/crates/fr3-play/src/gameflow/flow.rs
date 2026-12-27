//! The gameflow object (`race-flow.md` 2): which race, which stage, which page, and the pages before it.

use fr3_career::race_setup::{Flow, Race};
use fr3_career::rewards::{Current, Reward};
use fr3_ui::Module;

/// Kinds of game (+0xb90).
pub mod kind {
    /// Also the attract demo.
    pub const QUICK: i32 = 1;
    /// See [`super::single`].
    pub const SINGLE_PLAYER: i32 = 2;
    pub const SPLIT_SCREEN: i32 = 3;
    /// The options: the kind before comes back when they are left.
    pub const OPTIONS: i32 = 4;
    pub const NETWORK: i32 = 6;
}

/// Kinds of single player game (+0xb98).
pub mod single {
    pub const COMPETITION: i32 = 1;
    pub const CHALLENGE: i32 = 2;
    pub const COLLECTION: i32 = 3;
}

/// What the gameflow does in a pass (+0xba0, `race-flow.md` 3). The numbers are the original's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Stage {
    /// The program has just started.
    #[default]
    Begin = 1,
    /// Rewards after a race are looked for and shown. The original has the stages 2, 3, 4, 0x15 and 0x17 for it.
    Rewards = 2,
    /// There are no more.
    RewardsEnd = 5,
    /// Back to the page from which the race was started.
    Leave = 6,
    /// A network race was given up.
    Abandoned = 7,
    /// The race is made.
    Load = 0xa,
    /// The next round of a cup.
    NextRound = 0xb,
    /// Until the session of a network game is there.
    Lobby = 0xc,
    /// The race is prepared.
    Prepare = 0xd,
    /// The next quick race is read.
    QuickRace = 0xe,
    /// The race runs.
    Race = 0xf,
    /// It is over.
    RaceOver = 0x10,
    /// The same race once more.
    Restart = 0x14,
    /// A page is open.
    Page = 0x18,
    /// The replay is wanted.
    WatchReplay = 0x19,
}

/// How a stage was reached (+0xba4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Move {
    #[default]
    None = 0,
    /// To the page before.
    Back = 1,
    /// To another page; this one is remembered.
    Push = 2,
    /// To another page in its place.
    Replace = 3,
}

/// What is drawn (+0xc00).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    /// The race, and a page over it.
    RaceAndPage = 2,
    /// The attract demo.
    Demo = 4,
    /// The race with the HUD.
    Race = 6,
    /// Pages only.
    #[default]
    Page = 8,
}

/// Places in the history of pages.
const HISTORY: usize = 19;

/// The object at `[0x5917b4]`.
#[derive(Clone, Debug)]
pub struct Gameflow {
    /// The race that runs (+0x00).
    pub race: Race,
    /// The race that is being set up (+0x48).
    pub pending: Race,
    /// [`kind`].
    pub kind: i32,
    /// The kind that comes back when the options are left (+0xb94).
    kept_kind: i32,
    /// [`single`].
    pub single: i32,
    /// See [`Stage`].
    pub stage: Stage,
    /// See [`Move`].
    pub moved: Move,
    /// The page (+0xba8).
    pub module: Option<Module>,
    history: Vec<Option<Module>>,
    /// See [`Show`].
    pub show: Show,
    /// Car, cup, mode and track chosen last.
    pub choice: Current,
    /// The car that each player chose last (+0xc24).
    pub cars: [Option<usize>; 2],
    /// Livery letters that the players had before them on a car page (+0xc08).
    pub menu_liveries: [i32; 2],
    /// Number of the next quick race, 1..=6 (+0xc38).
    pub quick_race: i32,
    /// The player whose controls are shown (+0xb9c).
    pub controls_player: usize,
    /// Bit 0 of +0xc98: the driver asked for a save at the end of a round.
    pub save_asked: bool,
    /// Where a page of the save file returns to (0x8d9794, 0x8d97a0).
    pub after_file: (Stage, Option<Module>),
    /// The rewards that REWARDS shows (+0xc3c, +0xc40).
    pub rewards: [Option<Reward>; 2],
}

impl Default for Gameflow {
    /// 0x49faa0.
    fn default() -> Self {
        Self {
            race: Race::default(),
            pending: Race::default(),
            kind: 0,
            kept_kind: 0,
            single: 0,
            stage: Stage::Begin,
            moved: Move::None,
            module: None,
            history: Vec::new(),
            show: Show::Page,
            choice: Current::default(),
            cars: [None; 2],
            menu_liveries: [10, 0],
            quick_race: 1,
            controls_player: 0,
            save_asked: false,
            after_file: (Stage::Page, None),
            rewards: [None; 2],
        }
    }
}

impl Gameflow {
    /// 0x49c190 with 2 or 3. `None` leaves the page as it is. A page that was open before is gone back to.
    fn turn(&mut self, stage: Stage, module: Option<Module>, moved: Move) {
        (self.stage, self.moved) = (stage, moved);
        let Some(module) = module else { return };
        // 0x49fde0
        if self.history.contains(&Some(module)) {
            // 0x49fe20
            while !self.history.is_empty() && self.module != Some(module) {
                self.pop();
            }
            return;
        }
        if moved != Move::Replace {
            // 0x49fe50
            self.history.push(self.module);
            self.history.truncate(HISTORY);
        }
        self.module = Some(module);
    }

    /// 0x49fd90: the page before.
    fn pop(&mut self) {
        if let Some(module) = self.history.pop() {
            self.module = module;
        }
    }

    /// Another stage, no other page.
    pub fn go(&mut self, stage: Stage) {
        self.turn(stage, None, Move::Push);
    }

    /// The next page.
    pub fn open(&mut self, module: Module) {
        self.turn(Stage::Page, Some(module), Move::Push);
    }

    /// The next page in the place of this one.
    pub fn replace(&mut self, module: Module) {
        self.turn(Stage::Page, Some(module), Move::Replace);
    }

    /// The page before. Not for the pause menu, which has none (0x49f000).
    pub fn back(&mut self, stage: Stage) {
        (self.stage, self.moved) = (stage, Move::Back);
        self.pop();
    }

    /// 0x49fd50.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Number of pages behind this one (+0xbfc).
    pub fn depth(&self) -> usize {
        self.history.len()
    }

    /// 0x49fce0.
    pub fn set_kind(&mut self, kind: i32) {
        if kind == kind::OPTIONS {
            self.kept_kind = if (1..=7).contains(&self.kind) { self.kind } else { kind };
        }
        self.kind = kind;
    }

    /// 0x49fd30.
    pub fn keep_kind(&mut self, kind: i32) {
        self.kept_kind = kind;
    }

    /// The options are left: the kind before them (0x49c620).
    pub fn restore_kind(&mut self) {
        self.set_kind(self.kept_kind);
    }

    /// The kind of the race, as the career knows it. Over a race whose options are open it is still that of the race.
    pub fn flow(&self) -> Flow {
        let kind = if self.kind == kind::OPTIONS {
            self.kept_kind
        } else {
            self.kind
        };
        match (kind, self.single) {
            (kind::SINGLE_PLAYER, single::COMPETITION) => Flow::Cup,
            (kind::SINGLE_PLAYER, single::CHALLENGE) => Flow::Challenge,
            (kind::SINGLE_PLAYER, _) => Flow::Collection,
            (kind::SPLIT_SCREEN, _) => Flow::SplitScreen,
            (kind::NETWORK, _) => Flow::Network,
            _ => Flow::Quick,
        }
    }

    /// 0x49c4c0: the times of this kind of race go into the track records, and the table is shown.
    pub fn has_record_table(&self) -> bool {
        matches!(self.race.mode, 1 | 3 | 5 | 11)
    }

    /// 0x526f50: mode and track of a race become the chosen ones.
    pub fn choose(&mut self, race: &Race) {
        if race.mode != 0 {
            (self.choice.mode, self.choice.track) = (race.mode, race.track);
        }
    }

    /// 0x49c780.
    pub fn set_car(&mut self, player: usize, car: usize) {
        self.cars[player] = Some(car);
        if player == 0 {
            self.choice.car = car;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_was_open_before_is_gone_back_to() {
        let mut f = Gameflow::default();
        for module in [
            Module::Start,
            Module::GameFlow,
            Module::SingleplayerMode,
            Module::ChallengeSelect,
        ] {
            f.open(module);
        }
        assert_eq!(f.depth(), 4);
        f.open(Module::GameFlow);
        assert_eq!((f.module, f.depth()), (Some(Module::GameFlow), 2));
        f.replace(Module::DriverSelect);
        assert_eq!((f.module, f.depth()), (Some(Module::DriverSelect), 2));
        f.back(Stage::Page);
        assert_eq!((f.module, f.moved), (Some(Module::Start), Move::Back));
    }

    #[test]
    fn the_options_give_the_kind_of_game_back() {
        let mut f = Gameflow::default();
        f.set_kind(kind::SPLIT_SCREEN);
        f.set_kind(kind::OPTIONS);
        assert_eq!((f.kind, f.flow()), (kind::OPTIONS, Flow::SplitScreen));
        f.restore_kind();
        assert_eq!(f.kind, kind::SPLIT_SCREEN);
    }
}
