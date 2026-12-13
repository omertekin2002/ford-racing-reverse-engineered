//! The track extras: `TRK_PART.TPE`'s particle effects, the `BONUS/` and `CONES/` placements, the `TIME/TIME.DAT` and
//! `TUNING/*.DAT` per-track group values and the `VIBRATE/` force-feedback patterns: lines 1391–1474 and 1608–1625 of
//! `databases.ts`.

use super::Error;
use super::grammar::{
    Database, Directives, Row, Vec3, arity, fail, fields, id, identifier, inline, integer, label, mark, real, records,
    scalar, suffixed_real, tagged,
};
use crate::js_map::JsMap;

schema! {
    /// A `TRK_PART.TPE` effect. Every field is set.
    TrackParticle {
        "EFFECT_NAME" => effect_name: label,
        "MAYA_NAME" => maya_name: label,
        "VELOCITY_MAGNITUDE" => velocity_magnitude: scalar,
    }
}

/// Parses `TRK_PART.TPE`, like TypeScript's `parseTrackParticles`: `BEGIN:EFFECT` … `END:EFFECT` blocks of the three
/// fields, to the end of the file.
pub fn parse_track_particles(text: &str) -> Result<Vec<TrackParticle>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut particles = Vec::new();
    while !input.done() {
        mark(input.take(Some("BEGIN_EFFECT"))?)?;
        particles.push(fields(&mut input, &["END_EFFECT"], &[])?);
        mark(input.take(Some("END_EFFECT"))?)?;
    }
    Ok(particles)
}

schema! {
    /// A `BONUS/*.DAT` bonus placed along the racing line. Every field is set.
    TrackBonus {
        "TYPE" => bonus_type: id,
        "INTERPOLANT" => interpolant: scalar,
        "OFFSET" => offset: scalar,
    }
}

/// Parses a `BONUS/*.DAT` file, like TypeScript's `parseTrackBonuses`: `:BONUS` blocks of the three fields, then
/// `:END_SUB_SCRIPT` and the end of the file (no `:END`).
pub fn parse_track_bonuses(text: &str) -> Result<Vec<TrackBonus>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut bonuses = Vec::new();
    while input.peek() == Some("BONUS") {
        mark(input.take(Some("BONUS"))?)?;
        bonuses.push(fields(&mut input, &["BONUS", "END_SUB_SCRIPT"], &[])?);
    }
    mark(input.take(Some("END_SUB_SCRIPT"))?)?;
    input.end(false)?;
    Ok(bonuses)
}

/// A `:POSITION` of three reals, each of which may end in `f` (TypeScript's `positionWithSuffix`).
fn position_with_suffix(row: &(impl Row + ?Sized)) -> Result<Vec3, Error> {
    arity(row, 3)?;
    Ok([suffixed_real(row, 0)?, suffixed_real(row, 1)?, suffixed_real(row, 2)?])
}

/// A `CONES/*.DAT` entry.
#[derive(Clone, Debug, PartialEq)]
pub enum TrackCone {
    /// `:CONE`: a cone at an interpolant along the track.
    Cone { interpolant: f64, position: Vec3 },
    /// `:TRIGGER`: a typed trigger.
    Trigger { trigger_type: String, position: Vec3 },
}

/// Parses a `CONES/*.DAT` file, like TypeScript's `parseTrackCones`: `:CONE` (`:INTERPOLANT`, `:POSITION`) and
/// `:TRIGGER` (`:TYPE`, `:POSITION`) blocks in any order, up to `:END`.
pub fn parse_track_cones(text: &str) -> Result<Vec<TrackCone>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut cones = Vec::new();
    while input.peek() != Some("END") {
        let block = input.take(None)?;
        mark(block)?;
        match block.tag.as_str() {
            "CONE" => {
                let interpolant = scalar(inline(input.take(Some("INTERPOLANT"))?)?)?;
                let position = position_with_suffix(input.take(Some("POSITION"))?)?;
                cones.push(TrackCone::Cone { interpolant, position });
            }
            "TRIGGER" => {
                let trigger_type = id(inline(input.take(Some("TYPE"))?)?)?;
                let position = position_with_suffix(input.take(Some("POSITION"))?)?;
                cones.push(TrackCone::Trigger { trigger_type, position });
            }
            _ => return Err(fail(block, "expected :CONE or :TRIGGER")),
        }
    }
    input.end(true)?;
    Ok(cones)
}

