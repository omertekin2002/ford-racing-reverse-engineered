//! What everything in the HUD is drawn with (`hud.md` 1): layout units to pixels, pictures by alignment, needles, texts, numbers made of pictures.

use crate::Files;
use crate::engine::text::Fonts;
use crate::engine::textures::Textures;
use fr3_api::ui2d::{Argb, Blend, Corner, DrawList, Layer, Picture, Prim, Rect, UNSCALED};
use fr3_base::num::sin_cos;
use fr3_base::{Real, r};
use fr3_sim::overlay::colour;
use std::collections::HashMap;

/// Shape of the screen for which the rotated pictures are made (0x8fc274).
const ASPECT: f32 = 1.333_33;
/// The two sizes of digits.
const LARGE: f32 = 1.0;
const SMALL: f32 = 0.615;

/// The picture lists (0x52afc1). REV and REVM, MPH and KPH stand for each other in the original, which loads one of them; their names differ.
const LISTS: [(&str, &[&str]); 8] = [
    (
        "NUMBERS",
        &[
            "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "N", "R", "slash", "colon", "fullstop",
        ],
    ),
    (
        "GENERIC",
        &[
            "start0", "start1", "start2", "start3", "turnrnd", "air", "drift", "wspin", "minus1", "plus1",
        ],
    ),
    (
        "PANEL",
        &[
            "panpos", "panlap", "pantime", "pantarg", "pantimer", "panclip", "panbst", "panbst2", "boostbit", "bonpan",
            "powover", "colpan",
        ],
    ),
    (
        "REV",
        &[
            "needle", "revc", "revcn4", "revcn6", "revcn7", "revcn8", "revcn9", "revcn10", "revb", "revbn4", "revbn6",
            "revbn7", "revbn8", "revbn9", "revbn10", "spd",
        ],
    ),
    (
        "REVM",
        &[
            "needlem", "spdm", "spdmn4", "spdmn6", "spdmn7", "spdmn8", "spdmn9", "spdmn10",
        ],
    ),
    (
        "MPH",
        &["spdn90m", "spdn140m", "spdn160m", "spdn180m", "spdn200m", "spdn240m"],
    ),
    ("KPH", &["spdn140k", "spdn240k", "spdn280k", "spdn320k", "spdn400k"]),
    ("ATTRACT", &["fordrace"]),
];

/// A loaded picture with its size in pixels of this screen (0x52c490).
struct Entry {
    picture: Picture,
    size: [f32; 2],
    half: [f32; 2],
    /// Used part and whole of the texture in texels.
    texels: [[Real; 2]; 2],
}

impl Entry {
    /// 0x420d90: the corners, half a pixel nearer to the origin. The far edges are found from the size of a texel.
    fn vertices(&self, [x0, y0, x1, y1]: Edges) -> [[f32; 2]; 4] {
        let axis = |i: usize, near: f32, far: f32| {
            let near = (r(near) + -0.5).s();
            let [used, whole] = self.texels.map(|t| t[i]);
            let texel = ((r(far) + -0.5 - near) / used * whole).s();
            (near, (r(texel) * (used / whole).s() + near).s())
        };
        let ((x0, x1), (y0, y1)) = (axis(0, x0, x1), axis(1, y0, y1));
        [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }
}

/// Pictures and fonts for a size of the screen.
pub struct Kit {
    pub screen: [i32; 2],
    /// Pixels per layout unit (0x8fc298, 0x8fc26c), and the inverse (0x8fc294, 0x8fc28c).
    pub scale: [f32; 2],
    pub inverse: [f32; 2],
    fonts: Fonts,
    pictures: HashMap<&'static str, Entry>,
}

impl Kit {
    pub fn load(files: &Files, screen: [i32; 2]) -> Self {
        let textures = Textures::new(files.clone());
        let mut pictures = HashMap::new();
        for (list, names) in LISTS {
            for &name in names {
                let t = textures.load(&format!("GRAPHICS\\HUD\\{list}\\{name}.PSD"));
                let Some(size) = textures.natural_size(t, screen) else {
                    continue;
                };
                let size = size.map(|v| Real::int(v).s());
                let info = textures.info(t);
                let entry = Entry {
                    picture: info.picture.clone(),
                    texels: [info.size.unwrap_or_default(), info.texture].map(|s| s.map(Real::int)),
                    size,
                    half: size.map(|v| (r(v) * 0.5).s()),
                };
                pictures.insert(name, entry);
            }
        }
        let [w, h] = screen.map(Real::int);
        Self {
            screen,
            scale: [(w * (1.0f32 / 640.0)).s(), (h * (1.0f32 / 480.0)).s()],
            inverse: [(r(640.0) / w).s(), (Real::ONE / h * 480.0f32).s()],
            fonts: Fonts::load(files),
            pictures,
        }
    }
}

/// Texts and numbers wait until all pictures of a view are drawn (0x52c5c0).
enum Waiting {
    Text {
        text: String,
        at: [f32; 2],
        font: u8,
        alignment: u8,
        colour: Argb,
    },
    Number {
        text: String,
        at: [f32; 2],
        alignment: u8,
    },
}

/// Draws into a list.
pub struct Painter<'a> {
    pub kit: &'a Kit,
    out: &'a mut DrawList,
    waiting: Vec<Waiting>,
}

