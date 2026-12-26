# Race flow: program state machine, frame timing, race start / pause / end, fades, demo, RNG

Sources: machine code of `game/fr3.exe` (addresses below), the live game with FR3AddOns.asi, emulation. Probes:
`scripts/reference/probes/race-flow_timeline.py` (state log of the live game), `race-flow_timing.py`, `race-flow_countdown.py` (vectors),
`race-flow_fpcw.py`, `race-flow_replay.py` (pause in the countdown, replay against race, retry), `race-flow_restart.py`. Unproven statements are marked UNVERIFIED. Rules of each mode: modes-standard.md; launch and grid hold of the car:
car-drivetrain.md; menus and their widgets: ui-engine.md; plugin: addons-plugin.md.

**x87 state.** `main` (0x491280) sets 53-bit precision (0x40a140) and **round toward zero** (0x40a120: `_control87(0xc00,0xc00)`). The control word of the
running game is 0x1e7f in every sample (300 of 300, during a demo race). Every float32 store therefore truncates. Emulate with `Emu(fpcw=0x1e7f)`.

## 1. Program start (0x491280)

1. registry settings `HKLM\Software\Empire Interactive\Ford Racing 3` (0x490e60), command line (dev options), window, sound.
2. RNG seeds (section 11).
3. Splash `graphics\boot\graphics`, picture `pclegleu`: 0x51c990 fades it in, alpha = trunc(t * 4 * 255) for t < 0.25 s, then 255; 0x51cae0(0.0, 5.0)
   holds it until 5.0 s have passed or a key is pressed (polls every 20 ms).
4. Movies `anims\european\empire25`, `razor25`, `intro25` (.wmv), each skippable (0x42ffb0). (Stubbed in the harness.)
5. 0x51c760 loads fonts, databases, menus behind the loading screen; gameflow object created (0x49faa0): zeroed, stage 1, race state 4,
   quick-race counter 1.
6. main loop 0x49a530.

**Beside the game** (WinMain 0x408ec0, window 0x409250, messages 0x409170 with the table 0x5a9730; port: `fr3-play/src/copy.rs`, `window.rs`): before all else the mutex `RAZORWORKS-FR3`; a second copy
shows a box without title, exclamation mark, `FR3 is already running.` in the language of the registry (table 0x583cac), and ends. Title and class of the window: `FR3`; its icon is resource 0x7f00,
which does not exist (none); the file has icon 101. WM_CLOSE (Alt+F4) only sets 0x5878e0 (0x4096c0), which nothing reads but the loop that waits for a lost Direct3D device (0x413280): in normal play it does
**nothing**. WM_SYSCOMMAND with SC_SCREENSAVE or SC_MONITORPOWER is swallowed (0x409700): the screen stays on. The plugin answers WM_SETCURSOR only (P:ca80). All of this but the box
was seen live (`gameflow_window.py`), and the port built for Windows gave the same answers under Wine, with its own box.

## 2. Gameflow object: `[0x5917b4]`, 0xca0 bytes

| off | meaning |
|---|---|
| +0x00 | current race record, 0x48 bytes (track name at +0, laps +0x10, humans +0x20, cars +0x28, mode +0x30, participants list +0x44) |
| +0x48 | pending race record, same layout; `0x49c510` moves it to +0 and zeroes it |
| +0x90 | the closed UI module's id, +0x94 value count, +0x98 values of 0x50 bytes each |
| +0x3b8 | per-race name list |
| +0xb90 | flow type: 1 quick race, 2 single player, 3 multiplayer (split screen), 4 "keep previous", 6 network |
| +0xb94 | flow type to restore when the options screen is left |
| +0xb98 | single-player type (valid while flow = 2): 1 competition, 2 challenge, 3 collection |
| +0xba0 | stage (section 3) |
| +0xba4 | how the last change was made: 1 back, 2 push, 3 replace |
| +0xba8 | current UI module |
| +0xbac | module history, 20 entries; +0xbfc its length |
| +0xc00 / +0xc04 | wanted / active render set: 2 race + menu over it, 3 network pause, 4 demo, 6 race + HUD, 7 boot, 8 menus only. Only the race clears the window (0x5257e0: nothing happens without a session, so in the pass in which RESTART or VIEW REPLAY has taken it down the menu comes once more over the last picture): with 8 a page is drawn over the picture before (seen when a page without a background is still open while the rewards begin: about ten pictures of DRIVER RATING over each other, `probes/menu_walk.py`) |
| +0xc10 | **race state**: 1 after the race, 2 loading (also the whole demo), 3 racing, 4 front end, 6 pre-race (intro + countdown). 5 exists in 0x4ec900 but nothing sets it |
| +0xc24 | selected cars, null until the first choice (set by 0x49c780: car page, challenge, cup round; not by a quick race), +0xc2c mode record, +0xc30 track record, +0xc34 competition |
| +0xc38 | quick-race counter (1..6) |
| +0xc44 | results record, 0x4c bytes, zeroed when the race ends, +0x48 = -1 |
| +0xc98 | bit 0 "save progress asked", bit 1 "a setting changed: autosave" |

Setting the stage: 0x49c190(stage, module, how). With `how` 2 or 3 and module != 0: if the module is already in the history, pop back to it;
otherwise push the current one (2) or not (3), then make it current. (`how` 2 with module 0 only changes the stage.) With `how` 1: pop the history (module 0x35/0x36: resume the race instead).

## 3. Stages (0x49a8e0, once per loop pass, before the race step)

