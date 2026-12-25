//! The object system behind the menus (`ui-engine.md`). Task: ui-engine.
//!
//! Screens (`crate::screens`) are built on [`Screen`] and [`Tree`]; the other UI tasks only use what this module
//! exports.

use crate::{Context, Outcome};
use fr3_api::sound::SoundEvent;

/// An object of a screen: index into its [`Tree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Object(pub u32);

/// The object tree of a `.UI` file with its state.
#[derive(Clone, Debug, Default)]
pub struct Tree {}

impl Tree {
    /// Looks an object up by OBJECT_ID, depth first, ignoring case (0x47d780).
    pub fn find(&self, id: &str) -> Option<Object> {
        let _ = id;
        todo!("ui-engine: 0x47d780")
    }
}

/// What happened to an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The screen was shown (activate callback of the SCREEN).
    Show,
    /// The screen was hidden.
    Hide,
    /// Enter on an object (+0xfc).
    Activate(Object),
    /// An object got the focus (+0x104 without a code).
    Focus(Object),
    /// A direction that led to no other object: 1 down, 2 left, 3 right, 4 up.
    Direction(Object, u8),
    /// ESC, before the screen closes.
    Back,
    /// The C key went down or up.
    Cheat(bool),
    /// An animation of a channel ended: 0 value, 1 colour, 2 position, 3 size.
    AnimationEnd(Object, u8),
    /// Every pass while the screen is open.
    Frame,
}

/// What a screen's handler works with.
pub struct Handle<'a, 'b> {
    /// The screen's objects.
    pub tree: &'a mut Tree,
    /// Career, race, window.
    pub cx: &'a mut Context<'b>,
    /// Sounds, in order.
    pub sounds: &'a mut Vec<SoundEvent>,
    /// Set to end the module.
    pub outcome: &'a mut Outcome,
}

/// The code behind one `.UI` file. A screen keeps its state between visits.
pub trait Screen {
    /// The file, e.g. `UI/GAMEF.UI`.
    fn file(&self) -> &'static str;

    /// Runs the original's callback for the event.
    fn event(&mut self, event: Event, h: &mut Handle);
}
