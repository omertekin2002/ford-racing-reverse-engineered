//! TROPHIES (`TROPH.UI`, module 0x40, 0x4c5b80 .. 0x4c7e40): four kinds of things to win; behind each its icons, and the one with the
//! focus as a turning model. What is not won yet is dark and says LOCKED on the strip of `INFST.UI`.

use super::WHITE;
use super::model::set_of;
use crate::engine::tree::{Channel, Object, rgba};
use crate::engine::{Event, Handle, Screen};
use fr3_base::{Mat, Real, Vec3, r};
use fr3_career::challenge::{shield_model, theme_info};
use fr3_career::details::{cabinet, trophy_info};
use fr3_career::unlock::Item;

/// A kind of thing: a row of the first page and a grid of icons.
#[derive(Clone, Copy, Debug)]
struct Kind {
    item: Item,
    button: &'static str,
    icon: &'static str,
    /// Folder of the pictures in `GRAPHICS/GAME`.
    folder: &'static str,
    count: usize,
    columns: usize,
    /// Distance of the icons, fractions of the window.
    pitch: [f32; 2],
}

/// In the original's order (0x4c5b00, 0x4c6270).
const KINDS: [Kind; 4] = [
    Kind {
        item: Item::Shield,
        button: "CHALLENGE_SHIELDS_BUTTON",
        icon: "SHIELD_ICON",
        folder: "SHIELDS",
        count: 7,
        columns: 7,
        pitch: [0.1255, 0.0],
    },
    Kind {
        item: Item::Token,
        button: "CHALLENGE_TOKENS_BUTTON",
        icon: "TOKEN_ICON",
        folder: "TOKENS",
        count: 28,
        columns: 14,
        pitch: [0.062_538, 0.079_166],
    },
    Kind {
        item: Item::Cup,
        button: "COMPETITION_CUPS_BUTTON",
        icon: "CUP_ICON",
        folder: "CUPS",
        count: 14,
        columns: 7,
        pitch: [0.1266, 0.1125],
    },
    Kind {
        item: Item::Trophy,
        button: "RACING_TROHIES_BUTTON",
        icon: "TROPHY_ICON",
        folder: "TROPHIES",
        count: 3,
        columns: 3,
        pitch: [0.3252, 0.0],
    },
];
const TOKENS: usize = 1;

/// One icon.
#[derive(Clone, Debug)]
struct Icon {
    object: Object,
    kind: usize,
    /// Index in the unlock list.
    index: usize,
    /// Text id of its name.
    name: i32,
    model: String,
    owned: bool,
}

/// The screen.
#[derive(Default)]
pub struct Trophies {
    /// 0x59200c: the row with the focus; it stays for the whole session.
    row: Option<usize>,
    /// 0x592008: the icons have the focus, not the rows.
    inside: bool,
    /// 0x591fec: the icon with the focus.
    icon: Option<usize>,
    icons: Vec<Icon>,
    /// INFO_STRIP_AREA and the SCREEN of its file, where it waits.
    strip: Option<(Object, Object)>,
    /// 0x592148.
    strip_shown: bool,
}

const SCENE: &str = "3D_SCENE_AREA";
const FRAME: &str = "ICON_HIGHLIGHT";
/// How much lower the icons stand when they have the focus.
const LOWER: f32 = 0.510_416;
/// How far the title moves then.
const TITLE_MOVE: [f32; 2] = [0.473_438, 0.195_834];

impl Trophies {
    fn button(h: &Handle, kind: usize) -> Object {
        h.tree.get(KINDS[kind].button)
    }

    /// Icons of a kind, in order.
    fn of(&self, kind: usize) -> impl Iterator<Item = &Icon> {
        self.icons.iter().filter(move |i| i.kind == kind)
    }

