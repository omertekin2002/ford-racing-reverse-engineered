//! SHUFFLE CHALLENGE (`CHALL.UI`, module 2, 0x4abf30 .. 0x4ad880): a page with the seven themes and, in the same screen, one with
//! the four cars of a theme.

use super::{WHITE, mode_picture, text};
use crate::engine::message::SINGLE;
use crate::engine::tree::{Callback, Kind, Object, rgba};
use crate::engine::{Event, Handle, Screen, Texture, colours};
use fr3_api::sound::SoundEvent;
use fr3_api::ui2d::Argb;
use fr3_base::{Real, r};
use fr3_career::challenge::{THEMES_ON_SCREEN, cars_of_theme, theme_info};
use fr3_career::details::HelpPage;
use fr3_career::unlock::Item;

/// Buttons of the themes from top to bottom (0x4abee0), in the order of [`THEMES_ON_SCREEN`].
const THEMES: [&str; 7] = [
    "THUNDERBIRDS",
    "MUSTANGS",
    "GENERATIONS",
    "CONCEPTS",
    "GT",
    "TRUCKS",
    "SVT",
];
const PICTURES: usize = 4;

/// What the screen does (0x8da2a0). It stays between visits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Themes,
    LeavingThemes,
    Cars,
    LeavingCars,
}

/// Places of a page.
struct Places {
    /// The pictures come from here and go there, and each waits so many seconds longer than its neighbour (0x591b38).
    pictures: [f32; 3],
    /// 0x591b68.
    title: f32,
    /// The strip behind the pictures (0x591b78).
    strip: f32,
}

impl Page {
    fn places(self) -> Places {
        const BELOW: f32 = 1.689_583;
        const LOW: f32 = 0.689_583;
        const HIGH: f32 = 0.3;
        const STEP: f32 = 0.033_333;
        let (from, to) = match self {
            Self::Themes => (BELOW, LOW),
            Self::LeavingThemes => (LOW, LOW),
            Self::Cars => (LOW, HIGH),
            Self::LeavingCars => (HIGH, HIGH),
        };
        let (title, strip) = match self {
            Self::Themes | Self::LeavingThemes => (0.258_333, 0.681_25),
            Self::Cars | Self::LeavingCars => (0.166_666, 0.289_583),
        };
        Places {
            pictures: [from, to, STEP],
            title,
            strip,
        }
    }
}

/// One of the four pictures (0x8da210, 16 bytes).
#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    car: Option<usize>,
    unlocked: bool,
    /// Hardest level won.
    result: i32,
}

/// The screen.
#[derive(Default)]
pub struct Select {
    page: Page,
    /// 0x591b88: the theme opened last, from 0 in the order of the screen.
    theme: Option<usize>,
    slots: [Slot; PICTURES],
    /// 0x591b8c: the first car that is not locked.
    first: Option<usize>,
    /// 0x591b90: number of cars of the theme.
    count: usize,
    /// 0x591b9c: ribbon of the track of the car with the focus.
    ribbon: Option<Texture>,
}

impl Select {
    fn button(h: &Handle, theme: usize) -> Object {
        h.tree.get(&format!("{}_BUTTON", THEMES[theme]))
    }

    fn picture(h: &Handle, i: usize) -> Object {
        h.tree.get(&format!("CAR_ICON_{}", i + 1))
    }

    /// 0x4accf0: which picture an object is.
    fn slot_of(&self, h: &Handle, o: Object) -> Option<usize> {
        (0..self.count).find(|&i| Self::picture(h, i) == o)
    }

    /// 0x4ac7c0.
    fn theme_of(h: &Handle, o: Object) -> usize {
        (0..THEMES.len()).find(|&i| Self::button(h, i) == o).unwrap_or(0)
    }

