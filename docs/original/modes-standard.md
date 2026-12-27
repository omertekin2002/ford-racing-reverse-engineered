# Game modes: list, rules database, RACING, RACING_BOOST, ELIMINATION, DUEL, TIMEATTACK

Evidence: fr3.exe as shipped (`fr3re.py`/raw disassembly), RAM of a running quick race (`snap_race0`), and the original
code run offline by `scripts/reference/probes/modes-standard_emu.py` ("EMU", FPU control word 0x1e7f as in the game), and live races
with `modes-standard_live.py` ("LIVE", events injected) and `modes-standard_natural.py` ("NATURAL": whole races on OVAL1F, 1478.6 m, the player's car handed to
the AI after GO and nothing else forced). "ASI" = behaviour changed by
`FR3AddOns.asi`, always loaded. OVERTAKE, DRAFTING, RACELINE, RELAY, DRIVING_SKILLS and SECONDS_OUT rules are in the
other mode documents; here only their row in the shared tables.

**Warning for every reader of the exe:** the ASI patches 248 places of `.text` at start-up. Compare with the snapshot's
code before trusting a listing. In this subsystem: the grid spacing (0x5267f6, 0x5268fc, network branch 0x526314), the opponent picker (0x526350)
and the lookups 0x4d1700 and 0x4d1910 are changed; the mode callbacks themselves are untouched.

## 1. Modes

Name table 0x590e30 (index = enum), rules in `DATA/ASCII/GAMEPLAY/RULES.DAT` read by 0x521160.

| enum | name | init | laps row | opponents row | grid | min/max cars | max laps | file UNLOCKED |
|---|---|---|---|---|---|---|---|---|
| 1 | RACING | 0x4f3df0(0) | selectable | selectable 0..5 | 20 m staggered | 1/6 | 99 | 1 |
| 2 | RACING_BOOST | 0x4f3df0(1) | selectable | selectable 0..5 | same | 1/6 | 99 | 1 |
| 3 | ELIMINATION | 0x4f2710 | shown, locked | shown, locked (5) | same | 6/6 | 99 | 1 |
| 4 | OVERTAKE | 0x4f2d10 | N/A | N/A | all at +0.0001 m | 6/6 | 9 | 1 |
| 5 | DUEL | 0x4f2270 | shown, locked (3) | fixed text "6" | all at -20 m, +-2.5 m | 6/6 | 3 | 0 |
| 6 | DRAFTING | 0x4f1970 | N/A | shown, locked (5) | all at 0 m | 6/6 | 9 | 0 |
| 7 | RACELINE | 0x4f3630 | selectable | shown, locked (5) | as RACING | 6/6 | 99 | 0 |
| 8 | RELAY | 0x4f4430 | shown, locked (3) | shown, locked (3) | -20 m, +-2.5 m | 6/6 | 3 | 0 |
| 9 | DRIVING_SKILLS | 0x4f5af0 | shown, locked (1) | N/A | +0.0001 m | 1/1 | 1 | 0 |
| 10 | SECONDS_OUT | 0x4f5330 | shown, locked (1) | N/A | +0.0001 m | 1/1 | 1 | 0 |
| 11 | TIMEATTACK | 0x4f64d0 | selectable | N/A | -450 m (JAPCF -375 m) | 1/1 | 99 | 0 |

12 is INVALID again. RACING in a network game also runs 0x4f6900 (netrac.c).

**Unlock.** `:UNLOCKED` is stored (record +0x64) but the menus test the per-profile unlock list 5 ("Game modes",
bit = profile, 0x4988f0(5, mode)), filled at profile creation from the INITIALISATION goal of
`DATA/ASCII/REWARD/REWARD.DAT`. The shipped file grants `:TYPE GAMEMODE` for **all 11 modes**, so every mode is
available from the first start (`REWARD_normal.DAT`, unused, is the retail progression).

