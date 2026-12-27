//! The shipped game files, the original's data and a [`Tree`] written as the original's memory.
#![allow(dead_code)]

use fr3_career::content::Content;
use fr3_career::text::Texts;
use fr3_formats::pcg::Head;
use fr3_ui::Files;
use fr3_ui::engine::{Assets, Callback, Kind, Node, Object, State, Texture, Tree};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// Reads a file of `game/`. The names on disk have the same letters, mostly in upper case.
pub fn game(path: &str) -> Option<Vec<u8>> {
    let mut at = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    for part in path.split('/') {
        let direct = at.join(part);
        at = if direct.exists() {
            direct
        } else {
            let mut names = std::fs::read_dir(&at).ok()?.filter_map(|e| Some(e.ok()?.file_name()));
            at.join(names.find(|n| n.to_string_lossy().eq_ignore_ascii_case(part))?)
        };
    }
    std::fs::read(at).ok()
}

fn unpacked(path: &str) -> Option<Vec<u8>> {
    Some(fr3_vfs::unpack_fr3_resource(&game(path)?).ok()?.into_owned())
}

/// Like the files of the application a collection of pictures can be had without its pixels, as `X/GRAPHICS.PCG/`. It is read once for all tests: one of
/// them has 300 MB.
pub fn files() -> Files {
    static HEADERS: Mutex<BTreeMap<String, Option<Vec<u8>>>> = Mutex::new(BTreeMap::new());
    Arc::new(|path| {
        let Some(collection) = path.strip_suffix(".PCG/") else {
            return unpacked(path);
        };
        let mut headers = HEADERS.lock().unwrap_or_else(PoisonError::into_inner);
        let read = || {
            let whole = unpacked(&format!("{collection}.PCG"))?;
            let head = Head::new(whole[..Head::len_of(&whole)?].to_vec())?;
            Some(head.with_headers(head.offsets().map(|at| &whole[at..at + Head::ENTRY])))
        };
        headers.entry(collection.to_owned()).or_insert_with(read).clone()
    })
}

pub fn content() -> Content {
    Content::load(&game, 0).expect("the shipped databases")
}

pub fn assets(texts: &Arc<Texts>, screen: [i32; 2]) -> Arc<Assets> {
    Assets::load(&files(), texts, screen).expect("the shipped scripts")
}

/// A file of `tests/data`: length, then zlib.
pub fn data(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name);
    let packed = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    String::from_utf8(
        fr3_vfs::unpack_fr3_resource(&packed)
            .expect("packed test data")
            .into_owned(),
    )
    .expect("text")
}

/// The words of an object's memory (`ui-engine.md` 2) as (offset, value). Pointers are left out.
pub fn words(n: &Node) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut put = |at: u32, v: u32| out.push((at, v));
    for (i, g) in n.looks.iter().enumerate() {
        let at = 0x30 * i as u32;
        for axis in 0..2 {
            let a = axis as u32;
            put(at + 4 * a, g.position[axis].to_bits());
            put(at + 8 + 4 * a, g.size[axis].to_bits());
            put(at + 0x10 + 8 * a, g.position_end[axis].to_bits());
            put(at + 0x14 + 8 * a, g.position_start[axis].to_bits());
            put(at + 0x20 + 4 * a, g.size_end[axis].to_bits());
            put(at + 0x28 + 4 * a, g.size_start[axis].to_bits());
        }
    }
    let bit = |b: bool, at: u32| u32::from(b) << at;
    let state = match n.state {
        State::Normal => 0,
        State::Pressed => 1,
        State::Highlighted => 2,
    };
    put(
        0xa4,
        bit(n.disabled, 0)
            | bit(n.highlighted, 1)
            | bit(n.relative, 2)
            | state << 3
            | bit(n.drawable, 5)
            | bit(n.clear, 6)
            // the mark of a list's row; nothing reads it
            | bit(n.on_activate == Callback::ListRow, 7)
            | u32::from(n.event_mode) << 8
            | u32::from(n.activate_mode) << 12,
    );
    let bytes = |f: &dyn Fn(usize) -> u8| u32::from_le_bytes(std::array::from_fn(f));
    put(0xa8, bytes(&|i| u8::from(n.clocks[i].active)));
    put(0xac, bytes(&|i| n.clocks[i].animation as u8));
    put(0xb0, n.item as u32);
    put(0xb4, n.user as u32);
    for (i, c) in n.clocks.iter().enumerate() {
        let i = 4 * i as u32;
        put(0xbc + i, c.t.to_bits());
        put(0xcc + i, c.elapsed.to_bits());
        put(0xdc + i, c.offset.to_bits());
        put(0xec + i, c.length.to_bits());
        // the box itself has another callback for its clock than for drawing
        let end = if c.end == Callback::MessageBox {
            0x4b_87c0
        } else {
            callback(c.end)
        };
        put(0x108 + i, end);
    }
    put(0x100, callback(n.on_draw));
    // fields that sit at other places in GRAPHIC and TEXT
    let (fill, text) = match n.kind {
        Kind::Basic => (None, None),
        Kind::Graphic => (Some(0x11c), None),
        Kind::Text => (None, Some(0x11c)),
        _ => (Some(0x124), Some(0x12c)),
    };
    let packed = matches!(n.kind, Kind::Area | Kind::Button | Kind::Screen | Kind::ListBox);
    if packed {
        put(0x11c, n.value.end.to_bits());
        put(0x120, n.value.start.to_bits());
    }
    let mut flags = 0;
    if let Some(at) = fill {
        put(at, n.texture_offset[0].to_bits());
        put(at + 4, n.texture_offset[1].to_bits());
        flags =
            bit(n.autosize, 0) | bit(n.stretch, 1) | bit(n.flip[0], 2) | bit(n.flip[1], 3) | u32::from(n.textured) << 4;
        let (index, colours) = if packed { (0x170, 0x174) } else { (0x134, 0x138) };
        put(index, n.texture_index as u32);
        for (at, c) in (colours..).step_by(8).zip(n.colours) {
            put(at, c.end);
            put(at + 4, c.start);
        }
        if packed {
            flags <<= 1;
        } else {
            put(0x124, flags);
        }
    }
    if let Some(at) = text {
        put(at, n.justify_offset[0].to_bits());
        put(at + 4, n.justify_offset[1].to_bits());
        put(at + 8, n.tab_stop.to_bits());
        let shape = u32::from(n.font_style) | u32::from(n.justify) << 3 | bit(n.wrap, 7);
        let fonts = u32::from_le_bytes([n.fonts[2] as u8, n.fonts[1] as u8, n.fonts[0] as u8, 0]);
        if packed {
            put(0x13c, flags | shape << 8);
            put(0x140, fonts);
        } else {
            put(0x12c, shape);
            put(0x130, fonts);
        }
        let (scales, id, colours) = if packed {
            (0x144, 0x160, 0x18c)
        } else {
            (0x134, 0x150, 0x154)
        };
        put(id, n.text_id as u32);
        for i in 0..3 {
            put(scales + 8 * i as u32, n.font_scales[i].end.to_bits());
            put(scales + 8 * i as u32 + 4, n.font_scales[i].start.to_bits());
            put(colours + 8 * i as u32, n.font_colours[i].end);
            put(colours + 8 * i as u32 + 4, n.font_colours[i].start);
        }
    }
    if n.kind == Kind::ListBox {
        put(0x1a4, n.row_gap.to_bits());
    }
    out.sort_unstable();
    out
}

