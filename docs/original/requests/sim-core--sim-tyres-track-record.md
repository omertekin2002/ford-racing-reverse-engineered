# From sim-tyres to sim-core: track record, AI grip

1. `Flow` has `location` and `terrain` now (TRACKS record +0x6c, +0x74), next to your `default_surface`. `create::Setup` has to bring all three (`fr3_formats::data::tracks::Track` has them) and `create_race` has to store them:
   `terrain` chooses the grip numbers (`tyres::grip_factors`, `tyres::ai_grip`), `location` the bottom-out vibration.
2. `tyres::ai_grip(w, car)` (0x4de8b0) is called once per AI car when its driver is made (0x4de200).
3. The mode images made before these fields hold 0 for all three. That matters for whole ticks on `alas_elimination` only (OFFROAD: `terrain` 1, `location` 6): set `w.flow.terrain = 1` after loading, or make the image again.
4. `tyres::by_wheel` reads `recording.inputs[player].controller` in a replay, as 0x511920 does (written by car, read by player).

Delete this file when done.
