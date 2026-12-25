//! The objects of a screen and their properties (`ui-engine.md` 2). Each setter and getter names the original's function
//! table slot (`8c....`), which the listings of the screens' code use.

use super::Assets;
use super::textures::Texture;
use fr3_api::ui2d::Argb;
use fr3_base::{Real, r};
use fr3_career::text::Texts;
use std::sync::Arc;

/// An object of a screen: index into its [`Tree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Object(pub u32);

/// What an object is (handle +0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Kind {
    Area = 1,
    /// Groups others. It has no picture, colour or text.
    Basic = 2,
    Button = 3,
    Graphic = 4,
    Text = 5,
    Screen = 6,
    ListBox = 7,
}

/// The four independent clocks of an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Channel {
    /// Not shown; a timer for screens.
    Value = 0,
    /// Fill, tint and text colour.
    Colour = 1,
    /// Position and font scale.
    Position = 2,
    /// Size.
    Size = 3,
}

impl Channel {
    /// In the original's order.
    pub const ALL: [Self; 4] = [Self::Value, Self::Colour, Self::Position, Self::Size];
}

/// How a clock runs (`ui-engine.md` 5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Animation {
    /// Start to end, stays there.
    #[default]
    Forward = 0,
    /// End to start.
    Backward = 1,
    /// Again and again.
    Loop = 2,
    /// To the end, then [`Animation::Pong`].
    PingPong = 3,
    /// Back to the start, then [`Animation::PingPong`].
    Pong = 4,
}

impl Animation {
    /// From the number of the tag ANIMATION_TYPE.
    pub fn from_number(n: i32) -> Self {
        match n {
            1 => Self::Backward,
            2 => Self::Loop,
            3 => Self::PingPong,
            4 => Self::Pong,
            _ => Self::Forward,
        }
    }
}

/// One clock (+a8, +ac, +bc, +cc, +dc, +ec, one entry per channel).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    /// The property moves. Otherwise it stays at its start or end.
    pub active: bool,
    /// How it runs.
    pub animation: Animation,
    /// 0..=1.
    pub t: f32,
    /// Seconds since the start.
    pub elapsed: f32,
    /// Seconds before it moves.
    pub offset: f32,
    /// Seconds from start to end.
    pub length: f32,
    /// Runs at the end.
    pub end: Callback,
}

/// Position and size of one look (normal, highlighted, pressed): axis 0 is x and width, 1 is y and height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Geometry {
    /// Pixels, as of the last [`Tree::update`]: +0, +4.
    pub position: [f32; 2],
    /// Pixels: +8, +c.
    pub size: [f32; 2],
    /// Fraction of the parent: +10, +18.
    pub position_end: [f32; 2],
    /// +14, +1c.
    pub position_start: [f32; 2],
    /// +20, +24.
    pub size_end: [f32; 2],
    /// +28, +2c.
    pub size_start: [f32; 2],
}

/// The look of an object. Colours, fonts, pictures and geometry exist once per look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum State {
    /// Neither.
    #[default]
    Normal = 0,
    /// Enter was pressed on it. The handler puts it back.
    Pressed = 1,
    /// Set by the engine while it fills a focused object.
    Highlighted = 2,
}

/// Index of a look in the arrays of a [`Node`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Look {
    Normal = 0,
    Highlighted = 1,
    Pressed = 2,
}

/// End and start of a value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Range<T> {
    /// Value at t = 1.
    pub end: T,
    /// Value at t = 0.
    pub start: T,
}

/// The same at both ends.
fn both<T: Copy>(v: T) -> Range<T> {
    Range { end: v, start: v }
}

/// Code attached to an object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Callback {
    /// None.
    #[default]
    None,
    /// The screen's handler gets an [`super::Event`].
    Screen,
    /// 0x4a3b50: selection ring, white with alpha 128 and 0 in turn.
    RingBlink,
    /// 0x4a3a40: the accepted item, two colours in turn.
    AcceptBlink,
    /// 0x4a3bb0: the title is off the screen.
    TitleGone,
    /// 0x4a3ce0: end of the exit animation.
    ExitDone,
    /// 0x4a7980: caret of a text box.
    Caret,
    /// 0x4a6c20: picture of a [`super::View3d`].
    View3d,
    /// 0x48d0a0: row of a list; the list's own callback runs.
    ListRow,
    /// The message box.
    MessageBox,
    /// 0x4b89c0: the message box waits for the network, [`super::Handle::loading_bar`].
    LoadingBar,
}

/// When the callback of a screen runs (+a4 bits 12..15).
pub const MODE_SHOW_AND_HIDE: u8 = 3;
/// See [`MODE_SHOW_AND_HIDE`].
pub const MODE_SHOW: u8 = 4;
/// See [`MODE_SHOW_AND_HIDE`].
pub const MODE_HIDE: u8 = 5;

