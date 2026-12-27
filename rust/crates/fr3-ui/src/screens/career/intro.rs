//! COMPETITION INTRO and ROUND INTRO (`CMPIN.UI`, `RNDIN.UI`, modules 0x43 and 0x42, 0x4cba10 .. 0x4cc3a0): a film, and over it a dark
//! band with lines that slide in from the left.
//!
//! The original plays the film while the page is shown, in a loop of its own. Here the gameflow plays it: it opens the module,
//! makes a pass of the menus for each picture of the film, which this page draws with the text over it, and tells
//! [`crate::Ui::film_ended`] when the film is over or was skipped.

use super::{level_text, text};
use crate::engine::text::Fonts;
use crate::engine::tree::rgba;
use crate::engine::{Callback, Event, Handle, Screen, colours};
use fr3_api::ui2d::{Blend, Corner, Layer, Picture, Prim, Rect, UNSCALED};
use fr3_base::{Real, r};

/// The page of one of the two films.
pub struct Intro {
    file: &'static str,
    lines: Vec<Line>,
    /// 0x8db284, 0x8db4d8: seconds of the film.
    clock: f32,
    /// The lines get their places with the first picture (0x5920b4, 0x5920bc).
    first: bool,
}

struct Line {
    text: String,
    /// Fraction of the window.
    x: f32,
}

/// Right edge of the lines, and the height of the first one.
const RIGHT: f32 = 0.892_647;
const TOP: f32 = 0.754_167;

impl Intro {
    /// Before the first round.
    pub fn cup() -> Self {
        Self::new("UI/CMPIN.UI")
    }

    /// Before each round.
    pub fn round() -> Self {
        Self::new("UI/RNDIN.UI")
    }

    fn new(file: &'static str) -> Self {
        Self {
            file,
            lines: Vec::new(),
            clock: 0.0,
            first: true,
        }
    }

    /// 0x4cbd60, 0x4cc2c0.
    fn texts(&self, h: &Handle) -> Vec<String> {
        let career = &*h.cx.career;
        let content = &career.content;
        let cup = &content.cups[h.cx.flow.current.cup as usize - 1];
        let line = |label: i32, value: &str| format!("{}: {value}", h.tree.texts.get(label));
        if self.file.ends_with("CMPIN.UI") {
            let level = h.tree.texts.get(level_text(cup.level));
            return vec![h.word(cup.text), line(text::DIFFICULTY, level)];
        }
        let raced = career.cup().map_or(0, |c| c.rounds_raced);
        let Some(round) = cup.rounds.get(raced as usize) else {
            return Vec::new();
        };
        let track = h.tree.texts.get(content.tracks[round.track].text);
        let mode = h.tree.texts.get(content.mode(round.mode).text);
        vec![
            line(text::ROUND, &(raced + 1).to_string()),
            line(0x382, track),
            line(0x195, &round.laps.to_string()),
            line(0x2e5, mode),
        ]
    }

    /// 0x4cbae0, 0x4cbea0: a picture of the film with the band and the lines.
    fn draw(&mut self, h: &mut Handle) {
        let screen = h.tree.screen;
        let [w, height] = screen.map(Real::int);
        let corner = |x: f32, y: f32, u: f32, v: f32| Corner { x, y, u, v };
        let (right, bottom) = (w.s(), height.s());
        h.out.push(
            Layer::Raw,
            Prim::Picture {
                picture: Picture::Movie,
                corners: [
                    corner(0.0, 0.0, 0.0, 0.0),
                    corner(right, 0.0, 1.0, 0.0),
                    corner(right, bottom, 1.0, 1.0),
                    corner(0.0, bottom, 0.0, 1.0),
                ],
                colour: super::WHITE,
                blend: Blend::Opaque,
            },
        );
        let top = (height * 0.718_75f32).s();
        let rect = Rect {
            x0: 0.0,
            y0: r(top).to_i32() as f32,
            x1: right,
            y1: (height * 0.4167f32 + top).to_i32() as f32,
        };
        h.out.push(
            Layer::Menu,
            Prim::Fill {
                rect,
                colour: rgba(0, 0, 0, 175),
            },
        );
        let assets = h.tree.assets.clone();
        let fonts: &Fonts = &assets.fonts;
        let slot = |i: usize| if i == 0 { 1 } else { 2 };
        let targets: Vec<f32> = self
            .lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let share = r(fonts.text_width(slot(i), &line.text, screen)) / w;
                // only the second line's is stored on the way (0x4cbc02, 0x4cbfc2)
                let share = if i == 1 { r(share.s()) } else { share };
                (r(RIGHT) - share).s()
            })
            .collect();
        if std::mem::take(&mut self.first) {
            for (line, target) in self.lines.iter_mut().zip(&targets) {
                line.x = (r(-1.0) - *target).s();
            }
        }
        // the gap of 8 pixels between the lines is divided as a whole number and comes to nothing
        let gap = (8 / screen[1]) as f32;
        let part = |i: usize| (r(fonts.line_height(slot(i), screen)) / height).s();
        let mut y = TOP;
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                y = (r(part(i - 1)) + y + gap).s();
            }
            h.out.push(
                Layer::Menu,
                Prim::Text {
                    text: line.text.clone(),
                    // 0x40e720, 0x41f1b8: the text starts at a whole pixel
                    x: r((w * line.x).s()).to_i32() as f32,
                    y: r((height * y).s()).to_i32() as f32,
                    font: slot(i) as u8,
                    style: 0,
                    colour: colours::LIGHT_FOCUS,
                    scale: 1.0,
                    about: UNSCALED,
                },
            );
        }
        for (i, (line, target)) in self.lines.iter_mut().zip(targets).enumerate() {
            let starts = i == 0 || r(self.clock) > i as f32 * 0.5;
            if starts && line.x < target {
                let x = r(target) * h.cx.dt * 2.0f32 + line.x;
                line.x = if x > target { target } else { x.s() };
            }
        }
        self.clock = (r(self.clock) + h.cx.dt).s();
    }
}

impl Screen for Intro {
    fn file(&self) -> &'static str {
        self.file
    }

    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].on_draw = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4cba50, 0x4cbe10
            Event::Show => {
                h.ctl.handles_back = true;
                self.lines = self.texts(h).into_iter().map(|text| Line { text, x: 0.0 }).collect();
                self.clock = 0.0;
                self.first = true;
            }
            Event::Draw(_) => self.draw(h),
            Event::FilmEnded => h.done(),
            _ => {}
        }
    }
}