/// Edges in pixels: left, top, right, bottom.
pub type Edges = [f32; 4];

impl<'a> Painter<'a> {
    pub fn new(kit: &'a Kit, out: &'a mut DrawList) -> Self {
        Self {
            kit,
            out,
            waiting: Vec::new(),
        }
    }

    pub fn prim(&mut self, prim: Prim) {
        self.out.push(Layer::Hud, prim);
    }

    /// Width and height of a picture in pixels.
    pub fn size(&self, name: &str) -> [f32; 2] {
        self.kit.pictures.get(name).map_or([0.0; 2], |e| e.size)
    }

    fn corners(&mut self, name: &str, corners: [[f32; 2]; 4], colour: Argb) {
        let Some(entry) = self.kit.pictures.get(name) else {
            return;
        };
        let picture = entry.picture.clone();
        self.textured(picture, corners, colour);
    }

    /// Corners clockwise from the top left one of the picture.
    pub fn textured(&mut self, picture: Picture, corners: [[f32; 2]; 4], colour: Argb) {
        const UV: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let corner = |i: usize| Corner {
            x: corners[i][0],
            y: corners[i][1],
            u: UV[i][0],
            v: UV[i][1],
        };
        self.prim(Prim::Picture {
            picture,
            corners: std::array::from_fn(corner),
            colour,
            blend: Blend::Alpha,
        });
    }

    /// 0x4214e0: a picture between edges in pixels; a left edge on the right mirrors it.
    pub fn quad(&mut self, name: &str, edges: Edges, colour: Argb) {
        if let Some(entry) = self.kit.pictures.get(name) {
            self.corners(name, entry.vertices(edges), colour);
        }
    }

    /// A place of the layout in pixels, half a pixel further.
    pub fn anchor(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [sx, sy] = self.kit.scale;
        [(r(x) * sx + 0.5).s(), (r(y) * sy + 0.5).s()]
    }

    /// 0x52df60 without a scale.
    pub fn picture(&mut self, name: &str, at: [f32; 2], alignment: u8, colour: Argb) {
        self.scaled_picture(name, at, alignment, colour, None);
    }

    /// 0x52df60: a picture of its natural size, or times `scale`, at a place of the layout by its alignment (`hud.md` 1.2).
    pub fn scaled_picture(&mut self, name: &str, at: [f32; 2], alignment: u8, colour: Argb, scale: Option<[f32; 2]>) {
        let Some(entry) = self.kit.pictures.get(name) else {
            return;
        };
        let [sx, sy] = scale.unwrap_or([1.0; 2]);
        let [w, h] = [(r(entry.size[0]) * sx).s(), (r(entry.size[1]) * sy).s()];
        let [half_w, half_h] = [(r(entry.half[0]) * sx).s(), (r(entry.half[1]) * sy).s()];
        let [x, y] = self.anchor(at);
        let (less, more) = (|a: f32, b: f32| (r(a) - b).s(), |a: f32, b: f32| (r(a) + b).s());
        let (x0, x1) = match alignment {
            1 | 4 | 7 => (less(x, half_w), more(x, half_w)),
            2 | 5 | 8 => (x, more(x, w)),
            3 | 6 | 9 => (less(x, w), x),
            10 => (more(x, w), x),
            _ => (x, less(x, w)),
        };
        let (y0, y1) = match alignment {
            1..=3 => (less(y, h), y),
            4..=6 => (less(y, half_h), more(y, half_h)),
            _ => (y, more(y, h)),
        };
        self.quad(name, [x0, y0, x1, y1], colour);
    }

