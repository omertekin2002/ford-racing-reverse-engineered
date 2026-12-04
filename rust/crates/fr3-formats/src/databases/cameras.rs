//! The camera databases in `DATA/ASCII/CAMERAS/`: `CAMERAS.DAT`, the `CA_VPORT.DAT` viewports and the `CA_ALL.DAT`
//! and `CA_DEBUG.DAT` overrides: lines 1034–1157 of `databases.ts`.

use super::Error;
use super::grammar::{
    Directives, Quad, Row, Schema, TextDirective, TextRow, Vec3, arity, boolean, count_value, fail, flag, flattened,
    id, identifier, inline, integer, mark, quad, quoted, read_database_text, real, rows, scalar, tagged, token_arity,
    vec3,
};
use super::vehicles::numeric_row;

/// A row of reals whose count must be one of `allowed` (TypeScript's `specificNumbers`).
fn specific_numbers(row: &(impl Row + ?Sized), allowed: &[usize]) -> Result<Vec<f64>, Error> {
    let len = row.tokens().len();
    if !allowed.contains(&len) {
        let allowed: Vec<String> = allowed.iter().map(ToString::to_string).collect();
        return Err(fail(row, format_args!("expected {} values", allowed.join(", "))));
    }
    numeric_row(row, len)
}

/// `:CAMERA_SYSTEM_CAMERA_TYPE_SPECIFIC`: one or two reals.
fn camera_specific(row: &TextDirective) -> Result<Vec<f64>, Error> {
    specific_numbers(row, &[1, 2])
}

schema! {
    /// A camera's own fields, all optional. A repeated tag keeps its last value.
    CameraFields {
        "CAMERA_SYSTEM_CAMERA_FOV" => fov: scalar,
        "CAMERA_SYSTEM_CAMERA_TIME" => time: scalar,
        "CAMERA_SYSTEM_CAMERA_OFFSET" => offset: vec3,
        "CAMERA_SYSTEM_CAMERA_VIEWPORT_OFFSETS" => viewport_offsets: quad,
        "CAMERA_SYSTEM_CAMERA_SUBJECT_VISIBLE" => subject_visible: boolean,
        "CAMERA_SYSTEM_CAMERA_INITIALISE_BASE_ATTRIBS_ON_SUBJECT_CHANGE" =>
            initialise_base_attribs_on_subject_change: boolean,
        "CAMERA_SYSTEM_CAMERA_INITIALISE_SPECIFIC_ATTRIBS_ON_SUBJECT_CHANGE" =>
            initialise_specific_attribs_on_subject_change: boolean,
        "CAMERA_SYSTEM_CAMERA_SECONDARY" => secondary: id,
        "CAMERA_SYSTEM_CAMERA_TYPE_SPECIFIC" => type_specific: numbers = camera_specific,
    }
}

/// A mounting's `:CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC`.
#[derive(Clone, Debug, PartialEq)]
pub enum MountingSpecific {
    /// 1, 2, 3 or 5 reals.
    Parameters(Vec<f64>),
    /// A `MOUNTING_SUBJECT_BINDING_TYPE_*` identifier and three integers.
    SubjectBinding { binding: String, values: Vec3 },
}

fn mounting_specific(row: &(impl Row + ?Sized)) -> Result<MountingSpecific, Error> {
    if row
        .tokens()
        .first()
        .is_some_and(|token| token.starts_with("MOUNTING_SUBJECT_BINDING_TYPE_"))
    {
        arity(row, 4)?;
        let binding = identifier(row, 0)?;
        let values = [integer(row, 1)?, integer(row, 2)?, integer(row, 3)?];
        return Ok(MountingSpecific::SubjectBinding { binding, values });
    }
    Ok(MountingSpecific::Parameters(specific_numbers(row, &[1, 2, 3, 5])?))
}

/// A mounting's `:CAMERA_SYSTEM_MOUNTING_SHAKE`: a flag and four reals.
#[derive(Clone, Debug, PartialEq)]
pub struct MountingShake {
    pub enabled: bool,
    pub values: Quad,
}

