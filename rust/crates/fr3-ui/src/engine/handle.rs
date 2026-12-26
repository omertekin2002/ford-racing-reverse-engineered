//! What the code of a screen can reach, and the routines that most screens share (`ui-engine.md` 8, `ui_funcs.c`,
//! `ui_sbar.c`).

use super::draw::{Clips, LineBuffer};
use super::textures::Texture;
use super::tree::{Animation, Callback, Channel, Kind, Look, Object, State, Tree, rgba};
use super::view3d::View3d;
use crate::module::{Module, Outcome, Value};
use crate::{Context, FileAction, NetAction};
use fr3_api::sound::{SoundEvent, Speech, UiSound};
use fr3_api::ui2d::{Argb, DrawList};
use fr3_base::{Real, r};

/// Colours set by code (0x4a5230, `ui-engine.md` 8.1).
pub mod colours {
    use super::{Argb, rgba};
    /// Text of a disabled button.
    pub const DISABLED: Argb = rgba(50, 50, 50, 102);
    /// Blink colour of the accepted item.
    pub const ACCEPTED: Argb = rgba(206, 48, 0, 255);
    /// Light text, over a race.
    pub const LIGHT: Argb = rgba(155, 155, 155, 255);
    /// Text of a button.
    pub const TEXT: Argb = rgba(50, 50, 50, 255);
    /// Second blink colour, as a fill.
    pub const FLASH: Argb = rgba(255, 255, 124, 255);
    /// Light text with the focus.
    pub const LIGHT_FOCUS: Argb = rgba(206, 206, 206, 255);
    /// Text of the button with the focus.
    pub const FOCUS: Argb = rgba(0, 0, 0, 255);
    /// Status colours.
    pub const GREEN: Argb = rgba(123, 212, 0, 255);
    /// See [`GREEN`].
    pub const AMBER: Argb = rgba(200, 175, 0, 255);
    /// See [`GREEN`].
    pub const RED: Argb = rgba(200, 83, 30, 255);
}

/// Blink period of the selection ring, s (0x3e888894).
const RING: f32 = f32::from_bits(0x3e88_8894);
/// Alpha 128 and 0 of the ring.
const RING_ON: Argb = rgba(255, 255, 255, 128);
const RING_OFF: Argb = rgba(255, 255, 255, 0);
/// Length of the blink of the accepted item, s.
const ACCEPT: f32 = 0.025;

/// The object with the focus. It outlives its screen until another object gets the focus (0x5918e4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Focus {
    pub screen: usize,
    pub object: Object,
}

/// Top of the original's stack of input handlers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    /// The menu bindings (0x495ad0, context 5).
    #[default]
    Menu,
    /// `_Consume_Events` (0x4a3940): nothing.
    Ignored,
    /// `UI_START Events` (0x4c3650): only Enter of the keyboard, as [`super::Event::Activate`] of the SCREEN.
    EnterOnly,
    /// C is held on the main menu (0x49ffe0): arrow keys as [`super::Event::Arrow`] and the end of C as [`super::Event::Cheat`].
    CheatCode,
}

/// State of the interface that does not belong to one screen.
#[derive(Debug)]
pub struct Control {
    /// Which screen runs now: index of the loaded ones.
    pub(crate) current: usize,
    pub(crate) focus: Option<Focus>,
    /// Objects of other screens that lost the focus.
    pub(crate) lost_focus: Vec<Focus>,
    /// 0x5918e0: sound after Enter when the handler ran. A handler changes it for its own press, for example to LOCKED.
    pub accept_sound: Option<UiSound>,
    /// 0x5918dc.
    pub back_sound: Option<UiSound>,
    /// 0x5918d8: ESC works. Gameflow sets it for each module.
    pub back_allowed: bool,
    /// 0x8d9f30: ESC goes to the screen as [`super::Event::Back`] instead of ending the module.
    pub handles_back: bool,
    /// Which input the screen gets. [`InputMode::Menu`] again for every module that opens.
    pub input: InputMode,
    /// Livery letters that the car pages leave behind: [`crate::Ui::menu_liveries`].
    pub(crate) menu_liveries: [i32; 2],
    /// What an exit animation has put aside, and whether it is over (gameflow +0xc9c): the page gets its input back after the
    /// next poll.
    pub(crate) put_aside: Option<InputMode>,
    pub(crate) exit_over: bool,
    /// 0x590948: clocks stand still.
    pub frozen: bool,
    /// 0x5918cc: when the exit animation is over the screen gets [`super::Event::Deferred`] and the module goes on.
    pub deferred: bool,
    /// Values of the module (0x8d9f60).
    pub(crate) values: Vec<Value>,
    /// 0x591a88.
    pub(crate) caret: f32,
    pub(crate) clips: Clips,
    pub(crate) line: LineBuffer,
    pub(crate) message: super::message::MessageBox,
    /// Views by [`super::tree::Node::user`] - 1.
    pub(crate) views: Vec<View3d>,
    /// 0x5a8f24.
    pub loader: super::loader::Loader,
    pub(crate) file_action: Option<FileAction>,
    /// 0x5917d8: the module that comes next whatever the values say.
    pub(crate) forced: Option<Module>,
    pub(crate) network: Vec<NetAction>,
    /// 0x591e04: the page NETWORK begins on its last row again.
    pub(crate) network_menu_again: bool,
    /// 0x59210c: clock of [`Handle::loading_bar`].
    pub(crate) loading: f32,
}

