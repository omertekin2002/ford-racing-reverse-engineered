//! Loudness and the sounds of the tracks: `VOLUMES.DAT`, `SOUND/SND_TRKS.DAT`, `SOUND/<location>/<track>/*.DAT`.

use super::names::{ANIMATED_OBJECTS, LOCATIONS, VOLUME_MODES, VOLUMES};
use super::tracks::Track;
use super::{Files, Result, Scanner, Tag, with_file};
use fr3_base::Vec3;
use fr3_base::vec::vec3;

/// 0x51d050: factors by index of [`VOLUME_MODES`] and of [`VOLUMES`] (0x8f90f8).
pub fn volumes(files: Files) -> Result<[[f32; 12]; 4]> {
    with_file(files, "DATA/ASCII/VOLUMES.DAT", |s| {
        let mut table = [[0.0; 12]; 4];
        loop {
            match s.tag() {
                Tag::End => return Ok(table),
                Tag::Name("TYPE") => {
                    let mode = s.choice(&VOLUME_MODES)? as usize;
                    for _ in 0..11 {
                        let kind = s.choice(&VOLUMES)? as usize;
                        table[mode][kind] = s.float()?;
                    }
                }
                tag => return s.unexpected(tag),
            }
        }
    })
}

/// 0x4dbbd0: the tracks that have ambient sounds.
pub fn tracks_with_sound(files: Files) -> Result<Vec<String>> {
    with_file(files, "DATA/ASCII/SOUND/SND_TRKS.DAT", |s| {
        (0..s.int()?).map(|_| s.text(0x40)).collect()
    })
}

/// A sound at a place (STATIC.DAT, 0x4dba00).
#[derive(Clone, Debug, PartialEq)]
pub struct StaticSound {
    /// Name of the sample in the track's bank.
    pub sample: String,
    /// A number that nothing uses.
    pub index: i32,
    /// Place.
    pub position: Vec3,
    /// Lap fraction at which a one-shot plays.
    pub progress: f32,
    /// Loudness.
    pub volume: f32,
    /// Full loudness up to this distance, m.
    pub min_distance: f32,
    /// Silent from this distance on, m.
    pub max_distance: f32,
    /// 1 a loop, 0 a one-shot.
    pub looped: i32,
    /// 1 every pass, 2 every n-th lap, 3 by chance.
    pub play_type: i32,
    /// n of play type 2, else 0.
    pub laps: i32,
}

/// A loop on the animated objects of a kind (ANIMATED.DAT, 0x4dbb00).
#[derive(Clone, Debug, PartialEq)]
pub struct AnimatedSound {
    /// Index of [`ANIMATED_OBJECTS`].
    pub object: i32,
    /// Name of the sample in the track's bank.
    pub sample: String,
    /// Loudness.
    pub volume: f32,
    /// Full loudness up to this distance, m.
    pub min_distance: f32,
    /// Silent from this distance on, m.
    pub max_distance: f32,
}

/// A sphere in which the player's car sounds as in a tunnel (REVERB.DAT, 0x4dbde0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverbZone {
    /// Centre.
    pub centre: Vec3,
    /// Radius, m.
    pub radius: f32,
}

/// The ambient sounds of a track.
#[derive(Clone, Debug, Default, PartialEq)]
#[allow(missing_docs)]
pub struct Ambience {
    pub sounds: Vec<StaticSound>,
    pub animated: Vec<AnimatedSound>,
    pub reverb: Vec<ReverbZone>,
}

impl Ambience {
    /// 0x4dbd60: the three files of a track. Nothing for a track that is not in SND_TRKS.DAT.
    pub fn load(files: Files, track: &Track) -> Result<Self> {
        let listed = tracks_with_sound(files)?;
        if !listed.iter().any(|t| t.eq_ignore_ascii_case(&track.name)) {
            return Ok(Self::default());
        }
        let location = LOCATIONS[track.location as usize];
        let path = |file: &str| format!("DATA/ASCII/SOUND/{location}/{}/{file}.DAT", track.name.to_uppercase());
        Ok(Self {
            sounds: with_file(files, &path("STATIC"), |s| each(s, static_sound))?,
            animated: with_file(files, &path("ANIMATED"), |s| each(s, animated_sound))?,
            reverb: with_file(files, &path("REVERB"), |s| {
                each(s, |s| {
                    let [x, y, z, radius] = s.floats()?;
                    let centre = vec3(x, y, z);
                    Ok(ReverbZone { centre, radius })
                })
            })?,
        })
    }
}

/// 0x4db8c0: a file of SOUND_EFFECT lines.
fn each<T>(s: &mut Scanner, item: impl Fn(&mut Scanner) -> Result<T>) -> Result<Vec<T>> {
    let mut list = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("SOUND_EFFECT") => list.push(item(s)?),
            tag => return s.unexpected(tag),
        }
    }
}

fn static_sound(s: &mut Scanner) -> Result<StaticSound> {
    let sample = s.text(0x40)?;
    let index = s.int()?;
    let [x, y, z, progress] = s.floats()?;
    let [volume, min_distance, max_distance] = s.floats()?;
    let looped = s.int()?;
    let play_type = s.int()?;
    let laps = if play_type == 2 { s.int()? } else { 0 };
    Ok(StaticSound {
        sample,
        index,
        position: vec3(x, y, z),
        progress,
        volume,
        min_distance,
        max_distance,
        looped,
        play_type,
        laps,
    })
}

fn animated_sound(s: &mut Scanner) -> Result<AnimatedSound> {
    let object = s.choice(&ANIMATED_OBJECTS)?;
    let sample = s.text(0x40)?;
    let [volume, min_distance, max_distance] = s.floats()?;
    Ok(AnimatedSound {
        object,
        sample,
        volume,
        min_distance,
        max_distance,
    })
}
