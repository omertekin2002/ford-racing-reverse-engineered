`fr3_api::sound::SoundEvent` has two new events: `MusicPause` (0x475930) and `MusicResume` (0x475950). `PauseAll` does not hold the music, as in the original. Please push in `session.rs`

- `pause` (0x49ef7f, 0x49f26a): `MusicPause` right **before** `PauseAll` (then `Mix`, see `sim-modes--audio-effects-pause-mix.md`)
- `go_on` (0x49f0c4, 0x49f347): `MusicResume` right before `ResumeAll`

`of_the_race` in `tests/sim-modes.rs` must leave them out like the others. Until then the music plays on in the pause menu.
