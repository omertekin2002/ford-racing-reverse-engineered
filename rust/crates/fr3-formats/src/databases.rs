//! The `DATA/ASCII/**/*.DAT` text databases that describe the cars, tracks, cameras, races and career. Ports
//! `engine/src/formats/databases.ts`.
//!
//! **Only for the older crates**: numbers are rounded correctly here, which the original does not do, and its loaders'
//! defaults and derived values are missing. The port uses [`crate::data`].
//!
//! Every database shares one line-based grammar, ported in [`grammar`]: `:TAG` directives (or `TAG:`, or the
//! `BEGIN:EFFECT`/`END:EFFECT` markers) with their inline tokens and the rows of tokens that follow them. This slice
//! ports that grammar; the ten vehicle databases in `DATA/ASCII/CARS/` with [`resolve_car_config`], which gathers a
//! car's records the way the physics needs them; the track databases (the racing lines in `DATA/ASCII/TRACKS/` and
//! `AI_DFLT.DAT` with [`parse_racing_line`], `TRACKS.DAT`, the `GATE/MAIN/` gates, the `3DDATA/TRACKS/CONFIGS/*.cfg`
//! configs and `SURFACE.DAT`); and the camera databases in `DATA/ASCII/CAMERAS/` (`CAMERAS.DAT`, `CA_VPORT.DAT` and the
//! `CA_ALL.DAT`/`CA_DEBUG.DAT` overrides); and the race and career databases (`GAMEDATA.DAT`, the `DIFFMULT/` tables,
//! `GAMEPLAY/RULES.DAT`, the `GAMEPLAY/*.DAT` race definitions and quick races, `WORLD.DAT`, `COMP.DAT`, the `REWARD/`
//! objectives and `UNLOCK/UNLOCK.DAT`); the sound databases (`ENGSND.DAT`, `VOLUMES.DAT`, `SOUND/SND_TRKS.DAT`, each
//! track's `STATIC.DAT`, `ANIMATED.DAT` and `REVERB.DAT`, and `SPEECH.DAT`); and the track extras (`TRK_PART.TPE`, the
//! `BONUS/` and `CONES/` files, the `TIME/` and `TUNING/` group values and the `VIBRATE/` patterns). That is every
//! parser `databases.ts` exports.
//!
//! Like TypeScript, the parsers work on text already decoded ([`decode_database_text`] decodes bytes the way
//! `vfs.readText` does) and follow JavaScript's string rules: `trim` and `\s` cover Unicode whitespace (U+FEFF and
//! U+00A0 among them), while tags, identifiers and numbers are ASCII-only, because TypeScript's regular expressions
//! have no `u` flag. Numbers are JavaScript numbers (`f64`s), integers included, so `-0` survives as TypeScript keeps
//! it, and every `Math.fround` is kept. Malformed input is an [`Error`] carrying TypeScript's exact message, never a
//! panic.

use std::fmt;

