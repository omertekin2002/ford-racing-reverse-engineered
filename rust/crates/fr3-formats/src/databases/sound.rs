//! The sound databases: `ENGSND.DAT`, `VOLUMES.DAT`, `SOUND/SND_TRKS.DAT`, each track's `SOUND/<region>/<track>/`
//! `STATIC.DAT`, `ANIMATED.DAT` (or `ANIM.DAT`) and `REVERB.DAT`, and `SPEECH.DAT`: lines 1257–1389 and 1476–1487 of
//! `databases.ts`.

use super::Error;
use super::grammar::{
    Database, Directives, Quad, Row, TextDirective, TextRow, Vec3, arity, count_value, fail, fields, flattened, id,
    identifier, inline, integer, mark, quad, quoted, read_database_text, real, records, scalar, tagged, token_arity,
};
use crate::js_map::JsMap;

schema! {
    /// An `ENGSND.DAT` profile's own fields. Every field is set.
    EngineSoundFields {
        "BANK" => bank: id,
        "ENGINE_PITCH_MODIFIER" => engine_pitch_modifier: scalar,
    }
}

/// `:SOUND_SAMPLE_EDIT_POINTS`: four reals, inline or spread over the rows after it.
fn edit_points(directive: &TextDirective) -> Result<Quad, Error> {
    quad(&flattened(directive))
}

schema! {
    /// A `:SOUND_INFO` sample's fields: every one but `:SOUND_SAMPLE_EDIT_POINTS` is set.
    SoundSampleFields {
        "START_RPM" => start_rpm: scalar,
        "RPM_TO_HZ" => rpm_to_hz: scalar,
        "SOUND_SAMPLE_MAX_VOLUME" => sound_sample_max_volume: scalar,
        "SOUND_SAMPLE_EDIT_POINTS" => sound_sample_edit_points: quad = edit_points,
    }
}

/// An engine sound profile's `:SOUND_INFO` sample.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineSoundSample {
    pub sample_type: String,
    pub start_rpm: f64,
    pub rpm_to_hz: f64,
    pub max_volume: f64,
    pub edit_points: Option<Quad>,
}

/// An engine sound profile's `:CROSSFADE_INFO`: its type and the four values in the rows after `:TYPE`.
#[derive(Clone, Debug, PartialEq)]
pub struct Crossfade {
    pub crossfade_type: String,
    pub values: Quad,
}

/// An `ENGSND.DAT` engine sound profile.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineSoundRecord {
    pub id: String,
    pub bank: String,
    pub pitch_modifier: f64,
    pub samples: Vec<EngineSoundSample>,
    pub crossfades: Vec<Crossfade>,
}

/// Parses `ENGSND.DAT`, like TypeScript's `parseEngineSoundDatabase`: `:NAME` records with `:BANK` and
/// `:ENGINE_PITCH_MODIFIER`, then any mix of `:SOUND_INFO` blocks (`:TYPE` and the sample's fields) and
/// `:CROSSFADE_INFO` blocks (`:TYPE <type>` followed by four values in rows), up to `:END`.
pub fn parse_engine_sound_database(text: &str) -> Result<Database<EngineSoundRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "NAME", false, |name, _, input| {
        const BOUNDARIES: &[&str] = &["NAME", "END", "SOUND_INFO", "CROSSFADE_INFO"];
        let own: EngineSoundFields = fields(input, BOUNDARIES, &[])?;
        let mut samples = Vec::new();
        let mut crossfades = Vec::new();
        while let Some(tag @ ("SOUND_INFO" | "CROSSFADE_INFO")) = input.peek() {
            mark(input.take(None)?)?;
            let type_row = input.take(Some("TYPE"))?;
            if tag == "CROSSFADE_INFO" {
                token_arity(type_row, 1)?;
                let crossfade_type = identifier(type_row, 0)?;
                let values = quad(&TextRow {
                    line: type_row.line,
                    tokens: type_row
                        .rows
                        .iter()
                        .flat_map(|row| row.tokens.iter().cloned())
                        .collect(),
                })?;
                crossfades.push(Crossfade { crossfade_type, values });
            } else {
                let sample_type = id(inline(type_row)?)?;
                let values: SoundSampleFields = fields(input, BOUNDARIES, &["SOUND_SAMPLE_EDIT_POINTS"])?;
                samples.push(EngineSoundSample {
                    sample_type,
                    start_rpm: values.start_rpm.unwrap_or_default(),
                    rpm_to_hz: values.rpm_to_hz.unwrap_or_default(),
                    max_volume: values.sound_sample_max_volume.unwrap_or_default(),
                    edit_points: values.sound_sample_edit_points,
                });
            }
        }
        Ok(EngineSoundRecord {
            id: name.to_owned(),
            bank: own.bank.unwrap_or_default(),
            pitch_modifier: own.engine_pitch_modifier.unwrap_or_default(),
            samples,
            crossfades,
        })
    })
}

/// A `VOLUMES.DAT` mode: each sound type's level, in `Map` order.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeMode {
    pub id: String,
    /// Keyed by the type exactly as written.
    pub levels: JsMap<String, f64>,
}

