//! Shuffle Challenge: 28 challenges in 7 themes (`progression.md` 4). A challenge is named by its car: its index in the
//! unlock lists and in the results is the car's. The race file: [`crate::race_setup::challenge_file`].

use crate::Career;
use crate::content::Content;
use crate::rating::CHALLENGE_POINTS;

/// The themes 1..=7 in the order of the challenge page (0x4ace70) and of the token cabinet (0x4c5b28).
pub const THEMES_ON_SCREEN: [i32; 7] = [6, 4, 2, 1, 3, 7, 5];

/// Text id and announcer sample of a theme (0x590b98 + theme * 0x2c, 0x51d7e0).
pub fn theme_info(theme: i32) -> (i32, i32) {
    match theme {
        1 => (126, 0x80),
        2 => (130, 0x82),
        3 => (127, 0x83),
        4 => (125, 0x84),
        5 => (129, 0x85),
        6 => (124, 0x86),
        7 => (128, 0x87),
        _ => (0, 0),
    }
}

/// Model of a theme's shield in `3DDATA/UI` and its picture in `GRAPHICS/GAME/SHIELDS`.
pub fn shield_model(theme: i32) -> &'static str {
    match theme {
        1 => "SHD_CON",
        2 => "SHD_GEN",
        3 => "SHD_GT",
        4 => "SHD_MUS",
        5 => "SHD_SVT",
        6 => "SHD_TBRD",
        7 => "SHD_TRCK",
        _ => "INVALID",
    }
}

/// The cars of a theme in the order of the database, which is that of the pictures.
pub fn cars_of_theme(content: &Content, theme: i32) -> Vec<usize> {
    let cars = content.cars.iter().enumerate();
    cars.filter(|(_, c)| c.theme == theme).map(|(i, _)| i).collect()
}

impl Career {
    /// 0x4a2750: the hardest level won, 0 none, 1 easy, 2 medium, 3 hard.
    pub fn challenge_result(&self, car: usize) -> i32 {
        self.profile().map_or(0, |p| p.challenge_results[car])
    }

    /// 0x4a2710: keeps a result that is worth more than the stored one.
    pub fn store_challenge_result(&mut self, car: usize, level: i32) {
        let Some(p) = self.profile_mut() else { return };
        let old = &mut p.challenge_results[car];
        if CHALLENGE_POINTS[level as usize] > CHALLENGE_POINTS[*old as usize] {
            *old = level;
        }
    }

    /// 0x4a2760: challenges with at least this result.
    pub fn challenges_won(&self, level: i32) -> i32 {
        let results = self.profile().map_or(&[][..], |p| &p.challenge_results);
        results.iter().filter(|&&r| r >= level).count() as i32
    }

    /// 0x49c460: the challenges of a theme and how many of them are won, on any level.
    pub fn theme_progress(&self, theme: i32) -> (i32, i32) {
        let cars = cars_of_theme(&self.content, theme);
        let won = cars.iter().filter(|&&car| self.challenge_result(car) > 0).count();
        (cars.len() as i32, won as i32)
    }

    /// 0x4a28d0 for a challenge: whether DRIVER_RATING comes, which then stores the result; otherwise
    /// [`Career::finish_challenge`] is called at once.
    pub fn challenge_is_better(&self, car: usize, won: bool) -> bool {
        won && self.profile().is_some_and(|p| p.challenge_results[car] < p.level)
    }

    /// 0x527180: stores a won challenge with the level of the profile and counts the rating again. A lost one changes
    /// nothing.
    pub fn finish_challenge(&mut self, car: usize, won: bool) {
        if !won {
            return;
        }
        let level = self.profile().map_or(1, |p| p.level);
        self.store_challenge_result(car, level);
        self.update_rating();
    }
}
