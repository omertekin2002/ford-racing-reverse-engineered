//! The track databases: the racing lines (`DATA/ASCII/TRACKS/*.DAT` and `DATA/ASCII/AI_DFLT.DAT`), `TRACKS.DAT`, the
//! main gates (`DATA/ASCII/GATE/MAIN/*.DAT`), the track configs (`3DDATA/TRACKS/CONFIGS/*.cfg`) and `SURFACE.DAT`:
//! lines 825–1032 of `databases.ts`.

use super::Error;
use super::grammar::{
    Database, Directives, Row, Schema, TextDirective, TextRow, Vec3, arity, boolean, count_value, fail, fields,
    flattened, id, inline, js_integer, label, mark, real, records, records_with, rows, scalar, tagged, token_arity,
    vec3, whole,
};
use super::vehicles::rgb;

/// A racing-line point: 12 reals.
#[derive(Clone, Debug, PartialEq)]
pub struct RacingLinePoint {
    pub position: Vec3,
    pub lateral: Vec3,
    pub forward: Vec3,
    pub width: f64,
    pub offset: f64,
    pub curvature_radius: f64,
}

/// The pit lane or the garage line: its length and points.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackPath {
    pub length: f64,
    pub points: Vec<Vec3>,
}

schema! {
    /// The `TRACK_TOOL_*` values after a racing line's paths, all optional (the parser then requires
    /// `:TRACK_TOOL_FLYING_LAP_START_INTERPOLANT`). A repeated tag keeps its last value.
    RacingLineMetadata {
        "TRACK_TOOL_FLYING_LAP_START_INTERPOLANT" => flying_lap_start_interpolant: scalar,
        "TRACK_TOOL_AI_PIT_START_INTERPOLANT" => ai_pit_start_interpolant: scalar,
        "TRACK_TOOL_AI_PIT_END_INTERPOLANT" => ai_pit_end_interpolant: scalar,
        "TRACK_TOOL_AI_QUERY_INTERPOLANT" => ai_query_interpolant: scalar,
        "TRACK_TOOL_PLAYER_PIT_END_INTERPOLANT" => player_pit_end_interpolant: scalar,
        "TRACK_TOOL_SPEED_LIMIT_ZONE_INTERPOLANT" => speed_limit_zone_interpolant: scalar,
        "TRACK_TOOL_GARAGE_START_INTERPOLANT" => garage_start_interpolant: scalar,
        "TRACK_TOOL_GARAGE_END_INTERPOLANT" => garage_end_interpolant: scalar,
        "TRACK_TOOL_GARAGE_STOP_INTERPOLANT" => garage_stop_interpolant: scalar,
        "TRACK_TOOL_PIT_SPEED_LIMIT" => pit_speed_limit: scalar,
        "TRACK_TOOL_GARAGE_WIDTH" => garage_width: scalar,
        "TRACK_TOOL_PIT_SPHERE_POSITION" => pit_sphere_position: vec3,
        "TRACK_TOOL_PIT_SPHERE_RADIUS" => pit_sphere_radius: scalar,
    }
}

/// A racing line written by the track tool.
#[derive(Clone, Debug, PartialEq)]
pub struct RacingLine {
    pub version: f64,
    pub creation_date: String,
    /// 0 without `:TRACK_TOOL_TIMESTAMP`.
    pub timestamp: f64,
    /// Empty without `:TRACK_TOOL_SCENE_NAME`.
    pub scene_name: String,
    pub tolerance: f64,
    pub reverse: bool,
    pub length: f64,
    pub edge_modifier: f64,
    pub points: Vec<RacingLinePoint>,
    pub pit_lane: Option<TrackPath>,
    pub garage_line: Option<TrackPath>,
    pub flying_lap_start_interpolant: f64,
    pub metadata: RacingLineMetadata,
}

