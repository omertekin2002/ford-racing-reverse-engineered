//! The message box (`ui_msgbx.c`, `ui-front.md` 9): one for the whole game. While it is open its objects hang in the tree
//! of the open screen, behind all others, so everything that walks the tree reaches them too.

use super::Assets;
use super::handle::{Focus, Handle, colours};
use super::tree::{Animation, Callback, Channel, Kind, Look, Object, State, Tree, rgba};
use fr3_api::ui2d::{Argb, Blend};
use fr3_base::{Real, r};
use fr3_career::text::Texts;
use std::collections::HashMap;
use std::sync::Arc;

/// Item number of the left button.
pub const LEFT: i32 = 0x64;
/// Item number of the right button.
pub const RIGHT: i32 = 0x65;
/// Item number of the single button.
pub const SINGLE: i32 = 0x67;

/// What the box offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    /// YES and NO with a question mark; NO has the focus.
    Two,
    /// OK with an exclamation mark.
    One,
    /// None: code closes the box. Enter does nothing, silently.
    None,
}

/// Three buttons, each with its text, its frame and its ring.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Button {
    button: Object,
    text: Object,
    frame: Object,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Parts {
    background: Object,
    contents: Object,
    icon: Object,
    title: Object,
    text: Object,
    /// Two invisible bars that take the colour of the kind of message.
    bars: [Object; 2],
    single: Button,
    left: Button,
    right: Button,
}

/// The box and where it is.
#[derive(Debug, Default)]
pub(crate) struct MessageBox {
    parts: Option<Parts>,
    /// The objects while the box is closed.
    put_away: Tree,
    /// The screen that has them while it is open.
    pub owner: Option<usize>,
    /// 0x591d40: gets the focus back.
    focus_before: Option<Focus>,
    /// Enter on a button goes to the screen.
    notify: bool,
    silent: bool,
    /// 0x591d70: opened by [`Handle::open_waiting_message`].
    waiting: bool,
}

/// A double of the exe's code, stored as f32.
fn f(v: f64) -> f32 {
    Real::new(v).s()
}

const YELLOW: Argb = rgba(255, 249, 135, 255);
const BLACK: Argb = rgba(0, 0, 0, 255);
const ICON: &str = "GRAPHICS\\GAME\\COMMON\\QUESTION.PSD";
const ALERT: &str = "GRAPHICS\\GAME\\COMMON\\EXCLA.PSD";

