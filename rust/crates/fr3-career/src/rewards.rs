//! REWARD.DAT: goals, what they give, and the chain of REWARDS screens after a race (`progression.md` 2).

use crate::Career;
use crate::content::{Content, GoalRule};
use crate::unlock::Item;

/// The done bits of the goals, one byte a goal, bit s = profile s. Not saved. The goals are numbered through all
/// objectives in the order of the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoalsDone(pub Vec<u8>);

impl GoalsDone {
    /// What a reset of a slot leaves: 0x499ab0 clears all goals, then the grant to a new profile (0x4994e0, 0x4996a0)
    /// marks its goals that name an item.
    pub fn reset(&mut self, slot: usize, content: &Content) {
        let goals = content
            .objectives
            .iter()
            .flat_map(|o| o.goals.iter().map(move |g| (o, g)));
        self.0.resize(goals.clone().count(), 0);
        for (done, (objective, goal)) in self.0.iter_mut().zip(goals) {
            let mut given = goal
                .blocks
                .first()
                .into_iter()
                .flatten()
                .map(|&r| objective.rewards[r].1);
            *done = *done & !(1 << slot) | u8::from(goal.kind == 7 && given.any(|item| item.is_some())) << slot;
        }
    }
}

/// Goal types with the numbers that the caller knows (0x499670's a, b, c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// 1: challenges with a result.
    ChallengeCount(i32),
    /// 2: car (the game always asks with -1, so a goal for one car never matches), place (1 won, 6 lost), level.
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

impl Goal {
    fn matches(self, rule: &GoalRule) -> bool {
        let [first, second, third] = rule.values;
        let any = |value: i32, own: i32| value == own || value == -1;
        match (rule.kind, self) {
            (1, Self::ChallengeCount(n)) | (8, Self::ShieldCount(n)) | (9, Self::TokenCount(n)) => n == first,
            (2, Self::ChallengePosition(car, place, level)) => any(third, car) && place == first && any(second, level),
            (3, Self::ChallengeTheme(theme, all, won)) => any(first, theme) && all == won,
            (4, Self::CompetitionPosition(cup, place)) | (5, Self::RoundPosition(cup, place)) => {
                any(second, cup) && place == first
            }
            (6, Self::CupAndTokenCount(cups, tokens)) => cups == first && tokens == second,
            (7, Self::Initialisation) => true,
            _ => false,
        }
    }
}

/// A reward: kind and index of the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reward {
    /// Kind.
    pub kind: Item,
    /// Index in its list.
    pub index: usize,
}

/// What CURRENT stands for in the file: the choices in the gameflow object (0x499a20).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Current {
    /// Car of player 1 (+c24): the chosen one; setting up a round makes it that of the cup.
    pub car: usize,
    /// Cup 1..=14 (+c34).
    pub cup: i32,
    /// Mode 1..=11 (+c2c).
    pub mode: i32,
    /// Track (+c30).
    pub track: usize,
    /// Kind of single-player game (+b98), which is meant to be a trophy.
    pub single_type: i32,
}

impl Current {
    /// 0x499a20: a reward of the file with its item; `None` for the kinds that have no current item.
    fn resolve(&self, content: &Content, (kind, index): (Item, Option<usize>)) -> Option<Reward> {
        let index = match (index, kind) {
            (Some(index), _) => index,
            (None, Item::Car | Item::Challenge | Item::Liveries | Item::Token) => self.car,
            (None, Item::Shield) => content.cars[self.car].theme as usize,
            (None, Item::Competition | Item::Cup) => self.cup as usize,
            (None, Item::GameMode) => self.mode as usize,
            (None, Item::Track) => self.track,
            (None, Item::Trophy) => self.single_type as usize,
            (None, Item::Movie | Item::PicturePack) => return None,
        };
        Some(Reward { kind, index })
    }
}

/// A goal by its objective and its number in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoalId {
    objective: usize,
    goal: usize,
}

/// All goals as the original walks them, from the last to the first, with their number in [`GoalsDone`].
fn walk(content: &Content) -> impl Iterator<Item = (usize, GoalId, &GoalRule)> {
    let ids = content.objectives.iter().enumerate().flat_map(|(objective, o)| {
        let goals = o.goals.iter().enumerate();
        goals.map(move |(goal, rule)| (GoalId { objective, goal }, rule))
    });
    let ids: Vec<_> = ids.enumerate().map(|(n, (id, rule))| (n, id, rule)).collect();
    ids.into_iter().rev()
}

/// 0x499770: the next goal after `last` that matches and has not given its rewards to the profile yet. Type 7 never
/// shows anything.
pub(crate) fn next_goal(career: &Career, last: Option<GoalId>, goal: Goal) -> Option<GoalId> {
    let slot = career.current?;
    let open = |n: usize| career.goals_done.0[n] >> slot & 1 == 0;
    walk(&career.content)
        .skip_while(|&(_, id, _)| last.is_some_and(|last| last != id))
        .skip(usize::from(last.is_some()))
        .find(|&(n, _, rule)| open(n) && rule.kind != 7 && goal.matches(rule))
        .map(|(_, id, _)| id)
}