/// Parses a racing line, like TypeScript's `parseRacingLine`: the header, the points (12 values each, over as many
/// lines as they like), the optional `PITLANE` and `GARAGE_LINE` paths, then the metadata up to `:END`.
pub fn parse_racing_line(text: &str) -> Result<RacingLine, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let input = &mut input;
    fn tool<'a>(input: &mut Directives<'a>, name: &str) -> Result<&'a TextDirective, Error> {
        input.take(Some(format!("TRACK_TOOL_{name}").as_str()))
    }
    fn value<'a>(input: &mut Directives<'a>, name: &str) -> Result<&'a TextDirective, Error> {
        inline(tool(input, name)?)
    }
    fn description(input: &mut Directives<'_>, name: &str) -> Result<String, Error> {
        let row = value(input, name)?;
        match row.tokens.as_slice() {
            [] => Err(fail(row, "expected a description")),
            [token] if token.starts_with('"') => label(row),
            tokens => Ok(tokens.join(" ")),
        }
    }
    fn path(input: &mut Directives<'_>, name: &str) -> Result<Option<TrackPath>, Error> {
        if input.peek() != Some(format!("TRACK_TOOL_NUM_{name}_POINTS").as_str()) {
            return Ok(None);
        }
        let count = count_value(value(input, &format!("NUM_{name}_POINTS"))?)?;
        let length = scalar(value(input, &format!("{name}_LENGTH"))?)?;
        let block = tool(input, &format!("{name}_POINTS_START"))?;
        token_arity(block, 0)?;
        let points = rows(block, count, vec3)?;
        mark(tool(input, &format!("{name}_POINTS_END"))?)?;
        Ok(Some(TrackPath { length, points }))
    }

    mark(tool(input, "HEADER")?)?;
    let version = whole(value(input, "VERSION_NUMBER")?)?;
    let creation_date = description(input, "CREATION_DATE")?;
    let timestamp = if input.peek() == Some("TRACK_TOOL_TIMESTAMP") {
        whole(value(input, "TIMESTAMP")?)?
    } else {
        0.0
    };
    let scene_name = if input.peek() == Some("TRACK_TOOL_SCENE_NAME") {
        description(input, "SCENE_NAME")?
    } else {
        String::new()
    };
    let tolerance = scalar(value(input, "TOLERANCE")?)?;
    let reverse = boolean(value(input, "REVERSE_FLAG")?)?;
    mark(tool(input, "DATA")?)?;
    let count = count_value(value(input, "NUM_RACING_LINE_POINTS")?)?;
    let length = scalar(value(input, "RACING_LINE_LENGTH")?)?;
    let edge_modifier = scalar(value(input, "TRACK_EDGE_MODIFIER")?)?;
    let point_block = tool(input, "RACING_LINE_POINTS_START")?;
    token_arity(point_block, 0)?;
    let data = flattened(point_block);
    let expected = count * 12.0;
    if data.tokens.len() as f64 != expected {
        let message = format!("expected {} values, got {}", js_integer(expected), data.tokens.len());
        return Err(fail(&data, message));
    }
    let three =
        |at: usize| -> Result<Vec3, Error> { Ok([real(&data, at)?, real(&data, at + 1)?, real(&data, at + 2)?]) };
    let mut points = Vec::with_capacity(data.tokens.len() / 12);
    for at in (0..data.tokens.len()).step_by(12) {
        points.push(RacingLinePoint {
            position: three(at)?,
            lateral: three(at + 3)?,
            forward: three(at + 6)?,
            width: real(&data, at + 9)?,
            offset: real(&data, at + 10)?,
            curvature_radius: real(&data, at + 11)?,
        });
    }
    mark(tool(input, "RACING_LINE_POINTS_END")?)?;

    let pit_lane = path(input, "PITLANE")?;
    let garage_line = path(input, "GARAGE_LINE")?;
    let mut metadata = RacingLineMetadata::default();
    while input.peek() != Some("END") {
        metadata.set(input.take(None)?)?;
    }
    input.end(true)?;
    let flying_lap_start_interpolant = metadata
        .flying_lap_start_interpolant
        .ok_or_else(|| Error::Parse("Missing :TRACK_TOOL_FLYING_LAP_START_INTERPOLANT".to_owned()))?;
    Ok(RacingLine {
        version,
        creation_date,
        timestamp,
        scene_name,
        tolerance,
        reverse,
        length,
        edge_modifier,
        points,
        pit_lane,
        garage_line,
        flying_lap_start_interpolant,
        metadata,
    })
}

/// The AI difficulty levels, in the order the databases list them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DifficultyLevel {
    Easy,
    Medium,
    Hard,
}

impl DifficultyLevel {
    pub const ALL: [Self; 3] = [Self::Easy, Self::Medium, Self::Hard];

    /// The level's identifier.
    pub fn name(self) -> &'static str {
        match self {
            Self::Easy => "EASY",
            Self::Medium => "MEDIUM",
            Self::Hard => "HARD",
        }
    }
}

