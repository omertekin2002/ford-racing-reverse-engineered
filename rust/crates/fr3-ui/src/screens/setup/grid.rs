//! The pictures of cars and tracks: BUTTONs made by code below MATRIXWINDOW, and the yellow frame round the one with the focus
//! (0x4a97cf .. 0x4a9b21, 0x4c4237 .. 0x4c454f, `ui-race-setup.md` 3.4, 5.3).

use crate::engine::tree::Channel;
use crate::engine::{Callback, Handle, Kind, Object, rgba};
use fr3_base::{Real, r};

/// Seconds that a picture is on its way (0x3e088872).
const SLIDE: f64 = 0.133_333;
/// Seconds by which each column starts later than the one before.
const STAGGER: f64 = 0.033_333;
/// Seconds in which the frame appears.
const FADE: f64 = 0.166_667;

/// Upper edge of the pictures before they slide down.
#[derive(Clone, Copy, Debug)]
pub enum Start {
    /// So much from the place of the row.
    Above(f32),
    /// There.
    At(f32),
}

/// Measures of a grid, as the code has them: doubles that become singles in the object.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// Rows.
    pub rows: usize,
    /// Columns.
    pub columns: usize,
    /// Place of the first picture, fractions of the window.
    pub at: [f32; 2],
    /// Where the pictures come from.
    pub from: Start,
    /// Size of a picture.
    pub size: [f64; 2],
    /// Its size with the focus, and by how much its corner moves.
    pub focused_size: [f64; 2],
    /// See `focused_size`.
    pub focused_at: [f32; 2],
    /// Size of the frame before it goes round a picture, at the end and at the start of its clock.
    pub frame_size: [[f64; 2]; 2],
}

/// The objects of a grid.
#[derive(Clone, Debug)]
pub struct Grid {
    /// GLOWBUTTON.
    pub frame: Object,
    /// Row by row.
    pub slots: Vec<Object>,
    columns: usize,
}

fn single(v: f64) -> f32 {
    Real::new(v).s()
}

impl Grid {
    /// Makes the objects. The pitch is the size in whole pixels and 5 more, whatever the window.
    pub fn new(h: &mut Handle, window: Object, shape: &Shape) -> Self {
        let frame = h.tree.create(Kind::Button, Some(window));
        let picture = h.tree.assets.textures.index("GRAPHICS\\GAME\\CARGLOW.PSD");
        let n = &mut h.tree[frame];
        n.id = Some("GLOWBUTTON".into());
        n.on_activate = Callback::Screen;
        for look in &mut n.looks {
            look.size_end = shape.frame_size[0].map(single);
            look.size_start = shape.frame_size[1].map(single);
        }
        n.colours[0] = crate::engine::tree::Range {
            end: rgba(255, 255, 0, 255),
            start: rgba(255, 255, 0, 0),
        };
        n.stretch = true;
        n.clocks[Channel::Colour as usize].active = true;
        n.clocks[Channel::Size as usize].active = true;
        for c in [Channel::Colour, Channel::Position, Channel::Size] {
            n.clocks[c as usize].length = single(FADE);
        }
        h.tree.set_texture_index(frame, picture);
        h.tree.update(frame);

        let mut slots: Vec<Object> = Vec::new();
        let screen = h.tree.screen;
        let mut y = shape.at[1];
        for row in 0..shape.rows {
            let mut x = shape.at[0];
            let from = match shape.from {
                Start::Above(d) => (r(y) + d).s(),
                Start::At(y) => y,
            };
            for column in 0..shape.columns {
                let o = h.tree.create(Kind::Button, Some(window));
                let n = &mut h.tree[o];
                n.item = (row * shape.columns + column) as i32;
                n.on_activate = Callback::Screen;
                n.on_event = Callback::Screen;
                n.stretch = true;
                for (i, look) in n.looks.iter_mut().enumerate() {
                    look.position_end = [x, y];
                    look.position_start = [x, from];
                    look.size_end = shape.size.map(single);
                    look.size_start = look.size_end;
                    if i == 1 {
                        look.position_end = [(r(x) + shape.focused_at[0]).s(), (r(y) + shape.focused_at[1]).s()];
                        look.position_start = [x, y];
                        look.size_end = shape.focused_size.map(single);
                    }
                }
                for c in [Channel::Colour, Channel::Position, Channel::Size] {
                    let clock = &mut n.clocks[c as usize];
                    clock.length = single(SLIDE);
                    clock.offset = (Real::int(column as i32) * Real::new(STAGGER)).s();
                    clock.active = c != Channel::Colour;
                }
                h.tree.update(o);
                x = (r(x) + pitch(h.tree.size(o)[0], screen[0])).s();
                slots.push(o);
            }
            y = (r(y) + pitch(h.tree.size(slots[row * shape.columns])[1], screen[1])).s();
        }
        for (i, &o) in slots.iter().enumerate() {
            let (row, column) = (i / shape.columns, i % shape.columns);
            let at = |row: usize, column: usize| Some(slots[row % shape.rows * shape.columns + column % shape.columns]);
            h.tree[o].links = [
                at(row, column + shape.columns - 1),
                at(row, column + 1),
                at(row + shape.rows - 1, column),
                at(row + 1, column),
            ];
        }
        Self {
            frame,
            slots,
            columns: shape.columns,
        }
    }