impl MessageBox {
    /// 0x4b7700: makes the objects.
    pub fn build(&mut self, assets: &Arc<Assets>, texts: &Arc<Texts>, screen: [i32; 2]) {
        let mut t = Tree::new(assets.clone(), texts.clone(), screen);
        let length = f32::from_bits(0x3e2a_aac1);
        let picture = |name: &str| assets.textures.index(name);
        let timed = |t: &mut Tree, o: Object, s: f32| {
            for c in [Channel::Colour, Channel::Position, Channel::Size] {
                t.clock_mut(o, c).length = s;
            }
        };
        // two ends of a colour: this way its clock becomes active
        let fill = |t: &mut Tree, o: Object, c: Argb| {
            t.set_colour_start(o, c);
            t.set_colour_end(o, c);
        };
        let make = |t: &mut Tree, kind: Kind, parent: Option<Object>, id: Option<&str>| {
            let o = t.create(kind, parent);
            t[o].id = id.map(String::from);
            o
        };
        let white = rgba(255, 255, 255, 255);

        let background = make(&mut t, Kind::Graphic, None, Some("MSGBOX_BG"));
        for axis in 0..2 {
            t.move_end(background, axis, 0.0);
            t.move_start(background, axis, 0.0);
            t.grow_end(background, axis, 1.0);
            t.grow_start(background, axis, 1.0);
        }
        fill(&mut t, background, white);
        timed(&mut t, background, length);
        t[background].on_draw = Callback::MessageBox;
        t.set_texture_index(background, picture("GRAPHICS\\GAME\\COMMON\\GRADY.PSD"));

        let contents = make(&mut t, Kind::Area, Some(background), Some("MSGBOX_OBJ_1"));
        t.set_position(contents, 0.0, 0.0);
        t.set_size(contents, 1.0, 1.0);
        t.set_text(contents, "");
        t[contents].clear = true;
        fill(&mut t, contents, white);
        t[contents].wrap = true;
        t[contents].justify_offset = [f(0.05), 0.0];
        t.set_font_colour(contents, white);
        timed(&mut t, contents, length);

        let bar = |t: &mut Tree, id: &str, y: f64, h: f64| {
            let o = make(t, Kind::Graphic, Some(contents), Some(id));
            t.set_position(o, 0.0, f(y));
            t.set_size(o, 1.0, f(h));
            fill(t, o, BLACK);
            t[o].clear = true;
            timed(t, o, length);
            o
        };
        let upper = bar(&mut t, "MSGBOX_OBJ_2", 0.0, 0.85);

        let icon = make(&mut t, Kind::Graphic, Some(contents), Some("MSGBOX_OBJ_3"));
        t.set_position(icon, f(0.432_813), f(0.21));
        t.set_size(icon, f(0.131_25), f(0.175));
        fill(&mut t, icon, YELLOW);
        t.set_texture_index(icon, picture(ICON));

        let title = make(&mut t, Kind::Area, Some(contents), Some("MSGBOX_OBJ_4"));
        t.set_position(title, 0.0, f(0.08));
        t.set_size(title, 1.0, f(0.14));
        fill(&mut t, title, rgba(0, 0, 0, 92));
        t[title].clear = true;
        t[title].drawable = false;
        t.set_text(title, "");
        t.set_font_colour(title, colours::TEXT);
        t.set_font(title, 1);
        timed(&mut t, title, length);

        let text = make(&mut t, Kind::Text, Some(contents), Some("MSGBOX_OBJ_5"));
        t.set_position(text, f(0.05), f(0.3));
        t.set_size(text, f(0.9), f(0.46));
        t[text].clear = true;
        t.set_text(text, "");
        t.set_font_colour(text, colours::TEXT);
        t.set_font(text, 2);
        timed(&mut t, text, length);
        t[text].wrap = true;

        let lower = bar(&mut t, "MSGBOX_OBJ_6", 0.86, 0.14);

        let mut button = |item: i32, w: f32, ring_right: bool| {
            let ring_w = (Real::new(f64::from(0.165f32)) / (Real::from(w) * 4.0)).s();
            let x = (Real::from(0.5) - Real::from(w) * 0.5).s();
            let ring_x = if ring_right { (Real::ONE - ring_w).s() } else { 0.0 };
            let place = |t: &mut Tree, o: Object, x: f32, y: f32| {
                for (axis, v) in [x, y].into_iter().enumerate() {
                    t.move_end(o, axis, v);
                }
                for (axis, v) in [x, y].into_iter().enumerate() {
                    t.move_start(o, axis, v);
                }
            };
            let size = |t: &mut Tree, o: Object, w: f32, h: f32| {
                for (axis, v) in [w, h].into_iter().enumerate() {
                    t.grow_end(o, axis, v);
                }
                for (axis, v) in [w, h].into_iter().enumerate() {
                    t.grow_start(o, axis, v);
                }
            };
            let b = make(&mut t, Kind::Button, Some(contents), Some("MSGBX_BUTTON_OBJECT"));
            t[b].item = item;
            size(&mut t, b, w, f(0.055));
            fill(&mut t, b, rgba(255, 255, 0, 0));
            t.set_look_colour_end(b, Look::Highlighted, rgba(255, 255, 0, 76));
            t.set_look_colour_start(b, Look::Highlighted, rgba(255, 255, 0, 76));
            place(&mut t, b, x, 0.78);
            t.set_texture_index(b, picture("GRAPHICS\\GAME\\COMMON\\BUTTON.PSD"));
            let text = make(&mut t, Kind::Text, Some(b), Some("MSGBX_BUTTON_TEXT"));
            size(&mut t, text, 1.0, 1.0);
            place(&mut t, text, 0.0, 0.0);
            t.set_font_colour(text, colours::TEXT);
            t.set_highlighted_font_colour(text, colours::TEXT);
            t.set_font(text, 2);
            t.set_highlighted_font(text, 2);
            timed(&mut t, text, f(0.4));
            t.set_text(text, "");
            let frame = make(&mut t, Kind::Area, Some(b), None);
            t.set_position(frame, ring_x, 0.0);
            t.set_size(frame, ring_w, 1.0);
            fill(&mut t, frame, BLACK);
            t[frame].clear = true;
            let ring = make(&mut t, Kind::Graphic, Some(frame), Some("BAR_PULSE"));
            size(&mut t, ring, 1.0, 1.0);
            place(&mut t, ring, 0.0, 0.0);
            fill(&mut t, ring, rgba(255, 255, 255, 128));
            t.set_colour_end(ring, rgba(255, 255, 255, 0));
            t.set_texture_index(ring, picture("GRAPHICS\\GAME\\COMMON\\MENU_RNG.PSD"));
            let c = t.clock_mut(ring, Channel::Colour);
            (c.animation, c.length, c.end) = (Animation::Loop, f32::from_bits(0x3e88_8894), Callback::RingBlink);
            let icon = make(&mut t, Kind::Graphic, Some(frame), Some("BAR_ICON"));
            size(&mut t, icon, 1.0, 1.0);
            place(&mut t, icon, 0.0, 0.0);
            fill(&mut t, icon, white);
            t.set_texture(icon, Some(assets.icons.enter));
            Button { button: b, text, frame }
        };
        let third = f32::from_bits(0x3eaa_7efa);
        let left = button(LEFT, third, false);
        let right = button(RIGHT, third, true);
        let single = button(SINGLE, 0.2, false);
        // left and right lead to each other both ways
        t[left.button].links = [Some(right.button), Some(right.button), None, None];
        t[right.button].links = [Some(left.button), Some(left.button), None, None];
        t.set_drawable(background, false);
        self.parts = Some(Parts {
            background,
            contents,
            icon,
            title,
            text,
            bars: [upper, lower],
            single,
            left,
            right,
        });
        self.put_away = t;
    }