    /// 0x4c6330, 0x4c6aa0: the first icon is the file's, the others are copies of it, each 0.1 s later than its neighbour.
    fn make_grid(h: &mut Handle, kind: &Kind) -> Vec<Object> {
        let root = h.tree.root();
        let first = h.tree.get(&format!("{}_1", kind.icon));
        h.hook_button(first);
        let mut icons = vec![first];
        let mut y = h.tree.end_fraction(first, 1);
        let rows = kind.count.div_ceil(kind.columns);
        for row in 0..rows {
            let mut x = h.tree.start_fraction(first, 0);
            let mut delay = h.tree.clock(first, Channel::Position).offset;
            for column in usize::from(row == 0)..kind.columns {
                let n = row * kind.columns + column;
                if n >= kind.count {
                    break;
                }
                let o = h.tree.copy_from(None, first, None);
                h.hook_button(o);
                h.tree.attach(o, Some(root));
                h.tree[o].id = Some(format!("{}_{}", kind.icon, n + 1));
                if column > 0 {
                    x = (r(x) + kind.pitch[0]).s();
                    delay = (r(delay) + 0.1f32).s();
                }
                h.tree.set_x(o, x);
                h.tree.set_y_end(o, y);
                h.tree.set_offset(o, delay);
                icons.push(o);
            }
            y = (r(y) + kind.pitch[1]).s();
        }
        for (n, &o) in icons.iter().enumerate() {
            let (row, column) = (n / kind.columns, n % kind.columns);
            let at = |row: usize, column: usize| Some(icons[row % rows * kind.columns + column % kind.columns]);
            h.tree[o].links[0] = at(row, column + kind.columns - 1);
            h.tree[o].links[1] = at(row, column + 1);
            if rows > 1 {
                h.tree[o].links[2] = at(row + rows - 1, column);
                h.tree[o].links[3] = at(row + 1, column);
            }
        }
        icons
    }

    /// 0x4c6dc0, 0x4c7b40: what stands where, with its picture.
    fn fill_grid(h: &mut Handle, number: usize, objects: Vec<Object>) -> Vec<Icon> {
        let kind = &KINDS[number];
        let items = cabinet(&h.cx.career.content, kind.item);
        let mut icons = Vec::new();
        for (object, index) in objects.into_iter().zip(items) {
            let content = &h.cx.career.content;
            let (name, model) = match kind.item {
                Item::Token => (content.cars[index].token_text, content.cars[index].token.clone()),
                Item::Shield => (theme_info(index as i32).0, shield_model(index as i32).to_owned()),
                Item::Cup => (content.cups[index - 1].text, content.cups[index - 1].model.clone()),
                _ => {
                    let (name, model) = trophy_info(index);
                    (name, model.to_owned())
                }
            };
            let picture = h.texture(&format!("GRAPHICS\\GAME\\{}\\{model}.PSD", kind.folder));
            h.tree.set_texture(object, Some(picture));
            icons.push(Icon {
                object,
                kind: number,
                index,
                name,
                model,
                owned: false,
            });
        }
        icons
    }

    /// 0x4c70a0.
    fn tint(&mut self, h: &mut Handle) {
        let slot = h.cx.career.current.unwrap_or(0);
        for icon in &mut self.icons {
            icon.owned = h.cx.career.unlocks.has(slot, KINDS[icon.kind].item, icon.index);
            let tint = if icon.owned { WHITE } else { rgba(150, 150, 150, 255) };
            h.tree.set_colour(icon.object, tint);
            h.tree.set_highlighted_colour(icon.object, tint);
        }
    }

    /// 0x4c5cd0, 0x4c65b0: a row got the focus; its icons drop in.
    fn show_kind(&mut self, h: &mut Handle, row: Object) {
        h.bar_to(row);
        let kind = (0..KINDS.len()).find(|&k| Self::button(h, k) == row).unwrap_or(TOKENS);
        for icon in &self.icons {
            h.tree.set_drawable(icon.object, false);
        }
        let shown: Vec<Object> = self.of(kind).map(|i| i.object).collect();
        for &o in &shown {
            h.tree.set_drawable(o, true);
            h.tree.restart(o);
        }
        // 0x4c79f0: the box behind them reaches four pixels over the first and the last row
        let (first, last) = (
            shown[0],
            shown[(KINDS[kind].count - 1) / KINDS[kind].columns * KINDS[kind].columns],
        );
        let y = h.tree.end_fraction(last, 1);
        let bottom = (r(h.tree.size_fraction(last, 1)) + y).s();
        let top = h.tree.end_fraction(first, 1);
        let margin = r(4.0) / Real::int(h.tree.screen[1]);
        let y = (r(top) - margin).s();
        let height = (margin + bottom - y).s();
        let o = h.tree.get("TROPHY_BKGND");
        h.tree.set_y(o, y);
        h.tree.set_height(o, height);
        self.row = Some(kind);
    }

