//! CAR.UI: class and car (0x4a9630 .. 0x4ac04a, the plugin's pages P:1210, P:1520, P:abb0, P:dfd0; `ui-race-setup.md` 3, `addons-plugin.md` 4).

use super::grid::{Grid, Shape, Start};
use super::turntable::Turntable;
use super::{AfterExit, CAR, SPLIT_SCREEN, unlocked};
use crate::Module;
use crate::engine::loader::{MODEL_SET, Request};
use crate::engine::tree::{Channel, MODE_SHOW_AND_HIDE};
use crate::engine::{Animation, Callback, Event, Handle, InputMode, Object, Screen, rgba};
use fr3_api::input::RawInput;
use fr3_api::sound::UiSound;
use fr3_base::{Real, r};
use fr3_career::content::{class_allowed_in, class_info};
use fr3_career::unlock::Item;
use fr3_input::Context as Keys;

/// 0x4a9630
const GRID: Shape = Shape {
    rows: 2,
    columns: 8,
    at: [f32::from_bits(0x3d83_571d), f32::from_bits(0x3f1e_b852)],
    from: Start::Above(-0.5),
    size: [0.103_125, 0.102_083],
    focused_size: [0.111_125, 0.112_083],
    focused_at: [-0.004, -0.005],
    frame_size: [[0.119_125, 0.122_083], [0.103_125, 0.102_083]],
};
/// Cars on a page.
const PAGE: usize = 16;
/// Keys that turn a page back and on: PageUp and `[`, PageDown and `]`.
const PAGE_KEYS: [[u8; 2]; 2] = [[0xc9, 0x1a], [0xd1, 0x1b]];
/// Names of the bars, the number of their value in CAR_PERFORMANCE and their start, s.
const BARS: [(&str, usize, f32); 4] = [
    ("TOPSPEED", 4, 0.0),
    ("AGILITY", 3, f32::from_bits(0x3dcc_cccd)),
    ("ACCELERATION", 1, f32::from_bits(0x3e4c_cccd)),
    ("WEIGHT", 5, f32::from_bits(0x3e99_999a)),
];
/// Seconds of each of the two moves of a bar.
const BAR_LENGTH: f32 = f32::from_bits(0x3e19_999a);
/// A picture of a car that can be had, and of one that cannot.
const OPEN: u32 = rgba(255, 255, 255, 255);
const SHUT: u32 = rgba(0x60, 0x60, 0x60, 255);

/// Objects of the page.
#[derive(Clone, Debug)]
struct Parts {
    /// MATRIXWINDOW.
    matrix: Object,
    /// GROUPWINDOW: the classes, with a bar.
    classes: Object,
    classes_bar: Object,
    /// CARNAMEWINDOW, its bar and CARNAME.
    name_window: Object,
    name_bar: Object,
    name: Object,
    /// CARINFOWINDOW.
    info: Object,
    livery_icon: Object,
    livery_text: Object,
    locked: Object,
    refused: Object,
    bars: [Object; 4],
    grid: Grid,
}

/// Modules 1, 5 and 0x1d.
#[derive(Debug, Default)]
pub struct CarSelect {
    parts: Option<Parts>,
    /// 0x591aec: the player who chooses.
    player: usize,
    /// 0x591af0
    class: i32,
    /// 0x591b18
    module: Option<Module>,
    /// 0x7982765c, 0x7982767c: button of each class, and whether the mode allows it.
    buttons: [Option<(Object, bool)>; 8],
    /// Page of the grid (P:a5490).
    page: usize,
    /// 0x591b14, 0x591b10: the car whose files are wanted.
    wanted: Option<(usize, Request)>,
    /// 0x591ae8: livery by its place in the car's list.
    livery: usize,
    /// 0x591af4 .. 0x591b00, in the order of [`BARS`].
    ratings: [f32; 4],
    turntable: Turntable,
    after_exit: AfterExit,
    /// The pictures are on their way to the second page.
    opening: bool,
    /// The keys of the car page are on (0x4ab170).
    page_keys: bool,
    /// The keys that turn a page back and on were down at the last picture (P:c998c).
    turn_keys: [bool; 2],
    /// Steps of the mouse wheel since the last picture (0x590804).
    wheel: f32,
}