impl Control {
    pub(crate) fn new(screen: [i32; 2]) -> Self {
        Self {
            current: 0,
            focus: None,
            lost_focus: Vec::new(),
            accept_sound: Some(UiSound::Accept),
            back_sound: Some(UiSound::Back),
            back_allowed: true,
            handles_back: false,
            input: InputMode::Menu,
            menu_liveries: [10, 0],
            put_aside: None,
            exit_over: false,
            frozen: false,
            deferred: false,
            values: Vec::new(),
            caret: 0.0,
            clips: Clips::window(screen),
            line: LineBuffer::default(),
            message: super::message::MessageBox::default(),
            views: Vec::new(),
            loader: Default::default(),
            file_action: None,
            forced: None,
            network: Vec::new(),
            network_menu_again: false,
            loading: 0.0,
        }
    }
}

impl Control {
    /// 0x4a3697: an exit animation takes the input away.
    fn ignore_input(&mut self) {
        if self.input != InputMode::Ignored {
            self.put_aside = Some(self.input);
            self.input = InputMode::Ignored;
        }
    }

    /// 0x49a92b, after each poll: the input comes back when the exit animation is over. It matters for pages that go on
    /// ([`Control::deferred`]).
    pub(crate) fn after_poll(&mut self) {
        if std::mem::take(&mut self.exit_over)
            && let Some(mode) = self.put_aside.take()
        {
            self.input = mode;
        }
    }
}

/// What a screen's handler works with.
pub struct Handle<'a, 'b> {
    /// The screen's objects.
    pub tree: &'a mut Tree,
    /// Files of the game, for pages that read more than their script.
    pub files: &'a crate::Files,
    /// Career, race, window.
    pub cx: &'a mut Context<'b>,
    /// Sounds, in order.
    pub sounds: &'a mut Vec<SoundEvent>,
    /// Set to end the module. [`Handle::done`] also hands over the values of [`Handle::put`].
    pub outcome: &'a mut Outcome,
    /// Primitives of this pass; for [`super::Event::Draw`].
    pub out: &'a mut DrawList,
    /// Focus, sounds, input state.
    pub ctl: &'a mut Control,
    /// The open module.
    pub module: Module,
}

/// Module, values, sound.
impl Handle<'_, '_> {
    /// 0x51ce00.
    pub fn sound(&mut self, s: UiSound) {
        self.sounds.push(SoundEvent::Ui(s));
    }

    /// 0x51d5d0.
    pub fn speech(&mut self, line: u16) {
        self.sounds.push(SoundEvent::Speech {
            line: Speech(line),
            in_race: false,
            force: false,
        });
    }

    /// 0x4a60d0: leaves a value for the gameflow, in the place of an earlier one of the same kind.
    pub fn put(&mut self, value: Value) {
        match self.ctl.values.iter_mut().find(|v| v.kind == value.kind) {
            Some(v) => *v = value,
            None => self.ctl.values.push(value),
        }
    }

    /// 0x4a61c0.
    pub fn put_number(&mut self, kind: i32, number: i32) {
        self.put(Value::number(kind, number));
    }

    /// 0x4a6040(2): the module ends with its values.
    pub fn done(&mut self) {
        *self.outcome = Outcome::Done(std::mem::take(&mut self.ctl.values));
    }

    /// 0x49c230: the module ends and this one comes next ([`crate::Ui::take_forced`]).
    pub fn force(&mut self, module: Module) {
        self.ctl.forced = Some(module);
        self.done();
    }

    /// Something for the network game ([`crate::Ui::take_network_actions`]).
    pub fn network(&mut self, action: NetAction) {
        self.ctl.network.push(action);
    }

    /// 0x4a6040(1).
    pub fn back(&mut self) {
        *self.outcome = Outcome::Back;
    }

    /// 0x49a7d0: the program ends.
    pub fn quit(&mut self) {
        *self.outcome = Outcome::Quit;
    }

    /// Asks gameflow to load or save the career; [`super::Event::FileDone`] brings the result.
    pub fn file_action(&mut self, action: FileAction) {
        self.ctl.file_action = Some(action);
    }

    /// 0x4a5980: the object with the focus, if it is of this screen.
    pub fn focus(&self) -> Option<Object> {
        let f = self.ctl.focus.filter(|f| f.screen == self.ctl.current)?;
        self.tree.exists(f.object).then_some(f.object)
    }

    /// 0x4a5920 without the callback; use [`super::Screen::set_focus`].
    pub(crate) fn move_focus(&mut self, o: Option<Object>) {
        if let Some(old) = self.ctl.focus.take() {
            if old.screen != self.ctl.current {
                self.ctl.lost_focus.push(old);
            } else if self.tree.exists(old.object) {
                self.tree.set_highlighted(old.object, false);
            }
        }
        if let Some(object) = o {
            self.ctl.focus = Some(Focus {
                screen: self.ctl.current,
                object,
            });
            self.tree.set_highlighted(object, true);
        }
    }
}