/// All properties of an object. Most code uses the methods of [`Tree`].
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Type.
    pub kind: Kind,
    /// OBJECT_ID: +b8.
    pub id: Option<String>,
    /// +94.
    pub parent: Option<Object>,
    /// In drawing order: +98, +9c.
    pub children: Vec<Object>,
    /// By [`Look`]: +0, +30, +60.
    pub looks: [Geometry; 3],
    /// By [`Channel`].
    pub clocks: [Clock; 4],
    /// Focus movement skips it: +a4 bit 0.
    pub disabled: bool,
    /// Has the focus: bit 1.
    pub highlighted: bool,
    /// Geometry in fractions of the parent: bit 2.
    pub relative: bool,
    /// Bits 3, 4.
    pub state: State,
    /// Bit 5.
    pub drawable: bool,
    /// No background: bit 6.
    pub clear: bool,
    /// Bits 8..11.
    pub event_mode: u8,
    /// Bits 12..15.
    pub activate_mode: u8,
    /// ITEM_NUMBER: +b0.
    pub item: i32,
    /// Free for the screen: +b4.
    pub user: i32,
    /// Enter, or show and hide of a SCREEN: +fc.
    pub on_activate: Callback,
    /// After it was drawn, before its children: +100.
    pub on_draw: Callback,
    /// Focus and directions: +104.
    pub on_event: Callback,
    /// +11c: a number of the screen that runs with the value clock.
    pub value: Range<f32>,
    /// Fractions of the size: +124.
    pub texture_offset: [f32; 2],
    /// JUSTIFY_OFFSET: +12c.
    pub justify_offset: [f32; 2],
    /// Tab stop, fraction of the width: +134.
    pub tab_stop: f32,
    /// Size from the picture: +13c bit 1.
    pub autosize: bool,
    /// Bit 2.
    pub stretch: bool,
    /// Bits 3, 4: left-right, top-bottom.
    pub flip: [bool; 2],
    /// The fill is a picture: bits 5..7.
    pub textured: bool,
    /// Bits 8..10.
    pub font_style: u8,
    /// TEXT_JUSTIFY: bits 11..14.
    pub justify: u8,
    /// Bit 15.
    pub wrap: bool,
    /// By [`Look`]: +142, +141, +140.
    pub fonts: [i8; 3],
    /// By [`Look`]: +144, +14c, +154.
    pub font_scales: [Range<f32>; 3],
    /// +15c.
    pub text: Option<String>,
    /// +160. Goes before `text` when it is above 0.
    pub text_id: i32,
    /// By [`Look`]: +164, +16c, +168. Before `texture_index`.
    pub textures: [Option<Texture>; 3],
    /// TEXTURE_ENUM: +170.
    pub texture_index: i32,
    /// By [`Look`]: +174, +17c, +184.
    pub colours: [Range<Argb>; 3],
    /// By [`Look`]: +18c, +194, +19c.
    pub font_colours: [Range<Argb>; 3],
    /// Focus links left, right, up, down of a button: +1a4.
    pub links: [Option<Object>; 4],
    /// Space between the rows of a list, pixels: +1a4 of a LIST_BOX.
    pub row_gap: f32,
}

/// Colour from its parts.
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Argb {
    u32::from_be_bytes([a, r, g, b])
}

const WHITE: Argb = 0xffff_ffff;

impl Node {
    /// A copy of the type's template (0x47c960, 0x47d3c0). The present size of a template is the window.
    pub fn new(kind: Kind, screen: [i32; 2]) -> Self {
        let look = Geometry {
            size: screen.map(|v| v as f32),
            size_end: [1.0; 2],
            size_start: [1.0; 2],
            ..Geometry::default()
        };
        let clock = |length| Clock {
            length,
            ..Clock::default()
        };
        let has_text = matches!(kind, Kind::Area | Kind::Button | Kind::ListBox | Kind::Text);
        let (white, clear) = (both(WHITE), both(0));
        Self {
            kind,
            id: None,
            parent: None,
            children: Vec::new(),
            looks: [look; 3],
            clocks: [clock(0.0), clock(1.0), clock(1.0), clock(1.0)],
            disabled: false,
            highlighted: false,
            relative: true,
            state: State::Normal,
            drawable: true,
            clear: false,
            event_mode: 3,
            activate_mode: if kind == Kind::Screen { MODE_SHOW } else { 1 },
            item: if kind == Kind::Graphic { 0 } else { -1 },
            user: 0,
            on_activate: Callback::None,
            on_draw: Callback::None,
            on_event: Callback::None,
            value: both(0.0),
            texture_offset: [0.0; 2],
            justify_offset: [0.0; 2],
            tab_stop: if has_text { f32::from_bits(0x3dcc_cccc) } else { 0.0 },
            autosize: false,
            stretch: !matches!(kind, Kind::Text | Kind::Basic),
            flip: [false; 2],
            textured: false,
            font_style: 0,
            justify: 0,
            wrap: false,
            fonts: [0; 3],
            font_scales: [both(if has_text { 1.0 } else { 0.0 }); 3],
            text: None,
            text_id: 0,
            textures: [None; 3],
            texture_index: 0,
            colours: match kind {
                Kind::Area | Kind::Button | Kind::ListBox => [white, white, clear],
                Kind::Graphic | Kind::Screen => [white, clear, clear],
                Kind::Basic | Kind::Text => [clear; 3],
            },
            font_colours: [if has_text { white } else { clear }; 3],
            links: [None; 4],
            row_gap: 0.0,
        }
    }

    fn look(&self) -> Look {
        match self.state {
            State::Pressed => Look::Pressed,
            State::Highlighted => Look::Highlighted,
            State::Normal if self.highlighted => Look::Highlighted,
            State::Normal => Look::Normal,
        }
    }