    /// 0x4ac800, 0x4ac8c0: the pictures and results of a theme.
    fn fill(&mut self, h: &mut Handle, theme: usize) {
        for i in 0..PICTURES {
            let o = Self::picture(h, i);
            h.tree.set_texture(o, None);
        }
        self.slots = Default::default();
        self.first = None;
        let cars = cars_of_theme(&h.cx.career.content, THEMES_ON_SCREEN[theme]);
        self.count = cars.len();
        for (i, car) in cars.into_iter().enumerate() {
            let thumbnail = h.thumbnail(car);
            let o = Self::picture(h, i);
            h.tree.set_texture(o, thumbnail);
            let career = &h.cx.career;
            let slot = career.current.unwrap_or(0);
            self.slots[i] = Slot {
                car: Some(car),
                unlocked: career.unlocks.has(slot, Item::Challenge, car),
                result: career.challenge_result(car),
            };
            if self.slots[i].unlocked && self.first.is_none() {
                self.first = Some(i);
            }
        }
    }

    /// 0x4ad3c0: three dots in the lower right corner of a picture, from the right: HARD, MEDIUM, EASY.
    fn make_dots(h: &mut Handle, picture: Object) {
        let mut right = 1.0;
        for id in ["INDICATION_HARD", "INDICATION_MEDIUM", "INDICATION_EASY"] {
            let o = h.tree.create(Kind::Graphic, None);
            h.tree[o].id = Some(id.into());
            h.tree.attach(o, Some(picture));
            for (axis, v) in [super::cut(0.167), super::cut(0.205_882)].into_iter().enumerate() {
                h.tree.grow_end(o, axis, v);
            }
            for (axis, v) in [super::cut(0.167), super::cut(0.205_882)].into_iter().enumerate() {
                h.tree.grow_start(o, axis, v);
            }
            h.tree.set_colour_end(o, UNLIT);
            h.tree.set_colour_start(o, UNLIT);
            right = (r(right) - h.tree.size_fraction(o, 0)).s();
            h.tree.set_x(o, right);
            h.tree.set_y(o, 0.764_705);
            let dot = h.texture("GRAPHICS\\GAME\\DOT.PSD");
            h.tree.set_texture(o, Some(dot));
        }
    }

    /// 0x4acf60, 0x4ad490: tint and dots of the four pictures.
    fn colours(&self, h: &mut Handle) {
        const LEVELS: [(&str, Argb); 3] = [
            ("INDICATION_EASY", rgba(94, 204, 74, 255)),
            ("INDICATION_MEDIUM", rgba(255, 255, 102, 255)),
            ("INDICATION_HARD", rgba(204, 51, 0, 255)),
        ];
        for (i, slot) in self.slots.iter().enumerate() {
            let o = Self::picture(h, i);
            let dot = |h: &Handle, level: usize| h.tree.find_from(o, LEVELS[level].0).expect("made by the page");
            for level in 0..3 {
                let d = dot(h, level);
                h.tree.set_colour(d, UNLIT);
            }
            let tint = if slot.unlocked { WHITE } else { rgba(155, 155, 155, 255) };
            h.tree.set_colour_start(o, tint);
            h.tree.set_colour_end(o, tint);
            h.tree.set_highlighted_colour(o, tint);
            if slot.unlocked {
                // a result out of a damaged save file that no level has lights none
                let lights = usize::try_from(slot.result).ok().filter(|r| *r <= 3).unwrap_or(0);
                for (level, (_, lit)) in LEVELS.into_iter().enumerate().take(lights) {
                    let d = dot(h, level);
                    h.tree.set_colour(d, lit);
                }
            }
        }
    }

    /// 0x4ad180: a theme without an open car is grey, and the focus goes round it.
    fn check_themes(&mut self, h: &mut Handle) {
        let mut open = [false; 7];
        for (theme, open) in open.iter_mut().enumerate() {
            self.fill(h, theme);
            *open = self.first.is_some();
            let (colour, alpha) = if *open {
                (colours::TEXT, 255)
            } else {
                (colours::DISABLED, 127)
            };
            let o = Self::button(h, theme);
            let colour = colour & 0x00ff_ffff | alpha << 24;
            h.tree.set_colour_start(o, colour);
            h.tree.set_colour_end(o, colour);
        }
        for theme in (0..7).filter(|&t| open[t]) {
            let next = |step: usize| {
                let mut at = (theme + step) % 7;
                while at != theme && !open[at] {
                    at = (at + step) % 7;
                }
                at
            };
            let (down, up) = (Self::button(h, next(1)), Self::button(h, next(6)));
            let o = Self::button(h, theme);
            (h.tree[o].links[3], h.tree[o].links[2]) = (Some(down), Some(up));
        }
    }