/// The rewards of a goal in the order of the file; `block` chooses the alternative.
pub(crate) fn rewards_of(
    content: &Content,
    id: GoalId,
    block: usize,
) -> impl Iterator<Item = (Item, Option<usize>)> + '_ {
    let objective = &content.objectives[id.objective];
    let numbers = objective.goals[id.goal].blocks.get(block).into_iter().flatten();
    numbers.map(|&n| objective.rewards[n])
}

/// 0x499960: the next reward of a goal after number `last` of its objective.
fn next_item(content: &Content, id: GoalId, last: Option<usize>, block: usize) -> Option<usize> {
    let objective = &content.objectives[id.objective];
    let mut numbers = objective.goals[id.goal].blocks.get(block)?.iter().copied();
    numbers.find(|&n| last.is_none_or(|last| n > last))
}

/// 0x499670, 0x4994e0: gives everything of every matching goal that has not given yet. A goal that names an item is done
/// for the profile then; one with only CURRENT items can give again.
pub fn grant(career: &mut Career, current: &Current, goal: Goal, block: usize) {
    let Some(slot) = career.current else { return };
    let mut done = Vec::new();
    for (n, id, rule) in walk(&career.content) {
        if career.goals_done.0[n] >> slot & 1 == 1 || !goal.matches(rule) {
            continue;
        }
        for reward in rewards_of(&career.content, id, block) {
            if reward.1.is_some() {
                done.push(n);
            }
            if let Some(item) = current.resolve(&career.content, reward) {
                career.unlocks.set(slot, item.kind, item.index, true);
            }
        }
    }
    for n in done {
        career.goals_done.0[n] |= 1 << slot;
    }
}

impl Career {
    /// 0x499b00, when a used profile is chosen (module 0xc): a CHALLENGE_COUNT goal with alternatives is done if one of
    /// its challenges is open, because done bits are not saved. The shipped file has no such goal.
    pub fn mark_done_choices(&mut self) {
        let Some(slot) = self.current else { return };
        for car in 0..self.unlocks.size(Item::Challenge) {
            if !self.unlocks.has(slot, Item::Challenge, car) {
                continue;
            }
            let gives = |id: GoalId, rule: &GoalRule| {
                rule.kind == 1
                    && rule.blocks.len() > 1
                    && (0..rule.blocks.len())
                        .any(|b| rewards_of(&self.content, id, b).any(|r| r == (Item::Challenge, Some(car))))
            };
            let found = walk(&self.content).find(|&(_, id, rule)| gives(id, rule));
            if let Some((n, ..)) = found {
                self.goals_done.0[n] |= 1 << slot;
            }
        }
    }
}

/// Stages of the gameflow that belong to the chain, with the original's numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Challenge = 2,
    Competition = 3,
    Round = 4,
    Item = 0x15,
    Counts = 0x17,
}

/// What the gameflow does after a pass of the [`Chain`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing in this pass of the main loop; go on in the next one.
    Wait,
    /// Module 0x3b REWARDS shows this item, or two to choose from. After its DONE go on with [`Chain::step`] in the next
    /// pass.
    Show(Option<Reward>, Option<Reward>),
    /// The round is counted: module 0x45 COMPETITION STATUS.
    Status,
    /// Stage 5: a challenge goes to RACE_END, a cup is unloaded and goes to the competition page; both save.
    End,
}

/// The rewards after a challenge, a round or a cup (0x8d9790..0x8d97c0, stages 2, 3, 4, 0x15, 0x17 of 0x49a8e0): shows
/// what is new item by item, then gives all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chain {
    stage: Stage,
    /// 8d97b4: where REWARDS returns to.
    back: Stage,
    /// 8d97c0, 8d97ac, 8d9790: the numbers for the first goals.
    numbers: [i32; 3],
    /// 8d9798: which goal type of a challenge.
    first: usize,
    /// 8d97b0: which goal type of the counts.
    second: usize,
    /// 8d979c.
    goal: Option<GoalId>,
    /// 8d97a4: number in the goal's objective.
    item: Option<usize>,
    /// 8d97bc.
    block: usize,
}

impl Chain {
    fn new(stage: Stage, numbers: [i32; 3]) -> Self {
        Self {
            stage,
            back: stage,
            numbers,
            first: 0,
            second: 0,
            goal: None,
            item: None,
            block: 0,
        }
    }

    /// 0x49c240: after a challenge, once its result is stored. `level` is that of the race.
    pub fn challenge(won: bool, level: i32) -> Self {
        Self::new(Stage::Challenge, [-1, if won { 1 } else { 6 }, level])
    }

