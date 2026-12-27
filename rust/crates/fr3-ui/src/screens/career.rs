//! Career and race-end screens (`ui-career.md`). Task: ui-career.
//!
//! | file | screens |
//! |---|---|
//! | `menus` | SINGLE PLAYER, DRIVER DETAILS, SUMMARY |
//! | `competition` | the cups' map, COMPETITION DETAILS |
//! | `intro` | the text over the films before a cup and before a round |
//! | `challenge` | themes and cars of SHUFFLE CHALLENGE |
//! | `instructions` | rules of a mode before a challenge and from the pause menu |
//! | `pause` | pause menu, RACE END, END OF ROUND |
//! | `results` | RACE RESULTS |
//! | `tables` | FINISHING POSITIONS and COMPETITION STATUS, TRACK RECORDS |
//! | `cup_end` | END OF COMPETITION |
//! | `rating` | DRIVER RATING |
//! | `rewards` | REWARDS |
//! | `records` | DRIVER RECORDS |
//! | `trophies` | TROPHIES with the strip of locked items |
//!
//! Every position, colour and time that the code does not set is in the `.UI` file. Modules that no gameflow opens
//! have no screen here: COLLECTION_STATUS, DRIVER_RECORDS and END_OF_ALL_COMPETITIONS (`ui-career.md` 19).

mod challenge;
mod competition;
mod cup_end;
mod instructions;
mod intro;
mod menus;
mod model;
mod pause;
mod rating;
mod records;
mod results;
mod rewards;
mod tables;
#[cfg(test)]
mod tests;
mod trophies;

use crate::Module;
use crate::engine::tree::{Callback, Channel, MODE_SHOW_AND_HIDE, Object, rgba};
use crate::engine::{Buttons, Handle, Screen};
use fr3_api::ui2d::{Argb, Layer, Prim};
use fr3_base::{Real, r};
use fr3_career::text::Texts;

/// The screen of a module of this group.
pub fn screen(module: Module) -> Option<Box<dyn Screen>> {
    Some(match module {
        Module::SingleplayerMode => Box::<menus::SinglePlayer>::default(),
        Module::DriverDetails => Box::<menus::DriverDetails>::default(),
        Module::DriverStats => Box::<menus::Summary>::default(),
        Module::CompetitionSelect => Box::<competition::Select>::default(),
        Module::CompetitionDescription => Box::<competition::Details>::default(),
        Module::CompetitionIntro => Box::new(intro::Intro::cup()),
        Module::RoundIntro => Box::new(intro::Intro::round()),
        Module::ChallengeSelect => Box::<challenge::Select>::default(),
        Module::Instructions | Module::PauseInstructions => Box::<instructions::Instructions>::default(),
        Module::PauseOptionsPlayer1 | Module::PauseOptionsPlayer2 => Box::<pause::Pause>::default(),
        Module::RaceEnd => Box::<pause::RaceEnd>::default(),
        Module::EndOfRound => Box::<pause::EndOfRound>::default(),
        Module::RaceResults => Box::<results::Results>::default(),
        Module::RoundResults | Module::CompetitionStatus | Module::CompetitionResults | Module::NetPositions => {
            Box::<tables::Positions>::default()
        }
        Module::HighScoreTable => Box::<tables::TrackRecords>::default(),
        Module::EndOfCompetitionSequence => Box::<cup_end::CupEnd>::default(),
        Module::DriverRating => Box::<rating::Rating>::default(),
        Module::Rewards => Box::<rewards::Rewards>::default(),
        Module::DriverpHighScores => Box::<records::Records>::default(),
        Module::TrophyCollection => Box::<trophies::Trophies>::default(),
        _ => return None,
    })
}

/// Text of the tables, and of the row of the player.
const TABLE: Argb = rgba(200, 200, 200, 255);
const OWN_ROW: Argb = rgba(255, 255, 153, 255);
/// Text over a race.
const GREY: Argb = rgba(204, 204, 204, 255);
const WHITE: Argb = rgba(255, 255, 255, 255);
/// The yellow of emblems and mode pictures.
const EMBLEM: Argb = rgba(255, 249, 135, 255);

/// Ids of the words that all pages share.
mod text {
    pub const DRIVER: i32 = 0x2ae;
    pub const VEHICLE: i32 = 0x2ab;
    pub const LAP_TIME: i32 = 0x2b1;
    pub const TRACK: i32 = 0x1d5;
    pub const VEHICLE_CLASS: i32 = 0x381;
    pub const DIFFICULTY: i32 = 0x1d9;
    pub const COMPETITION_STATUS: i32 = 0x2db;
    pub const RATING: i32 = 0x48d;
    pub const ROUND: i32 = 0x51a;
    pub const YES: i32 = 0x2cf;
    pub const NO: i32 = 0x2b6;
    pub const OK: i32 = 0x2b9;
    pub const CANCEL: i32 = 0x2aa;
}