impl CarSelect {
    fn parts(&self) -> &Parts {
        self.parts.as_ref().expect("made when the file was read")
    }

    /// 0x4abe80: the cup's car select always has MODEL_T.
    fn allowed(&self, car: usize, h: &Handle) -> bool {
        let model_t = || h.cx.career.content.car_by_name("MODEL_T") == Some(car);
        self.module == Some(Module::CompetitionCarSelect) && model_t() || unlocked(h, Item::Car, car)
    }

    /// 0x4a20c0, 0x4a20f0: the letter that the player has chosen for a car, as its place among the car's liveries.
    fn livery_of(&self, car: usize, h: &Handle) -> usize {
        let career = &*h.cx.career;
        let liveries = &career.content.cars[car].liveries;
        let letter = career.profile().map(|p| p.liveries[self.player][car]);
        let found = liveries.iter().position(|l| Some(l.letter) == letter);
        found.unwrap_or(liveries.len())
    }

    /// 0x4a5140
    fn set_picture(&self, slot: Object, car: usize, h: &mut Handle) {
        let liveries = &h.cx.career.content.cars[car].liveries;
        let livery = liveries.get(self.livery_of(car, h));
        let name = livery.map(|l| format!("GRAPHICS\\GAME\\MATRIX\\{}.PSD", l.picture));
        let picture = name.map(|n| h.texture(&n));
        h.tree.set_texture(slot, picture);
    }

    /// 0x4a9b90
    fn show(&mut self, h: &mut Handle) {
        self.player = 0;
        self.module = Some(h.module);
        self.after_exit = AfterExit::Open;
        self.opening = false;
        self.class = h.cx.flow.cars[0].map_or(1, |c| h.cx.career.content.cars[c].class);
        let mode = h.cx.flow.race.mode;
        for (i, class) in h.cx.career.content.classes().into_iter().enumerate() {
            let button = h.tree.get(&format!("BUTTON{}", i + 1));
            self.buttons[class as usize] = Some((button, mode == 0 || class_allowed_in(class, mode)));
            h.tree.set_drawable(button, true);
            let text = h.tree.texts.find(class_info(class).text).unwrap_or(0);
            let n = &mut h.tree[button];
            n.item = class;
            (n.on_activate, n.on_event) = (Callback::Screen, Callback::Screen);
            h.tree.set_text_id(button, text);
            h.tree.set_disabled(button, false);
        }
        self.parts().grid.reset(h);
        if h.cx.flow.from_back {
            self.open(h);
        } else if h.module == Module::CompetitionCarSelect {
            let career = &*h.cx.career;
            let cup = career.current.map(|slot| career.cups[slot].car);
            let car = cup.and_then(|c| usize::try_from(c).ok()).unwrap_or(0);
            self.open_class(career.content.cars[car].class, h);
        } else if h.module == Module::NetCarSelect {
            // without a session no page opens
            if h.cx.flow.network_class != 0 {
                self.open_class(h.cx.flow.network_class, h);
            }
        } else {
            self.class_page(h);
        }
    }

    /// 0x4a9da9, 0x4a9dce: the class is settled.
    fn open_class(&mut self, class: i32, h: &mut Handle) {
        self.class = class;
        if let Some((button, _)) = self.buttons[class as usize] {
            self.class_focus(button, h);
        }
        self.open(h);
    }

    /// 0x4a9e07
    fn hide(&mut self, h: &mut Handle) {
        self.set_page_keys(false, h);
        self.unload(h);
    }

    /// 0x4abd80
    fn unload(&mut self, h: &mut Handle) {
        self.turntable.clear();
        if let Some((_, files)) = self.wanted.take() {
            h.ctl.loader.cancel(files);
        }
    }

