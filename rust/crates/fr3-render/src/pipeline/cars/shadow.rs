//! Shadows of cars on the ground (0x51ab30, 0x515ce0, 0x466420, 0x45a8e0; `render-cars.md` 8). The first cars of a view
//! get a picture of their own, drawn along the light; the others share the picture `SHADOW` of `3DDATA/MISC`.

use crate::pipeline::gpu::{
    Constants, Cull, Draw, Factor, Frame, Geometry, Gpu, Module, Sampler, ScreenVertex, Shader, State, Target, TexId,
    Write,
};
use crate::pipeline::math::{M4, sub};
use crate::pipeline::model::{Children, Mesh};
use crate::pipeline::object::{Lighting, Object, mesh_constants_of};
use crate::pipeline::view::{View, projection};
use crate::pipeline::world::grid::Grid;
use fr3_base::{Real, r};

/// Pictures for cars, whether for four of one view or for two of each of two.
pub const PICTURES: usize = 4;
/// Half the angle of the camera that looks down on the car (0x57e210).
const HALF_ANGLE: f64 = 0.392_699_081_698_75;
/// Room about the car in its picture (0x54cb8c).
const MARGIN: f32 = 1.007_812_5;
/// Height of the camera over the car from which its picture is thrown on the ground (0x54cb70).
const ABOVE: f32 = 1000.0;
/// Bit of a surface that receives shadows.
const RECEIVES: u8 = 2;

/// Pictures and shaders.
pub struct Shadows {
    module: Module,
    caster: Target,
    pictures: [Target; PICTURES],
}

/// How far a car's shadow reaches on the ground, in the car's axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    /// Half the width and half the length.
    pub half: [f32; 2],
    /// Middle.
    pub centre: [f32; 2],
}

/// The box of the shadow mesh of an object's shape; `None` without such a mesh (0x43f2c0).
fn shadow_mesh(object: &Object) -> Option<&Mesh> {
    let set = &object.scene.set;
    match set.shapes[object.shape].shadow_mesh {
        0 => None,
        mesh => set.meshes.get(mesh),
    }
}

/// 0x4667d0: the box of the shadow mesh, pressed on the ground along the light.
fn extent(bounds: [f32; 6], light: [f32; 3]) -> Extent {
    let along = |axis: usize| {
        let sides = [bounds[2 * axis], bounds[2 * axis + 1]];
        let corners = sides
            .into_iter()
            .flat_map(|side| [bounds[2], bounds[3]].map(|y| (r(y) * light[axis] + side).s()));
        let (low, high) = corners.fold((f32::MAX, f32::MIN), |(low, high), x| (low.min(x), high.max(x)));
        let half = ((r(high) - low) * 0.5 * MARGIN).s();
        (half, ((r(high) + low) * 0.5 - (r(sides[1]) + sides[0]) * 0.5).s())
    };
    let ((x, cx), (z, cz)) = (along(0), along(2));
    Extent {
        half: [x, z],
        centre: [cx, cz],
    }
}

/// The shadow of one car on the ground.
#[derive(Clone, Copy, Debug)]
struct Thrown {
    texture: (TexId, Sampler),
    alpha: f32,
    /// Rows for the registers 24 to 26, in the axes of the camera.
    rows: [[f32; 4]; 3],
    /// Corners of the area on the ground: x, z.
    corners: [[f32; 2]; 4],
}

/// A car whose shadow is drawn.
pub struct Caster<'a> {
    /// The car.
    pub object: &'a Object,
    /// Its light.
    pub light: Lighting,
    /// Fades the shadow: height above the ground and opacity (0x466730).
    pub fade: f32,
    /// Its own picture.
    pub picture: Option<usize>,
}

/// 0x466730: the shadow of a car that flies fades between 1 and 3 m, and with the car itself.
pub fn fade(height: f32, opacity: Option<u8>) -> f32 {
    let near = ((r(3.0) - height) * 0.5).s().clamp(0.0, 1.0);
    opacity.map_or(near, |o| (r(f32::from(o)) * 0.003_921_569f32 * near).s())
}