/// Standard looks and animations.
impl Handle<'_, '_> {
    /// 0x4a2940, "show A": menu bar, title, icons, button colours, enter animation.
    pub fn show_standard(&mut self, title: i32, menu_icons: bool, back_icon: bool) {
        self.show_standard_in(self.tree.root(), title, menu_icons, back_icon);
    }

    /// 0x4a2940 for one window of a page, which has its own title and icons.
    pub fn show_standard_in(&mut self, start: Object, title: i32, menu_icons: bool, back_icon: bool) {
        let find = |t: &Tree, id| t.find_from(start, id);
        let title_object = find(self.tree, "TITLE").expect("TITLE");
        if let Some(bar) = find(self.tree, "MENUBAR") {
            self.set_up_menubar(bar);
        }
        let icon = find(self.tree, "BACK_ICON").expect("BACK_ICON");
        self.show_icons_in(start, menu_icons, back_icon);
        // 0x4a2ce0
        if let (Some(a), Some(b)) = (find(self.tree, "XBOX_LIVE_ICON"), find(self.tree, "XBOX_LIVE_TEXT")) {
            self.tree.set_drawable(a, false);
            self.tree.set_drawable(b, false);
        }
        self.tree.set_texture(icon, Some(self.tree.assets.icons.escape));
        self.tree.set_text_id(title_object, title);
        self.tree.restart(title_object);
        self.standard_button_colours(start);
        self.animate(start, true);
        self.tree.restart(start);
    }

    /// 0x4a29f0: the same without title and without a choice of icons. The screen's callback then also runs on hide.
    pub fn show_plain(&mut self, colours: bool) {
        let root = self.tree.root();
        self.tree[root].activate_mode = super::tree::MODE_SHOW_AND_HIDE;
        if let Some(bar) = self.tree.find("MENUBAR") {
            self.set_up_menubar(bar);
        }
        if let Some(icon) = self.tree.find("BACK_ICON") {
            self.tree.set_texture(icon, Some(self.tree.assets.icons.escape));
        }
        if let Some(text) = self.tree.find("BACK_TEXT") {
            self.tree.set_text_id(text, 0x2a8);
        }
        if colours {
            self.standard_button_colours(root);
        }
        self.animate(root, true);
        self.tree.restart(root);
    }

    /// 0x4a2a90: a page over a race, which it darkens.
    pub fn show_overlay(&mut self) {
        let root = self.tree.root();
        if let Some(bar) = self.tree.find("MENUBAR") {
            self.set_up_menubar(bar);
        }
        self.tree.set_clear(root, false);
        self.tree.set_colour(root, rgba(0, 0, 0, 64));
        self.standard_button_colours(root);
        self.animate(root, true);
        self.tree.restart(root);
    }

    /// 0x4a2c20, 0x4a2c80: shows or hides the bar's icons and BACK.
    pub fn show_icons(&mut self, menu_icons: bool, back_icon: bool) {
        self.show_icons_in(self.tree.root(), menu_icons, back_icon);
    }

    fn show_icons_in(&mut self, start: Object, menu_icons: bool, back_icon: bool) {
        if let Some(o) = self.tree.find_from(start, "MENUBAR_ICONS") {
            self.tree.set_drawable(o, menu_icons);
        }
        for id in ["BACK_ICON", "BACK_TEXT"] {
            let o = self.tree.find_from(start, id).expect(id);
            self.tree.set_drawable(o, back_icon);
        }
    }

    /// 0x4a2ce0: XBOX_LIVE_ICON and its text, when both exist.
    pub fn show_live_icon(&mut self, on: bool) {
        if let (Some(a), Some(b)) = (self.tree.find("XBOX_LIVE_ICON"), self.tree.find("XBOX_LIVE_TEXT")) {
            self.tree.set_drawable(a, on);
            self.tree.set_drawable(b, on);
        }
    }

    /// Lets a selection ring blink.
    fn blink(&mut self, ring: Object) {
        let c = self.tree.clock_mut(ring, Channel::Colour);
        (c.animation, c.length, c.end) = (Animation::Loop, RING, Callback::RingBlink);
    }

    /// 0x4a2af0: Enter icons and blinking rings of a bar, which starts where it ends.
    pub fn set_up_menubar(&mut self, bar: Object) {
        let find = |t: &Tree, id| t.find_from(bar, id);
        let icon = find(self.tree, "MENUBAR_ICON").expect("MENUBAR_ICON");
        let ring = find(self.tree, "MENUBAR_PULSE").expect("MENUBAR_PULSE");
        let icon2 = find(self.tree, "MENUBAR_ICON2");
        let ring2 = find(self.tree, "MENUBAR_PULSE2");
        let enter = self.tree.assets.icons.enter;
        self.tree.set_texture(icon, Some(enter));
        if let Some(o) = icon2 {
            self.tree.set_texture(o, Some(enter));
        }
        self.blink(ring);
        if let Some(o) = ring2 {
            self.blink(o);
        }
        let x = self.tree.position_end(bar, 0);
        self.tree.set_x(bar, x);
        let y = self.tree.position_end(bar, 1);
        self.tree.set_y(bar, y);
    }