/// A `TIME/TIME.DAT` or `TUNING/*.DAT` track: three values per car group, in `Map` order.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackGroupValues {
    pub id: String,
    /// Keyed by the group exactly as written.
    pub car_groups: JsMap<String, Vec3>,
}

/// `TrackGroupValuesOptions`: how [`parse_track_group_values_with`] treats a repeated track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrackGroupValuesOptions {
    /// Accept a track repeated with exactly the same car groups and values (the repeat is dropped). Off by default:
    /// only `TUNING/DRTIME.DAT`, which repeats its fourteen reverse tracks (`ENGAR` first) with identical rows, needs
    /// it. A repeat with any different row still fails.
    pub identical_duplicate_tracks: bool,
}

/// Parses `TIME/TIME.DAT` or a `TUNING/*.DAT` table, like TypeScript's `parseTrackGroupValues`: `:TRACK` blocks of
/// `:CAR_GROUP_TYPE <group> <a> <b> <c>` rows (each value may end in `f`), then an optional `:END` and the end of the
/// file. A repeated track (ignoring case) or a repeated group within a track is an error.
pub fn parse_track_group_values(text: &str) -> Result<Database<TrackGroupValues>, Error> {
    parse_track_group_values_with(text, TrackGroupValuesOptions::default())
}

/// [`parse_track_group_values`] with TypeScript's `options`: with `identical_duplicate_tracks`, a repeated track whose
/// rows match the first one's (`Object.is` on every value, groups in any order) is dropped, and one whose rows differ
/// fails with `duplicate track "<id>" with different rows`.
pub fn parse_track_group_values_with(
    text: &str,
    options: TrackGroupValuesOptions,
) -> Result<Database<TrackGroupValues>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut tracks: Database<TrackGroupValues> = Database::new();
    while input.peek() == Some("TRACK") {
        let start = input.take(Some("TRACK"))?;
        let track_id = id(inline(start)?)?;
        let key = track_id.to_ascii_lowercase();
        let repeated = tracks.contains_key(&key);
        if repeated && !options.identical_duplicate_tracks {
            return Err(fail(start, format_args!("duplicate track \"{track_id}\"")));
        }
        let mut car_groups = JsMap::new();
        while input.peek() == Some("CAR_GROUP_TYPE") {
            let group = inline(input.take(Some("CAR_GROUP_TYPE"))?)?;
            arity(group, 4)?;
            let name = identifier(group, 0)?;
            if car_groups.contains_key(&name) {
                return Err(fail(group, format_args!("duplicate car group \"{name}\"")));
            }
            let values = [
                suffixed_real(group, 1)?,
                suffixed_real(group, 2)?,
                suffixed_real(group, 3)?,
            ];
            car_groups.set(name, values);
        }
        if repeated {
            if !same_car_groups(&tracks.get(&key).unwrap().car_groups, &car_groups) {
                return Err(fail(
                    start,
                    format_args!("duplicate track \"{track_id}\" with different rows"),
                ));
            }
            continue;
        }
        tracks.set(
            key,
            TrackGroupValues {
                id: track_id,
                car_groups,
            },
        );
    }
    let terminated = input.peek() == Some("END");
    input.end(terminated)?;
    Ok(tracks)
}

/// `sameCarGroups`: the same groups, each with the same three values under `Object.is` (every NaN alike, 0 and -0
/// apart).
fn same_car_groups(a: &JsMap<String, Vec3>, b: &JsMap<String, Vec3>) -> bool {
    let same = |x: f64, y: f64| (x.is_nan() && y.is_nan()) || x.to_bits() == y.to_bits();
    a.len() == b.len()
        && a.iter().all(|(name, values)| {
            b.get(name)
                .is_some_and(|other| values.iter().zip(other).all(|(&x, &y)| same(x, y)))
        })
}