    /// 0x4c6910: the icons travel to the lower or the upper place.
    fn move_icons(&self, h: &mut Handle, kind: usize, down: bool) {
        for icon in self.of(kind) {
            let y = h.tree.end_fraction(icon.object, 1);
            let to = (r(y) + if down { LOWER } else { -LOWER }).s();
            h.tree.set_y_end(icon.object, to);
            if !down {
                h.tree.set_y_start(icon.object, (r(to) + -1.0f32).s());
            }
            h.tree.restart(icon.object);
        }
    }

    /// The rows go or come; title and box change their places (0x4c74f0, 0x4c76b0).
    fn move_page(&self, h: &mut Handle, down: bool) {
        for kind in 0..KINDS.len() {
            let o = Self::button(h, kind);
            h.tree.set_drawable(o, !down);
        }
        h.show_ids(&["MENUBAR"], !down);
        let title = h.tree.get("TITLE");
        let way = |v: f32| if down { v } else { -v };
        let x = (r(h.tree.end_fraction(title, 0)) + way(TITLE_MOVE[0])).s();
        h.tree.set_x(title, x);
        let y = (r(h.tree.end_fraction(title, 1)) + way(TITLE_MOVE[1])).s();
        h.tree.set_y(title, y);
        h.tree.set_justify(title, if down { 1 } else { 2 });
        if !down {
            h.tree.set_text_id(title, 0x24e);
        }
        let o = h.tree.get("TROPHY_BKGND");
        let y = (r(h.tree.end_fraction(o, 1)) + way(LOWER)).s();
        h.tree.set_y(o, y);
    }

    /// 0x4c5d40: the rows are gone, the icons get the focus.
    fn enter(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.animate(root, true);
        h.restore_focus_look();
        h.ctl.handles_back = true;
        let kind = self.row.unwrap_or(TOKENS);
        self.move_page(h, true);
        self.move_icons(h, kind, true);
        let icons: Vec<Object> = self.of(kind).map(|i| i.object).collect();
        self.set_focus(icons[0], h);
        // the end of the first row, although the second one takes as long
        h.on_arrival(icons[KINDS[kind].columns - 1], true);
    }

    /// 0x4c5de0: back to the rows.
    fn leave(&mut self, h: &mut Handle) {
        h.ctl.handles_back = false;
        self.inside = false;
        let kind = self.row.unwrap_or(TOKENS);
        if let Some(i) = self.icon.take() {
            self.hide_strip(h);
            if self.icons[i].owned {
                Self::swell(h, self.icons[i].object, false);
                Self::free_model(h);
            }
        }
        if let Some(last) = self.of(kind).nth(KINDS[kind].columns - 1).map(|i| i.object) {
            h.on_arrival(last, false);
        }
        let scene = h.tree.get(SCENE);
        h.view(scene).notify = false;
        self.move_page(h, false);
        self.move_icons(h, kind, false);
        h.show_ids(&[FRAME], false);
        let row = Self::button(h, kind);
        self.set_focus(row, h);
    }

    /// 0x4c6c60: two pixels more, or less, on each side.
    fn swell(h: &mut Handle, o: Object, on: bool) {
        for (axis, one) in h.pixels(2.0).into_iter().enumerate() {
            let at = h.tree.end_fraction(o, axis);
            let size = h.tree.size_fraction(o, axis);
            let both = (r(one) * 2.0).s();
            let (at, size) = if on {
                ((r(at) - one).s(), (r(size) + both).s())
            } else {
                ((r(at) + one).s(), (r(size) - both).s())
            };
            if axis == 0 {
                h.tree.set_x(o, at);
                h.tree.set_width(o, size);
            } else {
                h.tree.set_y(o, at);
                h.tree.set_height(o, size);
            }
        }
    }