/// A row's single identifier, which must name a difficulty level (TypeScript's `difficultyId`).
pub(super) fn difficulty_id(row: &(impl Row + ?Sized)) -> Result<DifficultyLevel, Error> {
    let level = id(row)?;
    DifficultyLevel::ALL
        .into_iter()
        .find(|known| known.name() == level)
        .ok_or_else(|| fail(row, format_args!("unknown difficulty \"{level}\"")))
}

schema! {
    /// A `TRACKS.DAT` track's fields, all required.
    TrackFields {
        "TRACK_GROUP_TYPE" => track_group_type: id,
        "ICON_FILENAME" => icon_filename: id,
        "INGAME_TEXT_ENUM" => ingame_text_enum: id,
        "TRACK_TERRAIN_TYPE" => track_terrain_type: id,
        "UNLOCKED" => unlocked: boolean,
        "REVERSE" => reverse: boolean,
        "CAR_HEADLIGHTS_REQUIRED_FLAG" => car_headlights_required_flag: boolean,
        "DEFAULT_TRACK_SURFACE" => default_track_surface: id,
    }
}

/// A `TRACKS.DAT` record, named by a quoted label. Every field is set.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackRecord {
    pub id: String,
    pub fields: TrackFields,
    /// Three values per level, in [`DifficultyLevel::ALL`] order.
    pub difficulty: [Vec3; 3],
}

/// Parses `TRACKS.DAT`, like TypeScript's `parseTrackDatabase`: each track's fields, then `:DIFFICULTY_DATA` with
/// the `EASY`, `MEDIUM` and `HARD` levels in that order, three reals each.
pub fn parse_track_database(text: &str) -> Result<Database<TrackRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records_with(&mut input, "TRACK", label, false, |name, _, input| {
        let fields: TrackFields = fields(input, &["DIFFICULTY_DATA"], &[])?;
        mark(input.take(Some("DIFFICULTY_DATA"))?)?;
        let mut difficulty = [[0.0; 3]; 3];
        for (slot, expected) in difficulty.iter_mut().zip(DifficultyLevel::ALL) {
            let row = input.take(Some("DIFFICULTY_LEVEL"))?;
            // TypeScript reads the level from a plain row, so rows after the directive are not an error here.
            let level = TextRow {
                line: row.line,
                tokens: row.tokens.clone(),
            };
            if difficulty_id(&level)? != expected {
                return Err(fail(row, format_args!("expected {} difficulty", expected.name())));
            }
            let values = rows(row, 3.0, scalar)?;
            *slot = [values[0], values[1], values[2]];
        }
        Ok(TrackRecord {
            id: name.to_owned(),
            fields,
            difficulty,
        })
    })
}

schema! {
    /// A main gate (`GATE/MAIN/*.DAT`'s `:TRIGGER`): every field is set, and `:TYPE` is `GATE_MAIN`.
    TrackGate {
        "TYPE" => gate_type: id,
        "INTERPOLANT" => interpolant: scalar,
        "OFFSET" => offset: scalar,
        "RADIUS" => radius: scalar,
    }
}

/// Parses a `GATE/MAIN/*.DAT` file, like TypeScript's `parseTrackGates`: `:TRIGGER` gates up to `:END`, or up to
/// `:END_SUB_SCRIPT` and the end of the file.
pub fn parse_track_gates(text: &str) -> Result<Vec<TrackGate>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut gates = Vec::new();
    while !matches!(input.peek(), Some("END" | "END_SUB_SCRIPT")) {
        mark(input.take(Some("TRIGGER"))?)?;
        let gate: TrackGate = fields(&mut input, &["TRIGGER", "END", "END_SUB_SCRIPT"], &[])?;
        let gate_type = gate.gate_type.as_deref().unwrap_or_default();
        if gate_type != "GATE_MAIN" {
            return Err(Error::Parse(format!("Unexpected main gate type \"{gate_type}\"")));
        }
        gates.push(gate);
    }
    if input.peek() == Some("END_SUB_SCRIPT") {
        mark(input.take(Some("END_SUB_SCRIPT"))?)?;
        input.end(false)?;
    } else {
        input.end(true)?;
    }
    Ok(gates)
}

/// A track config's `FOG`: a density and an RGB colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Fog {
    pub density: f64,
    pub colour: Vec3,
}

