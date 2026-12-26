//! TRACK.UI: location and track (0x4c4140 .. 0x4c5af5, the plugin's pages P:9250, P:c280, P:d920; `ui-race-setup.md` 5, `addons-plugin.md` 4).

use super::grid::{Grid, Shape, Start};
use super::{AfterExit, TRACK, unlocked};
use crate::engine::tree::{Channel, MODE_SHOW_AND_HIDE};
use crate::engine::{Animation, Callback, Event, Handle, InputMode, Look, Object, Screen, Texture, colours, rgba};
use fr3_api::sound::UiSound;
use fr3_base::{Real, r};
use fr3_career::content::{class_allowed_at, class_info, location_info, mode_allowed_at};
use fr3_career::unlock::Item;
use fr3_input::Context as Keys;

/// 0x4c4140
const GRID: Shape = Shape {
    rows: 1,
    columns: 6,
    at: [f32::from_bits(0x3d96_6623), f32::from_bits(0x3f0d_5550)],
    from: Start::At(f32::from_bits(0x3e1b_bba5)),
    size: [0.139_063, 0.272_917],
    focused_size: [4.139_063, 4.272_917],
    focused_at: [-2.0, -2.0],
    frame_size: [[8.139_063, 8.272_917], [0.139_063, 0.272_917]],
};
/// Tracks on a page.
const PAGE: usize = 6;
/// Way of the pictures between the two pages (0x3ecccccd).
const WAY: f32 = f32::from_bits(0x3ecc_cccd);
/// Place of the map's box.
const MAP: [f32; 2] = [f32::from_bits(0x3da7_ef9e), f32::from_bits(0x3e5d_ddf4)];
/// Rows of the record table.
const RECORD: u32 = rgba(0xcc, 0xcc, 0xcc, 255);
const WHITE: u32 = rgba(255, 255, 255, 255);
const GREY: u32 = rgba(0x60, 0x60, 0x60, 255);

/// Objects of the page.
#[derive(Clone, Debug)]
struct Parts {
    /// MATRIXWINDOW.
    matrix: Object,
    /// GROUPWINDOW: the locations, with a bar.
    locations: Object,
    locations_bar: Object,
    /// TRACKINFOWINDOW with a bar.
    info: Object,
    name_bar: Object,
    name: Object,
    locked: Object,
    refused: Object,
    records: Object,
    timer: Object,
    grid: Grid,
}

/// Module 0x3f.
#[derive(Debug, Default)]
pub struct TrackSelect {
    parts: Option<Parts>,
    /// 0x591fd4
    location: i32,
    /// 0x591fe0: the track that had the focus last. The original's pointer to it lives on with the program.
    last: Option<usize>,
    /// 0x591fe4: the track that the table and the map belong to.
    shown: Option<usize>,
    /// 0x591fc8: the location with the focus cannot be raced at.
    refused: bool,
    /// 0x8da928: the location that was chosen or refused with Enter last.
    chosen: i32,
    /// 0x591fe8: class of the record table.
    class: i32,
    /// 0x8da930
    buttons: [Option<Object>; 7],
    /// Page of the row (P:a5488).
    page: usize,
    /// RIBBAK and the map (0x591fd8, 0x591fdc).
    map: Option<[Texture; 2]>,
    after_exit: AfterExit,
    /// The pictures are on their way to the second page.
    opening: bool,
}

impl TrackSelect {
    /// A page that was left with the focus on a track.
    #[cfg(test)]
    pub(super) fn with_last(last: Option<usize>) -> Self {
        Self {
            last,
            ..Self::default()
        }
    }

    fn parts(&self) -> &Parts {
        self.parts.as_ref().expect("made when the file was read")
    }

    /// The class of player 1's car.
    fn car_class(h: &Handle) -> i32 {
        h.cx.flow.cars[0].map_or(0, |c| h.cx.career.content.cars[c].class)
    }

