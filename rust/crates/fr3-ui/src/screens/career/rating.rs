//! DRIVER RATING (`DRRAT.UI`, module 0xa, 0x4d0080 .. 0x4d1240): what a better result is worth. Opening the page stores the result.
//!
//! The bars of the results that are new drain one after the other, and the bar of the rating grows by what they are worth. When
//! it is full, the next rating begins.

use super::{GREY, text};
use crate::engine::tree::{Animation, Callback, Channel, Look, Object, rgba};
use crate::engine::{Event, Handle, Screen};
use fr3_api::sound::{SoundEvent, Speech, UiSound};
use fr3_api::ui2d::Argb;
use fr3_base::{Real, r};
use fr3_career::rating::{Award, Kind, THRESHOLDS, row_shares, speech};

/// What happens when the bar of the rating has grown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Next {
    /// 0x4d0320: the next row, after a while.
    #[default]
    Row,
    /// 0x4d0cf0: it is full.
    Full,
}

/// The screen.
#[derive(Default)]
pub struct Rating {
    award: Option<Award>,
    /// 0x8db6a4 + 1: rating shown, 1..=6.
    rating: i32,
    /// 0x8db6c4: part of the bar that each row fills.
    shares: [f32; 3],
    /// 0x8db6ac: number of rows from the lowest one that are done.
    stage: usize,
    /// 0x592158: seconds waited.
    waited: f32,
    next: Next,
    /// 0x592150, 0x592154, 0x8db698: what goes on into the next rating.
    rest: Option<(f32, Argb)>,
}

const VALUE: &str = "DRIVER_RATING_BAR_VALUE";
const INCREASE: &str = "DRIVER_RATING_BAR_INCREASE";
const NAME: &str = "RANKING_TEXT";
const PROMPT: &str = "VERTICAL_BOTTOM_BAR";

/// Rows from the lowest one: bar, label, colour (0x4d0f10).
const ROWS: [(&str, &str, Argb); 3] = [
    ("MIN_POINTS_BAR", "MIN_TEXT", rgba(255, 249, 135, 255)),
    ("MED_POINTS_BAR", "MED_TEXT", rgba(113, 194, 0, 255)),
    ("MAX_POINTS_BAR", "MAX_TEXT", rgba(173, 44, 75, 255)),
];
/// The bar of the rating.
const BAR: Argb = rgba(125, 125, 125, 255);
const RED: Argb = rgba(255, 0, 0, 255);

impl Rating {
    /// 0x4d05f0.
    fn begin(&mut self, h: &mut Handle) {
        let challenge = h.cx.flow.single_type == 2;
        let labels = if challenge {
            [0x10d, 0x10f, 0x10e]
        } else {
            [0x491, 0x490, 0x48f]
        };
        for ((_, id, _), text) in ROWS.into_iter().zip(labels) {
            let text = h.word(text);
            let o = h.tree.get(id);
            h.tree.set_text(o, text);
        }
        self.award = if challenge {
            h.cx.career.award_challenge(h.cx.flow.current.car)
        } else {
            h.cx.career.award_cup()
        };
        let award = self.award;
        self.rating = award.map_or(1, |a| a.rating);
        let lit = award.map_or([false; 3], |a| a.lit);
        for (row, lit) in lit.into_iter().enumerate() {
            Self::light(h, row, lit);
        }
        self.stage = lit.iter().position(|&l| l).unwrap_or(0);
        self.share();
    }

    /// 0x4d1090. The last rating has no bar to fill; the old numbers stay.
    fn share(&mut self) {
        let kind = self.award.map_or(Kind::Challenge, |a| a.kind);
        if let Some(shares) = row_shares(kind, self.rating) {
            self.shares = shares;
        }
    }

