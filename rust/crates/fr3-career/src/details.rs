//! What DRIVER DETAILS counts, the order of the trophies, and the help boxes of a first visit (`progression.md` 7).

use crate::Career;
use crate::challenge::{THEMES_ON_SCREEN, cars_of_theme};
use crate::content::Content;
use crate::race_setup::Flow;
use crate::unlock::Item;

/// Numbers of SUMMARY as `have / all` (0x4c3f50, 0x4c4030, 0x4c4080, 0x4c40e0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Statistics {
    pub vehicles: [usize; 2],
    pub race_types: [usize; 2],
    pub tracks: [usize; 2],
    pub trophies: [usize; 2],
    /// The big number.
    pub percent: i32,
    /// Text id of the rating.
    pub rating: i32,
}

/// The trophies in the order of the cabinet (0x4c5b6c); 2, COLLECTION, is never given or shown.
pub const TROPHIES_ON_SCREEN: [usize; 3] = [1, 3, 4];

/// Text id and model of a trophy (0x4c19a0, 0x590e0c).
pub fn trophy_info(trophy: usize) -> (i32, &'static str) {
    match trophy {
        1 => (0x4fe, "TRO_CHAL"),
        3 => (0x4ff, "TRO_COMP"),
        4 => (0x500, "TRO_RACE"),
        _ => (0, "INVALID"),
    }
}

/// The items of a row of TROPHIES from left to right, first row first (0x4c5b28..0x4c5b6c, 0x4c7b40): the 28 tokens by
/// the theme order of the challenge page, shields 1..=7, cups 1..=14, trophies.
pub fn cabinet(content: &Content, kind: Item) -> Vec<usize> {
    match kind {
        Item::Token => {
            let themes = THEMES_ON_SCREEN.iter();
            themes.flat_map(|&t| cars_of_theme(content, t)).collect()
        }
        Item::Shield => (1..=7).collect(),
        Item::Cup => (1..=content.cups.len()).collect(),
        Item::Trophy => TROPHIES_ON_SCREEN.to_vec(),
        _ => Vec::new(),
    }
}

/// Pages that explain themselves until a result of their kind was seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpPage {
    /// Challenge select.
    Challenge = 1,
    /// Mode page of FORD COLLECTION.
    Collection = 2,
    /// Competition select.
    Competition = 3,
    /// Mode page of split screen.
    SplitScreen = 4,
}

impl HelpPage {
    /// Text id of the box and its announcer sample.
    pub fn info(self) -> (i32, i32) {
        match self {
            Self::Challenge => (0x1c2, 0xad),
            Self::Collection => (0x1c3, 0xb0),
            Self::Competition => (0x1c5, 0xb1),
            Self::SplitScreen => (0x1c4, 0xbb),
        }
    }
}

impl Career {
    /// The numbers of the SUMMARY page. The sizes of the lists include indices without an item: 0 of the modes, 0 and 2 of
    /// the trophies.
    pub fn statistics(&self) -> Statistics {
        let slot = self.current.unwrap_or(0);
        let part = |kind, unused| [self.unlocks.count(slot, kind), self.unlocks.size(kind) - unused];
        let profile = &self.profiles[slot];
        Statistics {
            vehicles: part(Item::Car, 0),
            race_types: part(Item::GameMode, 1),
            tracks: part(Item::Track, 0),
            trophies: part(Item::Trophy, 2),
            percent: profile.percent_complete(),
            rating: crate::rating::text(profile.rating),
        }
    }

    /// 0x4a0db0: whether a page still opens with its help box. Not when it is reached with BACK.
    pub fn needs_help(&self, page: HelpPage) -> bool {
        self.profile().is_some_and(|p| p.help_seen[page as usize] == 0)
    }

    /// 0x4a0d80 as called at 0x49bb9e..0x49bc72, when RACE_RESULTS closes: the help of this kind of game is not needed any
    /// more. Quick race and split screen share one mark; network games have none.
    pub fn results_seen(&mut self, flow: Flow) {
        let page = match flow {
            Flow::Challenge => HelpPage::Challenge,
            Flow::Collection => HelpPage::Collection,
            Flow::Cup => HelpPage::Competition,
            Flow::Quick | Flow::SplitScreen => HelpPage::SplitScreen,
            Flow::Network | Flow::Demo => return,
        };
        if let Some(p) = self.profile_mut() {
            p.help_seen[page as usize] = 1;
        }
    }
}