    fn location_of(track: usize, h: &Handle) -> i32 {
        h.cx.career.content.tracks[track].location
    }

    /// 0x4c45c0
    fn show(&mut self, h: &mut Handle) {
        self.after_exit = AfterExit::Open;
        self.opening = false;
        let class = Self::car_class(h);
        self.shown = self.last;
        let last = self.last.map(|t| Self::location_of(t, h));
        self.location = last
            .filter(|&l| class_allowed_at(class, l))
            .unwrap_or(class_info(class).first_location);
        let mode = h.cx.flow.race.mode;
        for (i, location) in h.cx.career.content.locations().into_iter().enumerate() {
            let button = h.tree.get(&format!("BUTTON{}", i + 1));
            self.buttons[location as usize] = Some(button);
            h.tree.set_font_colour(button, WHITE);
            h.tree.set_disabled(button, false);
            h.tree.set_drawable(button, true);
            let text = h.tree.texts.find(location_info(location).0).unwrap_or(0);
            let n = &mut h.tree[button];
            n.item = location;
            (n.on_activate, n.on_event) = (Callback::Screen, Callback::Screen);
            h.tree.set_text_id(button, text);
            if !class_allowed_at(class, location) || !mode_allowed_at(mode, location) {
                h.tree.set_font_colour(button, colours::DISABLED);
            }
        }
        if let Some(button) = self.buttons[self.location as usize] {
            self.set_focus(button, h);
        }
        self.parts().grid.reset(h);
        if h.cx.flow.from_back {
            self.open(h);
        } else {
            self.location_page(h);
        }
    }

    fn set_background(name: &str, h: &mut Handle) {
        let picture = h.tree.assets.textures.index(name);
        h.tree.set_texture_index(h.tree.root(), picture);
    }

    /// 0x4c4e9b, 0x477b80
    fn set_page_keys(on: bool, h: &mut Handle) {
        h.ctl.handles_back = on;
        let keys = if on { Keys::TrackPage } else { Keys::Menu(0) };
        h.cx.input.set_context(keys, None);
    }

    /// 0x4c4890
    fn location_page(&mut self, h: &mut Handle) {
        let p = self.parts().clone();
        h.tree.set_drawable(p.locations, true);
        h.tree.set_drawable(p.info, false);
        h.tree.set_drawable(p.grid.frame, false);
        h.tree.set_y(p.matrix, -WAY);
        Self::set_background("GRAPHICS\\GAME\\COMMON\\GRADY.PSD", h);
        h.tree.release(h.tree.root());
        let button = self.buttons[self.location as usize];
        if let Some(button) = button {
            self.set_focus(button, h);
        }
        h.show_standard(0x1bd, true, true);
        if let Some(button) = button {
            h.tree.set_animation(button, Animation::Forward);
        }
        h.tree.set_drawable(p.records, false);
        let last = p.grid.slots[PAGE - 1];
        for o in [p.timer, last] {
            h.tree.clock_mut(o, Channel::Position).end = Callback::None;
        }
    }

    /// P:c280: the page with the track that had the focus last.
    fn location_focus(&mut self, button: Object, h: &mut Handle) {
        let tracks = h.cx.career.content.tracks_of_location(h.tree[button].item);
        let last = tracks.iter().rposition(|&t| Some(t) == self.last);
        self.page = last.unwrap_or(0) / PAGE;
        self.fill(button, h);
    }