    /// 0x4d0f10.
    fn light(h: &mut Handle, row: usize, on: bool) {
        let (bar, label, colour) = ROWS[row];
        let o = h.tree.get(bar);
        h.tree.set_disabled(o, !on);
        h.tree.set_drawable(o, on);
        h.tree.set_colour(o, if on { colour } else { BAR });
        let label = h.tree.get(label);
        h.tree.set_disabled(label, !on);
        h.tree.set_drawable(label, true);
        h.tree.set_font_colour(label, GREY);
        h.show_ids(&[&format!("{bar}_BG")], false);
    }

    /// 0x4d1240.
    fn write_name(&self, h: &mut Handle) {
        let name = fr3_career::rating::text(self.rating);
        let texts = &h.tree.texts;
        let line = format!("{}: {}", texts.get(text::RATING), texts.get(name));
        let o = h.tree.get(NAME);
        h.tree.set_text(o, line);
    }

    fn buzz(h: &mut Handle, on: bool) {
        h.sounds.push(SoundEvent::UiLoop(UiSound::TimerSlide, on));
    }

    /// 0x4d0110.
    fn show(&mut self, h: &mut Handle) {
        h.ctl.handles_back = true;
        let prompt = h.tree.get(PROMPT);
        self.set_focus(prompt, h);
        self.waited = 0.0;
        self.rest = None;
        self.begin(h);
        self.write_name(h);
        let root = h.tree.root();
        self.next = Next::Row;
        h.on_arrival(root, true);
        h.show_ids(&[INCREASE], false);
        // 0x4d0ca0
        let filled = (Real::int(self.award.map_or(0, |a| a.bar)) * 0.01f32).s();
        let value = h.tree.get(VALUE);
        h.tree.set_width(value, filled);
        for (bar, _, _) in ROWS {
            let o = h.tree.get(bar);
            let w = h.tree.size_fraction(o, 0);
            h.tree.grow_end(o, 0, w);
        }
        self.set_focus(prompt, h);
        h.show_plain(false);
    }

    /// 0x4d0320: after 1.5 s the bar of the next row drains.
    fn step(&mut self, h: &mut Handle, clock: Object) {
        Self::buzz(h, false);
        let waited = r(h.tick_dt()) + self.waited;
        self.waited = waited.s();
        if waited < 1.5 {
            return;
        }
        self.waited = 0.0;
        h.on_arrival(clock, false);
        let row = self.stage;
        self.stage += 1;
        if !self.award.is_some_and(|a| a.lit.get(row) == Some(&true)) {
            h.show_ids(&[PROMPT], true);
            return;
        }
        let (bar, _, colour) = ROWS[row];
        let o = h.tree.get(bar);
        let w = h.tree.size_fraction(o, 0);
        h.tree.grow_start(o, 0, w);
        h.tree.grow_end(o, 0, 0.0);
        h.tree.restart(o);
        let value = h.tree.get(VALUE);
        let target = (r(h.tree.size_end(value, 0)) + self.shares[row]).s();
        self.grow(h, target, colour);
        Self::buzz(h, true);
    }

    /// 0x4d0b10: the bar of the rating grows; what is new has the colour of its row.
    fn grow(&mut self, h: &mut Handle, target: f32, colour: Argb) {
        const NEAR: f32 = 0.0001;
        let mut target = target;
        if target > 1.0 {
            self.rest = Some(((r(target) + -1.0f32).s(), colour));
            target = 1.0;
        }
        let full = r(target) + -NEAR <= 1.0 && r(target) + NEAR >= 1.0;
        self.next = if full { Next::Full } else { Next::Row };
        let value = h.tree.get(VALUE);
        h.on_arrival(value, true);
        let from = h.tree.size_end(value, 0);
        h.tree.grow_start(value, 0, from);
        h.tree.grow_end(value, 0, target);
        h.tree.restart(value);
        let increase = h.tree.get(INCREASE);
        let x = (r(h.tree.start_fraction(value, 0)) + from).s();
        h.tree.set_x(increase, x);
        h.tree.grow_start(increase, 0, 0.0);
        h.tree.grow_end(increase, 0, (r(target) - from).s());
        h.tree.set_colour(increase, colour);
        h.on_arrival(increase, true);
        h.tree.set_drawable(increase, true);
        h.tree.restart(increase);
    }