    /// 0x4a6c30 leaves the callback that turns the model.
    fn free_model(h: &mut Handle) {
        let scene = h.tree.get(SCENE);
        let notify = h.view(scene).notify;
        h.attach_view(scene).notify = notify;
    }

    /// 0x4c5f10: an icon got the focus.
    fn show_icon(&mut self, h: &mut Handle, object: Object) {
        if let Some(i) = self.icon.filter(|&i| self.icons[i].owned) {
            Self::swell(h, self.icons[i].object, false);
        }
        let Some(i) = self.icons.iter().position(|i| i.object == object) else {
            return;
        };
        self.icon = Some(i);
        let icon = self.icons[i].clone();
        let title = h.tree.get("TITLE");
        h.tree.set_text_id(title, icon.name);
        let frame = h.tree.get(FRAME);
        if icon.owned {
            self.hide_strip(h);
            Self::swell(h, object, true);
            h.tree.set_colour(frame, rgba(255, 255, 0, 255));
            Self::show_model(h, &icon);
        } else {
            self.show_strip(h);
            h.tree.set_colour(frame, rgba(255, 0, 0, 255));
            Self::free_model(h);
        }
        for (axis, one) in h.pixels(2.0).into_iter().enumerate() {
            let at = (r(h.tree.end_fraction(object, axis)) - one).s();
            let size = (r(one) * 2.0 + h.tree.size_fraction(object, axis)).s();
            if axis == 0 {
                h.tree.set_x(frame, at);
                h.tree.set_width(frame, size);
            } else {
                h.tree.set_y(frame, at);
                h.tree.set_height(frame, size);
            }
        }
    }

    /// 0x4c5fcf, 0x4c77f0: the model comes in from the right, as far away as it is large, seen from above.
    fn show_model(h: &mut Handle, icon: &Icon) {
        const DEGREE: f32 = 0.017_453_292;
        const SHADE: u32 = rgba(170, 170, 170, 255);
        let token = KINDS[icon.kind].item == Item::Token;
        let extent = h.extent(&icon.model);
        let scene = h.tree.get(SCENE);
        let new = h.load_view(scene, set_of(&icon.model), &icon.model);
        let v = h.view(scene);
        v.light_direction[0] = 15.0;
        (v.ambient, v.light) = (SHADE, SHADE);
        v.translation[0] = 10.0;
        if !new {
            // a key that led nowhere: the model that is there slides in again
            return;
        }
        // 0x4c77f0, when the model is made
        v.light_direction[1] = 130.0;
        let Some(e) = extent else { return };
        let height = e.h.s();
        let sides = [(e.w * 2.5f32).s(), (e.h * 2.75f32).s(), (e.depth * 2.5f32).s()];
        let mut far = if sides[0] > sides[1] { sides[0] } else { sides[1] };
        if far <= sides[2] {
            far = sides[2];
        }
        let m = Mat::from_angles((r(180.0) * DEGREE).s(), (r(-30.0) * DEGREE).s(), 0.0, Vec3::ZERO);
        v.camera_rotation = [180.0, -30.0, 0.0];
        v.camera = [m.forward.x, m.forward.y, m.forward.z].map(|f| (r(f) * -far).s());
        v.translation[1] = if icon.model == "CMP_GT" { 1.5 } else { 0.0 };
        if token {
            v.rotation[2] = 180.0;
            v.translation[1] = (r(height) * 3.0f32 * m.up.y).s();
            v.translation[2] = (r(height) * 3.0f32 * m.up.z).s();
        }
        v.centred = true;
        v.rotation[0] = if token { -130.0 } else { -40.0 };
    }

