# From sim-modes to gameflow: pause, end and lengths of frames

- Before `session::resume` or `request_end` set `w.clock.frame_dt` = measured length of the last frame (0x5879f4): it is the tick length until the next tick sets its own (0x4f8f4f).
- `session::pause` now leaves `flow.stage` at 0x18, as the original does, `resume` at 0xf. So 0x18 with `session.paused == 0` is the end of the attract demo, with `paused != 0` the pause menu.
  The page itself (0x35 for player 1, 0x36 for player 2) and the page behind OPTIONS are yours.
- RESTART: `session::write_results`, then make the race again without another tick: the rules are gone from that moment (0x4f04c0). RETRY does not call it.
- Lost focus: in race state 3 the pause for player 1; else `session::set_time_scale(w, 0.0)`, and 1.0 when it returns.
- `modes::hud_drawn(w, dt)`: dt is the time of all ticks since the last picture, so 0 for a picture without a new tick. Not while the pause menu is open: its render set has no HUD.

Delete this file when read.