    /// 0x4d0cf0: the full bar flares up, and the next rating is written in red.
    fn full(&mut self, h: &mut Handle, value: Object) {
        h.on_arrival(value, false);
        let w = h.tree.size_end(value, 0);
        h.tree.grow_start(value, 0, w);
        h.tree.set_colour_start(value, RED);
        h.tree.set_colour_end(value, rgba(255, 255, 0, 255));
        h.tree.clock_mut(value, Channel::Colour).animation = Animation::Loop;
        h.tree.restart(value);
        // 0x51db30 speaks of the rating that the profile has now
        if let Some(line) = h.cx.career.profile().and_then(|p| speech(p.rating)) {
            h.sounds.push(SoundEvent::Speech {
                line: Speech(line as u16),
                in_race: true,
                force: false,
            });
        }
        if self.rating >= 6 {
            return;
        }
        self.rating += 1;
        self.share();
        self.write_name(h);
        let name = h.tree.get(NAME);
        h.tree.set_font_colour(name, GREY);
        h.tree.set_look_font_colour_start(name, Look::Normal, RED);
        h.on_arrival(name, true);
        h.tree.restart(name);
    }

    fn grey_value(h: &mut Handle) -> Object {
        let value = h.tree.get(VALUE);
        h.tree.set_colour_start(value, BAR);
        h.tree.set_colour_end(value, BAR);
        value
    }

    /// 0x4d0df0: the new rating begins with an empty bar and what was left.
    fn next_rating(&mut self, h: &mut Handle, name: Object) {
        h.on_arrival(name, false);
        let value = Self::grey_value(h);
        h.tree.clock_mut(name, Channel::Colour).animation = Animation::Forward;
        let last = self.rating >= 6;
        let w = if last { 1.0 } else { 0.0 };
        h.tree.grow_start(value, 0, w);
        h.tree.grow_end(value, 0, w);
        let label = h.tree.get(NAME);
        h.tree.set_font_colour(label, GREY);
        h.tree.restart(value);
        let Some((rest, colour)) = self.rest else {
            self.next = Next::Row;
            h.on_arrival(value, true);
            return;
        };
        if last {
            return;
        }
        self.rest = None;
        // 0x4d11c0: the same points are another part of this rating
        let length = |rating: i32| Real::int(THRESHOLDS[rating as usize] - THRESHOLDS[rating as usize - 1]);
        let points = (length(self.rating - 1) * rest).s();
        let part = (r(points) / length(self.rating)).s();
        self.grow(h, part, colour);
    }
}

impl Screen for Rating {
    fn file(&self) -> &'static str {
        "UI/DRRAT.UI"
    }

    /// 0x4d0080.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        let prompt = h.tree.get(PROMPT);
        h.tree[prompt].on_activate = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => self.show(h),
            Event::Hide => {
                h.ctl.handles_back = false;
                Self::buzz(h, false);
            }
            Event::AnimationEnd(o, _) => match h.tree[o].id.as_deref() {
                // 0x4d0cd0
                Some(INCREASE) => {
                    h.on_arrival(o, false);
                    h.tree.set_drawable(o, false);
                }
                Some(NAME) => self.next_rating(h, o),
                Some(VALUE) if self.next == Next::Full => self.full(h, o),
                _ => self.step(h, o),
            },
            // 0x4d0250
            Event::Activate(o) => {
                for id in [VALUE, NAME] {
                    let clock = h.tree.get(id);
                    h.on_arrival(clock, false);
                }
                let value = Self::grey_value(h);
                h.tree.clock_mut(o, Channel::Colour).animation = Animation::Forward;
                h.tree.grow_start(value, 0, 0.0);
                h.tree.grow_end(value, 0, 0.0);
                let name = h.tree.get(NAME);
                h.tree.set_font_colour(name, GREY);
                Self::buzz(h, false);
                let _ = h.quick_exit(false);
            }
            _ => {}
        }
    }
}
