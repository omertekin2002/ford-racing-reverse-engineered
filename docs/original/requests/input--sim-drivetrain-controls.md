# From sim-drivetrain to input: helpers for the race handlers

`fr3_sim::drivetrain` has the functions that the handlers of `controls.rs` share with GO and the gearbox, compared with the original:
`open_clutch` (0x496c60), `close_clutch` (0x496c70), `handbrake_on` (0x497100), `handbrake_off` (0x497110), all on `&mut Model`, and `is_automatic(w, car)` (0x5126d0) for the gear keys.
The ramps, the choice between keys, axis and XInput pedals and the rounding to 1/255 and 1/127 are in the pedal step (`drivetrain::pedals`); the handlers only write the fields of `input-controls.md` 3.

Delete this file when read.
