//! A text form of a race picture: track, camera and the state of everything that moves on the track. The probe
//! `scripts/reference/probes/render-world_pictures.py` writes it from the running original together with a screenshot,
//! `examples/render_scene.rs` renders it.
//!
//! One item a line, words separated by blanks:
//!
//! ```text
//! track JAPBF
//! players 1
//! size 640 480
//! view FOV DOF m00 m01 m02 m10 .. m32        degrees at 4:3; 0 or 1; right, up, forward, position
//! transform N  u0 u1 u2  v0 v1 v2            matrix of a name in the track's list, on the screen
//! frame ANIMATED1 ANIMATED1_2                texture and the picture that it shows
//! mover N TIME SKELETON_TIME VISIBLE         object of T_ANIMATIONS
//! skeleton N TIME                            placed object with a skeleton, in cell order
//! centre X Y Z                               middle of the cells that a view shows, one line for each; without it the camera
//! prop RECORD PART VISIBLE m00 .. m32        movable object of the track; PART -1 for one that is whole
//! cone SHAPE VISIBLE m00 .. m32              object of a mode, by its shape in 3DDATA/MISC, or `token`, `badtoken`
//! ```

use fr3_api::draw::{PropDraw, PropModel, RaceDraw, View};
use fr3_base::{Mat, Vec3};

use super::world::World;

/// A scene, read from its text form.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneFile {
    /// Track name.
    pub track: String,
    /// Human players.
    pub players: usize,
    /// Size of the picture.
    pub size: [u32; 2],
    /// State for [`super::OriginalRenderer::draw`].
    pub draw: RaceDraw,
    /// Texture transforms: number and rows.
    pub transforms: Vec<(usize, [[f32; 3]; 2])>,
    /// Frame textures and what they show.
    pub frames: Vec<(String, String)>,
    /// Moving objects: number, time, time of the skeleton, visible.
    pub movers: Vec<(usize, f32, f32, bool)>,
    /// Skeletons of placed objects: number and time.
    pub skeletons: Vec<(usize, f32)>,
    /// Middle of the shown cells of each view.
    pub centres: Vec<[f32; 3]>,
}

fn matrix(v: &[f32]) -> Option<Mat> {
    let row = |i: usize| Some(Vec3::new(*v.get(i)?, *v.get(i + 1)?, *v.get(i + 2)?));
    Some(Mat {
        right: row(0)?,
        up: row(3)?,
        forward: row(6)?,
        pos: row(9)?,
    })
}

impl SceneFile {
    /// Reads the text form.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut scene = Self {
            players: 1,
            size: [640, 480],
            ..Self::default()
        };
        for (number, line) in text.lines().enumerate() {
            let words: Vec<&str> = line.split_ascii_whitespace().collect();
            let Some((&key, rest)) = words.split_first() else {
                continue;
            };
            if !key.starts_with('#') {
                scene.item(key, rest).ok_or(format!("line {}: {line}", number + 1))?;
            }
        }
        Ok(scene)
    }

    fn item(&mut self, key: &str, words: &[&str]) -> Option<()> {
        let word = |i: usize| words.get(i).copied();
        let numbers: Vec<f32> = words.iter().map(|w| w.parse().unwrap_or(f32::NAN)).collect();
        let number = |i: usize| numbers.get(i).copied().filter(|x| !x.is_nan());
        let index = |i: usize| word(i)?.parse::<usize>().ok();
        match key {
            "track" => self.track = word(0)?.to_owned(),
            "players" => self.players = index(0)?,
            "size" => self.size = [index(0)? as u32, index(1)? as u32],
            "view" => {
                let player = self.draw.views.len() as u8;
                self.draw.views.push(View {
                    player,
                    rect: match (self.players, player) {
                        (1, _) => [0.0, 0.0, 1.0, 1.0],
                        (_, 0) => [0.0, 0.0, 1.0, 0.5],
                        _ => [0.0, 0.5, 1.0, 1.0],
                    },
                    camera: matrix(numbers.get(2..)?)?,
                    fov: number(0)?,
                    free: None,
                    group: 3,
                    cut: true,
                    car: player,
                    hide_own_car: false,
                    depth_of_field: number(1)? != 0.0,
                    boost_blur: 0.0,
                    streaks: 0.0,
                });
            }
            "transform" => {
                let row = |i| Some([number(i)?, number(i + 1)?, number(i + 2)?]);
                self.transforms.push((index(0)?, [row(1)?, row(4)?]));
            }
            "frame" => self.frames.push((word(0)?.to_owned(), word(1)?.to_owned())),
            "mover" => self.movers.push((index(0)?, number(1)?, number(2)?, number(3)? != 0.0)),
            "centre" => self.centres.push([number(0)?, number(1)?, number(2)?]),
            "skeleton" => self.skeletons.push((index(0)?, number(1)?)),
            "prop" => self.draw.props.push(PropDraw {
                model: match word(1)?.parse::<i32>().ok()? {
                    -1 => PropModel::Track(index(0)? as u32),
                    part => PropModel::TrackPart(index(0)? as u32, part as u8),
                },
                visible: number(2)? != 0.0,
                matrix: matrix(numbers.get(3..)?)?,
            }),
            "cone" => self.draw.props.push(PropDraw {
                model: match word(0)? {
                    "token" => PropModel::Token,
                    "badtoken" => PropModel::BadToken,
                    name => PropModel::Cone(name.to_owned()),
                },
                visible: number(1)? != 0.0,
                matrix: matrix(numbers.get(2..)?)?,
            }),
            _ => return None,
        }
        Some(())
    }

    /// Brings the animations of a loaded track into the state of the scene.
    pub fn apply(&self, world: &mut World) {
        let set = world.scene().set.clone();
        let state = &mut world.animations;
        state.frozen = true;
        for (number, time, skeleton, visible) in &self.movers {
            if let Some(mover) = state.movers.get_mut(*number) {
                mover.time = *time;
                mover.skeleton[0] = *skeleton;
                mover.playing = *visible;
            }
        }
        for (number, time) in &self.skeletons {
            if let Some(skeleton) = state.skeletons.get_mut(*number) {
                skeleton.1 = *time;
            }
        }
        world.centres.clone_from(&self.centres);
        let state = &mut world.animations;
        for (name, shown) in &self.frames {
            let find = |name: &str| set.textures.iter().position(|t| t.name == name);
            if let (Some(texture), Some(shown)) = (find(name), find(shown))
                && let Some(frame) = state.frames.iter_mut().find(|f| f.texture == texture)
            {
                frame.shown = shown;
            }
        }
        state.pose(&set);
        for (number, [u, v]) in &self.transforms {
            state.set_rows(*number, [[u[0], u[1], u[2], 0.0], [v[0], v[1], v[2], 0.0]]);
        }
        world.refresh();
    }
}