impl Shadows {
    /// Creates the pictures.
    pub fn new(gpu: &mut Gpu) -> Self {
        Self {
            module: gpu.module(include_str!("shadow.wgsl")),
            caster: gpu.target("shadow caster", [256, 256], false),
            pictures: std::array::from_fn(|i| gpu.target(&format!("SHADOW{i}"), [128, 128], false)),
        }
    }

    fn shader(&self, vs: &'static str, fs: &'static str) -> Shader {
        Shader {
            module: self.module,
            vs,
            fs,
        }
    }

    /// 0x515ce0, 0x447f00, 0x448590: draws the picture of a car. The car is pressed flat along the light of the track, `sun`,
    /// but the picture's edges are those of a shadow in the car's own light: where these differ the shadow is cut off or
    /// lies askew, as in the original.
    pub fn draw_picture(&self, frame: &mut Frame<'_>, car: &Caster<'_>, sun: [f32; 3]) {
        let (Some(picture), Some(mesh)) = (car.picture, shadow_mesh(car.object)) else {
            return;
        };
        let [x, y, z, _] = car.light.direction;
        let light = car.object.matrix.rotate_back([x, y, z]);
        let extent = extent(mesh.bounds, light);
        // 0x515d59: the camera looks straight down from `distance` above the middle of the shadow.
        let distance = (r(extent.half[0]) / Real::new(HALF_ANGLE).tan()).s();
        let vertical = ((r(extent.half[1]) / distance).atan() * 2.0).s();
        let [across, down] = extent.centre.map(|x| -x);
        let camera = M4::from_angles(0.0, std::f32::consts::FRAC_PI_2, 0.0, [across, down, distance]);

        let mut c = Constants::default();
        c.set(
            3,
            &projection([0.01, 100.0], [std::f32::consts::FRAC_PI_4, vertical]).transpose(),
        );
        c.set(7, &camera.transpose());
        c.0[22] = [1.0, 1.0, 1.0 / 256.0, -1.0 / 256.0];
        let [x, y, z] = car.object.matrix.rotate_back(sun);
        c.0[12] = [x, y, z, 1.0];
        c.lod_bias(-1.0);

        frame.target(self.caster);
        frame.clear(Some([0.0; 4]), false);
        let set = &car.object.scene.set;
        let strength = car.light.diffuse[3];
        let flat = State::SCREEN.write(Write::ALL);
        let geometry = |first, count| Geometry::Mesh {
            mesh: set.buffers,
            first,
            count,
        };
        // The solid surfaces lie together in the buffer and are drawn in one go.
        if let Some(part) = mesh.opaque.first() {
            c.0[14] = [1.0, 0.0, 0.0, (r(strength) * car.fade).s()];
            frame.draw(&Draw {
                shader: self.shader("caster_vs", "solid_fs"),
                state: flat,
                constants: c,
                textures: [(TexId::WHITE, Sampler::WRAP), BLACK, BLACK],
                geometry: geometry(part.first, mesh.opaque.iter().map(|p| p.count).sum()),
            });
        }
        c.0[14] = [1.0, 0.0, 0.0, car.fade * 0.5];
        for part in &mesh.translucent {
            let texture = part.texture.and_then(|t| set.textures.get(t));
            let texture = texture.and_then(|t| Some((t.id?, t.sampler)));
            let fs = if texture.is_some() { "textured_fs" } else { "solid_fs" };
            frame.draw(&Draw {
                shader: self.shader("caster_vs", fs),
                state: flat.add(),
                constants: c,
                textures: [texture.unwrap_or((TexId::WHITE, Sampler::WRAP)), BLACK, BLACK],
                geometry: geometry(part.first, part.count),
            });
        }

        // 0x448c90: the outermost pixels are never written.
        frame.target(self.pictures[picture]);
        let (from, to) = (0.5, 126.5);
        let corner = |x, y, u, v| ScreenVertex {
            position: [x, y, 0.1, 0.1],
            colour: 0,
            uv: [u, v],
        };
        // a strip of two triangles
        let corners = [
            corner(from, from, 0.0, 0.0),
            corner(to, from, 1.0, 0.0),
            corner(from, to, 0.0, 1.0),
            corner(to, to, 1.0, 1.0),
        ];
        let geometry = frame.indexed(&corners, &[0, 1, 2, 2, 1, 3]);
        let mut c = Constants::default();
        c.0[20] = [128.0, 128.0, 0.0, 0.0];
        c.0[0] = [1.0 / 256.0, 1.0 / 256.0, 64.0 / 255.0, 0.0];
        frame.draw(&Draw {
            shader: self.shader("blur_vs", "blur_fs"),
            state: flat,
            constants: c,
            textures: [(frame.gpu.target_texture(self.caster), Sampler::CLAMP), BLACK, BLACK],
            geometry,
        });
    }