    /// 0x4a4d00 for a whole screen with one ring.
    pub fn set_up_single_ring(&mut self) {
        self.set_up_ring_of(self.tree.root());
    }

    /// 0x4a4d00: Enter icon and blinking ring of the first bar from `start` on.
    pub fn set_up_ring_of(&mut self, start: Object) {
        let icon = self.tree.find_from(start, "MENUBAR_ICON").expect("MENUBAR_ICON");
        self.tree.set_texture(icon, Some(self.tree.assets.icons.enter));
        let ring = self.tree.find_from(start, "MENUBAR_PULSE").expect("MENUBAR_PULSE");
        self.blink(ring);
    }

    /// 0x4a2d30: fonts and colours of every BUTTON of `start`, of everything below it and of its later brothers.
    pub fn standard_button_colours(&mut self, start: Object) {
        for o in self.tree.with_brothers(start) {
            if self.tree[o].kind != Kind::Button {
                continue;
            }
            if self.tree[o].texture_index != 0 {
                let end = [0, 1].map(|axis| self.tree.position_end(o, axis));
                let size = [0, 1].map(|axis| self.tree.size_fraction(o, axis));
                self.tree.set_highlighted_box(o, end, size);
            }
            self.tree.set_font(o, 2);
            self.tree.set_highlighted_font(o, 2);
            if self.tree[o].disabled {
                self.tree.set_font_colour(o, colours::DISABLED);
            } else {
                self.tree.set_font_colour(o, colours::TEXT);
                self.tree.set_highlighted_font_colour(o, colours::FOCUS);
            }
            self.tree.restart(o);
        }
    }

    /// 0x4a4ba0: the text colours of one object.
    pub fn standard_text_colours(&mut self, o: Object) {
        if self.tree[o].disabled {
            self.tree.set_font_colour(o, colours::DISABLED);
        } else {
            self.tree.set_font_colour(o, colours::TEXT);
            self.tree.set_highlighted_font_colour(o, colours::FOCUS);
        }
    }

    /// 0x4a4c50: disables or enables an object with its text colour.
    pub fn set_disabled(&mut self, o: Object, disabled: bool) {
        self.tree.set_disabled(o, disabled);
        let c = if disabled { colours::DISABLED } else { colours::TEXT };
        self.tree.set_font_colour(o, c);
        self.tree.restart(o);
    }

    /// 0x4a3950: enter or exit animation of `start`, of everything below it and of its later brothers. On exit the object
    /// with the focus stays as it is.
    pub fn animate(&mut self, start: Object, enter: bool) {
        let way = if enter { Animation::Forward } else { Animation::Backward };
        for o in self.tree.with_brothers(start) {
            if !enter && self.focus() == Some(o) {
                continue;
            }
            if self.tree[o].id.as_deref() == Some("MENUBAR") {
                self.tree.clock_mut(o, Channel::Colour).animation = way;
                self.tree.restart_channel(o, Channel::Colour);
                continue;
            }
            let now = self.tree.clock(o, Channel::Position).animation;
            if matches!(now, Animation::Forward | Animation::Backward) {
                self.tree.set_animation(o, way);
            }
            self.tree.restart_object(o);
        }
    }

    /// 0x4a2f10: the bar slides from where it is to a button.
    pub fn move_bar(&mut self, bar: Object, button: Object) {
        for axis in 0..2 {
            let from = self.tree.position_end(bar, axis);
            self.tree.move_start(bar, axis, from);
        }
        for axis in 0..2 {
            let to = self.tree.position_end(button, axis);
            self.tree.move_end(bar, axis, to);
        }
        self.tree.restart_channel(bar, Channel::Position);
    }

    /// 0x4a2f90: gives an object the text colours, font and colour clock of a label. The label with the focus lends its
    /// highlighted ones.
    pub fn copy_look(&mut self, to: Object, label: Object) {
        let look = if self.focus() == Some(label) {
            Look::Highlighted
        } else {
            Look::Normal
        };
        let from = &self.tree[label];
        let colour = from.font_colours[look as usize];
        let font = i32::from(from.fonts[look as usize]);
        let clock = from.clocks[Channel::Colour as usize];
        self.tree.set_colour_start(to, colour.start);
        self.tree.set_colour_end(to, colour.end);
        self.tree.set_look_font_colour_start(to, Look::Normal, colour.start);
        self.tree.set_look_font_colour_end(to, Look::Normal, colour.end);
        self.tree.set_font(to, font);
        let c = self.tree.clock_mut(to, Channel::Colour);
        (c.length, c.animation, c.t, c.elapsed) = (clock.length, clock.animation, clock.t, clock.elapsed);
        c.active = true;
    }

    /// 0x4a3440: puts an object over the middle of another one. Both have the same parent.
    pub fn centre_on(&mut self, o: Object, over: Object) {
        let t = &mut *self.tree;
        let [x, y] = [0, 1].map(|a| {
            let half = (r(t.size_fraction(over, a)) * 0.5).s();
            let middle = (r(t.start_fraction(over, a)) + half).s();
            (r(middle) - r(t.size_fraction(o, a)) * 0.5).s()
        });
        t.set_position(o, x, y);
    }

