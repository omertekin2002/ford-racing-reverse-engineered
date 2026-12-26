//! REWARDS (`REWRD.UI`, module 0x3b, 0x4c04b0 .. 0x4c27c0): one item that was won, or two to choose from.
//!
//! With the shipped REWARD.DAT only tokens, shields, cups and trophies come: everything else is open from the start.

use super::model::set_of;
use super::{EMBLEM, WHITE, cup_picture, mode_picture, text};
use crate::engine::loader::Request;
use crate::engine::tree::{Animation, Callback, Channel, Look, Object, rgba};
use crate::engine::{Event, Handle, Screen, Side, Texture, View3d, colours};
use fr3_base::r;
use fr3_career::challenge::{shield_model, theme_info};
use fr3_career::details::trophy_info;
use fr3_career::race_setup::{challenge_file, read_race_file};
use fr3_career::rewards::Reward;
use fr3_career::unlock::Item;

/// The screen.
#[derive(Default)]
pub struct Rewards {
    /// 0x8da85c: which of two rewards is chosen.
    choice: usize,
    /// 0x591f18: there are two.
    choosing: bool,
    /// 0x591f3c: colour changes of the title.
    blinks: u8,
    /// Pictures that come with the first drawing of GRAPHIC_1.
    waiting: Option<Waiting>,
    /// 0x591f08, 0x591f0c: their files.
    files: Option<Request>,
    /// 0x591ef8: ribbon of a track.
    ribbon: Option<Texture>,
}

/// What GRAPHIC_1 waits for.
#[derive(Clone, Debug)]
enum Waiting {
    /// 0x4c25a0.
    Cup(usize),
    /// 0x4c2210.
    Challenges(Vec<usize>),
    /// 0x4c1ef0.
    Track(usize),
}

const BAR: &str = "SELECT_BAR";
const TITLE: &str = "TITLE_TEXT";
const NAME: &str = "REWARD_NAME";
const SCENE: &str = "SCENE_AREA_1";
const GRAPHICS: [&str; 6] = [
    "GRAPHIC_1",
    "GRAPHIC_2",
    "GRAPHIC_3",
    "GRAPHIC_4",
    "GRAPHIC_5",
    "GRAPHIC_6",
];

/// 0x51d890.
fn speech(kind: Item) -> u16 {
    match kind {
        Item::Car => 0xd1,
        Item::Challenge => 0xd2,
        Item::Competition => 0xd3,
        Item::Cup => 0xd4,
        Item::GameMode => 0xdd,
        Item::Liveries => 0xda,
        Item::Movie => 0xdb,
        Item::PicturePack => 0xdc,
        Item::Shield => 0xde,
        Item::Token => 0xdf,
        Item::Track => 0xe0,
        Item::Trophy => 0xe1,
    }
}

impl Rewards {
    /// 0x4c07e0: nothing is there yet.
    fn clear(&mut self, h: &mut Handle) {
        const LINE: f32 = 0.302_083;
        let bar = h.tree.get("TITLE_BAR");
        h.tree.set_y_start(bar, LINE);
        h.tree.set_y_end(bar, LINE);
        let title = h.tree.get(TITLE);
        h.tree.set_text(title, "");
        h.on_arrival(bar, true);
        let name = h.tree.get(NAME);
        h.tree.set_drawable(title, false);
        h.tree.set_y_start(title, LINE);
        h.tree.set_y_end(title, LINE);
        h.tree.set_y_start(name, 0.358_333);
        h.tree.set_y_end(name, 0.358_333);
        h.tree.set_drawable(name, true);
        h.tree.set_text(name, "");
        h.show_ids(&["CHALL_BUTTON_1", "CHALL_BUTTON_2"], false);
        let scene = h.tree.get(SCENE);
        h.attach_view(scene);
        h.tree.set_drawable(scene, false);
        for (i, id) in GRAPHICS.into_iter().enumerate() {
            let o = h.tree.get(id);
            h.tree.set_texture(o, None);
            h.tree[o].on_draw = Callback::None;
            if i < 5 {
                h.tree.set_colour_start(o, WHITE);
                h.tree.set_colour_end(o, WHITE);
            }
            h.tree[o].autosize = false;
            h.tree.set_clear(o, false);
            h.tree.set_drawable(o, false);
        }
        h.show_ids(&["CHALL_DESC_1", "CHALL_DESC_2"], false);
        (self.waiting, self.ribbon, self.choosing) = (None, None, false);
        let root = h.tree.root();
        h.select_bar(root, root, Side::Centre);
        h.show_ids(&[BAR], false);
        h.show_ids(&["VERTICAL_BOTTOM_BAR"], true);
    }

