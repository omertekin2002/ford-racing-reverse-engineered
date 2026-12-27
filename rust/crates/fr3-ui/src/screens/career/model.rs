//! 3D models of the pages, thumbnails, and other looks into the content that several pages share.

use super::cut;
use crate::engine::tree::{Look, Object};
use crate::engine::{Handle, Texture, colours};
use fr3_api::ui2d::Argb;
use fr3_base::{Real, Vec3, r};
use fr3_career::content::class_info;
use fr3_career::race_setup::{Race, challenge_file, read_race_file};
use fr3_formats::scene::{parse_3dobjdb, parse_bininfo};
use fr3_formats::xbx::{XbxVertexOptions, parse_xbx};
use fr3_sim::effects::files::car_model;
use fr3_sim::track::ground::TrackFiles;

/// The set of the models of the menus with this name, for [`crate::engine::View3d::set`]. Set and shape have one name.
pub(super) fn set_of(name: &str) -> String {
    format!("3DDATA/UI/{}", name.to_ascii_uppercase())
}

/// Extent of a shape's box in x, y and z (0x43e360).
#[derive(Clone, Copy, Debug)]
pub(super) struct Extent {
    pub w: Real,
    pub h: Real,
    pub depth: Real,
}

impl Handle<'_, '_> {
    /// 0x43d660, 0x43e360: how large the shape of a set is, whose name both have.
    pub(super) fn extent(&self, name: &str) -> Option<Extent> {
        let read = |file: &str| (self.files)(&format!("{}/{file}", set_of(name)));
        let (info, scene) = (read("BININFO.BIN")?, read("3DOBJDB.BIN")?);
        let (slots, vertices) = (read("3DOBJS.XBX")?, read("3DOBJSP.XBX")?);
        let info = parse_bininfo(&info).ok()?;
        let scene = parse_3dobjdb(&scene, Some(&info)).ok()?;
        let meshes = parse_xbx(&slots, &vertices, XbxVertexOptions::default()).ok()?;
        let model = car_model(&TrackFiles {
            name,
            info: &info,
            scene: &scene,
            meshes: &meshes,
            textures: &[],
        })?;
        let (a, b): (Vec3, Vec3) = (model.box_min, model.box_max);
        Some(Extent {
            w: r(b.x) - a.x,
            h: r(b.y) - a.y,
            depth: r(b.z) - a.z,
        })
    }

    /// 0x4d1b90: the race file of a car's challenge.
    pub(super) fn challenge_race(&self, car: usize) -> Race {
        let content = &self.cx.career.content;
        (self.files)(&challenge_file(content, car))
            .and_then(|text| read_race_file(content, &text).ok())
            .unwrap_or_default()
    }

    /// 0x4a5140: the picture of a car in the livery that player 2 chose last, although only player 1 sees these pages
    /// (0x4ac8c8).
    pub(super) fn thumbnail(&self, car: usize) -> Option<Texture> {
        let record = &self.cx.career.content.cars[car];
        let letter = self.livery(1, car);
        let line = record.liveries.iter().find(|l| l.letter == letter)?;
        Some(self.texture(&format!("GRAPHICS\\GAME\\MATRIX\\{}.PSD", line.picture)))
    }

    /// 0x4a20c0: the livery that a player, 0 or 1, chose last for a car.
    pub(super) fn livery(&self, player: usize, car: usize) -> u8 {
        let profile = self.cx.career.profile();
        profile.and_then(|p| p.liveries[player].get(car).copied()).unwrap_or(0)
    }

    /// Text id of the name of a class (0x590b20).
    pub(in crate::screens) fn class_text(&self, class: i32) -> i32 {
        self.tree.texts.find(class_info(class).text).unwrap_or(0)
    }

    /// After an accept transition the object with the focus gets the end of its two highlighted colours back.
    pub(super) fn restore_focus_look(&mut self) {
        if let Some(o) = self.focus() {
            self.tree.set_look_font_colour_end(o, Look::Highlighted, colours::FOCUS);
            self.tree.set_look_colour_end(o, Look::Highlighted, colours::FLASH);
        }
    }

    /// 0x421520: a picture over the box of an object, from its start fractions.
    pub(super) fn picture_over(&mut self, o: Object, picture: Texture, colour: Argb) {
        let edges = [0, 1].map(|axis| {
            let extent = Real::int(self.tree.screen[axis]);
            let near = self.tree.start_fraction(o, axis);
            let far = (r(self.tree.size_fraction(o, axis)) + near).s();
            [(extent * near).s(), (extent * far).s()]
        });
        let [[x0, x1], [y0, y1]] = edges;
        self.picture(picture, [x0, y0, x1, y1], colour);
    }

    /// 0x4a1520: level of the race: that of the cup in progress, else that of the profile.
    pub(super) fn level(&self) -> i32 {
        let career = &*self.cx.career;
        if (self.cx.flow.flow, self.cx.flow.single_type) == (2, 1)
            && let Some(cup) = career.cup().and_then(|c| c.record(&career.content))
        {
            return cup.level;
        }
        career.profile().map_or(1, |p| p.level)
    }

    /// 0x8e3550, the clock of the few things here that do not run with the frame time.
    pub(super) fn tick_dt(&self) -> f32 {
        self.cx.flow.tick_dt.unwrap_or(self.cx.dt)
    }

    /// Whether a race is loaded and running behind the page (0x49c960).
    pub(super) fn in_race(&self) -> bool {
        use fr3_sim::world::race::race_state::{PRE_RACE, RACING};
        self.cx
            .world
            .is_some_and(|w| w.session.players[0].is_some() && matches!(w.flow.race_state, RACING | PRE_RACE))
    }
}

/// How `ui_object_set` moves an object in the pause menu and in the results: a box with x, y, width and height that runs to
/// another one. All clocks but the value clock are set.
#[derive(Clone, Copy, Debug)]
pub(super) struct Motion {
    pub from: [f64; 4],
    pub to: [f64; 4],
    /// Seconds before it starts; `None` leaves what the file says.
    pub delay: Option<f64>,
    pub length: f64,
}

impl Handle<'_, '_> {
    /// 0x480e00 with the attributes 0x4f, 0x4d, 0x6a, 0x68, then 0x87 and 0x89. The clocks have to be restarted.
    pub(super) fn move_box(&mut self, o: Object, m: &Motion) {
        use crate::engine::Channel;
        let (from, to) = (m.from.map(cut), m.to.map(cut));
        for (axis, from) in from.into_iter().enumerate().take(2) {
            self.tree.move_start(o, axis, from);
        }
        for (axis, to) in to.into_iter().enumerate().take(2) {
            self.tree.move_end(o, axis, to);
        }
        for axis in 0..2 {
            self.tree.grow_start(o, axis, from[axis + 2]);
        }
        for axis in 0..2 {
            self.tree.grow_end(o, axis, to[axis + 2]);
        }
        for c in [Channel::Colour, Channel::Position, Channel::Size] {
            let clock = self.tree.clock_mut(o, c);
            if let Some(delay) = m.delay {
                clock.offset = cut(delay);
            }
            clock.length = cut(m.length);
        }
    }

    /// Attribute 0x8c: the ends of the three clocks are told, or not.
    pub(super) fn on_all_ends(&mut self, o: Object, on: bool) {
        use crate::engine::{Callback, Channel};
        for c in [Channel::Colour, Channel::Position, Channel::Size] {
            self.tree.clock_mut(o, c).end = if on { Callback::Screen } else { Callback::None };
        }
    }
}
