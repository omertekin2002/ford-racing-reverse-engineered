//! Particle effects: `EFFECTS/*.PSE` in the order of `INCLUDE.INC` (0x4699e0, 0x469b90) and `TRK_PART.TPE` (0x469380).
//! These files have a reader of their own: one tag at the start of a line, `//` ends a line anywhere.

use super::scan::{lines, scan_f32, scan_i32};
use super::{Error, Files, Result, read};
use fr3_base::{original, r};

/// Texture slots of the game (0x519f20), by number.
pub const TEXTURE_SLOTS: [&str; 9] = [
    "TYRE_SMOKE",
    "DUST",
    "BOOST",
    "GRASS",
    "SPARK",
    "SPRAY",
    "EXHAUST",
    "FIRE",
    "STREAM",
];

/// Curves of growth, colour and fading: PARTICLE_ANIM_..., by number.
pub const CURVES: [&str; 11] = [
    "NONE",
    "LINEAR_UP",
    "LINEAR_DOWN",
    "SQUARE_UP_ACC",
    "SQUARE_UP_DEC",
    "SQUARE_DOWN",
    "SQUARE_UP_DOWN_20",
    "SQUARE_UP_20",
    "SIN",
    "SIN_HS",
    "SIN_RAMP_SUSTAIN",
];

original! {
    /// A particle effect, 0xf8 bytes (table 0x899330). Lists have at most three entries; colours are ARGB.
    pub struct Effect: 0xf8 {
        0x00 name: String = |m, at| m.string(at, 0x80),
        /// Half widths, m.
        0x80 start_size: [f32; 3],
        0x8c end_size: [f32; 3],
        0x98 start_colour: [u32; 3],
        0xa4 end_colour: [u32; 3],
        /// Seconds.
        0xb0 life: [f32; 3],
        /// 1 / life.
        0xbc inverse_life: [f32; 3],
        /// m/s^2, downwards.
        0xc8 gravity: f32,
        /// Radians.
        0xcc spread: f32,
        /// Particles per second.
        0xd0 rate: f32,
        0xd4 fade_distance: f32,
        /// 1 / fade distance.
        0xd8 inverse_fade_distance: f32,
        /// UPDATE_RADIUS squared.
        0xdc update_radius_squared: f32,
        /// Index of [`TEXTURE_SLOTS`].
        0xe0 slot: i32,
        0xe4 sizes: i32,
        0xe8 colours: i32,
        0xec lives: i32,
        /// Indices of [`CURVES`].
        0xf0 growth: u8,
        0xf1 colour_change: u8,
        0xf2 fade: u8,
        /// Bit 1: GROWTH_ORIGIN is the base. ROLL would be bit 0, but its reader only ever clears it.
        0xf3 flags: u8,
        0xf4 bounce: u8,
        0xf5 drag: u8,
        0xf6 z_write: u8,
        0xf7 additive: u8,
    }
}

/// Which effect the locators of a group in a track's `_PARTICLES` shape make.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackEffect {
    /// EFFECT_NAME: the effect.
    pub effect: String,
    /// MAYA_NAME: the group.
    pub group: String,
    /// VELOCITY_MAGNITUDE, m/s.
    pub speed: f32,
}

/// The lines of a file that hold something, without leading tabs and comments, with their numbers.
fn statements(text: &[u8]) -> impl Iterator<Item = (usize, Vec<u8>)> {
    lines(text)
        .enumerate()
        .map(|(i, l)| {
            let l = &l[l.iter().take_while(|&&c| c == b'\t').count()..];
            let end = l.windows(2).position(|w| w == b"//").unwrap_or(l.len());
            (i + 1, l[..end].to_vec())
        })
        .filter(|(_, l)| !l.is_empty())
}

/// What stands between the quotes: `"%[^"]"`, which wants at least one character and no second quote.
fn quoted(text: &[u8]) -> Option<String> {
    let rest = text.strip_prefix(b"\"")?;
    let end = rest.iter().position(|&c| c == b'"').unwrap_or(rest.len());
    (end > 0).then(|| rest[..end].iter().map(|&c| c as char).collect())
}

/// Where a script stands: BEGIN:EFFECT may not come twice, END:EFFECT needs one before.
fn enter(inside: &mut bool, tag: &str) -> Result<(), &'static str> {
    match (tag, *inside) {
        ("BEGIN:EFFECT", true) => Err("BEGIN:EFFECT within an effect"),
        ("END:EFFECT", false) => Err("END:EFFECT outside an effect"),
        ("BEGIN:EFFECT" | "END:EFFECT", _) => {
            *inside = !*inside;
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Finds the tag of a statement. The original compares as many letters as the tag has.
fn split<'a>(tags: &[&'static str], line: &'a [u8]) -> Option<(&'static str, &'a [u8])> {
    tags.iter()
        .find_map(|t| line.strip_prefix(t.as_bytes()).map(|rest| (*t, rest)))
}

