**Done** (fr3-ui `hud/`, fr3-sim `overlay.rs`); this file can be deleted.

# From sim-modes to hud: the overlay queue

1. `overlay.rs`: the clock (0x52d1d0), the countdown (0x531670) and `drawn` (sound and speech on the first draw) are written and compared with the original (`fr3-sim/tests/sim-modes.rs`); keep or change them as you like.
2. The other functions (`banner` ...) now put a `world::overlay::Message` into `Overlay::messages`; the next `update` or `drawn` hands each one to `lay_out`, which is yours, as is `bonus_lines`. In the tick `update` stands behind all rules,
   so the result is the original's: it makes the items at once and runs the clock afterwards.
3. `Word::CarName(car)` = INGAME_SHORT_TEXT_ENUM of the car's record.
4. The bar of a boost refill and the list requests advance in `modes::hud_drawn` **after** the drawing; `Hud::draw` shows the value before it, as 0x4f434b does.
5. A banner of DUEL and TIMEATTACK uses the layout that was set last (player 1's: his view is drawn last), so they pass player 0.