    /// 0x4cff20.
    fn show_strip(&mut self, h: &mut Handle) {
        let Some((area, _)) = self.strip else { return };
        h.tree.set_y(area, -(r(0.5) - 0.239_583f32).s());
        let root = h.tree.root();
        if h.tree.parent(area) != Some(root) {
            h.tree.attach(area, Some(root));
        }
        for (id, text) in [("INFS_TITLE", 0x1d3), ("INFS_TEXT", 0x59a)] {
            let o = h.tree.find_from(area, id).expect("a text of the strip");
            let text = h.word(text);
            h.tree.set_text(o, text);
        }
        h.tree.restart(area);
        self.strip_shown = true;
    }

    /// 0x4cffa0.
    fn hide_strip(&mut self, h: &mut Handle) {
        let Some((area, home)) = self.strip.filter(|_| self.strip_shown) else {
            return;
        };
        h.tree.attach(area, Some(home));
        for id in ["INFS_TITLE", "INFS_TEXT"] {
            let o = h.tree.find_from(area, id).expect("a text of the strip");
            h.tree.set_text(o, "");
        }
        self.strip_shown = false;
    }
}

impl Screen for Trophies {
    fn file(&self) -> &'static str {
        "UI/TROPH.UI"
    }

    /// 0x4c5b80.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        for i in 0..KINDS.len() {
            let o = Self::button(h, i);
            h.hook_button(o);
            h.tree[o].item = i as i32 + 1;
        }
        for i in [TOKENS, 0, 2, 3] {
            let objects = Self::make_grid(h, &KINDS[i]);
            let icons = Self::fill_grid(h, i, objects);
            self.icons.extend(icons);
        }
        let scene = h.tree.get(SCENE);
        h.attach_view(scene);
        // 0x4cfec0: a file of its own that this page lends its strip from
        let assets = h.tree.assets.clone();
        let home = h.tree.run_script(h.files, &assets, "UI\\INFST.UI", None);
        self.strip = home.ok().flatten().and_then(|home| {
            let area = h.tree.find_from(home, "INFO_STRIP_AREA")?;
            Some((area, home))
        });
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4c5c00
            Event::Show => {
                let row = Self::button(h, self.row.unwrap_or(TOKENS));
                self.set_focus(row, h);
                h.show_standard(0x24e, true, true);
                self.set_focus(row, h);
                self.tint(h);
                let scene = h.tree.get(SCENE);
                let v = h.view(scene);
                (v.ambient, v.light) = ([rgba(200, 200, 200, 255); 2]).into();
                v.light_direction[1] = 130.0;
            }
            Event::Hide => {
                if self.inside {
                    self.leave(h);
                }
            }
            // 0x4c5cd0, 0x4c5f10: a key that leads nowhere comes here too
            Event::Focus(o) | Event::Direction(o, _) => {
                if self.inside && self.icons.iter().any(|i| i.object == o) {
                    self.show_icon(h, o);
                } else {
                    self.show_kind(h, o);
                }
            }
            // 0x4c5d00
            Event::Activate(o) if !self.inside => {
                h.tree.release(o);
                self.inside = true;
                let kind = self.row.unwrap_or(TOKENS);
                // 0x4c68a0: they stay where they are while the page leaves
                for icon in self.of(kind) {
                    let y = h.tree.end_fraction(icon.object, 1);
                    h.tree.set_y_start(icon.object, y);
                }
                h.ctl.deferred = true;
                h.accept_transition();
            }
            Event::Deferred => self.enter(h),
            Event::Back => self.leave(h),
            // 0x4c7ae0: the last icon is there
            Event::AnimationEnd(o, _) => {
                h.on_arrival(o, false);
                h.show_ids(&[FRAME], true);
                let scene = h.tree.get(SCENE);
                h.view(scene).notify = true;
            }
            // 0x4c79c0: a new model slides in half a unit with each picture, then it turns
            Event::ViewDrawn(area) => {
                let turn = r(h.cx.dt) * 10.0f32;
                let v = h.view(area);
                if v.translation[0] > 0.0 {
                    v.translation[0] = (r(v.translation[0]) + -0.5f32).s();
                } else {
                    v.rotation[0] = (turn + v.rotation[0]).s();
                }
            }
            _ => {}
        }
    }
}