    /// 0x488ef0, 0x489ec0: present geometry of the look that the state chooses, for the objects below.
    pub fn shown(&self) -> &Geometry {
        &self.looks[self.look() as usize]
    }

    /// 0x485990: the box that is drawn. Here the focus goes before a pressed state.
    pub fn drawn_box(&self) -> &Geometry {
        let look = if self.highlighted {
            Look::Highlighted
        } else {
            self.look()
        };
        &self.looks[look as usize]
    }

    /// 0x482310: how far a clock is.
    fn progress(&self, c: Channel) -> f32 {
        let c = &self.clocks[c as usize];
        if r(c.length) <= 0.0 {
            return 0.0;
        }
        let t = ((r(c.elapsed) - c.offset) / c.length).s();
        // the upper limit is compared as a whole number
        if t < 0.0 { 0.0 } else { t.min(1.0) }
    }

    /// Value of a moving property.
    fn between(range: Range<f32>, t: f32) -> f32 {
        ((r(range.end) - range.start) * t + range.start).s()
    }

    /// 0x482f10, 0x484470: colour between start and end, each part cut to a whole number.
    fn blend(range: Range<Argb>, t: f32) -> Argb {
        let (end, start) = (range.end.to_le_bytes(), range.start.to_le_bytes());
        u32::from_le_bytes(std::array::from_fn(|i| {
            let step = (Real::int(i32::from(end[i]) - i32::from(start[i])) * t).to_i32();
            start[i].wrapping_add(step as u8)
        }))
    }

    /// Present fill colour or tint of a look (`8c9e90`, `8c9f10`).
    pub fn colour(&self, look: Look) -> Argb {
        if !matches!(self.kind, Kind::Basic | Kind::Text) {
            let clock = &self.clocks[Channel::Colour as usize];
            let rest = match clock.animation {
                Animation::Backward | Animation::Pong => 0.0,
                _ => 1.0,
            };
            Self::blend(self.colours[look as usize], if clock.active { clock.t } else { rest })
        } else {
            0
        }
    }

    /// Present text colour of the shown look (0x48e720). The pressed one does not move.
    pub fn font_colour(&self) -> Argb {
        let look = self.look_of_text();
        if look == Look::Pressed {
            return self.font_colours[2].start;
        }
        let t = if look == Look::Highlighted {
            self.progress(Channel::Colour)
        } else {
            self.clocks[Channel::Colour as usize].t
        };
        Self::blend(self.font_colours[look as usize], t)
    }

    /// The text looks at `highlighted` and at state 1 only.
    fn look_of_text(&self) -> Look {
        if self.state == State::Pressed {
            Look::Pressed
        } else if self.highlighted {
            Look::Highlighted
        } else {
            Look::Normal
        }
    }

    /// Font slot of the shown look (0x48e720).
    pub fn font(&self) -> i32 {
        i32::from(self.fonts[self.look_of_text() as usize])
    }

    /// Present scale of the text (0x48e7b0): runs with the position clock.
    pub fn font_scale(&self) -> f32 {
        let range = self.font_scales[self.look_of_text() as usize];
        let clock = &self.clocks[Channel::Position as usize];
        if clock.active {
            Self::between(range, clock.t)
        } else {
            range.start
        }
    }
}

/// The object tree of a `.UI` file with its state. The first object is the SCREEN.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    nodes: Vec<Option<Node>>,
    /// Pictures, fonts.
    pub assets: Arc<Assets>,
    /// Text of the language.
    pub texts: Arc<Texts>,
    /// Width and height of the window.
    pub screen: [i32; 2],
}

impl std::ops::Index<Object> for Tree {
    type Output = Node;
    fn index(&self, o: Object) -> &Node {
        self.nodes[o.0 as usize].as_ref().expect("the object exists")
    }
}

impl std::ops::IndexMut<Object> for Tree {
    fn index_mut(&mut self, o: Object) -> &mut Node {
        self.nodes[o.0 as usize].as_mut().expect("the object exists")
    }
}

/// Construction and links.
impl Tree {
    /// Without objects.
    pub fn new(assets: Arc<Assets>, texts: Arc<Texts>, screen: [i32; 2]) -> Self {
        Self {
            nodes: Vec::new(),
            assets,
            texts,
            screen,
        }
    }

    /// The SCREEN.
    pub fn root(&self) -> Object {
        Object(0)
    }

    /// Whether the object was not deleted.
    pub fn exists(&self, o: Object) -> bool {
        self.nodes.get(o.0 as usize).is_some_and(Option::is_some)
    }

    /// 0x480e50: a new object with the type's defaults, last child of `parent`.
    pub fn create(&mut self, kind: Kind, parent: Option<Object>) -> Object {
        self.insert(Node::new(kind, self.screen), parent)
    }

    pub(super) fn insert(&mut self, node: Node, parent: Option<Object>) -> Object {
        let free = self.nodes.iter().position(Option::is_none);
        let i = free.unwrap_or_else(|| {
            self.nodes.push(None);
            self.nodes.len() - 1
        });
        self.nodes[i] = Some(node);
        let o = Object(i as u32);
        if parent.is_some() {
            self.attach(o, parent);
        }
        o
    }

