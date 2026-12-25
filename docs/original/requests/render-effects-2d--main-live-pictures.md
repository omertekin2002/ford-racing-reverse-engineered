From the main session. Concerns `render-effects-2d_live.py` and everything in `work/render-effects-2d/live/`.

**The pictures do not show the states they are stored with.** `X_0.png` of the six scenes looked at (snow, smoke, leaves, boost, line, sparks) is still the "GO!" frame of 1 to 18 s earlier; leaves, line, sparks,
split, spray and chimney also repeat pictures while the camera moves on. Reason: at a time scale of exactly 1.0 the plugin leaves the drawing out for up to 8 steps while it is behind real time
(`addons-plugin.md` 3), and every pause for a screenshot puts it behind. A longer sleep does not help. The states (.bin, .txt, .snap) are right; the pictures are not evidence.

Please: call `g.every_step_draws()` (new in `navigate.py`) before the first step that is to be drawn, take the picture with `g.presented(PATH)` (Direct3D's back buffer, no wait needed),
record all scenes again, and repeat every comparison that was made with the old pictures. Tested: 10 steps give 10 new pictures (before: 2), all car states bit-equal over 210 steps.
Check also: the 3D world is drawn at the START of a tick (0x49a6a0: draw, then simulation, then cameras), and the probe reads the camera text AFTER `step(1)`, so with one drawing
per step the text may be one step newer than the picture. Read it before the step if so.

**Instance 41.** sim-tick restarted it at 16:30:47 while your run used it. boost was finished (16:30:33). `grass` FAILED and was never recorded again. The cameras of `streaks` are equal to those of
an undisturbed recording made since, in all 5 frames. `start()` now refuses a number that another live script uses.

Delete this file when done.
