//! One pass over the open screens: every object advances its clocks, is drawn, then its children (`ui-engine.md` 5, 6, 9).
//!
//! Clocks and drawing are one walk, as in the original: a callback of a later object does not change what was already
//! drawn in this pass.

use super::handle::Handle;
use super::text::Fonts;
use super::textures::Texture;
use super::tree::{Animation, Callback, Channel, Kind, Look, Object, State};
use super::{Event, Screen};
use fr3_api::ui2d::{Blend, Corner, Layer, Prim, Rect};
use fr3_base::{Real, r};

/// x0, y0, x1, y1.
type Edges = [f32; 4];

/// Object clip and draw clip (`ui-engine.md` 6). The object clip lives on from screen to screen.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Clips {
    /// 0x8cba50..5c: fills are cut to it.
    pub object: Edges,
    /// 0x73a470..7c: pictures, texts and lines are cut to it.
    pub draw: Edges,
    /// What the renderer was told last.
    sent: Option<Edges>,
}

impl Clips {
    /// Both the whole window.
    pub fn window(screen: [i32; 2]) -> Self {
        let all = [0.0, 0.0, screen[0] as f32, screen[1] as f32];
        Self {
            object: all,
            draw: all,
            sent: Some(all),
        }
    }
}

/// A screen with everything its code can reach.
pub(crate) struct Runner<'r, 'a, 'c> {
    pub screen: &'r mut dyn Screen,
    pub h: Handle<'a, 'c>,
}

fn floors(e: Edges) -> Edges {
    e.map(|v| r(v).floor().s())
}