    /// `8ca1d0`: moves an object behind the children of `parent`, or takes it out of the tree.
    pub fn attach(&mut self, o: Object, parent: Option<Object>) {
        if let Some(old) = self[o].parent.take() {
            self[old].children.retain(|&c| c != o);
        }
        if let Some(p) = parent {
            self[o].parent = parent;
            self[p].children.push(o);
        }
    }

    /// 0x485c60: moves an object before one of its brothers, or to the first place.
    pub fn move_before(&mut self, o: Object, brother: Option<Object>) {
        if let Some(p) = self[o].parent {
            let list = &mut self[p].children;
            list.retain(|&c| c != o);
            let at = brother.and_then(|b| list.iter().position(|&c| c == b)).unwrap_or(0);
            list.insert(at, o);
        }
    }

    /// 0x4a3410: draws an object last among its brothers.
    pub fn bring_to_front(&mut self, o: Object) {
        let parent = self[o].parent;
        self.attach(o, parent);
    }

    /// 0x480eb0: deletes an object with everything below it.
    pub fn delete(&mut self, o: Object) {
        self.attach(o, None);
        for c in std::mem::take(&mut self[o].children) {
            self.delete(c);
        }
        self.nodes[o.0 as usize] = None;
    }

    /// 0x47d960: copies an object of any tree with its children.
    pub fn copy_from(&mut self, from: Option<&Tree>, o: Object, parent: Option<Object>) -> Object {
        let mut node = from.unwrap_or(self)[o].clone();
        let children = std::mem::take(&mut node.children);
        node.parent = None;
        node.links = [None; 4];
        let new = self.insert(node, parent);
        for c in children {
            self.copy_from(from, c, Some(new));
        }
        new
    }

    /// `8ca110`.
    pub fn parent(&self, o: Object) -> Option<Object> {
        self[o].parent
    }

    /// `8ca270`: first child.
    pub fn child(&self, o: Object) -> Option<Object> {
        self[o].children.first().copied()
    }

    /// `8ca0d0`: next brother.
    pub fn next(&self, o: Object) -> Option<Object> {
        let list = &self[self[o].parent?].children;
        let i = list.iter().position(|&c| c == o)?;
        list.get(i + 1).copied()
    }

    /// Looks an object up by OBJECT_ID, depth first (0x47d780). The spelling must be exact.
    pub fn find(&self, id: &str) -> Option<Object> {
        self.exists(self.root()).then(|| self.find_from(self.root(), id))?
    }

    /// 0x47d780 for a part of the tree: the object, everything below it, **then its later brothers**.
    pub fn find_from(&self, start: Object, id: &str) -> Option<Object> {
        let mut next = Some(start);
        while let Some(o) = next {
            if self[o].id.as_deref() == Some(id) {
                return Some(o);
            }
            if let Some(found) = self.child(o).and_then(|c| self.find_from(c, id)) {
                return Some(found);
            }
            next = self.next(o);
        }
        None
    }

    /// Like [`Tree::find`] for an object that the file certainly has.
    ///
    /// # Panics
    /// When it does not; the original reads through a null pointer there.
    #[track_caller]
    pub fn get(&self, id: &str) -> Object {
        self.find(id).unwrap_or_else(|| panic!("no object {id}"))
    }

    /// The object, its descendants and its later brothers, parents before children.
    pub(super) fn with_brothers(&self, start: Object) -> Vec<Object> {
        let mut out = Vec::new();
        let mut next = Some(start);
        while let Some(o) = next {
            self.collect(o, &mut out);
            next = self.next(o);
        }
        out
    }

    /// The object and its descendants, parents before children.
    pub fn below(&self, o: Object) -> Vec<Object> {
        let mut out = Vec::new();
        self.collect(o, &mut out);
        out
    }

    fn collect(&self, o: Object, out: &mut Vec<Object>) {
        out.push(o);
        for &c in &self[o].children {
            self.collect(c, out);
        }
    }

    /// All objects.
    pub fn objects(&self) -> impl Iterator<Item = Object> + '_ {
        let live = self.nodes.iter().enumerate().filter(|n| n.1.is_some());
        live.map(|n| Object(n.0 as u32))
    }
}

/// Present geometry.
impl Tree {
    /// 0x487330, 0x487b90, 0x488390 and their y versions: present position of a look.
    fn position_of(&self, o: Object, look: Look, axis: usize) -> Real {
        let n = &self[o];
        // the highlighted position counts from the parent's highlighted one, whatever its state
        let origin = match n.parent {
            Some(p) if look == Look::Highlighted => self.position_of(p, look, axis).s(),
            Some(p) => self[p].shown().position[axis],
            None => 0.0,
        };
        let g = &n.looks[look as usize];
        let clock = &n.clocks[Channel::Position as usize];
        let mut v = g.position_start[axis];
        if clock.active {
            let end = g.position_end[axis];
            v = Node::between(Range { end, start: v }, clock.t);
        }
        if n.relative {
            v = (self.extent(n.parent, axis) * v).s();
        }
        r(v) + origin
    }

    /// Size of the parent, or of the window.
    fn extent(&self, parent: Option<Object>, axis: usize) -> Real {
        match parent {
            Some(p) => r(self[p].shown().size[axis]),
            None => Real::int(self.screen[axis]),
        }
    }

