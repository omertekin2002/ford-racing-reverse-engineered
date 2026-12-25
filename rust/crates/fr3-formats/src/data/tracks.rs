//! What a track has in text files: `TRACKS.DAT`, `TIME/TIME.DAT`, `SURFACE.DAT`, the racing line, the configuration.

use super::cars::TextKey;
use super::names::{CLASSES, LOCATIONS, SPEECH, SURFACE_EFFECTS, SURFACES, TERRAINS, VIBRATIONS};
use super::scan::{scan_f32, scan_i32};
use super::{Files, Result, Scanner, Tag, with_file};
use fr3_base::mem::{Cell16, Field, Kind};
use fr3_base::vec::vec3;
use fr3_base::{Vec3, original, r};

/// TRACKS.DAT.
#[derive(Debug)]
pub enum TrackKind {}
impl Kind for TrackKind {
    const NAME: &'static str = "TRACKS";
}

original! {
    /// TRACKS record. DIFFICULTY_DATA is read and then set to 0 by the original, so it is not here.
    pub struct Track: 0xec {
        /// Database index, the number of the track everywhere.
        0x00 index: u8,
        /// TRACK: folder in `3DDATA/TRACKS` and the name of every file of the track.
        0x01 name: String = |m, at| m.string(at + 1, 0x14),
        /// ICON_FILENAME.
        0x15 icon: String = |m, at| m.string(at + 0x15, 0x20),
        0x38 reverse: i32,
        0x3c unlocked: i32,
        /// CAR_HEADLIGHTS_REQUIRED_FLAG.
        0x40 headlights: i32,
        /// DEFAULT_TRACK_SURFACE, an index of [`SURFACES`].
        0x44 surface: i32,
        /// INGAME_TEXT_ENUM.
        0x48 text: TextKey,
        /// TRACK_GROUP_TYPE, an index of [`LOCATIONS`].
        0x4c location: i32,
        /// TRACK_TERRAIN_TYPE, an index of [`TERRAINS`].
        0x54 terrain: i32,
        /// SPEECH_TYPE, an index of [`SPEECH`]; no line of the shipped file gives one.
        0x58 speech: i32,
        /// Time targets in seconds by class - 1 (CLASSIC .. VINTAGE) and difficulty - 1. From `TIME.DAT`.
        0x90 times: [[f32; 3]; 5] = |m, at| {
            let row = |class: u32| m.get(at + 0x9c + class * 16 + 4);
            Ok([row(0)?, row(1)?, row(2)?, row(3)?, row(4)?])
        },
    }

    /// SURFACE.DAT record, 0x24 bytes (table 0x8f9574).
    pub struct Surface: 0x24 {
        /// RUMBLE, an index of [`VIBRATIONS`]; 0 none.
        0x00 rumble: i32,
        /// Index of [`SURFACES`].
        0x04 id: i32,
        /// EFFECT_TYPE, an index of [`SURFACE_EFFECTS`].
        0x08 effect: u8,
        /// SURFACE_SCALE_BUMPS.
        0x09 scale_bumps: u8,
        /// VALID_RACING_SURFACE.
        0x0a racing: u8,
        0x0c drag: f32,
        0x10 friction: f32,
        0x14 bump_amplitude: f32,
        0x18 bump_frequency: f32,
        /// SURFACE_AI_GRIP_MODIFIER, limited to 0..1.
        0x1c ai_grip: f32,
        /// SURFACE_SINK_FACTOR.
        0x20 sink: f32,
    }
}