    /// 0x52e290: the needle for a value; it hangs from its pivot, 0 points down, growing clockwise. `start` and `sweep` in half turns.
    pub fn needle(&mut self, name: &str, pivot: [f32; 2], value: f32, most: f32, [start, sweep]: [f32; 2]) {
        let turn = r(value) * sweep / most + start;
        // also when both value and scale are 0
        let turn = if turn >= r(start) {
            turn.s().min((r(start) + sweep).s())
        } else {
            start
        };
        let angle = (r(turn) * std::f32::consts::PI).s();
        let Some(entry) = self.kit.pictures.get(name) else {
            return;
        };
        let (half, height) = (entry.half[0], entry.size[1]);
        let [x, y] = self.anchor(pivot);
        let edges = [(r(x) - half).s(), y, (r(x) + half).s(), (r(y) + height).s()];
        // the picture has moved by half a pixel, the point about which it turns has not
        let turned = Rotation::new([x, y], angle, self.kit.screen);
        let corners = entry.vertices(edges).map(|c| turned.apply(c));
        self.corners(name, corners, colour::GREY);
    }

    /// Waits for [`Self::flush`]. Font slot, alignment 1..=9.
    pub fn text(&mut self, text: &str, at: [f32; 2], font: u8, alignment: u8, colour: Argb) {
        self.waiting.push(Waiting::Text {
            text: text.to_owned(),
            at,
            font,
            alignment,
            colour,
        });
    }

    /// Digits with codes ([`Self::draw_number`]). Waits for [`Self::flush`].
    pub fn number(&mut self, text: String, at: [f32; 2], alignment: u8) {
        self.waiting.push(Waiting::Number { text, at, alignment });
    }

    /// 0x52c6e0: the texts and numbers of the view, in the order of the calls.
    pub fn flush(&mut self) {
        for w in std::mem::take(&mut self.waiting) {
            match w {
                Waiting::Text {
                    text,
                    at,
                    font,
                    alignment,
                    colour,
                } => self.draw_text(&text, at, font, alignment, colour, None),
                Waiting::Number { text, at, alignment } => self.draw_number(&text, at, alignment),
            }
        }
    }

    /// Width of a text in pixels.
    pub fn text_width(&self, font: u8, text: &str) -> f32 {
        self.kit.fonts.text_width(i32::from(font), text, self.kit.screen)
    }

    /// 0x52c760, 0x52d5e0. A text without a scale starts at a whole pixel; one with a scale is stretched about its place.
    pub fn draw_text(&mut self, text: &str, at: [f32; 2], font: u8, alignment: u8, colour: Argb, scale: Option<f32>) {
        let [x, y] = self.anchor(at);
        let width = self.text_width(font, text);
        let height = self.kit.fonts.line_height(i32::from(font), self.kit.screen);
        let left = match alignment {
            1 | 4 | 7 => (r(x) - r(width) * 0.5).s(),
            2 | 5 | 8 => x,
            _ => (r(x) - width).s(),
        };
        let top = match alignment {
            1..=3 => (r(y) - height).s(),
            4..=6 => (r(y) - r(height) * 0.5).s(),
            _ => y,
        };
        let whole = |v: f32| Real::int(r(v).to_i32()).s();
        let ([px, py], scale, about) = match scale {
            Some(scale) => ([left, top], scale, [x, y]),
            None => ([whole(left), whole(top)], 1.0, UNSCALED),
        };
        self.prim(Prim::Text {
            text: text.to_owned(),
            x: px,
            y: py,
            font,
            style: 0,
            colour,
            scale,
            about,
        });
    }

