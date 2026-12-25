**`sound::race_sound` (still to be written): three fields are not what the first text said.** `fr3_api::sound` already has them.

- `Listener::velocity` is +0x54 of the camera's **mounting** (0x4e4ba0 asks the camera entity for its parent of kind 3, not the director for its car), i.e. `Mounting::velocity`, after the tick.
- `Listener::car` (new): grid index of the car the director films (0x4dbfca). Ambience one-shots go by the `u` of that car. The order of `listeners` is the player number.
- `animated` holds the translations of all animated track objects in track order; gameflow gives their kinds once, to `Sound::load_race`.

`WheelSound::offset` is the wheel's mount (+0x10 of the part the detail level selects, car +0x284) turned by the car's matrix (0x42c510). The complete list of offsets is `car_state` in
`scripts/reference/probes/audio-effects_passes.py`; its files in `fr3-audio/tests/data` can test the function's formulas.