/// 0x522ed0: `TRACKS.DAT`, in file order. The time targets are still 0.
pub fn tracks(files: Files) -> Result<Vec<Track>> {
    with_file(files, "DATA/ASCII/TRACKS.DAT", |s| {
        let mut list: Vec<Track> = Vec::new();
        loop {
            let tag = s.tag();
            if tag == Tag::End {
                return Ok(list);
            }
            if tag == Tag::Name("TRACK") {
                list.push(Track {
                    index: list.len() as u8,
                    name: s.word(0x14)?,
                    ..Field::zero()
                });
                continue;
            }
            let Some(t) = list.last_mut() else {
                return s.unexpected(tag);
            };
            match tag {
                Tag::Name("CAR_HEADLIGHTS_REQUIRED_FLAG") => t.headlights = s.int()?,
                Tag::Name("DEFAULT_TRACK_SURFACE") => t.surface = s.choice(&SURFACES)?,
                Tag::Name("DIFFICULTY_DATA") => {
                    for _ in 0..3 {
                        s.skip_tag();
                        s.choice(&super::names::DIFFICULTIES)?;
                        s.floats::<3>()?;
                    }
                }
                Tag::Name("ICON_FILENAME") => t.icon = s.word(0x20)?,
                Tag::Name("INGAME_TEXT_ENUM") => t.text = TextKey(s.word(0x20)?),
                Tag::Name("REVERSE") => t.reverse = s.int()?,
                Tag::Name("SPEECH_TYPE") => t.speech = s.choice(&SPEECH)?,
                Tag::Name("TRACK_GROUP_TYPE") => t.location = s.choice(&LOCATIONS)?,
                Tag::Name("TRACK_TERRAIN_TYPE") => t.terrain = s.choice(&TERRAINS)?,
                Tag::Name("UNLOCKED") => t.unlocked = s.int()?,
                tag => return s.unexpected(tag),
            }
        }
    })
}

/// 0x4d1790: puts the targets of `TIME.DAT` into the tracks. `factors` are those of `DIFFMULT/TIMEATTA.DAT` for EASY,
/// MEDIUM and HARD. A line gives the HARD time, which is multiplied too, and MEDIUM and EASY, or 0 for HARD's own value
/// times their factors. All are rounded to whole seconds.
pub fn read_times(files: Files, tracks: &mut [Track], factors: [f32; 3]) -> Result<()> {
    /// 0x4d1920.
    fn whole(x: f32) -> f32 {
        if r(x).frac() >= 0.5 {
            r(x).ceil().s()
        } else {
            r(x).floor().s()
        }
    }
    with_file(files, "DATA/ASCII/TIME/TIME.DAT", |s| {
        let mut track = None;
        loop {
            match s.tag() {
                Tag::End => return Ok(()),
                Tag::Name("TRACK") => {
                    let name = s.word(0x10)?;
                    track = tracks.iter().position(|t| t.name.eq_ignore_ascii_case(&name));
                }
                Tag::Name("CAR_GROUP_TYPE") => {
                    // The plugin's two classes are not known to this loader.
                    let class = s.choice(&CLASSES[..6])?;
                    let [hard, medium, easy] = s.floats()?;
                    let scaled = |level: usize| (r(factors[level]) * hard).s();
                    let or_scaled = |x: f32, level: usize| if x == 0.0 { scaled(level) } else { x };
                    let times = [or_scaled(easy, 0), or_scaled(medium, 1), scaled(2)].map(whole);
                    match (track, class) {
                        (Some(t), 1..) => tracks[t].times[class as usize - 1] = times,
                        _ => return Err(s.error("a time without track or class")),
                    }
                }
                tag => return s.unexpected(tag),
            }
        }
    })
}

/// 0x523440: `SURFACE.DAT`, by index of [`SURFACES`]. Surfaces that the file leaves out are 0.
pub fn surfaces(files: Files) -> Result<Vec<Surface>> {
    with_file(files, "DATA/ASCII/SURFACE.DAT", |s| {
        let mut list = vec![Surface::zero(); SURFACES.len()];
        loop {
            match s.tag() {
                Tag::End => return Ok(list),
                Tag::Name("TYPE") => {
                    let id = s.choice(&SURFACES)?;
                    s.skip_tag();
                    let effect = s.choice(&SURFACE_EFFECTS)? as u8;
                    let mut rumble = list[id as usize].rumble;
                    if s.peek_tag() == Tag::Name("RUMBLE") {
                        s.skip_tag();
                        rumble = s.choice(&VIBRATIONS)?;
                    }
                    let mut number = || {
                        s.skip_tag();
                        s.float()
                    };
                    let (friction, drag, bump_amplitude) = (number()?, number()?, number()?);
                    let (bump_frequency, ai_grip, sink) = (number()?, number()?, number()?);
                    s.skip_tag();
                    let scale_bumps = s.int()? as u8;
                    s.skip_tag();
                    let racing = s.int()? as u8;
                    list[id as usize] = Surface {
                        rumble,
                        id,
                        effect,
                        scale_bumps,
                        racing,
                        drag,
                        friction,
                        bump_amplitude,
                        bump_frequency,
                        ai_grip: if ai_grip >= 0.0 { ai_grip.min(1.0) } else { 0.0 },
                        sink,
                    };
                }
                // The original ignores other tags; with a word that is no tag it would never end.
                Tag::Name(_) => {}
                tag => return s.unexpected(tag),
            }
        }
    })
}