    /// Takes the box out of a tree or puts it into one, with its links.
    fn carry(parts: &mut Parts, from: &mut Tree, to: &mut Tree, parent: Option<Object>) {
        let map = from.move_to(parts.background, to, parent);
        let new = |o: &mut Object| *o = map[o];
        for b in [&mut parts.single, &mut parts.left, &mut parts.right] {
            for o in [&mut b.button, &mut b.text, &mut b.frame] {
                new(o);
            }
        }
        let Parts {
            background,
            contents,
            icon,
            title,
            text,
            bars: [upper, lower],
            ..
        } = parts;
        for o in [background, contents, icon, title, text, upper, lower] {
            new(o);
        }
    }

    /// The box is on the screen (0x4b8770).
    pub fn is_open(&self) -> bool {
        self.owner.is_some()
    }

    /// The tree is thrown away or replaced: takes the box back. Its buttons lose the focus.
    pub fn rescue(&mut self, from: &mut Tree) {
        if let Some(mut parts) = self.parts.filter(|_| self.owner.is_some()) {
            for b in [parts.single, parts.left, parts.right] {
                from.set_highlighted(b.button, false);
            }
            Self::carry(&mut parts, from, &mut self.put_away, None);
            self.parts = Some(parts);
            self.owner = None;
        }
    }
}

impl Tree {
    /// Moves an object with everything below it into another tree. Focus links inside are kept.
    fn move_to(&mut self, root: Object, to: &mut Tree, parent: Option<Object>) -> HashMap<Object, Object> {
        let list = self.below(root);
        let mut map = HashMap::new();
        for &o in &list {
            let mut node = self[o].clone();
            let up = if o == root {
                parent
            } else {
                node.parent.map(|p| map[&p])
            };
            node.children = Vec::new();
            node.parent = None;
            let new = to.insert(node, up);
            map.insert(o, new);
        }
        for new in map.values() {
            to[*new].links = to[*new].links.map(|l| l.and_then(|l| map.get(&l).copied()));
        }
        self.delete(root);
        map
    }
}

impl Handle<'_, '_> {
    /// 0x4b8770.
    pub fn message_open(&self) -> bool {
        self.ctl.message.is_open()
    }

