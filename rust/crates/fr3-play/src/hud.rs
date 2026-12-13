//! A basic race HUD in the game's own bitmap fonts: place, lap, race time, speed, gear and revs, the 3-2-1-GO
//! countdown and the finish, laid out on a 640×480 reference screen scaled to the window. Glyphs are placed as
//! `UiRenderer.text` places them (left bearing, advance and kerning from `fontdata.dat`).

use fr3_formats::fonts::{AtlasGlyphMetrics, ParsedFont, build_font_atlas, parse_fonts};
use fr3_formats::text::{lookup_glyph, transliterate_for_font_str};
use fr3_physics::race::{OvertakeResult, RaceMode, RacePhase, RaceStanding};
use fr3_render::{OverlayQuad, OverlayTexture, Renderer};
use fr3_vfs::Vfs;

use crate::menu::Menu;
use crate::session::{RaceSession, RaceSetup, display_name};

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
    /// The options' speed units: KPH instead of MPH.
    pub kph: bool,
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Seconds after the finish before the results replace the banner (`finishHoldTimer`).
pub const RESULTS_AFTER: f64 = 2.2;

fn ordinal(place: usize) -> String {
    let suffix = match place {
        1 => "ST",
        2 => "ND",
        3 => "RD",
        _ => "TH",
    };
    format!("{place}{suffix}")
}