    fn write(h: &mut Handle, id: &str, text: i32) {
        let text = h.word(text);
        let o = h.tree.get(id);
        h.tree.set_text(o, text);
    }

    /// 0x4c0da0.
    fn contents(&mut self, h: &mut Handle) {
        self.choice = 0;
        match (h.cx.flow.reward, h.cx.flow.other_reward) {
            (Some(a), Some(b)) => {
                self.item(h, 0, false, a);
                self.item(h, 1, false, b);
                self.choosing = true;
            }
            (Some(one), None) => {
                self.item(h, 0, true, one);
                h.speech(speech(one.kind));
            }
            (None, Some(one)) => {
                self.item(h, 0, true, one);
                self.choice = 1;
                h.speech(speech(one.kind));
            }
            (None, None) => {}
        }
    }

    /// 0x4c0eb0.
    fn item(&mut self, h: &mut Handle, side: usize, alone: bool, reward: Reward) {
        let content = &h.cx.career.content;
        let i = reward.index;
        match reward.kind {
            // 0x4c0fd0, 0x4c1d30
            Item::Car => {
                let (name, model) = (content.cars[i].text, content.cars[i].model.clone());
                let livery = h.livery(0, i);
                Self::titles(h, 0x4b7, name);
                let v = Self::scene(h, format!("3DDATA/CARS/{}", model.to_ascii_uppercase()), &model);
                v.livery = Some(livery);
                v.camera = [0.0, 1.9, -7.3];
                v.camera_rotation[1] = -4.5;
                v.rotation[0] = 151.6;
            }
            Item::Challenge => self.challenge(h, side, alone, i),
            // 0x4c1440
            Item::Competition => {
                Self::titles(h, 0x4c0, content.cups[i - 1].text);
                let o = h.tree.get("GRAPHIC_1");
                h.tree[o].autosize = true;
                self.wait(h, Waiting::Cup(i - 1));
                h.tree.set_width(o, 0.095);
                h.tree.set_height(o, 0.175);
                let root = h.tree.root();
                h.centre_on(o, root);
                h.tree.set_drawable(o, true);
                h.tree.set_clear(o, true);
            }
            // 0x4c1ab0
            Item::Cup => {
                let (name, model) = (content.cups[i - 1].text, content.cups[i - 1].model.clone());
                Self::titles(h, 0x573, name);
                Self::trophy(h, &model);
            }
            // 0x4c1250
            Item::GameMode => {
                let mode = content.mode(i as i32);
                let (name, icon) = (mode.text, mode_picture(&mode.icon));
                Self::titles(h, 0x4b9, name);
                let picture = h.texture(&icon);
                let o = h.tree.get("GRAPHIC_1");
                h.tree.set_texture(o, Some(picture));
                h.tree.set_colour_start(o, EMBLEM);
                h.tree.set_colour_end(o, EMBLEM);
                h.tree.set_width(o, 0.131_25);
                h.tree.set_height(o, 0.175);
                let root = h.tree.root();
                h.centre_on(o, root);
                h.tree.set_drawable(o, true);
            }
            // 0x4c1b60
            Item::Liveries => {
                let name = content.cars[i].text;
                Self::titles(h, 0x4ba, name);
                let scene = h.tree.get(SCENE);
                h.show_view(scene, "3DDATA/MISC", "paint_can");
                let v = Self::turning(h);
                v.camera[2] = -4.780_015;
                v.camera_rotation = [0.4, 14.8, 0.0];
                (v.ambient, v.light) = (PALE, PALE);
                v.centred = false;
                v.rotation[0] = 160.7;
            }
            // 0x4c1c60
            Item::Shield => {
                Self::titles(h, 0x4c5, theme_info(i as i32).0);
                Self::trophy(h, shield_model(i as i32));
            }
            // 0x4c1390, 0x4c1d70
            Item::Token => {
                let (name, model) = (content.cars[i].token_text, content.cars[i].token.clone());
                Self::titles(h, 0x4bc, name);
                let v = Self::scene(h, set_of(&model), &model);
                v.camera = [0.0, 0.437, -12.17];
                v.camera_rotation[1] = 3.6;
                v.rotation = [40.5, 0.0, 180.0];
                (v.ambient, v.light) = (TROPHY_SHADE, TROPHY_SHADE);
                v.light_direction[0] = 30.0;
            }
            Item::Track => {
                Self::titles(h, 0x4b8, content.tracks[i].text);
                self.track(h, i);
            }
            // 0x4c19a0
            Item::Trophy => {
                let (name, model) = trophy_info(i);
                Self::titles(h, 0x4c3, name);
                Self::trophy(h, model);
            }
            // the original stops with a message: no goal can give them
            Item::Movie | Item::PicturePack => {}
        }
    }

