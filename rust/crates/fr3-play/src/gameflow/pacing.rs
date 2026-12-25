//! How long a pass of the main loop takes: the frame limiter of the exe for the menus and a race that stands still (0x4f9210, 0x4f9230), and
//! that of FR3AddOns for a running race, which draws between the ticks (P:bad0, P:b890). See `race-flow.md` 5 and `addons-plugin.md` 3.

use fr3_base::r;
use fr3_sim::tick::{frame_table, pick_row};
use fr3_sim::world::FrameRate;

/// Units of the limiter in a second.
const UNITS: f64 = 10_000.0;
/// The time of a frame after something that took long (0x40b010).
const AFTER_A_BREAK: f32 = f32::from_bits(0x3d08_8889);
/// The least time that the work of a tick counts, s (P:10038bd4).
const LEAST_WORK: f32 = 0.0001;
/// So many ticks may be made up for (P:b890).
const MOST_LATE: f64 = 8.0;

/// Whole units of a time in seconds.
fn units(seconds: f64) -> f64 {
    (seconds * UNITS).trunc()
}

/// The clock of the main loop.
#[derive(Clone, Debug)]
pub struct Pacing {
    table: Vec<FrameRate>,
    /// Refresh rate of the display, Hz, 0 = unknown (0x5b3488).
    pub refresh_rate: i32,
    /// Measured length of the last pass, s (0x5879f4).
    pub frame_dt: f32,
    /// When it was measured.
    measured: f64,
    /// Start of the present pass in units (0x8e3548).
    start: f64,
    /// Ticks at fixed times, while a race runs.
    ticks: Option<Ticks>,
}

/// The plan of the ticks.
#[derive(Clone, Copy, Debug)]
struct Ticks {
    /// When the last tick was due, units.
    before: f64,
    /// When the next one is.
    next: f64,
    /// From tick to tick.
    wait: u32,
    /// Row of the frame table for the next tick.
    row: usize,
    /// When the work of the present tick began, s.
    work: f64,
}

impl Pacing {
    /// The clock at the start of the main loop.
    pub fn new(now: f64, refresh_rate: i32) -> Self {
        let mut clock = Self {
            table: frame_table(),
            refresh_rate,
            frame_dt: 0.0,
            measured: 0.0,
            start: 0.0,
            ticks: None,
        };
        clock.restart(now);
        clock
    }

    fn pick(&self, measured: f32) -> usize {
        pick_row(&self.table, measured, self.refresh_rate)
    }

    /// 0x4f91a0: the length of a frame of a row on the real clock. The stored times lie just below their decimal values, so it is one short.
    fn wait(&self, row: usize) -> u32 {
        (r(self.table[row].tick_dt) * UNITS as f32).to_i32() as u32
    }

    /// 0x40b010: the pass took long for a reason of its own. The next one counts as one of 1/30 s.
    pub fn restart(&mut self, now: f64) {
        self.frame_dt = AFTER_A_BREAK;
        self.measured = now;
        self.start = units(now);
    }

    /// 0x40b0b0: the time since the last call is the length of the pass.
    pub fn measure(&mut self, now: f64) {
        let dt = (now - self.measured) as f32;
        self.measured = now;
        self.frame_dt = if dt > 0.0 { dt } else { 0.001 };
    }

    /// 0x4f9210: row and length of the tick of a pass of the exe's own loop.
    pub fn menu_tick(&self) -> (usize, f32) {
        let row = self.pick(self.frame_dt);
        (row, self.table[row].tick_dt)
    }

    /// 0x4f9230 without the waiting: until when the pass lasts, s. `least`: the row of a replay that plays.
    pub fn end_of_pass(&mut self, now: f64, least: i32) -> f64 {
        self.ticks = None;
        let row = self.pick(((units(now) - self.start) / UNITS) as f32);
        let row = row.max(usize::try_from(least).unwrap_or(0));
        self.start += f64::from(self.wait(row));
        self.start / UNITS
    }

    /// Whether the race ticks at fixed times already. When not, the next tick is due now (P:bad0).
    pub fn begin_ticks(&mut self, now: f64) -> bool {
        if self.ticks.is_some() {
            return true;
        }
        let now = units(now);
        self.ticks = Some(Ticks {
            before: now,
            next: now,
            wait: 0,
            row: self.pick(self.frame_dt),
            work: 0.0,
        });
        false
    }

