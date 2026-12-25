//! Shuffle Competition: cups, rounds, points (`progression.md` 3). Task: career-progression.

/// Cup in progress (0x8f9c20 + slot * 0xac).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CupProgress {
    /// +00.
    pub active: bool,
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
    /// Entrants by points, best first, with their points: 10, 6, 4, 2, 1, 0; ties go to the lower entrant (0x527630).
    pub fn standings(&self) -> [(usize, i32); 6] {
        const POINTS: [i32; 7] = [0, 10, 6, 4, 2, 1, 0]; // 0x5952a4
        let mut s = std::array::from_fn(|e| {
            (
                e,
                self.places[e]
                    .iter()
                    .map(|&p| POINTS[p.clamp(0, 6) as usize])
                    .sum::<i32>(),
            )
        });
        s.sort_by_key(|&(_, p)| std::cmp::Reverse(p));
        s
    }
}