    /// 0x466420: where the shadow of a car lies.
    fn throw(&self, gpu: &Gpu, view: &View, car: &Caster<'_>, blob: Option<TexId>) -> Option<Thrown> {
        let mesh = shadow_mesh(car.object)?;
        let m = &car.object.matrix;
        let [x, y, z, _] = car.light.direction;
        let extent = extent(mesh.bounds, m.rotate_back([x, y, z]));
        // Only the heading of the car counts.
        let yaw = r(m.0[2][0]).atan2(m.0[2][2]).s();
        let turned = M4::from_angles(yaw, 0.0, 0.0, [0.0; 3]);
        let place = m.position();
        // Where the middle of an area lies, but for its height.
        let middle = |of: &Extent| {
            let [x, _, z] = turned.rotate([-of.centre[0], 0.0, -of.centre[1]]);
            [(r(place[0]) - x).s(), (r(place[2]) - z).s()]
        };
        let (texture, alpha, shape) = match car.picture {
            Some(i) => ((gpu.target_texture(self.pictures[i]), Sampler::CLAMP), 1.0, extent),
            None => {
                let texture = blob?;
                let [x0, x1, _, _, z0, z1] = mesh.bounds;
                let half = [x0.abs().max(x1.abs()), z0.abs().max(z1.abs())];
                let alpha = (r(car.light.diffuse[3]) * car.fade * 255.0).to_i32() as u8;
                let about = Extent { half, centre: [0.0; 2] };
                (
                    (texture, Sampler::CLAMP),
                    (r(f32::from(alpha)) * 0.003_921_569f32).s(),
                    about,
                )
            }
        };
        // It is thrown by a camera high above that looks down.
        let [x, z] = middle(&shape);
        let above = [x, (r(place[1]) + ABOVE).s(), z];
        let rows = projection_on_ground(&view.camera, yaw, above, shape.half);
        // 0x465930: always the area of the car's own shadow, also for the common picture.
        let [x, z] = middle(&extent);
        let area = turned.at([x, place[1], z]);
        let [w, l] = extent.half;
        let corners = [(-w, -l), (-w, l), (w, -l), (w, l)].map(|(x, z)| {
            let [x, _, z] = area.transform([x, 0.0, z]);
            [x, z]
        });
        Some(Thrown {
            texture,
            alpha,
            rows,
            corners,
        })
    }