    /// 0x4ac940, 0x4ac9a0: what belongs to each page.
    fn show_page(h: &mut Handle, themes: bool) {
        h.show_ids(&["LOGO_BKGND", "FORD_RACING_LOGO"], themes);
        for theme in 0..7 {
            let o = Self::button(h, theme);
            h.tree.set_drawable(o, themes);
        }
        let of_cars = [
            "THEME_TITLE_TEXT",
            "TRACK_DESC",
            "CHALLENGE_DESC",
            "ICON_SELECTION_HIGHLIGHT",
        ];
        h.show_ids(&of_cars, !themes);
    }

    fn background(h: &mut Handle, name: &str) {
        let root = h.tree.root();
        let index = h.tree.assets.textures.index(name);
        h.tree.set_texture_index(root, index);
    }

    /// The bar stays where it is going to.
    fn settle_bar(h: &mut Handle) {
        let bar = h.tree.get("MENUBAR");
        let at = [0, 1].map(|axis| h.tree.end_fraction(bar, axis));
        h.tree.set_x_start(bar, at[0]);
        h.tree.set_y_start(bar, at[1]);
    }

    fn banner(h: &mut Handle, on: bool) {
        h.show_ids(&["LOCKED_BANNER"], on);
    }

    /// 0x4ac430.
    fn lay_out(&mut self, h: &mut Handle) {
        let title = h.tree.get("TITLE");
        match self.page {
            Page::Themes => {
                Self::background(h, "GRAPHICS\\GAME\\COMMON\\GRADB.PSD");
                self.check_themes(h);
                Self::show_page(h, true);
                self.first = None;
                h.tree.set_text_id(title, 0xc7);
                let o = Self::button(h, self.theme.unwrap_or(0));
                self.set_focus(o, h);
                Self::settle_bar(h);
                h.show_ids(&["MAP_AREA", "RACE_TYPE_GRAPHIC"], false);
                Self::banner(h, false);
            }
            Page::Cars => {
                Self::background(h, "GRAPHICS\\GAME\\COMMON\\GRADY.PSD");
                self.first = self.first.or(Some(0));
                Self::show_page(h, false);
                h.show_ids(&["ICON_SELECTION_HIGHLIGHT"], false);
                h.tree.set_text_id(title, 0xc6);
                let name = h.tree.get("THEME_TITLE_TEXT");
                h.bar_to(name);
                Self::settle_bar(h);
                h.ctl.handles_back = true;
            }
            Page::LeavingThemes | Page::LeavingCars => {}
        }
        self.place_pictures(h);
        if self.page == Page::Cars {
            // 0x4ad3a0
            let o = Self::picture(h, self.first.unwrap_or(0));
            self.set_focus(o, h);
        }
        // 0x4acc60
        let places = self.page.places();
        h.tree.place(title, 1, places.title);
        let strip = h.tree.get("CAR_BKGND_STRIP");
        h.tree.place(strip, 1, places.strip);
        let alpha = if self.page == Page::LeavingCars { 0 } else { 255 };
        h.tree.set_colour_start(strip, rgba(95, 95, 90, alpha));
    }

