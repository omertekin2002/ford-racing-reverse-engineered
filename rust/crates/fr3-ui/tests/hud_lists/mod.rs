//! Draw lists of the original's HUD as `scripts/reference/probes/hud_dump.py` writes them, and ours in the same form.
#![allow(dead_code)]

use fr3_api::sound::{SoundEvent, Speech};
use fr3_api::ui2d::{Layer, Picture, Prim};
use fr3_sim::overlay;
use fr3_sim::world::overlay::{StepDone, Word};
use fr3_sim::world::{CarId, World};
use fr3_ui::hud::HudSettings;
use serde_json::Value;

/// The lines of a list file: `u32` length and zlib around a JSON object per line.
pub fn rows(packed: &[u8]) -> Vec<Value> {
    let text = fr3_vfs::unpack_fr3_resource(packed)
        .expect("packed test data")
        .into_owned();
    let text = String::from_utf8(text).unwrap();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// The elements of a list; none when it is missing.
pub fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

pub fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("{v} is no number"))
}

/// The bits of an `f32`.
pub fn float(v: &Value) -> f32 {
    f32::from_bits(int(v) as u32)
}

/// A primitive as the probe writes it. The fixed point of a text that is not stretched has no meaning and is left out.
pub fn shown((layer, prim): &(Layer, Prim)) -> String {
    assert_eq!(*layer, Layer::Hud);
    let bits = |v: &[f32]| v.iter().map(|v| v.to_bits().to_string()).collect::<Vec<_>>().join(" ");
    match prim {
        Prim::Picture {
            picture,
            corners,
            colour,
            ..
        } => {
            let at: Vec<f32> = corners.iter().flat_map(|c| [c.x, c.y]).collect();
            match picture {
                Picture::Pcg(_, entry) => format!("p {} {colour} {}", entry.to_lowercase(), bits(&at)),
                _ => format!("f {} {colour}", bits(&[at[0], at[1], at[4], at[5]])),
            }
        }
        Prim::Line {
            points, width, colour, ..
        } => format!("l {} {colour} {}", width.to_bits(), bits(&points.concat())),
        Prim::Fill { rect, colour } => format!("r {} {} {} {} {colour}", rect.x0, rect.y0, rect.x1, rect.y1),
        Prim::Clip(Some(c)) => format!("c {}", bits(&[c.x0, c.y0, c.x1, c.y1])),
        Prim::Clip(None) => "n".into(),
        Prim::Text {
            text,
            x,
            y,
            font,
            style,
            colour,
            scale,
            about: [ax, ay],
        } => {
            let place = [*x, *y, *scale, *ax, *ay];
            let place = if *scale == 1.0 { &place[..3] } else { &place[..] };
            format!("t {text}|{font} {style} {colour} {}", bits(place))
        }
        other => panic!("{other:?}"),
    }
}

/// Compares two lists; on a wide screen `also` may accept two that differ.
#[track_caller]
pub fn same(what: &str, ours: &[(Layer, Prim)], theirs: &[Value], also: impl Fn(&str, &str) -> bool) -> usize {
    let mut bad = Vec::new();
    for i in 0..theirs.len().max(ours.len()) {
        let want = theirs.get(i).map_or("", |v| v.as_str().unwrap());
        let have = ours.get(i).map(shown).unwrap_or_default();
        if want != have && !also(want, &have) {
            bad.push(format!(
                "  {i} port     {}\n    original {}",
                readable(&have),
                readable(want)
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{what}: {}\n{}",
        bad.len(),
        bad[..bad.len().min(12)].join("\n")
    );
    theirs.len()
}

/// Bits as numbers, for messages.
fn readable(s: &str) -> String {
    let number = |w: &str| match w.parse::<u32>() {
        Ok(v) if v > 0x3000_0000 => format!("{}", f32::from_bits(v)),
        _ => w.to_owned(),
    };
    s.split(' ').map(number).collect::<Vec<_>>().join(" ")
}

/// FNV-1a over the lines.
pub fn digest(prims: &[(Layer, Prim)]) -> String {
    let text = prims.iter().map(shown).collect::<Vec<_>>().join("\n");
    let step = |h: u64, b: u8| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
    format!("{:016x}", text.bytes().fold(0xcbf2_9ce4_8422_2325, step))
}

/// Sounds and speech of the race as the probe writes its calls; `None` for the others.
pub fn call(sound: &SoundEvent) -> Option<(String, i64)> {
    match *sound {
        SoundEvent::UiInRace(sound) => Some(("sound".into(), sound as i64)),
        SoundEvent::Speech {
            line: Speech(line),
            in_race: true,
            ..
        } => Some(("speech".into(), i64::from(line))),
        _ => None,
    }
}

/// Sounds and speech of the probe's calls.
pub fn original_sounds(calls: &Value) -> Vec<(String, i64)> {
    let calls = list(calls)
        .iter()
        .map(|c| (c[0].as_str().unwrap().to_owned(), int(&c[1])));
    calls.filter(|c| c.0 == "sound" || c.0 == "speech").collect()
}

/// Size of the window.
pub fn screen(row: &Value) -> [u32; 2] {
    [0, 1].map(|i| int(&row["screen"][i]) as u32)
}

/// What a state of the probe does not hold, and the settings of its profile.
pub fn prepare(w: &mut World, row: &Value) -> HudSettings {
    w.window = screen(row);
    if let Some(members) = row["members"].as_i64() {
        w.session.network_members = members as i32;
    }
    // behind a pointer that an image does not follow: the probe has them in the order of the grid
    w.modes.elimination.by_place = (0..w.cars.len()).map(CarId::new).collect();
    w.overlay.start_message = [None; 2];
    if let [player, message] = list(&row["message"]) {
        w.overlay.start_message[int(player) as usize] = Some(int(message) as u16).filter(|&m| m != 0);
    }
    HudSettings {
        units: int(&row["units"]) as i32,
        track_map: int(&row["map"]) != 0,
    }
}

/// Asks for a message as a rule does.
pub fn ask(w: &mut World, kind: &str, player: usize) {
    let (what, n) = kind.split_once(' ').unwrap_or((kind, "0"));
    let n: usize = n.parse().unwrap();
    let names: Vec<_> = (0..n).map(|i| vec![Word::CarName(CarId::new(i))]).collect();
    let id = |id: u16| vec![Word::Id(id)];
    match what {
        "countdown" => overlay::countdown(w),
        "banner" => overlay::banner(w, player, id(0x31b)),
        "banner2" => overlay::banner2(w, player, id(0x314), vec![Word::Raw("+00:03.21".into())]),
        "overtake" => overlay::bonus(w, id(0x31c), StepDone::OvertakeBonus),
        "clean" => overlay::bonus(w, id(0x31d), StepDone::CleanSection),
        "eliminated" => overlay::eliminated(w, player, &names, if n < 3 { 1 } else { 2 }),
        "beaten" => overlay::beaten(w, &names),
        "new" => overlay::new_opponents(w, player, &names),
        other => panic!("{other}"),
    }
}
