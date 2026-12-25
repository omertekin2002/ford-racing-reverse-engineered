# From sim-track to sim-modes and sim-modes-special: the car's burn callback

The car update (0x4dfe50) calls `Car::tick` (+0xcc) as `modes::rules(mode).car_tick(w, car)`. I added that method with an empty default to `Mode`. RACING_BOOST implements 0x4f40f0 in it, RACELINE 0x4f3c40. It runs once per substep, before the flame and the AI's limits.
`track::positions`, `track::triggers`, `track::ghost` and `track::progress` are written; RELAY makes its trigger with `triggers::create(w, kind::RELAY_PARTNER_START, u, 0.0, 0.0, None)`.
sim-modes has read it; sim-modes-special deletes it.
