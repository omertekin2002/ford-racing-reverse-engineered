# From sim-track to sim-core: the livery of the ghost

`Flow` has the new field `menu_liveries: [i32; 2]` (gameflow +0xc08): the letters that the car pages remember. The ghost of TIMEATTACK wears that letter, not the livery of the car (`track-progress.md` 8; they differ in three
challenges). `create_race` begins with `Flow::zero()`, so please add to `Setup`

    /// Livery letters that the car pages remember, by player ([`crate::world::Flow`]).
    pub menu_liveries: [i32; 2],

and copy it into the flow. Until then `ghost::draw` gives livery 0, which is DEFAULT. Delete this file when done.