    /// 0x4b8020: opens the box over the screen. With `notify` a pressed button gives [`super::Event::Message`] and the
    /// screen closes the box itself ([`super::Screen::close_message`]); without, it only closes.
    pub fn open_message(&mut self, text: &str, buttons: Buttons, notify: bool) {
        let screen = self.ctl.current;
        let m = &mut self.ctl.message;
        let mut p = m.parts.expect("built with the first screen");
        if m.owner.is_none() {
            let root = Some(self.tree.root());
            MessageBox::carry(&mut p, &mut m.put_away, self.tree, root);
        } else {
            self.tree.bring_to_front(p.background);
        }
        m.parts = Some(p);
        m.owner = Some(screen);
        (m.notify, m.silent) = (notify, buttons == Buttons::None);
        let t = &mut *self.tree;
        t.clock_mut(p.background, Channel::Position).end = Callback::MessageBox;
        t.restart(p.background);
        t.set_drawable(p.background, true);
        t.set_drawable(p.contents, false);
        let two = buttons == Buttons::Two;
        let (title, icon) = if two { (0x1ab, ICON) } else { (0x1ac, ALERT) };
        let title = t.texts.get(title).to_owned();
        t.set_text(p.title, title);
        let icon = t.assets.textures.index(icon);
        t.set_texture_index(p.icon, icon);
        for o in p.bars {
            t.set_colour_start(o, BLACK);
            t.set_colour_end(o, BLACK);
        }
        t.set_text(p.text, text);
        let w = t.size_fraction(p.left.button, 0);
        for b in [p.left, p.right, p.single] {
            t[b.button].on_activate = Callback::MessageBox;
        }
        let word = |t: &Tree, id| t.texts.get(id).to_owned();
        if two {
            let (yes, no) = (word(t, 0x2cf), word(t, 0x2b6));
            t.set_text(p.left.text, yes);
            t.set_text(p.right.text, no);
            t.set_x(p.left.button, (Real::from(0.5) - w).s());
            t.set_x(p.right.button, 0.5);
        } else {
            let ok = word(t, 0x2b9);
            t.set_text(p.single.text, ok);
        }
        t.set_drawable(p.left.button, two);
        t.set_drawable(p.right.button, two);
        t.set_drawable(p.single.button, !two);
        self.ctl.message.focus_before = self.ctl.focus;
        if let Some(o) = self.focus() {
            self.tree.release(o);
        }
        self.move_focus(Some(if two { p.right.button } else { p.single.button }));
        let t = &mut *self.tree;
        for o in [p.background, p.contents, p.title, p.text] {
            t.restart(o);
        }
        for o in [p.text, p.background, p.title, p.left.button, p.right.button, p.contents] {
            t.clock_mut(o, Channel::Colour).active = true;
        }
        if buttons == Buttons::None {
            t.set_drawable(p.single.button, false);
        }
    }

    /// 0x4b8860: a box without buttons while the network is busy. Its picture comes in red, with the loading bar in front.
    pub fn open_waiting_message(&mut self, text: &str) {
        self.open_message(text, Buttons::None, false);
        self.ctl.message.waiting = true;
        if let Some(p) = self.ctl.message.parts {
            self.message_look(
                p.icon,
                Callback::LoadingBar,
                rgba(255, 0, 0, 255),
                Animation::from_number(2),
            );
            self.tree.set_length(p.icon, f32::from_bits(0x3e2a_aac1));
            self.tree.restart(p.icon);
        }
    }

    /// 0x4b88f0: the picture of such a box becomes that of any other.
    fn end_waiting(&mut self) {
        if std::mem::take(&mut self.ctl.message.waiting)
            && let Some(p) = self.ctl.message.parts
        {
            self.message_look(
                p.icon,
                Callback::None,
                rgba(255, 255, 255, 255),
                Animation::from_number(0),
            );
            self.tree.restart(p.icon);
        }
    }

    fn message_look(&mut self, o: Object, on_draw: Callback, from: Argb, way: Animation) {
        self.tree[o].on_draw = on_draw;
        self.tree.set_colour_start(o, from);
        self.tree.clock_mut(o, Channel::Colour).animation = way;
    }