    /// Place of an object among the slots.
    pub fn index(&self, o: Object) -> Option<usize> {
        self.slots.iter().position(|&s| s == o)
    }

    /// Lets the slots come from their start again, whatever they did at the last visit.
    pub fn reset(&self, h: &mut Handle) {
        for &o in &self.slots {
            h.tree.clock_mut(o, Channel::Position).animation = crate::engine::Animation::Forward;
        }
    }

    /// 0x4aade0 .. 0x4aaff0, 0x4c5320 .. 0x4c5519: the frame goes round a slot, 4 pixels outside its box with the focus, and is drawn before it and behind
    /// all others.
    pub fn frame_slot(&self, h: &mut Handle, slot: Object) {
        let look = h.tree[slot].looks[1];
        let screen = h.tree.screen;
        let edge = |v: f32, axis: usize, more: f32| {
            let whole = (Real::int(screen[axis]) * v).floor().s();
            let v = (r((r(whole) + more).s()) + 0.05f32).s();
            (r(v) / Real::int(screen[axis])).s()
        };
        let at = [0, 1].map(|a| edge(look.position_end[a], a, -4.0));
        let size = [0, 1].map(|a| edge(look.size_end[a], a, 8.0));
        h.tree.set_x(self.frame, at[0]);
        h.tree.set_y(self.frame, at[1]);
        h.tree.set_width(self.frame, size[0]);
        h.tree.set_height(self.frame, size[1]);
        h.tree.restart_channel(self.frame, Channel::Position);
        h.tree.restart_channel(self.frame, Channel::Size);
        h.tree.bring_to_front(self.frame);
        h.tree.bring_to_front(slot);
    }

    /// 0x4aa576, 0x4c4f3e: the frame appears when the slot with the focus has arrived.
    pub fn show_frame(&self, h: &mut Handle) {
        let Some(focus) = h.focus() else { return };
        let offset = h.tree.clock(focus, Channel::Position).offset;
        h.tree.clock_mut(self.frame, Channel::Colour).offset = offset;
        h.tree.restart_channel(self.frame, Channel::Colour);
    }

    /// The last slot of the upper row that shows something: the page waits for it (0x4aa850, 0x4c5149).
    pub fn last_visible(&self, h: &Handle) -> Object {
        let row = &self.slots[..self.columns];
        let visible = row.iter().take_while(|&&o| h.tree.is_drawable(o)).count();
        // without any the original takes what lies before the list; that is never the case
        row[visible.max(1) - 1]
    }
}

/// 0x4a99b2 .. 0x4a99eb: step to the next picture.
fn pitch(size: f32, screen: i32) -> f32 {
    (r((r(size).floor() + 5.0).s()) / Real::int(screen)).s()
}
