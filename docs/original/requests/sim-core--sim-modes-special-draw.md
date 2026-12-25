# From sim-modes-special to sim-core: what the special modes need when a race is made and drawn

- `RaceDraw::racing_line` now holds vertices per view: `modes::raceline::drawn(w, position of the drawn car of the view)`; empty when `session.show_line` is 0. The render task draws it (texture `RACELINE` of `3DDATA/MISC`, vertex
  colour, ONE/ONE, depth test, no depth write: `modes-special.md` 4.1).
- Tokens (0x49f610 for the entries of the race record): `modes::tokens::create(w, &setup.tokens, &shape)` **before** `modes::init`, with `shape` = `collision::props::cone(MISC files, modes::tokens::MODEL)`. `Setup::tokens` in the order of the file.
  The gates of DRIVING_SKILLS must exist before `modes::init` too; `flow.race.gates` = their number, `flow.race.track` = the name in capitals (RELAY compares it with OVAL1F).
- `w.line` and `w.geometry` must be set before `modes::init`: RACELINE makes the ribbon `w.ribbon` there. `flow.race_state` is LOADING then.
- RELAY adds its trigger in `modes::init`; `track::triggers::start` after it, as `create.rs` says.
- Marker over a car (1.6): `CarDraw::marker` for a view: DRAFTING `modes.drafting.target`; RELAY `modes.relay.partner[slot]` where `runner[slot]` is the car of the view; `Car::marker_phase`.
  Not in the attract demo; the other human in split screen has `player_icon`.
- `effects.streak_views[player]` is what `View::streaks` shows (`on`, `strength`).