    /// 0x489020, 0x489480, 0x489850: present size of a look.
    fn size_of(&self, o: Object, look: Look, axis: usize) -> f32 {
        let n = &self[o];
        let g = &n.looks[look as usize];
        let clock = &n.clocks[Channel::Size as usize];
        let (end, start) = (g.size_end[axis], g.size_start[axis]);
        let mut v = if clock.active {
            Node::between(Range { end, start }, clock.t)
        } else if look == Look::Normal && clock.animation == Animation::Backward {
            start
        } else {
            end
        };
        if n.relative {
            v = (self.extent(n.parent, axis) * v).s();
        }
        v
    }

    /// 0x489020, 0x489100: size in pixels, measured now.
    pub(super) fn present_size(&self, o: Object, axis: usize) -> f32 {
        self.size_of(o, Look::Normal, axis)
    }

    /// 0x482310: how far a clock is now.
    pub(super) fn progress_of(&self, o: Object, c: Channel) -> f32 {
        self[o].progress(c)
    }

    /// 0x484d70: progress of the clocks and present geometry of one object. The parent must be up to date.
    pub fn update(&mut self, o: Object) {
        for c in Channel::ALL {
            self[o].clocks[c as usize].t = self[o].progress(c);
        }
        // in this order: the position first, both axes, then the size
        for look in [Look::Normal, Look::Highlighted, Look::Pressed] {
            for axis in 0..2 {
                let v = self.position_of(o, look, axis).s();
                self[o].looks[look as usize].position[axis] = v;
            }
            for axis in 0..2 {
                let v = self.size_of(o, look, axis);
                self[o].looks[look as usize].size[axis] = v;
            }
        }
    }

    /// 0x484e30: updates what is below an object, then its later brothers, at last itself. The children therefore still
    /// see the old geometry of their parent until the next pass.
    pub(super) fn update_after_change(&mut self, o: Object) {
        if let Some(c) = self.child(o) {
            self.update_after_change(c);
        }
        if let Some(b) = self.next(o) {
            self.update_after_change(b);
        }
        self.update(o);
    }

    /// Present x and y in pixels (`8cb950`, `8cb930`).
    pub fn position(&self, o: Object) -> [f32; 2] {
        self[o].looks[0].position
    }

    /// Present width and height in pixels (`8c9070`, `8c9090`).
    pub fn size(&self, o: Object) -> [f32; 2] {
        self[o].looks[0].size
    }
}

/// The normal look's geometry in fractions of the parent. Setters change all three looks unless they say otherwise.
impl Tree {
    /// How the plain setters (`8cb910` ...) refresh the present value before everything else.
    fn preset(&mut self, o: Object, v: f32, axis: usize, size: bool) {
        self[o].relative = true;
        let v = (self.extent(self[o].parent, axis) * v).s();
        let look = &mut self[o].looks[0];
        (if size { &mut look.size } else { &mut look.position })[axis] = v;
        self.update_after_change(o);
    }