    /// 0x4a4b00: puts objects one below the other, from the present place of the first. Returns the lower edges in pixels.
    pub fn stack(&mut self, list: &[Object]) -> Vec<f32> {
        let Some(&first) = list.first() else { return Vec::new() };
        let mut y = self.tree.start_fraction(first, 1);
        let screen = self.tree.screen[1];
        let edge = |&o: &Object| {
            self.tree.set_y(o, y);
            y = (r(self.tree.size_fraction(o, 1)) + self.tree.start_fraction(o, 1)).s();
            (Real::int(screen) * y).s()
        };
        list.iter().map(edge).collect()
    }
}

/// Leaving a screen.
impl Handle<'_, '_> {
    /// 0x4a3670: everything slides back, the accepted item blinks and fades; then the module is done, or
    /// [`super::Event::Deferred`] comes if [`Control::deferred`] was set. Takes 0.33 s.
    pub fn accept_transition(&mut self) {
        self.accept_transition_in(self.tree.root());
    }

    /// 0x4a3670 for one window of a page and those behind it.
    pub fn accept_transition_in(&mut self, start: Object) {
        let title = self.tree.find_from(start, "TITLE").expect("TITLE");
        let Some(focus) = self.focus() else { return };
        let bar = self.tree.find_from(start, "MENUBAR");
        let rings = ["MENUBAR_PULSE", "MENUBAR_PULSE2"].map(|id| self.tree.find_from(start, id));
        self.ctl.ignore_input();
        self.tree.set_state(focus, State::Normal);
        self.animate(start, false);
        for ring in rings.into_iter().flatten() {
            let length = bar.map_or(0.0, |b| self.tree.clock(b, Channel::Colour).length);
            let c = self.tree.clock_mut(ring, Channel::Colour);
            (c.animation, c.length, c.end) = (Animation::Forward, length, Callback::None);
            self.tree.set_colour_start(ring, RING_ON);
            self.tree.set_colour_end(ring, RING_OFF);
            self.tree.restart_channel(ring, Channel::Colour);
        }
        let c = self.tree.clock_mut(focus, Channel::Colour);
        (c.end, c.animation, c.length, c.offset) = (Callback::AcceptBlink, Animation::Loop, ACCEPT, 0.0);
        self.tree.restart_channel(focus, Channel::Colour);
        self.tree.clock_mut(title, Channel::Position).end = Callback::TitleGone;
    }

    /// 0x4a3860: leaves without the blink; without `slide` at once. Returns whether [`super::Event::Deferred`] is due.
    #[must_use]
    pub fn quick_exit(&mut self, slide: bool) -> bool {
        self.ctl.ignore_input();
        if let Some(o) = self.focus() {
            self.tree.set_state(o, State::Normal);
        }
        let root = self.tree.root();
        if slide {
            self.animate(root, false);
            self.tree.clock_mut(root, Channel::Position).end = Callback::ExitDone;
            false
        } else {
            self.exit_done(root)
        }
    }

    /// 0x4a3b50.
    pub(super) fn ring_blink(&mut self, o: Object) {
        let on = self.tree[o].colour(Look::Normal) == RING_ON;
        self.tree.set_colour(o, if on { RING_OFF } else { RING_ON });
    }

    /// 0x4a3a40.
    pub(super) fn accept_blink(&mut self, o: Object) {
        let now = self.tree.highlighted_font_colour(o);
        let (text, fill) = if now == colours::ACCEPTED {
            (colours::FOCUS, colours::FLASH)
        } else {
            (colours::ACCEPTED, colours::ACCEPTED)
        };
        self.tree.set_highlighted_font_colour(o, text);
        self.tree.set_highlighted_colour(o, fill);
    }

    /// 0x4a3bb0.
    pub(super) fn title_gone(&mut self, title: Object) {
        const CLEAR: Argb = 0x00ff_ffff;
        self.tree.clock_mut(title, Channel::Position).end = Callback::None;
        self.tree.clock_mut(title, Channel::Colour).end = Callback::None;
        let Some(focus) = self.focus() else { return };
        let high = Look::Highlighted;
        self.tree.set_look_font_colour_start(focus, high, colours::FOCUS);
        self.tree.set_look_font_colour_end(focus, high, colours::FOCUS & CLEAR);
        self.tree.set_look_colour_start(focus, high, colours::FLASH);
        self.tree.set_look_colour_end(focus, high, colours::FLASH & CLEAR);
        let length = self.tree.clock(focus, Channel::Position).length;
        let c = self.tree.clock_mut(focus, Channel::Colour);
        (c.animation, c.length) = (Animation::Forward, length);
        self.tree.restart_channel(focus, Channel::Colour);
        self.tree.clock_mut(focus, Channel::Colour).end = Callback::ExitDone;
    }

    /// 0x4a3ce0: the exit animation is over. Returns whether the screen has something left to do.
    pub(super) fn exit_done(&mut self, o: Object) -> bool {
        self.tree.clock_mut(o, Channel::Position).end = Callback::None;
        self.tree.clock_mut(o, Channel::Colour).end = Callback::None;
        self.ctl.exit_over = true;
        if std::mem::take(&mut self.ctl.deferred) {
            return true;
        }
        self.done();
        false
    }
}

