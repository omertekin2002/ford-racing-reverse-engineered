//! How long a pass of the main loop takes: the frame limiter of the exe for the menus and a race that stands still (0x4f9210, 0x4f9230), and
//! that of FR3AddOns for a running race, which draws between the ticks (P:bad0, P:b890). See `race-flow.md` 5 and `addons-plugin.md` 3.

use fr3_base::{Real, r};
use fr3_sim::tick::{frame_table, pick_row};
use fr3_sim::world::FrameRate;

/// Counts of the processor's clock in a second (QueryPerformanceFrequency of all Windows of today).
pub const COUNTS: i64 = 10_000_000;
/// Units of the limiters in a second, and counts in a unit.
const UNITS: i64 = 10_000;
const UNIT: i64 = COUNTS / UNITS;
/// The time of a frame after something that took long (0x40b010).
const AFTER_A_BREAK: f32 = f32::from_bits(0x3d08_8889);
/// The least time that the work of a tick counts, s, and the length of a unit (P:10038bd4, 0x562e20).
const LEAST_WORK: f32 = 0.0001;
/// A picture is new for a twentieth of a second (P:8edc), counts.
const RECENT: i64 = COUNTS / 20;
/// So many ticks may be made up for (P:b890).
const MOST_LATE: i64 = 8;

/// A time in seconds in counts.
pub fn counts(seconds: f64) -> i64 {
    (seconds * COUNTS as f64).round() as i64
}

/// Counts in milliseconds, as the exe calculates (0x40b0b0, 0x40b290).
fn milliseconds(counts: i64) -> Real {
    Real::new(counts as f64) * (Real::ONE / Real::new(COUNTS as f64)) * 1000.0f32
}

/// Whole units of a time in counts (0x40b290).
fn units(counts: i64) -> i64 {
    (milliseconds(counts) * 10.0f32).get().trunc() as i64
}

/// The clock of the main loop.
#[derive(Clone, Debug)]
pub struct Pacing {
    table: Vec<FrameRate>,
    /// Refresh rate of the display, Hz, 0 = unknown (0x5b3488).
    pub refresh_rate: i32,
    /// Measured length of the last pass, s (0x5879f4).
    pub frame_dt: f32,
    /// The start of the units: the last break (0x5ad20c).
    base: i64,
    /// When it was measured, counts (0x5ad1f8).
    measured: i64,
    /// Start of the present pass in units (0x8e3548).
    start: i64,
    /// When the display took the last picture, counts (P:100c7fb0).
    shown: i64,
    /// Ticks at fixed times, while a race runs.
    ticks: Option<Ticks>,
}

/// The plan of the ticks.
#[derive(Clone, Copy, Debug)]
struct Ticks {
    /// When the last tick was due, counts.
    before: i64,
    /// When the next one is.
    next: i64,
    /// From tick to tick, units.
    wait: u32,
    /// Row of the frame table for the next tick.
    row: usize,
    /// When the work of the present tick began, counts.
    work: i64,
}

impl Pacing {
    /// The clock at the start of the main loop.
    pub fn new(now: f64, refresh_rate: i32) -> Self {
        let mut clock = Self {
            table: frame_table(),
            refresh_rate,
            frame_dt: 0.0,
            base: 0,
            measured: 0,
            shown: i64::MIN / 2,
            start: 0,
            ticks: None,
        };
        clock.restart(now);
        clock
    }

    /// Start of the present pass in units.
    pub fn start(&self) -> i64 {
        self.start
    }

    fn pick(&self, measured: f32) -> usize {
        pick_row(&self.table, measured, self.refresh_rate)
    }

    /// 0x4f91a0: the length of a frame of a row on the real clock. The stored times lie just below their decimal values, so it is one short.
    fn wait(&self, row: usize) -> u32 {
        (r(self.table[row].tick_dt) * 10_000.0f32).to_i32() as u32
    }

    /// Length of a tick of a row.
    pub fn tick_dt(&self, row: usize) -> f32 {
        self.table[row].tick_dt
    }

    /// 0x40b010: the pass took long for a reason of its own. The next one counts as one of 1/30 s.
    pub fn restart(&mut self, now: f64) {
        self.frame_dt = AFTER_A_BREAK;
        self.measured = counts(now);
        self.base = self.measured;
        self.start = 0;
    }

    /// 0x40b0b0: the time since the last call is the length of the pass.
    pub fn measure(&mut self, now: f64) {
        let now = counts(now);
        let dt = (milliseconds(now - self.measured) * Real::new(0.001)).s();
        self.measured = now;
        self.frame_dt = if dt == 0.0 { 0.001 } else { dt };
    }

    /// 0x4f9210: row and length of the tick of a pass of the exe's own loop.
    pub fn menu_tick(&self) -> (usize, f32) {
        let row = self.pick(self.frame_dt);
        (row, self.table[row].tick_dt)
    }

    /// 0x4f9230 without the waiting: the length of the pass in units. `least`: the row of a replay that plays.
    pub fn end_of_pass(&mut self, now: f64, least: i32) -> u32 {
        self.ticks = None;
        // no time at all would count as a second; the original takes longer than a unit for each picture
        let passed = (units(counts(now) - self.base) - self.start).max(1);
        let row = self.pick((Real::new(passed as f64) * LEAST_WORK).s());
        self.wait(row.max(usize::try_from(least).unwrap_or(0)))
    }

