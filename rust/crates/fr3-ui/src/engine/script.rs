//! `.UI` scripts (0x47dac0): 42 tags that make objects and set their properties (`ui-engine.md` 3).

use super::Assets;
use super::textures::Textures;
use super::tree::{Animation, Kind, Look, Object, Tree, rgba};
use crate::Files;
use fr3_api::ui2d::Argb;
use fr3_base::r;
use fr3_formats::data::scanner::{Error, Scanner, Tag, Tags};

const TYPES: [&str; 8] = [
    "UI_TYPE_UNKNOWN",
    "UI_TYPE_AREA",
    "UI_TYPE_BASIC",
    "UI_TYPE_BUTTON",
    "UI_TYPE_GRAPHIC",
    "UI_TYPE_TEXT",
    "UI_TYPE_SCREEN",
    "UI_TYPE_LIST_BOX",
];

/// 0x42ad40: the nearest multiple of 1/4096; a value just between two goes up.
pub fn snap(v: f32) -> f32 {
    const STEP: f32 = 1.0 / 4096.0;
    // the quotient is stored for the upper neighbour only
    let q = r(v) / STEP;
    let below = (q.floor() * STEP).s();
    let above = (r(q.s()).ceil() * STEP).s();
    let (to_below, to_above) = ((r(v) - below).abs(), (r(v) - above).abs());
    if to_above > to_below { below } else { above }
}

fn number(s: &mut Scanner) -> Result<f32, Error> {
    s.float().map(snap)
}

fn colour(s: &mut Scanner) -> Result<Argb, Error> {
    let mut part = || s.int().map(|v| v as u8);
    Ok(rgba(part()?, part()?, part()?, part()?))
}

/// The file of a name in a script: upper case, `/`, unpacked.
fn read(files: &Files, name: &str) -> Result<Vec<u8>, Error> {
    let path = name.replace('\\', "/").to_ascii_uppercase();
    files(&path).ok_or_else(|| Error {
        file: name.into(),
        line: 0,
        message: "unable to open ui file".into(),
    })
}

/// Registers the textures of a script that holds only CREATE_TEXTURE_GRAPHIC tags (0x4a4e90).
pub(super) fn register_textures(files: &Files, name: &str, to: &Textures) -> Result<(), Error> {
    let text = read(files, name)?;
    let mut s = Scanner::new(name, &text, Tags::Ui);
    loop {
        match s.tag() {
            Tag::Name("CREATE_TEXTURE_GRAPHIC") => {
                to.register(&s.text(0x80)?);
                s.int()?;
                s.int()?;
            }
            Tag::Name("CREATE_TEXTURE_GRAPHIC_COLLECTION") => {
                s.text(0x80)?;
                s.int()?;
                s.int()?;
            }
            Tag::End => return Ok(()),
            _ => {
                s.word(0x100)?;
            }
        }
    }
}

impl Tree {
    /// 0x47dac0: runs a script below `parent`. Returns the first object that a TYPE tag made.
    pub fn run_script(
        &mut self,
        files: &Files,
        assets: &Assets,
        name: &str,
        parent: Option<Object>,
    ) -> Result<Option<Object>, Error> {
        let text = read(files, name)?;
        let mut s = Scanner::new(name, &text, Tags::Ui);
        // the open blocks; the first entry is the place of the whole file
        let mut parents = vec![parent];
        let mut current: Option<Object> = None;
        let mut screen: Option<Object> = None;
        let mut first: Option<Object> = None;
        let inside = |p: &[Option<Object>]| p.last().copied().flatten();
        loop {
            let tag = match s.tag() {
                Tag::End => return Ok(first),
                Tag::Name(tag) => tag,
                Tag::Word | Tag::Number => {
                    s.word(0x100)?;
                    continue;
                }
            };
            // tags without an object
            match tag {
                "S{*****>>>" => {
                    parents.push(current);
                    continue;
                }
                "E}*****<<<" => {
                    current = parents.pop().flatten();
                    continue;
                }
                "TYPE" => {
                    let kind = match s.choice(&TYPES)? {
                        1 => Kind::Area,
                        2 => Kind::Basic,
                        3 => Kind::Button,
                        4 => Kind::Graphic,
                        5 => Kind::Text,
                        6 => Kind::Screen,
                        7 => Kind::ListBox,
                        n => return Err(s.error(format_args!("object type {n}"))),
                    };
                    let o = self.create(kind, inside(&parents));
                    current = Some(o);
                    if kind == Kind::Screen {
                        screen = Some(o);
                    }
                    first = first.or(current);
                    continue;
                }
                "INHERIT" => {
                    let id = s.text(0x40)?;
                    let place = inside(&parents);
                    let common = assets.common.as_ref();
                    if let Some(o) = common.and_then(|t| t.find(&id)) {
                        current = Some(self.copy_from(common, o, place));
                    } else if let Some(o) = screen.and_then(|o| self.find_from(o, &id)) {
                        current = Some(self.copy_from(None, o, place));
                    }
                    continue;
                }
                "READ_SCRIPT_FILE" => {
                    let file = s.text(0x40)?;
                    let place = inside(&parents);
                    current = self.run_script(files, assets, &file, place)?;
                    continue;
                }
                "CONNECTION" => {
                    let ids: [String; 5] = [
                        s.text(0x80)?,
                        s.text(0x80)?,
                        s.text(0x80)?,
                        s.text(0x80)?,
                        s.text(0x80)?,
                    ];
                    let [from, up, down, left, right] = ids.map(|id| screen.and_then(|o| self.find_from(o, &id)));
                    if let Some(from) = from.filter(|&o| self[o].kind == Kind::Button) {
                        self[from].links = [left, right, up, down];
                    }
                    continue;
                }
                "CREATE_TEXTURE_GRAPHIC" | "CREATE_TEXTURE_GRAPHIC_COLLECTION" => {
                    s.text(0x80)?;
                    s.int()?;
                    s.int()?;
                    continue;
                }
                "HIGHLIGHTED_POSITION"
                | "HIGHLIGHTED_POSITION_START"
                | "HIGHLIGHTED_SIZE"
                | "HIGHLIGHTED_SIZE_START" => {
                    continue;
                }
                _ => {}
            }
            let Some(o) = current else {
                return Err(s.error(format_args!("{tag} before the first object")));
            };
            self.set_by_tag(tag, o, &mut s)?;
        }
    }