    /// 0x4aca30: where the pictures travel, one after the other. On the page of the cars the right one is the first.
    fn place_pictures(&self, h: &mut Handle) {
        let [from, to, step] = self.page.places().pictures;
        let leaving = matches!(self.page, Page::LeavingThemes | Page::LeavingCars);
        let (mut delay, direction) = match self.page {
            Page::Cars => ((r(step) * 4.0).s(), -1),
            _ => (step, 1),
        };
        let focus = h.focus();
        for i in 0..PICTURES {
            let o = Self::picture(h, i);
            h.tree.move_start(o, 1, from);
            h.tree.move_end(o, 1, to);
            if leaving {
                let x = h.tree.position_end(o, 0);
                h.tree.move_start(o, 0, x);
            }
            h.tree.set_offset(o, delay);
            delay = (Real::int(direction) * step + delay).s();
            if self.page == Page::LeavingCars {
                // on the way back the others fade out
                let alpha = if focus == Some(o) { 255 } else { 0 };
                h.tree.set_colour_start(o, rgba(255, 255, 255, alpha));
                h.tree.set_offset(o, delay);
            }
            if i == 0 {
                h.on_arrival(o, self.page == Page::Cars);
            }
        }
    }

    /// 0x4ac050: a theme or a car got the focus.
    fn focused(&mut self, h: &mut Handle, o: Object) {
        if self.page == Page::Themes {
            h.bar_to(o);
            let theme = Self::theme_of(h, o);
            self.fill(h, theme);
            self.colours(h);
            for i in 0..PICTURES {
                let o = Self::picture(h, i);
                h.tree.restart(o);
            }
            return;
        }
        let Some(i) = self.slot_of(h, o) else { return };
        let frame = h.tree.get("ICON_SELECTION_HIGHLIGHT");
        if self.slots[i].unlocked {
            h.tree.set_colour(frame, rgba(255, 255, 51, 255));
            Self::banner(h, false);
        } else {
            h.tree.set_colour(frame, rgba(255, 0, 0, 255));
            // 0x4ad750
            let banner = h.tree.get("LOCKED_BANNER");
            h.tree.restart(banner);
            h.show_ids(&["LOCKED_TEXT"], false);
            h.on_arrival(banner, true);
            Self::banner(h, true);
        }
        let two = h.pixels(2.0);
        let at = [0, 1].map(|axis| h.tree.end_fraction(o, axis));
        h.tree.set_x(frame, (r(at[0]) - two[0]).s());
        h.tree
            .set_y(frame, (r(at[1]) - r(2.0) / Real::int(h.tree.screen[1])).s());
        self.describe(h, i);
    }

    /// 0x4acd30, 0x4ad540, 0x4ad7e0: car, track and mode.
    fn describe(&mut self, h: &mut Handle, i: usize) {
        let Some(car) = self.slots[i].car else { return };
        let content = &h.cx.career.content;
        let race = h.challenge_race(car);
        let track = &content.tracks[race.track];
        let mode = content.mode(race.mode);
        let name = content.cars[car].text;
        let lines = [
            ("TRACK_DESC", h.labelled(text::TRACK, h.tree.texts.get(track.text))),
            ("CHALLENGE_DESC", h.labelled(0xc6, h.tree.texts.get(mode.text))),
        ];
        let picture = h.texture(&mode_picture(&mode.icon));
        h.texture("GRAPHICS\\GAME\\RIBBONS\\RIBBAK.PSD");
        self.ribbon = Some(h.texture(&format!("GRAPHICS\\GAME\\RIBBONS\\{}.PSD", track.icon)));
        for (id, line) in lines {
            let o = h.tree.get(id);
            h.tree.set_text(o, line);
        }
        let o = h.tree.get("RACE_TYPE_GRAPHIC");
        h.tree.set_texture(o, Some(picture));
        let o = h.tree.get("THEME_TITLE_TEXT");
        h.tree.set_text_id(o, name);
    }

    /// 0x4ac1d0.
    fn enter(&mut self, h: &mut Handle, o: Object) {
        h.tree.release(o);
        match self.page {
            Page::Themes => {
                let theme = Self::theme_of(h, o);
                self.theme = Some(theme);
                self.page = Page::LeavingThemes;
                self.lay_out(h);
                h.speech(theme_info(THEMES_ON_SCREEN[theme]).1 as u16);
                h.ctl.deferred = true;
                h.accept_transition();
            }
            Page::Cars => {
                let slot = self.slot_of(h, o).map(|i| self.slots[i]).unwrap_or_default();
                let Some(car) = slot.car.filter(|_| slot.unlocked) else {
                    return;
                };
                h.put_number(4, THEMES_ON_SCREEN[self.theme.unwrap_or(0)]);
                h.put_number(5, car as i32);
                self.page = Page::LeavingCars;
                self.lay_out(h);
                let frame = h.tree.get("ICON_SELECTION_HIGHLIGHT");
                self.set_focus(frame, h);
                h.ctl.deferred = true;
                h.accept_transition();
                h.speech(0x7f);
            }
            // the original stops here with a message; no input arrives while a page is left
            Page::LeavingThemes | Page::LeavingCars => {}
        }
    }