    /// 0x4f91a0: until when a pass that lasts so long sleeps before it looks again, s; `None` when it is over. The time to sleep comes from the
    /// time that has passed, not from the time that is left, so a long pass takes some milliseconds more.
    pub fn sleep(&mut self, now: f64, wait: u32) -> Option<f64> {
        let now = counts(now) - self.base;
        let passed = units(now) - self.start;
        if passed >= i64::from(wait) {
            self.start += i64::from(wait);
            return None;
        }
        let sleep = (passed / 100 - 1).max(0) * (COUNTS / 1000);
        let until = if sleep > 0 {
            now + sleep
        } else {
            // Sleep(0) again and again, until the end or until it sleeps longer; the calculation of the units loses a little
            let unit = self.start + i64::from(wait).min(200);
            let mut next = unit * UNIT;
            while units(next) < unit {
                next += 1;
            }
            next
        };
        Some((self.base + until) as f64 / COUNTS as f64)
    }

    /// The exe's own loop has the pass.
    pub fn end_ticks(&mut self) {
        self.ticks = None;
    }

    /// The display has taken a picture and the game goes on (P:3a60).
    pub fn picture_shown(&mut self, now: f64) {
        self.shown = counts(now);
    }

    /// P:8eb0: the plan of the ticks goes by the beats of the display: now is when it took the last picture, if that is not long ago.
    fn beat(&self, now: f64) -> i64 {
        let now = counts(now);
        if (0..RECENT).contains(&(now - self.shown)) {
            self.shown
        } else {
            now
        }
    }

    /// The plugin has this pass.
    pub fn ticks(&self) -> bool {
        self.ticks.is_some()
    }

    /// Whether the race ticks at fixed times already. When not, the next tick is due now (P:bad0).
    pub fn begin_ticks(&mut self, now: f64) -> bool {
        if self.ticks.is_some() {
            return true;
        }
        let now = self.beat(now);
        self.ticks = Some(Ticks {
            before: now,
            next: now,
            wait: 0,
            row: self.pick(self.frame_dt),
            work: 0,
        });
        false
    }

    /// Whether the time of the next tick has come.
    pub fn is_due(&self, now: f64) -> bool {
        self.ticks.is_none_or(|t| self.beat(now) >= t.next)
    }

    /// When it comes, s.
    pub fn next_tick(&self) -> f64 {
        self.ticks.map_or(0.0, |t| t.next as f64 / COUNTS as f64)
    }

    /// The part of the way from the last tick to the next one, and the length of that way in units (P:8590).
    pub fn between(&self, now: f64) -> (f32, u32) {
        let Some(t) = self.ticks.filter(|t| t.wait > 0) else {
            return (1.0, 1);
        };
        // the plugin calculates with SSE, which rounds to the nearest
        let part = (self.beat(now) - t.before) as f32 / (i64::from(t.wait) * UNIT) as f32;
        (part.clamp(0.0, 1.0), t.wait)
    }

    /// The work of a pass begins, behind its pictures (P:bad0): the row of the frame table for its tick (P:cd10).
    pub fn begin_tick(&mut self, now: f64) -> i32 {
        self.ticks.as_mut().map_or(1, |t| {
            t.work = counts(now);
            t.row as i32
        })
    }

    /// P:b890: the tick is made. Its work chooses the row of the next one, and that the time until then.
    pub fn end_tick(&mut self, now: f64, least: i32) {
        let Some(mut t) = self.ticks else { return };
        let now = counts(now);
        let row = self.pick(((now - t.work) as f32 / COUNTS as f32).max(LEAST_WORK));
        t.row = row.max(usize::try_from(least).unwrap_or(0));
        t.wait = self.wait(t.row);
        let wait = i64::from(t.wait) * UNIT;
        t.before = t.next;
        t.next += wait;
        if now - t.next > MOST_LATE * wait {
            t.next = now;
        }
        self.frame_dt = t.wait as f32 * LEAST_WORK;
        self.measured = now;
        self.start = units(now - self.base);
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
            assert_eq!(p.next_tick(), f64::from(wait) / 10_000.0, "{refresh} Hz");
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
            let mut ticks = 0i32;
            while p.is_due(late) && ticks < 20 {
                p.begin_tick(late);
                p.end_tick(late, 0);
                ticks += 1;
            }
            assert!(ticks.abs_diff(want) <= 1, "{late}: {ticks}");
        }
    }

    /// The menus: a pass of 16.7 ms counts as the row below 60 Hz.
    #[test]
    fn the_menus_measure_their_passes() {
        let mut p = Pacing::new(0.0, 60);
        let wait = p.end_of_pass(0.001, 0);
        assert_eq!(wait, 165);
        let mut now = 0.001;
        while let Some(until) = p.sleep(now, wait) {
            now = until;
        }
        assert_eq!(now, 0.016_500_1);
        p.measure(0.0167);
        assert_eq!(p.menu_tick().0, 14);
    }
}