    /// 0x4c49a0 and P:9250: the row shows a page of a location.
    fn fill(&mut self, button: Object, h: &mut Handle) {
        self.refused = false;
        let location = h.tree[button].item;
        let tracks = h.cx.career.content.tracks_of_location(location);
        let p = self.parts().clone();
        let mut shown = tracks.iter().skip(self.page * PAGE);
        for &slot in &p.grid.slots {
            let Some(&track) = shown.next() else {
                h.tree.set_texture_index(slot, 0);
                h.tree.set_drawable(slot, false);
                h.tree[slot].item = 0;
                continue;
            };
            h.tree.set_drawable(slot, true);
            h.tree[slot].item = track as i32 + 1;
            let picture = format!("GRAPHICS\\GAME\\TRACKS\\{}.PSD", h.cx.career.content.tracks[track].icon);
            let picture = h.tree.assets.textures.index(&picture);
            h.tree.set_texture_index(slot, picture);
            let colour = if unlocked(h, Item::Track, track) { WHITE } else { GREY };
            h.tree.set_colour(slot, colour);
            h.tree.set_highlighted_colour(slot, colour);
            h.tree.restart(slot);
        }

        let mut text = None;
        if !class_allowed_at(Self::car_class(h), location) {
            text = Some(if matches!(location, 1 | 6) { 0x248 } else { 0x247 });
        }
        h.tree.set_drawable(p.refused, text.is_some());
        for id in [text, (!mode_allowed_at(h.cx.flow.race.mode, location)).then_some(0x514)]
            .into_iter()
            .flatten()
        {
            h.tree.set_drawable(p.refused, true);
            let text = h.tree.texts.get(id).to_owned();
            h.tree.set_text(p.refused, text);
            self.refused = true;
        }
        h.move_bar(p.locations_bar, button);
        // the plugin: both ends of the row lead to the other pages
        h.tree[p.grid.slots[PAGE - 1]].links[1] = None;
        h.tree[p.grid.slots[0]].links[0] = None;
    }

    /// P:d920
    fn turn_page(&mut self, on: bool, h: &mut Handle) {
        if h.ctl.deferred {
            return;
        }
        let Some(button) = self.buttons[self.location as usize] else {
            return;
        };
        let pages =
            h.cx.career
                .content
                .tracks_of_location(self.location)
                .len()
                .div_ceil(PAGE);
        if pages > 1 {
            self.page = (self.page + if on { 1 } else { pages - 1 }) % pages;
            self.fill(button, h);
        }
        let slots = self.parts().grid.slots.clone();
        let last = slots.iter().rev().find(|&&o| !on && h.tree.is_drawable(o));
        self.set_focus(*last.unwrap_or(&slots[0]), h);
        h.sound(UiSound::Horizontal);
    }

    /// 0x4c4d50
    fn location_accept(&mut self, button: Object, h: &mut Handle) {
        let location = h.tree[button].item;
        if self.refused {
            h.tree.release(button);
            h.ctl.accept_sound = Some(UiSound::Locked);
        } else {
            self.location = location;
            h.speech(location_info(location).1 as u16);
            let window = self.parts().locations;
            h.accept_transition_in(window);
            h.ctl.deferred = true;
            self.after_exit = AfterExit::Open;
        }
        self.chosen = location;
    }

    /// 0x4c4db0: the pictures go down to their place, then the track page opens.
    fn open(&mut self, h: &mut Handle) {
        // one more on the stack than the exit animation has put there: it stays when that one goes
        (h.ctl.put_aside, h.ctl.input) = (None, InputMode::Ignored);
        self.opening = true;
        let p = self.parts().clone();
        Self::set_background("GRAPHICS\\GAME\\COMMON\\GRADB.PSD", h);
        h.tree.set_drawable(p.grid.frame, false);
        h.tree.set_drawable(p.locations, false);
        h.tree.set_y(p.matrix, 0.0);
        for o in [p.grid.slots[0], p.grid.slots[PAGE - 1]] {
            h.tree.clock_mut(o, Channel::Position).end = Callback::Screen;
        }
        h.tree.restart(p.matrix);
    }

