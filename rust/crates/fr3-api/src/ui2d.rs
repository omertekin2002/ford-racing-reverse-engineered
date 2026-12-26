//! The 2D primitive list: everything that menus and HUD draw, in draw order (`ui-engine.md` 6, `hud.md` 1).
//!
//! Coordinates are pixels of the window as the original computes them, before the plugin's squeeze for wide screens
//! (`addons-plugin.md` 2.2), which `fr3-render` applies: the rule depends on the kind of primitive and on [`Layer`].
//! Vertices are positions in the original's Direct3D 9 sense: pixel centres lie at whole numbers. The renderer adds 0.5.

/// ARGB as the original stores it.
pub type Argb = u32;

/// Name of a picture: the `.pcg` collection and the entry in it, both as the original spells them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    /// `graphics.pcg` directory relative to the game, and entry name.
    Pcg(String, String),
    /// A texture of a `3DDATA` set: set directory and texture name.
    Model(String, String),
    /// The present frame of the movie that plays in this area.
    Movie,
}

/// [`Prim::Text`]: the text has no scale (0x40e6f0, not 0x40e880).
pub const UNSCALED: [f32; 2] = [f32::MIN; 2];

/// Which of the plugin's rules applies on wide screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layer {
    /// Menus: pillarbox, full-screen pictures stretched.
    #[default]
    Menu,
    /// Race HUD: centred.
    Hud,
    /// Not touched.
    Raw,
}

/// How a picture or fill is blended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blend {
    /// SRCALPHA, INVSRCALPHA.
    #[default]
    Alpha,
    /// ONE, ONE.
    Add,
    /// Copied.
    Opaque,
    /// Copied, only where the alpha is above this value: ALPHATESTENABLE, ALPHAFUNC GREATER, no blending (0x421600, 0x420ed1).
    Above(u8),
}

/// A corner of a quad.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    /// Pixels.
    pub x: f32,
    /// Pixels.
    pub y: f32,
    /// Texture coordinate.
    pub u: f32,
    /// Texture coordinate.
    pub v: f32,
}

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(missing_docs)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// One primitive.
#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    /// A textured quad, corners clockwise from the top left.
    Picture {
        /// Texture.
        picture: Picture,
        /// Corners.
        corners: [Corner; 4],
        /// Tint.
        colour: Argb,
        /// Blending.
        blend: Blend,
    },
    /// A plain rectangle on whole pixels, right and bottom exclusive (0x418470).
    Fill {
        /// Area.
        rect: Rect,
        /// Colour.
        colour: Argb,
    },
    /// Text on one line (0x41f140). The renderer shapes it with the font of `fr3-formats`.
    Text {
        /// UTF-16 of the original as a string.
        text: String,
        /// Pen position, top of the line. Whole pixels, but the y of the lines of a broken text can end with .5, which is
        /// drawn there and not rounded.
        x: f32,
        /// See `x`.
        y: f32,
        /// Font slot 0..=5.
        font: u8,
        /// Font style 0..=7.
        style: u8,
        /// Colour.
        colour: Argb,
        /// Scale of the glyphs about `about`.
        scale: f32,
        /// Fixed point of the scaling. [`UNSCALED`] for text of the HUD that does not go through it at all: at 640x480 that is not filtered, while a
        /// text with a scale of just 1 is.
        about: [f32; 2],
    },
    /// A thick line strip with a texture (0x41a300) or a thin plain one (0x419700).
    Line {
        /// Points in pixels.
        points: Vec<[f32; 2]>,
        /// Width in pixels.
        width: f32,
        /// Colour.
        colour: Argb,
        /// Texture across the line.
        picture: Option<Picture>,
    },
    /// Following pictures, texts and lines are cut to this rectangle; `None` = the whole window.
    Clip(Option<Rect>),
    /// A 3D view in a menu page (`ui-engine.md` 12, `ui-race-setup.md` 4).
    Model(Box<ModelView>),
    /// The race pictures behind the 2D: draws the scene of view `n` here.
    Scene(u8),
}

/// A turning model of a menu page.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelView {
    /// Area in pixels, over the whole window. On a wide window its x moves by the rule of the layer, like all else.
    pub rect: Rect,
    /// Directory of the model set, e.g. `3DDATA/CARS/COBRA`.
    pub set: String,
    /// Shape name; its `_SHADOW` shape is drawn with the reflection.
    pub shape: String,
    /// Livery number 0..=12, for cars.
    pub livery: u8,
    /// Object translation.
    pub translation: [f32; 3],
    /// Object rotation, degrees.
    pub rotation: [f32; 3],
    /// A further turn about the object's y axis, rad: the angle of the car page's turntable, which is not kept in degrees.
    pub turn: f32,
    /// Camera translation.
    pub camera: [f32; 3],
    /// Camera rotation, degrees.
    pub camera_rotation: [f32; 3],
    /// Horizontal field of view of a 4:3 picture, rad. The vertical one is 2 atan(0.75 tan(hfov / 2)) whatever the shape of
    /// `rect`; the picture's width follows from `rect` in pixels (`addons-plugin.md` 2.1).
    pub hfov: f32,
    /// Ambient and light colour.
    pub light: [Argb; 2],
    /// Factor of the ambient colour, its alpha (the strength of reflections) included: 0.7 in the areas of `ui_3d.c`, 1 on the car page.
    pub ambient_factor: f32,
    /// Pitch and yaw of the light, degrees.
    pub light_direction: [f32; 2],
    /// Opacity 0..=1.
    pub opacity: f32,
    /// Draws the mirrored copy and the shadow.
    pub reflection: bool,
    /// Before the rotation the shape moves by the middle of its box: -(min + max) / 2 in x and z, 0 in y (0x4a6b81).
    pub centred: bool,
}

/// All primitives of a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawList {
    /// In draw order, each with the wide-screen rule that applies.
    pub prims: Vec<(Layer, Prim)>,
}

impl DrawList {
    /// Appends a primitive.
    pub fn push(&mut self, layer: Layer, prim: Prim) {
        self.prims.push((layer, prim));
    }
}