/// 0x4699e0: all effects the game loads, in order. An effect is known by its place.
pub fn effects(files: Files) -> Result<Vec<Effect>> {
    const LIST: &str = "EFFECTS/INCLUDE.INC";
    let text = read(files, LIST)?;
    let mut list = Vec::new();
    for (line, statement) in statements(&text) {
        let Some(rest) = statement.strip_prefix(b"#include") else {
            continue;
        };
        let blanks = rest.iter().take_while(|c| c.is_ascii_whitespace()).count();
        let name = quoted(&rest[blanks..]).ok_or_else(|| fail(LIST, line, "no file name"))?;
        let path = format!("EFFECTS/{}", name.replace('\\', "/").to_uppercase());
        list.push(Effect::parse(&path, &read(files, &path)?)?);
    }
    Ok(list)
}

fn fail(file: &str, line: usize, message: &str) -> Error {
    Error {
        file: file.to_string(),
        line,
        message: message.to_string(),
    }
}

impl Effect {
    /// 0x469b90: a .PSE file. Every tag must be there but the last two, FADE_DISTANCE and UPDATE_RADIUS, which leave 0. A
    /// number that cannot be read leaves what was there.
    pub fn parse(file: &str, text: &[u8]) -> Result<Self> {
        const TAGS: [&str; 23] = [
            "BEGIN:EFFECT",
            "END:EFFECT",
            "NAME:",
            "TEXTURE_SLOT:",
            "START_COLOUR:",
            "END_COLOUR:",
            "START_SIZE:",
            "END_SIZE:",
            "LIFE:",
            "SPREAD:",
            "RATE:",
            "GRAVITY:",
            "GROWTH:",
            "GROWTH_ORIGIN:",
            "COLOUR_CHANGE:",
            "FADE:",
            "ADDITIVE:",
            "ZWRITE:",
            "BOUNCE:",
            "ROLL:",
            "DRAG:",
            "FADE_DISTANCE:",
            "UPDATE_RADIUS:",
        ];
        const DEGREE: f32 = 0.017_453_292;
        let mut e: Self = fr3_base::mem::Field::zero();
        let mut inside = false;
        let mut missing = TAGS[2..21].to_vec();
        for (line, statement) in statements(text) {
            let bad = |what: &str| fail(file, line, what);
            let (tag, rest) = split(&TAGS, &statement).ok_or_else(|| bad("unknown tag"))?;
            enter(&mut inside, tag).map_err(bad)?;
            missing.retain(|t| *t != tag);
            let number = |x: &mut f32| *x = scan_f32(rest).map_or(*x, |v| v.0);
            let colours = |to: &mut [u32; 3], count: &mut i32| colours(rest, to, count).map_err(bad);
            let word = std::str::from_utf8(rest).map_err(|_| bad("no word"))?;
            let curve = || {
                let name = word.strip_prefix("PARTICLE_ANIM_");
                let i = CURVES.iter().position(|c| Some(*c) == name);
                i.map(|i| i as u8).ok_or_else(|| bad("unknown curve"))
            };
            let flag = || match word {
                "TRUE" => Ok(1),
                "FALSE" => Ok(0),
                _ => Err(bad("neither TRUE nor FALSE")),
            };
            match tag {
                "NAME:" => e.name = quoted(rest).unwrap_or(e.name),
                "TEXTURE_SLOT:" => {
                    let name = quoted(rest).unwrap_or_default();
                    let slot = TEXTURE_SLOTS
                        .iter()
                        .position(|s| name.strip_prefix("TEXTURE_SLOT_") == Some(*s));
                    e.slot = slot.ok_or_else(|| bad("unknown texture slot"))? as i32;
                }
                "START_COLOUR:" => colours(&mut e.start_colour, &mut e.colours)?,
                "END_COLOUR:" => colours(&mut e.end_colour, &mut e.colours)?,
                "START_SIZE:" => values(rest, &mut e.start_size)
                    .and_then(|n| same(&mut e.sizes, n))
                    .map_err(bad)?,
                "END_SIZE:" => values(rest, &mut e.end_size)
                    .and_then(|n| same(&mut e.sizes, n))
                    .map_err(bad)?,
                "LIFE:" => {
                    e.lives = values(rest, &mut e.life).map_err(bad)?;
                    for i in 0..e.lives as usize {
                        e.inverse_life[i] = (r(1.0) / e.life[i]).s();
                    }
                }
                "SPREAD:" => {
                    number(&mut e.spread);
                    e.spread = (r(e.spread) * DEGREE).s();
                }
                "RATE:" => number(&mut e.rate),
                "GRAVITY:" => number(&mut e.gravity),
                "GROWTH:" => e.growth = curve()?,
                "GROWTH_ORIGIN:" => match word {
                    "PARTICLE_GROWTH_ORIGIN_CENTRE" => e.flags &= !2,
                    "PARTICLE_GROWTH_ORIGIN_BASE" => e.flags |= 2,
                    _ => return Err(bad("unknown origin")),
                },
                "COLOUR_CHANGE:" => e.colour_change = curve()?,
                "FADE:" => e.fade = curve()?,
                "ADDITIVE:" => e.additive = flag()?,
                "ZWRITE:" => e.z_write = flag()?,
                "BOUNCE:" => e.bounce = flag()?,
                "ROLL:" => e.flags &= !1,
                "DRAG:" => e.drag = flag()?,
                "FADE_DISTANCE:" => {
                    let x = scan_f32(rest).ok_or_else(|| bad("no number"))?.0;
                    if x != 0.0 {
                        e.fade_distance = x;
                        e.inverse_fade_distance = (r(1.0) / x).s();
                    }
                }
                "UPDATE_RADIUS:" => {
                    let x = scan_f32(rest).ok_or_else(|| bad("no number"))?.0;
                    e.update_radius_squared = (r(x) * x).s();
                }
                _ => {}
            }
        }
        match missing.first() {
            Some(tag) => Err(fail(file, 0, &format!("{tag} is missing"))),
            None => Ok(e),
        }
    }
}