impl Runner<'_, '_, '_> {
    /// 0x48b6f0 for one screen.
    pub fn screen_pass(&mut self) {
        let root = self.h.tree.root();
        if !self.h.tree[root].drawable {
            return;
        }
        for c in [Channel::Colour, Channel::Position, Channel::Size] {
            self.tick(root, c);
        }
        self.h.tree.update(root);
        self.draw(root);
        if let Some(c) = self.h.tree.child(root) {
            let b = self.h.tree[root].looks[0];
            let far = [0, 1].map(|i| (r(b.position[i]) + b.size[i]).s());
            self.h.ctl.clips.draw = [b.position[0], b.position[1], far[0], far[1]];
            self.chain(c);
        }
    }

    /// An object and its later brothers.
    fn chain(&mut self, first: Object) {
        let mut next = Some(first);
        while let Some(o) = next {
            if self.h.tree[o].kind == Kind::ListBox {
                self.list_box(o);
            } else {
                self.child(o);
            }
            // a callback may have deleted the object
            next = if self.h.tree.exists(o) {
                self.h.tree.next(o)
            } else {
                None
            };
        }
    }

    /// 0x489fb0.
    fn child(&mut self, o: Object) {
        let saved = floors(self.h.ctl.clips.object);
        for c in Channel::ALL {
            self.tick(o, c);
        }
        self.h.tree.update(o);
        let mut clip = [0.0; 4];
        if let Some(p) = self.h.tree[o].parent {
            self.h.ctl.clips.object = self.cut_box(p);
            clip = self.cut_box(o);
            self.h.ctl.clips.object = clip;
        }
        if self.h.tree[o].drawable {
            let b = &self.h.tree[o].looks[0];
            let (y, h) = (b.position[1], b.size[1]);
            if r(y) + h >= clip[1] && y <= clip[3] {
                self.draw(o);
            }
            if let Some(c) = self.h.tree.child(o) {
                self.chain(c);
            }
        }
        self.h.ctl.clips.object = saved;
    }

    /// 0x48db30. It puts the draw clip in the place of the object clip, not what was there before.
    fn list_box(&mut self, o: Object) {
        let saved = self.h.ctl.clips.draw;
        for c in [Channel::Colour, Channel::Position, Channel::Size] {
            self.tick(o, c);
        }
        self.h.tree.update(o);
        let parent = self.h.tree[o].parent;
        if let Some(p) = parent {
            self.h.ctl.clips.object = self.cut_box(p);
        }
        if self.h.tree[o].drawable {
            self.draw(o);
            if let Some(c) = self.h.tree.child(o) {
                self.chain(c);
            }
        }
        self.h.ctl.clips.object = saved;
        if let Some(p) = parent.filter(|_| self.h.tree.next(o).is_some()) {
            self.h.ctl.clips.object = self.edges(p);
        }
    }

    /// The box of the shown look, not rounded.
    fn edges(&self, o: Object) -> Edges {
        let g = self.h.tree[o].drawn_box();
        let far = [0, 1].map(|i| (r(g.position[i]) + g.size[i]).s());
        [g.position[0], g.position[1], far[0], far[1]]
    }

    /// The box cut to the object clip.
    fn cut_box(&self, o: Object) -> Edges {
        self.cut(self.edges(o))
    }

    /// 0x48e4d0: cuts to the object clip and the window.
    fn cut(&self, mut e: Edges) -> Edges {
        let clip = self.h.ctl.clips.object;
        for axis in 0..2 {
            let far = self.h.tree.screen[axis] as f32;
            let (mut a, mut b) = (e[axis], e[axis + 2]);
            if a < clip[axis] {
                a = clip[axis];
            }
            if a < 0.0 {
                a = 0.0;
            }
            if b < a {
                b = a;
            }
            if b > clip[axis + 2] {
                b = clip[axis + 2];
            }
            if b > far {
                b = far;
            }
            if a > b {
                a = b;
            }
            (e[axis], e[axis + 2]) = (a, b);
        }
        e
    }

    /// 0x484ed0, 0x485170, 0x485430, 0x4856e0: advances one clock.
    fn tick(&mut self, o: Object, c: Channel) {
        let mut dt = if self.h.ctl.frozen { 0.0 } else { self.h.cx.dt };
        if dt > 0.5 {
            dt = f32::from_bits(0x3d4c_cccd);
        }
        let clock = self.h.tree.clock_mut(o, c);
        let forward = matches!(
            clock.animation,
            Animation::Forward | Animation::Loop | Animation::PingPong
        );
        let over = if forward {
            // the sum is compared before it is stored
            let sum = r(clock.elapsed) + dt;
            clock.elapsed = sum.s();
            sum - clock.offset > clock.length
        } else {
            clock.elapsed = (r(clock.elapsed) - dt).s();
            clock.elapsed < 0.0
        };
        if !over {
            return;
        }
        // the callback sees the clocks of the last pass, except this one
        let t = self.h.tree.progress_of(o, c);
        self.h.tree.clock_mut(o, c).t = t;
        let before = self.h.tree.clock(o, c).animation;
        if before == Animation::Backward && c == Channel::Position {
            self.h.tree.clock_mut(o, c).active = false;
        }
        self.clock_ended(o, c);
        if !self.h.tree.exists(o) {
            return;
        }
        let clock = self.h.tree.clock_mut(o, c);
        match before {
            Animation::Forward if matches!(c, Channel::Value | Channel::Colour) => clock.active = false,
            Animation::Forward => {}
            Animation::Backward => clock.active &= c == Channel::Position,
            Animation::Loop => (clock.elapsed, clock.active) = (0.0, true),
            Animation::PingPong => (clock.animation, clock.active) = (Animation::Pong, true),
            Animation::Pong => (clock.animation, clock.elapsed, clock.active) = (Animation::PingPong, 0.0, true),
        }
    }

    fn clock_ended(&mut self, o: Object, c: Channel) {
        match self.h.tree.clock(o, c).end {
            Callback::None => {}
            Callback::RingBlink => self.h.ring_blink(o),
            Callback::AcceptBlink => self.h.accept_blink(o),
            Callback::TitleGone => self.h.title_gone(o),
            Callback::ExitDone => {
                if self.h.exit_done(o) {
                    self.screen.event(Event::Deferred, &mut self.h);
                }
            }
            Callback::MessageBox => self.h.message_box_shown(),
            _ => self.screen.event(Event::AnimationEnd(o, c as u8), &mut self.h),
        }
    }

    /// Slot `8c8730`: the object itself.
    fn draw(&mut self, o: Object) {
        match self.h.tree[o].kind {
            Kind::Area | Kind::Screen | Kind::Graphic => self.area(o),
            Kind::Button => self.button(o),
            Kind::Text => {
                let b = self.whole_box(o);
                self.text(o, b);
            }
            Kind::ListBox => self.list_background(o),
            Kind::Basic => {
                if !self.h.tree[o].clear {
                    let b = self.whole_box(o);
                    self.fill(o, b);
                }
                self.drawn(o);
            }
        }
    }

    /// Edges on whole pixels: floor of position and of size, separately.
    fn whole_box(&self, o: Object) -> Edges {
        let g = self.h.tree[o].drawn_box();
        let near = [0, 1].map(|i| r(g.position[i]).floor().s());
        let far = [0, 1].map(|i| (r(g.size[i]).floor() + near[i]).s());
        [near[0], near[1], far[0], far[1]]
    }

    /// 0x486cb0: the draw callback.
    fn drawn(&mut self, o: Object) {
        if self.h.tree[o].kind == Kind::Screen {
            self.screen.event(Event::Frame, &mut self.h);
        }
        match self.h.tree[o].on_draw {
            Callback::None => {}
            Callback::Caret => self.h.blink_caret(o),
            Callback::View3d => {
                if self.h.view_pass(o) {
                    self.screen.event(Event::ViewDrawn(o), &mut self.h);
                }
            }
            Callback::MessageBox => self.h.message_box_pass(),
            Callback::LoadingBar => self.h.loading_bar(),
            _ => self.screen.event(Event::Draw(o), &mut self.h),
        }
    }

    /// The picture that an object shows: of the pressed or highlighted look, else the normal one, else the registered.
    fn picture(&self, o: Object) -> Option<Texture> {
        let n = &self.h.tree[o];
        let own = |l: Look| n.textures[l as usize];
        let special = match n.state {
            State::Pressed => own(Look::Pressed),
            _ => None,
        };
        special
            .or_else(|| if n.highlighted { own(Look::Highlighted) } else { None })
            .or_else(|| own(Look::Normal))
            .or_else(|| self.h.tree.assets.textures.by_index(n.texture_index))
    }

    /// 0x483540, 0x48aa20: AREA, SCREEN, GRAPHIC. They cut themselves to their own box.
    fn area(&mut self, o: Object) {
        let b = self.whole_box(o);
        let saved = self.h.ctl.clips.draw;
        self.h.ctl.clips.draw = floors(self.h.ctl.clips.object);
        let n = &self.h.tree[o];
        if n.textured {
            if let Some((t, size)) = self.picture(o).and_then(|t| self.natural(t)) {
                let mut e = b;
                if n.stretch {
                    for (axis, flip) in n.flip.into_iter().enumerate() {
                        if flip {
                            e.swap(axis, axis + 2);
                        }
                    }
                } else {
                    for axis in 0..2 {
                        let mut offset = n.texture_offset[axis];
                        if n.flip[axis] {
                            offset = (r(offset) * -1.0).s();
                            (e[axis], e[axis + 2]) = (b[axis + 2], (r(b[axis + 2]) - Real::int(size[axis])).s());
                        } else {
                            e[axis + 2] = (Real::int(size[axis]) + b[axis]).s();
                        }
                        let shift = r(offset) * n.drawn_box().size[axis];
                        (e[axis], e[axis + 2]) = ((r(e[axis]) + shift).s(), (r(e[axis + 2]) + shift).s());
                    }
                }
                let tint = n.colour(Look::Normal);
                self.quad(t, e, tint);
            }
        } else if !n.clear {
            self.fill(o, b);
        }
        self.text(o, b);
        self.drawn(o);
        self.h.ctl.clips.draw = saved;
    }

    fn natural(&self, t: Texture) -> Option<(Texture, [i32; 2])> {
        let size = self.h.tree.assets.textures.natural_size(t, self.h.tree.screen)?;
        Some((t, size))
    }

    /// 0x48b8c0. Under a picture the text starts from the left and upper edge as they are, not from whole pixels: the
    /// original reads the box again for the offset of the picture and keeps that.
    fn button(&mut self, o: Object) {
        let mut b = self.whole_box(o);
        let n = &self.h.tree[o];
        let look = match n.state {
            State::Highlighted => Look::Highlighted,
            State::Normal if n.highlighted => Look::Highlighted,
            _ => Look::Normal,
        };
        if n.textured {
            if let Some((t, size)) = self.picture(o).and_then(|t| self.natural(t)) {
                let (mut e, tint) = (mirrored(b, n.flip, (!n.stretch).then_some(size)), n.colour(look));
                for (i, v) in e.iter_mut().enumerate() {
                    let shift = (r(n.texture_offset[i % 2]) * n.drawn_box().size[i % 2]).floor();
                    *v = (shift + r(*v).floor().s()).s();
                }
                [b[0], b[1]] = n.drawn_box().position;
                self.quad(t, e, tint);
            }
        } else if !n.clear {
            self.button_fill(o, b, look);
        }
        self.text(o, b);
        self.drawn(o);
    }

    /// 0x48d7c0. A picture is drawn whatever the fill is; afterwards the rows are cut to the list's box.
    fn list_background(&mut self, o: Object) {
        let g = *self.h.tree[o].drawn_box();
        if g.size[0] == 0.0 || g.size[1] == 0.0 {
            return;
        }
        let b = self.whole_box(o);
        let n = &self.h.tree[o];
        if let Some(t) = self.picture(o) {
            let size = self.natural(t).map_or([0; 2], |s| s.1);
            let mut e = mirrored(b, n.flip, (!n.stretch).then_some(size));
            for (i, v) in e.iter_mut().enumerate() {
                *v = (r(n.texture_offset[i % 2]) * g.size[i % 2] + *v).s();
            }
            let tint = n.colour(Look::Normal);
            self.quad(t, e, tint);
        } else if !n.clear {
            let look = if n.state == State::Highlighted {
                Look::Highlighted
            } else {
                Look::Normal
            };
            let c = n.colour(look);
            self.fill_with(b, c);
        }
        self.h.ctl.clips.object = self.cut_box(o);
    }

    /// 0x48e410 for a focused or normal object.
    fn fill(&mut self, o: Object, b: Edges) {
        let n = &self.h.tree[o];
        let look = match n.state {
            State::Highlighted => Look::Highlighted,
            State::Normal if n.highlighted => Look::Highlighted,
            _ => Look::Normal,
        };
        let c = n.colour(look);
        self.fill_with(b, c);
    }

    fn fill_with(&mut self, b: Edges, colour: u32) {
        let e = self.cut(b).map(|v| r(v).to_i32());
        self.rectangle(e, colour);
    }

    /// 0x48e2b0: a frame of one pixel is left free on edges that the cut did not move.
    fn button_fill(&mut self, o: Object, b: Edges, look: Look) {
        let cut = self.cut(b);
        if r(cut[2]) - cut[0] < 2.0 || r(cut[3]) - cut[1] <= 2.0 {
            return;
        }
        let mut e = cut.map(|v| r(v).to_i32());
        let (left, top) = (b[0] == cut[0], b[1] == cut[1]);
        e[0] += i32::from(left);
        e[1] += i32::from(top);
        if left && top {
            e[2] -= 1;
            e[3] -= 1;
        }
        let c = self.h.tree[o].colour(look);
        self.rectangle(e, c);
    }

    /// 0x418470.
    fn rectangle(&mut self, e: [i32; 4], colour: u32) {
        let [x0, y0, x1, y1] = e.map(|v| v as f32);
        let rect = Rect { x0, y0, x1, y1 };
        self.h.out.push(Layer::Menu, Prim::Fill { rect, colour });
    }

    /// Tells the renderer the clip in force.
    fn send_clip(&mut self) {
        self.h.send_clip();
    }

    /// 0x48f720.
    fn quad(&mut self, t: Texture, e: Edges, colour: u32) {
        self.h.picture(t, e, colour);
    }

    /// 0x48e840: the text of an object in its box.
    fn text(&mut self, o: Object, b: Edges) {
        let n = &self.h.tree[o];
        if matches!(n.kind, Kind::Graphic | Kind::Basic) {
            return;
        }
        let text: Vec<u16> = self.h.tree.shown_text(o).encode_utf16().collect();
        if text.is_empty() {
            return;
        }
        let screen = self.h.tree.screen;
        let assets = self.h.tree.assets.clone();
        let fonts = &assets.fonts;
        let slot = n.font();
        let pen = Pen {
            slot,
            style: n.font_style,
            colour: n.font_colour(),
            scale: n.font_scale(),
        };
        let place = Placing {
            fonts,
            screen,
            slot,
            scale: pen.scale,
            justify: n.justify,
            offset: [0, 1].map(|i| (r(n.justify_offset[i]) * n.looks[0].size[i]).s()),
            box_: b,
        };
        let (at, about) = place.anchor(&text);
        if text.contains(&9) {
            let stop = (r(n.looks[0].size[0]) * n.tab_stop).s();
            let (mut x, mut rest) = (at[0], &text[..]);
            while !rest.is_empty() {
                let tab = rest.iter().position(|&c| c == 9);
                let column = &rest[..tab.unwrap_or(rest.len())];
                self.h.ctl.line.put(column, tab.is_some());
                rest = tab.map_or(&[], |i| &rest[i + 1..]);
                let shown = self.h.ctl.line.text();
                self.write(&shown, [x, at[1]], about, &pen);
                // the next column starts at a multiple of the stop, counted from the start of this one
                x = ((r(x) / stop).ceil() * stop).s();
            }
            return;
        }
        if !n.wrap {
            self.write(&text, at, about, &pen);
            return;
        }
        let full = (r(b[2]) - b[0]).s();
        let width = (r(full) - r(n.justify_offset[0]) * full * 2.0).s();
        let height = fonts.line_height(slot, screen);
        // the original forgets to add the line's position here; it shows only when the text is scaled
        let fixed_y = place.fixed_y(height);
        let lines = {
            let (mut rest, mut lines) = (Some(&text[..]), Vec::new());
            while let Some((line, next)) = rest.and_then(|t| fonts.line(slot, t, width, screen)) {
                lines.push(line.to_vec());
                rest = next;
            }
            lines
        };
        let above = (Real::int(lines.len() as i32) + -1.0) * height;
        let mut y = match place.justify {
            0..=2 => (r(at[1]) - above * 0.5).s(),
            6..=8 => (r(at[1]) - above).s(),
            _ => at[1],
        };
        for line in lines {
            self.h.ctl.line.put(&line, true);
            let (p, mut fixed) = place.anchor(&line);
            fixed[1] = fixed_y;
            self.write(&line, [p[0], y], fixed, &pen);
            y = (r(y) + height).s();
        }
    }

    /// 0x40e960.
    fn write(&mut self, text: &[u16], at: [f32; 2], about: [f32; 2], pen: &Pen) {
        self.send_clip();
        self.h.out.push(
            Layer::Menu,
            Prim::Text {
                text: String::from_utf16_lossy(text),
                x: at[0],
                y: at[1],
                font: pen.slot as u8,
                style: pen.style,
                colour: pen.colour,
                scale: pen.scale,
                about,
            },
        );
    }
}

