# Special modes: OVERTAKE, DRAFTING, RACELINE, RELAY, DRIVING_SKILLS, SECONDS_OUT (and the network race)

Companion of `modes-standard.md`: the mode table, rules file, event queue, lap trigger, positions, shared helpers (`next_lap`, `best_lap`,
`take_out`, `put_in`, `hand_over`) and car fields are defined there and used here by the same names. There are no other modes in the exe
(no "gold rush": the strings HILL CLIMB, TUG OF WAR, SLEDGE DRAG, HEAD START, PLAYGROUND exist only in the language files).

Evidence: raw disassembly; "EMU" = the original callbacks run offline by `scripts/reference/probes/modes-special_emu.py` with the live x87 control
word 0x1e7f (**all arithmetic truncates**, float to int too), `modes-special_order.py` (real event queue) and `modes-special_draft.py` (real slipstream code); "LIVE" = the running game, `probes/modes-special_live.py` and `modes-special_live2.py` (a rewritten QRACE_1.DAT).
The ASI plugin patches none of these callbacks except the drawing scale of the flying +1 / -1 sprites.

## 1. Shared mechanics

T = `[0x8e3550]`, frame time. All mode clocks run in the per-frame callback (event 7), which only runs in race state 3: **clocks start at GO** and keep running to 0.

### 1.1 Order inside one frame
Physics substeps come first (they queue 13 gate / relay trigger, 12 draft, 9 contact, 8 lap), then the mode's queue is run once, then cones, tokens (0x506520, event 10) and the new race order. Event 10 is therefore handled on the **next** frame.
Events are dispatched in **descending** type (0x4f00b0, stable insertion sort; EMU through the real queue): **13 gate, 12 draft, 11 cone (no mode uses it), 10 token, 9 contact, 8 lap, 7 tick**. The tick is the last thing of a frame.
An event 5 (race over) sent by any callback is appended and handled after the tick of the **same frame**; then the queue is emptied (a second event 5 is lost). Consequences:
- a lap crossing in the frame in which the clock would reach 0 comes before the clock step: SKILLS / SECONDS_OUT are won (the "OUT OF TIME!" banner is still shown; EMU);
- DRAFTING: draft and contact act before the pauses and the clock are stepped; RELAY: a draft event is used by the tick of the same frame;
- OVERTAKE: a contact sets streak 0 and the 2 s cooldown before the passes of that frame are counted, so a pass in the frame of a contact raises the count but not the streak (EMU).

The car list which the draft test and the AI neighbour search walk is ordered by **lap fraction** (car+0x68, descending), not by race place (0x4dd2c0: only its first sort reorders the list).

### 1.2 Tuning tables (0x523ab0 load, 0x523f80 lookup)
`DATA/ASCII/TUNING/*.DAT`: `:TRACK name`, then `:CAR_GROUP_TYPE class  EASY MEDIUM HARD`. Classes: 1 CLASSIC, 2 MODERN, 3 OFFROAD, 4 PERFORMANCE, 5 VINTAGE (enum 0x590a98).
Lookup `value(track name, class, difficulty 1..3)`, track by case-insensitive name. The plugin's cars also have classes 6 HIGH_PERFORMANCE and 7 RALLY, which have no rows: **the plugin reads class 6 as 4 PERFORMANCE and 7 as 3 OFFROAD** in this lookup and in the TIME targets (`addons-plugin.md`, tables via 0x523f80). COBRA for example has +0x154 = 6 and +0x158 = 4 (EMU). No default for a missing track (it would read address 0).

| file | getter | used by | class field of the car | effect |
|---|---|---|---|---|
| OT_TIME | 0x523f00 | OVERTAKE | +0x154 CAR_GROUP | clock, s |
| OTSPC1 | 0x523f20 | OVERTAKE | +0x154 | start spacing, m |
| OTSPC2 | 0x523f40 | OVERTAKE | +0x154 | distance ahead of the leader for a recycled car, m |
| OTLIMIT | 0x523f60 | OVERTAKE | +0x154 | overtakes needed |
| OTMOD | 0x523ee0 | AI, mode 4 | +0x154 of the head of the participant list (below) | blocking strength (section 2.5) |
| DRTIME | 0x523ec0 | DRAFTING | +0x154 | start clock; value <= 0 means **90** |
| SECONDS | 0x523e20 | SECONDS_OUT | **+0x158 TIME_CAR_GROUP** | multiplies the time |
| SKILLS | 0x523e40 | DRIVING_SKILLS | **+0x158** | multiplies the time |
| AIMOD | 0x523e60 | AI, modes 1, 2, 3, 5, 8 | +0x154 | AI level: replaces GAMEDATA CAR_BASE_DIFFICULTY_LEVEL when not 0 (0x4df860) |
| RLMOD, DRMOD | 0x523e80, 0x523ea0 | AI, modes 7 and 6 | +0x154 | base term of the AI engine power (`ai-driver.md` 4), replaces GAMEDATA's AI_RACELINE_POWER_BOOST / AI_DRAFTING_POWER_MODIFIER when not 0 |

**Class of the AI tables** (AIMOD, RLMOD, DRMOD, OTMOD): 0x49f65d passes +0x154 of the car at the *head of the participant list*, before the grid is sorted: the participant added last, normally a rival. RESTART and RETRY do it again with the sorted list: then it is the car on pole.
It differs from the player's class only in races with mixed classes (some race files). For modes 9, 10, 11 the value is the last number of GAMEDATA.DAT, HARD's AI_RACELINE_POWER_BOOST 0.45 (every number is stored in the same variable, 0x4ec2ec; seen in three live races).

The AI value is chosen at session start (0x4ec300) into session +0x6c. Three functions read it: 0x4df860 (skill, modes 1, 2, 3, 5, 8), 0x4eaae0 (blocking, mode 4) and 0x4e0cd0 (engine power, modes 6 and 7: `[session+0xc0+level*0x48]`
DRAFTING or `+0xc4` RACELINE power, replaced by +0x6c when that is not 0; read at 0x4e0d2e, 0x4e0eb6, 0x4e0d4a). In modes 6 and 7 the AI *level* is GAMEDATA's `CAR_BASE_DIFFICULTY_LEVEL` for the difficulty.
AI level (0x4df860), car + 0x204 = clamp(base + (grid index * 0.2 * spread - 0.5 * spread), 0, 1), spread = CAR_DIFFICULTY_LEVEL_SPREAD.

`DIFFMULT/*.DAT` (0x4d1600, lookup 0x4d1700(mode, difficulty, n)):