    /// 0x4cd400: six pictures that fill one after the other. Their clock goes by drawn frames, not by time.
    pub fn loading_bar(&mut self) {
        const TOP: f32 = f32::from_bits(0x3f0f_078e);
        const HEIGHT_BELOW: f32 = f32::from_bits(0x3f0f_078e);
        let [full, growing] = ["_LOADBR2", "_LOADBAR"].map(|n| self.texture(&format!("GRAPHICS\\LOADING\\{n}.PSD")));
        let screen = self.tree.screen;
        let Some(size) = self.tree.assets.textures.natural_size(full, screen) else {
            return;
        };
        let [w, h] = [0, 1].map(|a| Real::int(size[a]) / Real::int(screen[a]));
        let w = w.s();
        let mut x = ((Real::ONE - r(w) * 6.0f32) * 0.5f32).s();
        let bottom = (h + HEIGHT_BELOW).s();
        let [width, height] = screen.map(Real::int);
        for i in 0..6 {
            let time = (r(self.ctl.loading) - Real::int(i) * 0.05f32).s().max(0.0);
            let part = (r(time) * f32::from_bits(0x400e_38e4)).s().min(1.0);
            let left = 255 - (r(part) * 255.0f32).to_i32();
            let next = (r(x) + w).s();
            let edges = [
                (width * x).s(),
                (height * TOP).s(),
                (width * next).s(),
                (height * bottom).s(),
            ];
            if left > 100 {
                self.picture_with(growing, edges, rgba(128, 10, 0, 255), Blend::Above(left as u8));
            } else {
                self.picture(full, edges, rgba(128, 10, 0, (left * 2) as u8));
            }
            x = next;
        }
        self.ctl.loading = (r(self.ctl.loading) + f32::from_bits(0x3c88_8889)).s();
        if self.ctl.loading > 0.75 {
            self.ctl.loading = -0.05;
        }
    }

    /// 0x4b8680: other words than YES and NO.
    pub fn message_buttons(&mut self, left: &str, right: &str) {
        if let Some(p) = self.ctl.message.parts.filter(|_| self.message_open()) {
            self.tree.set_text(p.left.text, left);
            self.tree.set_text(p.right.text, right);
        }
    }

    /// 0x4b86b0: another title. No box ever shows its title.
    pub fn message_title(&mut self, title: &str) {
        if let Some(p) = self.ctl.message.parts.filter(|_| self.message_open()) {
            self.tree.set_text(p.title, title);
        }
    }

    /// The first half of 0x4b84c0: the box is hidden and the focus goes back, without its callback; returns the object that has it now.
    pub(super) fn leave_message(&mut self) -> Option<Object> {
        let p = self.ctl.message.parts.filter(|_| self.message_open())?;
        self.end_waiting();
        self.tree.set_drawable(p.background, false);
        let Some(f) = self.ctl.message.focus_before.take() else {
            // the original leaves the focus on the button of the closed box
            self.move_focus(None);
            return None;
        };
        if f.screen == self.ctl.current && self.tree.exists(f.object) {
            self.move_focus(Some(f.object));
            Some(f.object)
        } else {
            self.move_focus(None);
            self.ctl.focus = Some(f);
            None
        }
    }

    /// The second half: the box leaves the page. Until then it hears of the changes that the callback makes to its brothers.
    pub(super) fn put_message_away(&mut self) {
        let Some(mut p) = self.ctl.message.parts.filter(|_| self.message_open()) else {
            return;
        };
        for b in [p.single, p.left, p.right] {
            self.tree.set_state(b.button, State::Normal);
        }
        let m = &mut self.ctl.message;
        MessageBox::carry(&mut p, self.tree, &mut m.put_away, None);
        m.parts = Some(p);
        m.owner = None;
    }

    /// 0x4b87c0: the box is there; now its contents show.
    pub(super) fn message_box_shown(&mut self) {
        if let Some(p) = self.ctl.message.parts {
            self.tree.clock_mut(p.background, Channel::Position).end = Callback::None;
            self.tree.set_drawable(p.contents, true);
        }
    }

    /// 0x4b89d0: the ring is on the button with the focus.
    pub(super) fn message_box_pass(&mut self) {
        if let Some(p) = self.ctl.message.parts {
            for b in [p.single, p.left, p.right] {
                let on = self.tree[b.button].highlighted;
                self.tree.set_highlighted(b.text, on);
                self.tree.set_drawable(b.frame, on);
            }
        }
    }

    /// What Enter on a button of the box does: `Some(item)` for the screen, `None` when the box should only close.
    pub(crate) fn message_pressed(&mut self, o: Object) -> MessagePress {
        let m = &self.ctl.message;
        if m.silent {
            self.ctl.accept_sound = None;
            MessagePress::Nothing
        } else if m.notify {
            MessagePress::Tell(self.tree[o].item)
        } else {
            MessagePress::Close
        }
    }
}

/// See [`Handle::message_pressed`].
pub(crate) enum MessagePress {
    Nothing,
    Close,
    Tell(i32),
}
