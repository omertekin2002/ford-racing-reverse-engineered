# From sim-camera to gameflow: pictures between two ticks, free camera, camera setting

- `camera::between::Between`: `before_tick(&last_draw)` before each tick, `place(&mut draw, f, wait)` on a copy of the newest `RaceDraw` for every picture (f, wait: `addons-plugin.md` 3, 82 / 165 units of 0.1 ms). Only while the race runs
  with time scale 1; `clear()` for a new race. The picture with f = 1 is the newest tick itself.
- `camera::free::FreeCamera`: `update(&Input)` once per pass of the input (after the tick's keys were read), `place(&mut draw.views[..])` for each view **after** `Between::place`. `Outcome::freeze`: `session::set_time_scale(w, 0.0 or 1.0)`.
  `hud_hidden` (F9) hides the HUD also without the camera. While `on` the pointer is hidden and held in the middle; the mouse goes to it alone.
- After a race `world.settings[p].camera` goes back into the profile (0x4a1f70 does it at each change of view, without marking the profile as changed).
Delete this file when done.
