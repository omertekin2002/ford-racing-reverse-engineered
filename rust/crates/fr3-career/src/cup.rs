//! Shuffle Competition: choosing a cup, its rounds, points and standings (`progression.md` 3). Each profile has one cup in
//! progress. Cups are numbered 1..=14, entrants 0 (the player) to 5 (the rivals in the order of COMP.DAT).

use crate::Career;
use crate::content::{Content, Cup};
use crate::race_setup::Race;
use crate::rewards::{Goal, next_goal, rewards_of};
use crate::unlock::Item;

/// Points for the places 1..=6 (0x5952a8).
pub const POINTS: [i32; 6] = [10, 6, 4, 2, 1, 0];

/// 0x527440: points for a place; 0 for no place.
pub fn points_for(place: i32) -> i32 {
    POINTS.get((place - 1) as usize).copied().unwrap_or(0)
}

/// Cup in progress (0x8f9c20 + slot * 0xac).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CupProgress {
    /// +00. Not 0: a cup was chosen. Stays set after the last round.
    pub active: i32,
    /// +04. Car index, -1 none.
    pub car: i32,
    /// +08. 1..=14.
    pub cup: i32,
    /// +0c. Rounds raced.
    pub rounds_raced: i32,
    /// +10.
    pub livery: i32,
    /// +1c. Place 1..=6 by entrant (0 = player) and round, 0 none.
    pub places: [[i32; 6]; 6],
}

impl CupProgress {
    /// The cup's record; `None` while no cup was chosen, and for numbers out of a damaged save file, with which the original crashes.
    pub fn record<'a>(&self, content: &'a Content) -> Option<&'a Cup> {
        let index = usize::try_from(self.cup - 1).ok()?;
        let sound = self.rounds_raced >= 0 && usize::try_from(self.car).is_ok_and(|car| car < content.cars.len());
        content.cups.get(index).filter(|_| self.active != 0 && sound)
    }

    /// 0x527450: points of an entrant in the rounds raced.
    pub fn points(&self, entrant: usize) -> i32 {
        let rounds = self.rounds_raced.clamp(0, 6) as usize;
        let rounds = if self.active != 0 { rounds } else { 0 };
        self.places[entrant][..rounds].iter().map(|&p| points_for(p)).sum()
    }

    /// 0x527630: entrants with their points, best first. **A tie goes to the lower entrant**, so to the player.
    pub fn standings(&self) -> [(usize, i32); 6] {
        let mut table = std::array::from_fn(|e| (e, self.points(e)));
        table.sort_by_key(|&(_, points)| std::cmp::Reverse(points));
        table
    }

    /// 0x5276d0: place 1..=6 of an entrant in the standings.
    pub fn place(&self, entrant: usize) -> i32 {
        let at = self.standings().iter().position(|&(e, _)| e == entrant);
        at.map_or(-1, |i| i as i32 + 1)
    }

    /// 0x527970: car index of an entrant; the tables of a cup name the cars, never drivers.
    pub fn entrant_car(&self, content: &Content, entrant: usize) -> Option<usize> {
        match entrant {
            0 => usize::try_from(self.car).ok().filter(|&car| car < content.cars.len()),
            _ => self.record(content)?.rivals.get(entrant - 1).copied(),
        }
    }

    /// 0x5273e0: the place of an entrant in the round after the last one counted: the one just raced, between
    /// [`Career::record_cup_round`] and the end of the round's rewards.
    pub fn place_in_round(&self, entrant: usize) -> i32 {
        self.places[entrant][self.rounds_raced.clamp(0, 5) as usize]
    }

    /// 0x4cb5c0: FINISHING POSITIONS: the entrants by their place in the round just raced, with its points.
    pub fn round_table(&self) -> [(usize, i32); 6] {
        let mut table = std::array::from_fn(|i| (0, points_for(i as i32 + 1)));
        for entrant in 0..6 {
            if let Some(row) = table.get_mut((self.place_in_round(entrant) - 1) as usize) {
                row.0 = entrant;
            }
        }
        table
    }
}

/// A car at the end of a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finisher {
    /// Entrant 0..=5: `cup_entrant` of the race's list.
    pub entrant: usize,
    /// Whether a player drives it.
    pub human: bool,
    /// Race position 1..=6 (car +1d8).
    pub position: i32,
}

