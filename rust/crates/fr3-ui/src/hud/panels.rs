//! The panels of the modes and the counters of drift, air and wheel spin (`hud.md` 7, 8).

use super::View;
use super::paint::Painter;
use fr3_api::ui2d::Argb;
use fr3_base::{Real, r};
use fr3_sim::modes::{self, drafting};
use fr3_sim::overlay::colour::{DARK, GREY, ICON, ORANGE, PANEL, RED, YELLOW};
use fr3_sim::overlay::stunts::{Kind, Shown};
use fr3_sim::world::car::finish;
use fr3_sim::world::modes::{Flying, mode};

/// The two shades behind the light of a burning boost (0x595310, 0x59530c).
const SHADES: [Argb; 2] = [0xfff0_c65f, 0xffe1_9337];
/// Font slots.
const FONT: u8 = 2;
const FINISH_FONT: u8 = 3;
/// Laps of ELIMINATION and DUEL.
const THREE: i32 = 3;
/// Boost of RACING_BOOST and of RACELINE when full, and the bar of a draft, s.
const BURN: f32 = 7.0;
const CHARGE: f32 = 5.0;
const DRAFT: f32 = 4.0;

/// Flow type of a network race.
const NETWORK: i32 = 6;

/// Text ids.
mod id {
    pub const RACELINE_BOOST: i32 = 0x1f3;
    pub const FINISH: i32 = 0x201;
    pub const ATTEMPT: i32 = 0x2fc;
    pub const BEST: i32 = 0x2fd;
    pub const VEHICLES_LEFT: i32 = 0x2fe;
    pub const CAUGHT: i32 = 0x2ff;
    pub const LAP_TIME: i32 = 0x300;
    pub const FEET: i32 = 0x303;
    pub const GATES: i32 = 0x304;
    pub const LAP: i32 = 0x306;
    pub const METRES: i32 = 0x308;
    pub const POSITION: i32 = 0x30a;
    pub const LAST: i32 = 0x30b;
    pub const TARGET: i32 = 0x310;
    pub const TIME: i32 = 0x311;
    pub const AHEAD: i32 = 0x315;
    pub const BEHIND: i32 = 0x316;
    pub const CHANGE_NOW: i32 = 0x319;
    pub const CLEAN: i32 = 0x323;
    pub const OVERTAKE: i32 = 0x324;
    pub const BOOST: i32 = 0x32c;
    pub const REMAINING: i32 = 0x32e;
    pub const TOKENS_NEEDED: i32 = 0x485;
    pub const SECONDS: i32 = 0x599;
}

/// 0x52de60: minutes, seconds, hundredths.
fn split_time(t: f32) -> [i32; 3] {
    let t = (r(t) * 100.0f32).to_i32();
    [t / 6000, t % 6000 / 100, t % 100]
}

/// 0x52dd90.
fn time_text(t: f32) -> String {
    let [m, s, c] = split_time(t.abs());
    let sign = if t < 0.0 { "-" } else { "" };
    format!("{sign}{m:02}:{s:02}.{c:02}")
}

/// `%0.Nf` of the original (0x401b80): halves are rounded up. The numbers here are never negative.
fn fixed(v: f32, decimals: usize) -> String {
    let power = [1.0, 10.0][decimals];
    // exact: 24 bits times 10, and a half
    let units = (f64::from(v) * power + 0.5).floor() as i64;
    match decimals {
        0 => units.to_string(),
        _ => format!("{}.{}", units / 10, units % 10),
    }
}

/// What moves in a row of cells.
#[derive(Clone, Copy)]
enum Light {
    None,
    /// A bright cell, and the two beside it in one direction a little less bright.
    Runs {
        at: i32,
        step: i32,
    },
    /// The last cell has a colour of its own.
    Pulses(Argb),
}

/// A row of ten cells, lit up to and including `last`.
#[derive(Clone, Copy)]
struct Cells {
    last: i32,
    light: Light,
}

impl Cells {
    const LIT: Self = Self {
        last: 10,
        light: Light::None,
    };
    const DARK: Self = Self {
        last: -1,
        light: Light::None,
    };

    /// `value` of `most`: the last lit cell, and how much of the next tenth there is.
    fn full(value: f32, most: f32) -> (i32, f32) {
        let cells = (r(value) / most * 10.0f32).s();
        (r(cells).to_i32(), r(cells).frac())
    }