    /// 0x4aa4a3, 0x477b80. The pages of a cup and of a network game leave BACK to the menu.
    fn set_page_keys(&mut self, on: bool, h: &mut Handle) {
        self.page_keys = on;
        let own_back = !matches!(self.module, Some(Module::CompetitionCarSelect | Module::NetCarSelect));
        if own_back {
            h.ctl.handles_back = on;
            let keys = if on { Keys::CarPage } else { Keys::Menu(0) };
            h.cx.input.set_context(keys, None);
        }
    }

    /// 0x4a9e70
    fn class_page(&mut self, h: &mut Handle) {
        if self.turntable.has_model() {
            self.unload(h);
        }
        let p = self.parts().clone();
        h.tree.set_drawable(p.classes, true);
        for o in [p.info, p.name_window, p.grid.frame] {
            h.tree.set_drawable(o, false);
        }
        h.tree.set_y(p.matrix, -0.5);
        Self::set_background("GRAPHICS\\GAME\\BKGNDS\\CAR.PSD", h);
        h.tree.release(h.tree.root());
        if let Some((button, _)) = self.buttons[self.class as usize] {
            self.set_focus(button, h);
        }
        h.show_standard_in(p.classes, 0x19c, true, true);
    }

    fn set_background(name: &str, h: &mut Handle) {
        let picture = h.tree.assets.textures.index(name);
        h.tree.set_texture_index(h.tree.root(), picture);
    }

    /// P:dfd0: the page with the player's car.
    fn class_focus(&mut self, button: Object, h: &mut Handle) {
        let cars = h.cx.career.content.cars_of_class(h.tree[button].item);
        let own = cars.iter().rposition(|&c| Some(c) == h.cx.flow.cars[self.player]);
        self.page = own.unwrap_or(0) / PAGE;
        self.wheel = 0.0;
        self.fill(button, h);
    }

    /// 0x4a9f70 and P:1210: the grid shows a page of a class.
    fn fill(&mut self, button: Object, h: &mut Handle) {
        let class = h.tree[button].item;
        let cars = h.cx.career.content.cars_of_class(class);
        let pages = cars.len().div_ceil(PAGE).max(1);
        let p = self.parts().clone();
        let mut shown = cars.iter().skip(self.page * PAGE);
        let mut empty = Vec::new();
        for &slot in &p.grid.slots {
            let Some(&car) = shown.next() else {
                empty.push(slot);
                continue;
            };
            h.tree.set_drawable(slot, true);
            h.tree[slot].item = car as i32 + 1;
            self.set_picture(slot, car, h);
            let colour = if self.allowed(car, h) { OPEN } else { SHUT };
            h.tree.set_colour(slot, colour);
            h.tree.set_highlighted_colour(slot, colour);
            h.tree.restart(slot);
        }
        let allowed = self.buttons[class as usize].is_some_and(|b| b.1);
        h.tree.set_drawable(p.refused, !allowed);
        if !allowed {
            let text = h.tree.texts.get(0x514).to_owned();
            h.tree.set_text(p.refused, text);
        }
        for slot in empty {
            h.tree.set_texture(slot, None);
            h.tree.set_drawable(slot, false);
            h.tree[slot].item = 0;
        }
        h.move_bar(p.classes_bar, button);

        // the plugin: with more than one page the upper and the lower edge of the grid lead to the others
        for column in 0..8 {
            let [upper, lower] = [p.grid.slots[column], p.grid.slots[column + 8]];
            let one = pages == 1;
            let below = (one || h.tree.is_drawable(lower)).then_some(lower);
            h.tree[upper].links[2] = one.then_some(lower);
            h.tree[upper].links[3] = below;
            h.tree[lower].links[2] = Some(upper);
            h.tree[lower].links[3] = one.then_some(upper);
        }
        let texts = if pages == 1 {
            [String::new(), String::new()]
        } else {
            [format!("PAGE {}/{pages}", self.page + 1), "PGUP/PGDN PAGE".into()]
        };
        for (id, text) in ["FR3_PAGE_COUNTER", "FR3_PAGE_HELPER_TEXT"].into_iter().zip(texts) {
            if let Some(o) = h.tree.find(id) {
                h.tree.set_text(o, text);
            }
        }
    }