/// Defines a field schema: a struct with an optional field per tag, and its [`grammar::Schema`] implementation,
/// like a TypeScript `FieldSchema` object and the `Partial<Fields<S>>` it fills. Each field names its kind, which sets
/// its type and [`grammar::FieldValue`], and is decoded by the function of the same name in scope, or by the one named
/// after `=` (`"TAG" => field: numbers = camera_specific`).
macro_rules! schema {
    ($(#[$meta:meta])* $name:ident { $($tag:literal => $field:ident: $kind:ident $(= $decode:path)?),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name {
            $(#[doc = concat!("`:", $tag, "`")] pub $field: Option<schema!(@type $kind)>,)*
        }

        impl $crate::databases::grammar::Schema for $name {
            const TAGS: &'static [&'static str] = &[$($tag),*];

            fn set(
                &mut self,
                directive: &$crate::databases::grammar::TextDirective,
            ) -> Result<(), $crate::databases::Error> {
                match directive.tag.as_str() {
                    $($tag => self.$field = Some(schema!(@decode $kind $($decode)?)(directive)?),)*
                    _ => {
                        return Err($crate::databases::grammar::fail(
                            directive,
                            format_args!("unexpected :{}", directive.tag),
                        ))
                    }
                }
                Ok(())
            }

            fn has(&self, tag: &str) -> bool {
                match tag {
                    $($tag => self.$field.is_some(),)*
                    _ => false,
                }
            }

            fn values(&self) -> Vec<(&'static str, Option<$crate::databases::grammar::FieldValue<'_>>)> {
                vec![$(($tag, self.$field.as_ref().map(|value| schema!(@value $kind value))),)*]
            }
        }
    };
    (@decode $kind:ident) => { $kind };
    (@decode $kind:ident $decode:path) => { $decode };
    (@type scalar) => { f64 };
    (@type whole) => { f64 };
    (@type id) => { String };
    (@type label) => { String };
    (@type boolean) => { bool };
    (@type pair) => { $crate::databases::grammar::Pair };
    (@type vec3) => { $crate::databases::grammar::Vec3 };
    (@type rgb) => { $crate::databases::grammar::Vec3 };
    (@type quad) => { $crate::databases::grammar::Quad };
    (@type difficulty) => { $crate::databases::DifficultyLevel };
    (@type numbers) => { Vec<f64> };
    (@type curve) => { Vec<$crate::databases::grammar::Pair> };
    (@value scalar $value:ident) => { $crate::databases::grammar::FieldValue::Number(*$value) };
    (@value whole $value:ident) => { $crate::databases::grammar::FieldValue::Number(*$value) };
    (@value id $value:ident) => { $crate::databases::grammar::FieldValue::Identifier($value) };
    (@value label $value:ident) => { $crate::databases::grammar::FieldValue::Identifier($value) };
    (@value boolean $value:ident) => { $crate::databases::grammar::FieldValue::Flag(*$value) };
    (@value pair $value:ident) => { $crate::databases::grammar::FieldValue::Numbers(&$value[..]) };
    (@value vec3 $value:ident) => { $crate::databases::grammar::FieldValue::Numbers(&$value[..]) };
    (@value rgb $value:ident) => { $crate::databases::grammar::FieldValue::Numbers(&$value[..]) };
    (@value quad $value:ident) => { $crate::databases::grammar::FieldValue::Numbers(&$value[..]) };
    (@value difficulty $value:ident) => { $crate::databases::grammar::FieldValue::Identifier($value.name()) };
    (@value numbers $value:ident) => { $crate::databases::grammar::FieldValue::Numbers(&$value[..]) };
    (@value curve $value:ident) => { $crate::databases::grammar::FieldValue::Curve($value) };
}

mod cameras;
mod extras;
pub mod grammar;
mod race;
mod sound;
mod tracks;
mod vehicles;

pub use cameras::*;
pub use extras::*;
pub use grammar::{Database, DatabaseText, Pair, Quad, TextDirective, TextRow, Vec3, read_database_text};
pub use race::*;
pub use sound::*;
pub use tracks::*;
pub use vehicles::*;

/// Why a database could not be read or a car resolved. The message is TypeScript's.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// What TypeScript throws: `Line 12: invalid real number "x"`, `Missing :BRAKE_SPEED`, `Unknown car "X"`, ...
    Parse(String),
    /// `Failed to load DATA/ASCII/CARS/<file>`, from [`load_vehicle_databases`], with the read or parse error as its
    /// source, like TypeScript's `cause`.
    Load {
        path: String,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(message) => f.write_str(message),
            Self::Load { path, .. } => write!(f, "Failed to load {path}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Parse(_) => None,
            Self::Load { source, .. } => Some(source.as_ref()),
        }
    }
}

/// Decodes a database's bytes as `new TextDecoder().decode` does (TypeScript's `vfs.readText`): UTF-8, one leading
/// byte order mark dropped, and each maximal invalid subsequence replaced with U+FFFD.
pub fn decode_database_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests;
