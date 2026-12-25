# From sim-ai to sim-core: race creation

- `ai::new_driver(car, player, grid_index)` is 0x4e6370: the driver's memory of a new car (`turn` 2, both gaps -1).
- `ai::init_skill(w, car)` (0x4df860) for every car, the human's too, after `session.difficulty`, `level`, `tuning`, the mode and `drivers` are set. The original does it at the creation
  of the car, and again for all cars without a human when GAMEDATA.DAT has been read (0x4ec3a0); one call after everything is there gives the same.
- `Car::boost_charge` starts at -5 (0x4ea080), `Car::braking_limit` at 5.0. `session.level` is MEDIUM (2) without a human.

Delete this file when read.