/// Rows with values.
impl Handle<'_, '_> {
    /// Width and height of an object's text as fractions of the window, in the font of its present look (0x4a46a0).
    pub fn text_size(&self, o: Object) -> [f32; 2] {
        let font = self.label_font(o);
        let screen = self.tree.screen;
        let fonts = &self.tree.assets.fonts;
        let w = fonts.text_width(font, self.label_text(o), screen);
        let h = fonts.line_height(font, screen);
        [(r(w) / Real::int(screen[0])).s(), (r(h) / Real::int(screen[1])).s()]
    }

    fn label_font(&self, o: Object) -> i32 {
        let look = if self.focus() == Some(o) {
            Look::Highlighted
        } else {
            Look::Normal
        };
        i32::from(self.tree[o].fonts[look as usize])
    }

    /// The own text goes first here, the text id second.
    fn label_text(&self, o: Object) -> &str {
        let n = &self.tree[o];
        match &n.text {
            Some(t) => t,
            None => self.tree.texts.get(n.text_id),
        }
    }

    /// 0x4a4480: width, height, x and y of an object's text, fractions of the window. JUSTIFY_OFFSET is added as it is.
    pub fn text_box(&self, o: Object) -> [f32; 4] {
        let [w, h] = self.text_size(o);
        let size = [0, 1].map(|a| self.tree.size_fraction(o, a));
        let at = [0, 1].map(|a| self.tree.end_fraction(o, a));
        let centre = [0, 1].map(|a| (r(size[a]) * 0.5 + at[a]).s());
        let n = &self.tree[o];
        let (x, right) = match n.justify {
            1 | 4 | 7 => (at[0], false),
            2 | 5 | 8 => ((r(at[0]) + size[0] - w).s(), true),
            _ => ((r(centre[0]) - r(w) * 0.5).s(), false),
        };
        let (y, bottom) = match n.justify {
            3..=5 => (at[1], false),
            6..=8 => ((r(at[1]) + size[1] - h).s(), true),
            _ => ((r(centre[1]) - r(h) * 0.5).s(), false),
        };
        let sign = |minus: bool| Real::int(if minus { -1 } else { 1 });
        let [ox, oy] = n.justify_offset;
        [w, h, (sign(right) * ox + x).s(), (sign(bottom) * oy + y).s()]
    }

    /// 0x4a3d60: a row with a value gets the focus (`arrows`) or loses it. The arrows go to both sides of the value and
    /// the bar's icons away, or the other way round; then the bar moves. `is_text`: the value is text and not a slider.
    pub fn value_row(&mut self, value: Object, arrows: bool, is_text: bool, animate: bool) {
        let bar = self.tree.get("MENUBAR");
        let icons = ["MENUBAR_ICON", "MENUBAR_ICON2", "MENUBAR_PULSE", "MENUBAR_PULSE2"].map(|id| self.tree.get(id));
        let pair = (self.tree.find("LEFTARROW"), self.tree.find("RIGHTARROW"));
        let (Some(left), Some(right)) = pair else {
            for o in icons {
                self.tree.set_drawable(o, true);
            }
            self.move_bar(bar, value);
            return;
        };
        self.tree.set_drawable(left, arrows);
        self.tree.set_drawable(right, arrows);
        for o in icons {
            self.tree.set_drawable(o, !arrows);
        }
        if arrows {
            if is_text && matches!(self.tree[value].kind, Kind::Text | Kind::Button) {
                self.arrows_at_text(value, left, right, animate);
            } else {
                self.arrows_at_slider(value, left, right, 5);
            }
            self.bar_to_arrows(value);
            return;
        }
        self.move_bar(bar, value);
        // the arrows wait at the icon where they will come from
        let at = [0, 1].map(|a| self.tree.end_fraction(bar, a));
        let size = [0, 1].map(|a| self.tree.size_fraction(bar, a));
        let icon = if at[0] < 0.0 { icons[1] } else { icons[0] };
        let to = [0, 1].map(|a| (r(self.tree.end_fraction(icon, a)) * size[a] + at[a]).s());
        for o in [left, right] {
            self.tree.set_x_start(o, to[0]);
            self.tree.set_y_start(o, to[1]);
            self.tree.set_x_end(o, to[0]);
            self.tree.set_y_end(o, to[1]);
        }
    }

    /// 0x4a42a0: arrows beside a text, 0.3 arrow widths away. They slide there when `animate`.
    pub fn arrows_at_text(&mut self, value: Object, left: Object, right: Object, animate: bool) {
        let [w, h, x, y] = self.text_box(value);
        let arrow = [0, 1].map(|a| (r(self.tree.size(left)[a]) / Real::int(self.tree.screen[a])).s());
        let gap = (r(arrow[0]) * 0.3).s();
        let top = ((r(h) - arrow[1]) + y).s();
        let near = (r(x) - arrow[0] - gap).s();
        let far = (r(x) + w + gap).s();
        for (o, x) in [(left, near), (right, far)] {
            let from = if animate {
                [0, 1].map(|a| self.tree.end_fraction(o, a))
            } else {
                [x, top]
            };
            self.tree.set_x_start(o, from[0]);
            self.tree.set_y_start(o, from[1]);
            self.tree.set_x_end(o, x);
            self.tree.set_y_end(o, top);
        }
        if animate {
            self.tree.restart_channel(left, Channel::Position);
            self.tree.restart_channel(right, Channel::Position);
        }
    }