    /// 0x465930, 0x4492d0, 0x45a8e0: draws the ground under the cars again with their shadows. `cars` in the order of the
    /// view's list, `sectors` as they were queued.
    pub fn draw_ground(
        &self,
        frame: &mut Frame<'_>,
        view: &View,
        grid: &Grid,
        sectors: &[Object],
        cars: &[Caster<'_>],
        blob: Option<TexId>,
    ) {
        let thrown: Vec<_> = cars
            .iter()
            .filter_map(|car| self.throw(frame.gpu, view, car, blob))
            .collect();
        for sector in sectors {
            let set = &sector.scene.set;
            let shape = &set.shapes[sector.shape];
            let mesh = match &shape.children {
                Children::Meshes(levels) => levels.first().copied().unwrap_or(0),
                Children::Nodes(_) => shape.mesh,
            };
            let Some(mesh) = set.meshes.get(mesh).filter(|_| mesh != 0) else {
                continue;
            };
            // Only ground that was drawn (0x449190).
            if !view.sees_box(
                &sector.matrix,
                view.to_view(sector.matrix.position()),
                mesh.bounds,
                mesh.radius,
            ) {
                continue;
            }
            let at = sector.matrix.position();
            let [x0, x1, _, _, z0, z1] = shape.first_box;
            let bounds = [(x0, at[0]), (x1, at[0]), (z0, at[2]), (z1, at[2])].map(|(side, at)| (r(side) + at).s());
            // The car that came last is at the head of a sector's chain.
            for shadow in thrown
                .iter()
                .rev()
                .filter(|s| near(grid, &s.corners, at) && touches(&s.corners, bounds))
            {
                let mut c = mesh_constants_of(view, mesh, &sector.matrix);
                c.0[14] = [0.0, shadow.alpha, 0.0, 0.0];
                c.set(24, &shadow.rows);
                c.alpha_test(1);
                for part in mesh.opaque.iter().filter(|p| p.g & RECEIVES != 0) {
                    frame.draw(&Draw {
                        shader: self.shader("ground_vs", "ground_fs"),
                        state: State {
                            cull: Cull::CounterClockwise,
                            ..State::OPAQUE
                                .z_write(false)
                                .blend(Factor::SrcAlpha, Factor::OneMinusSrcAlpha)
                        },
                        constants: c,
                        textures: [shadow.texture, BLACK, BLACK],
                        geometry: Geometry::Mesh {
                            mesh: set.buffers,
                            first: part.first,
                            count: part.count,
                        },
                    });
                }
            }
        }
    }
}

const BLACK: (TexId, Sampler) = (TexId::BLACK, Sampler::WRAP);

/// 0x466420, 0x45a8e0: registers 24 to 26, from a place in the axes of the camera to that in the picture of a shadow with half this width and length, which a camera
/// at `above` throws down.
pub fn projection_on_ground(camera: &M4, yaw: f32, above: [f32; 3], half: [f32; 2]) -> [[f32; 4]; 3] {
    let from = M4::from_angles(yaw, -std::f32::consts::FRAC_PI_2, 0.0, above);
    let mut turn = M4(from.transpose());
    for row in &mut turn.0 {
        row[3] = 0.0;
    }
    turn.0[3] = [0.0; 4];
    let mut to_shadow = camera.at([0.0; 3]).then(&turn);
    let [x, y, z] = from.rotate_back(sub(camera.position(), above));
    to_shadow.0[3] = [x, y, z, 0.0];
    let [across, along] = half.map(|x| (r(ABOVE) / x).s());
    let size = M4([
        [across, 0.0, 0.0, 0.0],
        [0.0, along, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    const TO_PICTURE: M4 = M4([
        [0.5, 0.0, 0.0, 0.0],
        [0.0, -0.5, 0.0, 0.0],
        [0.5, 0.5, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    let [u, v, w, _] = to_shadow.then(&size).then(&TO_PICTURE).transpose();
    [u, v, w]
}

/// Whether a sector lies in the cells of an area on the ground or right beside them.
fn near(grid: &Grid, corners: &[[f32; 2]; 4], sector: [f32; 3]) -> bool {
    let cell = |p: [f32; 2]| grid.place(p);
    let own = cell([sector[0], sector[2]]);
    let cells = corners.map(cell);
    (0..2).all(|i| {
        let from = cells.iter().map(|c| c[i]).min().unwrap_or(0) - 1;
        let to = cells.iter().map(|c| c[i]).max().unwrap_or(0) + 1;
        (from..=to).contains(&own[i])
    })
}

/// Whether an area on the ground is not wholly on one side of a box (x from, to, z from, to).
fn touches(corners: &[[f32; 2]; 4], [x0, x1, z0, z1]: [f32; 4]) -> bool {
    !(corners.iter().all(|c| c[0] < x0)
        || corners.iter().all(|c| c[0] > x1)
        || corners.iter().all(|c| c[1] < z0)
        || corners.iter().all(|c| c[1] > z1))
}
