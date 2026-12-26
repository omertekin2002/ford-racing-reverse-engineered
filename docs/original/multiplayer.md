# Multiplayer: split screen and network (label multiplayer)

What the exe offers behind MAIN MENU > MULTIPLAYER, what of it works in the shipped game, and what a rebuild needs.

**Evidence.** Machine code at the addresses given; the running original with the plugin at 640x480: `multiplayer_menus.py` (menus, network screens), `multiplayer_split.py race | end | modes`
(split-screen races), `multiplayer_net.py` (session, lobby), and the original code in the emulator (`multiplayer_catchup.py`, `multiplayer_grid.py`, `multiplayer_pack.py`); **two copies of the original in one network race, every datagram recorded** (`multiplayer_two.py`, join by INTERNET address; `... lan`, join by LAN SEARCH, collisions off, leaving);
results of the one-player modes with two humans (`multiplayer_results.py`), all in `scripts/reference/probes/`. Pictures and object trees:
`artifacts/reference/work/multiplayer/` (not in git). "Code" marks what was only read. Details owned by other documents are referred to, not repeated:
`ui-race-setup.md` (setup screens), `ui-career.md` (pause, results), `hud.md` 3, 4.3, 8.4 (split HUD layout), `camera.md`, `input-controls.md` 2.1 (player 2 keys), `audio-effects.md` (two listeners).

## 0. Summary and order of value

| | reachable in the shipped game | needs a server or second computer |
|---|---|---|
| **Split screen**, 2 players on one PC, 0..4 AI cars, 11 modes offered | yes (live). RACING, BOOST, ELIMINATION, RELAY are complete; DRAFTING and OVERTAKE are broken; the others work around player 1 (section 5.3), and **their results screen says `DNF` whoever wins** (section 6) | no |
| NETWORK menu, create session, lobby, car and settings choice, LAN search with "NO SESSIONS FOUND", INTERNET address entry | yes (live) | no: these screens work alone |
| Network race, 2..6 PCs, one human each, RACING rules, no AI cars | yes, with a second copy (live, two copies on one machine) | another copy of the game, peer to peer over UDP; **no master server exists** |
| Quick match, optimised search, scoreboard, server list (modules 0x1c.. of the Xbox Live build) | no: nothing on the PC menu leads there | - |

Order for a rebuild:
1. **Split screen**: menu, setup, two-view rendering, player 2 controls, two-car rules, catch-up, results. Everything needed is on the PC; it is the only multiplayer most people can ever have used.
2. **Network menus up to the lobby** (section 8.1): cheap, visible, testable alone.
3. **Network race** between two copies of the rebuild: native build only (UDP; a browser has no UDP sockets, it would need WebRTC or a relay, which the original does not have). Same message flow (section 8.3); the wire format of
   8.2 and 8.3 was checked against recorded traffic of two original copies, so a rebuild can be made byte compatible.

## 1. Menu and flow

MAIN MENU row 3 MULTIPLAYER -> module 0x14 (MULTI.UI, `4b8a70`, `4b8b80`), same picture as the main menu. `49d570` stores the choice as flow type (gameflow +0xb90).

| object | x, y, w, h | text | value | next |
|---|---|---|---|---|
| BUTTON1 | 348.0 267.4 640 28.8, text left (just 1) offset as in the script | 0xc2 `SPLIT-SCREEN` | 3 | module 0x1b |
| BUTTON2 | 348.0 296.8 640 28.8 | 0xc3 `NETWORK` (set in code; the script says TXT_MENU_BUTTON_XBOX_LIVE) | 6 | module 0x21 |
| BACK_ICON, BACK_TEXT | 308.9 418.9 27x27; 336.9 409.0 64.1x48, black | `BACK` | | main menu |

Colours (50,50,50) / focused black, font 2; bar 348 y 640x27 (255,255,0,76), Enter icon. The TITLE is set but invisible (alpha 0). Links 1 <-> 2, both ways with wrap. Focus: the row used last
(`591d7c`, first time SPLIT-SCREEN); module 0x1b comes back here with ESC.

Split-screen flow, all with flow type 3: 0x14 -> 0x1b MULTIPLAYER_MODE -> 1 CAR_SELECT (class, player 1 car, player 2 car) -> 0x3f TRACK_SELECT -> 0x39 RACE_OPTIONS -> stage 0xd (load) -> race ->
0x3a RACE_RESULTS -> 0x38 RACE_END + autosave (help flag 4 := 1) -> EXIT: unload, stage 6 -> 0x1b. RETRY and VIEW REPLAY as in a quick race. There is **no record table** after the race and no reward.
The class is chosen once, so both cars are of the same class. Player 2 may choose the same car as player 1.

Race options in split screen (live): `CATCH UP` row (text 0x56d, ON 0x2ba / OFF 0x2b8, profile +0x005, default ON) between DIFFICULTY and the race button; the rest as in FORD COLLECTION. Opponents (`49f3a0`): minimum = MIN_CARS - 2,
maximum = min(MAX_CARS - 2, 4), started at 5 and clamped:

| modes | opponents |
|---|---|
| RACING 1, RACING_BOOST 2 | -1 .. 4, first 4. **The row really goes down to `-1`** (live; MIN_CARS 1 minus two humans); 0 and -1 both start a race of the two humans alone |
| ELIMINATION 3, OVERTAKE 4, DUEL 5, DRAFTING 6, RACELINE 7 | fixed 4, shown `N/A` (OVERTAKE: LAPS `N/A` too) |
| RELAY 8 | 0 (shown `0`), OPPONENT VEHICLES and DIFFICULTY `N/A` |
| DRIVING_SKILLS 9, SECONDS_OUT 10, TIMEATTACK 11 | none (clamped to -1), shown `N/A`; laps 1 in modes 9, 10 |

## 2. Race set-up with two humans