| stage | does | next |
|---|---|---|
| 0, 0xf | nothing (0xf = the race runs) | |
| 1 | UI volume set 3, render set 8, flow 1 | 0x18, module 0x3e START |
| 0x18 | runs the current UI module (section 4) | |
| 0xe | quick race: clear both race records, load `DATA\ASCII\GAMEPLAY\QRACE_<c>.DAT` into the pending one, then c = c mod 6 + 1 (`(c+1)%7`, 0 -> 1) ; skip frame | 0xd |
| 0xd | clear render set, stop menu music, 0x49f590: add trigger, (modes 9, 10: load the mode's extra file), rate opponents, pending -> current, state 4 | 0xa |
| 0xa | open module 0x1a LOADING_RACE (draws the loading picture, section 13), release menu graphics, 0x49f610 create everything, close, physics prewarm 0x4f9eb0 (3 s of substeps), volume set 2, in-game music (from the next track), 0x49edd0 (section 6), render set 6, skip frame | 0xf |
| 0x14 | restart: destroy the session but keep track, cars and textures, `[0x5917d4]` = 1, render set 2, music stopped | 0xa: the same path, so **the loading picture is shown here too**, but only the session is rebuilt (0.15 to 0.25 s) |
| 0x19 | watch replay: replay request = 1 | 0x14 |
| 0x10 | race is over: render set 2. Replay mode 3 (playing) or request 2 (watched) -> module 0x38 (0x47 in a competition), else 0x3a. Then recording is ended (0x524450) or the replay marked as finished (0x524630); skip frame | 0x18 |
| 6 | back to the menus: quick race -> 0x13; competition -> 7, challenge -> 2, collection -> 3; split screen -> 0x1b; network -> lobby 0x20 or 0x13 | 0x18 |
| 2 | rewards of a **challenge** (reward types 2, 1, 3 in turn) | 0x15 per reward, at last 0x17 |
| 3 | rewards of a **competition** (type 4) | 0x15 per reward, at last 0x17 |
| 4 | rewards of a competition **round** (type 5); at last standings sorted, render set 2, sounds resume | 0x15 per reward, at last 0x18 module 0x45 |
| 0x17 | general unlocks (types 9, 6, 8 in turn) | 0x15 per reward, at last 5 |
| 0x15 | shows module 0x3b REWARDS for the reward found; nothing new to show -> straight back to the stage that asked (`[0x8d97b4]`) | 0x18 |
| 5 | end of the reward chain: challenge -> module 0x38 with the race still running; else (competition) unload and stage 6. Both autosave | |
| 0xb | next competition round: unload; rounds left -> set up the round, module 0x42 ROUND_INTRO, skip frame; none left (assert) -> module 7 | 0x18 |
| 7 | network, race abandoned: unload, close all UI screens | 6 |
| 0xc / 0x12 | network: wait, then lobby 0x20 / module 0x3e START | 0x18 |

"Skip frame" (0x49a7f0): the current loop pass neither steps nor draws; it restarts the clock with dt = 0x3d088889 (1/30), so a load never
produces a large step.

## 4. UI modules and their routing (0x49b790; ids are the enum of strings at 0x59192c, with 0x42 and 0x43 split)

A module ends READY(3) -> opened, DONE(2) -> its values are interpreted (0x49cbb0) and the next one follows, BACK(1) -> history pops.
BACK on 0x13 goes to 0x3e; BACK on 0x2a restores the flow type and autosaves if something changed.

DONE:

| module | next |
|---|---|
| 0x3e START | clears the history; a profile is active -> 0x13, else 0x11 FILE_LOAD_AT_BOOTUP -> 0xc DRIVER_SELECT |
| 0xc DRIVER_SELECT | existing profile -> 0x13; empty -> 9 NAME_ENTRY -> 0xd SETTINGS -> 0x13 + autosave |
| 0x13 GAME_FLOW (0x49d450) | 1 quick race -> stage 0xe; 2 -> 0x3d; 3 -> 0x14; 4 -> 0x2a OPTIONS; 5 -> 0xc CHANGE PROFILE; 6 -> 0x21 network; exit is handled by the widget |
| 0x3d SINGLEPLAYER | competition 7, challenge 2, collection 3, driver details 8, save game 0x12 |
| 3, 0x1b COLLECTION / split screen | 1 CAR_SELECT -> 0x3f TRACK_SELECT -> 0x39 RACE_OPTIONS -> stage 0xd |
| 2 CHALLENGE | 0x17 INSTRUCTIONS -> stage 0xd |
| 7 COMPETITION | 6 DESCRIPTION -> round 1: 5 CAR_SELECT -> 0x43 -> 0x42 ROUND_INTRO; later rounds: 0x42 -> stage 0xd |
| 0x3a RACE_RESULTS | quick race, split screen: 0x38 + autosave; competition: 0x44; challenge: with a record table 0x16, else (best result not improved: rewards, stage 2; improved: 0xa DRIVER_RATING -> stage 2); collection: with a record table 0x16, else 0x38 + autosave; network: unload, stage 6 |
| 0xa DRIVER_RATING | challenge -> stage 2; competition -> stage 3; sounds resume |
| 0x15 -> 0x16 HIGH_SCORE_TABLE | competition 0x47 + autosave; collection 0x38 + autosave; challenge: best result improved -> 0xa DRIVER_RATING, else rewards (stage 2), no autosave here (stage 5 does it) |
| 0x44 ROUND_RESULTS | stage 4 (rewards) ... 0x45 -> with a record table 0x16 else 0x47 + autosave |
| 0x38 RACE_END (0x49d7a0) | 1 VIEW REPLAY -> stage 0x19; 2 RETRY -> restart; 3, 4 EXIT -> unload (loading screen), stage 6 |
| 0x47 END_OF_ROUND (0x49d160) | value 0x2e next round: rounds left -> stage 0xb, else 0x48; 0x2d quit: unload, 7; 0x2f save; 0x37: mark as changed, unload, **start the cup again from round 1** (0x527700, 0x527770), module 7; 0x46 view replay: stage 0x19 |
| 0x48 END_OF_COMPETITION_SEQUENCE | all competitions unlocked (unlock list 3 full) -> 0x49; else best result improved -> 0xa, else stage 3 |
| 0x49 END_OF_ALL_COMPETITIONS | best result improved -> 0xa, else stage 3 |
| 0x3b REWARDS | back to the stage that asked |
| 0x35 / 0x36 PAUSE (0x49d960) | 1 CONTINUE; 2 RESTART; 3 -> 0x34 RACE RULES; 4 -> 0x2a OPTIONS; 5 END RACE |

"Record table" = modes RACING 1, ELIMINATION 3, DUEL 5, TIMEATTACK 11 (0x49c4c0).
Mode enum: 1 RACING, 2 RACING_BOOST, 3 ELIMINATION, 4 OVERTAKE, 5 DUEL, 6 DRAFTING, 7 RACELINE, 8 RELAY, 9 DRIVING_SKILLS, 10 SECONDS_OUT, 11 TIMEATTACK.
Autosave (0x49c3f0): if the profile's autosave flag is on, module 0xf opens for about 0.5 s and then returns to the module that asked.
On returning to 0x13 the cursor is on the last used entry; the first time it is on SINGLE PLAYER (live).

## 5. Main loop and time

### 5.1 One pass (0x49a530)

1. clear the skip flag; network; file and texture streaming; input (0x477ec0); vibration; sound (0x472a90); **gameflow 0x49a8e0**.
2. skip flag set -> restart the clock (dt = 1/30), tick_dt = dt, no step, no drawing.
3. pick the frame-table index from the last frame's measured dt (0x4f9210 -> 0x4f8f90).
4. ticks P = trunc(time scale) (0x4f90f0; scale in (0, 1) gives 1, scale 0 gives 0). P = 0: tick_dt = 0 and the *render-only* pass. Else P ticks; the first one draws.
5. update sound-effect entities (list 0xb), present, 0x4f9230: pick an index again from the elapsed time and wait until the frame time is over; measure dt.

Tick 0x49a6a0(draw, step), in this order:

- if step: tick_dt `[0x8e3550]` = frame_time[index] (times scale if scale < 1); physics substep `[0x5948c8]` = substep[index].
- if draw: render the 3D world **before** the simulation (the frame shows the state of the previous tick).
- if step and physics not frozen (`[0x5948a8]` == 0): for k in 0..passes[index]: car physics (0x4fd070(k), 0x4fd5e0(k), 0x50c910(k)); update list 3 CAR; list 5 DRIVER (AI).
- if step: game_time `[0x5917c4]` += tick_dt; list 6 GHOST; list 7 MISC (session timer 0x4ec900 and the mode's event queue 0x4f01f0);
  if not frozen: list 9 OBSTACLE, collisions 0x505a00, list 1 BONUS, 0x506520; faders 0x4f7520; HUD timers 0x52d1d0 (through 0x52bcc0; tick_dt); particles, snow, sparks, leaves 0x514f60 (tick_dt);
  if race state != 4: 0x49a820 = race positions 0x4dd2c0, AI catch-up 0x4e10e0, multiplayer catch-up 0x511fc0, network car transparency 0x4de110.
  (These 0x4f7520 .. 0x49a820 steps also run while the physics is frozen.)
- if draw: 2D (HUD or menu).
- always: list 4 DIRECTOR (cameras), 0x4ddfd0 (opacity of cars near a camera). If step: list 0xb (so it runs once per tick and once more per pass, step 5).

So the AI, car and physics run `passes` times per tick with `substep`; everything else runs once with `frame_time`.

### 5.2 Frame table `[0x592c18]`, 34 rates (entry i at +0x10*i: i32 passes, f32 rate, f32 frame time, f32 substep)

The exe holds target rates 120, 115, 110 ... 50 (step 5), 47.5, 45 ... 20 (step 2.5), 16.666, 15, 12.5, 10, 5, 2, 1. 0x4f8c60, with truncation:
`passes = ceil(50 / rate)`; `u = trunc((1 / rate) * 10000)`; `frame = u * 1e-4f`; `rate = 1 / frame`; `substep = frame / passes`.
Values of the live game (bit-equal to the emulation with 0x1e7f); wait = trunc(frame * 10000), the real length of the frame in 0.1 ms:

| i | passes | rate | frame time (s) | substep (s) | wait |
|---|---|---|---|---|---|
| 1 | 1 | 120.48194122314453 | 0.008299998939037323 | 0.008299998939037323 | 82 |
| 2 | 1 | 116.2790756225586 | 0.008599999360740185 | 0.008599999360740185 | 85 |
| 3 | 1 | 111.11111450195312 | 0.008999999612569809 | 0.008999999612569809 | 89 |
| 4 | 1 | 105.2631607055664 | 0.009499999694526196 | 0.009499999694526196 | 94 |
| 5 | 1 | 101.0101089477539 | 0.009899999015033245 | 0.009899999015033245 | 98 |
| 6 | 1 | 95.23809814453125 | 0.010499998927116394 | 0.010499998927116394 | 104 |
| 7 | 1 | 90.09009552001953 | 0.011099998839199543 | 0.011099998839199543 | 110 |
| 8 | 1 | 85.47008514404297 | 0.011699999682605267 | 0.011699999682605267 | 116 |
| 9 | 1 | 80.6451644897461 | 0.012399999424815178 | 0.012399999424815178 | 123 |
| 10 | 1 | 75.18797302246094 | 0.013299998827278614 | 0.013299998827278614 | 132 |
| 11 | 1 | 70.42253875732422 | 0.014199999161064625 | 0.014199999161064625 | 141 |
| 12 | 1 | 65.3594741821289 | 0.01529999915510416 | 0.01529999915510416 | 152 |
| 13 | 1 | 60.240970611572266 | 0.016599997878074646 | 0.016599997878074646 | 165 |
| 14 | 1 | 55.248619079589844 | 0.01809999905526638 | 0.01809999905526638 | 180 |
| 15 | 1 | 50.251258850097656 | 0.019899997860193253 | 0.019899997860193253 | 198 |
| 16 | 2 | 47.619049072265625 | 0.020999997854232788 | 0.010499998927116394 | 209 |
| 17 | 2 | 45.045047760009766 | 0.022199997678399086 | 0.011099998839199543 | 221 |
| 18 | 2 | 42.553192138671875 | 0.023499999195337296 | 0.011749999597668648 | 234 |
| 19 | 2 | 40.16064453125 | 0.024899998679757118 | 0.012449999339878559 | 248 |
| 20 | 2 | 37.59398651123047 | 0.026599997654557228 | 0.013299998827278614 | 265 |
| 21 | 2 | 35.08771896362305 | 0.028499998152256012 | 0.014249999076128006 | 284 |
| 22 | 2 | 32.57329177856445 | 0.030699998140335083 | 0.015349999070167542 | 306 |
| 23 | 2 | 30.030031204223633 | 0.033299997448921204 | 0.016649998724460602 | 332 |
| 24 | 2 | 27.5482120513916 | 0.036299996078014374 | 0.018149998039007187 | 362 |
| 25 | 2 | 25.06265640258789 | 0.03989999741315842 | 0.01994999870657921 | 398 |
| 26 | 3 | 22.522523880004883 | 0.04439999535679817 | 0.014799998141825199 | 443 |
| 27 | 3 | 20.040081024169922 | 0.04989999532699585 | 0.016633331775665283 | 498 |
| 28 | 4 | 16.666667938232422 | 0.059999994933605194 | 0.014999998733401299 | 599 |
| 29 | 4 | 15.015015602111816 | 0.06659999489784241 | 0.016649998724460602 | 665 |
| 30 | 4 | 12.515645027160645 | 0.07989999651908875 | 0.019974999129772186 | 798 |
| 31 | 5 | 10.010010719299316 | 0.09989999234676361 | 0.019979998469352722 | 998 |
| 32 | 10 | 5.002501487731934 | 0.19989998638629913 | 0.019989997148513794 | 1998 |
| 33 | 25 | 2.0 | 0.4999999701976776 | 0.019999997690320015 | 4999 |
| 34 | 50 | 1.0 | 0.9999999403953552 | 0.019999997690320015 | 9999 |

### 5.3 Index choice (0x4f8f90(dt))

target = dt == 0 ? 1.0 : 1 / dt. R = display refresh rate `[0x5b3488]` (0 or -1 = unknown). Scan i = 1..34, keep the candidate with the smallest |rate[i] - target| (first one wins ties):
an entry is skipped if R is known, R < rate[i] and |R - rate[i]| / R > 0.01. An entry is a candidate if target >= rate[i]; or i = 34; or |rate[i] - target| <=
|rate[i] - rate[i+1]| * 0.05. Selected index by measured dt and refresh rate:

| dt \ R | 0 | -1 | 59 | 60 | 75 | 85 | 100 | 120 | 144 | 165 | 240 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.0001 | 1 | 1 | 14 | 13 | 10 | 8 | 6 | 1 | 1 | 1 | 1 |
| 0.001 | 1 | 1 | 14 | 13 | 10 | 8 | 6 | 1 | 1 | 1 | 1 |
| 0.004 | 1 | 1 | 14 | 13 | 10 | 8 | 6 | 1 | 1 | 1 | 1 |
| 0.0069 | 1 | 1 | 14 | 13 | 10 | 8 | 6 | 1 | 1 | 1 | 1 |
| 0.0083 | 1 | 1 | 14 | 13 | 10 | 8 | 6 | 1 | 1 | 1 | 1 |
| 0.0085 | 2 | 2 | 14 | 13 | 10 | 8 | 6 | 2 | 2 | 2 | 2 |
| 0.01 | 6 | 6 | 14 | 13 | 10 | 8 | 6 | 6 | 6 | 6 | 6 |
| 0.0119 | 9 | 9 | 14 | 13 | 10 | 9 | 9 | 9 | 9 | 9 | 9 |
| 0.0133 | 10 | 10 | 14 | 13 | 10 | 10 | 10 | 10 | 10 | 10 | 10 |
| 0.0143 | 12 | 12 | 14 | 13 | 12 | 12 | 12 | 12 | 12 | 12 | 12 |
| 0.0155 | 13 | 13 | 14 | 13 | 13 | 13 | 13 | 13 | 13 | 13 | 13 |
| 0.0165 | 13 | 13 | 14 | 13 | 13 | 13 | 13 | 13 | 13 | 13 | 13 |
| 0.0166 | 13 | 13 | 14 | 13 | 13 | 13 | 13 | 13 | 13 | 13 | 13 |
| 0.0167 | 14 | 14 | 14 | 14 | 14 | 14 | 14 | 14 | 14 | 14 | 14 |
| 0.0175 | 14 | 14 | 14 | 14 | 14 | 14 | 14 | 14 | 14 | 14 | 14 |
| 0.019 | 15 | 15 | 15 | 15 | 15 | 15 | 15 | 15 | 15 | 15 | 15 |
| 0.02 | 16 | 16 | 16 | 16 | 16 | 16 | 16 | 16 | 16 | 16 | 16 |
| 0.025 | 20 | 20 | 20 | 20 | 20 | 20 | 20 | 20 | 20 | 20 | 20 |
| 0.0333 | 23 | 23 | 23 | 23 | 23 | 23 | 23 | 23 | 23 | 23 | 23 |
| 0.04 | 25 | 25 | 25 | 25 | 25 | 25 | 25 | 25 | 25 | 25 | 25 |
| 0.05 | 27 | 27 | 27 | 27 | 27 | 27 | 27 | 27 | 27 | 27 | 27 |
| 0.0625 | 29 | 29 | 29 | 29 | 29 | 29 | 29 | 29 | 29 | 29 | 29 |
| 0.0666 | 29 | 29 | 29 | 29 | 29 | 29 | 29 | 29 | 29 | 29 | 29 |
| 0.1 | 31 | 31 | 31 | 31 | 31 | 31 | 31 | 31 | 31 | 31 | 31 |
| 0.2 | 32 | 32 | 32 | 32 | 32 | 32 | 32 | 32 | 32 | 32 | 32 |
| 0.5 | 33 | 33 | 33 | 33 | 33 | 33 | 33 | 33 | 33 | 33 | 33 |
| 1.0 | 34 | 34 | 34 | 34 | 34 | 34 | 34 | 34 | 34 | 34 | 34 |
| 5.0 | 34 | 34 | 34 | 34 | 34 | 34 | 34 | 34 | 34 | 34 | 34 |

The wait (0x4f91a0) advances the frame's start time by exactly `wait` units, so real time per tick is `wait` * 0.1 ms while the game advances `frame`:
at 60 Hz a tick takes 16.5 ms and advances 0.0166 s, at 120 Hz or more 8.2 ms and 0.0083 s (the "122 fps cap" of the plugin's README).

### 5.4 With FR3AddOns.asi (the reference; `FrameCap=0`)

While a session exists, the time scale is 1 and the pass is not a "skip" pass, the plugin replaces the pacing:

- the simulation tick is due at fixed times `next += wait[index]` (P:b890: `trunc(frame * 10000)` in 0.1 ms, so 16.5 ms of real time for 16.6 ms of game time at 60 Hz, the same 0.6 % as the bare exe; live dt `[0x5879f4]` = 0.0165); between two ticks the frame is redrawn with cars and cameras interpolated between their last two positions;
- the index is chosen from the *work time* of a tick (at least 1e-4 s), not from the frame rate: a machine fast enough always gets the smallest index the refresh rate
  allows: **13 at 60 Hz, 1 at 120 Hz and above** (table above, first line). One tick per pass (`passes` = 1), dt = wait * 1e-4;
- if the next tick is more than 8 tick lengths in the past, the schedule restarts at now (time is lost, not caught up).

Menus, loading and pause use the exe's own pacing. In the harness (Xvfb 60 Hz) races run at index 13.

**One pass, exactly** (`probes/lockstep.py`: the running original with a clock that stands still, pass by pass beside `fr3-play`; every number below is compared in each of them, at 60 and 144 Hz):

1. Loop head (0x49a559 -> P:91d0 -> P:bad0). Race loaded, time scale 1, skip flag `[0x5917bc]` 0 (that of the pass before): the plugin has this pass. If it had the pass before too, pictures until `now >= next`; if not, `next = now` and the row is that of the
   last measured dt, no picture. `now` is the time at which the display took the last picture, if that is less than 50 ms ago (P:8eb0), also for the start of the plan and for f.
   A picture (P:8590) has tick_dt = the ticks since the last one: 0 for a second picture of the same tick. Lamps, wheels, exhaust smoke, light, visible cars, HUD clocks go by it, and by the interpolated cars and cameras.
   In an intro (physics frozen) no car publishes its place (0x512ad0), so cars are not interpolated, not even normalised.
2. Input, sound, gameflow. 3. The tick without a picture. If the input or the gameflow has stopped the race: no tick, no picture, but cameras (list 4) are updated with dt 0. The page that opens in it (the pause menu) goes on all the same, by `[0x5879f4]` of the tick before: it is two steps on in its first picture (`probes/menu_walk.py`). If the gameflow has taken the race down: a tick of the menus (game time, effects), no picture.
4. P:b890. The picture of a file page and of LOADING in such a pass does not wait for the display (P:a3b8); 200 ms of an autosave count as work, so the next tick is one of row 32 (0.1999 s).

When the plugin does not have the pass (**the first after loading, CONTINUE, END RACE, the results page**), the exe's loop makes it: 3D picture of the state before, tick, HUD of the state after, present, limiter. So the first picture of a race shows the cameras of its creation (that of the replay of a race for two: the view of player 1 in the upper half, black below, since both views were on when it was made), and the
first tick after a load is 0.0333 s long, the next one measured. The units of the limiter begin at 0 at each break (0x40b010 -> 0x40b080). In a pass that stands still row and cameras are still updated.
The exe's loop takes the row of a replay (0x49a70d -> 0x4f92a0) before it draws: the picture has the time of the recorded row, and the pass lasts as long as that row at least (0x4f926b). The tick that finds a replay at its end has row 0: no physics, no car
publishes its place, and the pictures until the next tick do not interpolate cars. The time that a picture shows is the sum of its ticks by SSE, rounded to nearest (P:ba99): at 75 Hz some pictures have two.
In the limiter (0x4f91a0) the time to sleep comes from the time that has passed: `Sleep(passed / 10 ms - 1)`; below 20 ms it is Sleep(0) until the end.
While a race loads, 0x4388a0 waits for each set of models (the track and each different car) in nine steps of 5 ms: 315 ms for six different cars, 180 ms for three; a race made again does not.

### 5.5 Time scale `[0x8e3544]` (0x4f8ee0)

Clamped to 0..100. 0 = pause (tick_dt 0, physics dt 0, vibration off), 1 = normal. No key changes it ("Time acceleration Events" is an empty handler).

## 6. Race start

Race state 2 while loading. Session data (`[[0x592278]+4]`): +0x44 1 running, +0x4c humans, +0x50 paused, +0x54 mode 7, +0x58 set when the 2D-over-race render set is made,
+0x60 bit 0 "countdown started", +0x64 200.0, +0x6c target time, **+0x78 pre-race timer = 2.25**, +0x7c difficulty, +0x1b4 / +0x1b8 the players' cars.

0x49edd0: race state = 6, physics frozen = 1. Not a replay: every director plays camera group 7 INTRO and then its driver's view (0x4e5cc0: 1 bonnet, 2 chase high,
3 chase low; in split screen setting 2 also gives group 3) (each camera and its timing: camera.md 6.2), key set "Session Sequence Events" is pushed, and the mode's speech starts (0x51d9c0): DRAFTING 0x3f DRAFT_INTRO, RACELINE 0x6a RACELINE_INTRO,
DRIVING_SKILLS 0x4c, SECONDS_OUT 0x6f (sample ids of the SPEECH enum), others none. Watching a replay (request = 1): no intro and no speech, TV cameras at once; state 6 lasts 2 ticks before the (invisible) countdown starts (live).

Every tick in state 6 (0x4ec900, dt = tick_dt):

1. speech still playing -> wait. 2. a director still in its intro -> wait. (Physics, AI, HUD wait; the cars stand on the grid; no HUD is drawn under camera group 7.)
3. first time: 0x4ecc80 **countdown_start**: cars held on the grid with the engine free (0x4ecab0: hold flag control +0x12 = 1, handbrake bit on, +0x38 = 1.0, see car-drivetrain.md section 11; vibration on), physics unfrozen, "Session Sequence" keys
   replaced by the driving keys (pause is possible from here), overlay chain 0x531670 queued, replay recording (0x524340) or playing (0x5245a0) started, +0x60 |= 1.
4. from that same tick on: timer = min(max(timer - dt, 0), 100000). The 2.25 s timer releases nothing; 0x49f120 and the network code read it. The release is the overlay's callback.

**The intro is one programmed camera and lasts 3.0 s of game time plus one tick** on every track (camera.md 6.2; live state 6 to countdown: 3.04 s in three runs; stepped at 0.0166 s, ten races with one or two players: 181 or 182 ticks, then 195 to GO), longer only if the mode's speech is still playing. **Skip**: Enter (DirectInput 0x1c) or pad button 0 during the intro (0x49ee70): cameras jump to the driving view, speech stops,
timer = 2.25, countdown starts on the same tick (live: Enter at 17.00 s, countdown at 17.08 s). No other key skips it; Escape does nothing during the intro (live).

**Countdown** (0x531670): one chain of 20 keyframes; the digits 3, 2, 1, GO have 5 each, centred at x = 320 (640 wide space), y = 260 (290 for the second):

| keyframe | seconds | shown | starts with |
|---|---|---|---|
| 1 | 0.15 | slides from y offset -300 to 0, normal size | speech 0x68 RACE_START_THREE / 0x69 TWO / 0x67 ONE / 0x66 GO |
| 2 | 0.05 | y scale 1 -> 0.25, y offset -30 (slide) | sound 6 UI_COUNTDOWN |
| 3 | 0.05 | y scale 0.25 -> 1.25, y offset +30 (slide) | sound 6 again, cutting the first off (audio-effects.md 7); for GO sound 7 UI_GO |
| 4 | 0.05 | y scale 1.25 -> 1 | |
| 5 | 0.60 | still, then fades (flag +8 = 1) | |

Keyframe data: record of 0x60 bytes: +0x10 x, +0x14 y, +0x18 time left, +0x1c duration, +0x20/+0x24 slide, +0x30 -> {flags, s1 from, s1 delta, s2 from, s2 delta}, +0x38 sound, +0x3c speech, +0x50 texture,
+0x54 list link, +0x58 next keyframe, +0x5c callback when it ends. Update 0x52d1d0, once per tick: time left -= tick_dt; when <= 0 the callback runs and the next keyframe replaces it, starting with its **full** duration (no carry-over, first decremented next tick).
The callback of GO's 3rd keyframe is 0x4ecb50 -> **0x4ecb60 race_go**: hold off, handbrake off, automatic cars select first gear, race state = 3.

| frame time | ticks: 3, 2, 1, GO start | release after tick | game time |
|---|---|---|---|
| 0.0083 (i = 1) | 0, 113, 226, 339 | 372 | 3.0876 s |
| 0.0166 (i = 13) | 0, 59, 118, 177 | 195 | 3.2370 s |
| 0.0333 (i = 23) | 0, 30, 60, 90 | 99 | 3.2967 s |

(Emulated; live at i = 13: 3.23 s.) The overlay keeps running 41 ticks (i = 13) after the release. (Live with the pause below in between: release 3.23 s of game time after the start, so a pause costs nothing.) Lap time starts at the start line, not at GO (modes-standard.md); before it the HUD shows LAP 00:00.00.

## 7. Pause

- Trigger: the pause control (Escape on the keyboard) while the driving keys are active, i.e. from the countdown on (**live: Escape during the "3" opens the menu, race state stays 6, game time and countdown stand still, CONTINUE goes on with the countdown where it was**).
  Losing the window focus (0x499eb0): a running demo ends; without a session (menus) nothing; paused already: nothing; state 3: this pause menu for player 1; any other state with a session (6, and 1 behind the results): only time scale 0, back to 1 when the focus returns (0x499ea0).
- 0x49ef30: nothing if already paused; time scale 0 (0x4f8ee0: also tick_dt and substep 0, wheel force 0); stage 0x18;
  render set 2 (HUD gone, race frozen behind the menu); module 0x35 (player 1) or 0x36; wheels drawn with the static mesh, however fast the car was (0x5921d8 = 1, render-cars.md 3.2); music and all sounds paused; vibration off; session +0x50 = 1.
- Menu: CONTINUE, RESTART, RACE RULES, OPTIONS, END RACE; during a replay CONTINUE, EXIT REPLAY. Cursor on CONTINUE. **Escape does not resume** (live, six tries); from RACE RULES and OPTIONS it returns to the pause menu.
  RESTART and END RACE ask for confirmation (YES on the left, NO on the right, cursor on NO; LEFT / RIGHT move, Up / Down do not; plain grey background, the race is not visible behind it; live).
- CONTINUE 0x49f000: 0x49f080 (+0x50 = 0, render set 6, time scale 1, stage 0xf, sounds resume), then vibration on (0x498510). END RACE runs only 0x49f080, so vibration stays off.
  Until the next tick tick_dt is the last measured frame time (0x5879f4) and the substep 1 / 50 s (0x4f8f4f).
- RESTART: mode result callback (0x4f01a0; RETRY of section 8 does not call it), stop all key sets, stage 0x14. The loading picture with LOADING appears for the 0.15 to 0.25 s of the rebuild (live, photographed with the process stopped: `race-flow_restart.py`), then the race starts again with intro and countdown. Liveries and opponents stay; the RNG goes on (section 11).
- END RACE (and EXIT REPLAY): 0x49f050 resume, then message 5 to the gameplay entity: the race ends as in section 8 with the player unfinished: result "DNF", RACE RESULT: LOST.
- OPTIONS over a race sets flow type 4 and restores it on leaving.

## 8. Race end

Message 5 (END_RACE) to the gameplay entity (queue: records {type, a, b, f32} of 16 bytes at gameplay +0x1c, count +0x18 limited to 49, further events are lost; run once per tick by 0x4f1940: append event 7, sort by type, 0x4f01f0 runs them, clears the queue and calls the end-of-tick callback +0x344. Event 5 clears the queue at once, so nothing after it runs in that tick; without a result callback it does nothing else. In state 6, before sorting, N = number of leading records with type > 6 and the first 4 N bytes of the queue are zeroed, which drops early
per-lap messages; types: 5 end race, 7 tick, 8 lap, 9 .. 13 mode callbacks +0x354, +0x358, +0x364, +0x35c, +0x350):
zero the results record, mode result callback (+0x33c), then 0x49f120:

1. state 6: if the pre-race timer is still >= 2.25, skip the intro; then release the cars (race_go), timer = 0.
2. a demo: end it (section 10) and stop here.
3. every director is asked for camera group 0xa OUTRO, then 0xf. **No camera has group OUTRO**, so there is no outro: group 0xf (cameras along the track) and TV mode start at once (camera.md 6.3).
4. every human car is handed to the AI (0x4e6270: control 5 or 6 -> 1, vibration off); driving keys removed. **All cars keep racing** behind the menus, at normal speed.
5. stage 0x10, race state 1, volume set 3, menu music.

The next pass opens RACE_RESULTS: **there is no delay and no finish banner hold** (live: module 0x3a in the same 30 ms sample as state 1). Results: a first page (emblem, mode name, WON / LOST / DNF), Enter shows the table
(RACE RESULT, DIFFICULTY, TARGET POSITION, YOUR POSITION, BEST LAP), Enter goes on (autosave about 0.5 s) to RACE_END: VIEW REPLAY, RETRY, EXIT; cursor on EXIT, wraps; Escape does nothing; RETRY (stage 0x14, loading picture as for RESTART) and EXIT ask for confirmation (NO first).
EXIT shows the loading picture (section 13), then the menu of section 4. The unload took 1.0 s of game time (dt is capped by the table's last entry).

## 9. Replay (`[0x595260]`)

+0x08 request: 0 none, 1 watch, 2 watched. +0x0c mode: 1 idle, 2 recording, 3 playing. Recording starts with the countdown and writes a bit stream (0x484, 0x20000 bytes): per tick 1 bit "same frame-table index" or 1 + 6 bits index (0x524f20);
per human car and physics substep (0x514260 -> 0x5246b0; not for AI cars) 1 bit "same buttons" or 11 button bits, then 1 bit "same analog" or three optional 8-bit values (steering signed at control +0x13, +0xd, +0xe). Playing restarts the race (stage 0x19 -> 0x14), forces the recorded index per tick (and the frame limiter waits at least that entry's time) and feeds the inputs.

**Replays reproduce the race exactly**, AI included, although the game RNG is not reset: neither the driving AI (ai-driver.md 1) nor the physics draw from it; during a race it only picks sounds, TV cameras and camera shake (section 11), so only those may differ.
Live (`race-flow_replay.py`): 6-car quick race, player steering, pause in the countdown, END RACE after 14 s of racing; RNG state 361751655 at the start of the race, 34586160 at the start of its replay. In the samples not taken from an interpolated picture
all six car positions were bit-equal up to tick 1090, a few ticks before the end; the comparison ends there because after END RACE the cars run free.

End of the data: stopping writes index 0. The reader ends on index 0, or when the number of entries is used up; a recording longer than 0x20000 bytes is silently cut there, so its replay ends early. The end, or EXIT REPLAY: request = 2, resume, message 5, module 0x38 directly (no results page; 0x47 in a competition).
No intro, no HUD, no countdown picture, no race speech; TV cameras. Keys (0x5255c0): Escape pause menu, F2 next camera, F1 other player's view (camera.md 7.6). RETRY after a replay records again.

## 10. Demo (attract mode, 0x499f60, every pass)

- Idle time `[0x590784]` += dt each pass, reset by any input, on every module other than START, in the pause modules and while a message box is open.
- START open, race state 4, idle >= **60.0 s**: demo counter = counter + 1, 8 -> 1 (order AM_1 ... AM_7); keep the menu's race record (0x8d9730), profile and flow type; profile = none, flow = 1; module 0x19 (loading screen); load `AM_<n>.DAT`; create the session;
  directors use TV cameras; render set 4 (no HUD: logo top left, "DEMO" top right, "PRESS ANY KEY" at the bottom, nothing blinks, `hud.md` 2); in-game music; race state stays 2, so there is **no intro and no countdown**, the AI cars are off at once (control AI_ACTIVE, no hold).
- Ends after **120.0 s** (sum of measured dt), on any key or when the window loses the focus: loading screen, session destroyed, everything restored, START again with music. Idle starts again at 0 (live: demos at 60.3 s and 247.7 s; first one ran 120.6 s of game time).

## 11. Random numbers

All generators: `x = x * 0x41C64E6D + 0x3039 (mod 2^32); value = (x >> 16) & 0x7fff`.

| state | seed | used by |
|---|---|---|
| 0x592620 game | **1** at program start (0x4f7820), never again | see below |
| 0x59261c app | copy of the engine seed at start | network names, car effects 0x4e0815 |
| 0x58f3d4 engine | timeGetTime at start (0 -> 1) | particles, snow, sparks, leaves, heat haze, track animation, music playlist shuffle (0x472040) |
| 0x58fcc0 | 1 (static) | 0x45d05c only |

Seed 1 gives 16838, 5758, 10113, 17515, 31051, 5627, 23010, 7419, 16212, 4086. All users of the game generator (every reference to 0x592620 in the exe):

| code | when | draw |
|---|---|---|
| 0x532630 | a profile is reset (0x4a0a70 -> 0x5324e0: at start-up, and when a profile is created or overwritten), once per empty record | the record's car |
| 0x526350 | opponents chosen in the setup screens | car, livery (0x4dd120) |
| 0x526fa0 -> 0x4dd120 | stage 0xd, per AI car without a livery | livery |
| 0x4d4b10, 0x4d7a50 | camera shake | 3 per shake step |
| 0x4e54e0 | TV camera chosen (also with one candidate) | camera |
| 0x507c40 / 0x508010 | contact between cars / with a wall | which of 2 sounds; of 3 against obstacles |
| 0x4dd3e0 | backfire, dump valve | one of 5 / one of 2 sounds |
| 0x4dabf0 | ambient sounds | play with probability 1/3 |

The start-up is reproducible: with the harness profile the state was 1700155430 in the menu in every one of eight starts (9345 draws, all by the default records) and 361751655 after stage 0xd of QRACE_1 (one more: one livery). The number of draws depends on how many records are empty.
After that contacts, sounds and TV cameras consume it, so later choices of liveries and opponents depend on what happened before: at equal frame times and keys they are equal in the port, race after race (`lockstep.py`; earlier runs differed because their frame times did).
The engine generator starts with the clock; what the program start draws from it (snow, sparks, leaves, streaks, then the playlist of the menus, with `nomusic` none) and all later draws are equal too when the port gets the same start value.
Random opponents (0x526350, type 1): for each AI car, m = the smallest use count over the candidate cars of the player's class; draw `value % n` until a candidate with count m comes up; count it.

## 12. Faders (0x4f7310 .. 0x4f7520)

15 slots, records of 0x30 bytes at `[0x8e17a0 + 4k]`: +0 entity, +4 type, +8 active, +9 running, +0xc value, +0x10 duration, +0x14 count, +0x18 done, +0x1c direction (1), +0x20 from, +0x24 to, +0x28 callback, +0x2c argument.
The result goes to the entity's alpha (data +0x74). A slot stops when its owner ends it (0x4f7370) or it finishes. They fade cars, not the screen: **there is no screen fade between race and menus**. Per tick, dt = tick_dt:

- 1 pulse: v += count / duration * dt * dir; v >= to -> v = to, done++, dir = -dir; v <= from -> v = from, done++, dir = -dir; finished when done >= count; alpha = (1 + cos((v - 1) * pi)) * 0.5.
- 2 in: v += dt / duration, finished when v >= to. 3 hold: never finishes. 4 out: v -= dt / duration, finished when v <= from.
- then v is clamped to 0..1, alpha = v (types 2 to 4), and on finishing the callback runs and the slot is freed.

Start value: type 2 `from`, others `to`. Used by: mode switches of cars (2 s in, given time out), split-screen network pauses, and 0x50cd90: an overturned car (type 1, duration 5, count 5, 0.2 to 1.0) blinks and is put back by 0x5127b0
after 3.2 s, not 5: the start value is already `to`, so the first of the 5 turns is counted at once and four sweeps of 0.8 s remain (collision.md 11).

## 13. Loading screen (0x4b7660 open, 0x4b7400 draw, 0x4b76c0 close)

Modules 0x19 (before a demo) and 0x1a (every race load, every restart, every unload back to the menus, the end of a demo). **A still picture**: opening the module calls the draw function exactly twice (0x40f4c0: draw, present, draw, present, one per back buffer), then the load runs to its end with nothing drawn.
The page of these modules is a SCREEN made in code, without objects, picture or colour (0x4b72f0), so when the menus draw it, it is a **white window**. That happens in the one picture between the end of a race and the next page: EXIT on RACE END ends with a white flash
of 1/60 s (`probes/menu_walk.py`). At the program's start the picture is drawn without the module (0x51c7a8): no flash. After a cup the autosave page takes its place at once: none either.
Live: the phase below stood at 2/60 from the opening to the end of the load, each time. Minimum display time = argument * 1000 ms = 0.

`graphics\loading\graphics`: picture LOAD (1920x1080, opaque) over the whole screen. Text 0x2b3 "LOADING", font 2, colour RGB(0x62, 0x60, 0x56), right-aligned at 0.9484 of the width, y = 0.856 (only if the text is asked for, as both modules do, and font and language are loaded). No bar, no progress, no tips.

The code also animates nine bars; **they never appear**, because the phase starts at 0, where all of them are fully transparent, and only two frames are drawn. Do not port them. For the record: pictures _LOADBAR / _LOADBR2 (13x6), bar k at x = 0.7671875 + k * 13/640, y = 0.2125, size 13/640 x 6/480 of the screen, colour RGB(0xaf, 0x12, 0x04);
t = clamp(max(phase - 0.05 k, 0) * 1.1111111, 0, 1), a = 255 - trunc(255 t); a <= 179: _LOADBR2 with alpha a * 255 / 179; a > 179: _LOADBAR through 0x421600, whose arguments 5 and a are the Direct3D **alpha test** (ALPHAFUNC GREATER, ALPHAREF a; no blending): the picture's alpha rows 180, 204, 230 make the bar open from its middle.
phase += 1/60 per drawn frame, > 1.35 -> -0.05.

## 14. What was compared, and what was not determined

- `lockstep.py`, the whole program beside the port with one clock, every pass (gameflow, clocks, generators, messages) and every bit of the race in each tick: a race driven to its finish with its results, records and the race after it; pause menu with all its pages, RESTART, END RACE;
  replay and RETRY; a cup with three rounds, one left and taken up again; a challenge; two players with their replay; the demo; all eleven modes; manual gears, views, free camera; at 60 Hz, a race, keys and split screen at 144 Hz, a start at 75 Hz. The save files at the end are equal.
  Later also: thirty quick races on other tracks, with other cars, in all modes, brought over their finishing lines; keys at random in menus and races; passes that begin late by up to half a second at random (ticks made up for, ticks lost, other rows
  in the menus); 50, 75 and 100 Hz; the matrix of the free camera; opacity and marker phase of each car.
  The window that loses the focus in the menus, the intro, the countdown, the race, the pause menu and behind the results; a challenge and a round of a cup that are won (the car put before the line), with their rewards; the four intros that wait for a line of the
  announcer, with the stand-in of `sound_calls.c` for DirectMusic (his line begins a tick earlier or later when its time falls on a pass exactly; the race does not notice).
  Films could not be shown; the work of a tick took no time, so the row that a slow machine gets by it (P:b890) is only read.

- The routes of sections 3 and 4 for the cup, the challenge, the Ford collection in its modes, the split screen, the options, the driver's details, the demo and the replay were run live and are as written
  (`gameflow_script.py`: the same keys in the original and in `fr3-play`). Only read, not run by that probe: the network stages, whose names are interpretations.
- Live: a race that is ended during the countdown goes to race state 1 like any other; the countdown runs on behind the results, and at GO the race state becomes **3** and stays so until the race is taken down.
- Live, every tick read (`gameflow_focus.py`, race without drawing): the first tick after a load is 0.0333 s long, because the pass before it counts as 1/30 s (row 23), all others have the row of the display (0.0166 s);
  loading -> countdown 182 or 183 ticks, countdown -> GO 194 more. Under software rendering the first ticks take longer rows, and each key frame of the countdown takes at least one tick; that explains start times up to 1 s longer.
- Focus loss, live (`gameflow_focus.py` calls 0x499eb0 and the routine that it leaves in [0x58c878] as the plugin does): menus: nothing. Intro, countdown and the race behind the results: time scale 0, no pause menu, back to 1. Race: pause menu, which stays.
  Paused already: nothing.
- The splash was watched: `fr3-play` shows it pixel for pixel at 640x480 and 1280x720; Enter ends it. The movies cannot run under Wine (`getkey.dll: Failed to connect pins (asf_reader -> dmo_wrapper)`), so their pictures were not compared.
- 75 and 120 Hz, live (the refresh rate at 0x5b3488 changed in the running game): ticks of 0.0133 s and 0.0083 s, as in the table of 5.3.
- A split-screen race and its replay run in the original by the same states as in `fr3-play`, where all six cars are bit-equal 862 ticks behind GO. A replay longer than its buffer was not run (UNVERIFIED; the port follows the code: what does not fit is lost).
