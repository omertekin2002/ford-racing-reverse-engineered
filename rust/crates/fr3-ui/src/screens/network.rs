//! Network menus and lobby (`multiplayer.md` 8.1). Task: multiplayer.
//!
//! | module | file | values that it leaves |
//! |---|---|---|
//! | NET_MENU | [`menu`] | 0x27 CREATE GAME SESSION, 0x28 LAN SEARCH, 0x29 INTERNET, each with its own number |
//! | NET_CREATE, NET_ALTER_SETTINGS | [`create`] | 0x2b: 0; after settings 1 when track or class is another one |
//! | NET_LOBBY | [`lobby`] | 0x25 SETTINGS, 0x26 SELECT CAR, 0x2a START MATCH: 1 |
//! | NET_QUICK_SEARCH, NET_OPTI_SEARCH, NET_CONNECTING_TO_SERVER | [`search`] | - |
//! | NET_OPTI_SEARCH_SETTINGS | [`filter`] | - |
//! | NET_OPTI_MATCH_LIST | [`list`] | - |
//! | ENTER_GAME_SERVER | [`address`] | - |
//!
//! They see [`crate::NetView`] and ask with [`crate::NetAction`]. Some name the module that comes next themselves: [`crate::Ui::take_forced`].
//! The modules NET_GAMES, NET_QUICK_MATCH, NET_SEARCH and NET_POSITIONS cannot be reached in the original and have no screen.

pub mod address;
pub mod create;
pub mod filter;
pub mod list;
pub mod lobby;
pub mod menu;
pub mod search;
#[cfg(test)]
mod tests;

use crate::Module;
use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Callback, Handle, Object, Screen};
use fr3_base::{Real, r};

/// Texts that several pages show.
mod text {
    pub const ANY: i32 = 0x2a7;
    pub const CLASS: i32 = 0x1d1;
    pub const COLLISIONS: i32 = 0x379;
    pub const LAPS: i32 = 0x195;
    pub const OFF: i32 = 0x2b8;
    pub const ON: i32 = 0x2ba;
    pub const TRACK: i32 = 0x1d5;
}

/// The screen of a module of this group.
pub fn screen(module: Module) -> Option<Box<dyn Screen>> {
    match module {
        Module::NetMenu => Some(Box::<menu::NetMenu>::default()),
        Module::NetCreate | Module::NetAlterSettings => Some(Box::<create::Create>::default()),
        Module::NetLobby => Some(Box::<lobby::Lobby>::default()),
        Module::NetQuickSearch | Module::NetOptiSearch | Module::NetConnectingToServer => {
            Some(Box::<search::Search>::default())
        }
        Module::NetOptiSearchSettings => Some(Box::new(filter::Filter)),
        Module::NetOptiMatchList => Some(Box::<list::MatchList>::default()),
        Module::EnterGameServer => Some(Box::<address::Address>::default()),
        _ => None,
    }
}

impl Handle<'_, '_> {
    fn net_word(&self, id: i32) -> String {
        self.tree.texts.get(id).to_owned()
    }

    /// `WORD : value`.
    fn net_line(&self, word: i32, value: &str) -> String {
        format!("{} : {value}", self.tree.texts.get(word))
    }

    /// Text id of a track of the content list.
    fn net_track(&self, track: usize) -> i32 {
        self.cx.career.content.tracks.get(track).map_or(0, |t| t.text)
    }

    /// The SCREEN's hook runs when it opens and when it closes.
    fn net_hooks(&mut self) {
        let root = self.tree.root();
        self.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
    }

    /// Focus and Enter of an object come to the screen.
    fn net_button(&mut self, id: &str) -> Object {
        let o = self.tree.get(id);
        self.tree[o].on_activate = Callback::Screen;
        self.tree[o].on_event = Callback::Screen;
        o
    }

    /// The lower edge of an object: as a fraction, and in pixels for the lines.
    fn net_edge(&self, top: f32, o: Object) -> (f32, f32) {
        let edge = (r(self.tree.size_fraction(o, 1)) + top).s();
        (edge, (Real::int(self.tree.screen[1]) * edge).s())
    }

    /// Lines from side to side.
    fn net_lines(&mut self, edges: &[f32], colour: u32) {
        let [width, height] = self.tree.screen;
        let half = (Real::int(height) * 0.001_041_f32).s();
        for &y in edges {
            self.line([0.0, y], [width as f32, y], half, colour);
        }
    }
}
