//! The car on the turntable of the car page (0x4ab480, 0x4ab8d0, `ui-race-setup.md` 4). The renderer loads and draws the model; what the page needs of
//! it is only its length.

use crate::Files;
use crate::engine::view3d::HFOV;
use crate::engine::{Handle, rgba};
use fr3_api::ui2d::{Layer, ModelView, Prim, Rect};
use fr3_base::r;
use fr3_formats::scene::{SceneChildren, parse_3dobjdb, parse_bininfo};
use fr3_formats::xbx::parse_3dobjs_xbx;

/// Where a car comes from and goes to.
const OUTSIDE: f32 = 10.0;
/// Where it stands.
const PLACE: f32 = 0.75;
/// Angle when the page opens, rad.
const ANGLE: f32 = f32::from_bits(0x410c_cccd);
/// Turn in rad/s: 10 degrees.
const TURN: f32 = f32::from_bits(0x3e32_b8c2);
/// Way in units/s.
const SPEED: f32 = f32::from_bits(0x425e_0006);
/// Shortest and longest car as far as the distance goes.
const LENGTHS: [f32; 2] = [f32::from_bits(0x4086_6666), 6.5];

/// A model that is on show.
#[derive(Clone, Debug, PartialEq)]
struct Model {
    /// Folder below `3DDATA/CARS` and name of the shape.
    name: String,
    livery: u8,
    /// 0x591b1c, 24, 28.
    at: [f32; 3],
}

/// 0x591b1c .. 0x591b2c.
#[derive(Clone, Debug)]
pub struct Turntable {
    model: Option<Model>,
    angle: f32,
    target: f32,
}

impl Default for Turntable {
    fn default() -> Self {
        Self {
            model: None,
            angle: 0.0,
            target: PLACE,
        }
    }
}

impl Turntable {
    /// Whether a model is on show (0x591b08).
    pub fn has_model(&self) -> bool {
        self.model.is_some()
    }

    /// 0x4abd80
    pub fn clear(&mut self) {
        self.model = None;
    }

    /// 0x4aa3e0: the page opens.
    pub fn start(&mut self) {
        self.angle = ANGLE;
    }

    /// 0x4aa646: a car that is on show goes to its place, starting outside.
    pub fn enter(&mut self) {
        self.target = PLACE;
        if let Some(m) = &mut self.model {
            m.at[0] = OUTSIDE;
        }
    }

    /// 0x4aa84a
    pub fn leave(&mut self) {
        self.target = OUTSIDE;
    }

    /// 0x4ab8d0: puts a model on the table. A longer car stands farther away. In the place of another one, which is the same car in other colours, it
    /// stays where that was.
    pub fn put(&mut self, files: &Files, name: &str, livery: u8) {
        if let Some(m) = &mut self.model {
            m.livery = livery;
            return;
        }
        let [near, far] = depth(files, name).unwrap_or_default();
        let length = r((r(far) - near).s());
        let length = if length < LENGTHS[0] {
            LENGTHS[0]
        } else if length > LENGTHS[1] {
            LENGTHS[1]
        } else {
            length.s()
        };
        let z = -((r(6.2) - length) * 1.1);
        let y = r(-0.8) - z * 0.1f32;
        self.model = Some(Model {
            name: name.into(),
            livery,
            at: [OUTSIDE, y.s(), z.s()],
        });
    }

    /// 0x4ab4bf: draws the car as it stands, then turns and moves it.
    pub fn draw(&mut self, h: &mut Handle) {
        let Some(m) = &mut self.model else { return };
        let [w, height] = h.tree.screen.map(|v| v as f32);
        let set = format!("3DDATA/CARS/{}", m.name);
        let view = ModelView {
            rect: Rect {
                x0: 0.0,
                y0: 0.0,
                x1: w,
                y1: height,
            },
            set,
            shape: m.name.clone(),
            livery: m.livery,
            translation: m.at,
            rotation: [0.0; 3],
            turn: self.angle,
            camera: [0.0, 0.0, -8.0],
            // 0xbd9b2165 rad
            camera_rotation: [0.0, -4.34, 0.0],
            hfov: HFOV,
            light: [rgba(128, 128, 140, 255), rgba(192, 192, 192, 255)],
            ambient_factor: 1.0,
            light_direction: [85.0, 30.0],
            opacity: 1.0,
            reflection: true,
            centred: true,
        };
        // the plugin leaves this view alone: it fills a wide window
        h.out.push(Layer::Raw, Prim::Model(Box::new(view)));

        let dt = h.cx.dt;
        self.angle = (r(dt) * TURN + self.angle).s();
        let x = &mut m.at[0];
        let step = r(dt) * SPEED;
        if *x > self.target {
            let next = r(*x) - step;
            *x = if next < self.target { self.target } else { next.s() };
        }
        if *x < self.target {
            let next = step + *x;
            *x = if next > self.target { self.target } else { next.s() };
        }
    }
}

/// 0x43e360: least and greatest z of a car: of the box of the second mesh that its record names (the first throws the shadow of a race), or else
/// of the first, its own or that of its first part.
pub(crate) fn depth(files: &Files, name: &str) -> Option<[f32; 2]> {
    let name = name.to_ascii_uppercase();
    let file = |file: &str| files(&format!("3DDATA/CARS/{name}/{file}"));
    let (info, scene, meshes) = (file("BININFO.BIN")?, file("3DOBJDB.BIN")?, file("3DOBJS.XBX")?);
    let info = parse_bininfo(&info).ok()?;
    let scene = parse_3dobjdb(&scene, Some(&info)).ok()?;
    let meshes = parse_3dobjs_xbx(&meshes).ok()?;
    let shape = info.shapes.iter().position(|s| s.eq_ignore_ascii_case(&name))?;
    let root = scene.roots.get(shape)?;
    let extra = root.control_words.map(|w| w & 0xffff);
    let part = match &root.children {
        _ if extra[1] != 0 => extra[1],
        _ if extra[0] != 0 => extra[0],
        _ if root.mesh_slot_id != 0 => root.mesh_slot_id,
        SceneChildren::Inline(nodes) => nodes.first()?.mesh_slot_id,
        SceneChildren::Indirect(slots) => slots.get(0)?,
    };
    let bounds = meshes.get(part as usize)?.bounds;
    Some([bounds[4], bounds[5]])
}