    fn set_by_tag(&mut self, tag: &str, o: Object, s: &mut Scanner) -> Result<(), Error> {
        let fill = !matches!(self[o].kind, Kind::Basic | Kind::Text);
        let text = !matches!(self[o].kind, Kind::Basic | Kind::Graphic);
        match tag {
            "ANIMATION_TYPE" => {
                let a = Animation::from_number(s.int()?);
                self.set_animation(o, a);
            }
            "AUTOSIZE" => self[o].autosize = s.int()? & 1 != 0 && fill,
            "CLEAR" => self[o].clear = s.int()? & 1 != 0,
            "COLOUR" => self.set_colour(o, colour(s)?),
            "COLOUR_END" => self.set_colour_end(o, colour(s)?),
            "COLOUR_START" => self.set_colour_start(o, colour(s)?),
            "DRAWABLE" => self[o].drawable = s.int()? & 1 != 0,
            "FLIP_GRAPHIC" => {
                let flip = [s.int()? & 1 != 0, s.int()? & 1 != 0];
                if fill {
                    self[o].flip = flip;
                }
            }
            "FONT" => self.set_font(o, s.int()?),
            "FONT_COLOUR" => self.set_font_colour(o, colour(s)?),
            "FONT_COLOUR_START" => self.set_look_font_colour_start(o, Look::Normal, colour(s)?),
            "HIGHLIGHTED_COLOUR" => self.set_highlighted_colour(o, colour(s)?),
            "HIGHLIGHTED_FONT" => self.set_highlighted_font(o, s.int()?),
            "HIGHLIGHTED_FONT_COLOUR" => self.set_highlighted_font_colour(o, colour(s)?),
            "HIGHLIGHTED_FONT_COLOUR_START" => {
                self.set_look_font_colour_start(o, Look::Highlighted, colour(s)?);
            }
            "ITEM_NUMBER" => self[o].item = s.int()?,
            "JUSTIFY_OFFSET" => {
                let offset = [number(s)?, number(s)?];
                if text {
                    self[o].justify_offset = offset;
                }
            }
            "OBJECT_ID" => self[o].id = Some(s.text(0x40)?),
            "OFFSET_TIME" => {
                let v = number(s)?;
                self.set_offset(o, v);
            }
            "POSITION_END" => {
                let [x, y] = [number(s)?, number(s)?];
                self.set_x_end(o, x);
                self.set_y_end(o, y);
            }
            "POSITION_START" => {
                let [x, y] = [number(s)?, number(s)?];
                self.set_x_start(o, x);
                self.set_y_start(o, y);
            }
            "SIZE" => {
                let [w, h] = [number(s)?, number(s)?];
                self.set_size(o, w, h);
            }
            "SIZE_END" => {
                let [w, h] = [number(s)?, number(s)?];
                self.grow_end(o, 0, w);
                self.grow_end(o, 1, h);
            }
            "SIZE_START" => {
                let [w, h] = [number(s)?, number(s)?];
                self.grow_start(o, 0, w);
                self.grow_start(o, 1, h);
            }
            "STRETCH_GRAPHIC" => self[o].stretch = s.int()? & 1 != 0 && fill,
            "TEXT" => {
                let name = s.text(0x80)?;
                let id = if name == "0" {
                    0
                } else {
                    self.texts.find(&name).unwrap_or(-1)
                };
                self.set_text_id(o, id);
            }
            "TEXT_JUSTIFY" => self.set_justify(o, s.int()? as u8),
            "TEXTURE_ENUM" => {
                let index = self.assets.textures.index(&s.text(0x80)?);
                if index != 0 {
                    self.set_texture_index(o, index);
                }
            }
            "TIME_LENGTH" => {
                let v = number(s)?;
                self.set_length(o, v);
            }
            "WORD_WRAP" => {
                let v = r(s.float()?).to_i32();
                if text {
                    self[o].wrap = v & 1 != 0;
                }
            }
            _ => return Err(s.error(format_args!("tag {tag}"))),
        }
        Ok(())
    }
}