    fn titles(h: &mut Handle, title: i32, name: i32) {
        Self::write(h, TITLE, title);
        Self::write(h, NAME, name);
    }

    /// The model area with a model of its own.
    fn scene<'h>(h: &'h mut Handle, set: String, shape: &str) -> &'h mut View3d {
        let scene = h.tree.get(SCENE);
        h.load_view(scene, set, shape);
        Self::turning(h)
    }

    /// The model area, whose model turns (0x4c1ed0).
    fn turning<'h>(h: &'h mut Handle) -> &'h mut View3d {
        let o = h.tree.get(SCENE);
        h.tree.set_drawable(o, true);
        let v = h.view(o);
        v.notify = true;
        v
    }

    /// 0x4c1de0: a shield, cup or trophy, as far away as it is large.
    fn trophy(h: &mut Handle, model: &str) {
        let extent = h.extent(model);
        let v = Self::scene(h, set_of(model), model);
        (v.ambient, v.light) = (TROPHY_SHADE, TROPHY_SHADE);
        v.light_direction[0] = 30.0;
        v.rotation[0] = 133.0;
        v.camera_rotation[1] = 15.2;
        if let Some(e) = extent {
            let [width, depth] = [e.w, e.depth].map(|v| (v * 2.185_387f32).s());
            let side = if width > depth { width } else { depth };
            let by_height = (r(e.h.s()) * 3.243_629f32).s();
            v.camera[2] = -(if side > by_height { side } else { by_height });
        }
    }

    fn wait(&mut self, h: &mut Handle, what: Waiting) {
        let files = if matches!(what, Waiting::Cup(_)) {
            1
        } else {
            // 0x4c114d, 0x4c185f
            h.ctl.loader.step(false);
            2
        };
        self.files = Some(h.ctl.loader.request(files));
        self.waiting = Some(what);
        let o = h.tree.get("GRAPHIC_1");
        h.tree[o].on_draw = Callback::Screen;
    }

    fn put(h: &mut Handle, id: &str, at: [f32; 2], size: Option<[f32; 2]>) {
        let o = h.tree.get(id);
        if let Some([w, height]) = size {
            h.tree.set_width(o, w);
            h.tree.set_height(o, height);
        }
        h.tree.set_x(o, at[0]);
        h.tree.set_y(o, at[1]);
    }

    /// 0x4c10a0: ribbon and picture of a track.
    fn track(&mut self, h: &mut Handle, track: usize) {
        self.wait(h, Waiting::Track(track));
        Self::put(h, "GRAPHIC_1", [0.334_375, 0.414_583], Some([0.195_312_5, 0.262_501]));
        Self::put(h, "GRAPHIC_2", [0.548_437, 0.420_833], Some([0.118_75, 0.256_25]));
        let o = h.tree.get("GRAPHIC_1");
        h.tree.set_drawable(o, true);
        h.tree.set_clear(o, true);
    }

    /// 0x4c1570: car, track and mode of a challenge. Two to choose from stand side by side.
    fn challenge(&mut self, h: &mut Handle, side: usize, alone: bool, car: usize) {
        const SIZES: [[f32; 2]; 3] = [[0.140_625, 0.133_33], [0.070_312_5, 0.133_33], [0.125, 0.166_66]];
        const ALONE: [[f32; 2]; 3] = [[0.278_125, 0.427_083], [0.589_061, 0.427_083], [0.439_063, 0.416_665]];
        const LEFT: [[f32; 2]; 3] = [[0.068_75, 0.470_833], [0.359_375, 0.470_833], [0.215_625, 0.460_415]];
        const RIGHT: [[f32; 2]; 3] = [[0.792_184, 0.470_833], [0.568_752, 0.470_833], [0.656_25, 0.460_415]];
        let places = match (side, alone) {
            (0, true) => ALONE,
            (0, false) => LEFT,
            _ => RIGHT,
        };
        if side == 0 {
            Self::write(h, TITLE, if alone { 0x4be } else { 0x4bf });
            let (button, description, width) = if alone {
                ([0.296_875, 0.3625], [0.267_188, 0.602_081], 0.470_313)
            } else {
                ([0.116_430_5, 0.377_197], [0.104_736, 0.643_75], 0.354_688)
            };
            Self::put(h, "CHALL_BUTTON_1", button, None);
            Self::put(h, "CHALL_DESC_1", description, None);
            let o = h.tree.get("CHALL_DESC_1");
            h.tree.set_width(o, width);
            self.choice = 0;
            if !alone {
                self.mark(h);
                h.show_ids(&[BAR], true);
                h.show_ids(&["VERTICAL_BOTTOM_BAR"], false);
            }
            self.wait(h, Waiting::Challenges(vec![car]));
            h.show_ids(&[NAME], false);
        } else if let Some(Waiting::Challenges(cars)) = &mut self.waiting {
            cars.push(car);
        }
        for (i, id) in GRAPHICS[3 * side..3 * side + 3].iter().enumerate() {
            Self::put(h, id, places[i], Some(SIZES[i]));
        }
        let icon = h.tree.get(GRAPHICS[3 * side + 2]);
        h.tree.set_colour(icon, EMBLEM);
        h.show_ids(&GRAPHICS[3 * side..3 * side + 3], true);
        for id in &GRAPHICS[3 * side..3 * side + 3] {
            let o = h.tree.get(id);
            h.tree.set_clear(o, true);
        }
    }

    /// 0x4c21b0: the bar goes to the challenge that is chosen.
    fn mark(&self, h: &mut Handle) {
        let ring = h.tree.get("BAR_PULSE");
        h.tree.set_animation(ring, Animation::Loop);
        let root = h.tree.root();
        let (button, side) = if self.choice == 0 {
            ("CHALL_BUTTON_1", Side::Left)
        } else {
            ("CHALL_BUTTON_2", Side::Right)
        };
        let button = h.tree.get(button);
        h.select_bar(root, button, side);
    }

    /// The pictures are loaded.
    fn loaded(&mut self, h: &mut Handle, o: Object) {
        if self.files.is_some_and(|f| !h.ctl.loader.is_loaded(f)) {
            return;
        }
        match self.waiting.clone() {
            Some(Waiting::Cup(cup)) => {
                h.tree[o].on_draw = Callback::None;
                let icon = cup_picture(&h.cx.career.content.cups[cup].icon);
                let picture = h.texture(&icon);
                h.tree.set_texture(o, Some(picture));
                h.tree.set_clear(o, false);
                h.tree.set_colour(o, EMBLEM);
            }
            Some(Waiting::Challenges(cars)) => self.challenge_pictures(h, &cars),
            // 0x4c1ef0, 0x4c2040
            Some(Waiting::Track(track)) => {
                if self.ribbon.is_none() {
                    let icon = h.cx.career.content.tracks[track].icon.clone();
                    self.ribbon = Some(h.texture(&format!("GRAPHICS\\GAME\\RIBBONS\\{icon}.PSD")));
                    let picture = h.texture(&format!("GRAPHICS\\GAME\\TRACKS\\{icon}.PSD"));
                    let second = h.tree.get("GRAPHIC_2");
                    h.tree.set_texture(second, Some(picture));
                    h.tree.set_drawable(second, true);
                }
                if let Some(ribbon) = self.ribbon {
                    h.picture_over(o, ribbon, WHITE);
                }
            }
            None => {}
        }
    }

    /// 0x4c2210.
    fn challenge_pictures(&mut self, h: &mut Handle, cars: &[usize]) {
        let archive = h.cx.career.challenges_won(1);
        for (side, &car) in cars.iter().enumerate() {
            let content = &h.cx.career.content;
            let race = (h.files)(&challenge_file(content, car))
                .and_then(|text| read_race_file(content, &text).ok())
                .unwrap_or_default();
            let (track, mode) = (&content.tracks[race.track], content.mode(race.mode));
            let line = format!(
                "{}\n{}",
                h.labelled(text::TRACK, h.tree.texts.get(track.text)),
                h.labelled(0xc6, h.tree.texts.get(mode.text))
            );
            let name = content.cars[car].short_text;
            let own = content.cars[car].liveries.first().map_or("", |l| l.picture.as_str());
            let pictures = [
                format!("GRAPHICS\\GAME\\CHALL\\RWD{archive}\\{own}.PSD"),
                format!("GRAPHICS\\GAME\\TRACKS\\{}.PSD", track.icon),
                mode_picture(&mode.icon),
            ];
            for (id, picture) in GRAPHICS[3 * side..].iter().zip(pictures) {
                let picture = h.texture(&picture);
                let o = h.tree.get(id);
                h.tree.set_texture(o, Some(picture));
            }
            let description = format!("CHALL_DESC_{}", side + 1);
            let button = format!("CHALL_BUTTON_{}", side + 1);
            h.show_ids(&[&description], true);
            let o = h.tree.get(&description);
            h.tree.set_text(o, line);
            Self::write(h, &button, name);
            h.show_ids(&[&button], true);
        }
        for id in GRAPHICS {
            let o = h.tree.get(id);
            h.tree.set_clear(o, false);
        }
        let first = h.tree.get("GRAPHIC_1");
        h.tree[first].on_draw = Callback::None;
    }

    /// 0x4c2650: the title blinks when its bar is open. **Nobody sees it**: the text comes later.
    fn start_blinking(h: &mut Handle, bar: Object) {
        let title = h.tree.get(TITLE);
        h.tree.set_drawable(title, true);
        h.tree.set_look_font_colour_start(title, Look::Normal, EMBLEM);
        h.tree.set_look_font_colour_end(title, Look::Normal, colours::ACCEPTED);
        h.tree.clock_mut(title, Channel::Colour).animation = Animation::Loop;
        h.tree.restart_channel(title, Channel::Colour);
        h.on_arrival(title, true);
        h.on_arrival(bar, false);
    }

    /// 0x4c2700.
    fn blink(&mut self, h: &mut Handle, title: Object) {
        self.blinks += 1;
        if self.blinks < 2 {
            h.tree.set_look_font_colour_end(title, Look::Normal, EMBLEM);
            h.tree
                .set_look_font_colour_start(title, Look::Normal, colours::ACCEPTED);
        } else {
            self.blinks = 0;
            h.tree.set_font_colour(title, colours::LIGHT_FOCUS);
            h.on_arrival(title, false);
        }
    }
}

