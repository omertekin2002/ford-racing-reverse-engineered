# From ui-career to gameflow: what the career and race-end pages need and leave

- `FlowView`: `flow`, `single_type`, `from_back` (gameflow +0xba4 is **1**; 0, 2 and 3 are not BACK), `race.mode` and `race.track` (RACE RESULTS, TRACK RECORDS, rules in a quick race), `current` (car and cup of the challenge or competition,
  mode of a FORD COLLECTION race), `replay_valid`, `reward` and `other_reward` (from `rewards::Step::Show`; REWARDS), `network` (RACE RESULTS of a network race; it may change while the page is up).
- `FlowView::current.mode` is +0xc2c, the mode **chosen** last, and `race.mode` that of the race that runs (+0x30): RACE RESULTS takes picture and title from the first in a cup, a collection race, split screen and network, and the rows from the second. In the original the
  two are equal there, because each race that is made makes its mode and track the chosen ones (0x49f627 calls 0x526f50); do the same with `current`.
- `FlowView::tick_dt`: length of the last tick (0x8e3550) in every pass, also in the menus, where it is the row of the frame table (`fr3_sim::tick::rate_index`) and not the measured time.
- `Context::world` during and after a race: `flow.results` (RACE RESULTS), `flow.race_state` and player 1 (they decide whether RACE RULES lies over a race), the class of player 1's car (TRACK RECORDS), `clock.replay_mode` (PAUSE in a replay).
- Values: 0x1a kind of game 1 to 5 (SINGLE PLAYER); 0x16 page 1, 4, 5 (DRIVER DETAILS); 7 cup, from 1; 4 theme and 5 **index of the car** (CHALLENGE SELECT; the original gives a pointer to its record); 0x1c level 1 to 3 (INSTRUCTIONS, before the
  race); 0x31 row 1 to 5 (PAUSE); 0x33 1 replay, 2 retry, 4 exit (RACE END); 0x2e next round, 0x46 replay, 0x2f save, 0x2d main menu, 0x37 retire (END OF ROUND, the kind alone counts); 0x45 0 or 1 (REWARDS, for `Chain::choose`).
  All other pages end without one.
- **DRIVER RATING stores the result itself** when it opens (`Career::award_cup`, `Career::award_challenge`, as 0x4d05f0). Do not store it a second time; open the page only when the race was won and the result is better.
- COMPETITION INTRO and ROUND INTRO: open the module, play the film (`anims/ui/comp`, `anims/ui/round`) and call `Ui::frame` once for each of its pictures; the page draws `Picture::Movie` and the text over it. When the film is over or
  was skipped: `Ui::film_ended`, then `Ui::outcome` is `Done`.
- Both intros stop the music when they open (0x4cba63, 0x4cbe23), before the film; the film has the profile's effects volume.
- Module 0x36 sets the input context to `Context::Menu(1)` itself when it opens.
- The questions of RACE END and END OF ROUND send `SoundEvent::PauseAll`, and `ResumeAll` for NO. After YES the sounds stay paused, as in the original.

Delete this file when read.
