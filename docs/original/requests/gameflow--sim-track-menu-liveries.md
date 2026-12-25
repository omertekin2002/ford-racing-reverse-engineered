# From sim-track to gameflow: the livery of the ghost

The ghost of TIMEATTACK wears the letter that the car pages remember (gameflow +0xc08, one per player), not the livery of the player's car (`track-progress.md` 8). Gameflow keeps `[i32; 2]`,
`[10, 0]` at program start; whenever a car page gives a car the focus (0x4aa977) or C changes its livery (0x4ab307) the letter of that car goes into the player's place, also when the page is left without a choice.
Nothing resets it. It goes into `w.flow.menu_liveries` when a race is made. Delete this file when done.
