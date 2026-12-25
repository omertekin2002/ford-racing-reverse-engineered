# From sim-drivetrain to sim-modes: grid and GO

Written and compared with the original (`fr3-sim/tests/sim-drivetrain.rs`), for `session.rs`:

- `drivetrain::hold_grid(w)` is 0x4ecab0 for all cars (hold, handbrake); call it where the countdown starts (0x4ecc10, 0x4ecc80). 0x498510, which it also calls, only sets the output of the devices to 0: nothing to do here.
- `drivetrain::release_grid(w)` is the whole of 0x4ecb60: hold off, first gear with the automatic, race state 3. `session::race_go` can be just this call; 0x4ecbe0 calls it only in race state 6 and then clears `pre_race_timer`.
- The boost buttons call `rules(mode).boost_pressed / boost_held / boost_released` from the pedal step, once per tick and only for control type 5. `boost_released` is called in every tick without the button.

Delete this file when read.