    /// 0x49c2b0: after the last round, once the final place is stored.
    pub fn competition(career: &Career) -> Self {
        let (cup, place) = career.cup().map_or((0, 6), |c| (c.cup, c.place(0)));
        Self::new(Stage::Competition, [cup, place, 0])
    }

    /// 0x49c2f0: after FINISHING POSITIONS. The chain counts the round at its end.
    pub fn round(career: &Career) -> Self {
        let (cup, place) = career.cup().map_or((0, 6), |c| (c.cup, c.place_in_round(0)));
        Self::new(Stage::Round, [cup, place, 0])
    }

    /// 0x49c2a0: which of two alternatives was chosen on REWARDS, 0 or 1.
    pub fn choose(&mut self, block: usize) {
        self.block = block;
    }

    /// The goals that the present stage looks for. Counted anew in each pass, so an item just given counts.
    fn wanted(&self, career: &Career, current: &Current) -> Option<Goal> {
        let [a, place, level] = self.numbers;
        let count = |item| career.current.map_or(0, |slot| career.unlocks.count(slot, item) as i32);
        match (self.stage, self.first, self.second) {
            (Stage::Challenge, 0, _) => Some(Goal::ChallengePosition(a, place, level)),
            (Stage::Challenge, 1, _) => Some(Goal::ChallengeCount(career.challenges_won(1))),
            (Stage::Challenge, 2, _) => {
                let theme = career.content.cars[current.car].theme;
                let (all, won) = career.theme_progress(theme);
                Some(Goal::ChallengeTheme(theme, all, won))
            }
            (Stage::Competition, ..) => Some(Goal::CompetitionPosition(a, place)),
            (Stage::Round, ..) => Some(Goal::RoundPosition(a, place)),
            (Stage::Counts, _, 0) => Some(Goal::TokenCount(count(Item::Token))),
            (Stage::Counts, _, 1) => Some(Goal::CupAndTokenCount(count(Item::Cup), count(Item::Token))),
            (Stage::Counts, _, 2) => Some(Goal::ShieldCount(count(Item::Shield))),
            _ => None,
        }
    }

    /// One pass of the main loop.
    pub fn step(&mut self, career: &mut Career, current: &Current) -> Step {
        if self.stage == Stage::Item {
            return self.show(career, current);
        }
        if self.stage == Stage::Counts {
            self.back = Stage::Counts;
        }
        let wanted = self.wanted(career, current);
        let next = |goal| wanted.and_then(|wanted| next_goal(career, goal, wanted));
        if self.goal.is_none() {
            self.goal = next(None);
        }
        if let Some(goal) = self.goal {
            self.item = next_item(&career.content, goal, self.item, 0);
            if self.item.is_none() {
                self.goal = next(self.goal);
                self.item = self.goal.and_then(|goal| next_item(&career.content, goal, None, 0));
            }
        }
        if self.goal.is_some() && self.item.is_some() {
            self.stage = Stage::Item;
            return Step::Wait;
        }
        // All are shown: give them. A goal without rewards ends the stage early, and nothing is given.
        let cut = self.goal.is_some();
        if let Some(wanted) = wanted.filter(|_| !cut) {
            grant(career, current, wanted, self.block);
        }
        match self.stage {
            Stage::Challenge => {
                if cut || self.first == 2 {
                    self.stage = Stage::Counts;
                }
                self.first += usize::from(!cut);
            }
            Stage::Competition => self.stage = Stage::Counts,
            Stage::Round => {
                career.count_cup_round();
                return Step::Status;
            }
            Stage::Counts => {
                if cut || self.second == 2 {
                    return Step::End;
                }
                self.second += 1;
            }
            Stage::Item => {}
        }
        Step::Wait
    }

    /// Stage 0x15: an item that the profile has is not shown, nor the liveries of a car with only one.
    fn show(&mut self, career: &Career, current: &Current) -> Step {
        self.stage = self.back;
        let (Some(goal), Some(slot)) = (self.goal, career.current) else {
            return Step::Wait;
        };
        let content = &career.content;
        let objective = &content.objectives[goal.objective];
        let resolve = |item: Option<usize>| current.resolve(content, objective.rewards[item?]);
        let missing = |reward: &Reward| !career.unlocks.has(slot, reward.kind, reward.index);
        let first = resolve(self.item);
        let mut shown = first.filter(missing);
        let mut last = first;
        let mut other = None;
        if objective.goals[goal.goal].blocks.len() == 2 {
            last = resolve(next_item(content, goal, self.item, 1));
            other = last.filter(missing);
        }
        // With alternatives this looks at the second one, but drops the first one.
        if last.is_some_and(|l| l.kind == Item::Liveries && content.cars[l.index].liveries.len() == 1) {
            shown = None;
        }
        if shown.is_none() && other.is_none() {
            Step::Wait
        } else {
            Step::Show(shown, other)
        }
    }
}