    /// P:1520
    fn turn_page(&mut self, slot: Object, on: bool, h: &mut Handle) {
        if h.ctl.deferred {
            return;
        }
        let Some((button, _)) = self.buttons[self.class as usize] else {
            return;
        };
        let pages = h.cx.career.content.cars_of_class(self.class).len().div_ceil(PAGE);
        if pages < 2 {
            return;
        }
        let grid = self.parts().grid.clone();
        let column = grid.index(slot).map_or(0, |i| i % 8);
        self.page = (self.page + if on { 1 } else { pages - 1 }) % pages;
        self.fill(button, h);
        let first = if on { [column, column + 8] } else { [column + 8, column] };
        let mut order = first.into_iter().chain((0..PAGE).rev());
        if let Some(i) = order.find(|&i| h.tree.is_drawable(grid.slots[i])) {
            self.set_focus(grid.slots[i], h);
        }
        h.sound(UiSound::Horizontal);
    }

    /// 0x4aa270
    fn class_accept(&mut self, button: Object, h: &mut Handle) {
        self.class = h.tree[button].item;
        if !self.buttons[self.class as usize].is_some_and(|b| b.1) {
            h.tree.release(button);
            return;
        }
        h.speech(class_info(self.class).speech as u16);
        let window = self.parts().classes;
        h.accept_transition_in(window);
        h.ctl.deferred = true;
        self.after_exit = AfterExit::Open;
    }

    /// 0x4aa330: the pictures go down to their place, then the car page opens.
    fn open(&mut self, h: &mut Handle) {
        // one more on the stack than the exit animation has put there: it stays when that one goes
        (h.ctl.put_aside, h.ctl.input) = (None, InputMode::Ignored);
        self.opening = true;
        let p = self.parts().clone();
        Self::set_background("GRAPHICS\\GAME\\COMMON\\GRADB.PSD", h);
        h.tree.set_drawable(p.grid.frame, false);
        h.tree.set_drawable(p.classes, false);
        h.tree.set_y(p.matrix, 0.0);
        h.tree.clock_mut(p.grid.slots[0], Channel::Position).end = Callback::Screen;
        h.tree.restart(p.matrix);
    }

    /// 0x4aa3e0
    fn car_page(&mut self, h: &mut Handle) {
        self.turntable.start();
        let own = h.cx.flow.cars[self.player];
        let title = match (h.cx.flow.flow == SPLIT_SCREEN, self.player) {
            (false, _) => 0x199,
            (true, 1) => 0x19b,
            (true, _) => 0x19a,
        };
        let p = self.parts().clone();
        for o in [p.info, p.name_window, p.grid.frame] {
            h.tree.set_drawable(o, true);
        }
        h.tree.release(h.tree.root());
        h.show_standard_in(p.info, title, true, true);
        h.set_up_menubar(p.name_bar);
        self.set_page_keys(true, h);

        let class_of = |h: &Handle, car: usize| h.cx.career.content.cars[car].class;
        let own = own.filter(|&c| self.allowed(c, h) && class_of(h, c) == self.class);
        let mut chosen = false;
        for &slot in &p.grid.slots {
            let Some(car) = (h.tree[slot].item as usize).checked_sub(1) else {
                continue;
            };
            let take = match own {
                Some(own) => own == car,
                None => !chosen && self.allowed(car, h),
            };
            if take {
                self.set_focus(slot, h);
                chosen = true;
            }
            let colour = if self.allowed(car, h) { OPEN } else { SHUT };
            h.tree.set_highlighted_colour(slot, colour);
        }
        if !chosen {
            self.set_focus(p.grid.slots[0], h);
        }
        p.grid.show_frame(h);
        for axis in 0..2 {
            let v = h.tree.position_end(p.name, axis);
            h.tree.move_start(p.name_bar, axis, v);
        }
        for axis in 0..2 {
            let v = h.tree.position_end(p.name, axis);
            h.tree.move_end(p.name_bar, axis, v);
        }
        self.turntable.enter();
    }

