//! Driver rating (`progression.md` 5): points for challenges and cups, six ratings, and what DRIVER_RATING shows.

use crate::Career;
use crate::profile::Profile;
use fr3_base::num::r;

/// Points at which rating 1..=6 begins (0x591874).
pub const THRESHOLDS: [i32; 6] = [0, 20, 50, 100, 180, 280];
/// Points of a challenge by its result 0..=3 (0x591860).
pub const CHALLENGE_POINTS: [i32; 4] = [0, 1, 2, 5];
/// Points of a cup by its best place 0..=6 (0x591844).
pub const CUP_POINTS: [i32; 7] = [0, 10, 6, 4, 0, 0, 0];

/// Points of a result. A result that does not exist, out of a damaged save file, gets what lies before or behind its table: the two tables and the
/// thresholds lie one behind the other. Farther away the original reads anything or crashes, and here it is nothing.
fn points(first: i32, result: i32) -> i32 {
    // 0x591840, 1 since the start of the program, and the word behind the thresholds
    let words = [1].iter().chain(&CUP_POINTS).chain(&CHALLENGE_POINTS);
    let words = words.chain(&[0]).chain(&THRESHOLDS).chain(&[i32::MIN]);
    let at = first.checked_add(result).and_then(|i| usize::try_from(i).ok());
    at.and_then(|i| words.copied().nth(i)).unwrap_or(0)
}

/// Points of a cup by its best place.
pub(crate) fn cup_points(result: i32) -> i32 {
    points(1, result)
}

/// Points of a challenge by its result.
pub(crate) fn challenge_points(result: i32) -> i32 {
    points(1 + CUP_POINTS.len() as i32, result)
}

/// 0x4a2670: the rating 1..=6 for a number of points.
pub fn rating_of(points: i32) -> i32 {
    THRESHOLDS.iter().filter(|&&t| points >= t).count().max(1) as i32
}

/// 0x591870 + rating * 4, with the word before and the one after the table: a new profile has rating 0.
fn threshold(rating: i32) -> i32 {
    match rating {
        1..=6 => THRESHOLDS[rating as usize - 1],
        7 => i32::MIN,
        _ => 0,
    }
}

/// Text id of a rating's name (0x590d34); 0, nothing done yet, shows as 1.
pub fn text(rating: i32) -> i32 {
    match rating {
        2 => 0x158,
        3 => 0x15d,
        4 => 0x15b,
        5 => 0x159,
        6 => 0x15a,
        _ => 0x15c,
    }
}

/// 0x51db30: what the announcer says when a rating is reached.
pub fn speech(rating: i32) -> Option<i32> {
    [0xd5, 0xd9, 0xd8, 0xd6, 0xd7].get((rating - 2) as usize).copied()
}

/// The kind of result that DRIVER_RATING shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Rows EASY, MEDIUM, HARD.
    Challenge,
    /// Rows 3rd, 2nd, 1st.
    Cup,
}

/// What DRIVER_RATING needs, taken before and while it stores the result (0x4d05f0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Award {
    /// Kind of result.
    pub kind: Kind,
    /// Rating at the start, 1..=6.
    pub rating: i32,
    /// How full its bar is, percent.
    pub bar: i32,
    /// Which rows are lit, lowest first: those above the old result up to the new one (0x4d0820, 0x4d0960).
    pub lit: [bool; 3],
}

impl Award {
    fn new(kind: Kind, before: &Profile, old: i32, new: i32) -> Self {
        // Rows reached by a result.
        let rows = |result: i32| match kind {
            // one before the table, out of a damaged save file: only the row of the new result is lit
            Kind::Challenge if result < 0 => new - 1,
            Kind::Challenge => result,
            Kind::Cup if (1..=3).contains(&result) => 4 - result,
            Kind::Cup => 0,
        };
        let (old, new) = (rows(old), rows(new));
        Self {
            kind,
            rating: before.rating.max(1),
            bar: before.rating_bar(),
            lit: std::array::from_fn(|i| (old + 1..=new).contains(&(i as i32 + 1))),
        }
    }
}

/// 0x4d1090: the part of a rating's bar that each row fills, lowest first: the points of the row above those of the row
/// before, over the length of the rating. Nothing is left to fill at rating 6.
pub fn row_shares(kind: Kind, rating: i32) -> Option<[f32; 3]> {
    if !(1..6).contains(&rating) {
        return None;
    }
    let points = match kind {
        Kind::Challenge => [CHALLENGE_POINTS[1], CHALLENGE_POINTS[2], CHALLENGE_POINTS[3]],
        Kind::Cup => [CUP_POINTS[3], CUP_POINTS[2], CUP_POINTS[1]],
    };
    let [low, middle, high] = points.map(|p| p as f32);
    let second = (r(middle) - low).s();
    let third = (r(high) - (r(second) + low).s()).s();
    let one = r(1.0) / (threshold(rating + 1) - threshold(rating)) as f32;
    Some([(r(low) * one).s(), (one * second).s(), (one * third).s()])
}

impl Profile {
    /// 0x4a22a0: counts the points and the rating again.
    pub fn update_rating(&mut self) {
        let [challenges, cups] = self.counts.map(|n| usize::try_from(n).unwrap_or(0));
        let challenges = self
            .challenge_results
            .iter()
            .take(challenges)
            .map(|&r| challenge_points(r));
        let cups = self.cup_results.iter().take(cups).skip(1).map(|&r| cup_points(r));
        self.rating_points = challenges.chain(cups).fold(0, i32::wrapping_add);
        self.rating = rating_of(self.rating_points);
    }

    /// 0x4a10c0: how full the bar of the rating is, percent, rounded up.
    pub fn rating_bar(&self) -> i32 {
        let begin = threshold(self.rating);
        let points = self.rating_points.wrapping_sub(begin);
        if points == 0 {
            return 0;
        }
        // The original converts both numbers from integers, which is exact on the stack.
        let length = threshold(self.rating + 1).wrapping_sub(begin);
        (r(points as f32) / length as f32 * 100.0).ceil().to_i32()
    }

    /// 0x4a1140: percent of all points, rounded up. After the cheat the points count every car and exceed the 280.
    pub fn percent_complete(&self) -> i32 {
        let share = r(self.rating_points as f32) * 100.0 / threshold(6) as f32;
        share.ceil().to_i32().clamp(0, 100)
    }
}

impl Career {
    /// 0x4a22a0 for the profile in use.
    pub fn update_rating(&mut self) {
        if let Some(p) = self.profile_mut() {
            p.update_rating();
        }
    }

    /// 0x4d05f0 after a challenge that was better: stores the result of `car` and tells what the screen shows.
    pub fn award_challenge(&mut self, car: usize) -> Option<Award> {
        let old = self.challenge_result(car);
        let before = self.profile()?.clone();
        self.finish_challenge(car, true);
        Some(Award::new(Kind::Challenge, &before, old, self.challenge_result(car)))
    }

    /// 0x4d05f0 after a cup that was better: the same with the final place.
    pub fn award_cup(&mut self) -> Option<Award> {
        let cup = self.cup()?.cup;
        let old = self.cup_result(cup);
        let before = self.profile()?.clone();
        self.store_cup_result();
        Some(Award::new(Kind::Cup, &before, old, self.cup_result(cup)))
    }
}