/// Light of a can of paint, ambient and directional.
const PALE: u32 = rgba(200, 200, 200, 255);
/// Light of what is won, ambient and directional.
const TROPHY_SHADE: u32 = rgba(170, 170, 170, 255);

impl Screen for Rewards {
    fn file(&self) -> &'static str {
        "UI/REWRD.UI"
    }

    /// 0x4c04b0.
    fn load(&mut self, h: &mut Handle) {
        h.hook_both();
        let scene = h.tree.get(SCENE);
        h.attach_view(scene);
        let title_bar = h.tree.get("TITLE_BAR");
        h.on_arrival(title_bar, true);
        let bar = h.tree.get(BAR);
        h.hook_button(bar);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            // 0x4c0680
            Event::Show => {
                h.show_plain(true);
                let root = h.tree.root();
                h.tree.restart(root);
                self.choice = 0;
                self.clear(h);
                let bar = h.tree.get(BAR);
                h.on_arrival(bar, true);
                self.set_focus(bar, h);
                h.ctl.handles_back = true;
            }
            Event::Hide => h.ctl.handles_back = false,
            Event::AnimationEnd(o, _) => match h.tree[o].id.as_deref() {
                // 0x4c06e0
                Some(BAR) => {
                    if !h.ctl.loader.is_idle() {
                        return;
                    }
                    h.on_arrival(o, false);
                    self.contents(h);
                }
                Some(TITLE) => self.blink(h, o),
                _ => Self::start_blinking(h, o),
            },
            // 0x4c0760
            Event::Direction(_, code) if self.choosing => {
                if code == 3 && self.choice == 0 {
                    self.choice = 1;
                }
                if code == 2 {
                    self.choice = 0;
                }
                self.mark(h);
            }
            // 0x4c0700: not before the contents are there
            Event::Activate(o) => {
                if h.tree.clock(o, Channel::Position).end == Callback::None {
                    h.put_number(0x45, self.choice as i32);
                    h.done();
                    self.clear(h);
                }
            }
            Event::Draw(o) => self.loaded(h, o),
            // 0x4c1ed0
            Event::ViewDrawn(area) => {
                let turn = r(h.cx.dt) * 10.0f32;
                let yaw = &mut h.view(area).rotation[0];
                *yaw = (turn + *yaw).s();
            }
            _ => {}
        }
    }
}