/// A camera's mounting fields, all optional. A repeated tag keeps its last value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MountingFields {
    /// `:CAMERA_SYSTEM_MOUNTING_OFFSET`
    pub offset: Option<Vec3>,
    /// `:CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC`
    pub type_specific: Option<MountingSpecific>,
    /// `:CAMERA_SYSTEM_MOUNTING_SHAKE`
    pub shake: Option<MountingShake>,
}

impl MountingFields {
    /// The tags, in TypeScript's `mountingSchema` order.
    pub const TAGS: [&'static str; 3] = [
        "CAMERA_SYSTEM_MOUNTING_OFFSET",
        "CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC",
        "CAMERA_SYSTEM_MOUNTING_SHAKE",
    ];

    /// Decodes `directive` into its field, or fails with `unexpected :TAG` (TypeScript's `field`).
    fn set(&mut self, directive: &TextDirective) -> Result<(), Error> {
        match directive.tag.as_str() {
            "CAMERA_SYSTEM_MOUNTING_OFFSET" => self.offset = Some(vec3(directive)?),
            "CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC" => self.type_specific = Some(mounting_specific(directive)?),
            "CAMERA_SYSTEM_MOUNTING_SHAKE" => {
                arity(directive, 5)?;
                let enabled = flag(directive, 0)?;
                let values = [
                    real(directive, 1)?,
                    real(directive, 2)?,
                    real(directive, 3)?,
                    real(directive, 4)?,
                ];
                self.shake = Some(MountingShake { enabled, values });
            }
            tag => return Err(fail(directive, format_args!("unexpected :{tag}"))),
        }
        Ok(())
    }
}

/// How strongly a camera follows one subject: `:CAMERA_SYSTEM_MOUNTING_SUBJECT_SCALE_VALUE`'s rows.
#[derive(Clone, Debug, PartialEq)]
pub struct SubjectScale {
    pub subject_id: String,
    pub scale: f64,
}

/// A `CAMERAS.DAT` camera.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraDefinition {
    pub subtype: String,
    pub group: String,
    pub label: String,
    pub level: String,
    pub fields: CameraFields,
    pub mounting: MountingFields,
    pub subject_scales: Vec<SubjectScale>,
}

/// A directive with its rows' tokens moved onto its own line and no rows, as TypeScript hands each camera field to
/// its decoder.
fn flat_directive(directive: &TextDirective) -> TextDirective {
    let flat = flattened(directive);
    TextDirective {
        tag: directive.tag.clone(),
        line: flat.line,
        tokens: flat.tokens,
        rows: Vec::new(),
    }
}

/// Parses `CAMERAS.DAT`, like TypeScript's `parseCameraDatabase`: each `:CAMERA_SYSTEM_CAMERA` (subtype, group,
/// quoted label and level, over as many lines as they like), its fields up to `:CAMERA_SYSTEM_CAMERA_CREATE`, then
/// its mounting fields and subject scales up to `:CAMERA_SYSTEM_MOUNTING_CREATE`.
pub fn parse_camera_database(text: &str) -> Result<Vec<CameraDefinition>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut cameras = Vec::new();
    while !input.done() {
        let start = flattened(input.take(Some("CAMERA_SYSTEM_CAMERA"))?);
        arity(&start, 4)?;
        let mut fields = CameraFields::default();
        while input.peek() != Some("CAMERA_SYSTEM_CAMERA_CREATE") {
            fields.set(&flat_directive(input.take(None)?))?;
        }
        mark_create(&mut input, "CAMERA_SYSTEM_CAMERA_CREATE")?;

        let mut mounting = MountingFields::default();
        let mut subject_scales = Vec::new();
        while input.peek() != Some("CAMERA_SYSTEM_MOUNTING_CREATE") {
            let directive = input.take(None)?;
            if directive.tag == "CAMERA_SYSTEM_MOUNTING_SUBJECT_SCALE_VALUE" {
                let scales = rows(directive, count_value(directive)?, |row| {
                    arity(row, 2)?;
                    Ok(SubjectScale {
                        subject_id: quoted(row, 0)?,
                        scale: real(row, 1)?,
                    })
                })?;
                subject_scales.extend(scales);
            } else {
                mounting.set(&flat_directive(directive))?;
            }
        }
        mark_create(&mut input, "CAMERA_SYSTEM_MOUNTING_CREATE")?;
        cameras.push(CameraDefinition {
            subtype: identifier(&start, 0)?,
            group: identifier(&start, 1)?,
            label: quoted(&start, 2)?,
            level: identifier(&start, 3)?,
            fields,
            mounting,
            subject_scales,
        });
    }
    Ok(cameras)
}

