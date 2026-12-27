//! The object system behind the menus (`ui-engine.md`). Task: ui-engine.
//!
//! | file | holds |
//! |---|---|
//! | [`tree`] | objects, their properties and clocks |
//! | [`script`] | `.UI` files |
//! | `draw` | the walk that advances clocks, runs callbacks and draws |
//! | [`handle`] | what screens work with: standard looks, animations, values, bars, arrows, text boxes |
//! | [`list`] | rows of a LIST_BOX |
//! | [`message`] | the message box |
//! | [`mod@file`] | the FILE screens |
//! | [`view3d`] | models in a page |
//! | [`loader`] | the passes that files of models and pictures take |
//! | [`text`], [`textures`] | widths of texts, names and sizes of pictures |
//!
//! Screens (`crate::screens`) are built on [`Screen`], [`Handle`] and [`Tree`]. [`file::FileScreen`] is a small example.
//!
//! How the original's code of a screen turns into a [`Screen`]:
//!
//! - the init function is [`Screen::load`], the hook of the SCREEN [`Event::Show`] and [`Event::Hide`]. An object only gives
//!   events when its callback is set to [`Callback::Screen`]: `on_activate` (+fc), `on_event` (+104), `on_draw` (+100), `end`
//!   of a clock (+108 ..). [`Event::Show`] and [`Event::Frame`] always come; [`Event::Hide`] needs
//!   [`tree::MODE_SHOW_AND_HIDE`];
//! - a slot call `[type * 4 + 0x8c....]` is the method of [`Tree`] whose description names the slot; a routine of `ui_funcs.c`
//!   the method of [`Handle`] with its address;
//! - 0x4a5920 is [`Screen::set_focus`], 0x4b8020 [`Handle::open_message`], 0x4b84c0 [`Screen::close_message`], 0x4a61c0
//!   [`Handle::put_number`], 0x4a6040 [`Handle::done`] and [`Handle::back`], 0x5918e0 [`Control::accept_sound`], 0x8d9f30
//!   [`Control::handles_back`], 0x4a3d40 [`Control::deferred`];
//! - [`Tree::find`] and [`Tree::get`] compare ids exactly.

mod draw;
pub mod file;
pub mod handle;
pub mod list;
pub mod loader;
pub mod message;
pub mod script;
#[cfg(test)]
pub(crate) mod tests;
pub mod text;
pub mod textures;
pub mod tree;
pub mod view3d;

pub(crate) use draw::{Clips, Runner};
pub use handle::{Control, Handle, InputMode, Side, colours};
pub use message::Buttons;
pub use textures::{Texture, Textures};
pub use tree::{Animation, Callback, Channel, Kind, Look, Node, Object, State, Tree, rgba};
pub use view3d::View3d;

use crate::FileResult;
use crate::Files;
use fr3_api::input::RawInput;
use fr3_career::cheat::Arrow;
use fr3_career::text::Texts;
use fr3_formats::data::scanner::Error;
use std::sync::Arc;
use text::Fonts;

/// The three pictures of keys (0x4a4e90).
#[derive(Clone, Copy, Debug)]
pub struct Icons {
    /// PCENTER.
    pub enter: Texture,
    /// PCESCAPE.
    pub escape: Texture,
    /// PCKEYC.
    pub key_c: Texture,
}

impl Default for Icons {
    fn default() -> Self {
        let none = Texture(0);
        Self {
            enter: none,
            escape: none,
            key_c: none,
        }
    }
}

/// What all screens share.
#[derive(Debug, Default)]
pub struct Assets {
    /// Pictures.
    pub textures: Arc<Textures>,
    /// Font metrics.
    pub fonts: Arc<Fonts>,
    /// Key pictures.
    pub icons: Icons,
    /// `UI\COMOBJ\COMOBJ.UI`, the objects for INHERIT (0x47d9c0). `None` while they are read.
    pub common: Option<Tree>,
}