    /// 0x4aa900
    fn car_focus(&mut self, slot: Object, h: &mut Handle) {
        let Some(car) = (h.tree[slot].item as usize).checked_sub(1) else {
            return;
        };
        let allowed = self.allowed(car, h);
        if allowed {
            self.livery = self.livery_of(car, h);
            // 0x4aa977
            let letter = h.cx.career.profile().map_or(0, |p| p.liveries[self.player][car]);
            h.ctl.menu_liveries[self.player] = letter.into();
            // 0x4aa2b0: every picture of the page in the colours of the player who chooses now
            let cars = h.cx.career.content.cars_of_class(self.class);
            let slots = self.parts().grid.slots.clone();
            for (slot, car) in slots.into_iter().zip(cars.into_iter().skip(self.page * PAGE)) {
                self.set_picture(slot, car, h);
            }
        }
        self.unload(h);
        self.wanted = Some((car, h.ctl.loader.request(MODEL_SET)));
        let record = &h.cx.career.content.cars[car];
        let (name, liveries, theme) = (record.text, record.liveries.len(), record.theme);
        let ratings = BARS.map(|b| record.performance[b.1]);

        let p = self.parts().clone();
        let (text, green) = match (allowed, theme) {
            (true, _) => (0, 255),
            (false, 0) => (0x4c6, 0),
            (false, _) => (0x4c7, 0),
        };
        h.tree.set_text_id(p.locked, text);
        h.tree.set_colour(p.grid.frame, rgba(255, green, 0, 255));
        h.tree.set_text_id(p.name, name);
        h.tree.restart(p.name);
        let more = unlocked(h, Item::Liveries, car) && liveries > 1 && allowed;
        h.tree.set_drawable(p.livery_text, more);
        h.tree.set_drawable(p.livery_icon, more);
        if allowed {
            self.ratings = ratings;
            for (o, (_, _, offset)) in p.bars.into_iter().zip(BARS) {
                h.tree.clock_mut(o, Channel::Position).end = Callback::Screen;
                h.tree.set_offset(o, offset);
                h.tree.set_length(o, BAR_LENGTH);
                h.tree.grow_start(o, 0, 0.0);
                h.tree.grow_end(o, 0, 1.0);
                h.tree.set_colour_start(o, OPEN & 0x00ff_ffff);
                h.tree.set_colour_end(o, OPEN);
                h.tree.restart(o);
            }
        }
        for o in p.bars {
            h.tree.set_drawable(o, allowed);
        }
        p.grid.frame_slot(h, slot);
    }

    /// 0x4ab360: a bar was full; now it goes back to its value, in eighths.
    fn bar_full(&self, bar: usize, h: &mut Handle) {
        let o = self.parts().bars[bar];
        h.tree.clock_mut(o, Channel::Position).end = Callback::None;
        h.tree.set_offset(o, 0.0);
        h.tree.set_colour(o, OPEN);
        h.tree.grow_start(o, 0, 1.0);
        let eighths = ((r(self.ratings[bar]) + 0.05f32) * 8.0).to_i32();
        h.tree.grow_end(o, 0, (Real::int(eighths) * 0.125).s());
        h.tree.restart(o);
    }

