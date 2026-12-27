//! END OF COMPETITION (`ENDC.UI`, module 0x48, 0x4cc790 .. 0x4cd0b0).

use super::{OWN_ROW, cup_picture, ordinal};
use crate::engine::loader::Request;
use crate::engine::tree::{Callback, Look, Object};
use crate::engine::{Event, Handle, Screen};

/// Laurel and cup fall in three stages, each an area of its own; the place slides in and then flashes.
#[derive(Default)]
pub struct CupEnd {
    /// 0x8db514: all has arrived, and the Enter prompt is there.
    ready: bool,
    /// 0x5920f4: the file of the crest.
    crest: Option<Request>,
}

const FLASHING: &str = "FINAL_POSITION_TEXT_AREA_FLASHING";
const MOVING: &str = "FINAL_POSITION_TEXT_AREA_MOVING";
const BAR: &str = "VERTICAL_BOTTOM_BAR";
const PROMPT: &str = "VERTICAL_BOTTOM_BAR";

impl CupEnd {
    fn area(h: &Handle, stage: usize) -> Object {
        h.tree.get(&format!("COMPETITION_GRAPHIC_AREA_{stage}"))
    }

    fn picture(h: &Handle, stage: usize) -> Object {
        h.tree.get(&format!("COMPETITION_CENTRE_GRAPHIC_{stage}"))
    }

    /// Shows one of the three areas.
    fn stage(h: &mut Handle, shown: usize) {
        for stage in 1..=3 {
            let o = Self::area(h, stage);
            h.tree.set_drawable(o, stage == shown);
        }
    }

    /// 0x4ccc60.
    fn prompt(&mut self, h: &mut Handle, on: bool) {
        let o = h.tree.get(PROMPT);
        h.tree.set_disabled(o, !on);
        h.tree.set_drawable(o, on);
        self.ready = on;
    }

    /// 0x4cc810.
    fn show(&mut self, h: &mut Handle) {
        Self::stage(h, 1);
        let first = Self::area(h, 1);
        h.on_arrival(first, true);
        h.show_ids(&[FLASHING], false);
        h.show_ids(&[MOVING], true);
        self.prompt(h, false);
        let root = h.tree.root();
        h.tree.restart(root);
        // 0x4ccd20: the picture comes with the first drawing after its file
        self.crest = Some(h.ctl.loader.request(1));
        for stage in 1..=3 {
            let o = Self::picture(h, stage);
            h.tree.set_texture(o, None);
            h.tree.set_clear(o, true);
            h.tree.set_drawable(o, true);
        }
        let o = Self::picture(h, 1);
        h.tree[o].on_draw = Callback::Screen;
        // 0x4cced0
        let title = h.cx.career.content.cups[h.cx.flow.current.cup as usize - 1].text;
        let title = h.word(title);
        let o = h.tree.get("COMPETITION_TITLE_TEXT_AREA");
        h.tree.set_text(o, title);
        // 0x4ccf30
        let place = h.cx.career.cup().map_or(6, |c| c.place(0));
        let text = format!("{} {}", ordinal(&h.tree.texts, place), h.tree.texts.get(0x2de));
        let flashing = h.tree.get(FLASHING);
        h.tree.set_look_font_colour_start(flashing, Look::Normal, OWN_ROW);
        h.tree.set_text(flashing, text.clone());
        let moving = h.tree.get(MOVING);
        h.tree.set_text(moving, text);
        // 0x4cc88d: not the prompt, but a bar that is always there has the focus
        let bar = h.tree.get(BAR);
        self.set_focus(bar, h);
        h.ctl.handles_back = true;
        h.speech(match place {
            1 => 0x9d,
            2 => 0xa6,
            3 => 0xaa,
            _ => 0xa1,
        });
    }

    /// 0x4cc980.
    fn enter(h: &mut Handle) {
        for stage in 1..=3 {
            let o = Self::area(h, stage);
            h.on_arrival(o, false);
        }
        for stage in 1..=3 {
            let o = Self::picture(h, stage);
            h.tree[o].on_draw = Callback::None;
        }
        let o = Self::picture(h, 3);
        if h.tree[o].textures[Look::Normal as usize].is_some() {
            h.tree.set_texture(o, None);
        }
        h.tree.set_drawable(o, false);
        h.done();
    }
}

impl Screen for CupEnd {
    fn file(&self) -> &'static str {
        "UI/ENDC.UI"
    }

    /// 0x4cc790.
    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.on_arrival(root, true);
        h.show_plain(true);
        let bar = h.tree.get(BAR);
        h.tree[bar].on_activate = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Hide => h.ctl.handles_back = false,
            Event::Activate(_) => Self::enter(h),
            // 0x4cce20
            Event::Draw(o) => {
                if self.crest.is_some_and(|f| !h.ctl.loader.is_loaded(f)) {
                    return;
                }
                h.tree[o].on_draw = Callback::None;
                let icon = &h.cx.career.content.cups[h.cx.flow.current.cup as usize - 1].icon;
                let picture = h.texture(&cup_picture(icon));
                for stage in 1..=3 {
                    let o = Self::picture(h, stage);
                    h.tree.set_texture(o, Some(picture));
                    h.tree.set_clear(o, false);
                }
            }
            Event::AnimationEnd(o, _) => {
                if o == h.tree.root() {
                    // 0x4cca80
                    if !self.ready {
                        self.prompt(h, true);
                        h.show_ids(&[FLASHING], true);
                        h.show_ids(&[MOVING], false);
                    }
                } else if o == Self::area(h, 1) {
                    // 0x4ccb50: it waits for the picture
                    let picture = Self::picture(h, 1);
                    if h.tree[picture].textures[Look::Normal as usize].is_none() {
                        return;
                    }
                    h.on_arrival(o, false);
                    Self::stage(h, 2);
                    let next = Self::area(h, 2);
                    h.tree.restart(next);
                    h.on_arrival(next, true);
                } else {
                    // 0x4ccbf0
                    h.on_arrival(o, false);
                    Self::stage(h, 3);
                    let last = Self::area(h, 3);
                    h.tree.restart(last);
                }
            }
            _ => {}
        }
    }
}