/// `overtakeTimeText`: OVERTAKE's and DRAFTING's clock, whole seconds left rounded up (so it reads 0:00 only once time
/// is up), as `M:SS`.
pub fn timer_text(seconds: f64) -> String {
    let seconds = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    let whole = (seconds - 1e-9).ceil().max(0.0) as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

/// `draftingCaughtText`: a DRAFTING catch's callout, the caught car's name, then `CAUGHT`.
pub fn drafting_caught_text(name: &str) -> String {
    if name.is_empty() {
        "CAUGHT".to_owned()
    } else {
        format!("{name} CAUGHT")
    }
}

/// `bannerAlpha`: a HUD callout fades in over 0.25 s, holds, and fades out by 2 s; `None` once it is gone.
pub fn banner_alpha(time: f64) -> Option<f64> {
    if !time.is_finite() || !(0.0..2.0).contains(&time) {
        None
    } else if time < 0.25 {
        Some(time / 0.25)
    } else if time < 1.75 {
        Some(1.0)
    } else {
        Some((2.0 - time) / 0.25)
    }
}

/// The finish banner: OVERTAKE's or DRAFTING's win or loss, an ELIMINATION knock-out, or the place.
fn finish_lines(session: &RaceSession, s: &RaceStanding) -> (String, String) {
    if let Some(d) = session.race.drafting() {
        let won = d.result == Some(OvertakeResult::Won);
        return (
            if won { "YOU WIN" } else { "YOU LOSE" }.to_owned(),
            format!("{} OF {} CAUGHT", d.caught, d.rivals),
        );
    }
    if let Some(o) = session.race.overtake() {
        let won = o.result == Some(OvertakeResult::Won);
        return (
            if won { "YOU WIN" } else { "YOU LOSE" }.to_owned(),
            format!("{} OF {} OVERTAKES", o.overtakes, o.required),
        );
    }
    if s.eliminated_on_lap.is_some() {
        return (
            "ELIMINATED".to_owned(),
            format!("ON LAP {}", s.eliminated_on_lap.unwrap_or(0)),
        );
    }
    ("FINISHED".to_owned(), format!("{} PLACE", ordinal(s.place)))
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
            kph: false,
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
            texture: OverlayTexture::None,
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
                    texture: OverlayTexture::Font,
                });
            }
            x += glyph.advance as f32 * scale;
            previous = Some(glyph.code_point);
        }
        self.quads.extend(quads);
    }

    /// The results table (`RCRES.UI`'s rows, simplified): place, car, time or what ended the car's race.
    fn results(&mut self, session: &RaceSession, w: f32) {
        let race = &session.race;
        self.rect(w / 2.0 - 250.0, 70.0, 500.0, 340.0, [0.0, 0.0, 0.0, 0.62]);
        let player = session.player_standing();
        let (title, line) = player
            .as_ref()
            .map_or_else(|| ("RESULTS".to_owned(), String::new()), |s| finish_lines(session, s));
        self.text(D, &title, [w / 2.0, 80.0], 44.0, Align::Center, YELLOW);
        self.text(B, &line, [w / 2.0, 126.0], 20.0, Align::Center, WHITE);
        // OVERTAKE and DRAFTING have no finishing order: OVERTAKE's count and target, DRAFTING's catches, and on a win
        // the time left.
        let timed = if let Some(o) = race.overtake() {
            let mut rows = vec![
                ("NUMBER OF OVERTAKES".to_owned(), o.overtakes.to_string()),
                ("REQUIRED NUMBER OF OVERTAKES".to_owned(), o.required.to_string()),
            ];
            if o.result == Some(OvertakeResult::Won) {
                rows.push(("TIME LEFT".to_owned(), clock(o.time_left)));
            }
            Some(rows)
        } else if let Some(d) = race.drafting() {
            let mut rows = vec![("OPPONENTS DRAFTED".to_owned(), format!("{}/{}", d.caught, d.rivals))];
            if d.result == Some(OvertakeResult::Won) {
                rows.push(("TIME LEFT".to_owned(), clock(d.time_left)));
            }
            Some(rows)
        } else {
            None
        };
        if let Some(rows) = timed {
            for (row, (label, value)) in rows.iter().enumerate() {
                let y = 180.0 + row as f32 * 40.0;
                self.text(B, label, [w / 2.0 - 230.0, y], 22.0, Align::Left, WHITE);
                self.text(B, value, [w / 2.0 + 230.0, y], 22.0, Align::Right, YELLOW);
            }
            self.text(
                B,
                "ENTER OR ESC: MENU",
                [w / 2.0, 384.0],
                18.0,
                Align::Center,
                [1.0, 1.0, 1.0, 0.85],
            );
            return;
        }
        let standings = race.standings();
        let leader = standings.iter().find_map(|s| s.finish_time);
        for (row, s) in standings.iter().enumerate() {
            let y = 160.0 + row as f32 * 34.0;
            let colour = if s.entrant.is_player { YELLOW } else { WHITE };
            let name = if s.entrant.is_player {
                format!("{} (YOU)", display_name(&s.entrant.car_id))
            } else {
                display_name(&s.entrant.car_id)
            };
            let time = if let Some(lap) = s.eliminated_on_lap {
                format!("OUT LAP {lap}")
            } else if let Some(t) = s.finish_time {
                match leader {
                    Some(l) if t > l => format!("+{:.3}", t - l),
                    _ => clock(t),
                }
            } else {
                "RACING".to_owned()
            };
            self.text(
                B,
                &format!("{}", s.place),
                [w / 2.0 - 230.0, y],
                22.0,
                Align::Left,
                colour,
            );
            self.text(B, &name, [w / 2.0 - 195.0, y], 22.0, Align::Left, colour);
            self.text(B, &time, [w / 2.0 + 230.0, y], 22.0, Align::Right, colour);
        }
        self.text(
            B,
            "ENTER OR ESC: MENU",
            [w / 2.0, 384.0],
            18.0,
            Align::Center,
            [1.0, 1.0, 1.0, 0.85],
        );
    }

    fn begin(&mut self, width: u32, height: u32) -> f32 {
        self.quads.clear();
        self.scale = height as f32 / 480.0;
        width as f32 / self.scale
    }

    /// The menu: the title, the rows with the focused one highlighted, and the keys.
    pub fn menu(&mut self, menu: &Menu, muted: bool, width: u32, height: u32) {
        let w = self.begin(width, height);
        self.rect(0.0, 0.0, w, 480.0, [0.03, 0.05, 0.1, 0.55]);
        self.text(D, "FORD RACING 3", [w / 2.0, 34.0], 64.0, Align::Center, YELLOW);
        self.text(B, "RUST BUILD", [w / 2.0, 98.0], 20.0, Align::Center, WHITE);
        let top = 140.0;
        let row_h = 34.0;
        let panel = 460.0;
        self.rect(
            w / 2.0 - panel / 2.0,
            top - 12.0,
            panel,
            row_h * 7.0 + 20.0,
            [0.0, 0.0, 0.0, 0.55],
        );
        for (i, (label, value, enabled)) in menu.rows().into_iter().enumerate() {
            let y = top + i as f32 * row_h;
            let focused = i == menu.focus;
            if focused {
                self.rect(
                    w / 2.0 - panel / 2.0 + 6.0,
                    y - 4.0,
                    panel - 12.0,
                    row_h - 2.0,
                    [1.0, 0.82, 0.18, 0.22],
                );
            }
            let colour = if focused { YELLOW } else { WHITE };
            if value.is_empty() {
                self.text(D, label, [w / 2.0, y - 2.0], 30.0, Align::Center, colour);
                continue;
            }
            self.text(
                B,
                label,
                [w / 2.0 - panel / 2.0 + 20.0, y + 2.0],
                22.0,
                Align::Left,
                colour,
            );
            let value_colour = if enabled { colour } else { [0.7, 0.7, 0.7, 1.0] };
            let shown = if focused && enabled {
                format!("<  {value}  >")
            } else {
                value
            };
            self.text(
                B,
                &shown,
                [w / 2.0 + panel / 2.0 - 20.0, y + 2.0],
                22.0,
                Align::Right,
                value_colour,
            );
        }
        if let Some(message) = &menu.message {
            let message = message.clone();
            self.text(B, &message, [w / 2.0, 392.0], 16.0, Align::Center, [1.0, 0.4, 0.3, 1.0]);
        }
        let keys = format!(
            "UP/DOWN CHOOSE  LEFT/RIGHT CHANGE  ENTER RACE  M SOUND {}",
            if muted { "OFF" } else { "ON" }
        );
        self.text(B, &keys, [w / 2.0, 452.0], 14.0, Align::Center, [1.0, 1.0, 1.0, 0.8]);
    }

    /// The loading screen: what is loading.
    pub fn loading(&mut self, setup: &RaceSetup, width: u32, height: u32) {
        let w = self.begin(width, height);
        self.rect(0.0, 0.0, w, 480.0, [0.03, 0.05, 0.1, 0.55]);
        self.text(D, "LOADING", [w / 2.0, 180.0], 64.0, Align::Center, YELLOW);
        let line = format!(
            "{}  -  {}  -  {}",
            setup.mode.name().replace('_', " "),
            setup.track,
            display_name(&setup.car)
        );
        self.text(B, &line, [w / 2.0, 252.0], 22.0, Align::Center, WHITE);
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

        let drafting = race.drafting();
        if let (Some(d), Some(_)) = (&drafting, &standing) {
            // DRAFTING: the clock takes the position readout and the rivals left the lap's; laps mean nothing.
            self.text(B, "TIME", [16.0, 12.0], 18.0, Align::Left, YELLOW);
            let colour = if d.time_left < 10.0 {
                [1.0, 0.35, 0.25, 1.0]
            } else {
                WHITE
            };
            self.text(D, &timer_text(d.time_left), [16.0, 28.0], 44.0, Align::Left, colour);
            self.text(B, "VEHICLES LEFT", [130.0, 12.0], 18.0, Align::Left, YELLOW);
            self.text(
                D,
                &format!("{}/{}", d.rivals - d.caught, d.rivals),
                [130.0, 28.0],
                44.0,
                Align::Left,
                WHITE,
            );
        } else if let Some(s) = &standing {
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
        // `speedFromMetresPerSecond`: m/s × 3.6 for KPH, × 3600 × 0.0006215040339 for MPH.
        let (speed, units) = if self.kph {
            (state.speed_mph / 0.000_621_504_033_9 * 0.001, "KPH")
        } else {
            (state.speed_mph, "MPH")
        };
        let speed = speed.abs().round();
        self.text(D, &format!("{speed}"), [w - 70.0, 392.0], 56.0, Align::Right, WHITE);
        self.text(B, units, [w - 64.0, 422.0], 18.0, Align::Left, YELLOW);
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

        // ELIMINATION's cars still racing and its cut notices; OVERTAKE's clock and count; DRAFTING's bar and catches.
        match session.setup.mode {
            RaceMode::Elimination => {
                let racing = (0..count).filter(|&i| session.is_racing(i)).count();
                self.text(B, "STILL RACING", [16.0, 80.0], 16.0, Align::Left, YELLOW);
                self.text(D, &format!("{racing}"), [16.0, 96.0], 36.0, Align::Left, WHITE);
                if let Some((text, time)) = &session.elimination_notice
                    && *time < 4.0
                    && race.phase() != RacePhase::Finished
                {
                    let text = text.clone();
                    self.text(D, &text, [w / 2.0, 110.0], 32.0, Align::Center, [1.0, 0.35, 0.25, 1.0]);
                }
            }
            RaceMode::Overtake => {
                if let Some(o) = race.overtake() {
                    self.text(B, "TIME LEFT", [w / 2.0, 12.0], 16.0, Align::Center, YELLOW);
                    let colour = if o.time_left < 10.0 {
                        [1.0, 0.35, 0.25, 1.0]
                    } else {
                        WHITE
                    };
                    self.text(D, &clock(o.time_left), [w / 2.0, 28.0], 36.0, Align::Center, colour);
                    self.text(B, "OVERTAKES", [16.0, 80.0], 16.0, Align::Left, YELLOW);
                    self.text(
                        D,
                        &format!("{}/{}", o.overtakes, o.required),
                        [16.0, 96.0],
                        36.0,
                        Align::Left,
                        WHITE,
                    );
                }
            }
            RaceMode::Drafting => {
                // The followed rival's bar where the boost shows, its name under it in gold while the player follows.
                if let Some(target) = drafting.as_ref().and_then(|d| d.target.as_ref()) {
                    let bar = 180.0;
                    let power = target.power.clamp(0.0, 1.0) as f32;
                    self.rect(w - 16.0 - bar, 300.0, bar, 10.0, [0.0, 0.0, 0.0, 0.45]);
                    self.rect(w - 16.0 - bar, 300.0, bar * power, 10.0, [0.35, 0.75, 1.0, 0.95]);
                    let name = session
                        .racers
                        .iter()
                        .find(|r| r.id == target.id)
                        .map_or_else(|| target.id.clone(), |r| display_name(&r.car_id));
                    let colour = if target.following { YELLOW } else { WHITE };
                    self.text(B, &name, [w - 16.0, 314.0], 16.0, Align::Right, colour);
                }
                // A catch's callout where ELIMINATION's notice goes, and the time it earned under it. The last catch
                // ends the race: its callout fades over YOU WIN (it earns no extension), but never over the results.
                // WRONG WAY, in the same spot, takes precedence.
                if let Some(notice) = &session.drafting_notice
                    && let Some(alpha) = banner_alpha(notice.time)
                    && (race.phase() != RacePhase::Finished || race.phase_elapsed() < RESULTS_AFTER)
                    && !standing.as_ref().is_some_and(|s| s.wrong_way)
                {
                    let alpha = alpha as f32;
                    let text = drafting_caught_text(&notice.name);
                    self.text(
                        D,
                        &text,
                        [w / 2.0, 110.0],
                        32.0,
                        Align::Center,
                        [1.0, 0.82, 0.18, alpha],
                    );
                    if notice.extension {
                        self.text(
                            D,
                            "TIME EXTENSION!",
                            [w / 2.0, 146.0],
                            32.0,
                            Align::Center,
                            [1.0, 1.0, 1.0, alpha],
                        );
                    }
                }
            }
            _ => {}
        }

        // Countdown and finish, centre.
        if let Some(label) = race.countdown_label() {
            self.text(D, label, [w / 2.0, 170.0], 96.0, Align::Center, YELLOW);
        }
        if race.phase() == RacePhase::Finished
            && let Some(s) = &standing
        {
            if race.phase_elapsed() >= RESULTS_AFTER {
                self.results(session, w);
            } else {
                let (title, line) = finish_lines(session, s);
                self.text(D, &title, [w / 2.0, 150.0], 64.0, Align::Center, YELLOW);
                self.text(D, &line, [w / 2.0, 214.0], 48.0, Align::Center, WHITE);
            }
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

        if self.show_help && race.phase() != RacePhase::Finished {
            let help = "ARROWS/WASD DRIVE  SPACE HANDBRAKE  SHIFT BOOST  C CAMERA  B LOOK BACK  R RESET  M MUTE  ESC MENU  H HIDE";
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_rounds_up_to_whole_seconds() {
        assert_eq!(timer_text(90.0), "1:30");
        assert_eq!(timer_text(89.01), "1:30");
        assert_eq!(timer_text(0.4), "0:01");
        assert_eq!(timer_text(0.0), "0:00");
        assert_eq!(timer_text(-3.0), "0:00");
        assert_eq!(timer_text(f64::NAN), "0:00");
        assert_eq!(timer_text(605.0), "10:05");
    }

    #[test]
    fn a_catch_callout_names_the_car_and_fades_out_in_two_seconds() {
        assert_eq!(drafting_caught_text("FOCUS RS"), "FOCUS RS CAUGHT");
        assert_eq!(drafting_caught_text(""), "CAUGHT");
        assert_eq!(banner_alpha(0.0), Some(0.0));
        assert_eq!(banner_alpha(0.125), Some(0.5));
        assert_eq!(banner_alpha(1.0), Some(1.0));
        assert_eq!(banner_alpha(1.875), Some(0.5));
        assert_eq!(banner_alpha(2.0), None);
        assert_eq!(banner_alpha(-0.1), None);
        assert_eq!(banner_alpha(f64::NAN), None);
    }
}