/// Parses `VOLUMES.DAT`, like TypeScript's `parseVolumeDatabase`: `:TYPE <mode>` blocks, each followed by `<type>
/// <level>` rows, up to `:END`. A repeated mode (ignoring case) or a repeated type within a mode is an error.
pub fn parse_volume_database(text: &str) -> Result<Database<VolumeMode>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut result = Database::new();
    while input.peek() != Some("END") {
        let block = input.take(Some("TYPE"))?;
        token_arity(block, 1)?;
        let name = identifier(block, 0)?;
        let key = name.to_ascii_lowercase();
        if result.contains_key(&key) {
            return Err(fail(block, format_args!("duplicate volume mode \"{name}\"")));
        }
        let mut levels = JsMap::new();
        for row in &block.rows {
            arity(row, 2)?;
            let level_type = identifier(row, 0)?;
            if levels.contains_key(&level_type) {
                return Err(fail(row, format_args!("duplicate volume type \"{level_type}\"")));
            }
            let level = real(row, 1)?;
            levels.set(level_type, level);
        }
        result.set(key, VolumeMode { id: name, levels });
    }
    input.end(true)?;
    Ok(result)
}

/// Parses `SOUND/SND_TRKS.DAT`, like TypeScript's `parseSoundTracks`: no directives, a count row, then that many rows
/// of one track identifier each.
pub fn parse_sound_tracks(text: &str) -> Result<Vec<String>, Error> {
    let read = read_database_text(text)?;
    let invalid = || Error::Parse("Invalid sound track list".to_owned());
    let [count, tracks @ ..] = read.preamble.as_slice() else {
        return Err(invalid());
    };
    if !read.directives.is_empty() || count_value(count)? != tracks.len() as f64 {
        return Err(invalid());
    }
    tracks.iter().map(id).collect()
}

/// A `STATIC.DAT` `:SOUND_EFFECT`: a sound placed in the track.
#[derive(Clone, Debug, PartialEq)]
pub struct StaticSound {
    pub sample_id: String,
    pub sample_index: f64,
    pub position: Vec3,
    pub parameters: Quad,
    pub flag: f64,
    pub value: f64,
    /// The twelfth value, when the row has one.
    pub extra: Option<f64>,
}

/// An `ANIMATED.DAT` `:SOUND_EFFECT`: a sound tied to a scene animation.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimatedSound {
    pub animation_type: String,
    pub sample_id: String,
    pub parameters: Vec3,
}

/// Reads a file of rowless `:SOUND_EFFECT` directives, TypeScript's `soundEffects`.
fn sound_effects<T>(text: &str, mut parse: impl FnMut(&TextDirective) -> Result<T, Error>) -> Result<Vec<T>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut effects = Vec::new();
    while !input.done() {
        effects.push(parse(inline(input.take(Some("SOUND_EFFECT"))?)?)?);
    }
    Ok(effects)
}

/// Parses a `STATIC.DAT`, like TypeScript's `parseStaticSounds`: `:SOUND_EFFECT` rows of a quoted sample, its index,
/// a position, four parameters, a flag, a value and an optional twelfth integer.
pub fn parse_static_sounds(text: &str) -> Result<Vec<StaticSound>, Error> {
    sound_effects(text, |row| {
        let len = row.tokens().len();
        if len != 11 && len != 12 {
            return Err(fail(row, "expected 11 or 12 static sound values"));
        }
        Ok(StaticSound {
            sample_id: quoted(row, 0)?,
            sample_index: integer(row, 1)?,
            position: [real(row, 2)?, real(row, 3)?, real(row, 4)?],
            parameters: [real(row, 5)?, real(row, 6)?, real(row, 7)?, real(row, 8)?],
            flag: integer(row, 9)?,
            value: integer(row, 10)?,
            extra: if len == 12 { Some(integer(row, 11)?) } else { None },
        })
    })
}

/// Parses an `ANIMATED.DAT` (or `ANIM.DAT`), like TypeScript's `parseAnimatedSounds`: `:SOUND_EFFECT` rows of an
/// animation type, a quoted sample and three parameters.
pub fn parse_animated_sounds(text: &str) -> Result<Vec<AnimatedSound>, Error> {
    sound_effects(text, |row| {
        arity(row, 5)?;
        Ok(AnimatedSound {
            animation_type: identifier(row, 0)?,
            sample_id: quoted(row, 1)?,
            parameters: [real(row, 2)?, real(row, 3)?, real(row, 4)?],
        })
    })
}

/// Parses a `REVERB.DAT`, like TypeScript's `parseReverbSounds`: `:SOUND_EFFECT` rows of four reals.
pub fn parse_reverb_sounds(text: &str) -> Result<Vec<Quad>, Error> {
    sound_effects(text, quad)
}

/// A `SPEECH.DAT` group: the samples one commentary cue picks from.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeechGroup {
    pub id: String,
    pub samples: Vec<String>,
}

/// Parses `SPEECH.DAT`, like TypeScript's `parseSpeechDatabase`: `:TYPE` records of `:SOUND_SAMPLE`s, up to `:END`.
pub fn parse_speech_database(text: &str) -> Result<Database<SpeechGroup>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", false, |name, _, input| {
        let mut samples = Vec::new();
        while input.peek() == Some("SOUND_SAMPLE") {
            samples.push(id(inline(input.take(Some("SOUND_SAMPLE"))?)?)?);
        }
        Ok(SpeechGroup {
            id: name.to_owned(),
            samples,
        })
    })
}