fn callback(c: Callback) -> u32 {
    match c {
        Callback::None => 0,
        Callback::RingBlink => 0x4a_3b50,
        Callback::AcceptBlink => 0x4a_3a40,
        Callback::TitleGone => 0x4a_3bb0,
        Callback::ExitDone => 0x4a_3ce0,
        Callback::Caret => 0x4a_7980,
        Callback::View3d => 0x4a_6c20,
        Callback::ListRow => 0x48_d0a0,
        Callback::MessageBox => 0x4b_89d0,
        Callback::LoadingBar => 0x4b_89c0,
        Callback::Screen => 1,
    }
}

pub fn repr(t: Option<&str>) -> String {
    match t {
        None => "None".into(),
        Some(t) => {
            let quote = if t.contains('\'') { '"' } else { '\'' };
            format!(
                "{quote}{}{quote}",
                t.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t")
            )
        }
    }
}

/// One object like a line of `ui-engine_port.py`: what differs from the type's template.
pub fn line(t: &Tree, o: Object, number: &dyn Fn(Object) -> String, texture: &dyn Fn(Texture) -> String) -> String {
    let n = &t[o];
    let mut template = words(&Node::new(n.kind, t.screen));
    if n.kind != Kind::Text
        && let Some(w) = template.iter_mut().find(|w| w.0 == 0xa8)
    {
        // a template's colour clock runs; new objects start without
        w.1 = 0x100;
    }
    let mut shown: Vec<(u32, String)> = Vec::new();
    for (a, b) in words(n).into_iter().zip(template) {
        if a != b {
            shown.push((a.0, format!("{:x}={:x}", a.0, a.1)));
        }
    }
    let pictures: &[u32] = match n.kind {
        Kind::Graphic => &[0x128, 0x130, 0x12c],
        _ => &[0x164, 0x16c, 0x168],
    };
    for (at, p) in pictures.iter().zip(n.textures) {
        if let Some(p) = p {
            shown.push((*at, format!("{at:x}=@{}", texture(p))));
        }
    }
    for (i, l) in n.links.iter().enumerate() {
        if let Some(l) = l {
            let at = 0x1a4 + 4 * i as u32;
            shown.push((at, format!("{at:x}=#{}", number(*l))));
        }
    }
    shown.sort_by_key(|s| s.0);
    let kids: Vec<_> = n.children.iter().map(|&c| number(c)).collect();
    let text = match n.kind {
        Kind::Basic | Kind::Graphic => None,
        _ => n.text.as_deref(),
    };
    format!(
        "{} t{} p{} c[{}] {} {} {}",
        number(o),
        n.kind as u8,
        n.parent.map_or("-".into(), number),
        kids.join(","),
        repr(n.id.as_deref()),
        repr(text),
        shown.into_iter().map(|s| s.1).collect::<Vec<_>>().join(" ")
    )
}

/// Compares two lists of lines and stops with the first differences.
#[track_caller]
pub fn same(what: &str, ours: &[String], original: &[&str]) {
    let mut bad = 0;
    for i in 0..ours.len().max(original.len()) {
        let (a, b) = (
            ours.get(i).map_or("", |s| s.trim_end()),
            original.get(i).map_or("", |s| s.trim_end()),
        );
        if a != b {
            println!("{what}, line {i}\n  port     {a}\n  original {b}");
            bad += 1;
            if bad == 8 {
                break;
            }
        }
    }
    assert_eq!(bad, 0, "{what}");
}