    /// 0x4a3360: arrows beside an object without text, `gap` pixels away. Only x changes.
    pub fn arrows_at_slider(&mut self, value: Object, left: Object, right: Object, gap: i32) {
        let screen = Real::int(self.tree.screen[0]).s();
        let width = self.tree.size(value)[0];
        let x = (r(self.tree.position_end(value, 0)) * screen).floor().s();
        let one = (Real::ONE / screen).s();
        let near = ((r(x) - self.tree.size(left)[0] - Real::int(gap)) * one).s();
        self.tree.set_x(left, near);
        let far = ((r(x) + width + Real::int(gap)) * one).s();
        self.tree.set_x(right, far);
    }

    /// 0x4a3150: arrows beside a text without sliding; `value` is its object, `list` the one that holds it.
    /// Only x changes. Other justifications than 1 are treated as centred on the window.
    pub fn arrows_at_label(&mut self, value: Object, left: Object, right: Object) {
        let text = self.label_text(value);
        if self.tree[value].text.is_none() && self.tree[value].text_id == 0 {
            return;
        }
        let screen = self.tree.screen;
        let w = Real::int(screen[0]);
        let width = self.tree.assets.fonts.text_width(self.label_font(value), text, screen);
        if self.tree[value].justify == 1 {
            let x = (r((w * self.tree.position_end(value, 0)).floor().s()) + 1.0).s();
            let left_x = (w * self.tree.position_end(left, 0)).floor().s();
            let arrow = (w * self.tree.size_fraction(left, 0)).floor().s();
            let gap = (r(x) - left_x - arrow).s();
            let far = (r(x) + width + gap + 0.05).s();
            self.tree.set_x(right, (r(far) / w).s());
        } else {
            let arrow = self.tree.size_fraction(right, 0);
            let half = (r(width) * 0.5 / w).s();
            let half = (r(arrow) * 0.3 + half).s();
            self.tree.set_x(left, (r(0.5) - half - arrow).s());
            self.tree.set_x(right, (r(half) + 0.5).s());
        }
    }

    /// 0x4a4080: the bar ends behind the right arrow, in the row of `value`.
    fn bar_to_arrows(&mut self, value: Object) {
        let bar = self.tree.get("MENUBAR");
        let icon = self.tree.get("MENUBAR_ICON");
        let left = self.tree.get("LEFTARROW");
        let right = self.tree.get("RIGHTARROW");
        let icon_x = self.tree.start_fraction(icon, 0);
        let end = (r(self.tree.size_end(right, 0)) + self.tree.position_end(right, 0)).s();
        let end = (r(end) + -1.0).s();
        for axis in 0..2 {
            let from = self.tree.position_end(bar, axis);
            self.tree.move_start(bar, axis, from);
        }
        self.tree.move_end(bar, 0, (r(end) + icon_x).s());
        let y = self.tree.position_end(value, 1);
        self.tree.move_end(bar, 1, y);
        for o in [left, right, bar] {
            self.tree.restart_channel(o, Channel::Position);
        }
    }
}

/// Which side of the target the ring of a SELECT_BAR takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Side {
    /// 1.
    Left = 1,
    /// 2.
    Right = 2,
    /// 3: centred on the parent.
    Centre = 3,
}

/// SELECT_BAR of COMOBJ.UI (`ui_sbar.c`).
impl Handle<'_, '_> {
    /// 0x4a7340: puts the bar of `parent` on `target`.
    pub fn select_bar(&mut self, parent: Object, target: Object, side: Side) {
        let t = &mut *self.tree;
        let bar = t.find_from(parent, "SELECT_BAR").expect("SELECT_BAR");
        let ring = t.find_from(bar, "BAR_PULSE").expect("BAR_PULSE");
        let (ring_w, ring_h) = (t.size_fraction(ring, 0), t.size_fraction(ring, 1));
        let half_h = (r(ring_h) * 0.5).s();
        let (x, y, area);
        match side {
            Side::Left => {
                x = (r(t.start_fraction(target, 0)) - ring_w).s();
                y = t.start_fraction(target, 1);
                t.set_position(ring, x, y);
                let w = r(t.size_fraction(target, 0));
                let half_w = r((r(ring_w) * 0.5).s());
                area = [(half_w + x).s(), y, (w + half_w).s(), ring_h];
            }
            Side::Right => {
                let start = t.start_fraction(target, 0);
                x = (r(t.size_fraction(target, 0)) + start).s();
                y = t.start_fraction(target, 1);
                t.set_position(ring, x, y);
                let half_w = r((r(ring_w) * 0.5).s());
                let w = (r(t.size_fraction(target, 0)) + half_w).s();
                area = [t.start_fraction(target, 0), y, w, ring_h];
            }
            Side::Centre => {
                // centred both ways, then at a fixed height
                let middle = [0, 1].map(|a| {
                    let half = (r(t.size_fraction(parent, a)) * 0.5).s();
                    let c = (r(t.start_fraction(parent, a)) + half).s();
                    (r(c) - r(t.size_fraction(ring, a)) * 0.5).s()
                });
                t.set_position(ring, middle[0], middle[1]);
                t.set_y(ring, 0.83);
                (x, y) = (t.start_fraction(ring, 0), t.start_fraction(ring, 1));
                let h = (r(t.size_fraction(parent, 1)) - y).s();
                area = [x, (r(half_h) + y).s(), ring_w, h];
            }
        }
        let find = |t: &Tree, id| t.find_from(bar, id).expect("part of SELECT_BAR");
        let o = find(t, "BAR_PULSE_BG");
        t.set_position(o, x, y);
        let o = find(t, "SELECT_ICON");
        t.set_position(o, x, y);
        let o = find(t, "HIGHLIGHT_AREA");
        t.set_position(o, area[0], area[1]);
        t.set_size(o, area[2], area[3]);
    }

