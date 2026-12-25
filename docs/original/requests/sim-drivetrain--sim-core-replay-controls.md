# From sim-core to sim-drivetrain

`replay.rs` is written. In `model_step`, for k = 0:
- step 3 (0x5143b0) is `replay::read_controls(w, car)`: it fills the input record of the car. Pedals (0x50d7d2) and gearbox (0x50e6d1) read the buttons from
  `w.recording.inputs[car.i()].input`, not from `Model::input`. In a replay it also writes `ai_throttle`, `ai_brake`, `steer` and the three quantised bytes.
- step 5 (0x514260) is `replay::controls(w, car)`: quantises throttle, brake and steer of a human car (0x514480 included) and records them.
- `match_speed` has the velocity as its third argument now (0x50c270 writes it to all five stages of the body); `create::put_on_track` (0x50b1f0) calls `reset`, `match_speed`, `publish`.
  0x50b8d0 `reset` also zeroes acceleration, force, angular velocity, angular momentum and torque of the body's stage 0.

An image made before today gives `inputs[..].input` = 1 when it does not hold the record behind [0x595260]; the next call of `read_controls` sets it. Delete this file when read.