/// Edges of a picture that is mirrored in place (BUTTON, LIST_BOX); `size` when it is not stretched.
fn mirrored(b: Edges, flip: [bool; 2], size: Option<[i32; 2]>) -> Edges {
    let mut e = b;
    for axis in 0..2 {
        if flip[axis] {
            e.swap(axis, axis + 2);
        }
        if let Some(size) = size {
            let far = (Real::int(size[axis]) + b[axis]).s();
            e[if flip[axis] { axis } else { axis + 2 }] = far;
        }
    }
    e
}

/// 0x8cba70: the buffer for columns and wrapped lines. The last column of a text with tabs is copied without its end
/// (0x40e490), so the rest of a longer line that was there before shows behind it.
#[derive(Clone, Debug, Default)]
pub(crate) struct LineBuffer(Vec<u16>);

impl LineBuffer {
    fn put(&mut self, text: &[u16], ends: bool) {
        let n = text.len();
        if self.0.len() <= n {
            self.0.resize(n + 1, 0);
        }
        self.0[..n].copy_from_slice(text);
        if ends {
            self.0[n] = 0;
        }
    }

    fn text(&self) -> Vec<u16> {
        self.0.iter().copied().take_while(|&c| c != 0).collect()
    }
}

/// How a text is written.
struct Pen {
    slot: i32,
    style: u8,
    colour: u32,
    scale: f32,
}