    /// 0x4a72b0, 0x4a75c0: puts SELECT_BAR_2 behind `target`, with the same box and the Enter icon at its left or right
    /// end. The original moves the one object of COMOBJ.UI from screen to screen; here each screen has its own.
    pub fn select_bar_2(&mut self, target: Object, side: Side) {
        let t = &mut *self.tree;
        let assets = t.assets.clone();
        let bar = t.find("SELECT_BAR_2").unwrap_or_else(|| {
            let common = assets.common.as_ref().expect("read before any screen");
            t.copy_from(Some(common), common.get("SELECT_BAR_2"), None)
        });
        let parent = t.parent(target);
        t.attach(bar, parent);
        t.move_before(bar, Some(target));
        let at = [0, 1].map(|a| t.start_fraction(target, a));
        let size = [0, 1].map(|a| t.size_fraction(target, a));
        t.set_position(bar, at[0], at[1]);
        t.set_size(bar, size[0], size[1]);
        let ring = t.find_from(bar, "BAR_PULSE").expect("BAR_PULSE");
        let w = (r(27.0) / t.size(bar)[0]).s();
        t.set_width(ring, w);
        let x = match side {
            Side::Right => (Real::ONE - t.size_fraction(ring, 0)).s(),
            _ => 0.0,
        };
        t.set_x(ring, x);
    }
}

/// Text boxes (`ui_txbox.c`): TEXT_BOX with a TEXT_OBJECT in it.
impl Handle<'_, '_> {
    /// 0x4a7720: sets the caret going.
    pub fn text_box_open(&mut self, text_box: Object) {
        self.tree[text_box].on_draw = Callback::Caret;
        let o = self.typed_object(text_box);
        self.tree.set_text(o, " ");
    }

    fn typed_object(&self, text_box: Object) -> Object {
        self.tree.find_from(text_box, "TEXT_OBJECT").expect("TEXT_OBJECT")
    }

    /// 0x4a7760: a typed character goes before the caret. At most 254.
    pub fn text_box_type(&mut self, text_box: Object, typed: &str) {
        let o = self.typed_object(text_box);
        let text = match &self.tree[o].text {
            None => typed.to_owned(),
            Some(t) if t.encode_utf16().count() + 1 >= 0xff => return self.text_box_align(text_box),
            Some(t) => {
                let caret = t.chars().last();
                let end = t.len() - caret.map_or(0, char::len_utf8);
                format!("{}{typed}{}", &t[..end], caret.map(String::from).unwrap_or_default())
            }
        };
        self.tree.set_text(o, text);
        self.text_box_align(text_box);
    }

    /// 0x4a78f0: deletes the last character; the one before it becomes the caret at its next blink.
    pub fn text_box_delete(&mut self, text_box: Object) {
        let o = self.typed_object(text_box);
        if let Some(t) = &mut self.tree[o].text
            && t.chars().count() > 1
        {
            t.pop();
        }
        self.text_box_align(text_box);
    }

    /// 0x4a7870: the end of a text that does not fit is shown.
    fn text_box_align(&mut self, text_box: Object) {
        let o = self.typed_object(text_box);
        if self.tree[o].text.is_some() {
            let fits = self.text_size(o)[0] < self.tree.size_fraction(text_box, 0);
            self.tree.set_justify(o, if fits { 1 } else { 2 });
        }
    }

    /// 0x4a7980: `_` and a space in turn, 0.5 s each, while the box has the focus.
    pub(super) fn blink_caret(&mut self, text_box: Object) {
        let o = self.typed_object(text_box);
        let highlighted = self.tree[text_box].highlighted;
        if self.tree[o].text.as_ref().is_none_or(String::is_empty) {
            self.tree.set_text(o, if highlighted { "_" } else { " " });
            return;
        }
        let mut caret = ' ';
        if highlighted {
            let last = self.tree[o].text.as_ref().and_then(|t| t.chars().last());
            let time = r(self.cx.dt) + self.ctl.caret;
            self.ctl.caret = time.s();
            caret = last.unwrap_or(' ');
            if time > 0.5 {
                self.ctl.caret = 0.0;
                caret = if last == Some('_') { ' ' } else { '_' };
            }
        }
        if let Some(t) = &mut self.tree[o].text {
            t.pop();
            t.push(caret);
        }
    }

    /// A picture by the exe's name of it, for [`Tree::set_texture`].
    pub fn texture(&self, name: &str) -> Texture {
        self.tree.assets.textures.load(name)
    }
}