/// The state that the competition page shows for a cup (0x4af860).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not unlocked.
    Locked,
    /// At least one round raced and rounds left.
    InProgress,
    /// Best final place 1..=6, 0 never finished.
    Result(i32),
}

impl Status {
    /// Its text id.
    pub fn text(self) -> i32 {
        match self {
            Self::Locked => 0x1d3,
            Self::InProgress => 0x583,
            Self::Result(0) => 0x495,
            Self::Result(place) => 0x48e + place, // 0x4aef80
        }
    }
}

impl Career {
    /// The record of the cup in progress, whether or not one was chosen.
    pub fn cup(&self) -> Option<&CupProgress> {
        self.current.map(|slot| &self.cups[slot])
    }

    fn cup_mut(&mut self) -> Option<&mut CupProgress> {
        self.current.map(|slot| &mut self.cups[slot])
    }

    /// 0x5272d0, 0x527310: a cup was chosen and not all of its rounds are raced.
    pub fn cup_rounds_left(&self) -> bool {
        let Some(cup) = self.cup() else { return false };
        cup.record(&self.content)
            .is_some_and(|record| cup.rounds_raced < record.rounds.len() as i32)
    }

    /// 0x4af3a0: the cup that would be lost by choosing `cup`: another one with a round raced and rounds left. The page
    /// asks first (text 0x512 with its title). A locked cup cannot be chosen, so nothing is lost by it.
    pub fn cup_lost_by(&self, cup: i32) -> Option<i32> {
        if self.cup_status(cup) == Status::Locked {
            return None;
        }
        let now = self.cup().filter(|_| self.cup_rounds_left())?;
        (now.cup != cup && now.rounds_raced != 0).then_some(now.cup)
    }

    /// 0x4af860.
    pub fn cup_status(&self, cup: i32) -> Status {
        let slot = self.current.unwrap_or(0);
        if !self.unlocks.has(slot, Item::Competition, cup as usize) {
            return Status::Locked;
        }
        match self.cup().filter(|_| self.cup_rounds_left()) {
            Some(now) if now.cup == cup && now.rounds_raced != 0 => Status::InProgress,
            _ => Status::Result(self.cup_result(cup)),
        }
    }

    /// 0x527700: the profile's cup begins at round 1 with the recommended car; an older one is lost.
    fn start_cup(&mut self, cup: i32) {
        let car = self.content.cups[cup as usize - 1].car;
        let livery = i32::from(self.content.cars[car].first_livery());
        if let Some(now) = self.cup_mut() {
            *now = CupProgress {
                active: 1,
                car: car as i32,
                cup,
                livery,
                ..CupProgress::default()
            };
        }
    }

    /// 0x49d0b0: a cup is chosen. The one in progress goes on; another one starts at once. Gives its next round, as
    /// [`Career::cup_round`] does.
    pub fn choose_cup(&mut self, cup: i32) -> Option<Race> {
        if !self.cup_rounds_left() || self.cup()?.cup != cup {
            self.start_cup(cup);
        }
        self.cup_round()
    }

    /// 0x49cd70 for module 5: the car for the whole cup. The round's race changes its player too ([`Race::add_player`]).
    pub fn choose_cup_car(&mut self, car: usize, livery: u8) {
        if let Some(now) = self.cup_mut() {
            (now.car, now.livery) = (car as i32, i32::from(livery));
        }
    }

    /// 0x527770: the next round of the cup. **The profile's level becomes that of the cup.** `None` without a round left.
    pub fn cup_round(&mut self) -> Option<Race> {
        let now = self.cup().filter(|_| self.cup_rounds_left())?;
        let (cup, round) = (now.cup as usize - 1, now.rounds_raced as usize);
        let race = Race::cup_round(&self.content, cup, round, now.car as usize, now.livery as u8);
        self.profile_mut()?.level = race.level;
        Some(race)
    }

    /// 0x49d160 with value 0x37: RETIRE FROM COMPETITION. The same cup begins again; the save file must be written.
    pub fn retire_cup(&mut self) -> Option<Race> {
        let cup = self.cup()?.record(&self.content).map(|_| self.cup())??.cup;
        self.changed = true;
        self.start_cup(cup);
        self.cup_round()
    }