    /// 0x4ab0a0
    fn car_accept(&mut self, slot: Object, h: &mut Handle) {
        let Some(car) = (h.tree[slot].item as usize).checked_sub(1) else {
            return;
        };
        if !self.allowed(car, h) {
            h.ctl.accept_sound = Some(UiSound::Locked);
            return;
        }
        h.put_number(CAR + self.player as i32, car as i32);
        let speech = h.cx.career.content.cars[car].speech;
        h.speech(speech as u16);
        self.set_page_keys(false, h);
        if self.wanted.is_some() && !self.turntable.has_model() {
            self.unload(h);
        }
        self.player += 1;
        let players = 1 + usize::from(h.cx.flow.flow == SPLIT_SCREEN);
        if self.player < players {
            self.car_page(h);
        } else {
            self.leave(h);
        }
    }

    /// 0x4aa710
    fn leave(&mut self, h: &mut Handle) {
        let p = self.parts().clone();
        h.tree.set_y(p.matrix, 0.5);
        for &slot in &p.grid.slots {
            if h.focus() == Some(slot) {
                h.tree.clock_mut(slot, Channel::Position).animation = Animation::Backward;
                h.tree.restart(slot);
                h.tree.clock_mut(slot, Channel::Position).active = false;
                let y = (r(h.tree.position_start(p.grid.frame, 1)) - 0.5).s();
                h.tree.set_y(p.grid.frame, y);
            } else {
                h.tree.restart(slot);
            }
        }
        self.set_focus(p.grid.frame, h);
        for o in p.bars {
            h.tree.set_colour(o, OPEN & 0x00ff_ffff);
        }
        h.accept_transition_in(p.info);
        h.ctl.deferred = true;
        self.turntable.leave();
        let last = p.grid.last_visible(h);
        h.tree.clock_mut(last, Channel::Position).end = Callback::Screen;
        self.after_exit = AfterExit::Leave {
            page: false,
            pictures: false,
        };
    }

    /// 0x4aa8b0, 0x4aa330
    fn exit_over(&mut self, h: &mut Handle) {
        match &mut self.after_exit {
            AfterExit::Open => self.open(h),
            AfterExit::Leave { pictures: true, .. } => {
                self.unload(h);
                h.done();
            }
            AfterExit::Leave { page, .. } => *page = true,
        }
    }

    /// 0x4aa3c0, 0x4aa8d0: a picture has arrived.
    fn arrived(&mut self, slot: Object, h: &mut Handle) {
        h.tree.clock_mut(slot, Channel::Position).end = Callback::None;
        if std::mem::take(&mut self.opening) {
            h.ctl.input = InputMode::Menu;
            self.car_page(h);
            return;
        }
        match &mut self.after_exit {
            AfterExit::Leave { page: true, .. } => h.done(),
            AfterExit::Leave { pictures, .. } => *pictures = true,
            AfterExit::Open => {}
        }
    }

    /// 0x4ab230
    fn back(&mut self, h: &mut Handle) {
        self.set_page_keys(false, h);
        self.player = 0;
        self.class_page(h);
    }

    /// 0x4ab260: C.
    fn next_livery(&mut self, h: &mut Handle) {
        let Some(slot) = h.focus() else { return };
        let car = (h.tree[slot].item as usize).checked_sub(1);
        let change = car.filter(|&car| {
            unlocked(h, Item::Liveries, car)
                && h.cx.career.content.cars[car].liveries.len() > 1
                && self.turntable.has_model()
                && unlocked(h, Item::Car, car)
        });
        let Some(car) = change else {
            h.sound(UiSound::Locked);
            return;
        };
        let liveries = &h.cx.career.content.cars[car].liveries;
        self.livery += 1;
        if self.livery >= liveries.len() {
            self.livery = 0;
        }
        let letter = liveries[self.livery].letter;
        let player = self.player;
        if let Some(profile) = h.cx.career.profile_mut() {
            profile.liveries[player][car] = letter;
        }
        // 0x4ab307
        h.ctl.menu_liveries[player] = letter.into();
        self.set_picture(slot, car, h);
        h.sound(UiSound::Accept);
        self.put_model(car, h);
    }

