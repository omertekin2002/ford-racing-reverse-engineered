//! The lines in which the probes write the primitives of the original (`scripts/reference/probes/render-effects-2d_draws.py flat`).

use fr3_api::ui2d::{Blend, Corner, Layer, Picture, Prim, Rect};

const MISC: &str = "3DDATA/MISC";

/// Numbers of a line.
pub fn numbers(words: &[&str]) -> Vec<f32> {
    words.iter().map(|w| w.parse().unwrap()).collect()
}

/// A colour.
pub fn argb(word: &str) -> u32 {
    u32::from_str_radix(word, 16).unwrap()
}

/// The primitive of a line of the test data.
pub fn primitive(line: &str) -> Prim {
    let w: Vec<&str> = line.split(' ').collect();
    // `movie WIDTH HEIGHT COLOUR corners`
    if w[0] == "movie" {
        let line = format!("dot {}", w[3..].join(" "));
        let Prim::Picture { corners, colour, .. } = primitive(&line) else {
            unreachable!()
        };
        return Prim::Picture {
            picture: Picture::Movie,
            corners,
            colour,
            blend: Blend::Opaque,
        };
    }
    // `tested ALPHA FILE NAME COLOUR corners`
    if w[0] == "tested" {
        let mut prim = primitive(&format!("picture {}", w[2..].join(" ")));
        let Prim::Picture { blend, .. } = &mut prim else {
            unreachable!()
        };
        *blend = Blend::Above(w[1].parse().unwrap());
        return prim;
    }
    let quad = |picture, colour, n: Vec<f32>| {
        const UV: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        Prim::Picture {
            picture,
            corners: std::array::from_fn(|i| Corner {
                x: n[2 * i],
                y: n[2 * i + 1],
                u: UV[i][0],
                v: UV[i][1],
            }),
            colour,
            blend: Blend::Alpha,
        }
    };
    let points = |n: &[f32]| n.as_chunks::<2>().0.to_vec();
    match w[0] {
        "picture" => quad(Picture::Pcg(w[1].into(), w[2].into()), argb(w[3]), numbers(&w[4..])),
        "dot" => quad(
            Picture::Model(MISC.into(), "MAP_DOT".into()),
            argb(w[1]),
            numbers(&w[2..]),
        ),
        "text" => {
            let n = numbers(&w[4..9]);
            let units: Vec<u16> = (w[9].as_bytes().as_chunks::<4>().0.iter())
                .map(|c| u16::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
                .collect();
            Prim::Text {
                text: String::from_utf16(&units).unwrap(),
                x: n[0],
                y: n[1],
                font: w[1].parse().unwrap(),
                style: w[2].parse().unwrap(),
                colour: argb(w[3]),
                scale: n[2],
                about: [n[3], n[4]],
            }
        }
        "fill" => {
            let n = numbers(&w[2..]);
            Prim::Fill {
                rect: Rect {
                    x0: n[0],
                    y0: n[1],
                    x1: n[2],
                    y1: n[3],
                },
                colour: argb(w[1]),
            }
        }
        "strip" | "line" => {
            let n = numbers(&w[2..]);
            Prim::Line {
                points: points(&n[1..]),
                width: n[0],
                colour: argb(w[1]),
                picture: (w[0] == "strip").then(|| Picture::Model(MISC.into(), "MAP_TRACK".into())),
            }
        }
        _ => panic!("{line}"),
    }
}

/// Name of a layer.
pub fn layer(name: &str) -> Layer {
    match name {
        "menu" => Layer::Menu,
        "hud" => Layer::Hud,
        _ => Layer::Raw,
    }
}
