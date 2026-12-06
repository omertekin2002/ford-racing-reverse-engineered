//! A basic race HUD in the game's own bitmap fonts: place, lap, race time, speed, gear and revs, the 3-2-1-GO
//! countdown and the finish, laid out on a 640×480 reference screen scaled to the window. Glyphs are placed as
//! `UiRenderer.text` places them (left bearing, advance and kerning from `fontdata.dat`).

use fr3_formats::fonts::{AtlasGlyphMetrics, ParsedFont, build_font_atlas, parse_fonts};
use fr3_formats::text::{lookup_glyph, transliterate_for_font_str};
use fr3_physics::race::{RaceMode, RacePhase};
use fr3_render::{OverlayQuad, Renderer};
use fr3_vfs::Vfs;

use crate::session::RaceSession;

/// Font slots: 4 is the large display face, 1 a body face.
const DISPLAY: usize = 4;
const BODY: usize = 1;
/// The faces as loaded: display first, body second.
const D: usize = 0;
const B: usize = 1;

struct Face {
    font: ParsedFont<'static>,
    /// Glyph UVs remapped into the combined atlas.
    glyphs: Vec<(u32, AtlasGlyphMetrics)>,
}

impl Face {
    fn metrics(&self, code_point: u32) -> Option<&AtlasGlyphMetrics> {
        self.glyphs.iter().find(|(c, _)| *c == code_point).map(|(_, m)| m)
    }
}

pub struct Hud {
    faces: Vec<Face>,
    pub quads: Vec<OverlayQuad>,
    scale: f32,
    pub show_help: bool,
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const YELLOW: [f32; 4] = [1.0, 0.82, 0.18, 1.0];
const SHADOW: [f32; 4] = [0.0, 0.0, 0.0, 0.6];

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    format!("{}:{:06.3}", (seconds / 60.0).floor(), seconds % 60.0)
}

impl Hud {
    /// Loads the fonts and uploads one atlas holding both faces side by side.
    pub fn new(vfs: &dyn Vfs, renderer: &mut Renderer) -> Result<Hud, String> {
        let read = |path: &str| vfs.read_unpacked(path).map_err(|e| format!("{path}: {e}"));
        // The fonts borrow their files for the rest of the process (a few hundred kilobytes).
        let base: &'static [u8] = Box::leak(read("FONTS/fontbase.dat")?.into_boxed_slice());
        let data: &'static [u8] = Box::leak(read("FONTS/fontdata.dat")?.into_boxed_slice());
        let mut fonts = parse_fonts(base, data).map_err(|e| format!("fonts: {e}"))?;
        if fonts.len() <= DISPLAY {
            return Err("fontbase.dat has fewer than 5 fonts".to_owned());
        }
        let display = fonts.swap_remove(DISPLAY);
        let body = fonts.swap_remove(BODY);
        let atlases = [
            build_font_atlas(&display).map_err(|e| format!("{e:?}"))?,
            build_font_atlas(&body).map_err(|e| format!("{e:?}"))?,
        ];
        let width = atlases.iter().map(|a| a.width).sum::<u32>();
        let height = atlases.iter().map(|a| a.height).max().unwrap_or(1);
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        let mut faces = Vec::new();
        let mut x0 = 0u32;
        for (font, atlas) in [display, body].into_iter().zip(&atlases) {
            for row in 0..atlas.height {
                let src = (row * atlas.width * 4) as usize..((row + 1) * atlas.width * 4) as usize;
                let at = ((row * width + x0) * 4) as usize;
                rgba[at..at + (atlas.width * 4) as usize].copy_from_slice(&atlas.rgba[src]);
            }
            let (sx, sy) = (
                f64::from(atlas.width) / f64::from(width),
                f64::from(atlas.height) / f64::from(height),
            );
            let ox = f64::from(x0) / f64::from(width);
            let glyphs = atlas
                .glyphs
                .iter()
                .map(|(code, m)| {
                    let mut m = *m;
                    m.u0 = ox + m.u0 * sx;
                    m.u1 = ox + m.u1 * sx;
                    m.v0 *= sy;
                    m.v1 *= sy;
                    (*code, m)
                })
                .collect();
            faces.push(Face { font, glyphs });
            x0 += atlas.width;
        }
        renderer.set_font_atlas(width, height, &rgba);
        Ok(Hud {
            faces,
            quads: Vec::new(),
            scale: 1.0,
            show_help: true,
        })
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, colour: [f32; 4]) {
        let s = self.scale;
        self.quads.push(OverlayQuad {
            x: x * s,
            y: y * s,
            width: w * s,
            height: h * s,
            uv: [0.0; 4],
            colour,
            font: false,
        });
    }