/// Where a text goes in its box.
struct Placing<'a> {
    fonts: &'a Fonts,
    screen: [i32; 2],
    slot: i32,
    scale: f32,
    justify: u8,
    /// JUSTIFY_OFFSET in pixels.
    offset: [f32; 2],
    box_: Edges,
}

impl Placing<'_> {
    /// 0x48eb80: pen position on whole pixels and the fixed point of the scaling. Rotated text (three more forms of the
    /// same rule) is not here: no script and no code ever sets a rotation.
    fn anchor(&self, text: &[u16]) -> ([f32; 2], [f32; 2]) {
        let width = self.fonts.width(self.slot, text, self.screen);
        let height = self.fonts.line_height(self.slot, self.screen);
        let [x0, y0, x1, y1] = self.box_;
        let [ox, oy] = self.offset;
        let (w, h) = (r(x1) - x0, r(y1) - y0);
        let centre = ((w * 0.5 + x0).s(), (h * 0.5 + y0).s());
        let (half_w, half_h) = (r(w.s()) * 0.5, r(h.s()) * 0.5);
        let x = match self.justify {
            0 | 3 | 6 => (r(centre.0) - r(width) * 0.5).s(),
            1 | 4 | 7 => ((r(centre.0) - half_w) + ox).s(),
            2 => (r(((half_w + centre.0) - width - ox).s()) + -2.0).s(),
            5 | 8 => {
                let right = (half_w + centre.0).s();
                (r(((r(right) - width) - ox).s()) + -2.0).s()
            }
            _ => centre.0,
        };
        let y = match self.justify {
            0..=2 => (r(centre.1) - r(height) * 0.5).s(),
            3..=5 => ((r(centre.1) - half_h) + oy).s(),
            6..=8 => {
                let bottom = (half_h + centre.1).s();
                (r(((r(bottom) - height) - oy).s()) + -2.0).s()
            }
            _ => centre.1,
        };
        let at = [Real::int(r(x).to_i32()).s(), Real::int(r(y).to_i32()).s()];
        let fixed = [self.fixed_x(width), self.fixed_y(height)];
        (at, [(r(at[0]) + fixed[0]).s(), (r(at[1]) + fixed[1]).s()])
    }

    fn fixed_x(&self, width: f32) -> f32 {
        match self.justify {
            1 | 4 | 7 => 0.0,
            2 | 5 | 8 => (r(width) * self.scale).s(),
            _ => (r(width) * 0.5 * self.scale).s(),
        }
    }

    fn fixed_y(&self, height: f32) -> f32 {
        match self.justify {
            3..=5 => 0.0,
            6..=8 => (r(height) * self.scale).s(),
            _ => (r(height) * 0.5 * self.scale).s(),
        }
    }
}