/// The start and the end of a curve must have the same number of entries.
fn same(count: &mut i32, n: i32) -> Result<(), &'static str> {
    if *count != 0 && *count != n {
        return Err("lists of different length");
    }
    *count = n;
    Ok(())
}

/// What `:` separates. (The original writes over the next fields when there are more than three.)
fn parts(text: &[u8]) -> Result<Vec<&[u8]>, &'static str> {
    let parts: Vec<_> = text.split(|&c| c == b':').collect();
    if parts.len() > 3 {
        return Err("more than three entries");
    }
    Ok(parts)
}

/// `(a):(b):(c)`. Gives the number of entries.
fn values(text: &[u8], to: &mut [f32; 3]) -> Result<i32, &'static str> {
    let parts = parts(text)?;
    for (x, part) in to.iter_mut().zip(&parts) {
        if let Some((v, _)) = part.strip_prefix(b"(").and_then(scan_f32) {
            *x = v;
        }
    }
    Ok(parts.len() as i32)
}

/// `(R,G,B,A):...` as ARGB.
fn colours(text: &[u8], to: &mut [u32; 3], count: &mut i32) -> Result<(), &'static str> {
    fn colour(text: &[u8]) -> Option<u32> {
        let mut rest = text.strip_prefix(b"(")?;
        let mut c = [0u8; 4];
        for (i, c) in c.iter_mut().enumerate() {
            if i > 0 {
                rest = rest.strip_prefix(b",")?;
            }
            let (x, after) = scan_i32(rest)?;
            (*c, rest) = (x as u8, after);
        }
        let [red, green, blue, alpha] = c;
        Some(u32::from_be_bytes([alpha, red, green, blue]))
    }
    let parts = parts(text)?;
    for (x, part) in to.iter_mut().zip(&parts) {
        *x = colour(part).ok_or("no colour")?;
    }
    same(count, parts.len() as i32)
}

/// 0x469380: `TRK_PART.TPE`.
pub fn track_effects(files: Files) -> Result<Vec<TrackEffect>> {
    const FILE: &str = "DATA/ASCII/TRK_PART.TPE";
    const TAGS: [&str; 5] = [
        "BEGIN:EFFECT",
        "END:EFFECT",
        "EFFECT_NAME:",
        "MAYA_NAME:",
        "VELOCITY_MAGNITUDE:",
    ];
    let text = read(files, FILE)?;
    let mut list = Vec::new();
    // The effect being read; it counts from its END:EFFECT on.
    let new = || TrackEffect {
        effect: String::new(),
        group: String::new(),
        speed: 0.0,
    };
    let (mut e, mut inside) = (new(), false);
    for (line, statement) in statements(&text) {
        let bad = |what: &str| fail(FILE, line, what);
        let (tag, rest) = split(&TAGS, &statement).ok_or_else(|| bad("unknown tag"))?;
        enter(&mut inside, tag).map_err(bad)?;
        match tag {
            "BEGIN:EFFECT" => {}
            "END:EFFECT" => list.push(std::mem::replace(&mut e, new())),
            _ if !inside => return Err(bad("a value outside an effect")),
            "EFFECT_NAME:" => e.effect = quoted(rest).unwrap_or(e.effect),
            "MAYA_NAME:" => e.group = quoted(rest).unwrap_or(e.group),
            _ => e.speed = scan_f32(rest).map_or(e.speed, |x| x.0),
        }
    }
    Ok(list)
}
