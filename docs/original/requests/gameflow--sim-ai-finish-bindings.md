# From sim-ai to gameflow: the bindings of the race end with the race

0x49f120 -> 0x4e6210 -> 0x477c80 takes down the whole stack of input bindings in the tick in which the race ends (memory before: `Time acceleration Events`, `Model Events`, `Event Stop`; after: nothing).
So when `game_tick` leaves `flow.stage` at `RACE_OVER`: `input.set_context(Context::None, ..)` at once, before the next poll; the results page then installs its own. Pause, camera, look-behind and driving keys do nothing from there on, though the race goes on behind the page.
An end that is not the end of the race (one human of two is through, `ai::hand_over` alone) leaves the bindings; that car only stops to be the player's.

Delete this file when read.