/// `n` cells or numbers behind a pointer of a [`Line`].
macro_rules! row {
    ($field:literal, $count:literal) => {
        |m, at| m.array(m.ptr(at + $field)?, m.get::<i32>(at + $count)? as usize)
    };
}

original! {
    /// The line file `DATA/ASCII/TRACKS/<track>.DAT` as 0x527c10 leaves it, but with the heights of the file: the original
    /// puts every point on the ground (0x4676b0) and never keeps the file's y.
    pub struct Line: 0xac {
        /// Points of the centre line.
        0x00 points: Vec<Cell16> = row!(0x00, 0x94),
        /// Unit vectors to the right.
        0x04 sides: Vec<Cell16> = row!(0x04, 0x94),
        /// Unit tangents.
        0x08 tangents: Vec<Cell16> = row!(0x08, 0x94),
        /// Pit lane.
        0x0c pit: Vec<Cell16> = row!(0x0c, 0x98),
        /// Garage line.
        0x10 garage: Vec<Cell16> = row!(0x10, 0x9c),
        0x14 pit_sphere: Vec3,
        /// Lap fraction of each point: `(1 / n) * i`.
        0x24 u: Vec<f32> = row!(0x24, 0x94),
        /// Full road width.
        0x28 width: Vec<f32> = row!(0x28, 0x94),
        /// Offset of the racing line.
        0x2c line: Vec<f32> = row!(0x2c, 0x94),
        /// Signed radius of the racing line. The last point has the first one's.
        0x30 radius: Vec<f32> = row!(0x30, 0x94),
        /// length / n.
        0x40 spacing: f32,
        /// n as a number.
        0x44 count: f32,
        0x48 length: f32,
        0x4c inverse_length: f32,
        0x50 pit_length: f32,
        0x54 pit_speed_limit: f32,
        0x58 garage_length: f32,
        0x5c pit_start: f32,
        0x60 pit_end: f32,
        /// TRACK_TOOL_AI_QUERY_INTERPOLANT.
        0x64 ai_query: f32,
        0x6c player_pit_end: f32,
        0x70 garage_stop: f32,
        0x74 speed_limit_zone: f32,
        0x78 garage_start: f32,
        0x7c garage_end: f32,
        0x80 garage_width: f32,
        /// TRACK_TOOL_TRACK_EDGE_MODIFIER.
        0x84 edge_modifier: f32,
        0x88 flying_lap_start: f32,
        0x90 pit_sphere_radius: f32,
        0x94 n: i32,
        /// 1, or -1 when TRACK_TOOL_REVERSE_FLAG is 1.
        0xa4 direction: i32,
    }
}

/// 0x5283c0: the line of a track, or `AI_DFLT.DAT` when it has none.
pub fn line(files: Files, track: &str) -> Result<Line> {
    let own = format!("DATA/ASCII/TRACKS/{}.DAT", track.to_uppercase());
    let path = if files(&own).is_some() {
        &own
    } else {
        "DATA/ASCII/AI_DFLT.DAT"
    };
    with_file(files, path, |s| {
        let mut line = Line::zero();
        line.read_header(s)?;
        line.read_data(s)?;
        if let Some(&first) = line.radius.first() {
            *line.radius.last_mut().expect("not empty") = first;
        }
        Ok(line)
    })
}