    fn set_position_axis(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            (g.position_end[axis], g.position_start[axis]) = (v, v);
        }
        self.preset(o, v, axis, false);
    }

    /// `8cb910`: end and start.
    pub fn set_x(&mut self, o: Object, x: f32) {
        self.set_position_axis(o, 0, x);
    }

    /// `8cb670`: end and start.
    pub fn set_y(&mut self, o: Object, y: f32) {
        self.set_position_axis(o, 1, y);
    }

    /// Both axes, attribute 0x81.
    pub fn set_position(&mut self, o: Object, x: f32, y: f32) {
        self.set_x(o, x);
        self.set_y(o, y);
    }

    fn set_position_end_axis(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            g.position_end[axis] = v;
        }
        self.preset(o, v, axis, false);
    }

    /// `8cb6d0`: the clock is not activated.
    pub fn set_x_end(&mut self, o: Object, x: f32) {
        self.set_position_end_axis(o, 0, x);
    }

    /// `8cb6f0`.
    pub fn set_y_end(&mut self, o: Object, y: f32) {
        self.set_position_end_axis(o, 1, y);
    }

    fn set_position_start_axis(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            g.position_start[axis] = v;
        }
        self.preset(o, v, axis, false);
    }

    /// `8cb4f0`.
    pub fn set_x_start(&mut self, o: Object, x: f32) {
        self.set_position_start_axis(o, 0, x);
    }

    /// `8cb510`.
    pub fn set_y_start(&mut self, o: Object, y: f32) {
        self.set_position_start_axis(o, 1, y);
    }

    /// `8cb790`, `8cb750`: end, and the position clock is active.
    pub fn move_end(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            g.position_end[axis] = v;
        }
        self[o].clocks[Channel::Position as usize].active = true;
        self.update_after_change(o);
    }

    /// `8cb830`, `8cb810`: start, and the position clock is active.
    pub fn move_start(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            g.position_start[axis] = v;
            g.position[axis] = v;
        }
        self[o].clocks[Channel::Position as usize].active = true;
        self.update_after_change(o);
    }

    /// `8cb8f0`, `8cb8d0`: end and start; the object keeps the kind of its geometry.
    pub fn place(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            (g.position_end[axis], g.position_start[axis], g.position[axis]) = (v, v, v);
        }
        self.update_after_change(o);
    }

    fn set_size_axis(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            (g.size_end[axis], g.size_start[axis]) = (v, v);
        }
        self.preset(o, v, axis, true);
    }

    /// `8c8f10`: end and start.
    pub fn set_width(&mut self, o: Object, w: f32) {
        self.set_size_axis(o, 0, w);
    }

    /// `8c8ed0`: end and start.
    pub fn set_height(&mut self, o: Object, h: f32) {
        self.set_size_axis(o, 1, h);
    }

    /// Both axes, attribute 0x84.
    pub fn set_size(&mut self, o: Object, w: f32, h: f32) {
        self.set_width(o, w);
        self.set_height(o, h);
    }

    /// `8c90d0`, `8c90f0`: end and start without touching anything else.
    pub fn resize(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            (g.size_end[axis], g.size_start[axis], g.size[axis]) = (v, v, v);
        }
        self.update_after_change(o);
    }

    /// `8c9050`, `8c8d50`: end, and the size clock is active.
    pub fn grow_end(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            g.size_end[axis] = v;
        }
        self[o].clocks[Channel::Size as usize].active = true;
        self.update_after_change(o);
    }

    /// `8c8ef0`, `8c8db0`: start, and the size clock is active.
    pub fn grow_start(&mut self, o: Object, axis: usize, v: f32) {
        for g in &mut self[o].looks {
            g.size_start[axis] = v;
            g.size[axis] = v;
        }
        self[o].clocks[Channel::Size as usize].active = true;
        self.update_after_change(o);
    }

    /// `8cb7b0` (axis 0), `8cb770` (1): where the object ends.
    pub fn position_end(&self, o: Object, axis: usize) -> f32 {
        self[o].looks[0].position_end[axis]
    }

    /// `8cb530`, `8cb550`: the same as a fraction of the window or the parent.
    pub fn end_fraction(&self, o: Object, axis: usize) -> f32 {
        self.fraction(o, axis, self[o].looks[0].position_end[axis])
    }

    /// `8cb730`, `8cb450` (also `8cb590`, `8cb5b0`): the start as a fraction.
    pub fn start_fraction(&self, o: Object, axis: usize) -> f32 {
        self.fraction(o, axis, self[o].looks[0].position_start[axis])
    }

    /// `8cb7f0`, `8cb7d0`: where the object starts.
    pub fn position_start(&self, o: Object, axis: usize) -> f32 {
        self[o].looks[0].position_start[axis]
    }

    fn fraction(&self, o: Object, axis: usize, v: f32) -> f32 {
        if self[o].relative {
            v
        } else {
            (r(v) / self.extent(self[o].parent, axis)).s()
        }
    }

    /// `8c90b0` (axis 0), `8c8eb0` (1): size at the end.
    pub fn size_end(&self, o: Object, axis: usize) -> f32 {
        self[o].looks[0].size_end[axis]
    }

    /// The highlighted look's box: `8cb110`, `8cb1d0`, `8cb3f0`, `8cb3d0` (position), then `8c8c50`, `8c8f50`, `8c8c10`,
    /// `8c8f90` (size). Each setter refreshes everything below and behind the object, which sees the new geometry
    /// from the second time on.
    pub(super) fn set_highlighted_box(&mut self, o: Object, at: [f32; 2], size: [f32; 2]) {
        const LOOK: usize = Look::Highlighted as usize;
        for (axis, v) in at.into_iter().enumerate() {
            for start in [true, false] {
                self[o].relative = true;
                let parent = self[o].parent.map(|p| self[p].looks[LOOK].size[axis]);
                let look = &mut self[o].looks[LOOK];
                *(if start {
                    &mut look.position_start[axis]
                } else {
                    &mut look.position_end[axis]
                }) = v;
                if let Some(extent) = parent {
                    look.position[axis] = (r(extent) * v).s();
                    self.update_after_change(o);
                }
            }
        }
        for (axis, v) in size.into_iter().enumerate() {
            for start in [true, false] {
                let look = &mut self[o].looks[LOOK];
                if start {
                    (look.size_start[axis], look.size[axis]) = (v, v);
                } else {
                    look.size_end[axis] = v;
                }
                self[o].clocks[Channel::Size as usize].active = true;
                self.update_after_change(o);
            }
        }
    }

    /// `8c8ff0`, `8c8fd0`: **start** size as a fraction. SIZE sets start and end alike.
    pub fn size_fraction(&self, o: Object, axis: usize) -> f32 {
        self.fraction(o, axis, self[o].looks[0].size_start[axis])
    }
}

/// Clocks.
impl Tree {
    /// One clock.
    pub fn clock(&self, o: Object, c: Channel) -> &Clock {
        &self[o].clocks[c as usize]
    }

    /// One clock.
    pub fn clock_mut(&mut self, o: Object, c: Channel) -> &mut Clock {
        &mut self[o].clocks[c as usize]
    }

    /// 0x481610: how all clocks of the object run.
    pub fn set_animation(&mut self, o: Object, a: Animation) {
        for c in &mut self[o].clocks {
            c.animation = a;
        }
    }

    /// 0x4816d0: TIME_LENGTH of all clocks, s.
    pub fn set_length(&mut self, o: Object, s: f32) {
        for c in &mut self[o].clocks {
            c.length = s;
        }
    }