    fn measure(&self, face: usize, text: &str, size: f32) -> f32 {
        let face = &self.faces[face];
        let scale = size / face.font.descriptor.cell_height as f32;
        let text = transliterate_for_font_str(&face.font, text);
        let mut x = 0.0;
        let mut previous: Option<u32> = None;
        for unit in text.encode_utf16() {
            let Some(glyph) = lookup_glyph(&face.font, unit) else {
                continue;
            };
            if let Some(p) = previous {
                x += face
                    .font
                    .kerning_adjustment(p as u16, glyph.code_point as u16)
                    .unwrap_or(0) as f32
                    * scale;
            }
            x += glyph.advance as f32 * scale;
            previous = Some(glyph.code_point);
        }
        x
    }

    /// Text with its cell `size` reference pixels tall, its top at `y`, with a drop shadow.
    pub fn text(&mut self, face: usize, text: &str, [x, y]: [f32; 2], size: f32, align: Align, colour: [f32; 4]) {
        let width = self.measure(face, text, size);
        let left = match align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        let shadow = size / 16.0;
        self.glyphs(
            face,
            text,
            left + shadow,
            y + shadow,
            size,
            [SHADOW[0], SHADOW[1], SHADOW[2], SHADOW[3] * colour[3]],
        );
        self.glyphs(face, text, left, y, size, colour);
    }

    fn glyphs(&mut self, face_index: usize, text: &str, x0: f32, y: f32, size: f32, colour: [f32; 4]) {
        let s = self.scale;
        let face = &self.faces[face_index];
        let scale = size / face.font.descriptor.cell_height as f32;
        let text = transliterate_for_font_str(&face.font, text);
        let mut x = x0;
        let mut previous: Option<u32> = None;
        let mut quads = Vec::new();
        for unit in text.encode_utf16() {
            let Some(glyph) = lookup_glyph(&face.font, unit) else {
                continue;
            };
            if let Some(p) = previous {
                x += face
                    .font
                    .kerning_adjustment(p as u16, glyph.code_point as u16)
                    .unwrap_or(0) as f32
                    * scale;
            }
            if let Some(m) = face.metrics(glyph.code_point)
                && !glyph.coverage.is_empty()
                && glyph.width > 0
                && glyph.height > 0
            {
                quads.push(OverlayQuad {
                    x: ((x + glyph.left_bearing as f32 * scale) * s).round(),
                    y: (y * s).round(),
                    width: glyph.width as f32 * scale * s,
                    height: glyph.height as f32 * scale * s,
                    uv: [m.u0 as f32, m.v0 as f32, m.u1 as f32, m.v1 as f32],
                    colour,
                    font: true,
                });
            }
            x += glyph.advance as f32 * scale;
            previous = Some(glyph.code_point);
        }
        self.quads.extend(quads);
    }