impl Line {
    /// 0x527b10: everything before TRACK_TOOL_DATA.
    fn read_header(&mut self, s: &mut Scanner) -> Result<()> {
        while s.peek_tag() != Tag::Name("TRACK_TOOL_DATA") {
            match s.tag() {
                Tag::Name("TRACK_TOOL_HEADER") => {}
                Tag::Name("TRACK_TOOL_CREATION_DATE" | "TRACK_TOOL_SCENE_NAME") => {
                    s.text(0x100)?;
                }
                Tag::Name("TRACK_TOOL_REVERSE_FLAG") => self.direction = 1 - 2 * s.int()?,
                Tag::Name("TRACK_TOOL_TIMESTAMP" | "TRACK_TOOL_VERSION_NUMBER") => {
                    s.int()?;
                }
                Tag::Name("TRACK_TOOL_TOLERANCE") => {
                    s.float()?;
                }
                tag => return s.unexpected(tag),
            }
        }
        Ok(())
    }

    /// 0x527c10.
    fn read_data(&mut self, s: &mut Scanner) -> Result<()> {
        fn point(s: &mut Scanner) -> Result<Vec3> {
            s.floats().map(|[x, y, z]| vec3(x, y, z))
        }
        fn points(s: &mut Scanner, list: &mut [Cell16]) -> Result<()> {
            for p in list {
                p.0 = point(s)?;
            }
            // TRACK_TOOL_..._POINTS_END.
            s.skip_tag();
            Ok(())
        }
        fn count(s: &mut Scanner) -> Result<usize> {
            let n = s.int()?;
            usize::try_from(n).map_err(|_| s.error("a negative number of points"))
        }
        loop {
            match s.tag() {
                Tag::End => break,
                Tag::Name("TRACK_TOOL_DATA") => {}
                Tag::Name("TRACK_TOOL_AI_PIT_END_INTERPOLANT") => self.pit_end = s.float()?,
                Tag::Name("TRACK_TOOL_AI_PIT_START_INTERPOLANT") => self.pit_start = s.float()?,
                Tag::Name("TRACK_TOOL_AI_QUERY_INTERPOLANT") => self.ai_query = s.float()?,
                Tag::Name("TRACK_TOOL_FLYING_LAP_START_INTERPOLANT") => self.flying_lap_start = s.float()?,
                Tag::Name("TRACK_TOOL_GARAGE_END_INTERPOLANT") => self.garage_end = s.float()?,
                Tag::Name("TRACK_TOOL_GARAGE_LINE_LENGTH") => self.garage_length = s.float()?,
                Tag::Name("TRACK_TOOL_GARAGE_LINE_POINTS_START") => points(s, &mut self.garage)?,
                Tag::Name("TRACK_TOOL_GARAGE_START_INTERPOLANT") => self.garage_start = s.float()?,
                Tag::Name("TRACK_TOOL_GARAGE_STOP_INTERPOLANT") => self.garage_stop = s.float()?,
                Tag::Name("TRACK_TOOL_GARAGE_WIDTH") => self.garage_width = s.float()?,
                Tag::Name("TRACK_TOOL_NUM_GARAGE_LINE_POINTS") => self.garage = vec![Field::zero(); count(s)?],
                Tag::Name("TRACK_TOOL_NUM_PITLANE_POINTS") => self.pit = vec![Field::zero(); count(s)?],
                Tag::Name("TRACK_TOOL_NUM_RACING_LINE_POINTS") => {
                    let n = count(s)?;
                    self.n = n as i32;
                    for list in [&mut self.points, &mut self.sides, &mut self.tangents] {
                        *list = vec![Field::zero(); n];
                    }
                    for list in [&mut self.u, &mut self.width, &mut self.line, &mut self.radius] {
                        *list = vec![0.0; n];
                    }
                }
                Tag::Name("TRACK_TOOL_PIT_SPEED_LIMIT") => self.pit_speed_limit = s.float()?,
                Tag::Name("TRACK_TOOL_PIT_SPHERE_POSITION") => self.pit_sphere = point(s)?,
                Tag::Name("TRACK_TOOL_PIT_SPHERE_RADIUS") => self.pit_sphere_radius = s.float()?,
                Tag::Name("TRACK_TOOL_PITLANE_LENGTH") => self.pit_length = s.float()?,
                Tag::Name("TRACK_TOOL_PITLANE_POINTS_START") => points(s, &mut self.pit)?,
                Tag::Name("TRACK_TOOL_PLAYER_PIT_END_INTERPOLANT") => self.player_pit_end = s.float()?,
                Tag::Name("TRACK_TOOL_RACING_LINE_LENGTH") => {
                    self.length = s.float()?;
                    self.inverse_length = (r(1.0) / self.length).s();
                }
                Tag::Name("TRACK_TOOL_RACING_LINE_POINTS_START") => {
                    for i in 0..self.points.len() {
                        self.points[i].0 = point(s)?;
                        self.sides[i].0 = point(s)?.unit_fast();
                        self.tangents[i].0 = point(s)?.unit_fast();
                        [self.width[i], self.line[i], self.radius[i]] = s.floats()?;
                    }
                    s.skip_tag();
                }
                Tag::Name("TRACK_TOOL_SPEED_LIMIT_ZONE_INTERPOLANT") => self.speed_limit_zone = s.float()?,
                Tag::Name("TRACK_TOOL_TRACK_EDGE_MODIFIER") => self.edge_modifier = s.float()?,
                tag => return s.unexpected(tag),
            }
        }
        self.count = r(self.n as f32).s();
        self.spacing = (r(self.length) / self.n as f32).s();
        for (i, u) in self.u.iter_mut().enumerate() {
            *u = (r(1.0) / self.n as f32 * i as f32).s();
        }
        Ok(())
    }
}