impl Assets {
    /// 0x4a5230: textures, fonts, key pictures, common objects.
    pub fn load(files: &Files, texts: &Arc<Texts>, screen: [i32; 2]) -> Result<Arc<Self>, Error> {
        let textures = Arc::new(Textures::new(files.clone()));
        for script in ["ui\\common.ui", "ui\\graphics.ui", "ui\\netbkg.ui"] {
            script::register_textures(files, script, &textures)?;
        }
        let icon = |name| textures.load(&format!("GRAPHICS\\GAME\\COMMON\\PC\\{name}.PSD"));
        let mut assets = Self {
            icons: Icons {
                enter: icon("PCENTER"),
                escape: icon("PCESCAPE"),
                key_c: icon("PCKEYC"),
            },
            fonts: Arc::new(Fonts::load(files)),
            common: None,
            textures,
        };
        // the scripts look pictures up while they run
        let first = Arc::new(Self {
            textures: assets.textures.clone(),
            fonts: assets.fonts.clone(),
            icons: assets.icons,
            common: None,
        });
        let mut common = Tree::new(first.clone(), texts.clone(), screen);
        common.run_script(files, &first, "UI\\COMOBJ\\COMOBJ.UI", None)?;
        // 0x4a7220
        let bar = common.get("SELECT_BAR");
        common[bar].activate_mode = 1;
        let ring = common.find_from(bar, "BAR_PULSE").expect("BAR_PULSE");
        let c = common.clock_mut(ring, Channel::Colour);
        (c.animation, c.length, c.end) = (Animation::Loop, f32::from_bits(0x3e88_8894), Callback::RingBlink);
        let icon = common.find_from(bar, "SELECT_ICON").expect("SELECT_ICON");
        common.set_texture(icon, Some(assets.icons.enter));
        // 0x4a72b0
        let icon = common
            .find_from(common.get("SELECT_BAR_2"), "BAR_ICON")
            .expect("BAR_ICON");
        common.set_texture(icon, Some(assets.icons.enter));
        assets.common = Some(common);
        Ok(Arc::new(assets))
    }
}

/// What happened to an object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The screen was shown (activate callback of the SCREEN, mode 4 or 3).
    Show,
    /// The screen was hidden (mode 5 or 3; the default is 4: a screen that wants it sets
    /// [`Node::activate_mode`] of the root to [`tree::MODE_SHOW_AND_HIDE`]). [`Handle::module`] is the next module already.
    Hide,
    /// Enter on an object (+0xfc).
    Activate(Object),
    /// Enter on a row of a list: row and its number from 1 (0x48d0a0).
    Row(Object, i32),
    /// An object got the focus (+0x104 without a code).
    Focus(Object),
    /// A direction that led to no other object: 1 down, 2 left, 3 right, 4 up.
    Direction(Object, u8),
    /// ESC, when [`Control::handles_back`] is set. Otherwise the module just ends with BACK.
    Back,
    /// The C key went down or up.
    Cheat(bool),
    /// An arrow key went down while the input mode is [`InputMode::CheatCode`].
    Arrow(Arrow),
    /// An animation of a channel ended: 0 value, 1 colour, 2 position, 3 size. Fires in every pass until the callback is
    /// taken away or the clock restarted.
    AnimationEnd(Object, u8),
    /// The object was drawn (+0x100); its children were not yet.
    Draw(Object),
    /// The 3D view of an area was drawn (+0x150 of the view), for example to turn the model a little further. Needs
    /// [`View3d::notify`].
    ViewDrawn(Object),
    /// Every pass while the screen is open: draw callback of the SCREEN, before its children are drawn.
    Frame,
    /// The exit animation is over and [`Control::deferred`] was set.
    Deferred,
    /// A button of the message box, by item number ([`message::LEFT`] ...). The box is still open.
    Message(i32),
    /// The film of the page is over ([`crate::Ui::film_ended`]).
    FilmEnded,
    /// What gameflow says to [`Handle::file_action`].
    FileDone(FileResult),
    /// A key, button, axis or character, before bindings.
    Raw(RawInput),
    /// The poll of a pass in which the page waits for a control ([`fr3_input::Input::begin_capture`]), with the control when there was one.
    Control(Option<fr3_input::Captured>),
}

/// The code behind one `.UI` file. A screen keeps its state between visits.
pub trait Screen {
    /// The file, e.g. `UI/GAMEF.UI`. Empty for a page without script: it has only a SCREEN.
    fn file(&self) -> &'static str;

    /// The init function of the original, once after the file was read: attaches callbacks, looks up objects.
    fn load(&mut self, h: &mut Handle) {
        let _ = h;
    }

    /// Runs the original's callback for the event.
    fn event(&mut self, event: Event, h: &mut Handle);

    /// 0x4a5920: gives an object the focus. Its focus callback runs at once, before this returns.
    fn set_focus(&mut self, o: Object, h: &mut Handle) {
        h.move_focus(Some(o));
        focus_event(self, o, h);
    }

    /// 0x4b84c0: closes the message box. The focus goes back, with its callback.
    fn close_message(&mut self, h: &mut Handle) {
        if let Some(o) = h.leave_message() {
            focus_event(self, o, h);
        }
        h.put_message_away();
    }
}

/// 0x486ce0 without a code: the callback runs with event modes 0, 3 and 6.
fn focus_event<S: Screen + ?Sized>(screen: &mut S, o: Object, h: &mut Handle) {
    if h.tree[o].on_event != Callback::None && matches!(h.tree[o].event_mode, 0 | 3 | 6) {
        screen.event(Event::Focus(o), h);
    }
}