    /// A boost that burns: the light runs from right to left once for each cell that goes out.
    fn burning(value: f32, most: f32) -> Self {
        if value <= 0.0 {
            return Self::DARK;
        }
        let (last, part) = Self::full(value, most);
        let at = r((r(part) * 10.0f32).s()).to_i32() - (10 - last);
        Self {
            last,
            light: Light::Runs { at, step: 1 },
        }
    }

    fn colour(self, i: i32) -> Argb {
        if i > self.last {
            return DARK;
        }
        match self.light {
            Light::Runs { at, .. } if i == at => YELLOW,
            Light::Runs { at, step } if i == at + step => SHADES[0],
            Light::Runs { at, step } if i == at + 2 * step => SHADES[1],
            Light::Pulses(colour) if i == self.last => colour,
            _ => ORANGE,
        }
    }
}

impl View<'_> {
    fn label(&self, p: &mut Painter, id: i32, at: [f32; 2], alignment: u8) {
        p.text(self.names.text(id), at, FONT, alignment, GREY);
    }

    /// 0x8fa760: the panels of the mode, while it has its callbacks.
    pub(super) fn panels(&self, p: &mut Painter) {
        let w = self.world;
        if !modes::has_panels(w) {
            return;
        }
        let c = &w.cars[self.car.i()];
        let (place, lap) = (i32::from(c.place), i32::from(c.lap));
        // a lap that has not begun yet counts as the first in some modes
        let begun = |laps: i32| if lap < 1 { 1 } else { lap.min(laps) };
        let times = [c.lap_time, c.last_lap, c.best_lap];
        match w.mode() {
            // 0x4f71c0: nothing for the one who has finished
            mode::RACING if w.flow.flow == NETWORK => {
                let laps = w.modes.racing.laps;
                if c.finish != finish::FINISHED {
                    self.place(p, id::POSITION, place, w.session.network_members, false);
                    self.lap(p, begun(laps), laps);
                    self.times(p, times);
                }
            }
            // 0x4f4260
            mode::RACING | mode::RACING_BOOST => {
                let s = &w.modes.racing;
                self.place(p, id::POSITION, place, s.cars, false);
                self.lap(p, begun(s.laps), s.laps);
                self.times(p, times);
                if s.boost != 0 && self.player < 2 {
                    if s.refilling[self.player] == 0 {
                        self.boost(p, c.boost_time, c.boosts);
                    } else {
                        self.refill(p, s.refill[self.player]);
                    }
                }
                self.finished(p, s.humans, &s.finished, place);
            }
            // 0x4f2c10
            mode::ELIMINATION => {
                let s = &w.modes.elimination;
                let left = s.cars - s.out;
                self.lap(p, lap, THREE);
                if place <= left {
                    let danger = left - place < 2 && !(left == 2 && place == 1);
                    self.place(p, id::POSITION, place, left, danger);
                    self.times(p, times);
                }
            }
            // 0x4f2620
            mode::DUEL => {
                let cars = w.modes.duel.stage + 1;
                let place = place.min(cars);
                self.place(p, id::POSITION, place, cars, place > 1);
                self.lap(p, begun(THREE), THREE);
                self.times(p, times);
            }
            // 0x4f35f0
            mode::OVERTAKE => {
                let s = &w.modes.overtake;
                self.place(p, id::CAUGHT, s.count, s.needed, false);
                self.clean(p, s.streak);
                self.clock(p, id::REMAINING, s.clock, true);
            }
            // 0x4f21b0
            mode::DRAFTING => {
                let s = &w.modes.drafting;
                self.count(p, id::VEHICLES_LEFT, s.opponents - s.caught);
                let name = s.target.map_or("", |t| self.names.car(w, t));
                self.line(p, 0, name.to_owned());
                self.line(p, 1, self.distance());
                self.draft(p, s.bar);
                self.clock(p, id::REMAINING, s.clock, true);
            }
            // 0x4f3d10
            mode::RACELINE => {
                let s = &w.modes.raceline;
                self.place(p, id::POSITION, place, s.cars, false);
                self.lap(p, begun(s.laps), s.laps);
                self.times(p, times);
                self.charge(p, s.charge, s.bar_state);
            }
            mode::RELAY => self.relay(p, place, lap, times),
            // 0x4f61f0
            mode::DRIVING_SKILLS => {
                let s = &w.modes.skills;
                self.place(p, id::GATES, s.passed, s.hits + s.passed + s.missed, false);
                self.clock(p, id::REMAINING, s.clock, true);
                fly(p, "plus1", &s.plus, s.next[1]);
            }
            // 0x4f57e0
            mode::SECONDS_OUT => {
                let s = &w.modes.seconds;
                self.count(p, id::TOKENS_NEEDED, s.left);
                self.clock(p, id::REMAINING, s.clock, true);
                fly(p, "minus1", &s.minus, s.next[0][1]);
                fly(p, "plus1", &s.plus, s.next[1][1]);
            }
            // 0x4f68a0
            mode::TIMEATTACK => {
                let s = &w.modes.time_attack;
                self.target(p, s.target);
                self.attempt(p, lap, s.laps);
                self.clock(p, id::TIME, c.lap_time, false);
                self.times(p, [-1.0, c.last_lap, s.best]);
            }
            _ => {}
        }
    }

    /// 0x4f51d0.
    fn relay(&self, p: &mut Painter, place: i32, lap: i32, times: [f32; 3]) {
        let s = &self.world.modes.relay;
        let slot = s.runner.iter().position(|&c| c == Some(self.car));
        self.lap(p, lap, s.laps);
        if let Some(slot) = slot.filter(|&i| s.change_open[i] != 0) {
            self.draft(p, s.draft_left[slot]);
        }
        let place = place.clamp(1, 2);
        self.place(p, id::POSITION, place, 2, false);
        self.times(p, times);
        self.finished(p, s.humans, &s.finished, place);
        // a car that is no runner has the number -1, and the time before the first one is the draft of the second
        let left = slot.map_or(s.draft_left[1], |i| s.change_left[i]);
        if left > 0.0 {
            let now = self.names.text(id::CHANGE_NOW);
            self.line(p, 1, format!("{now} {}", time_text(left)));
        }
    }

    /// 0x4f0f10.
    fn distance(&self) -> String {
        let Some(d) = drafting::distance(self.world) else {
            return String::new();
        };
        let where_ = if d.behind { id::BEHIND } else { id::AHEAD };
        let (value, unit) = if self.distance_units == 1 {
            (d.metres, id::METRES)
        } else {
            (d.feet, id::FEET)
        };
        let (where_, unit) = (self.names.text(where_), self.names.text(unit));
        format!("{where_} {}{unit}", r(value).to_i32())
    }

    /// 0x52fb00: `n` of `most`, red as a warning.
    fn place(&self, p: &mut Painter, text: i32, n: i32, most: i32, warn: bool) {
        let [panel, label, number] = self.layout.position;
        p.picture("panpos", panel, 8, PANEL);
        self.label(p, text, label, 9);
        let n = if n < 0 { 0 } else { n.min(most) };
        let red = if warn { "X" } else { "" };
        p.number(format!("{red}>{n}<D/{most}"), number, 9);
    }

    /// 0x52fbb0: a small number, green when nothing is left.
    fn count(&self, p: &mut Painter, text: i32, n: i32) {
        let [panel, label, number] = self.layout.position;
        p.picture("panpos", panel, 8, PANEL);
        self.label(p, text, label, 9);
        let n = n.max(0);
        let green = if n == 0 { "G" } else { "" };
        p.number(format!("{green}<{n}"), number, 9);
    }

    /// 0x52fc60.
    fn lap(&self, p: &mut Painter, n: i32, laps: i32) {
        let [panel, label, number] = self.layout.lap;
        p.picture("panlap", panel, 9, PANEL);
        self.label(p, id::LAP, label, 8);
        let n = if n < 0 { 0 } else { n.min(laps) };
        p.number(format!(">{n}<D/{laps}"), number, 8);
    }

    /// 0x52fd00: running lap, last and best one, as far as there are any. Half a screen has only the first.
    fn times(&self, p: &mut Painter, [now, last, best]: [f32; 3]) {
        let l = self.layout;
        let rows = [
            (now >= 0.0, id::LAP_TIME, now),
            (last > 0.0 && !self.split, id::LAST, last),
            (best > 0.0 && !self.split, id::BEST, best),
        ];
        for ((_, text, time), y) in rows.into_iter().filter(|row| row.0).zip(l.times_y) {
            p.picture("pantimer", [l.times_x[0], y], 9, PANEL);
            let text = format!("{} {}", self.names.text(text), time_text(time));
            p.text(&text, [l.times_x[1], y], FONT, 9, GREY);
        }
    }

    /// 0x5306d0: blue, in the last ten seconds red when it runs out.
    fn clock(&self, p: &mut Painter, text: i32, time: f32, runs_out: bool) {
        let [panel, label, number] = self.layout.clock;
        p.picture("pantime", panel, 9, PANEL);
        self.label(p, text, label, 8);
        let colour = if runs_out && time < 10.0 { 'X' } else { 'D' };
        p.number(clock_text(colour, time), number, 8);
    }

    /// 0x530950.
    fn target(&self, p: &mut Painter, time: f32) {
        let [panel, label, number] = self.layout.target;
        p.picture("pantarg", panel, 8, PANEL);
        self.label(p, id::TARGET, label, 9);
        p.number(clock_text('D', time), number, 9);
    }

    /// 0x530870.
    fn attempt(&self, p: &mut Painter, n: i32, most: i32) {
        p.picture("pantimer", [0.0, 87.0], 8, PANEL);
        let text = format!("{} {n}/{most}", self.names.text(id::ATTEMPT));
        p.text(&text, [170.0, 87.0], FONT, 9, GREY);
    }

    /// 0x5308f0, 0x530570: the first or the second line on the left.
    fn line(&self, p: &mut Painter, row: usize, text: String) {
        let [panel, label] = self.layout.lines[row];
        p.picture("panclip", panel, 10, PANEL);
        p.text(&text, label, FONT, 8, GREY);
    }

    /// 0x5305d0: seconds of draft that are left. A little of the bar is always seen.
    fn draft(&self, p: &mut Painter, left: f32) {
        let [panel, bar] = self.layout.draft;
        p.picture("panclip", panel, 10, PANEL);
        let part = (r(left) / DRAFT).s();
        if part > 0.0 {
            p.part_of_picture("powover", bar, part.clamp(0.02, 1.0), RED);
        }
    }

    /// 0x530a20.
    fn clean(&self, p: &mut Painter, streak: i32) {
        const RIGHT: f32 = 115.0;
        let panel = self.layout.boost;
        let below = |y: f32| [RIGHT, (r(panel[1]) + y).s()];
        p.picture("panbst", panel, 8, PANEL);
        self.label(p, id::CLEAN, below(3.0), 9);
        self.label(p, id::OVERTAKE, below(18.0), 9);
        p.number(format!("D>{streak}"), below(37.0), 9);
    }

    /// 0x530b90: the place of a human who has finished before the other one, on a plate across his half.
    fn finished(&self, p: &mut Painter, humans: i32, finished: &[i32; 2], place: i32) {
        if humans <= 1 || finished.get(self.player).is_none_or(|&f| f == 0) {
            return;
        }
        let nth = match place {
            1 => 0x2cd,
            2 => 0x2cb,
            3 => 0x2cc,
            _ => 0x2ce,
        };
        let text = format!("{} - {place}{}", self.names.text(id::FINISH), self.names.text(nth));
        let at = self.layout.finish;
        p.text(&text, at, FINISH_FONT, 4, GREY);
        p.rectangle([0.0, at[1] - 10.0], [640.0, at[1] + 10.0], PANEL);
    }

    /// A row of cells (0x52ff94). They stand half a pixel further left and higher than other pictures.
    fn cells(&self, p: &mut Painter, rows: &[(f32, Cells)]) {
        let [sx, sy] = p.kit.scale;
        let [w, h] = p.size("boostbit");
        for i in 0..10 {
            let along = ((Real::ONE + w) * Real::int(i)).s();
            let x = r(sx) * self.layout.cells_x + along;
            for (top, cells) in rows {
                let y = r(sy) * *top;
                let edges = [x.s(), y.s(), (x + w).s(), (y + h).s()];
                p.quad("boostbit", edges, cells.colour(i));
            }
        }
    }

    /// 0x52ff40: a row for each boost; the one that burns goes out.
    fn boost(&self, p: &mut Painter, left: f32, boosts: u8) {
        let burning = Cells::burning(left, BURN);
        let rows = match boosts {
            2 => [Cells::LIT, Cells::LIT],
            1 => [burning, Cells::LIT],
            _ => [Cells::DARK, burning],
        };
        self.boost_rows(p, rows);
    }

    /// 0x52ff40 with the last argument 1: both rows fill in a second, the light in front.
    fn refill(&self, p: &mut Painter, part: f32) {
        let at = Cells::full(part, 1.0).0;
        let row = Cells {
            last: at,
            light: Light::Runs { at, step: -1 },
        };
        let row = if part > 0.0 { row } else { Cells::DARK };
        self.boost_rows(p, [row; 2]);
    }

    fn boost_rows(&self, p: &mut Painter, [upper, lower]: [Cells; 2]) {
        p.picture("panbst", self.layout.boost, 8, PANEL);
        let [y0, y1] = self.layout.cells_y;
        self.cells(p, &[(y0, upper), (y1, lower)]);
        self.label(p, id::BOOST, self.layout.boost_word, 8);
    }

    /// 0x530280: the charge of RACELINE. While it charges its last cell pulses twice a second.
    fn charge(&self, p: &mut Painter, charge: f32, state: i32) {
        const READY: i32 = 1;
        const BURNING: i32 = 2;
        const CHARGING: i32 = 4;
        p.picture("panbst2", self.layout.boost, 8, PANEL);
        let last = Cells::full(charge, CHARGE).0;
        let light = match state {
            CHARGING => Light::Pulses(mixed(r((r(charge) * 2.0f32).s()).frac())),
            _ => Light::None,
        };
        let row = match state {
            BURNING => Cells::burning(charge, CHARGE),
            READY | CHARGING if charge > 0.0 => Cells { last, light },
            _ => Cells::DARK,
        };
        let y = self.layout.cells_y;
        self.cells(p, &[(y[0], row)]);
        self.label(p, id::RACELINE_BOOST, [self.layout.boost_word[0], y[1]], 8);
    }

    /// 0x52e950: what [`fr3_sim::overlay::stunts::advance`] says.
    pub(super) fn stunts(&self, p: &mut Painter, shown: &[Option<Shown>; 3]) {
        /// Half the size of the icon.
        const HALF: f32 = 16.0;
        let (x, rows) = self.layout.stunts;
        for (((shown, kind), y), icon) in shown.iter().zip(Kind::ALL).zip(rows).zip(["drift", "air", "wspin"]) {
            let Some(shown) = shown else { continue };
            p.picture("pantimer", [x, y], 5, PANEL);
            p.picture(icon, [(r(x) - HALF).s(), y], 5, ICON);
            let value = |v: f32| match kind {
                Kind::Spin => fixed(v, 1) + self.names.text(id::SECONDS),
                _ if self.settings.units == 1 => fixed(v, 0) + self.names.text(id::METRES),
                _ => fixed((r(v) * 3.280_84f32).s(), 0) + self.names.text(id::FEET),
            };
            let (text, colour) = match *shown {
                Shown::Running(v) => (value(v), YELLOW),
                Shown::Result { last, best, fresh } => (
                    format!("{} ({})", value(last), value(best)),
                    if fresh { YELLOW } else { GREY },
                ),
            };
            p.text(&text, [(r(x) + HALF).s(), (r(y) + 1.0f32).s()], FONT, 5, colour);
        }
    }
}