    /// 0x481890: OFFSET_TIME of all clocks, s.
    pub fn set_offset(&mut self, o: Object, s: f32) {
        for c in &mut self[o].clocks {
            c.offset = s;
        }
    }

    /// 0x4817b0: seconds passed of all clocks.
    pub fn set_elapsed(&mut self, o: Object, s: f32) {
        for c in &mut self[o].clocks {
            c.elapsed = s;
        }
    }

    /// 0x4827d0 .. 0x482920: starts one clock of one object again; a backward one from its end.
    pub fn restart_one(&mut self, o: Object, c: Channel) {
        let c = self.clock_mut(o, c);
        c.elapsed = if c.animation == Animation::Backward {
            (r(c.length) + c.offset).s()
        } else {
            0.0
        };
        c.active = true;
    }

    /// 0x4825d0: all clocks of one object.
    pub fn restart_object(&mut self, o: Object) {
        for c in Channel::ALL {
            self.restart_one(o, c);
        }
    }

    /// 0x482610 .. 0x4826a0: one clock of an object and of everything below it.
    pub fn restart_channel(&mut self, o: Object, c: Channel) {
        for o in self.below(o) {
            self.restart_one(o, c);
        }
    }

    /// 0x4825f0: all clocks of an object and of everything below it.
    pub fn restart(&mut self, o: Object) {
        for o in self.below(o) {
            self.restart_object(o);
        }
    }
}

/// Looks.
impl Tree {
    /// `8cad50`, `8cac90`: end and start of the value; its clock becomes active.
    pub fn set_value(&mut self, o: Object, end: f32, start: f32) {
        self[o].value = Range { end, start };
        self[o].clocks[Channel::Value as usize].active = true;
    }

    /// `8cacb0`: present value.
    pub fn value(&self, o: Object) -> f32 {
        let c = self.clock(o, Channel::Value);
        if c.active {
            Node::between(self[o].value, c.t)
        } else {
            self[o].value.start
        }
    }

    /// `8c9cf0`.
    pub fn set_drawable(&mut self, o: Object, on: bool) {
        self[o].drawable = on;
    }

    /// `8c9c50`.
    pub fn is_drawable(&self, o: Object) -> bool {
        self[o].drawable
    }

    /// `8c9ab0`.
    pub fn set_disabled(&mut self, o: Object, on: bool) {
        self[o].disabled = on;
    }

    /// `8c9a90`: no background.
    pub fn set_clear(&mut self, o: Object, on: bool) {
        self[o].clear = on;
    }

    /// `8c9b90`.
    pub fn set_highlighted(&mut self, o: Object, on: bool) {
        self[o].highlighted = on;
    }

    /// `8c9c90`.
    pub fn set_state(&mut self, o: Object, state: State) {
        self[o].state = state;
    }

    /// 0x4a6060: state 0 for the object, everything below it and its later brothers.
    pub fn release(&mut self, o: Object) {
        for o in self.with_brothers(o) {
            self[o].state = State::Normal;
        }
    }

    /// Objects without fill ignore colours.
    fn has_fill(&self, o: Object) -> bool {
        !matches!(self[o].kind, Kind::Basic | Kind::Text)
    }

    fn has_text(&self, o: Object) -> bool {
        !matches!(self[o].kind, Kind::Basic | Kind::Graphic)
    }

    /// `8c9ff0`, `8c9e70`, `8c9e10`: end and start of a look.
    pub fn set_look_colour(&mut self, o: Object, look: Look, c: Argb) {
        if self.has_fill(o) {
            self[o].colours[look as usize] = both(c);
        }
    }

    /// `8c9fd0`, `8c9fb0`, `8c9ed0`: end alone; the colour clock becomes active.
    pub fn set_look_colour_end(&mut self, o: Object, look: Look, c: Argb) {
        if self.has_fill(o) {
            self[o].colours[look as usize].end = c;
            self[o].clocks[Channel::Colour as usize].active = true;
        }
    }

    /// `8c9f90`, `8c9eb0`, `8c9e50`: start alone; the colour clock becomes active.
    pub fn set_look_colour_start(&mut self, o: Object, look: Look, c: Argb) {
        if self.has_fill(o) {
            self[o].colours[look as usize].start = c;
            self[o].clocks[Channel::Colour as usize].active = true;
        }
    }

    /// `8c9ff0`: end and start.
    pub fn set_colour(&mut self, o: Object, c: Argb) {
        self.set_look_colour(o, Look::Normal, c);
    }

    /// `8c9fd0`.
    pub fn set_colour_end(&mut self, o: Object, c: Argb) {
        self.set_look_colour_end(o, Look::Normal, c);
    }

    /// `8c9f90`.
    pub fn set_colour_start(&mut self, o: Object, c: Argb) {
        self.set_look_colour_start(o, Look::Normal, c);
    }

    /// `8c9e70`: end and start.
    pub fn set_highlighted_colour(&mut self, o: Object, c: Argb) {
        self.set_look_colour(o, Look::Highlighted, c);
    }

    /// `8caa10`, `8ca770`, `8ca5b0`: end and start of a look.
    pub fn set_look_font_colour(&mut self, o: Object, look: Look, c: Argb) {
        self.set_look_font_colour_end(o, look, c);
        self.set_look_font_colour_start(o, look, c);
    }