/// The two DRAFTING tuning tables (`DATA/ASCII/TUNING/`, TypeScript's `DraftingTables`), keyed like OVERTAKE's: the
/// lower-case track id, then the car's `TIME_CAR_GROUP_TYPE`, with EASY / MEDIUM / HARD values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DraftingTables {
    /// `DRTIME.DAT`, "DRAFTING TIME LIMITS": seconds; "any value other than 0.0f will override the default of 90
    /// seconds".
    pub time: Database<TrackGroupValues>,
    /// `DRMOD.DAT`, "DRAFTING AI MOD": "any value other than -0.1f will override the defaults set in gamedata.dat".
    pub ai_mod: Database<TrackGroupValues>,
}

/// `DRAFTING_TABLE_FILES`: the `time` and `ai_mod` tables' files.
pub const DRAFTING_TABLE_FILES: [&str; 2] = ["DRTIME.DAT", "DRMOD.DAT"];

/// `loadDraftingTables`: DRAFTING's tuning tables, read through `read_text` (`None` for a file that is not there).
/// `DRTIME.DAT` repeats its reverse tracks with identical rows, which only these tables accept
/// (`identical_duplicate_tracks`); every other table keeps the strict parse. A missing file loads as an empty table.
/// A file that cannot be read or parsed fails with `Failed to load DATA/ASCII/TUNING/<file>`, its cause as the source.
pub fn load_drafting_tables<E>(
    mut read_text: impl FnMut(&str) -> Option<Result<String, E>>,
) -> Result<DraftingTables, Error>
where
    E: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let mut load = |file: &str| -> Result<Database<TrackGroupValues>, Error> {
        let path = format!("DATA/ASCII/TUNING/{file}");
        let Some(text) = read_text(&path) else {
            return Ok(Database::new());
        };
        let text = text.map_err(|source| Error::Load {
            path: path.clone(),
            source: source.into(),
        })?;
        parse_track_group_values_with(
            &text,
            TrackGroupValuesOptions {
                identical_duplicate_tracks: true,
            },
        )
        .map_err(|cause| Error::Load {
            path,
            source: Box::new(cause),
        })
    };
    let [time, ai_mod] = DRAFTING_TABLE_FILES;
    Ok(DraftingTables {
        time: load(time)?,
        ai_mod: load(ai_mod)?,
    })
}

/// One step of a vibration pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct VibrationStep {
    pub index: f64,
    pub parameters: Vec3,
}

/// A `VIBRATE/*.DAT` force-feedback pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct VibrationPattern {
    pub id: String,
    pub steps: Vec<VibrationStep>,
}

/// Parses a `VIBRATE/*.DAT` file, like TypeScript's `parseVibrationPatterns`: `:BEGIN_VIBRATION` records of `:STEP
/// <index> <a> <b> <c>` rows, each closed by `:END_VIBRATION` or by the next `:BEGIN_VIBRATION` (as the demo's PS2
/// `SKID` is), up to `:END`.
pub fn parse_vibration_patterns(text: &str) -> Result<Database<VibrationPattern>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "BEGIN_VIBRATION", false, |name, _, input| {
        let mut steps = Vec::new();
        while input.peek() == Some("STEP") {
            let row = inline(input.take(Some("STEP"))?)?;
            arity(row, 4)?;
            steps.push(VibrationStep {
                index: integer(row, 0)?,
                parameters: [real(row, 1)?, real(row, 2)?, real(row, 3)?],
            });
        }
        if input.peek() != Some("BEGIN_VIBRATION") {
            mark(input.take(Some("END_VIBRATION"))?)?;
        }
        Ok(VibrationPattern {
            id: name.to_owned(),
            steps,
        })
    })
}
