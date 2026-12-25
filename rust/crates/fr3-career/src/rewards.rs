//! REWARD.DAT: goals and what they give (`progression.md` 2). Task: career-progression.

use crate::Career;
use crate::unlock::Item;

/// The done bits of the goals, one byte a goal, bit s = profile s. Not saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoalsDone(pub Vec<u8>);

/// Goal types with the numbers that the caller knows (0x499670's a, b, c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// 1: challenges with a result.
    ChallengeCount(i32),
    /// 2: car, place (1 won, 6 lost), level.
    ChallengePosition(i32, i32, i32),
    /// 3: theme, its challenges, those with a result.
    ChallengeTheme(i32, i32, i32),
    /// 4: cup, place.
    CompetitionPosition(i32, i32),
    /// 5: cup, place in the round.
    RoundPosition(i32, i32),
    /// 6: cups and tokens.
    CupAndTokenCount(i32, i32),
    /// 7.
    Initialisation,
    /// 8.
    ShieldCount(i32),
    /// 9.
    TokenCount(i32),
}

/// A reward: kind and index of the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reward {
    /// Kind.
    pub kind: Item,
    /// Index in its list.
    pub index: usize,
}

/// Rewards that a goal gives now and that the profile does not have yet, in the order in which the REWARDS screen shows
/// them (0x499770, 0x499960).
pub fn pending(career: &Career, goal: Goal) -> Vec<Reward> {
    let _ = (career, goal);
    todo!("career-progression: 0x499770")
}

/// Grants every matching goal (0x499670).
pub fn grant(career: &mut Career, goal: Goal) {
    let _ = (career, goal);
    todo!("career-progression: 0x499670")
}