    /// 0x4ac350: the old page is gone.
    fn left(&mut self, h: &mut Handle) {
        if self.page == Page::LeavingCars {
            h.done();
            return;
        }
        self.page = Page::Cars;
        h.restore_focus_look();
        let root = h.tree.root();
        h.animate(root, true);
        self.lay_out(h);
        h.tree.restart(root);
    }

    /// 0x4ad5c0: the ribbon of the track over MAP_AREA.
    fn draw_map(&self, h: &mut Handle, area: Object) {
        let Some(ribbon) = self.ribbon.filter(|_| h.tree.is_drawable(area)) else {
            return;
        };
        h.picture_over(area, ribbon, WHITE);
    }
}

/// A dot that is not lit.
const UNLIT: Argb = rgba(52, 52, 52, 255);

impl Screen for Select {
    fn file(&self) -> &'static str {
        "UI/CHALL.UI"
    }

    /// 0x4abf30.
    fn load(&mut self, h: &mut Handle) {
        for theme in 0..THEMES.len() {
            let o = Self::button(h, theme);
            h.hook_button(o);
        }
        for i in 0..PICTURES {
            let o = Self::picture(h, i);
            h.hook_button(o);
            Self::make_dots(h, o);
        }
        let map = h.tree.get("MAP_AREA");
        h.tree[map].on_draw = Callback::Screen;
        Self::banner(h, false);
        // 0x4ad810: the rows get the distance of the first two
        let y = |h: &Handle, i| h.tree.start_fraction(Self::button(h, i), 1);
        let (first, second) = (y(h, 0), y(h, 1));
        let step = (r(second) - first).s();
        let mut at = second;
        for theme in 2..THEMES.len() {
            at = (r(at) + step).s();
            let o = Self::button(h, theme);
            h.tree.set_y(o, at);
        }
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4abfb0
            Event::Show => {
                if self.page == Page::LeavingCars && h.cx.flow.from_back {
                    self.page = Page::Cars;
                } else {
                    self.page = Page::Themes;
                    let o = Self::button(h, 0);
                    self.set_focus(o, h);
                }
                h.show_standard(0x1aa, true, true);
                self.lay_out(h);
                if !h.cx.flow.from_back && h.cx.career.needs_help(HelpPage::Challenge) {
                    h.help_box(HelpPage::Challenge);
                }
            }
            Event::Focus(o) => self.focused(h, o),
            Event::Activate(o) => self.enter(h, o),
            // 0x4ac320
            Event::Back => {
                h.ctl.handles_back = false;
                self.first = None;
                self.page = Page::Themes;
                self.lay_out(h);
            }
            Event::Deferred => self.left(h),
            Event::Draw(o) => self.draw_map(h, o),
            Event::AnimationEnd(o, _) => {
                h.on_arrival(o, false);
                if h.tree[o].id.as_deref() == Some("LOCKED_BANNER") {
                    // 0x4ad7c0
                    h.show_ids(&["LOCKED_TEXT"], true);
                } else {
                    // 0x4acef0: the last picture is there
                    let ids = ["ICON_SELECTION_HIGHLIGHT", "MAP_AREA", "RACE_TYPE_GRAPHIC"];
                    h.show_ids(&ids, true);
                }
            }
            Event::Message(item) => {
                if item == SINGLE {
                    h.sounds.push(SoundEvent::SpeechStop); // 0x51d650
                }
                self.close_message(h);
            }
            _ => {}
        }
    }
}