    /// 0x5274d0: RACE_RESULTS of a round is closed: the places are stored. If the player did not finish (results +4,
    /// only after END RACE), he is put behind the others, and **the cars' positions change too**.
    pub fn record_cup_round(&mut self, cars: &mut [Finisher], finished: bool) {
        if !finished {
            cars.sort_by_key(|c| (c.human, c.position)); // 0x4f9ac0, a stable sort
            for (i, car) in cars.iter_mut().enumerate() {
                car.position = i as i32 + 1;
            }
        }
        let Some(now) = self.cup_mut() else { return };
        let round = now.rounds_raced.clamp(0, 5) as usize;
        for car in cars {
            now.places[car.entrant][round] = car.position;
        }
    }

    /// 0x5274b0: the round just recorded counts. The reward chain of the round does it at its end.
    pub(crate) fn count_cup_round(&mut self) {
        if let Some(now) = self.cup_mut() {
            now.rounds_raced += 1;
        }
    }

    /// 0x4a2700: best final place of a cup, 0 none.
    pub fn cup_result(&self, cup: i32) -> i32 {
        self.profile().map_or(0, |p| p.cup_results[cup as usize])
    }

    /// 0x4a28d0 for a cup: place 1 to 3 and better than the stored one: DRIVER_RATING comes, which then stores the
    /// result; otherwise [`Career::store_cup_result`] is called at once.
    pub fn cup_is_better(&self) -> bool {
        let Some(now) = self.cup() else { return false };
        let (place, old) = (now.place(0), self.cup_result(now.cup));
        place < 4 && (place < old || old == 0)
    }

    /// 0x527340, 0x4a26d0: keeps the final place if it is the best so far. Places 4 to 6 are kept too, but count nothing.
    pub fn store_cup_result(&mut self) {
        let Some(now) = self.cup() else { return };
        let (cup, place) = (now.cup, now.place(0));
        self.keep_cup_result(cup, place);
        if (1..4).contains(&place) {
            self.update_rating();
        }
    }

    /// 0x4a26d0: the lower place stays.
    pub(crate) fn keep_cup_result(&mut self, cup: i32, place: i32) {
        if let Some(p) = self.profile_mut() {
            let old = &mut p.cup_results[cup as usize];
            if *old == 0 || *old > place {
                *old = place;
            }
        }
    }

    /// 0x4aea10: what the details page writes after REWARDS: what a win still gives, one item a line; COLLECTED if there
    /// is nothing left; empty when the goal has already given everything since the program start.
    pub fn cup_rewards_text(&self, cup: i32) -> String {
        const LIVERY_PACK: i32 = 0x497;
        let (content, slot) = (&self.content, self.current.unwrap_or(0));
        let Some(goal) = next_goal(self, None, Goal::CompetitionPosition(cup, 1)) else {
            return String::new();
        };
        let has = |kind, index| self.unlocks.has(slot, kind, index);
        let name = |text| content.texts.get(text);
        let line = |(kind, index): (Item, Option<usize>)| match (kind, index) {
            (Item::Car, Some(i)) if !has(kind, i) => {
                let car = &content.cars[i];
                let short = name(car.short_text);
                Some(if !has(Item::Liveries, i) && car.liveries.len() > 1 {
                    format!("{short} + {}", name(LIVERY_PACK))
                } else {
                    short.to_owned()
                })
            }
            // The liveries of a car that is still missing are named with it.
            (Item::Liveries, Some(i)) if !has(kind, i) && has(Item::Car, i) => {
                Some(format!("{} {}", name(content.cars[i].text), name(LIVERY_PACK)))
            }
            (Item::Cup, _) if !has(kind, cup as usize) => Some(name(0x4aa).to_owned()),
            _ => None,
        };
        let mut text = String::new();
        let mut rewards = rewards_of(content, goal, 0).peekable();
        while let Some(reward) = rewards.next() {
            if let Some(line) = line(reward) {
                text += &line;
                // Also when no later reward writes a line.
                if rewards.peek().is_some() {
                    text.push('\n');
                }
            }
        }
        if text.is_empty() {
            text = name(0x1d2).to_owned();
        }
        text
    }
}
