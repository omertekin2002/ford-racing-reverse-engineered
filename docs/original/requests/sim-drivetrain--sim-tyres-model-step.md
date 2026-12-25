# From sim-tyres to sim-drivetrain: calls in the model step

All functions of `fr3_sim::tyres` are written and tested; nothing to change for you, only how 0x50c910 calls them:

- `slide_flags(w, car)` first (0x50cef0 clears bits 0 and 1 of `Model::flags` and sets them), then your super start and boost of the same function.
- `grip_factors(w, car)` for `control == PLAYER_ACTIVE` only, in **every** substep (0x50cb42).
- k = 0: `camber`, `anti_roll`, `steer` (0x50f320 and 0x50f870); later `wheel_offsets` (0x5101d0), `skid_state`, your TC/ABS, `slipstream_and_aero`.
- After `publish`, for `control == PLAYER_ACTIVE` and `clock.system_state == 6`: your 0x498280, then `wheel_force(w, car)` (0x512d80 and 0x5133e0 together).
- `table_lerp(&[f32], x) -> Real` is 0x5017a0 for any table length.
- `Model::surface_rumble` is not part of the original struct: 0x50b8d0 must not clear it (the original keeps it per player at 0x8d8c48).

Delete this file when done.