/// Large minutes and seconds, small hundredths.
fn clock_text(colour: char, time: f32) -> String {
    let [m, s, c] = split_time(time);
    format!("{colour}>{m:02}:{s:02}<.{c:02}")
}

/// The colour between orange and yellow.
fn mixed(part: f32) -> Argb {
    let [from, to] = [ORANGE, YELLOW].map(u32::to_be_bytes);
    let mut out = [0xff; 4];
    for i in 1..4 {
        let (a, b) = (i32::from(from[i]), i32::from(to[i]));
        out[i] = (Real::int(b - a) * part + Real::int(a)).to_i32() as u8;
    }
    u32::from_be_bytes(out)
}

/// 0x4f5930, 0x4f6340: the "+1" and "-1" that fly for a second (`modes-special.md` 7.1).
fn fly(p: &mut Painter, name: &str, ring: &[Flying; 8], colour: u32) {
    /// They stand until then, s, and the inverse of that time and of the rest of the second.
    const STAND: f32 = 0.325;
    const PER_STAND: f32 = 3.076_923_1;
    const PER_FLIGHT: f32 = 1.481_481_4;
    let [w, h] = p.kit.screen.map(Real::int);
    for f in ring.iter().filter(|f| f.active != 0 && f.time >= 0.0) {
        let (x, opacity, size) = if f.time < STAND {
            (f.x[0], (r(f.time) * PER_STAND).s(), 1.0)
        } else {
            let part = (r(f.time) + -STAND) * PER_FLIGHT;
            let way = r(f.x[1]) - f.x[0];
            (
                (way * (part * part) + f.x[0]).s(),
                (Real::ONE - part).s(),
                (part + 1.0f32).s(),
            )
        };
        let alpha = (r(opacity) * 255.0f32).to_i32().clamp(0, 255) as u32;
        let half = r(size) * 0.05f32;
        let high = half * (4.0f32 / 3.0);
        let edges = [
            (w * (r(x) - half).s()).s(),
            (h * (r(0.148) - high).s()).s(),
            (w * (r(x) + half).s()).s(),
            (h * (high + 0.148f32).s()).s(),
        ];
        p.quad(name, edges, colour & 0x00ff_ffff | alpha << 24);
    }
}