    /// 0x52c8f0: `>` and `<` are the large and the small size, `L D X G` grey, blue, red and green; `/ . : N R` and digits are pictures, a space is 0.
    fn draw_number(&mut self, text: &str, [x, y]: [f32; 2], alignment: u8) {
        let step = |p: &Self, name: &str, scale: f32| r(p.size(name)[0]) * p.kit.inverse[0] * scale + -2.0;
        let (mut width, mut height, mut scale) = (0.0f32, 0.0f32, SMALL);
        for c in text.chars() {
            match c {
                '>' => scale = LARGE,
                '<' => scale = SMALL,
                _ => {
                    if let Some(name) = digit(c) {
                        width = (step(self, name, scale) + width).s();
                        let tall = self.size(name)[1];
                        // pixels are compared with layout units
                        if tall > height {
                            height = (r(tall) * self.kit.inverse[1]).s();
                        }
                    }
                }
            }
        }
        let mut x = match alignment {
            1 | 4 | 7 => (r(x) - r(width) * 0.5).s(),
            2 | 5 | 8 => x,
            _ => (r(x) - width).s(),
        };
        let y = match alignment {
            1..=3 => (r(y) - height).s(),
            4..=6 => (r(y) - r(height) * 0.5).s(),
            _ => y,
        };
        let mut tint = colour::GREY;
        scale = SMALL;
        for c in text.chars() {
            match c {
                '>' => scale = LARGE,
                '<' => scale = SMALL,
                'L' => tint = colour::GREY,
                'D' => tint = colour::BLUE,
                'X' => tint = colour::RED,
                'G' => tint = colour::GREEN,
                _ => {
                    if let Some(name) = digit(c) {
                        self.scaled_picture(name, [x, y], 8, tint, Some([scale; 2]));
                        x = (step(self, name, scale) + x).s();
                    }
                }
            }
        }
    }

    /// 0x52e4c0: the left `part` of a picture (0..=1), alignment 8.
    pub fn part_of_picture(&mut self, name: &str, at: [f32; 2], part: f32, colour: Argb) {
        if part <= 0.0 {
            return;
        }
        let ([w, h], [ix, iy], [sx, sy]) = (self.size(name), self.kit.inverse, self.kit.scale);
        let height = (r(iy) * h).s();
        let width = (r(part) * ix * w).s();
        let (right, bottom) = ((r(at[0]) + width).s(), (r(at[1]) + height).s());
        // 0x52d850
        let clip = Rect {
            x0: (r(at[0]) * sx).s(),
            y0: (r(at[1]) * sy).s(),
            x1: (r(sx) * right + 0.5).s(),
            y1: (r(sy) * bottom + 0.5).s(),
        };
        self.prim(Prim::Clip(Some(clip)));
        self.picture(name, at, 8, colour);
        self.prim(Prim::Clip(None));
    }

    /// 0x52e8b0: a plain rectangle on whole pixels.
    pub fn rectangle(&mut self, [x0, y0]: [f32; 2], [x1, y1]: [f32; 2], colour: Argb) {
        let whole = |p| self.anchor(p).map(|v| Real::int(r(v).to_i32()).s());
        let ([x0, y0], [x1, y1]) = (whole([x0, y0]), whole([x1, y1]));
        let rect = Rect { x0, y0, x1, y1 };
        self.prim(Prim::Fill { rect, colour });
    }
}

fn digit(c: char) -> Option<&'static str> {
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    Some(match c {
        '0'..='9' => DIGITS[c as usize - '0' as usize],
        ' ' => "0",
        '/' => "slash",
        '.' => "fullstop",
        ':' => "colon",
        'N' => "N",
        'R' => "R",
        _ => return None,
    })
}

/// The matrix of 0x420d90 for a turned picture: a turn about the pivot on a screen with square pixels.
struct Rotation([[f32; 4]; 4]);

/// 0x42c5b0: row times matrix; each sum is stored.
fn times(v: [f32; 4], m: &[[f32; 4]; 4]) -> [f32; 4] {
    std::array::from_fn(|column| {
        let first = (r(v[0]) * m[0][column]).s();
        (1..4).fold(first, |sum, i| (r(v[i]) * m[i][column] + sum).s())
    })
}

impl Rotation {
    fn new([x, y]: [f32; 2], angle: f32, screen: [i32; 2]) -> Self {
        let (sin, cos) = sin_cos(angle);
        let tall = (Real::int(screen[1]) * ASPECT / Real::int(screen[0]).s()).s();
        let flat = (Real::ONE / tall).s();
        const ONE: [[f32; 4]; 4] = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let moved = |x: f32, y: f32| [ONE[0], ONE[1], ONE[2], [x, y, 0.0, 1.0]];
        let stretched = |k: f32| [ONE[0], [0.0, k, 0.0, 0.0], ONE[2], ONE[3]];
        let turned = [[cos, sin, 0.0, 0.0], [-sin, cos, 0.0, 0.0], ONE[2], ONE[3]];
        let steps = [stretched(flat), turned, stretched(tall), moved(x, y)];
        Self(
            steps
                .iter()
                .fold(moved(-x, -y), |m, step| m.map(|row| times(row, step))),
        )
    }

    fn apply(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let v = times([x, y, 0.0, 1.0], &self.0);
        [v[0], v[1]]
    }
}