**Class and location limits.**
- 0x4abeb0(class, mode): car class 5 (VINTAGE) is refused in modes 4, 5, 6, 8, 9, 10, 11; everything else is allowed.
  The class button stays, its cars are hidden and `TXT_VINTAGE_RESTRICT` ("NOT AVAILABLE FOR USE WITH CURRENTLY
  SELECTED RACE TYPE") is shown; the class buttons' array is 0x8da150. The ASI's `VintageAllModes`, `DuelAllCars`,
  `OffroadSkills` are 0: no change.
- Track select (0x4c4712, 0x4c4bd1): in modes 9 and 10, locations 1 (ALASKA) and 6 (PACIFIC) are refused, same text.

### 1.1 RULES.DAT record (0x521160; list node, data at +0x20; offsets from the node)

`+0x20` mode name char[32] · `+0x40` ICON_FILENAME char[32] · `+0x60` mode enum · `+0x64` UNLOCKED · `+0x68` MIN_CARS ·
`+0x6c` MAX_CARS · `+0x70` MAX_LAPS · `+0x74` MULTIPLAYER · `+0x78` CUP_TEXT · `+0x7c` INGAME_TEXT_ENUM ·
`+0x80` HELP · `+0x84` HOWTO · `+0x88` DESCRIPTION_TEXT (text enums) · `+0x8c` SPEECH_TYPE. MULTIPLAYER is 1 for all.

### 1.2 Race record (0x48 bytes; gameflow object `*0x5917b4` holds the current race at +0x00, the next at +0x48)

`+0x00` track name[16] · `+0x10` laps · `+0x14` cones · `+0x18` gate count · `+0x1c` bonuses · `+0x20` humans ·
`+0x24` triggers · `+0x28` cars · `+0x30` mode · `+0x34` difficulty (cups/challenge files) · `+0x38/+0x3c/+0x40`
bonus/cone/trigger lists · `+0x44` participants (singly linked, **new ones are put at the head**).

Participant (0x6c): `+0x00` car name[64] · `+0x40` net id · `+0x44` player index (0, 1, -1 = AI) · `+0x48` control ·
`+0x4c` livery · `+0x50` team · `+0x58` grid index · `+0x5c` start progress (laps) · `+0x60` lateral m · `+0x64` car
record · `+0x68` next. Control: 1 AI_ACTIVE, 2 AI_INACTIVE, 3 NETWORK, 4 NONE, 5 PLAYER_ACTIVE, 6 PLAYER_INACTIVE.

Getters: mode 0x49c5a0, laps 0x49c5b0, humans 0x49c5c0, cars 0x49c5e0, difficulty 0x4a1520 (1 EASY, 2 MEDIUM, 3 HARD;
always 2 in the attract demo; the cup's own in a cup; else the profile's).
Gameflow type `+0xb90`: 1 quick race, 2 single player ("Ford Racing"), 3 two-player split, 6 network. For type 2,
`+0xb98`: 1 competition, 2 challenge, 3 collection (free race).

**Quick race** cycles QRACE_1, 2, 3, 4, 5, 6, 1 ... (table 0x591798; index `+0xc38` starts at 1 on every program start,
is not saved, advances after each quick race load, 0x49a4c0). QRACE_1 JAPBF RACING 2 laps; 2 FUKUOKA RACING 2; 3 PACBF
RACING_BOOST 2; 4 BAYAF ELIMINATION 3; 5 ALASCF RACING 2; 6 JAPAR DUEL 3.

## 2. Race options screen (ROPT, 0x4c2980 enter, 0x4c2f50 adjust, 0x4c2b90 draw)

Rows 1 LAPS, 2 OPPS, 3 FIELD, 4 DIFF, 5 CATCH_UP_BUTTON (row 5 visible only for gameflow type 3).
- State lives in statics: laps 0x8da898, opponents 0x8da8a8, field 0x8da89c, difficulty 0x8da8a4, catch-up 0x8da8a0.
- When the mode differs from the last visit: laps = 3, opponents = 5. Then opponents clamp to [MIN_CARS - n, min(MAX_CARS
  - n, 6 - humans)] with n = 1 (2 for split screen); RELAY sets 3 (0 in split screen); laps clamp to [1, MAX_LAPS].
- LAPS: +-1, clamps at 1 and **MAX_LAPS (99)**, no wrap. OPPS: +-1, clamps, no wrap. FIELD: toggles 1/2.
  DIFF: 1..3 wraps. CATCH UP toggles. Each change plays sound 8 (LAPS/OPPS only when the value moves, tested as in 0x4c2fe5/0x4c3066).
- Greyed ("N/A" = `TXT_GENERAL_NOT_AVAILABLE`, or the value) per the table in section 1. FIELD is N/A when opponents = 0
  or mode >= 9. DIFF is N/A for mode 1 with 0 opponents and for RELAY in split screen; otherwise EASY / MEDIUM / HARD.
- FIELD texts: 1 `TXT_RACE_OPTIONS_AI_TYPE_MIXED` "MIX", 2 `TXT_RACE_OPTIONS_AI_TYPE_SAME` "MATCH". Default 1.

### 2.1 Opponents (0x526350(race, count, field))

Each AI is first added with the player's own car. In split screen AIs alternate between the two humans' cars.
- FIELD 2 (MATCH): they keep it: **every rival drives the same model as the player**, other livery (0x4dd120).
- FIELD 1 (MIX): walk the participants from the head; for every AI pick a random car **of the player's CAR_GROUP
  class** (car data +0x154): candidates = car database order; use counts start at 1 for the humans' cars, else 0; find the
  smallest count; draw `seed = seed*0x41c64e6d + 0x3039; i = ((seed >> 16) & 0x7fff) % n` until count[i] is the smallest;
  take it, count[i]++. (Seed 0x592620, shared game RNG.) So no model repeats, nor the player's, until all are used.
- "From the head" = the AI added **last** is served first (new participants go to the head). This happens before the grid sort.
- Livery (0x4dd120), drawn right after each car in the same walk, so its RNG draw sits between the car draws: free liveries = the car's liveries, less those
  that human participants (control 5/6) drive on this same car; if the car has no more liveries than there are humans, all of them. First AI: `i = rng` (one draw as
  above, no modulo); every later AI: `i = i + 1`, **no draw**. Then `i %= number of free ones` (kept in 0x8db790) and the i-th free livery in livery-letter order is
  taken. (In the "all of them" case: the i-th livery record of the car.) Race files use the same routine (0x526fa0) for participants without a livery.
- ASI: the same draw over a longer candidate list (the added cars of the same class), no extra class rule; see `addons-plugin.md` 5.5.

## 3. Grid (0x5262c0, 0x5261b0, 0x5267d0)

Participants are sorted humans first (comparator 0x526290: control 5 before others, else equal), then numbered +0x58 =
0, 1, ... **Index 0, the player, gets the LAST slot.** RELAY is not sorted (0x5262cd): index = order of creation (0x525cf8). The list is then relinked with the
highest index (pole) at the head.

The sort is the C library's 0x534858, which is **not stable**. Below 16 elements it is: for gap 3, then 1: `for i = gap; i < n; i += gap: for j = i; j > 0 and
cmp(a[j-gap], a[j]) > 0; j -= gap: swap`. Input = the participant list from its head (last added first). Result of the original code with humans added first,
then A1, A2 ... (`modes-standard_sort.py`), grid from **pole backwards**:

| cars | 1 human | 2 humans |
|---|---|---|
| 2 | A1, P | P1, P2 |
| 3 | A1, A2, P | A1, P1, P2 |
| 4 | **A3, A1, A2**, P | A2, A1, **P2, P1** |
| 5 | A1, A2, A3, A4, P | **A3, A1, A2**, P1, P2 |
| 6 | A1 ... A5, P | A1 ... A4, P1, P2 |

The six-car row (JAPBF QRACE_1 = COBRA, EX_PERFORMANCE, SHELBY_GT500, TICKFORD_TS50, VISOS, player) and the four-car row are confirmed in the running game.
The orders of two humans with 1, 2 and 4 AI cars are confirmed in the running game (`sim-modes_live.py`; `multiplayer.md` 2).

`k = cars - (index + 1)`; `start metres = -(k * S + F)`; progress = metres / track length (track +0x48, m); lateral = -2.5 m
for even index, +2.5 m for odd (0x526950).
- S = 20.0, F = 10.0. **ASI**: tracks whose `3DDATA/TRACKS/<name>` folder holds FR2PORT.TXT use S = 15, F = 20: BAYAF,
  BAYB, BAYC, DESA, DESB, DESC, FLORA, FLORB, FLORC, FUKUOKA, JUNGA, JUNGB, JUNGC, OVAL2, OVAL3, SPRING, SPRING2. (The test
  uses the race's track name, so a track such as OVAL2F needs its own folder of that name.)
- `cars <= 2 && humans == 2`: start progress = 0 for both, lateral as usual (0x5267fe).
- Network game: slot = cars - (player's net slot + 1), lateral from the same number (0x5262fb).
- Modes 5 and 8: -20 m for all, same lateral rule. 6: 0 m. 4, 9, 10: +0.0001 m. 11: -450 m, or -375 m if the track name is
  exactly "JAPCF"; lateral 0 for 4, 6, 9, 10, 11.

| EMU, metres (lateral), index 0..n-1 | |
|---|---|
| modes 1, 2, 3, 7, six cars | -110 (-2.5), -90 (2.5), -70 (-2.5), -50 (2.5), -30 (-2.5), -10 (2.5) |
| two cars | -30 (-2.5), -10 (2.5) |
| one car | -10 (-2.5) |
| mode 5 | -20 with lateral -2.5, 2.5, -2.5 ... |
| mode 11 | -450 (0) |

AI "super starts" (0x527010, launch rating at model +0x50 with two floats +0x7c, +0x80 from 0x512ce0): walking the AI cars
**from pole position backwards**, modes 1, 2, 3, 7, 8: EASY 2 cars type 1; MEDIUM first 1 car type 4, then 2 type 1; HARD first
3 type 4, then 2 type 1; the rest 0. Mode 5: EASY 5 cars type 1; MEDIUM and HARD 5 cars type 4. Type 1 = (4.0, 4.0), type 4 = (8.0, 5.0);
how the model uses the two floats: `car-drivetrain.md`.

## 4. Car race state (vehicle data = `*(car+4)`)

| off | meaning |
|---|---|
| +0x64 | total progress in laps, negative on the grid; +0x6c = previous tick |
| +0x68 | position in the lap 0..1; +0x70 = previous tick |
| +0xcc | per-tick callback (boost) |
| +0x110 | +0x64 at the last lap trigger |
| +0x11c | control type |
| +0x1d8 u8 | race position 1..n |
| +0x1d9 u8 | boosts left |
| +0x1da u8 | current lap, **starts at 1** (0x4dec89) |
| +0x1e0 | race time; +0x1e4 boost seconds left |
| +0x1e8 | best lap (0 = none); +0x1ec current lap; +0x1f0 last lap (s) |
| +0x1f4 | -1 not yet over the start line, 0 racing, 1 finished, -2 out |
| +0x1fc | next trigger |

Per physics substep (0x4dfe50; a car whose render flag is off is skipped altogether): +0x1e0 += dt while race state 3 and not finished. When +0x1f4 == -1 and +0x64 > 0: +0x1f4 = 0. While
+0x1f4 == 0 and race state == 3: +0x1ec += dt, then triggers (0x4ef7a0). So **the lap clock starts at the line, not at GO**,
and there is no sub-tick interpolation of lap times: a lap is a whole number of substeps. dt = 0x5948c8 (substep; one per tick at 50 ticks/s or more, `race-flow.md` 5.2).

**Lap trigger** START_FINISH_LINE at lap fraction t = 1.0, i.e. the line itself (0x49f590, added to every race). With a, b = lap position now / before
(0x4ef7a0, 0x4ef940): nothing unless +0x64 > +0x6c; no wrap (b <= a): fires if b < t <= a; wrap (b > a): fires if t > b or t <= a. So it
fires in the tick the lap position wraps from 1 to 0 going forwards. Then only if `+0x110 + 0.1 < +0x64`: +0x110 = +0x64 and event 8 is sent. +0x110
starts at 0, so leaving the grid over the line does not count. There are **no checkpoints**. (EMU: 0.999 -> 1.001 sends event 8;
-0.001 -> 0.001, 1.5 -> 1.51 and 1.001 -> 0.999 do not.)

**Positions** (0x4dd2c0, once per tick after all mode events, and once at creation): sort by +0x68 descending, then by (0x4f9a20):
higher +0x1f4 first (1, 0, -1, -2); both 1 or both -2 keep their previous order; both 0 by +0x64 descending; both -1 keep the
first sort. Both sorts are stable (bubble sort 0x4f9900). Mode events therefore see last frame's positions.

## 5. Mode event machine (gameplay entity: 0x5924dc, data size 0x368)

Queue: count +0x18 (never above 49: 0x4f0040 writes a 50th event behind the end, so with a full queue it is lost, also the tick event), entries of {type, a, b, f} at +0x1c. Update 0x4f1940, once per tick after the
physics substeps: queue event 7, insertion-sort by type **descending** (stable, 0x4f00b0: the tick event runs last), dispatch, clear, then the end-tick callback. An event that a callback sends (event 5) is appended and still runs in the same tick. In race state 6
(pre-race) events of type > 6 are meant to be dropped; the code clears only the first 4 N bytes of the queue (`race-flow.md` 8). Every result callback ends with 0x4f04c0, which removes all callbacks: after the end no lap counts any more.

| event | sent when | callback |
|---|---|---|
| 5 | race over | +0x33c result (then the race ends, section 11) |
| 7 | every frame | +0x340 |
| 8 | lap trigger (car) | +0x348 |
| 9 | player's car touches a car (0x507d77) | +0x354 |
| 10 | player touches a bonus (0x506778) | +0x358 |
| 11 | player's car hits a cone (0x507e74) | +0x364 |
| 12 | drafting (0x511439: car, target, strength) | +0x35c |
| 13 | gate / target trigger | +0x350 |
| - | end of each frame | +0x344 |

After event 5's callback the queue is emptied. The mode's HUD function is set with 0x52d840(car, player index).

Shared helpers
- 0x4f1090 `next_lap(car, laps)`: lap++ ; last = current ; current = 0 ; returns 1 if lap > laps else the old +0x1f4.
- 0x4f16a0 `best_lap(car)`: humans only: if best == 0 or current < best, best = current. Called before next_lap.
- 0x4f0c00 `take_out(car, fade)`: leave the collision list, reset the model, control 1/2 -> 2, 5/6 -> 6 (human controls
  off), +0x1f4 = -2; fade <= 0.1: hidden at once (render flag bit 0 cleared); else fade out over `fade` s, then hidden.
- 0x4f1270 `put_in(player, participant, laps ahead, fade)`: section 9.
- 0x4e6270 `hand_over(car)`: control 5/6 -> 1 (the AI drives on), inputs reset, pad off.

Results record (gameflow +0xc44, 0x4c bytes, zeroed before the callback): +0 won (winner is human) · +4/+8 finished,
per human · +0x14 humans · +0x20 opponents beaten (duel) · +0x28/+0x2c final position · +0x34 target time (time attack: the target **at the start**, 0x8e1624) · +0x3c/+0x40 best lap
· +0x44 the driving car's +0x154 (time attack) · +0x48 winner's player index (-1 none or an AI; set by 0x49c7e0 before the callback). After every mode here except
RACING_BOOST the best lap is offered to the track records (0x4ec810; not when watching a replay).

## 6. RACING (state 0x8e12c0)

On lap (0x4f3eb0):
1. best_lap(car). If +0x1f4 != 0 return.
2. +0x1f4 = next_lap(car, laps).
3. Finished: mark a human as finished; the first car ever to finish is the winner; hand_over(car). Then if **every human** has
   +0x1f4 not in {-1, 0}: event 5. The race ends the moment the (last) human crosses the line; AI cars still on track keep
   their current position and get no time.
4. Not finished and player 0 and mode 1 or 7: sound 5; if `laps - (lap - 1) == 1`, speech LAPS_TO_GO_FINAL (0x65). With the lap
   already incremented this is the start of the last lap. No other lap announcements and no on-screen text.

Won = the winner is a human. AI finishing earlier does not end the race. No DNF timer, no wrong-way rule here.

HUD (0x4f4260): POSITION pos/cars, LAP clamp(lap,1,laps)/laps, times LAP / LAST / BEST (LAST and BEST only when > 0);
with two humans a finished one gets "FINISH - nTH" (0x530b90, `TXT_RACE_RESULTS_FINISH` + ST/ND/RD/TH).

## 7. RACING_BOOST

Setup: RACING plus +0x1d9 = **2 for every car**, and the boost key calls 0x4f4050 (control bit 0x400 = newly pressed, 0x497210;
cars with control 5 only).

On lap, before step 1 above: if `lap (before increment) < laps`: +0x1d9 = 2 (**refill to 2, unused boosts are lost**); a human also starts
the refill animation and plays sound 0xd. Applies to AI cars too. No sound 5 or "final lap" speech in this mode.

Press (0x4f4050, any car with the flag):
- boosts != 0, +0x1e4 == 0, race state == 3: boosts--, +0x1e4 = 7.0, +0xcc = 0x4f40f0, sound 4.
- boosts == 0 and +0x1e4 == 0: speech BOOST_EMPTY (1) and sound 3.
- otherwise nothing (a press during a burn is ignored).

Each tick (0x4f40f0): if +0x1e4 != 0: model +0x74 = 2.0, +0x1e4 = max(0, +0x1e4 - dt), and for control type 5 the looped sound BOOSTING (misc sample 6, volume 1.0, 0x494030/0x4940b0) follows the car; else sound stopped, model +0x74 = 0,
callback cleared. NATURAL: two presses 2 -> 1 -> 0 boosts, 7 s each, one of them **on the grid run-up before the line** (only the race state counts). EMU: 421 ticks at 1/60 s (420 burning, one to clear).
A burn that is running when the player finishes ends in the next substep: control type 1 also runs the AI's timer 0x4dd6b0, which clears +0x1e4 and model +0x74 when
the race state is not 3. (With a second human still racing, both timers count, so the burn runs out twice as fast.)
Effects of model +0x74 > 0: a body force of 2.5 * 2.0 * mass * throttle (5 m/s2) along the nose, gear ratio / 1.4 and a tighter differential
(`car-drivetrain.md` 12); in the tyre code (0x4ffca0): longitudinal tyre force x 2.0; grip x 1.25, then x 1.5 more for control type 1 (AI, total
1.875) or x 1.25 more for anyone else (player, total 1.5625). See the physics document for the operands.

AI (0x4ea1e0; car +0x200 = charge, starts at -5.0). Called from 0x4e6a90 in **every physics substep** in which the AI drives normally (`ai-driver.md` 10), yet T is the
whole **tick** time: with n substeps per tick (below 50 ticks/s) the charge grows n times as fast. At 50 ticks/s and more n = 1 and the table below holds. Nothing while its boost burns or before the line.
```
L = track length (m); n = boosts left; p = position in lap 0..1; T = tick time (0x8e3550)
x = 0; scale = 1
if n >= 1: scale = max(0.5, p * n)           # fdivr(p, 1/n)
road = 0x4ea090: true if, walking the line forward from the car, the first segment with |radius| < 50 comes only after >= 250 m
h = nearest human by |progress| ; if none: skip to the end, charge unchanged
gap = (ai.progress - h.progress) * L         # metres, + = AI ahead
near = 1 - clamp(|gap| * 0.0125, 0, 1)       # 0.012500000186264515
if near > 0:              x += T * 0.125
if ai.progress > laps - 250/L:  x += T * near          # progress is 0-based: only past the last 250 m
if h's boost is burning:  x += T * 0.5 * near
clear = false
if 0 < gap < 50:  x += T * 0.2222222238779068 * near ; clear = true
elif gap > -50:   x += T * 0.25 * near ; clear = true        # also gap >= 50 (near = 0 from 80 m) and gap == 0
elif gap < -75:   x += T * 1.3333333730697632 ; clear = true # not scaled by near
new = charge + x * scale
if new <= 0.8999999761581421: charge = new
elif road and (not clear or -150 < gap < 100): charge = new  # else the old charge stays
if charge >= 1.0: charge -= 10.0 ; fire                      # 0x4dd650: only if race state 3, boosts > 0, no burn: boosts--, +0x1e4 = 7.0, model +0x74 = 2.0
```
Order as in 0x4ea3a9..0x4ea3f8. After a burn the charge is about -9, so a second one needs about ten units more. An AI burn is counted down by 0x4dd6b0.

EMU rate of charge per second (one call per tick; boosts 2, human not boosting / boosting; frame 1/60 s):

| gap m | p .4 | p .9 | last 250 m, p .95 |
|---|---|---|---|
| -120 | 1.0667 / 1.0667 | 2.4000 / 2.4000 | 2.5333 / 2.5333 |
| -80 | 1.1667 / 1.1667 | 2.4000 / 2.4000 | 2.5333 / 2.5333 |
| -60 | 0.1000 / 0.2000 | 0.2250 / 0.4500 | 0.7125 / 0.9500 |
| -30 | 0.2250 / 0.4750 | 0.5062 / 1.0687 | 1.7219 / 2.3156 |
| 0 | 0.3000 / 0.7000 | 0.6750 / 1.5750 | 2.6125 / 3.5625 |
| 30 | 0.2111 / 0.4611 | 0.4750 / 1.0375 | 1.6889 / 2.2826 |
| 49 | 0.1689 / 0.3239 | 0.3800 / 0.7288 | 1.1374 / 1.5055 |
| 60 | 0.1500 / 0.2500 | 0.3375 / 0.5625 | 0.8312 / 1.0687 |
| 100, 200 | 0 | 0 | 0 |

NATURAL (EASY, 2 laps, 4 cars of like speed): two of the three AI cars fired once in lap 1, all three in the last seconds of lap 2, one of them after its own finish
(+0x1f4 = 1 does not stop it); every burn was cleared when the race ended. The player's boosts went 0 -> 2 at the end of lap 1 and the bar's refill ran 0 to 1.
He won the other race (won 1, winner 0, position 1). With the player far ahead (GT90 against VINTAGE cars) every AI car used up both boosts within lap 1.

HUD adds the boost bar 0x52ff40(value, 7.0, boosts, refill) with `TXT_INRACE_BOOST_BOOST_BAR`; during the refill animation the value runs 0
to 1 at 1 per second of frame time (0x8e12e0), then speech BOOST_RECHARGED (2).

## 8. ELIMINATION (state 0x8e11d0)

No boost. The cut is made by the **third-last** car still in, at the moment it completes a lap; the mode never compares lap numbers.

On lap (0x4f2850), car c:
1. Rank all cars by position; walk from the last towards the first over cars with control 1 or 5: last = Z, second last = Y,
   third last = X (0x4f2b00). With only two left, X = the leader, Y = the other, Z = none.
2. If c == X and nothing was cut yet this frame (0x8e11e0, cleared by the end-tick callback):
   take_out(Y, 3.0 s), take_out(Z, 3.0 s); out += 1 for each.
   (Y first, then Z; a missing one is skipped.)
   - One car left: winner = c, event 5.
   - else if a human is still in: speech ELIMINATED_5_AND_6 (0x51) when out == 2, ELIMINATED_3_AND_4 (0x50) when out == 4; the HUD
     name list starts (0x530cf0; second human 0x530f50).
   - else (all humans out): banner `TXT_GAME_COMMENTS_ELIMINATED` "ELIMINATED!" for each human (0x531e70), event 5; no winner.
3. best_lap(c); +0x1f4 = next_lap(c, 3). If finished: human flag; winner = c if none yet; pad force off for a human; hand_over(c); if every human is neither -1
   nor 0: event 5 (a repeated event 5 is discarded).

Consequences with six cars: 6 -> 4 when the 4th car ends lap 1, 4 -> 2 when the 2nd ends lap 2, and on lap 3 the second car is "eliminated" the
instant the leader crosses, which ends the race. A human who finishes 2nd is taken out, without banner or speech.
"Finished" is set for a human who is taken out, so results show the position.

EMU (order at every crossing as listed, P = player):

| order | event | out | winner |
|---|---|---|---|
| P 0 1 2 3 4 | lap 1: AI 2 (4th) crosses: speech 0x51 | 3, 4 | |
| | lap 2: AI 0 (2nd) crosses: speech 0x50 | +1, 2 | |
| | lap 3: P crosses: event 5 | +0 | P, won 1, pos 1 |
| 0 1 2 3 P 4 | lap 1: AI 3 crosses: banner, event 5 | P, 4 | none, won 0, pos 5 |
| 0 1 P 2 3 4 | lap 2: AI 1 crosses: banner, event 5 | + P, 2 | none, pos 3 |
| 0 P 1 2 3 4 | lap 3: AI 0 crosses: event 5 | + P | AI 0, won 0, pos 2 |

NATURAL: order 5, 2, 3, 4, player, 1; the first three cars passed the line without effect; at the pass of the 4th the player and the 6th went out, race state 1 in the
same sample, results won 0, finished 1, position 5, winner -1, best lap 0.
A won race (GT90 against VINTAGE cars): the player crossed for laps 1 and 2 in the lead without a cut; 6 -> 4 when the 4th car ended lap 1 and 4 -> 2 when the 2nd ended
lap 2; on lap 3 the player crossed, the other car went out in the same frame, race state 1, won 1, finished 1, position 1, winner 0, best lap 34.697 s.

HUD (0x4f2c10): LAP lap/3; while pos <= cars left: POSITION pos/left, in the warning colour when `left - pos < 2` except when left == 2 and
pos == 1; and the LAP / LAST / BEST times.

## 9. DUEL (state 0x8e1110)

Six cars are loaded; at any time only the current opponents are in. Stage s has s opponents, s = 1, 2, 3; the player must **lead at the line** at the
end of each of three laps.

Start (0x4f2270): all AI cars taken out at once (no fade). List of their participant ids (= grid index +0x58) in the session's car
order, which at this moment is **1, 2, 3, 4, 5** (live, 0x8e1130): the first opponent is the car next to the player in the grid order, i.e. the **last** AI car of the
race file, and the first AI of the file (id 5) comes fifth. Cursor 0. put_in(player, ids[0], 20 m, no fade). The player starts at -20 m.

put_in(player, id, d metres, fade) (0x4f1270, 0x4f1400), with P = the player's +0x64, L = track length:
- total progress = P + d/L (the car keeps the player's lap count; its lap position is that mod 1);
- lateral = 0 unless -0.01 <= d/L <= 0.01 (0x560718, 0x560720); then 2.0 m on the other side: -2.0 if the player's lateral (0x4e8a40) >= 0,
  else +2.0. So only the first opponent is offset, and only on tracks of 2000 m or more (EMU on 4407 m: 20 m ahead gives +-2.0, 45 m gives 0).
  Lateral here = car +0x100 + car +0x104 (metres right of the road centre, not of the racing line);
- speed = min(player's speed v, corner speed at the target, corner speed 1.5 * v metres past the target) (0x4e8660 with the opponent's car data and the line's curve
  radius; the grip 0x4e1500 is that of the **player's** car, written to the opponent's +0x108); heading and velocity towards the line 50 m past the target;
- control 1, +0x1f4 = 0, collisions on, super start type re-armed if it has one (0x512ce0); `fade` 1: alpha fades in over 2.0 s, else opaque at once.

On lap (0x4f23c0), car c, using last frame's positions:
- c is not in position 1: nothing.
- c is an opponent in position 1: banner "ELIMINATED!", finished = 1, event 5. Lost.
- c is the player in position 1: take_out every opponent (2.0 s fade); beaten += s; result list "beaten" (0x5311b0: the first s + 1 of all six cars sorted by position, so the player on top; speech
  DUEL_OPPONENT_BEATER 0x4e for one, DUEL_OPPONENTS_BEATEN 0x4f for more); s++; for i in 0..s-1: cursor = (cursor + 1) mod count,
  put_in(ids[cursor], 100 + 25 i metres, fade); best lap update; if s > 3: finished = 1, winner = player, event 5 (lap count, last lap and +0x1f4 stay as they were); else next_lap(player).
  When that list has played, the names of the new opponents follow (0x5314b0, speech DUEL_NEW_OPPONENTS 0x4d).

Metres ahead (ids): start 20 (1); after lap 1: 100 (2), 125 (3); after lap 2: 100 (4), 125 (5), 150 (1); after lap 3 four cars are placed,
100 (2), 125 (3), 150 (4), 175 (5), and the race ends in the same frame. (Distances and cursor from EMU. `modes-standard_emu.py duel` prints ids 5, 4, 3, 2, 1 because its
snapshot is a race already under way, whose car list has been re-sorted by position.)

Result: beaten total = beaten + (pos > 1 ? s + 1 - pos : 0), of 6. Won: 6. EMU: losing on lap 2 in 2nd place gives 2.
LIVE (JAPBF, position forced): after lap 1 opponents 100.5 and 125.0 m ahead at the player's speed, after lap 2 100.1, 124.7, 150.1 m; an opponent
leading at the next line gives won 0, finished 1, beaten 5, position 2, winner -1 and the results screen at once ("GAUNTLET / LOST").
NATURAL: the player never caught the first opponent, which crossed the line first at the end of lap 1: results at once, won 0, finished 1, beaten 0, position 2.
HUD (0x4f2620): POSITION min(pos, s+1)/(s+1), warning colour when pos > 1; LAP clamp(lap,1,3)/3; LAP / LAST / BEST times.

## 10. TIMEATTACK (state 0x8e1610)

One car, standing start 450 m before the line (375 m on JAPCF), normal countdown; the run-up is untimed, the first timed lap begins at the line.

**Target** (0x4f64d0): `TIME.DAT` value for the track and the car's TIME_CAR_GROUP_TYPE at the race difficulty. Loader 0x4d1790, per row `v e m...`:
the first number is HARD's base, the second and third override MEDIUM and EASY when not 0 (all are 0.0f in the file):
`HARD = round(v * k3)`, `MEDIUM = round(v * k2)`, `EASY = round(v * k1)`, with `DIFFMULT/TIMEATTA.DAT` k1 1.13, k2 1.05, k3 1.02, rounding to whole seconds
(fraction >= 0.5 up; 0x4d1920). In record: +0x8c + class*16 + difficulty*4. ASI: extra classes 6 and 7 use the table of their stock class.
The products are float32 with truncation, so 150 * 1.13 gives 169, not 170. Values the running game holds (EASY / MEDIUM / HARD, s):

| track | CLASSIC | MODERN | OFFROAD | PERFORMANCE | VINTAGE |
|---|---|---|---|---|---|
| JAPBF | 121/112/109 | 110/102/99 | 119/110/107 | 96/89/87 | 169/157/153 |
| JAPCF | 107/100/97 | 101/93/91 | 105/98/95 | 89/83/81 | 203/189/184 |
| ALASAF | 96/89/87 | 90/84/82 | 104/97/94 | 81/76/73 | 96/89/87 |
| ENGAF | 78/72/70 | 73/68/66 | 78/72/70 | 63/59/57 | 169/157/153 |
| OVAL1F | 36/33/32 | 32/30/29 | 37/34/33 | 30/28/27 | 97/90/87 |
| BAYAF | 101/93/91 | 94/87/85 | 99/92/90 | 80/75/72 | 169/157/153 |

**Record mode** (0x8e1614 = 1) in gameflow type 2, subtype 3 (collection): if the track record for the class was set by a player (record +1 != 0), is > 0
and < the target, the target is that record (stored in ms, x 0.001). Not in quick races or challenges.

On lap (0x4f6590), in program order:
```
f = car.fin = next_lap(car, laps) ; t = car.last ; best = min(best, t) (0 = none)
if t < target:                                   # strict
    winner = player
    if record_mode: banner2(NEW_LAP_RECORD, time(t)) ; target = t ; goto S      # no speech
    finished = 1 ; send event 5                  # won at once
elif f == 0: banner2(UNLUCKY text, "+mm:ss.cc")  # 0x4f0de0: both times cut to hundredths, then subtracted
if not finished:
    r = laps - car.lap (already incremented)     # laps left after the one now starting; -1 when f == 1
    if 0 <= r <= 7: speech 0x70 + r              # TIME_ATTACK_1_LAP_LEFT .. TIME_ATTACK_8_LAP_LEFT
S: sound 5
if f == 1: finished = 1 ; send event 5
```
Banner texts: `TXT_INRACE_LAP_RECORD` "IT'S A NEW LAP RECORD!", `TXT_INRACE_UNLUCKY` "UNLUCKY... KEEP TRYING!" (0x532090, two lines).

At the end (0x4f6740) record mode is also won when best < target and best > 0.1 (bit compare with 0x3dcccccd). As a beaten record lowers `target` to `best`,
this adds nothing after normal laps.

EMU, 3 laps, target 96.0:

| lap time | effect |
|---|---|
| 97.250 | unlucky banner, speech 0x71 (2 laps left), sound 5 |
| 96.000 | unlucky banner (equal is not enough), speech 0x70, sound 5 |
| 95.500 | event 5, sound 5; won 1, best 95.5, target 96.0 |

Record mode, 9 laps, 99.0 then 0.5 s faster each: speech 0x77, 76, 75, 74, 73, 72, 71 on laps 1..7; laps 8 and 9 (95.5, 95.0) each give the record banner and
lower the target; the race runs all 9 laps.

HUD (0x4f68a0): TARGET time panel (0x530950), ATTEMPT lap/laps (0x530870, lap not clamped here), TIME current lap (0x5306d0 with text 0x311), LAST and BEST.

## 11. End of race

Event 5 -> results record filled -> 0x49f120: cameras switch to the end sequence (0x4eb7a0), every human car is handed to the AI, controls released, race state = 1,
music 3, stage 0x10 -> next frame the results screen (UI module 0x3a RACE_RESULTS) opens over the still running race; while a replay is watched it is 0x38 RACE_END
(0x47 END_OF_ROUND in a cup). There is no fixed delay between the finish and the results screen. Event 5 in the attract demo ends the demo instead (0x49a2c0); in race state 6 (END RACE from the
pause menu during the countdown) the intro is skipped and the cars are released first. Race states (+0xc10): 2 loading, 6 intro and countdown,
3 racing, 1 over, 4 none, 5 leaving.

Leaving through the pause menu (0x49d960): restart (option 2) calls the result callback, then reloads; quit (option 5) sends event 5, so an abandoned
race shows results with finished = 0: "DNF".

**Results rows** (0x4be240), label: value (labels end in ":"). First, except for split screen / network and cups: RACE RESULT: WON / LOST (0x216 / 0x215), in a challenge
CHALLENGE RESULT: PASSED / FAILED (0x20a / 0x200). Then, except in split screen / network, DIFFICULTY: EASY / MEDIUM / HARD, the value in that level's colour (table
0x8d9f20). Then per human (split screen: a heading row PLAYER 1 / PLAYER 2 before and an empty row after each):
- modes 1, 2, 3, 7, in cups only the BEST LAP row: TARGET POSITION: 1ST (modes 1, 2, 3: not in split screen); YOUR POSITION: n + ST/ND/RD/TH, or `DNF` when not
  finished; mode 3 appends " - ELIMINATED!" when finished and n > 1; then BEST LAP: time, only when > 0.
- mode 5: DEFEATED: beaten/6; BEST LAP when > 0.
- mode 11: TARGET TIME: target; BEST LAP: best time, always shown.

## 12. Mode names on screen (TLATE_US) and results emblem

Name = INGAME_TEXT_ENUM: 1 STANDARD RACE, 5 is `TXT_GAME_MODE_VERSUS` = "GAUNTLET"; full table in `ui-race-setup.md` 2.

## 13. Not determined

- Split-screen RACING, RACING_BOOST and ELIMINATION, a won DUEL (three stages), a lost and a won TIMEATTACK and its record mode ran live tick by tick (`sim-modes_live.py`, 10 races, 56 laps; the port decides the same, `fr3-sim/tests/sim-modes_live.rs`).
  Laps were made short by putting cars on the road again, and a minute was added to some lap clocks.
- Port: whole races from GO to a second after the end on OVAL1F, nothing forced, AI in every car, have the bits of the original in every tick that was compared, cameras, sounds
  and lines included (`sim-modes_whole.py`; RACING, RACING_BOOST at 60 and 22.5 frames per second, ELIMINATION with one and two players, DUEL, TIMEATTACK in record mode), and so have
  1086 single calls in 80 random races on three cars' snapshots (`sim-modes_session.py fuzz`) and the session's own functions with one and two views (`sim-modes_session.py`).
- UNVERIFIED live: network behaviour of these modes; seen before: a TIMEATTACK win on track
  (target 30.0 s and a missed first lap of 31.79 s were seen, HUD labels TARGET / ATTEMPT 1/3 / TIME).
- Speed cap functions used by put_in (0x4e8660, 0x4e1500) belong to `ai-driver.md`; boost forces to the car documents.