    /// Lays out this frame's HUD for a `width` × `height` window.
    pub fn build(&mut self, session: &RaceSession, width: u32, height: u32, fps: Option<f64>) {
        self.quads.clear();
        self.scale = height as f32 / 480.0;
        let w = width as f32 / self.scale;
        let race = &session.race;
        let player = session.player();
        let state = &player.step.physics.state;
        let standing = session.player_standing();
        let count = session.racers.len();
        let laps = race.laps();

        if let Some(s) = &standing {
            self.text(B, "POS", [16.0, 12.0], 18.0, Align::Left, YELLOW);
            self.text(
                D,
                &format!("{}/{count}", s.place),
                [16.0, 28.0],
                44.0,
                Align::Left,
                WHITE,
            );
            self.text(B, "LAP", [130.0, 12.0], 18.0, Align::Left, YELLOW);
            let lap = s.lap.min(laps).max(1.0);
            self.text(D, &format!("{lap}/{laps}"), [130.0, 28.0], 44.0, Align::Left, WHITE);
            self.text(B, "TIME", [w - 16.0, 12.0], 18.0, Align::Right, YELLOW);
            self.text(
                D,
                &clock(race.elapsed_race_time()),
                [w - 16.0, 28.0],
                30.0,
                Align::Right,
                WHITE,
            );
            if let Some(best) = s.best_lap_time {
                self.text(
                    B,
                    &format!("BEST {}", clock(best)),
                    [w - 16.0, 60.0],
                    16.0,
                    Align::Right,
                    WHITE,
                );
            }
        }

        // Speed, gear and revs, bottom right.
        let mph = state.speed_mph.abs().round();
        self.text(D, &format!("{mph}"), [w - 70.0, 392.0], 56.0, Align::Right, WHITE);
        self.text(B, "MPH", [w - 64.0, 422.0], 18.0, Align::Left, YELLOW);
        let gear = if state.gear < 0.0 {
            "R".to_owned()
        } else if state.gear == 0.0 {
            "N".to_owned()
        } else {
            format!("{}", state.gear)
        };
        self.text(D, &gear, [w - 30.0, 340.0], 44.0, Align::Center, YELLOW);
        let rpm = if state.max_rpm > 0.0 {
            (state.rpm / state.max_rpm).clamp(0.0, 1.0)
        } else {
            0.0
        } as f32;
        let bar = 180.0;
        self.rect(w - 16.0 - bar, 452.0, bar, 10.0, [0.0, 0.0, 0.0, 0.45]);
        let hot = state.redline_rpm > 0.0 && state.rpm >= state.redline_rpm;
        let fill = if hot {
            [1.0, 0.25, 0.15, 0.95]
        } else {
            [1.0, 0.82, 0.18, 0.95]
        };
        self.rect(w - 16.0 - bar, 452.0, bar * rpm, 10.0, fill);
        if session.setup.mode == RaceMode::RacingBoost || session.setup.mode == RaceMode::Raceline {
            let boost = if session.setup.mode == RaceMode::Raceline {
                race.raceline(&player.id).map_or(0.0, |r| r.energy)
            } else {
                state.boost_charges
            };
            self.text(
                B,
                &format!("BOOST {boost:.0}"),
                [w - 16.0, 316.0],
                16.0,
                Align::Right,
                WHITE,
            );
        }

        // Countdown and finish, centre.
        if let Some(label) = race.countdown_label() {
            self.text(D, label, [w / 2.0, 170.0], 96.0, Align::Center, YELLOW);
        }
        if race.phase() == RacePhase::Finished
            && let Some(s) = &standing
        {
            let suffix = match s.place {
                1 => "ST",
                2 => "ND",
                3 => "RD",
                _ => "TH",
            };
            self.text(D, "FINISHED", [w / 2.0, 150.0], 64.0, Align::Center, YELLOW);
            self.text(
                D,
                &format!("{}{suffix} PLACE", s.place),
                [w / 2.0, 214.0],
                48.0,
                Align::Center,
                WHITE,
            );
        } else if standing.as_ref().is_some_and(|s| s.wrong_way) {
            self.text(
                D,
                "WRONG WAY",
                [w / 2.0, 120.0],
                48.0,
                Align::Center,
                [1.0, 0.3, 0.2, 1.0],
            );
        }

        if self.show_help {
            let help = "ARROWS/WASD DRIVE  SPACE HANDBRAKE  C CAMERA  B LOOK BACK  R RESET  H HIDE";
            self.text(B, help, [16.0, 456.0], 14.0, Align::Left, [1.0, 1.0, 1.0, 0.8]);
        }
        if let Some(fps) = fps {
            self.text(
                B,
                &format!("{fps:.0} FPS"),
                [w / 2.0, 12.0],
                16.0,
                Align::Center,
                [1.0, 1.0, 1.0, 0.75],
            );
        }
    }
}