fn fog(row: &TextDirective) -> Result<Fog, Error> {
    arity(row, 4)?;
    let density = real(row, 0)?;
    let colour = rgb(&TextRow {
        line: row.line,
        tokens: row.tokens[1..].to_vec(),
    })?;
    Ok(Fog { density, colour })
}

/// A `3DDATA/TRACKS/CONFIGS/*.cfg` track config.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackConfig {
    pub fog: Fog,
    pub car_headlight_strength: f64,
    pub track_wetness: f64,
    pub sun_flare_size: f64,
    pub heat_haze_strength: Option<f64>,
    /// The last value when it is repeated.
    pub snow_density: Option<f64>,
}

/// Parses a track config, like TypeScript's `parseTrackConfig`: `FOG`, `CAR_HEADLIGHT_STRENGTH`, `TRACK_WETNESS` and
/// `SUN_FLARE_SIZE` are required, `HEAT_HAZE_STRENGTH` and `SNOW_DENSITY` optional, and only `SNOW_DENSITY` may
/// repeat.
pub fn parse_track_config(text: &str) -> Result<TrackConfig, Error> {
    let read = tagged(text)?;
    let mut fog_value = None;
    let (mut headlight, mut wetness, mut flare, mut haze, mut snow) = (None, None, None, None, None);
    for directive in &read.directives {
        let tag = directive.tag.as_str();
        let seen = match tag {
            "FOG" => fog_value.is_some(),
            "CAR_HEADLIGHT_STRENGTH" => headlight.is_some(),
            "TRACK_WETNESS" => wetness.is_some(),
            "SUN_FLARE_SIZE" => flare.is_some(),
            "HEAT_HAZE_STRENGTH" => haze.is_some(),
            _ => false,
        };
        if seen {
            return Err(fail(directive, format_args!("duplicate :{tag}")));
        }
        match tag {
            "FOG" => fog_value = Some(fog(directive)?),
            "CAR_HEADLIGHT_STRENGTH" => headlight = Some(scalar(directive)?),
            "TRACK_WETNESS" => wetness = Some(scalar(directive)?),
            "SUN_FLARE_SIZE" => flare = Some(scalar(directive)?),
            "HEAT_HAZE_STRENGTH" => haze = Some(scalar(directive)?),
            "SNOW_DENSITY" => snow = Some(scalar(directive)?),
            _ => return Err(fail(directive, format_args!("unexpected :{tag}"))),
        }
    }
    let missing = |key: &str| Error::Parse(format!("Missing :{key}"));
    let fog = fog_value.ok_or_else(|| missing("FOG"))?;
    let car_headlight_strength = headlight.ok_or_else(|| missing("CAR_HEADLIGHT_STRENGTH"))?;
    let track_wetness = wetness.ok_or_else(|| missing("TRACK_WETNESS"))?;
    let sun_flare_size = flare.ok_or_else(|| missing("SUN_FLARE_SIZE"))?;
    Ok(TrackConfig {
        fog,
        car_headlight_strength,
        track_wetness,
        sun_flare_size,
        heat_haze_strength: haze,
        snow_density: snow,
    })
}

schema! {
    /// A `SURFACE.DAT` surface's fields: all required but `:RUMBLE`.
    SurfaceFields {
        "EFFECT_TYPE" => effect_type: id,
        "RUMBLE" => rumble: id,
        "FRICTION" => friction: scalar,
        "DRAG" => drag: scalar,
        "SURFACE_AI_GRIP_MODIFIER" => surface_ai_grip_modifier: scalar,
        "SURFACE_SINK_FACTOR" => surface_sink_factor: scalar,
        "BUMP_AMPLITUDE" => bump_amplitude: scalar,
        "BUMP_FREQUENCY" => bump_frequency: scalar,
        "SURFACE_SCALE_BUMPS" => surface_scale_bumps: boolean,
        "VALID_RACING_SURFACE" => valid_racing_surface: boolean,
    }
}

/// A `SURFACE.DAT` record.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceRecord {
    pub id: String,
    pub fields: SurfaceFields,
}

/// Parses `SURFACE.DAT`, like TypeScript's `parseSurfaceDatabase`: `:START`, then `:TYPE` records up to `:END`.
pub fn parse_surface_database(text: &str) -> Result<Database<SurfaceRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    mark(input.take(Some("START"))?)?;
    records(&mut input, "TYPE", false, |name, _, input| {
        Ok(SurfaceRecord {
            id: name.to_owned(),
            fields: fields(input, &["TYPE", "END"], &["RUMBLE"])?,
        })
    })
}