| | EASY | MEDIUM | HARD |
|---|---|---|---|
| SECONDS_OUT k1, k2 | 1.55, 0.7 | 1.4, 0.8 | 1.3, 0.9 |
| DRIVING_SKILLS k1, k2, k3 | 1.3, 0.75, 0.0 | 1.15, 0.9, 0.0 | 1.1, 1.0, 0.0 |

`BASE(d)` below = the TIME.DAT target of the track for the car's +0x158 class at difficulty d (0x4d1910; whole seconds, modes-standard section 10). SECONDS_OUT always uses **BASE(3) = HARD**, DRIVING_SKILLS uses the race's difficulty.
JAPAF, classes 1..5, d = 1, 2, 3 (EMU): 114 106 103 / 106 98 95 / 111 103 100 / 94 87 85 / 169 157 153.

### 1.3 Placing a car (`put_in` 0x4f1270 -> 0x4f1400; relay's copy 0x4f4b80)
put_in(player, id, d laps, fade): finds the car whose participant id is `id`; u = frac(player lap position + d), progress = player progress + d.
Lateral: **0 if d < -0.01 or d > 0.00999999978 laps; else 2.0 m on the side away from the player** (player's lateral offset car+0x100 + car+0x104 >= 0 gives -2.0, < 0 gives +2.0).
So a car put within 1% of a lap of the player stands to one side; further away it stands on the **road centre** (lateral is measured from the centre, not from the racing line; LIVE 0.0).
speed = min(wanted speed, corner speed 0x4e8660 at u, corner speed at u + 1.5 * wanted / length); formula in `ai-driver.md` section 5, with the grip value 0x4e1500 taken from the **anchor** car (the `player` argument) and stored in the placed car's +0x108. Direction: from the centre-line point at u to the one 50 m on (0x5293a0). The placement resets the model, including the boost +0x74. Super start: re-armed if the model had one.
Then car_activate 0x4f0b40: visible, control type 1, collisions on, +0x1f4 = 0; fade flag: alpha 0 -> 1 over 2.0 s; no fade: alpha 1 at once.
Wanted speed = the player's current speed (0 on the grid).

take_out(car, s): control 1/2 -> 2, 5/6 -> 6, +0x1f4 = -2, collisions off, model reset; alpha 1 -> 0 over s seconds, then hidden (s <= 0.1: hidden at once).

**Order of the opponents**: participant id 0 is the human, ids 1, 2, ... count the opponents from the **last one listed** in the race file to the first (0x5261b0 turns the list round). LIVE, file order FR500, FR100, MUSTANG_GTR, GT90, VISOS: DRAFTING gives VISOS first (id 1) and FR500 last (id 5); OVERTAKE puts VISOS nearest and FR500 farthest. For generated fields the same code runs (UNVERIFIED live).

### 1.4 Draft event (12)
Sent from the aerodynamics step 0x511290 on **substep 0 only** (once per frame), for a car with control 1 or 5 whose strength is > 0:
the car list is walked from this car towards larger lap fractions, nearest first, **without wrapping at the start line**; the first car that passes every test is the target. It must have greater progress (a lapped car gives nothing, a lapping car does). No filter on hidden, faded or "out" (+0x1f4 = -2) cars.
g = metres from this car's reference point to the target's along the track (progress difference, modulo the length); dx = |lateral offset difference| (car+0x100 + car+0x104).
**While the start line lies between the two cars there is no slipstream at all** (EMU: player u 0.998, target 0.002: 0; both past the line: 1).
A candidate fails if g >= 45 or dx > 2. `strength = (g <= 22.5 ? 1 : 1 - clamp((g - 22.5) * 0.0444444455, 0, 1)) * clamp(1 - 0.5 * dx, 0, 1)`.
EMU: g 5 -> 1, 22.5 -> 1, 30 -> 0.66667, 39.375 -> 0.25001, 44.9 -> 0.00445, 45.1 -> 0 (dx 0); g 10: dx 1 -> 0.5, 1.5 -> 0.25, 1.99 -> 0.005; g 30, dx 1 -> 0.33333.
Reference points, not bumpers. No speed condition. Not sent while the body is inactive (body byte +2). (Strength has no effect on the car itself: drag, speed and power do not read it, `car-tyres-suspension.md` 13.)

### 1.5 Slipstream screen effect 0x4f2000(car)
Only while the car is player controlled (type 5) and not in the attract demo. a = clamp(ve4 * 0.0500000007, 0, 1); b = a * (strength - 0.25) * 1.33333337. b <= 0: effect off; else on with intensity clamp(b, 0.1, 1), colour `[0x5b1cf4]`.
ve4 = model+0xe4, strength = model+0xe8. DRAFTING calls it every frame for the player; RELAY only in frames where the runner drafts its partner (otherwise off). Off at the end of the race. Drawing (0x51b630): `effects.md` section 10.

### 1.6 Target marker (0x51bfd0; filter 0x4dd7a0)
In DRAFTING the current target, in RELAY the partner waiting for the viewer's car, carries a camera-facing 1 m x 1 m sprite `CAR_DRAFT_ICON` (white):
left/right = x -+ 0.5 m, bottom = y + 2 sin(pi * p), top = bottom + 1, anchored at the car's centre + 1.05 * its body height value (box +0xc) along the car's up axis; p = +0x130 of the car's slot in the views (0x8f4680 + 0x13c n; not of the car data), a phase falling from 1 to 0 and wrapping (0x514c84: p -= dt; while p < 0: p += 1), so one 0..2 m bounce per second.
Alpha = 255 * (1 - clamp((distance - 50) * 0.00666666683, 0, 1)): full up to 50 m, gone at 200 m. Only for the view of a car that a human still drives (control 5), so not in the attract demo, and not while a replay plays (0x524680 = 3).
(Two-player split screen marks the other human's car the same way with `CAR_PLAYER_ICON`, bottom = y, no bounce.)

### 1.7 Mode intro speech (0x51d9c0)
DRAFTING 0x3f DRAFT_INTRO, RACELINE 0x6a RACELINE_INTRO, DRIVING_SKILLS 0x4c, SECONDS_OUT 0x6f; **no intro speech in any other mode**.
Sounds: 3 BOOST_EMPTY, 4 BOOST_ON, 0xa NEGATIVE, 0xb POSITIVE (table 0x594bb8). Speech ids are those of table 0x590ef8.

### 1.8 Messages
- `banner(text)` 0x531e70: one line, unrolls horizontally in 0.25 s, stays 1.5 s, closes in 0.25 s. In modes 6 and 8 it stands 50 units lower.
- `banner2(title, text)` 0x532090: the two-line version; **60** units lower, in mode 6 only.
- `bonus(text, follow)` 0x531b70: the praise word on a panel slides **down from above the top edge** (0.333 s, then 10 units back up in 0.1 s), flashes for 5 s and leaves the same way (0.1 s + 0.33 s); after the first 0.433 s it calls `follow`, two lines for 5 s: OVERTAKE 0x531d30 = `TXT_INRACE_OVERTAKE_BONUS_TITLE` "OVERTAKE BONUS" + "+5 SECONDS";
  SKILLS 0x531dd0 = `TXT_INRACE_DRIVING_CLEAN_SECTION` "CLEAN SECTION" + "+3 SECONDS" (`TXT_INRACE_OVERTAKE_SECONDS`). Exact positions: `hud.md` 9.5.
- Text wording: from the language file in use (EN and US differ, e.g. "AUTOMATIC BATON CHANGE ACTIVATED..." / "BAD BATON CHANGE"). Use the ids. EN strings are quoted below.
- HUD colours (ARGB): green 0x8fc2cc = ff06ae06, red 0x8fc2ac = ff9b1734, orange 0x8fc2b4 = ffd3600e, yellow 0x8fc2a4 = fffff987, dark 0x8fc2bc = ff323232, text 0x8fc2c4 = ffdcdcdc, blue 0x8fc2c0 = ff8bbaca, panel 0x8fc2b8 = 80000000.

### 1.9 Result fields (gameflow +0xc44 = R; setters 0x49c810..0x49c950)
R+0 won (winner exists and is a human) - R+4 "finished" - R+0xc needed - R+0x10 done - R+0x14 humans - R+0x18 gates hit - R+0x1c gates missed / tokens needed - R+0x20 gates passed / tokens collected -
R+0x24 combos - R+0x28 position - R+0x30 time left - R+0x34 time limit - R+0x3c best lap - R+0x48 winner's player index.
None of the modes in this document offers a lap to the track records (0x4ec810 is not called), except the network race.

## 2. OVERTAKE (state 0x8e1220, init 0x4f2d10)

| addr | meaning |
|---|---|
| +0x00 0x8e1220 | finished |
| 0x8e1224 | count of overtakes |
| 0x8e1228 | needed = trunc(OTLIMIT) |
| 0x8e1230 | clean streak |
| 0x8e1234 | cars fading out ("recycling") |
| 0x8e1238 | cars (6) |
| 0x8e123c | clock |
| 0x8e1240 | penalty cooldown |
| 0x8e1244 / 48 | OTSPC1 / OTSPC2 |
| 0x8e124c | winner |
| 0x8e1250 | player; 0x8e1250 + 4 * p = car in position p, rebuilt every frame |

### 2.1 Start
Player at +0.0001 m, lateral 0. All AI cars are taken out and put back in ahead: walk the session's car list with a running index i from 0, **the player occupies index 0**; for each AI car
`dist += (i + 1) * OTSPC1 / length` and put_in(dist, no fade). (The code sets model boost +0x74 = -0.5 just before, but the placement clears it: **no effect**; EMU and LIVE 0 at GO.) So with spacing S the rivals stand **2 S, 5 S, 9 S, 14 S, 20 S** ahead (gaps 2 S, 3 S, 4 S, 5 S, 6 S).
LIVE, JAPAF, S = 25, EASY (needed 20, clock 100): 52.2, 127.2, 227.5, 352.2, 502.6 m a moment after GO (they already roll). LIVE, OVAL1F, S = 25, at GO: 50.0, 125.1, 225.0, 349.9, 500.1 m, lateral 0, speed still about 1 m/s. Nearest gets lateral -+2 m only if 2 S/length <= 0.01.

### 2.2 Tick 0x4f2ee0
(Contacts of this frame have already been handled, 1.1.)
1. cooldown > 0: cooldown = clamp(cooldown - T, 0, 2).
2. Rebuild the position array from +0x1d8 (last frame's positions).
3. If player position p <= cars - 1 - recycling: count_passes; then if count == needed: winner = player, finished = 1, event 5.
4. clock = clamp(clock - T, 0, **180**). If 0: finished = 1, event 5. **No "OUT OF TIME" banner** here; no winner, so lost (unless step 3 won in this frame).

count_passes 0x4f3220: `while p < cars - recycling:` take c = the car in position p + 1 (**the same car on every pass of the loop**, also when several were passed in one frame):
- c is made non-solid (body byte +3 = 0);
- if `needed - cars >= count` (count before this overtake): fade c out over 1.0 s, then recycle it (2.4); else +0x1f4 = -2 and fade out over 1.0 s, then remove it for good;
- count++, recycling++;
- if the cooldown is 0: streak++, and at streak 4, 8, 12, 16, 20, 24: bonus message, clock += **5.0** (limited to 180 by the next tick), speech:

| streak | text | speech |
|---|---|---|
| 4 | TXT_INRACE_OVERTAKE_GOOD "GOOD!" | 0x41 |
| 8 | ..._AWESOME "AWESOME!" | 0x43 |
| 12 | ..._SUPERB "SUPERB!" | 0x45 |
| 16 | ..._EXCEPTIONAL "EXCEPTIONAL!" | 0x47 |
| 20 | ..._GODLIKE "SENSATIONAL!" | 0x4a |
| 24 | ..._PERFECT "PERFECT!!!" | 0x4b |

After the loop: sound 0xb. An overtake is thus "a car is behind the player that was not yet counted", judged by race position, not by the pass itself; a counted car cannot count again until it is recycled, and an
AI passing the player back during its fade does nothing.
LIVE (OVAL1F, player moved in front of the nearest rival): count 1, recycling 1, streak 1; 2.2 s of wall time later the rival is 75 m ahead of the leader and recycling is 0.

### 2.3 Contact 0x4f3090 (event 9: the player's car touches any car, every substep of contact, no force threshold; not the cars that are fading, they are not solid)
streak = 0 (always, for a contact of any human's car). If the cooldown is 0: penalty 1 s (EASY), 3 s (MEDIUM), 5 s (HARD) off the clock; banner "COLLISION PENALTY... -1 SECOND" / "-3 SECONDS" / "-5 SECONDS"
(format "%s -%d " + unit, texts 0x31b, 0x30e / 0x30f); cooldown = 2.0; sound 0xa. LIVE, EASY: clock -1, streak 1 -> 0, cooldown counting down from 2.
The clock may go below 0 here; the tick of the same frame then ends the race. During the 2 s, contacts cost nothing and overtakes count but do not raise the streak.

### 2.4 Recycle 0x4f3480
Placed OTSPC2 metres in front of the car that is **first** at that moment (position 1), at that car's speed (corner-limited as 1.3), lateral 0 (or -+2 m opposite the leader if within 1% of a lap),
alpha 0 -> 1 over 1.0 s, then solid again; recycling--.
EMU: leader at 1.5 laps, 30 m/s, S2 = 75: placed at +75.001 m, 30 m/s.

### 2.5 AI 0x4eaae0 (runs after the normal intention step, every AI tick)
B = the next car behind this one **on the road** (next in the lap-fraction list, from the last car round to the first). If B is the player and |gap| < 200 m:
```
w = 0.5 * min(track width at both cars' segments) - 0.5 * own car width
if |player lateral| < w:  L = player lateral - own lateral
    v = clamp(own speed, 10, 30); q = (v - 10) * 0.05
    cap = |q * q * OTMOD * L| ; steer offset = clamp(L, -cap, cap)
else keep the normal steer offset
```
Always: **target speed = 30.0 m/s**; car+0xe4 = max(7.0, car+0xe4 * AI_OVERTAKE_POWER_MODIFIER); output +0x10 = 0. So every rival drives at most 30 m/s (LIVE 27..30) and moves over toward the player's line, more the faster it goes and the higher OTMOD.

### 2.6 End
Laps do not matter: no lap callback, the lap counter and number of laps are never tested. Won: count == needed. Results rows: REQUIRED NUMBER OF OVERTAKES: needed; NUMBER OF OVERTAKES: count (both labels are literals in the exe, not translated); FINISHING TIME: clock left.
HUD (0x4f35f0): CAUGHT count/needed (text 0x2ff); CLEAN / OVERTAKE streak panel (0x530a20); REMAINING clock (0x32e).

EMU, HARD, 25 needed: 5 s bonus at streaks 4, 8, 12, 16, 20; overtakes 1..20 recycle, 21..25 remove; event 5 at 25, won.
Two cars passed in one frame: count +2, recycling +2, both fades on the same car.

## 3. DRAFTING (state 0x8e1080, init 0x4f1970)

| addr | meaning |
|---|---|
| 0x8e1080 | finished |
| 0x8e1084 | "draft continues" flag |
| 0x8e1090 | caught |
| 0x8e1094 | cars |
| 0x8e1098 | participant id of the current target |
| 0x8e109c | extension: EASY 35, MEDIUM 30, HARD 25 s |
| 0x8e10a0 | clock (DRTIME, or 90) |
| 0x8e10b0 | bar, seconds, 4.0 full |
| 0x8e10b4 | contact cooldown |
| 0x8e10b8 | pause after a catch |
| 0x8e10fc / 1100 / 1104 | winner / target / player |

Start: player at 0 m; all AI taken out; **one opponent at a time**: id 1 put 150 m ahead, no fade.
LIVE: 150.3 m at GO.

Tick 0x4f1b30: pause = clamp(pause - T, 0, 1); cooldown likewise; clock = clamp(clock - T, 0, 100000). Clock 0: banner `TXT_GAME_COMMENTS_TIME` "OUT OF TIME!", finished = 1, event 5: lost. Then the slipstream effect 1.5.

Draft event 0x4f1da0(car, target, strength):
```
if finished: return
if pause != 0: flag = 0; return                      # any car's event
if car != player or target != current: return
if |progress difference| < 0.1 lap and flag and strength >= 0.25:
    bar -= T
    if bar <= 0: catch
flag = 1
```
(the first event of the race and the first after each pause only set the flag). The bar also stands still while the start line is between the two cars (1.4). **The bar does not refill when the player drops back**: it keeps its value; only contact raises it.
strength >= 0.25 means g <= 39.375 m at dx = 0, and dx <= 1.5 m at g <= 22.5.

Contact 0x4f1cf0 (event 9, player and current target): if cooldown == 0: cooldown = 1.0; bar = clamp(bar + 1.0, 0, 4.0); sound 0xa. No time penalty, no message.

Catch: take_out(target, 0.25 s); caught++; id++; next = put_in(player, id, 150 m, fade in 2 s);
- none left: pause = 1, finished = 1, winner = player, event 5: won; sound 0xb. No extension, no message (the bar is left at 0 or just below);
- else: banner2 `TXT_INRACE_TIME_EXTENSION` "TIME EXTENSION!" / "+35 SECONDS"; speech 0x5d; clock += extension; bar = 4; pause = 1; speech 0x5d again (both calls are made for catches 1..4); sound 0xb.

Rival AI: the ordinary one with GAMEDATA level. Laps do not matter.
Results rows: TIME REMAINING clock; OPPONENTS DRAFTED caught / 5. HUD 0x4f21b0: VEHICLES LEFT (5 - caught); the target's name; "AHEAD 476ft" / "BEHIND ..." line refreshed once per second (0x4f0f10);
bar(value, 4.0) in red ff9b1734, at least 2% long while > 0; REMAINING clock.
Gap text: metres = max(0, |progress difference| * length - half the sum of the two car lengths), truncated; times 3.28083992 in feet unless the profile uses metric; BEHIND when the target's progress is lower.

EMU (T = 0.016): strength 0.3, 0.3, 0.24, 0.3 -> bar 4, 3.984, 3.984, 3.968; 250 draft frames empty a full bar.
Through the real queue with a draft event of 0.5 in every frame from frame 1, EASY, 30 s: catches in frames 251, 564, 877, 1190, 1503 (then every 313 = 63 pause + 250); clock after those frames 60.984, 90.975, 120.965, 150.955, 145.945 with pause 0.984; won at the fifth, no extension there.
LIVE, OVAL1F, EASY, the player's car held 9 m behind each target: five catches, clock 60.708 after the first, 140.756 at the end; result won 1, needed 5, done 5, time left 140.756; no banner, then the DRAFTING / WON emblem. The arrow marker stands over the target, white streaks run in from the screen edges, target line "'03 VISOS" / "AHEAD 14ft".

## 4. RACELINE (state 0x8e1280, init 0x4f3630)

Six cars on the standard grid; laps as chosen. The racing line is drawn on the road for this mode (session +0x54 = 1), base colour red ff9b1734.
BASE(3) * 1.5 / 1.4 / 1.2 (EASY / MEDIUM / HARD) is computed into 0x8e12a4 and never used.

| addr | meaning |
|---|---|
| 0x8e1280 | charging this frame |
| 0x8e1284 | on the line |
| 0x8e1298 / 9c | player car width (car record+0x194 +0x4c) / length (+0x54) |
| 0x8e12a0 | charge, seconds of boost, 0..5 |
| 0x8e12a8 | colour timer 0..0.25 |
| 0x897188 | colour of the line (set by 0x467f00; not in the block) |
| 0x8e12b0 | bar state: 1 has charge, 2 burning, 3 empty, 4 charging |
| 0x8e12b4 | winner |

Tick 0x4f37d0, before anything else both flags = 0:
```
c = |dot(car forward (car+0x34), direction of the road at the car: 0x5296e0 of car+0x68)|
r = width + (length - width) * (1 - c)
on = |car+0x100| < r and |car+0x10c| < r          (car+0x100 = signed distance from the racing line, +0x10c = its value one physics substep earlier)
if on and progress > 0:  charge = clamp(charge + 0.5 T, 0, 5); charging = 1
if progress > 0:         timer = clamp(timer + (on ? T : -T), 0, 0.25); k = 4 * timer
                         line colour, per channel = trunc(red - (red - green) * k)   red ff9b1734 -> green ff06ae06
```
No speed condition; **charging also runs during a burn** (net -0.5 s per second on the line). A full bar takes 10 s on the line.

Boost control (0x50d782.., each physics substep, player only): new press -> 0x4f3b40; still held -> 0x4f3b80; not held -> 0x4f3bf0.
- The functions of the three buttons (0x8d8c0c pressed, 0x8d8c14 held, 0x8d8c10 released): RACELINE sets all three, RACING_BOOST only the first, the others none. **The result callbacks take them away** (0x4f37a0 all three, 0x4f3ea0 the first, also in RACING;
  both end a race and a RESTART, 0x4f01a0; Ghidra has no function there, so its xrefs do not show them). They stay only when a race is unloaded without results: an abandoned network race (stage 7), or `navigate.py`'s `leave_race`, which calls 0x49f120 itself. After such a
  RACELINE race the button burns in every mode what was left of the charge (0x8e12a0); in RACING_BOOST a press takes one boost, and the next tick replaces its 7 s by that charge, or ends it. After such a race of RACING_BOOST the button says BOOST_EMPTY in the other modes.
  EMU: `sim-tick_races.py` `after_line`, `after_line_elimination`, `after_boost` (all three made with `leave_race`), and the end of `r2`; port: `modes::carry_on` and the results of the modes.
- press: car+0x1e4 = charge, car tick callback = 0x4f3c40; if charge == 0: sound 3 (BOOST_EMPTY). No sound 4.
- held: charge = max(0, charge - T); car+0x1e4 = charge; if > 0: state = 2. (Every **substep** subtracts the whole frame time T: right at 50 frames/s and more, one substep a frame; twice as fast between 25 and 50 frames/s.)
- released: car+0x1e4 = 0; state = charging ? 4 : charge > 0 ? 1 : 3.
- car tick: car+0x1e4 != 0: model +0x74 = 2.0 (the same boost as RACING_BOOST) and the **looped MISC sound 6 BOOSTING** at the car (car+0x27c holds the voice); else +0x74 = 0, the loop is stopped and the callback cleared.
So **any amount of charge can be used, for as long as the button is held**. Rivals never boost; their engine power has the RLMOD / AI_RACELINE_POWER_BOOST term of `ai-driver.md` 4. Details to keep: the state is 0 only before the first substep; it stays 2 when the charge runs out while held.

### 4.1 The drawn line (0x467f50 build at track load, 0x468b20 draw; EMU `probes/modes-special_line.py`)
Ribbon 0.6 m wide centred on the racing line (offsets +0.3 and -0.3 m, 0x528d40), 0.08 m above the ground under each edge. Texture `RACELINE` (model set `3DDATA/MISC`), wrapped in u and v, linear, no mip maps.
- N = trunc(length * 0.1) segments of d = length / N; node i at u = i / N. EMU JAPBF: 4407.404 m, N 440, d 10.016828.
- Cuts per segment i from c = dot(direction of node i-1 -> i, direction of i -> i+1), 3D on the ground: c < 0.76604 (40 deg) 10; < 0.86602 (30) 9; < 0.93969 (20) 8; < 0.96592 (15) 7; < 0.98480 (10) 6; < 0.99619 (5) 5; < 0.99756 (4) 4; < 0.99863 (3) 3; < 0.99939 (2) 2; else 1.
  Then for bumps: every piece is compared at 20 points between its ends with the ground; if the ground is higher than the straight chord, raised by 0.02 m **and by another 5 m** (0x54cc30 is added to the interpolated height and the sum is compared, 0x468374..0x4683a9),
  the segment gets one more cut and is tested again, up to 10. So no road ever gets a cut for a bump.
- Vertices: both edges at u_j = i/N + j * (1/N)/cuts, j = 0..cuts-1; texture u 0 on the +0.3 side, 1 on the other; v = 4 * j / cuts, and 4.0 at the end of the segment (so the picture repeats every 2.5 m).
- Drawn for the player's view from segment trunc(N * u) - (n + 1), 2(n + 1) + 1 steps, n = trunc(140 / d), modulo N: about 140 m behind and ahead. u = lap fraction of the point of the track line next to the drawn car of the view (0x529fa0). Never more than N pairs of vertices in all (size of the buffer).
- Colour per vertex = line colour (4, below) * f, f = 1 - clamp(|m| - 100, 0, 40) * 0.025, m = distance along the track from the viewed car (shorter way round), channels truncated; alpha 255. All pieces of a segment have the colour of its first vertex. EMU for ff9b1734: 50 m ff9b1734, 100 m ff9a1633, 120 m ff4d0b19, 150 m ff000000.
- State: texture * vertex colour, **additive (ONE, ONE)**, depth test on, no depth write, no alpha test, no fog or lighting. Drawn in the track pass after skid marks, main view only, while session +0x54 != 0 (0x51ae33).

Lap 0x4f3a50: the player's best lap; next_lap; a car that finishes in position 1 (last frame's) becomes the winner if there is none; when the **player** finishes: finished = 1, hand_over, event 5. No sounds, no last-lap speech.
Won: the player was the first car to finish in position 1. Results rows as RACING (TARGET POSITION 1ST, YOUR POSITION, BEST LAP).
HUD 0x4f3d10: POSITION, LAP, lap times, charge bar 0x530280(charge, 5.0, state 4 ? frac(charge * 2) : 0, state) with the word BOOST: ten segments; colour orange ffd3600e filled, dark ff323232 empty.

EMU: car 1.717 x 4.279 m; 5 frames on the line: charge 0.04, colour ff6b4725; 325 frames: 2.6; press + 2 held frames: 2.568 left, model+0x74 = 2.0; released: 0 next tick. AI first, player second: won 0, position 2.
LIVE JAPAF (AI driving, laterally close to the line): bar full, 5.0, by 0.24 laps. `on` becomes 1 at once near the line before the start line, charge stays 0 until progress > 0.

## 5. RELAY (state 0x8e1300, init 0x4f4430)

Field (0x526350 for menus, or the file): two teams of three. Team 0: the player's car, then two PLAYER_INACTIVE cars; team 1: AI_ACTIVE and two AI_INACTIVE. All AI cars follow the FIELD choice (MATCH: the player's model; MIX: 3 picks).
Two humans: teams of (human, inactive, inactive) each. Car +0x1dc = team. Inactive cars are hidden and not solid. laps = cars / 2 = 3. Start -20 m, -+2.5 m.

| addr | meaning (slot s = 0, 1, in session order of the active cars) |
|---|---|
| 0x8e1300 + 4 h | human h finished |
| 0x8e1308 + 4 s | change-over open |
| 0x8e1310 + 4 s | runner drafted its partner this frame |
| 0x8e1330 | change-over limit: **10 s on track OVAL1F (exact upper-case name), 30 s on every other track** (0x4f4499: string compare gives 0 = equal -> 10; LIVE OVAL1F 10.0, EMU JAPBF 30.0) |
| 0x8e1334 | trigger lap position 1 - 75 / length |
| 0x8e1338 + 4 s | draft time left, 4.0 |
| 0x8e1340 + 4 s | change-over time left |
| 0x8e1348 + 4 s | progress at the last change |
| 0x8e1350 | winner |
| 0x8e1354 + 4 s / 135c + 4 s | runner / waiting partner |

1. **Trigger 75 m before the line** (event 13, 0x4f4710), car c of slot s: ignore if progress < last change + 0.5. Partner = a car of the same team with control 6 (runner 5) or 2 (runner 1); none on the last leg -> nothing.
   Partner placed (0x4f4a20): progress = c's lap number + 0.01 (that is **1% of a lap beyond the coming finish line**), lateral **-2 m for team 0, +2 m for team 1**, speed 0, super start type 4, not solid, fade 0 -> 0.5 alpha over 2 s, lap number = c's + 1,
   control 1, model boost -0.5, +0x1f4 = -2 (it has no position). Change-over opens with the limit time. Player: banner "DRAFT YOUR PARTNER TO SWAP CARS" (0x318), speech 0x6c (not when c is on lap 3).
   last change = c's progress (also when no partner was found).
2. The AI drives the partner away slowly (5.2) and the runner has to draft it. Draft event 12 of (runner, partner) with **any strength > 0** marks the frame (0x4f4810). The partner stands just past the line, so **drafting can only begin once the runner has crossed the line** (1.4: no slipstream across it; EMU also with the partner's +0x1f4 = -2).
3. Tick 0x4f45a0 per slot: if open: limit -= T; at 0: player: banner "AUTOMATIC BATON CHANGE ACTIVATED..." (0x317), speech 0x6b; hand over.
   Then if marked: slipstream effect; draft time -= T; at <= 0: player: speech 0x6d; hand over. Not marked: effect off. Clear the mark. Draft time does not refill when drafting stops. (If the limit ends in a marked frame, the new runner already loses T of his 4 s.)
4. Hand over (0x4f4d90): draft time = 4; runner taken out (0.25 s) and set to control 4 (gone for good); partner gets the runner's control type, solid, boost 0, input reset, alpha 0.5 -> 1 over 2 s, +0x1f4 = 0. For the player also: engine multiplier 1, camera moves to the new car
   (with the camera's blend 0x4e3390 if the limit had not run out), and current lap time, best and last lap are copied. For the **player's slot only**, the old runner's progress becomes "last change"; the AI team keeps the progress at which the trigger fired (EMU 0.97).
   The car changes on the spot: the player continues with the partner's position and speed.
   Taking the runner out switches vibration and wheel force of the player off (0x4f0cb5 -> 0x498510(player, 0)), and nothing switches them on for the new car: they stay off until a pause ends (0x49f03a) or the next race.

Lap 0x4f4850: best_lap; next_lap(c, 3); finished: hand_over to the AI, human flag, first finisher of either team = winner. Race over when every human runner is neither at -1 nor 0. The AI team finishing first does not end the race.
Positions: only 2 cars count; the HUD clamps to 1..2 of 2.
Results rows as RACING. HUD 0x4f51d0: LAP n/3, POSITION n/2, lap times; while a change-over is open: draft bar (time, 4.0) red, and the line "CHANGE NOW " + limit time; two humans: "FINISH - nTH" when done.

### 5.2 AI (0x4ea880)
Formulas and helper functions (0x4ea530, 0x4e8950): `ai-driver.md` 7.2 and section 5.
- Waiting partner: steers for its team offset (-+2 m) measured from the line 1 s ahead (at least 1 m). Target speed: runner within 30 m behind: 25 m/s. Else, if partner speed - runner speed > -5: max(25, runner speed - 2.5). Else its normal speed, at least 25.
- Runner: follows the partner's lateral position (0x4ea530, last argument 1). g = metres to the partner. Target speed 0 if g <= 10 / length (a unit slip: about 3 mm, never) or g >= half a lap; else unlimited, but 0 if the braking distance computed by 0x4e8950 is > 0 and > g - 10.

EMU: trigger at progress .4: nothing (0.4 < 0.5); at .97: partner at 1.01, -2 m, speed 0, control 1, boost -0.5 (set after the placement, so it is effective: braking force while on the throttle, `car-drivetrain.md`), super start type 4 (8.0, 5.0), body active but not solid; 250 drafted frames of 0.016 s (4.0 s) -> hand over with speech 0x6d. AI team, never drafting, JAPBF: hand over after 1875 frames = 30.0 s.
LIVE OVAL1F (1478.575 m; player's car placed 9 m behind its partner, `modes-special_live2.py relay`): change-over opens about 75 m before the line with limit 10; partner at 1493.4 m (14.8 m past the line), lateral -2.0, speed 0, boost -0.5, +0x1f4 -2, place 3 (no HUD place);
it drives off on the lane at -2 m, reaching 25 m/s after about 30 m and holding 25.0..25.1. The player's draft time stays 4.0 until he crosses the line, then runs down in step with the limit (3.419 / 9.187 ... 0.309 / 6.127) and he is swapped into the partner (control 5, draft time 4, limit 0) at 1562 m.
The AI runner drafted from 4.0 to 0.724, then passed its own partner and got no more draft: it waits for the limit. On screen: banner, red bar, "CHANGE NOW 00:09.75", yellow arrow over the half transparent partner, white streaks.

## 6. DRIVING_SKILLS (state 0x8e1588, init 0x4f5af0)

One car, one lap, start +0.0001 m. Gates: `DATA/ASCII/GATE/MAIN/<track>.DAT`, loaded over the race record at 0x49f590: `:TRIGGER :TYPE GATE_MAIN :INTERPOLANT u :OFFSET o :RADIUS r` (fields in this order). Each makes two `MARKER_CONE` cones at lateral o - r and o + r metres
(physical, material RUBBER) and a trigger at u; triggers are kept sorted by u and a car tests only its next one. GATE_LEAD (type 1, `LEADERCONE`) exists in code, but no shipped file uses it. CONES/*.DAT is not loaded by any race.

Time limit: `t = BASE(difficulty) * k1 - gates * k2 - (gates / 5) * k3`, then `* SKILLS(track, class, difficulty)`; clock = t.
LIVE JAPAF, COBRA (PERFORMANCE), EASY, 49 gates: 76.905 = (94 * 1.3 - 49 * 0.75) * 0.9.

Gate event 0x4f5d10 (when the car's reference point passes u; only while the car's +0x1f4 is 0, i.e. after the start line and before the finish): hit = either cone was touched by the player's car (cone flag +0xa8 bit 2, set by the first contact 0x507e52 and never cleared).
- hit: hits++, streak = 0, sound 0xa;
- else |car lateral - o| < r (strict): streak++, passed++, reward, sound 0xb;
- else missed++, streak = 0, sound 0xa.

Reward 0x4f5ec0: streak exactly 5, 10, 15 ... 55: bonus message, clock += **3.0**, combos++; any other streak: clock += **1.0** and a flying "+1".

| streak | text id, EN | speech |
|---|---|---|
| 5 | 0x325 NICE! | 0x49 |
| 10 | 0x31c GOOD! | 0x41 |
| 15 | 0x326 EXCELLENT! | 0x42 |
| 20 | 0x31d AWESOME! | 0x43 |
| 25 | 0x327 AMAZING! | 0x44 |
| 30 | 0x31e SUPERB! | 0x45 |
| 35 | 0x328 OUTSTANDING! | 0x46 |
| 40 | 0x31f EXCEPTIONAL! | 0x47 |
| 45 | 0x329 INSPIRED! | 0x48 |
| 50 | 0x320 SENSATIONAL! | 0x4a |
| 55 | 0x586 PERFECT!!! | 0x4b |

Tick: clock = max(0, clock - T) while the car's +0x1f4 is 0 (it is -1 until the first frame past the line); at 0: "OUT OF TIME!", finished = 1, event 5: lost.
Lap: winner = the player, finished = 1, event 5: **won by completing the lap in time**, whatever the gates.
Results rows: TIME REMAINING, GATES PASSED, GATES HIT, GATES MISSED, "NUMBER OF COMBO REWARDS:" (no colon added). HUD 0x4f61f0: GATES passed/(passed + missed + hit), REMAINING clock, sprites.

EMU, JAPBF, the snapshot's car:

| | 10 gates | 20 | 23 |
|---|---|---|---|
| EASY | 111.43499 | 104.30999 | 102.17249 |
| MEDIUM | 88.682495 | 80.132492 | 77.567497 |
| HARD | 81.414986 | 71.914986 | 69.064987 |

Gate o = 1, r = 3: lateral 3.99 and -1.99 pass, 4.0 and -2.0 miss.

## 7. SECONDS_OUT ("TOKEN GRAB" EN, "SECONDS OUT" US; state 0x8e1370, init 0x4f5330)

One car, one lap, start +0.0001 m. Tokens: `DATA/ASCII/BONUS/<track>.DAT`: `:BONUS :TYPE t :INTERPOLANT u :OFFSET lateral`, types SECONDS_OUT_1, _2, _3 (good) and _BAD; the shipped files use only _1 (4911) and _BAD (4539).
All use model TIMER5 of CONE's set; its origin is half the height of its box + 0.25 m above the ground, along the ground's normal (0x4ecd30: 1.243 m), and with it the collision spheres. They are lit by a light record of their own (direction = row 2 of R(30, 15, 0) degrees, w 0): BAD (0x8db7d0) diffuse (1, 0, 0), ambient (0.5, 0, 0); good (0x8db82c) the same in green; they turn about the up axis once per second (0x4ed490: angle += 2 pi T). On screen: green diamond = good, red diamond = BAD.
**Where there is no ground** (a hole in the mesh, or beside it: 28 tokens on 8 tracks) 0x4ecd30 does not look at the result of the ground query: height and normal are those that the query before left on the stack, those of the token made just before (the next one of the file). The same for the cones of DRIVING_SKILLS (0x4d9770; 47 cones on 21 tracks): the cone goes on with height and normal of the one made before (left cone, then right cone, gates from the last of the file to the first). LIVE: `sim-tick_races.py stand`, all 29 pairs of track and mode.

needed = trunc((number of type _1) * k2) (0x8e138c; **only type _1 counts**; chop: 10 * 0.7 = 6, 15 * 0.8 = 11). Limit = BASE(3) * k1 * SECONDS(track, class, difficulty).
left (0x8e1378) = needed. LIVE JAPAF, COBRA, EASY: 69 good tokens, needed 48, limit 131.75 = 85 * 1.55.

Pick-up (event 10, one frame later; only while +0x1f4 = 0): token hidden for good (flags +0x1c bit 0 cleared, bit 1 set);
- overlap test 0x506520 (once per frame, one event for **every pair of spheres** that touch, the rules take the first; all visible tokens against all cars): first the two bounding radii (3D distance between the car's and the token's centre), then **sphere against sphere**: the token has one sphere (its model's sphere, centre and radius multiplied by the token's scale), the car its collision spheres and their mirror images (`collision.md`). Only a car with control 5 collects;
- good (1, 2, 3): left = max(0, left - 1); collected++; sound 0xb; flying "-1" green;
- BAD: left = min(needed, left + 1); bad++; sound 0xa; flying "+1" red. No time change for either.

Tick as SKILLS: clock runs while +0x1f4 == 0; at 0 "OUT OF TIME!", event 5, lost.
Lap: if left == 0 the player is the winner; finished = 1; event 5 in any case: **crossing the line with tokens missing loses**; collecting all does not end the race.
Results rows: TIME REMAINING; TOKENS COLLECTED: needed - left; TOKENS NEEDED: needed. HUD 0x4f57e0: TOKENS NEEDED (text 0x485) left; REMAINING clock; sprites.

EMU, JAPBF: limit EASY 134.84999, MEDIUM 121.79999, HARD 113.09999.

| type _1 tokens | 10 | 12 | 15 | 20 |
|---|---|---|---|---|
| EASY needed | 6 | 8 | 10 | 13 |
| MEDIUM | 7 | 9 | 11 | 15 |
| HARD | 8 | 10 | 13 | 17 |

### 7.1 Flying sprites (0x4f5810, 0x4f58a0, 0x4f5930; skills copies 0x4f6240, 0x4f62c0, 0x4f6340)
Textures `minus1` (index 0) and `plus1` (1). SECONDS: list 0 = minus1 in green, list 1 = plus1 in red; SKILLS: plus1 in green. Ring of 8 per list. Arguments x0 = 0.5, x1 = 0.
Spacing: q = queue delay (0x5924e0 / 0x5924e4), max(0, q - T) each frame; a new sprite starts at t = -q, then q += 0.400000006. t += T; drawn while 0 <= t < 1:
```
t < 0.324999988: alpha = t * 3.07692313, scale = 1, x = x0
else k = (t - 0.324999988) * 1.48148143: alpha = 1 - k, scale = 1 + k, x = x0 + (x1 - x0) * k * k
half width = 0.05 * scale, half height = half width * (4:3 -> 1.33333337, wide setting -> 1.77777779), centre y = 0.148000002   (fractions of the screen)
alpha byte = clamp(trunc(255 * alpha), 0, 255)
```

## 8. Network race (netrac.c, 0x4f6900; RACING over a network)
State 0x8e1760. Lap 0x4f6af0: lap++, last = current, best; when lap > laps: +0x1f4 = 1, hand_over, and the race time (+0x1e0) and last lap are reported. Server: result callback when every connected player finished, or
**90 s after the first finisher** (0x8e1774). Final order = by race time ascending, 0 (not finished) last (0x4f70a0). HUD: POSITION n/connected, LAP, times; nothing once finished. Records are offered. The menus' network screens are another subsystem.

### Port
`fr3-sim/src/modes/{overtake,drafting,raceline,relay,skills,seconds_out,tokens,flying}.rs`, `modes/raceline/ribbon.rs`. Everything below is equal bit by bit.
- **Whole races** (`tests/sim-modes-special_whole.rs`, `probes/sim-modes-special_whole.py`): the port makes the race from the files and runs it alone, from loading to a second after the end; a pilot drove the humans in the original (emulator) and his
  controls are repeated. Compared: the whole world in 5 to 20 ticks of each race, and every sound, line and banner of the rules. OVERTAKE SANTA1F HARD, OVAL2F EASY twice (passes, penalties, a bonus, cars taken out for good; clock 0), split screen OVAL1F MEDIUM (the original with the crashing banner call removed: the contact before GO costs its 3 s);
  DRAFTING ENGCR MEDIUM, OVAL2F EASY (five catches, won), split screen TSCHILT; RACELINE TOVAL1F HARD, with one and with three substeps in a tick, split screen ICEBF; RELAY EURO_3 against the AI team, and two human teams on TOVAL1F twice (won);
  DRIVING_SKILLS JUNGB, OVAL1F (won), split; SECONDS_OUT TSCHILT, OVAL1F (won), split. Seven of them are in the crate, others can be named in `SPECIAL_RACES`. Left out: what only the drawing writes.
  Three (SKILLS and SECONDS_OUT on OVAL1F, both won, and the RELAY of two humans on TOVAL1F) were also driven with the same controls in the **running game**: places, speeds, laps, lap times and the mode's block equal every 50 ticks to the end (`check`; its drawing was switched off).
- **Single calls** on made-up states (`tests/sim-modes-special.rs`, `probes/sim-modes-special_vectors.py`): 1106 calls in the crate, and 2322 more with other random numbers on SANTA1F, ENGCR, TOVAL1F, OVAL2F and OVAL1F
  (`SPECIAL_SEED`, `SPECIAL_SNAPS`, `SPECIAL_OUT` of the probe; `SPECIAL_CALLS` of the test); 43 ticks with events out of races.
- **The drawn line**: JAPBF point by point, 17 more tracks by digest (`ribbons.json`), and 8 or 12 pictures of each.
- **Camera at a RELAY change**: compared in the whole races, with the change by drafting and by the time limit.

- **Whole pictures** (`fr3-render/tests/pictures-special.rs`, `probes/pictures-special.py`): a pilot drives the running original, and at a few moments of a race and after everything that the rules count the state and the finished picture are taken,
  drawn as FR3AddOns draws it (3D scene and HUD of the same tick; the loop of the exe itself shows the scene of the tick before under the HUD of the new one). Port: simulation border, HUD and renderer on that state. All six modes with one and with two humans, RACING_BOOST
  with two, intro and countdown of DRAFTING. In the pictures: target marker, marker of the other human, speed streaks, faded partners and rivals, change of cars, racing line, boost flame and blur, gates, tokens, flying +1 / -1, every banner and bonus.
  At least 99.99 % of the pixels are within 2 of 255, 99.7 % and more are equal. SANTA1F is the exception: up to 0.3 % differ where leaves of trees lie in one plane, and there the rounding of the depth decides (two parts of 2^24 more depth in the port change as many).

- **Whole races with their pictures** (`fr3-play/tests/race_pictures.rs`, `probes/pictures-special_live.py`): here the port makes the race from the files, drives it with the same controls and draws every step the way the program does, messages, animations of the track and
  effects included; at each picture every number of the world is compared with the original's memory, then the pixels. Other tracks and cars than above: results in `render-world.md` 11. Among them OVERTAKE won with 20 clean passes (GOOD!, AWESOME! .. with their +5 SECONDS), DRAFTING with several catches,
  changes of car in RELAY with one and two humans, the last line in DRIVING_SKILLS and SECONDS_OUT, and all six modes with cars and cameras halfway between two ticks.

RELAY, seen in the code, not reachable in the shipped races: 0x4f4710 does not test whether 0x4f5010 found the car among the runners. A waiting partner that drove a lap less 90 m before the change (30 s; the shortest such track has 1607 m) would send the event
with slot -1 and write over the runner of team 1. The port ignores it.

## 9. Not determined
- The network race of section 8 was read from code only; it was not re-checked against the message layer (`multiplayer.md`).
- The order of opponents (1.3) for fields the menus generate.