    /// 0x4c4e60
    fn track_page(&mut self, h: &mut Handle) {
        let p = self.parts().clone();
        h.tree.set_drawable(p.info, true);
        h.tree.set_drawable(p.grid.frame, true);
        h.tree.release(h.tree.root());
        h.show_standard_in(p.info, 0x1bc, true, true);
        Self::set_page_keys(true, h);
        let own = self
            .last
            .filter(|&t| unlocked(h, Item::Track, t) && Self::location_of(t, h) == self.location);
        let mut chosen = false;
        for &slot in &p.grid.slots {
            let Some(track) = (h.tree[slot].item as usize).checked_sub(1) else {
                continue;
            };
            let take = match own {
                Some(own) => own == track,
                None => !chosen && unlocked(h, Item::Track, track),
            };
            if take {
                self.set_focus(slot, h);
                chosen = true;
            }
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
    }

    /// 0x4c5230
    fn track_focus(&mut self, slot: Object, h: &mut Handle) {
        let Some(track) = (h.tree[slot].item as usize).checked_sub(1) else {
            return;
        };
        self.shown = Some(track);
        let p = self.parts().clone();
        let open = unlocked(h, Item::Track, track);
        let text = if open {
            String::new()
        } else {
            h.tree.texts.get(0x293).to_owned()
        };
        h.tree.set_text(p.locked, text);
        h.tree.set_drawable(p.locked, !open);
        let green = if open { 255 } else { 0 };
        h.tree.set_colour(p.grid.frame, rgba(255, green, 0, 255));
        if open {
            self.reset_records(h);
        }
        self.show_records(open, h);
        let record = &h.cx.career.content.tracks[track];
        let (name, icon) = (record.text, format!("GRAPHICS\\GAME\\RIBBONS\\{}.PSD", record.icon));
        self.map = Some([h.texture("GRAPHICS\\GAME\\RIBBONS\\RIBBAK.PSD"), h.texture(&icon)]);
        h.tree.set_text_id(p.name, name);
        h.tree.restart(p.name);
        p.grid.frame_slot(h, slot);
        self.last = Some(track);
    }

    /// 0x4c5a70
    fn reset_records(&mut self, h: &mut Handle) {
        let p = self.parts();
        h.tree.restart(p.timer);
        h.tree.restart(p.records);
        if !matches!(self.chosen, 1 | 6) {
            self.class = 1;
        }
        self.fill_records(h);
    }

    /// 0x4c5ab0
    fn show_records(&self, on: bool, h: &mut Handle) {
        let p = self.parts();
        h.tree.set_drawable(p.records, on);
        h.tree.clock_mut(p.timer, Channel::Position).end = if on { Callback::Screen } else { Callback::None };
        if on {
            h.tree.restart(p.timer);
        }
    }

    /// 0x4c5840: the table of a class.
    fn fill_records(&self, h: &mut Handle) {
        let area = self.parts().records;
        let find = |h: &Handle, id| h.tree.find_from(area, id).expect("part of the record table");
        let texts = h.tree.texts.clone();
        let class = texts.find(class_info(self.class).text).unwrap_or(0);
        let caption = format!("{} : {}", texts.get(0x381), texts.get(class));
        let o = find(h, "VEHICLE_CLASS_TXT");
        h.tree.set_text(o, caption);
        let lists = ["NAME_LIST", "CAR_LIST", "TIME_LIST"].map(|id| find(h, id));
        for list in lists {
            h.tree.list_clear(list);
        }
        let career = &*h.cx.career;
        let (Some(track), Some(slot)) = (self.shown, career.current) else {
            return;
        };
        let rows = career.records[slot].table(track, self.class.max(0) as usize);
        for row in rows.iter().filter(|r| r.used != 0) {
            let (name, car) = career.record_texts(row);
            let seconds = (r(row.time as f32) * 0.001f32).s();
            for (list, text) in lists.into_iter().zip([name, car.to_owned(), time(seconds)]) {
                let row = h.tree.list_add(list, &text, 0, 2, RECORD);
                h.tree
                    .set_look_font_colour_start(row, Look::Normal, RECORD & 0x00ff_ffff);
            }
        }
    }

    /// 0x4c5a10: every four seconds.
    fn next_class(&mut self, h: &mut Handle) {
        let p = self.parts().clone();
        h.tree.restart(p.timer);
        self.class = if self.class == 7 { 1 } else { self.class + 1 };
        self.fill_records(h);
        h.tree.restart(p.records);
    }

    /// 0x4c57a0: the last picture has arrived.
    fn first_class(&mut self, slot: Object, h: &mut Handle) {
        h.tree.clock_mut(slot, Channel::Position).end = Callback::None;
        let open = self.shown.is_some_and(|t| unlocked(h, Item::Track, t));
        self.show_records(false, h);
        if open {
            self.show_records(true, h);
        }
        self.class = if matches!(self.chosen, 1 | 6) { 3 } else { 1 };
        self.fill_records(h);
        let timer = self.parts().timer;
        h.tree.clock_mut(timer, Channel::Position).end = Callback::Screen;
        h.tree.restart(timer);
    }

    /// 0x4c5590
    fn track_accept(&mut self, slot: Object, h: &mut Handle) {
        if h.ctl.deferred {
            return;
        }
        let Some(track) = (h.tree[slot].item as usize).checked_sub(1) else {
            return;
        };
        if !unlocked(h, Item::Track, track) {
            h.ctl.accept_sound = Some(UiSound::Locked);
            return;
        }
        h.put_number(TRACK, track as i32);
        h.speech(0x7e);
        let p = self.parts().clone();
        h.tree.set_drawable(p.records, false);
        for o in [p.timer, p.grid.slots[PAGE - 1]] {
            h.tree.clock_mut(o, Channel::Position).end = Callback::None;
        }
        self.leave(h);
    }

    /// 0x4c5090
    fn leave(&mut self, h: &mut Handle) {
        let p = self.parts().clone();
        h.tree.set_y(p.matrix, WAY);
        for &slot in &p.grid.slots {
            if h.focus() == Some(slot) {
                h.tree.clock_mut(slot, Channel::Position).animation = Animation::Backward;
                h.tree.restart(slot);
                h.tree.clock_mut(slot, Channel::Position).active = false;
                let y = (r(h.tree.position_start(p.grid.frame, 1)) - WAY).s();
                h.tree.set_y(p.grid.frame, y);
            } else {
                h.tree.set_colour_start(slot, WHITE);
                h.tree.set_colour_end(slot, WHITE & 0x00ff_ffff);
                h.tree.restart(slot);
            }
        }
        self.set_focus(p.grid.frame, h);
        h.accept_transition_in(p.info);
        h.ctl.deferred = true;
        let last = p.grid.last_visible(h);
        h.tree.clock_mut(last, Channel::Position).end = Callback::Screen;
        self.after_exit = AfterExit::Leave {
            page: false,
            pictures: false,
        };
    }

    /// 0x4c51e0, 0x4c4db0
    fn exit_over(&mut self, h: &mut Handle) {
        match &mut self.after_exit {
            AfterExit::Open => self.open(h),
            AfterExit::Leave { pictures: true, .. } => h.done(),
            AfterExit::Leave { page, .. } => *page = true,
        }
    }

    /// 0x4c4e40, 0x4c5200, 0x4c57a0: a picture has arrived.
    fn arrived(&mut self, slot: Object, h: &mut Handle) {
        if let AfterExit::Leave { page, pictures } = &mut self.after_exit {
            h.tree.clock_mut(slot, Channel::Position).end = Callback::None;
            if *page {
                h.done();
            } else {
                *pictures = true;
            }
        } else if self.parts().grid.slots[0] == slot {
            h.tree.clock_mut(slot, Channel::Position).end = Callback::None;
            if std::mem::take(&mut self.opening) {
                h.ctl.input = InputMode::Menu;
                self.track_page(h);
            }
        } else {
            self.first_class(slot, h);
        }
    }

    /// 0x4c56a0
    fn back(&mut self, h: &mut Handle) {
        Self::set_page_keys(false, h);
        self.location_page(h);
    }

    /// 0x4c56d0: the map, in the middle of its box.
    fn draw_map(&self, h: &mut Handle) {
        let p = self.parts();
        let Some([back, map]) = self.map else { return };
        if !h.tree.is_drawable(p.info) || h.tree.is_drawable(p.locked) {
            return;
        }
        // 0x423680 with ECX = 1: sizes for a screen of 640 x 480
        let size = |t: Texture| {
            let [w, height] = h.tree.assets.textures.info(t).size.unwrap_or_default();
            [(Real::int(w) / 640.0).s(), (Real::int(height) / 480.0).s()]
        };
        let (back, own) = (size(back), size(map));
        let screen = h.tree.screen;
        let mut edges = [0.0; 4];
        for a in 0..2 {
            let at = (r(back[a]) - own[a]) * 0.5 + MAP[a];
            // the lower edge counts from the unrounded place
            let far = if a == 0 { r(at.s()) + own[a] } else { at + own[a] };
            edges[a] = (Real::int(screen[a]) * at.s()).s();
            edges[a + 2] = (Real::int(screen[a]) * far.s()).s();
        }
        h.picture(map, edges, WHITE);
    }
}

/// 0x4f7950: `m:ss.cc`, with hours from one hour on.
pub(crate) fn time(seconds: f32) -> String {
    let whole = r(seconds).to_i32();
    let c = (r(r(seconds).frac()) * 100.0).to_i32().clamp(0, 99);
    let (h, m, s) = (whole / 3600, whole / 60 % 60, whole % 60);
    match h {
        _ if (m, s, c) == (0, 0, 0) => "0:00.00".into(),
        10.. => "9:59:59.99".into(),
        1.. => format!("{h}:{m:02}:{s:02}.{c:02}"),
        _ => format!("{m}:{s:02}.{c:02}"),
    }
}

impl Screen for TrackSelect {
    fn file(&self) -> &'static str {
        "UI/TRACK.UI"
    }