fn mark_create(input: &mut Directives<'_>, tag: &str) -> Result<(), Error> {
    mark(input.take(Some(tag))?)
}

/// One aspect ratio's viewports: the full-screen one and the two split-screen halves.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewportAspect {
    pub aspect_ratio: String,
    pub single: Quad,
    pub split: [Quad; 2],
}

/// A `CA_VPORT.DAT` `:CAMERA_SYSTEM_DIRECTOR_VIEWPORT`: its type and two aspect-ratio groups.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewportConfiguration {
    pub viewport_type: String,
    pub aspects: [ViewportAspect; 2],
}

/// Parses `CA_VPORT.DAT`, like TypeScript's `parseCameraViewports`: each block is exactly nine rows, the type, then
/// per aspect ratio its identifier, the single viewport and the two split ones.
pub fn parse_camera_viewports(text: &str) -> Result<Vec<ViewportConfiguration>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    let mut configurations = Vec::new();
    while !input.done() {
        let block = input.take(Some("CAMERA_SYSTEM_DIRECTOR_VIEWPORT"))?;
        token_arity(block, 0)?;
        let [kind, rest @ ..] = block.rows.as_slice() else {
            return Err(fail(block, "expected a viewport type and two aspect-ratio groups"));
        };
        if rest.len() != 8 {
            return Err(fail(block, "expected a viewport type and two aspect-ratio groups"));
        }
        let viewport_type = id(kind)?;
        let aspect = |group: &[TextRow]| -> Result<ViewportAspect, Error> {
            Ok(ViewportAspect {
                aspect_ratio: id(&group[0])?,
                single: quad(&group[1])?,
                split: [quad(&group[2])?, quad(&group[3])?],
            })
        };
        let aspects = [aspect(&rest[..4])?, aspect(&rest[4..])?];
        configurations.push(ViewportConfiguration { viewport_type, aspects });
    }
    Ok(configurations)
}

/// A camera override (`CA_ALL.DAT`, `CA_DEBUG.DAT`): the camera subtype it applies to and its field of view.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraOverride {
    pub subtype: String,
    /// The field of view, read without a C-style `f` suffix.
    pub fov: f64,
    /// The field of view as written, suffix included.
    pub source_token: String,
}

/// A real number that may end in one `f` or `F` (TypeScript's `suffixedReal`).
fn suffixed_real(row: &(impl Row + ?Sized), index: usize) -> Result<f64, Error> {
    let token = row.tokens().get(index).map_or("", String::as_str);
    let value = token.strip_suffix(['f', 'F']).unwrap_or(token);
    real(
        &TextRow {
            line: row.line(),
            tokens: vec![value.to_owned()],
        },
        0,
    )
}

/// Parses a camera override, like TypeScript's `parseCameraOverride`: one subtype row before the directives, then
/// only `:CAMERA_SYSTEM_CAMERA_FOV` with one value.
pub fn parse_camera_override(text: &str) -> Result<CameraOverride, Error> {
    let read = read_database_text(text)?;
    let [subtype] = read.preamble.as_slice() else {
        return Err(Error::Parse("Expected one camera override subtype".to_owned()));
    };
    let mut input = Directives::new(&read.directives);
    let fov = inline(input.take(Some("CAMERA_SYSTEM_CAMERA_FOV"))?)?;
    arity(fov, 1)?;
    input.end(false)?;
    Ok(CameraOverride {
        subtype: id(subtype)?,
        fov: suffixed_real(fov, 0)?,
        source_token: fov.tokens[0].clone(),
    })
}