/// `3DDATA/TRACKS/CONFIGS/<track>.CFG` (0x462600, globals 0x894e1c..0x894e3b).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// Fog colour and, as alpha, the greatest share of fog.
    pub fog: [u8; 4],
    /// CAR_HEADLIGHT_STRENGTH.
    pub headlights: f32,
    /// TRACK_WETNESS: read, never used.
    pub wetness: f32,
    /// SUN_FLARE_SIZE, at least 0.0001.
    pub sun_flare: f32,
    /// HEAT_HAZE_STRENGTH.
    pub heat_haze: f32,
    /// SNOW_DENSITY.
    pub snow: f32,
}

/// Fog start and end in metres on every track.
pub const FOG_RANGE: [f32; 2] = [45.0, 550.0];

impl Default for Config {
    fn default() -> Self {
        Self {
            fog: [0; 4],
            headlights: 1.0,
            wetness: 0.0,
            sun_flare: 0.25,
            heat_haze: 0.0,
            snow: 0.0,
        }
    }
}

/// 0x462600. A track without the file (FUKUOKA) has the defaults.
pub fn config(files: Files, track: &str) -> Config {
    let path = format!("3DDATA/TRACKS/CONFIGS/{}.CFG", track.to_uppercase());
    files(&path).map_or_else(Config::default, |text| Config::parse(&text))
}

impl Config {
    /// Reads the lines of a file. A later line wins; a value that is no number leaves the present one.
    pub fn parse(text: &[u8]) -> Self {
        let mut c = Self::default();
        for line in super::scan::lines(text) {
            if line.starts_with(b"//") {
                continue;
            }
            let upper = line.to_ascii_uppercase();
            let after = |tag: &str| upper.strip_prefix(tag.as_bytes());
            if after("FOG:").is_some() {
                c.read_fog(&upper[4..]);
                continue;
            }
            for (tag, value) in [
                ("CAR_HEADLIGHT_STRENGTH:", &mut c.headlights),
                ("TRACK_WETNESS:", &mut c.wetness),
                ("SUN_FLARE_SIZE:", &mut c.sun_flare),
                ("HEAT_HAZE_STRENGTH:", &mut c.heat_haze),
                ("SNOW_DENSITY:", &mut c.snow),
            ] {
                if let Some((x, _)) = after(tag).and_then(scan_f32) {
                    *value = x;
                }
            }
            c.sun_flare = c.sun_flare.max(0.0001);
        }
        c
    }

    /// `density r g b`.
    fn read_fog(&mut self, text: &[u8]) {
        let Some((density, mut rest)) = scan_f32(text) else {
            return;
        };
        for c in &mut self.fog[..3] {
            let Some((v, after)) = scan_i32(rest) else {
                break;
            };
            *c = v as u8;
            rest = after;
        }
        self.fog[3] = (r(density) * 255.0).to_i32() as u8;
    }
}