    /// 0x4c4140
    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
        h.tree[root].on_draw = Callback::Screen;
        let find = |h: &Handle, id| h.tree.get(id);
        let inside = |h: &Handle, o, id| h.tree.find_from(o, id).expect("part of the page");
        let matrix = find(h, "MATRIXWINDOW");
        let locations = find(h, "GROUPWINDOW");
        let info = find(h, "TRACKINFOWINDOW");
        let grid = Grid::new(h, matrix, &GRID);
        self.class = 1;
        self.parts = Some(Parts {
            matrix,
            locations,
            locations_bar: inside(h, locations, "MENUBAR"),
            info,
            name_bar: inside(h, info, "MENUBAR"),
            name: find(h, "TRACKNAME"),
            locked: find(h, "UNLOCKTEXT"),
            refused: find(h, "WRONGCAR"),
            records: find(h, "HSC_TABLE_AREA"),
            timer: find(h, "HSC_TABLE_TIMER"),
            grid,
        });
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        let slot = |s: &Self, o| s.parts().grid.index(o).is_some();
        match event {
            Event::Show => self.show(h),
            Event::Hide => Self::set_page_keys(false, h),
            Event::Focus(o) if slot(self, o) => self.track_focus(o, h),
            Event::Focus(o) => self.location_focus(o, h),
            Event::Direction(o, code @ (2 | 3)) if slot(self, o) => self.turn_page(code == 3, h),
            Event::Activate(o) if slot(self, o) => self.track_accept(o, h),
            Event::Activate(o) if o != self.parts().grid.frame => self.location_accept(o, h),
            Event::Deferred => self.exit_over(h),
            Event::AnimationEnd(o, 2) if o == self.parts().timer => self.next_class(h),
            Event::AnimationEnd(o, 2) => self.arrived(o, h),
            Event::Draw(_) => self.draw_map(h),
            Event::Back => self.back(h),
            _ => {}
        }
    }
}