- Race record: humans (+0x20) = 2. Participants: player 1, player 2, then the AI cars. AI cars: MATCH = alternately player 1's and player 2's model (first AI: player 1's); MIX = same draw as with one player, with **both** humans' cars counted as used
  (`526350`; `modes-standard.md` 1). RELAY (8): exactly six cars, not sorted: player 1, player 2, then team 0's two and team 1's two inactive partners (control 6). They are added as copies of their player's car and then, as OPPONENT VEHICLES stands at MIX
  (its value of the session, though shown as N/A), drawn anew from the class: live COBRA, SHELBY_SUPERSNAKE | FOCUS_AIR_FORCE, FPV_BOSS_290 | SHELBY_GR1, RS200_EVOLUTION. With MATCH chosen before in another mode they stay copies.
- Grid order. The menus add player 1, player 2, AI 1 .. n; every addition goes to the **front** of the list (`525ca0`), then an unstable library sort puts the humans first (`5261b0`). Result of the original code (`multiplayer_grid.py`), index 0 = last place, highest = pole:

| AI cars | index 0 | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|---|
| 0 | **P2** | P1 | | | | |
| 1 | **P2** | P1 | AI1 | | | |
| 2 | **P1** | P2 | AI1 | AI2 | | |
| 3 | **P2** | P1 | AI2 | AI1 | AI3 | |
| 4 | **P2** | P1 | AI4 | AI3 | AI2 | AI1 |

  So **player 2 starts last, player 1 in front of him, except with exactly 2 AI cars** (both cases seen live: 6 cars P1 5th, P2 6th; 4 cars P1 4th, P2 3rd). (One human: AI n .. AI 1 from the player's slot to the pole, except 3 AI cars: AI2, AI1, AI3.)
- Grid places (`5267d0`) as with one player (`modes-standard.md` 3) by index. Live, 4 cars, JAPBF (4407.4043 m): progress at load -0.015882, -0.011345, -0.006807, -0.002269 = -70, -50, -30, -10 m.
  **Exception, modes 1, 2, 3, 7: if cars <= 2 and humans == 2, both start at progress 0 exactly** (side by side, lateral -2.5 / +2.5 m by index).
  RELAY 8 and DUEL 5: every car at -20 m, lateral -2.5 (even index) / +2.5 (odd). RELAY is not sorted, so there player 1 is index 0 (-2.5), player 2 index 1 (+2.5) (live).
- Each human car gets its own livery (his choice), its own super-start window, HUD, camera director, input set and sound listener.
- Loading differences (`49f610`): the track is loaded without the objects whose flag word (T_OBJECTS +8) has **bit 0** set (`[894cec]` = 0; `45f443`, `45fc6e`, `45fc9f`; e.g. JUNGC's grass); in one-player races they are drawn.
  Particles: spawn share `[58fef0]` = 0.5 instead of 1.0: a global counter adds 1.0 per request and passes a particle when it reaches 1/share, so **every second particle request is dropped** (`46e5e0`).
- Difficulty: the profile's skill, as in a quick race. AI rubber band as in the AI document; the nearest human counts where a mode says so.
- Speech: no in-race speech at all except the countdown (`51d600`: flow 3 is silent unless forced; only the countdown forces it), so no mode intro and no ELIMINATED lines. Sounds and text banners stay. Results: no speech.

## 3. Two views

Views `8f3600 + player*0x840 + type*0x2c0` (type 0 main, 2 reflection; 1 mirror is never on). Live at 640x480:

| | rectangle | hfov | vfov | near | sector ring |
|---|---|---|---|---|---|
| player 1 main | 0, 0 .. 640, 240 | 1.2217302 (70 deg) | 0.5135621 | 0.7344412 | 12 |
| player 2 main | 0, 240 .. 640, 480 | same | same | same | 12 |
| intro camera (80 deg) | both | 1.3962631 | 0.6097071 | 0.6128727 | 12 |
| reflection, one per player | 0, 0 .. 256, 256 | 1.7453293 | 1.3089969 | 0.25 | 3 |

- `vfov = 2 atan(tan(hfov / 2) * h / w)` with w:h = 4 : 1.5 (view +0x2b8, +0x2bc: 4.0000, 1.5000): the horizontal angle of the camera file is kept, the vertical halves. The plugin's widescreen rule then works per view as in
  `addons-plugin.md` 2.1 (a 16:9 window still has upper and lower halves; the 16:9 left/right halves of CA_VPORT.DAT are not used, since the 4:3 set is active).
- **No line, gap or border between the halves.** Player 1 always upper.
- Ring table `[8f6e70 + (views-1)*0x24 + range*0xc + type*4]` (`516380`; also after loading): one view: (6,2,2) (9,3,3) (12,3,4); two views: (3,2,1) (6,3,2) (12,3,3) for range 0, 1, 2 (main, mirror, reflection). Shipped setting: range 2.
  (`render-world.md` says 9 for two players; memory and code say 12.)
- Per view: own visible cars, own reflection picture, own car fades. Shadow maps: the nearest **2 cars per view** instead of 4 (`51ab30`); a car already served by the first view is not counted again.
- Depth of field and heat haze belong to TV mode with one view: they do not appear while driving; see section 6 for the end of the race. Speed streaks (`51b630`) work per view, centred in the view's rectangle.
- 2D per view: `hud.md` 3 and 4.3 (upper / lower layout, small tachometer for every camera, only the LAP time row, no track map). Drawn once over both: countdown lights and GO! centred on the **whole** screen (320, 240), message queue, menus.
- **Other player's marker** (`51bfd0`, `4dd860`): in each view the other human's car, if its control type is 5 (stops when it has finished or is out), carries the sprite `CAR_PLAYER_ICON` (white person on a yellow winged triangle, point down):
  camera-facing 1 m x 1 m, x -+ 0.5 m, bottom at car centre + 1.05 * body height along the car's up axis, no bounce, alpha = 255 * (1 - clamp((d - 50) * 0.0066666668, 0, 1)). Tested against depth like the other markers. From the intro on; not in replays. Nor while the options are open from the pause menu: `4dd860` asks for the kind of
  game, which is OPTIONS then (seen beside the port, `menu_walk.py` split_race).

## 4. Controls and cameras

- Player 2 has keyboard preset 2 (Q accelerate, A brake, Z / X steer, S handbrake, W boost, V / C gear up / down, Tab look behind, 1 change view); player 1 preset 1. OPTIONS > CONTROLS > PLAYER 2 changes them; the page exists in one-player use too.
- Gear mode, camera setting, controller, rumble are read per player from the **same** profile (arrays of two; `save-profile.md`).
- Cameras: groups 1 and 3 only: GAMECHASEA -> GAMECHASEC -> GAMECHASED -> GAMEBONNET -> ...; a start setting 2 is treated as 3. Each player changes his own.
- **Only player 1's keyboard has PAUSE** (Escape, P): module 0x35. Module 0x36 (PAUSE_OPTIONS_PLAYER_2, same screen) opens when player 2 presses PAUSE on a pad. The pause menu is one screen over both views (CONTINUE, RESTART, RACE RULES, OPTIONS, END RACE;
  darkened), and both cars stop. The menu is operated with player 1's menu keys (code: `[5918e8]` = 0); module 0x36 puts the set of player 2 over them (`4bcbdb` pushes `4a53b0`, `[5918e8]` = 1): the keyboard and **his** pad.
- Intro: both directors play the intro sequence; Enter ends it for both.

## 5. Rules

### 5.1 Catch-up (`511fc0`, once per simulation tick after the positions, from `49a820`; only flow type 3)

```
L = track length [[8f9e30]+0x48];  a, b = progress (car +0x64, laps) of human 0, 1        (f32, truncating x87)
gap = S(|a - b|) * L ;  gap = clamp(gap, 0, MAX)
x   = clamp((gap - MIN) / (MAX - MIN), 0, 1)
if a > b: model0.catchup = x * LEADER ;  model1.catchup = x * LOSER       else: model1 = x * LEADER ; model0 = x * LOSER
```
GAMEDATA.DAT: LEADER -0.15, LOSER 0.25, MIN 40, MAX 100 (session data +0x1a4, +0x1a8, +0x1ac, +0x1b0). Use: engine torque *= 1 + catchup (`car-drivetrain.md` 11) when the profile's CATCH UP byte is set; the value is written either way. No check of race state,
laps left, finished or mode: it also runs in the modes of 5.3 and after one player has finished (live: -0.15 / 0.25). AI cars do not get it.

Vectors (original code, control word 0x1e7f, L = 4407.4043):

| a | b | model+0x78 of player 1 | player 2 |
|---|---|---|---|
| 0.5 | 0.5 | 0 | -0 |
| 0.5 | 0.491151243 (39 m) | -0 | 0 |
| 0.5 | 0.490697473 (41 m) | -0.00249999017 (bb23d6e0) | 0.00416665012 (3b888865) |
| 0.5 | 0.484117627 (70 m) | -0.0750000775 (bd9999a4) | 0.125000134 (3e000009) |
| 0.484117627 | 0.5 | 0.125000134 | -0.0750000775 |
| 0.5 | 0.477310896 (100 m) | -0.149999991 (be199999) | 0.249999985 (3e7fffff) |
| 0.99000001 | 1.01999998 | 0.249999985 | -0.149999991 |

### 5.2 Modes with real two-player rules

RACING, RACING_BOOST, ELIMINATION: `modes-standard.md`. In short, for RACING and BOOST: a human who finishes is handed to the AI at once (control 5 -> 1, the car drives on), his half shows `FINISH - 1ST` (2ND, 3RD, 4TH.. ; font 3, y 120 / 360, on a dark plate across the half), his other HUD
stays with the lap time at 00:00.00; the race ends **when the last human crosses the line**, not before; there is no time limit for him. The winner is the first car over the line, human or AI.
BOOST: each human has his own two boosts, refilled at every line crossing but the last (`4f3eb0`).
**ELIMINATION does not wait for the last human** (`4f2850`): each time the third-last car still in crosses the line, the last two are taken out. The race ends at once when all humans are out (banner 0x229 in **both** halves, no winner) or when one car is left (that car wins); a human
taken out counts as finished. With six cars that means: on lap 3 the second car is taken out the moment the leader crosses, and the race is over. One human out: his half gets no banner, the race goes on for the other. RELAY: two human teams, no AI (`modes-special.md`).

### 5.3 The other modes: one shared state, built around player 1

They were written for one player: one set of counters and one clock, and "the player" is taken once at the start with `4f0900(0)` = human 0. The menu offers them because all RULES.DAT records have `:MULTIPLAYER 1`. Events, however, come from every car of control type 5
(contacts `507d60`, tokens `506520`, gates, laps), so player 2 takes part in some of them. Read from the code unless marked live:

| mode | player 2 ... | ends, winner |
|---|---|---|
| OVERTAKE 4 | his place is not counted; **his contacts cost the shared clock time too** | player 1 has the passes: player 1 wins; clock 0: nobody |
| DUEL 5 | `4f23c0`: every car's line crossing in **place 1** is judged, others are ignored. If it is player 2 (or a rival), the banner 0x229 and the race is lost. New rivals are placed ahead of player 1 after each lap he wins: 1, then 2, then 3 (live: beaten 1, 3, 6) | player 1 after three laps finished in place 1, else nobody |
| DRAFTING 6 | **broken in the original (live).** The first target is the car with grid index 1 (`4f1970`, `8e1098` = 1), and with two humans and 4 AI cars that is player 1's own car: at load it becomes an AI car (control 5 -> 1) and is put 0.0366 laps ahead (150 m on BAYAF). Player 1 can only watch; player 2 drives, but contact and draft tests want player 1 as the hunter, so nothing can be won | the clock runs out: nobody |
| RACELINE 7 | only player 1's car on the line fills the charge (`4f37d0`), but **player 2's boost button burns the same charge and boosts his own car** (`50d772` calls `4f3b40`, `4f3b80`, `4f3bf0` for every car of control 5; live: model +0x74 = 2.0 for player 2, 0 for player 1, charge 3.0 -> 2.19). Both holding: it drains twice as fast. The release handler of whichever car does not hold rewrites the bar state each substep, so the bar may show "charged" while the other burns | the **first human over the last line ends it**; winner = the first car, human or AI, that finished in place 1 |
| DRIVING_SKILLS 9 | passes and hits gates into the same counters and clock | first car over the line ends it; winner recorded = player 1, whoever crossed (code); the clock at 0: nobody |
| SECONDS_OUT 10 | collects tokens into the same counter | first car over the line ends it; if no token is missing the winner is **that car** (live: player 2, winner 1); the clock at 0: nobody |
| TIMEATTACK 11 | his laps are compared with the same target | a lap below the target ends it, winner = that car; or the last lap of either car |

The time targets of RACELINE, DRIVING_SKILLS, SECONDS_OUT and TIMEATTACK are those of **player 1's** car (its TIME_CAR_GROUP class can differ from player 2's, e.g. VISOS 28 s and TICKFORD_TS50 32 s on OVAL1F; live: `career-profile_races.py`); OVERTAKE and DRAFTING read the class of the car with grid index 0.
Player 2 drives in full physics, with collisions and catch-up. The mode's HUD callback is called once per view with that view's car: the shared counters appear in both halves; position, lap and lap times are those of the view's own car (DUEL, RACELINE, TIMEATTACK).
Build it this way (shared state, events of both humans) rather than inventing two-player rules.

**Start position in modes 4, 6, 9, 10, 11: both human cars are put on exactly the same spot** (same progress, lateral 0; live in 9, 10 and 11: 0.0, 0.0 and -0.10983 laps on BAYAF). The car-car contact pushes them apart in the first moments of the race and spins them
(live: player 2's car sideways in tyre smoke in front of player 1 one second after GO). In **OVERTAKE** the same contact calls the penalty banner before any HUD view exists
(`4f3090` -> `531e70` reads `[8fcae0]` = 0): **the original crashes** right after loading, "page fault on read access to 000000A4 at 00531EC8" (seen twice, once with nothing but the keyboard from a fresh start). A rebuild must not crash; the plain choice is to ignore the message there and let the
race run (contact cooldown 2 s, penalty on the clock).

What the two halves show (live, 6 or 2 cars, BAYAF):

| mode | upper half | lower half |
|---|---|---|
| RACING, BOOST, ELIMINATION, RELAY | own POSITION (red when it would be eliminated), own LAP, own lap time; BOOST: two bars of own boosts | the same for player 2 |
| DRIVING_SKILLS | `GATES n/m` and `REMAINING` clock | `GATES`, same numbers; **no clock**: its layout position is the upper one for both, so it is drawn twice at the top |
| SECONDS_OUT | `TOKENS NEEDED n` and `REMAINING` | `TOKENS NEEDED`, same number, no clock |
| DUEL | own POSITION (place, at most 2) / 2 (red when not 1st), own LAP, own lap time; both cars on -20 m, lateral -2.5 (player 2) and +2.5 | the same for player 2 |
| RACELINE | own POSITION, LAP, lap time; BOOST bar = the one shared charge; the coloured line on the road in both views | the same, same bar |
| DRAFTING | `VEHICLES LEFT 4`, `REMAINING`, target name, `AHEAD 0ft` (player 1's own car is the target), bar | the same at + 204, no clock |
| TIMEATTACK | `TARGET`, `ATTEMPT n/3`, `TIME` | **nothing but the tachometer**: all these positions are the upper ones for both players, player 2's own values are drawn over player 1's |
| OVERTAKE (live, with the crashing banner call removed) | `CAUGHT 0/23`, below it `CLEAN OVERTAKE 0`, `REMAINING` clock | `CAUGHT` and `CLEAN OVERTAKE`, same numbers, at + 204; no clock |

**Whole races of two players** (`sim-tick_races.py`, both cars driven, original code in the emulator from the loaded race on): `split_out` ELIMINATION, `split_duel`, `split_draft`, `split_line`, `split_relay`, `split_skills`, `split_tokens`, `split_attack` to their end, `split`, `split_boost`,
`rammer_split`, and ten drawn by lot (`r3001` .. `r3035`). The port has every number of every tick and all images of the world the same. In TIMEATTACK each player has a ghost; the ghost of the car at index 0 comes first in the list. (Player 2's ghost wears the letter that his car page leaves, gameflow +0xc0c; if that page was never open, as in a race started by hand, it is 0 and the program ends with "object_3d_id invalid".)

## 6. End, results

`49f120`: outro for every director, then only the view of the **first director in the session's list** stays on (`4ebc60`): from the results on one full-screen view (0,0..640,480) in TV mode instead of two halves (live). It is always **player 2's** view (director 1; the later one is at the front of the list; live: main view of player 1 switched off, player 2's 0,0..640,480 with the TV camera on his car), whoever won.

RACE_RESULTS page 0: mode icon, flags and wreath, mode name, then `PLAYER 1 WINS` 0x20c / `PLAYER 2 WINS` 0x20d (winner index results +0x48), `YOU LOSE` 0x207 if nobody or an AI car won. **Before that: `DNF` 0x21a if the "finished" word of either player is 0** (results +4, +8; `4bdef8`).
**In OVERTAKE, DUEL, DRAFTING, RACELINE, DRIVING_SKILLS, SECONDS_OUT and TIMEATTACK the exe only ever sets player 1's word** (`49c820` called with 0: `4f35c9`, `4f2606`, `4f2179`, `4f3d06`, `4f61a9`, `4f5794`, `4f6848`), so in split screen these modes **always show `DNF`**, also when a winner is recorded
(live in all seven: e.g. DUEL won 1, winner 0; SECONDS_OUT won 1, winner 1; screen `DNF`). `PLAYER n WINS` and `YOU LOSE` exist only for RACING, BOOST, ELIMINATION and RELAY. Original behaviour: copy it.

Page 1 of those modes: the rows of `ui-career.md` 8 twice, under PLAYER 1 and PLAYER 2, with the **shared** values repeated; only place and best lap are per player, and player 2's are never stored (0). Live:
DUEL both `DEFEATED: 6 / 6`, player 1 also `BEST LAP`; RACELINE player 1 `TARGET POSITION: 1ST`, `YOUR POSITION: 1ST`, `BEST LAP`, player 2 `TARGET POSITION: 1ST`, `YOUR POSITION: DNF`; TIMEATTACK both `TARGET TIME`, `BEST LAP`, player 2's 00:00.00; DRAFTING both `TIME REMAINING`, `OPPONENTS DRAFTED: 0 / 5`;
SECONDS_OUT both `TIME REMAINING`, `TOKENS COLLECTED`, `TOKENS NEEDED`; OVERTAKE both `REQUIRED NUMBER OF OVERTAKES`, `NUMBER OF OVERTAKES`, `FINISHING TIME`. The box holds 7 to 8 rows: what does not fit is cut off below (OVERTAKE: player 2's last row; SECONDS_OUT: his last two).

Page 1, live for RACING (box rows 17 high, left column right-aligned at
x 320, right column from 320, no DIFFICULTY row, no TARGET POSITION row):

| y | left | right |
|---|---|---|
| 203 | PLAYER 1 | |
| 220 | YOUR POSITION: | 1ST |
| 237 | BEST LAP: | 00:02.35 |
| 254 | | |
| 271 | PLAYER 2 | |
| 288 | YOUR POSITION: | 2ND |
| 305 | BEST LAP: | 00:03.35 |

Results record of that race (gameflow +0xc44): won 1, finished 1 1, target 0, count 0, humans 2, ... places +0x28 1, +0x2c 2, best laps +0x3c 2.357, +0x40 3.353, winner 0.
Best laps of **both** humans are offered to the record tables under the current profile's name (`4ec810`; modes 1, 3, 5, 11), without showing a table.
RACE_END: VIEW REPLAY, RETRY, EXIT (focus EXIT). A replay shows one view; F1 changes to the other player's car (`camera.md`).

## 7. What is reused unchanged

Physics step, collisions, AI, ghosts (TIMEATTACK, one a player), pause, options. The two humans are ordinary cars of control type 5 with player index 0 / 1 (driver +0x28).

## 8. Network

### 8.1 Screens (flow type 6; the only ones the PC menu reaches)

NET_MENU 0x21 (NTMEN.UI, `4bb3e0`, `4bb5d0`): picture NTMEN; TITLE `NETWORK` 267.0 221.0 640x18 band (95,95,90,255); rows at x 260.9, font 2, left:

| row | y | text | value id | does (`49e9f0`) |
|---|---|---|---|---|
| BUTTON1 | 256.1 | 0x5af `INTERNET` | 0x29 | module 0x4b, address entry |
| BUTTON2 | 283.9 | 0x5b0 `LAN SEARCH` | 0x28 | new search object, module 0x26 -> 0x27 |
| BUTTON3 | 310.0 | 0x376 `CREATE GAME SESSION` | 0x27 | module 0x1e |

BUTTON4 hidden. First focus BUTTON3; BACK icon 227 415, text 258.9 409. ESC -> MULTIPLAYER menu.

NET_CREATE 0x1e and NET_ALTER_SETTINGS 0x1c (NTCRE.UI, `4b9ae0`): TITLE 0x391 `SELECT CREATE SESSION OPTIONS` 0 45 640x18 centred; labels right-aligned to x 324, values at x 328; focus on START.

| row | y | label | values, LEFT / RIGHT |
|---|---|---|---|
| CARTYPE | 72 | 0x381 `VEHICLE CLASS` | enum order (`addons-plugin.md` 5), first OFF-ROAD (3), RIGHT -> PERFORMANCE (4); wraps **1..5** only (`4b9a40`, `4b9a80`); if the track does not allow the class the track moves on to the next allowed one |
| TRACKTYPE | 99 | 0x382 `TRACK` | every track of the database that allows the class (`4b99b0`, `4b99f0`), wrap |
| LAPS | 124 | 0x195 `LAPS` | 1..9, no wrap, start 3 |
| START | 260 | 0x376 `CREATE GAME SESSION` | |

UP/DOWN wrap CARTYPE - TRACKTYPE - LAPS - START. **Enter on a value row only moves the focus to START** (live); Enter on START creates. Collisions (default ON), player slots (public 6) and private slots (0) have code (`4b94b1`: public + private <= 6)
but no visible rows. While creating: message 0x3dc `CREATING SESSION`.

NET_LOBBY 0x20 (NTLOB.UI, `4ba730`), live, host alone:

| object | box | text |
|---|---|---|
| TITLE | 44.1 38.0 640x18, band | 0x387 `LOBBY` |
| INFO_BAR / INFO_BAR2 | 0 66 640x22, black alpha 77 / right column to x 608 | `TRACK : CITY LIMITS - PORT SIDE` / `LAPS : 4` |
| HOST_COMBO_INFO / 2 | 0 88 640x22 / same | `VEHICLE : VINTAGE` / `COLLISIONS : ON` |
| column titles, (51,51,51) | x 90, 310.9, right 608; y 113 | 0x2ae `DRIVER`, 0x1d1 `VEHICLE`, 0x1d4 `STATUS` |
| PLAYER_INFO_BAR_1..6 | y 135 + 33.03 (n - 1), 640x33 | number x 71.1, name x 90, car picture 310.9 (44.1x32.2, GRAPHICS\GAME\MATRIX), status right-aligned at 608 |
| SELECT_CAR_BUTTON / SETTINGS_BUTTON / START_MATCH_BUTTON | 108, y 336 / 360 / 384 | `SELECT CAR` / `SETTINGS` (host only) / `START MATCH` (a client has START at the place of SETTINGS, `4ba870`) |

Status texts: 1 0x38b `SELECT CAR`, 2 0x3f2 `RACING`, 3 0x38a `READY`, 4 0x389 `SETTINGS`, 5 0x3f1 `WAITING`. The driver name is the registry value `Player Name` of `HKLM\Software\Empire Interactive\Ford Racing 3` (15 characters, default `Unnamed Player`), not the profile.
While something is waited for (0x3dc, 0x58a, 0x58b: `4b8860`) the box has no button and its picture comes in red; in front of it, as on the pages SEARCHING and CONNECTING, runs the bar `4cd400`: six pictures `_LOADBR2` / `_LOADBAR` of GRAPHICS\LOADING, centred, y from 0.5587, colour (128,10,0). Its clock goes on by 1/60 **per picture drawn** from -0.05 to 0.75; picture i has t = clamp((clock - i * 0.05) * 2.2222, 0, 1), a = 255 - trunc(255 t); above 100 `_LOADBAR` is drawn where its alpha is above a, else `_LOADBR2` with alpha 2a.
ESC: box 0x40a `Leaving the game now will end this session. Are you sure you want to leave?` (client: 0x56c) YES / NO, focus NO; YES -> message 0x58a `CLOSING GAME SESSION` (client 0x58b `LEAVING SESSION`).
SELECT CAR -> module 0x1d, CAR.UI without the class page; SETTINGS -> 0x1c. START MATCH = status READY.
Leaving the lobby goes to the **main menu** (focus MULTIPLAYER), not back to NETWORK (live). SETTINGS shows the create screen with `ACCEPT` instead of CREATE GAME SESSION, focus on VEHICLE CLASS; ESC returns. SELECT CAR opens the car page of the class at once (title `CHOOSE A VEHICLE`,
pages, C livery) and returns with the new thumbnail. START MATCH alone: the status becomes `READY` and nothing else happens, no message; opening SELECT CAR or SETTINGS sets it back.

(Order, `4321c0`: this computer is row 1, then the others in the order in which they came; so the two sides see different lists. Live. The members' own list `591368` has the newest first: it gives the order of the race record.) The host needs a second READY member: then his own START MATCH starts the loading on both sides at once.
If the host closes, the client is put back into the NETWORK menu (module 0x21; no message was on screen 1 s later).

LAN SEARCH: background, stop-sign picture and `SEARCHING FOR SESSIONS` (0x3dd) for 1.0 s, then box `!` 0x3df `NO SESSIONS FOUND`, OK -> NETWORK menu with the focus on CREATE GAME SESSION (live). With results (live): module 0x28, NTGLI.UI, title 885 `OPTIMATCH` 54.1 46.1 band; on **top** the details of the focused session, 22 high: y 71 `GAME STATUS: WAITING`, y 93 `TRACK: CITY LIMITS - ROUTE 50` and right
`LAPS: 3`, y 115 `VEHICLE: OFF-ROAD` and right `COLLISIONS: ON`; heading text 686 at 80 145 (51,51,51) and two person icons 244 / 259, y 140, 24x24; ten rows from y 163, 22.03 apart, each host name x 80.9 and `1 / 6` (used / total) x 249.1, focused row (255,249,135,77) with black text. Enter joins
(`CONNECTING TO GAME SESSION` 0x553, below it `PLEASE WAIT`, module 0x29) -> lobby. BACK 75 413. **As it is, LAN SEARCH never finds anybody**: the exe does not set SO_BROADCAST (setsockopt is not among its imports), so the system refuses the question to x.x.x.255; no datagram leaves (live, Wine; Windows has the same rule). The port does the same; started with `--broadcast ADDRESS` its LAN SEARCH works. The recordings here are from a question that a patch sent to one address. If the search port 4097 cannot be opened (another copy on the same machine), the exe **stops with a fatal error box** ("Unable to start a network session search").

INTERNET, module 0x4b, SERVR.UI (`4d13c0`, `4d1440`; live, not tried with an address): TITLE 0x477 `ENTER IP ADDRESS AND PORT` -225.9 255 640x18 band, right-aligned; label 0x478 `IP ADDRESS` right-aligned to x 180, y 290; text box 187.0 295.0 408.9x18 (95,95,90,255),
text (206,206,206); CONNECT 0x479 right-aligned to x 395, y 369. UP/DOWN between the two rows; the bar on the address row spans the whole screen with an Enter icon at both ends. **Typing does nothing until Enter is pressed on the address row** (live); then keys go to the box, Backspace deletes, Enter ends the entry (code).
CONNECT with an empty box does nothing. With an address it works (live: digits and full stops typed, Enter, DOWN, Enter -> lobby). The text goes to inet_addr, then gethostbyname, port 2300 (no port is parsed, whatever the title says); module 0x25 shows `CONNECTING TO GAME SESSION`; the address counts as found in the pass after the one that opens it (0x434323), then 0x29 opens. ESC -> NETWORK menu, focus on INTERNET.

### 8.2 Transport (`modules5\network`, 0x4301c0..0x434660; WS2_32; code, and checked against 1700 recorded datagrams of two copies: header, sequence numbers, splitting, types 1, 2, 3, 5, 8, 9, 14, 15. Types 4, 6, 7 and the time-outs: code only)

- **UDP, IPv4, no server service.** Game port 2300 (0x8fc, set by constant `433100`; the registry's `Port Number` is read but not used here); LAN discovery port 4097 (0x1001). Interface (`433120`): the registry's `Interface` if it is found, else the **last** one of the list that is not loopback (every hit overwrites the one before; "up" is not tested; the registry's value may be the name of a computer, 0x4330c0). The port does the same (`fr3-play/src/interfaces.rs`).
  The client's race socket is connected (`connect`) to host:2300 from a free port. The LAN question also leaves from a free port; the answer goes to the asker's address, always port 4097.
- Datagram = 24-byte header + payload (at most 0x300 bytes; longer messages are split into parts):

| off | size | meaning |
|---|---|---|
| 0 | u32 | bit set of the receiver's 32 slots: packets received (acknowledge) |
| 4 | u32 | slots free again (acknowledge released); starts as 0x0000ffff, not 0 |
| 8 | u32 | slots of this sender in use |
| 0xc | u32 | slots of this sender whose acknowledge has been seen |
| 0x10 | u16 | bit 0: message of the network layer itself (1) or of the game (0); bits 1..: slot 0..31, **0xfff = outside the window** (sent once, number 0): types 4, 8, 9, 15 |
| 0x12 | u16 | payload length |
| 0x14 | u8 | type (network layer only) |
| 0x15 | u8 | message number, modulo 256 |
| 0x16, 0x17 | u8, u8 | part, number of parts |

- Window: 32 unacknowledged packets a peer (lowest free slot first); resend after 1.0 s, or 0.1 s once a later packet was acknowledged, then every 0.2 s (`432610`). Delivery in order of message number; one numbering per direction for layer and game messages together, starting at 0. Nothing sent for 0.2 s: keep-alive type 15 (0 bytes).
  Nothing heard for 20 s: peer dropped (host) / session closed (client); the host also drops a peer with more than 64 packets waiting (`430bc0`). A client that leaves waits up to 1.0 s for the host's echo of type 1.
- Network-layer types (`431730`): 1 machine leaves (u32 id) - 2 join request (0xac: id, number of players, players of 0x28 bytes with the name as UTF-16[16]) - 3 join accepted (0x568 bytes: every machine, own new id at +0x564; then the 10 attributes) - 4 refused, full -
  5 host closes (0 bytes) - 6 another machine joined - 7 attributes changed (10 x i32) - 8 discovery question (broadcast to 4097) - 9 discovery answer - 14 slot counts (4 x i32) - 15 keep-alive.
- Join request, live (0xac bytes): u32 0, u32 id 0, u32 players 1, then per player at +0xc: i32 0, i32 0, UTF-16[16] name. Join accepted: eight such records of 0xac, u32 number of machines at +0x560, u32 own new id at +0x564, i32[10] attributes at +0x568: 0x590 bytes, sent as 768 + 656. Then type 14, then the host's PARTICIPANT and STATE.
  The forwarded type 1 carries 24 bytes too many (the header size is counted twice, `431b50`): read only the id.
- Recorded headers (little endian): join request `00000000 ffff0000 01000000 00000000 0100 ac00 02 00 00 01`; second part of the answer `00000000 ffff0000 03000000 00000000 0300 9002 03 00 01 02`; keep-alive `01000000 feff0000 08000000 07000000 ff1f 0000 0f 00 00 01`.
- Discovery answer payload, 0x5c bytes: u32 game port, UTF-16[16] session name (= host's player name), i32[10] attributes, i32[4] slots (public free, public used, private free, private used). A search listens 1.0 s.
- Attributes: 0 track id, 1 class, 2 rating (unused: -1 at creation, `4b9ca9`; 0 once SETTINGS were accepted, from `591dc0`, which nothing writes), 3 collisions on, 4 laps, 9 race running, others 0. The only code that writes attributes is the create / settings screen, and it writes 0 to 9, so the list shows `WAITING` also during a race.
- Star topology: clients only talk to the host, the host forwards.
- Mistakes of the transport, all seen by running the code of up to six computers in the emulator over lossy wires (`multiplayer_sessions.py`): the join table is filled from a static buffer, so records behind the last machine are those of an earlier join; the forwarded types 1 and 6 carry 24 bytes too many; a second copy of a datagram that arrives when its slot has been used again
  loses a message and stops the stream for good (the peer is dropped by the time-outs); a message of exactly n * 768 bytes would announce one part too many (`430390`, ceil of the length * 0.00130208337) and stop the stream, too; a member who has not heard "joined" yet gets game messages of the others and crashes (`493586`, `4922df`, `4923a2`), as do an 11th machine (`4324aa`) and messages after the host is gone (`4927f3`);
  a computer that leaves or falls silent before it was let in is reported with number 0, the host's: his own program loses its player. `deviations.md` tells which of these the port has.
- Only the messages that begin in the first 768 bytes of a pass are read (`4920b1`).

### 8.3 Game messages (`appnet`, 0x491a70..0x493bb0)

The messages of one loop pass are collected per machine (0x4000 bytes; what does not fit is dropped silently, `4927b0`) and sent as **one reliable, ordered packet**, car states included (`492870`; live). Message = f32 session time, u8 type, u8 member id, u16 length, data.

| type | name in the exe | data | sent |
|---|---|---|---|
| 1, 6, 7, 12 | ASSIGN_ID, MEMBERS, NEGOTIATE_ID, PLAYER_RANKINGS | 12: i32 n, i32 id[6], i32 ranking[6] | never (no sender in the exe; 12 has a receiver, `4f6e10`) |
| 2 | INVALIDATE_PARTICIPANTS | - | host, after track or class changed. **Clients ignore it**; the new attributes (network type 7) make each of them take the first car of the class if his own does not fit any more (`492b10`) |
| 3 | PAUSE_RACE | - | a member opens / closes his pause menu; the race goes on for the others, his car becomes a ghost (no contacts; fades by `4e0c00`, comes back by `4e0c50`). Sent at opening and at closing: it toggles. While paused he sends no car state; both copies show his car not solid (live) |
| 4 | LOAD_RACE | - | host, all READY |
| 5 | START_COUNTDOWN | - | host, once its own intro is over (or skipped with Enter) and a car state has come from every member who is racing (`4ec900`, `493620`); the client drops its intro and starts its countdown on receipt |
| 8 | START_POSITION | u32 | host: shuffled places (`492e80`, app random generator `59261c`) |
| 9 | STATE | u32 status 1..5 | every change of status |
| 10 | NETWORK_VARIABLES | 44 bytes, below | own car, as soon as more than 0.125 s have passed since the last one, tested once a loop pass (live at 60 passes/s: every 0.132 s); from loading on, countdown included |
| 11 | PARTICIPANT | u32 car index, u32 livery | car choice |
| 13 | GAMEPLAY_MESSAGE_PER_LAP | i32 lap - 2, f32 lap time, f32 race time, i32 finished | client to host, each lap |
| 14 | GAMEPLAY_MESSAGE_FINISHING_POSITIONS | i32 n, i32 id[6], i32 place[6], f32 race time[6] | host, when someone finishes |
| 15 | GAMEPLAY_MESSAGE_END_RACE | - | host, **only to the member who has just finished**, together with type 14: he goes to his results while the others race on (live) |

Recorded (type, member, data): client READY `9, 1, 03000000`; host's start `8, 1, 01000000` + `8, 0, 00000000` + `4, 0, -`; end of lap 1 `13, 1, 00000000 04c2b63f 063fbb41 00000000`; end of lap 3 `13, 1, 02000000 7ee3fc3f 53c2db41 01000000`; places
`14, 0, 02000000 | 00000000 01000000 0 0 0 0 | 01000000 02000000 0 0 0 0 | c2fd8741 53c2db41 0 0 0 0`; a car state `feb3aff8 10c8cf96 13b04e96 08fc0f00 3301 b700 b600 ef04 a3a81c43 9a0ef741 b481fd42 24f50bbc 00000000` (position 156.66, 30.88, 126.75, 1263 rpm, progress -0.00854).

Types 9 and 11 are forwarded by the host to all others, 3 and 10 to all others who are racing.

Car state (car data +0x12c, written `4ded30`, used `4dee80`): +0 u32 packed rotation; +4, +8, +0xc u32 packed directions and +0x10, +0x12, +0x14 u16 lengths (0..112, 0..80, 0..20000) of the velocity (car +0x54), acceleration (body +0x620) and angular momentum (body +0x4e0);
+0x16 u16 rpm; +0x18 f32[3] position; +0x24 f32 progress in laps; +0x28 u8 brake, +0x29 u8 throttle, +0x2a i8 gear, +0x2b i8 steering.
The receiver sets speed, rpm, gear and pedals at once, keeps the difference between the drawn and the new pose (+0x198) and fades it out while the car is simulated on with the last pedals (control type 3).
Its steering (0x4e0950) stays 0 as long as the last report steers to the other side than the one before: limits 0..1 after a positive one, -1..0 after a negative one, -1..1 after 0 (`multiplayer_pedals.py`).
Packing (`multiplayer_pack.py`, all conversions truncate): direction = unit vector, `q = trunc((c + 1) * 0.5 * N)`, x in bits 31..21 (N = 2047), y in bits 20..11 (N = 1023), z in bits 10..0 (N = 2047); back `c = q / N * 2 - 1`, then normalised. Length `trunc((|v| - lo) / (hi - lo) * 65535)`.
Rotation: three Euler angles, yaw `(a + pi) / 2pi * 2047` in bits 31..21, pitch `(a + pi/2) / pi * 1023` in bits 20..11, roll as yaw in bits 10..0.

| input | packed | back |
|---|---|---|
| vector (1, 0, 0), 0..112 | ffeffbff, 585 | 0.9997705, -0.0009773513, -0.0004884077 |
| (30, 0.5, -12) | f6b03a83, 18908 | 29.9919, 0.4740369, -12.01887 |
| (0.1, 0.2, 0.3) | a2388734, 218 | 0.0996621, 0.1986925, 0.2989864 |
| rotation identity | 7feffbff | forward (-0.0015, -0.0015, 1.0) |
| yaw 0.5 / pitch 0.3 / roll 0.2 alone | 944ffbff / 7fecebff / 7feffbbe | |

Host states (`591354`): 1 waiting for connection id / lobby: START when every client is READY, the host too, and there are at least 2 members -> 2 send places and LOAD_RACE (if a menu change is running: status WAITING, back to 1) -> 3 load, status RACING when loaded, all other cars inactive -> 4 wait for one car state from every client -> 5 send own -> 6 race.
Client (`591350`): 1 -> 3 lobby, until LOAD_RACE -> 4 load -> 5 -> 6 send first state -> 7 wait for the host's -> 8 race. 2 is never reached; behind a race it is 3 again.

### 8.4 Network race rules

`modes-special.md` 8. In addition: 2..6 humans, one per PC, **no AI cars**, always RACING; the car index of the class chosen by the host; the pause menu is CONTINUE, OPTIONS, END RACE (**no RESTART, no RACE RULES**; live, for the host too); collisions per attribute 3 (off: no car-car contact, and the other cars are drawn at opacity
`clamp(d * d / 16, 0.2, 1)`, d = metres from the own car, so opaque from 4 m on; `4de110`: `42bac0` returns the **squared** distance, factor is the f64 0.0625 at `55d2ac`).

- **Driver names** (`51bb20`, live): every other member's car carries its driver's name, font 3, (224,224,224), on a black plate. Anchor = car centre + 1.05 * body height along the up axis, projected to the screen: (x, y). Width of half the car there: `W = |X(anchor + 1.5 * box[+4] along world x) - x|`, at least 1;
  `r = W / textwidth - 0.025`; opacity `a = clamp(r * 13.3333, 0, 1)`, scale `k = clamp(r, 1, 5)`: near cars have big names, far ones fade out. Text left `x - textwidth * k / 2`, top `y - lineheight * k`, alpha trunc(255 a); plate from (left - 3k - 1, top + 2.5k - 1) to (left + textwidth * k + 3k + 1, top + lineheight * k - 3k + 1), alpha trunc(192 a). Far names are drawn first. The car that the view follows comes last, whatever its distance (0x4d4f60), and has none when the camera hides it (0x4d4f00: director +0xcc = 0); that is seen only when a view follows the car of another computer. The text always goes through the scaling (0x40e880), so it is filtered also at k = 1 (`render-effects-2d_draws.py tags`: 640x480 and 1920x1080).
- HUD: POSITION n / members who are racing, LAP, lap time, track map as with one player.
- **Everybody's race ends at his own finish** (or END RACE, with a question): his results appear at once, the others race on. The host also stops 90 s after the first finisher (`4f6a00`, code).
- Results: emblem page mode name + `WON` (place 1) / `LOST`; page 1 only the list `place  name` of the members with a time, no other rows; it is filled in as others finish. Enter -> loading -> lobby (0x20), status WAITING; the others stay `RACING` in the list until they are back. The same session can start the next race (live).
- **Pause menu and the end of the race** (`multiplayer_ends.py time`, live). When the host's 90 s run out behind his pause menu, or type 15 comes there, `49f120` ends the race: stage 0x10, module 0x3a. But the menu's
  state is still "open", so RACE RESULTS never opens, and `4e6210` takes the topmost set of keys off, which is that of the menu: CONTINUE, OPTIONS, END RACE stay on the screen over the TV cameras and no key works any more, for good. The others wait in their results as usual.
- **Loss of the window's focus** (`499eb0` -> `49ef30`, not `49f1c0`; `multiplayer_ends.py focus`, live). The race stands still on this computer only (time scale 0) behind the pause menu; nothing is told, the reports go on (tested once a pass), so the others see a solid car that stands
  (its speed is that of the last tick). CONTINUE then calls `49f2b0`, which does not touch the time: the race stands for good, and the PAUSE message makes the car a ghost for the others.
- The countdown message (type 5) skips the intro only if one still runs (`4eb890`), and installs the driving keys (`4ecc10`): a client has none before.
- While something loads, the network layer stands still: `49a8e0` and `49c360` store `4302a0` and `491b40` as callbacks in 0x583ca8, 0x58cfc8 and 0x58cfcc, but nothing reads them. A pass with the skip flag (`5917bc`: after loading, and others) updates the network layer, not the game (`49a59b`).
- Someone who leaves (type 1) disappears from the lobby list; in a race his car is taken off the track (code). The leaver lands in the main menu.
- Profile: +0x0c8 [place - 1] += 1 for places 1 to 3 (live). The exe also computes ranking points (`4a22c0`): `new = own + 1 + b + sum of G over the b members placed behind`, G by (his ranking - own): >= 250 6, >= 200 5, >= 150 4, >= 100 3, >= 50 2, >= -100 1, less 0. All rankings are -1 here, and **the result is thrown away**
  (`8d9850` is never read, profile +0x0c4 stays 0; live 2 for the winner of two, 0 for the loser). Leave it out.

## 9. Practical advice for the rebuild

- Split screen is a loop over views: camera, visible cars, reflection, shadows, fades and HUD state need one instance per player; everything else is shared. Keep the simulation step single.
- Browser build: split screen works with one keyboard and up to two pads. The network part does not (no UDP); hide or disable NETWORK there and say so.
- Native network play: `fr3-net` with the pages in `fr3-ui/src/screens/network` and `fr3-play/src/gameflow/network.rs`. Checked against the running original by `multiplayer_live.py` (one computer each way, and two originals as guests of the port; INTERNET and LAN, race, pause, results, second visit of the lobby, leaving, closing, killing): both see the same members, cars, grid places, positions on the grid (0.0000 m apart),
  pauses (the car is not solid on both sides), tables (places and times equal to the bit); both send a report every 0.1320 s of session time; both give the other up after 20.0 s. Under Wine a host on this machine holds the ports 2300 and 4097 for all addresses, so a LAN search needs a network namespace of its own for one of the two.
- Do not build quick match, scoreboards, friends, voice or the server list: Xbox Live leftovers, unreachable.

## 10. Not determined

- More than two network members, refusal when full, settings changed by the host while others are in the lobby, packet loss and resending, a member lost: only the code of two to six computers in the emulator (`multiplayer_sessions.py`, 120 sessions by lot); at most three running games (`multiplayer_live.py three`), one of them the port. The time-out of 20 s was seen live, the 90 s only in the emulator.
- UNVERIFIED: DRIVING_SKILLS ended by player 2 crossing the line (only its end by the clock was seen; SECONDS_OUT is ended by him, `sim-tick_races.py split_tokens_two`); contact of player 2 costing OVERTAKE time (code; the crash shows that contacts of two humans arrive there).
- Whether a message box flashes on a client when the host closes (nothing after 1 s).
- Player 2 on a pad (PAUSE, module 0x36) was not tried; no pad in the harness.
- What the retail RULES.DAT had for `:MULTIPLAYER` (the shipped mod has 1 for all; the help text speaks of "probably four different race types": the four modes with working results in section 6 would fit, but that is a guess).