    /// `8ca930`, `8ca730`, `8ca550`.
    pub fn set_look_font_colour_end(&mut self, o: Object, look: Look, c: Argb) {
        if self.has_text(o) {
            self[o].font_colours[look as usize].end = c;
        }
    }

    /// `8caa30`, `8ca830`, `8ca530`.
    pub fn set_look_font_colour_start(&mut self, o: Object, look: Look, c: Argb) {
        if self.has_text(o) {
            self[o].font_colours[look as usize].start = c;
        }
    }

    /// `8caa10`: end and start.
    pub fn set_font_colour(&mut self, o: Object, c: Argb) {
        self.set_look_font_colour(o, Look::Normal, c);
    }

    /// `8ca770`: end and start.
    pub fn set_highlighted_font_colour(&mut self, o: Object, c: Argb) {
        self.set_look_font_colour(o, Look::Highlighted, c);
    }

    /// `8ca6f0`: present text colour with the focus. It measures the clock anew (0x4823c0), the normal one takes what the last
    /// update found.
    pub fn highlighted_font_colour(&self, o: Object) -> Argb {
        let n = &self[o];
        Node::blend(n.font_colours[Look::Highlighted as usize], n.progress(Channel::Colour))
    }

    /// `8cabd0`.
    pub fn set_font(&mut self, o: Object, slot: i32) {
        if self.has_text(o) {
            self[o].fonts[Look::Normal as usize] = slot as i8;
        }
    }

    /// `8ca790`.
    pub fn set_highlighted_font(&mut self, o: Object, slot: i32) {
        if self.has_text(o) {
            self[o].fonts[Look::Highlighted as usize] = slot as i8;
        }
    }

    /// `8cac30`: the object keeps a copy. An empty text shows nothing, but a text id above 0 goes first.
    pub fn set_text(&mut self, o: Object, text: impl Into<String>) {
        if self.has_text(o) {
            self[o].text = Some(text.into());
        }
    }

    /// `8cac30` with a null pointer: empties the text if there is one.
    pub fn clear_text(&mut self, o: Object) {
        if let Some(t) = &mut self[o].text {
            t.clear();
        }
    }

    /// `8caa90`: 0 is none.
    pub fn set_text_id(&mut self, o: Object, id: i32) {
        if self.has_text(o) {
            self[o].text_id = id;
        }
    }

    /// `8caad0`: TEXT_JUSTIFY 0..=8.
    pub fn set_justify(&mut self, o: Object, justify: u8) {
        if self.has_text(o) {
            self[o].justify = justify & 15;
        }
    }

    /// The text that is drawn (0x48e840): of the id, else the object's own.
    pub fn shown_text(&self, o: Object) -> &str {
        let n = &self[o];
        if n.text_id > 0 {
            self.texts.get(n.text_id)
        } else {
            n.text.as_deref().unwrap_or("")
        }
    }

    /// `8cae50`: the picture. `None` puts the fill back to a plain rectangle.
    pub fn set_texture(&mut self, o: Object, t: Option<Texture>) {
        if self.has_fill(o) {
            self[o].textures[Look::Normal as usize] = t;
            self[o].textured = t.is_some();
            if t.is_some_and(|t| self.assets.textures.info(t).size.is_some()) && self[o].autosize {
                self.autosize(o);
            }
        }
    }

    /// `8cae50`, `8cadb0`, `8cacd0`: the picture of one look. The two special ones do not look at AUTOSIZE.
    pub fn set_look_texture(&mut self, o: Object, look: Look, t: Option<Texture>) {
        if look == Look::Normal {
            self.set_texture(o, t);
        } else if self.has_fill(o) {
            self[o].textures[look as usize] = t;
            self[o].textured = t.is_some();
        }
    }

    /// `8caeb0`: a registered picture by number.
    pub fn set_texture_index(&mut self, o: Object, index: i32) {
        if self.has_fill(o) {
            self[o].texture_index = index;
            let t = self.assets.textures.by_index(index);
            self[o].textured = t.is_some();
            if t.is_some_and(|t| self.assets.textures.info(t).size.is_some()) && self[o].autosize {
                self.autosize(o);
            }
        }
    }

    /// The picture's own size becomes the object's (0x482a50).
    pub fn autosize(&mut self, o: Object) {
        let Some(parent) = self[o].parent else { return };
        let n = &self[o];
        let own = n.textures[Look::Normal as usize];
        let Some(t) = own.or_else(|| self.assets.textures.by_index(n.texture_index)) else {
            return;
        };
        let Some(size) = self.assets.textures.natural_size(t, self.screen) else {
            return;
        };
        for (axis, pixels) in size.into_iter().enumerate() {
            if self[parent].looks[0].size[axis] == 0.0 {
                continue;
            }
            let share = Real::int(pixels) / self.size_of(parent, Look::Normal, axis);
            let v = if self[o].relative {
                share.s()
            } else {
                (Real::int(self.screen[axis]) * share.s()).s()
            };
            self.resize(o, axis, v);
        }
    }

    /// 0x482a00: for every object with AUTOSIZE.
    pub(crate) fn autosize_all(&mut self) {
        for o in self.with_brothers(self.root()) {
            if self[o].autosize {
                self.autosize(o);
            }
        }
    }
}