/// A decimal number of the exe, which is a double there and is cut to an f32 when it is stored.
fn cut(v: f64) -> f32 {
    Real::new(v).s()
}

/// 0x4a4740: text id of EASY, MEDIUM, HARD.
fn level_text(level: i32) -> i32 {
    match level {
        1 => 0x10d,
        2 => 0x10f,
        _ => 0x10e,
    }
}

/// `1ST` .. `6TH` (0x4aed80); `-` for no place.
fn ordinal(texts: &Texts, place: i32) -> String {
    if !(1..=6).contains(&place) {
        return "-".into();
    }
    format!("{}{}", texts.get(0x2c2 + place), texts.get(suffix(place)))
}

/// 0x4bf0e0: text id of what follows the number of a place.
fn suffix(place: i32) -> i32 {
    match place {
        1 => 0x2cd,
        2 => 0x2cb,
        3 => 0x2cc,
        _ => 0x2ce,
    }
}

/// The name of a picture of a mode for 0x47e8e0 and 0x47e950.
fn mode_picture(icon: &str) -> String {
    format!("GRAPHICS\\GAME\\COMMON\\MODEICON\\{icon}.PSD")
}

/// The name of a cup's picture.
fn cup_picture(icon: &str) -> String {
    format!("GRAPHICS\\GAME\\CMPICON\\{icon}.PSD")
}

/// 0x52dd90: `mm:ss.cc`.
fn time_text(time: f32) -> String {
    let n = (r(time.abs()) * 100.0f32).to_i32();
    let sign = if time < 0.0 { "-" } else { "" };
    format!("{sign}{:02}:{:02}.{:02}", n / 6000, n % 6000 / 100, n % 100)
}

/// What the pages do with their objects again and again.
impl Handle<'_, '_> {
    /// The hook of the SCREEN runs on show and on hide.
    fn hook_both(&mut self) {
        let root = self.tree.root();
        self.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
    }

    /// An object that takes the focus and Enter.
    fn hook_button(&mut self, o: Object) {
        self.tree[o].on_activate = Callback::Screen;
        self.tree[o].on_event = Callback::Screen;
    }

    /// 0x481be0: the end of the position clock is told, or not any more.
    fn on_arrival(&mut self, o: Object, on: bool) {
        self.tree.clock_mut(o, Channel::Position).end = if on { Callback::Screen } else { Callback::None };
    }

    fn show_ids(&mut self, ids: &[&str], on: bool) {
        for id in ids {
            let o = self.tree.get(id);
            self.tree.set_drawable(o, on);
        }
    }

    fn word(&self, id: i32) -> String {
        self.tree.texts.get(id).to_owned()
    }

    /// The same sentence for `WORD : value`.
    fn labelled(&self, label: i32, value: &str) -> String {
        format!("{} : {value}", self.tree.texts.get(label))
    }

    /// 0x4a3d60 for a row without a value: the bar slides to it, its icons show.
    fn bar_to(&mut self, o: Object) {
        self.value_row(o, false, false, false);
    }

    /// 0x4b8020 with YES and NO.
    fn ask(&mut self, question: i32) {
        let question = self.word(question);
        self.open_message(&question, Buttons::Two, true);
        let (yes, no) = (self.word(text::YES), self.word(text::NO));
        self.message_buttons(&yes, &no);
    }

    /// 0x4b8660: a help box that covers the page, with what the announcer says.
    fn help_box(&mut self, page: fr3_career::details::HelpPage) {
        let (text, speech) = page.info();
        let text = self.word(text);
        self.open_message(&text, Buttons::One, true);
        self.speech(speech as u16);
    }

    /// Light text colours of a row over a race; a row that cannot be chosen is grey.
    fn light_row(&mut self, o: Object, enabled: bool) {
        use crate::engine::handle::colours;
        if enabled {
            self.tree.set_font_colour(o, colours::LIGHT);
            self.tree.set_highlighted_font_colour(o, colours::LIGHT_FOCUS);
        } else {
            self.tree.set_font_colour(o, colours::DISABLED);
        }
        self.tree.set_disabled(o, !enabled);
    }

    /// 0x419700: a straight line, `half` pixels to both sides.
    pub(super) fn line(&mut self, from: [f32; 2], to: [f32; 2], half: f32, colour: Argb) {
        self.send_clip();
        self.out.push(
            Layer::Menu,
            Prim::Line {
                points: vec![from, to],
                width: (r(half) * 2.0).s(),
                colour,
                picture: None,
            },
        );
    }

    /// Two pixels of the window as fractions.
    fn pixels(&self, n: f32) -> [f32; 2] {
        self.tree.screen.map(|v| (r(n) / Real::int(v)).s())
    }
}