    /// 0x4ab8d0
    fn put_model(&mut self, car: usize, h: &mut Handle) {
        let career = &*h.cx.career;
        let letter = career.profile().map_or(0, |p| p.liveries[self.player][car]);
        self.turntable.put(h.files, &career.content.cars[car].model, letter);
    }

    /// Draw callback of MATRIXWINDOW: the plugin's look at its keys (P:abb0), then the turntable (0x4ab480).
    fn matrix_drawn(&mut self, h: &mut Handle) {
        let wheel = std::mem::take(&mut self.wheel);
        let down = PAGE_KEYS.map(|keys| keys.into_iter().any(|k| h.cx.input.key_down(k)));
        for (i, wheel) in [wheel > 0.0, wheel < 0.0].into_iter().enumerate() {
            let pressed = down[i] && !self.turn_keys[i];
            let slot = h.focus().filter(|&o| self.parts().grid.index(o).is_some());
            if let Some(slot) = slot.filter(|_| pressed || wheel) {
                self.turn_page(slot, i == 1, h);
            }
        }
        self.turn_keys = down;
        if !h.tree.is_drawable(self.parts().info) {
            return;
        }
        if self.turntable.has_model() {
            self.turntable.draw(h);
        } else if let Some((car, files)) = self.wanted.filter(|w| self.allowed(w.0, h))
            && h.ctl.loader.is_loaded(files)
        {
            // 0x4ab86f
            self.put_model(car, h);
        }
    }
}

impl Screen for CarSelect {
    fn file(&self) -> &'static str {
        "UI/CAR.UI"
    }

    /// 0x4a9630
    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
        let find = |h: &Handle, id| h.tree.get(id);
        let inside = |h: &Handle, o, id| h.tree.find_from(o, id).expect("part of the page");
        let matrix = find(h, "MATRIXWINDOW");
        h.tree[matrix].on_draw = Callback::Screen;
        let classes = find(h, "GROUPWINDOW");
        let name_window = find(h, "CARNAMEWINDOW");
        let grid = Grid::new(h, matrix, &GRID);
        let livery_icon = find(h, "COLOUR_ICON");
        h.tree.set_texture(livery_icon, Some(h.tree.assets.icons.key_c));
        self.parts = Some(Parts {
            matrix,
            classes,
            classes_bar: inside(h, classes, "MENUBAR"),
            name_window,
            name_bar: inside(h, name_window, "MENUBAR"),
            name: find(h, "CARNAME"),
            info: find(h, "CARINFOWINDOW"),
            livery_icon,
            livery_text: find(h, "COLOUR_TEXT"),
            locked: find(h, "LOCKEDTEXT"),
            refused: find(h, "WRONGCAR"),
            bars: BARS.map(|b| find(h, b.0)),
            grid,
        });
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        let slot = |s: &Self, o| s.parts().grid.index(o).is_some();
        match event {
            Event::Show => self.show(h),
            Event::Hide => self.hide(h),
            Event::Focus(o) if slot(self, o) => self.car_focus(o, h),
            Event::Focus(o) => self.class_focus(o, h),
            Event::Direction(o, code @ (1 | 4)) if slot(self, o) => self.turn_page(o, code == 1, h),
            Event::Activate(o) if slot(self, o) => self.car_accept(o, h),
            Event::Activate(o) if o != self.parts().grid.frame => self.class_accept(o, h),
            Event::Deferred => self.exit_over(h),
            Event::AnimationEnd(o, 2) => match self.parts().bars.iter().position(|&b| b == o) {
                Some(bar) => self.bar_full(bar, h),
                None => self.arrived(o, h),
            },
            Event::Draw(_) => self.matrix_drawn(h),
            Event::Back => self.back(h),
            Event::Cheat(true) if self.page_keys => self.next_livery(h),
            Event::Raw(RawInput::MouseWheel(steps)) => self.wheel += steps,
            _ => {}
        }
    }
}