impl Handle<'_, '_> {
    /// Tells the renderer the clip in force. Call it before own primitives of a [`Event::Draw`].
    pub fn send_clip(&mut self) {
        let clip = self.ctl.clips.draw;
        if self.ctl.clips.sent != Some(clip) {
            self.ctl.clips.sent = Some(clip);
            let [x0, y0, x1, y1] = clip;
            self.out.push(Layer::Menu, Prim::Clip(Some(Rect { x0, y0, x1, y1 })));
        }
    }

    /// 0x4214e0: a picture stretched over edges in pixels; an edge pair in the wrong order mirrors it.
    pub fn picture(&mut self, t: Texture, edges: Edges, colour: u32) {
        self.picture_with(t, edges, colour, Blend::Alpha);
    }

    /// 0x4214e0, 0x421600 with another way to blend.
    pub fn picture_with(&mut self, t: Texture, [x0, y0, x1, y1]: Edges, colour: u32, blend: Blend) {
        self.send_clip();
        let corner = |x: f32, y: f32, u: f32, v: f32| Corner {
            x: (r(x) + -0.5).s(),
            y: (r(y) + -0.5).s(),
            u,
            v,
        };
        let corners = [
            corner(x0, y0, 0.0, 0.0),
            corner(x1, y0, 1.0, 0.0),
            corner(x1, y1, 1.0, 1.0),
            corner(x0, y1, 0.0, 1.0),
        ];
        let picture = self.tree.assets.textures.info(t).picture.clone();
        self.out.push(
            Layer::Menu,
            Prim::Picture {
                picture,
                corners,
                colour,
                blend,
            },
        );
    }
}