    /// Whether the time of the next tick has come.
    pub fn is_due(&self, now: f64) -> bool {
        self.ticks.is_none_or(|t| units(now) >= t.next)
    }

    /// When it comes, s.
    pub fn next_tick(&self) -> f64 {
        self.ticks.map_or(0.0, |t| t.next / UNITS)
    }

    /// The part of the way from the last tick to the next one, and the length of that way in units (P:8590).
    pub fn between(&self, now: f64) -> (f32, u32) {
        let Some(t) = self.ticks.filter(|t| t.wait > 0) else {
            return (1.0, 1);
        };
        let part = (now * UNITS - t.before) / f64::from(t.wait);
        (part.clamp(0.0, 1.0) as f32, t.wait)
    }

    /// The work of a tick begins: its row of the frame table (P:cd10).
    pub fn begin_tick(&mut self, now: f64) -> i32 {
        self.ticks.as_mut().map_or(1, |t| {
            t.work = now;
            t.row as i32
        })
    }

    /// P:b890: the tick is made. Its work chooses the row of the next one, and that the time until then.
    pub fn end_tick(&mut self, now: f64, least: i32) {
        let Some(mut t) = self.ticks else { return };
        let row = self.pick(((now - t.work) as f32).max(LEAST_WORK));
        t.row = row.max(usize::try_from(least).unwrap_or(0));
        t.wait = self.wait(t.row);
        t.before = t.next;
        t.next += f64::from(t.wait);
        let now = units(now);
        if now - t.next > MOST_LATE * f64::from(t.wait) {
            t.next = now;
        }
        self.frame_dt = t.wait as f32 * LEAST_WORK;
        self.measured = now / UNITS;
        self.start = now;
        self.ticks = Some(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `race-flow.md` 5.2, 5.3: rows and waits of the running original.
    #[test]
    fn a_fast_machine_ticks_by_the_display() {
        for (refresh, row, wait) in [
            (0, 1, 82),
            (59, 14, 180),
            (60, 13, 165),
            (75, 10, 132),
            (120, 1, 82),
            (240, 1, 82),
        ] {
            let mut p = Pacing::new(0.0, refresh);
            assert!(!p.begin_ticks(0.0));
            p.begin_tick(0.0);
            p.end_tick(0.0, 0);
            assert_eq!(p.begin_tick(0.0), row, "{refresh} Hz");
            assert_eq!(p.next_tick(), f64::from(wait) / UNITS, "{refresh} Hz");
        }
    }

    /// 20.134 s of game time in 20 s, as measured with the plugin at 60 Hz (`addons-plugin.md` 3).
    #[test]
    fn the_race_runs_a_little_fast() {
        let mut p = Pacing::new(0.0, 60);
        p.begin_ticks(0.0);
        let (mut now, mut ticks) = (0.0, 0);
        while now < 20.0 {
            while p.is_due(now) {
                p.begin_tick(now);
                p.end_tick(now, 0);
                ticks += 1;
            }
            now += 1.0 / 60.0;
        }
        assert!((f64::from(ticks) * 0.0166 - 20.134).abs() < 0.02, "{ticks}");
    }

    #[test]
    fn eight_late_ticks_are_made_up_for_and_more_are_lost() {
        for (late, want) in [(0.13, 8), (0.6, 1)] {
            let mut p = Pacing::new(0.0, 60);
            p.begin_ticks(0.0);
            p.begin_tick(0.0);
            p.end_tick(0.0, 0);
            let mut ticks = 0;
            while p.is_due(late) && ticks < 20 {
                p.begin_tick(late);
                p.end_tick(late, 0);
                ticks += 1;
            }
            assert!((ticks as i32 - want).abs() <= 1, "{late}: {ticks}");
        }
    }

    /// The menus: a pass of 16.7 ms counts as the row below 60 Hz.
    #[test]
    fn the_menus_measure_their_passes() {
        let mut p = Pacing::new(0.0, 60);
        let end = p.end_of_pass(0.001, 0);
        assert_eq!(end, 0.0165);
        p.measure(0.0167);
        assert_eq!(p.menu_tick().0, 14);
    }
}
