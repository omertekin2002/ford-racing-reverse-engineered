# Race modes in the WebGL build

`game/DATA/ASCII/GAMEPLAY/RULES.DAT` defines 11 race modes. The TypeScript +
WebGL2 engine (`engine/`) plays six of them: `RACING`, `RACING_BOOST`,
`ELIMINATION`, `RACELINE`, `OVERTAKE` and `DRAFTING`. Everything on this page describes how the engine plays them. It
is reimplementation behaviour, not byte-checked evidence of how `fr3.exe`
plays them.

| Mode | CMODE icon | Name / description strings | Cars | Laps |
| --- | --- | --- | --- | --- |
| `RACING` | `MODEICON\RACING.PSD` | `TXT_GAME_MODE_STANDARD`, `TXT_GAME_MODE_STANDARD_RACE_DES` | 1–6 | 1–9 (ROPT) |
| `RACING_BOOST` | `MODEICON\BOOST.PSD` | `TXT_GAMEMODE_BOOST`, `TXT_GAMEMODE_BOOST_DES` | 1–6 | 1–9 (ROPT) |
| `ELIMINATION` | `MODEICON\ELIMINAT.PSD` | `TXT_GAME_MODE_ELIMINATION`, `TXT_GAME_MODE_ELIMINATION_RACE_DES` | 6 | 3 |
| `RACELINE` | `MODEICON\RACELINE.PSD` | `TXT_GAME_MODE_RACING_LINE`, `TXT_GAME_MODE_RACING_LINE_DES` | 6 | 1–9 (ROPT) |
| `OVERTAKE` | `MODEICON\OVERT.PSD` | `TXT_GAMEMODE_OVERTAKE`, `TXT_GAMEMODE_OVERTAKE_DES` | 6 | none: time limit |
| `DRAFTING` | `MODEICON\CATCH.PSD` | `TXT_GAME_MODE_DRAFTING`, `TXT_GAME_MODE_DRAFTING_RACE_DES` | 6 | none: clock |

The other modes (`DUEL` and the locked ones) are not implemented yet. Every
mode above plays in both builds, the TypeScript one and the Rust `fr3-play`,
and in cups (see [Drafting](#drafting) and [Cups](#cups)).

## Quick Race

Quick Race rotates through the `QRACE_*.DAT` presets in `fr3.exe`'s order
(`QRACE_5`, `QRACE_6`, `QRACE_4`, `QRACE_1`, `QRACE_2`, `QRACE_3`). Each preset
plays its own `:GAMEPLAY` mode, so `QRACE_4` (BAYAF, 3 laps, 6 cars) is an
Elimination race. A preset whose mode the engine does not play yet leaves the
rotation instead of being raced as another mode. Today that is `QRACE_6`
(`DUEL` on JAPAR), so the rotation is five presets long until Duel exists.
(`buildQuickRaceSetups` in `engine/src/app.ts`.)

## Elimination

### The rule and its sources

- `RULES.DAT` `:TYPE ELIMINATION`: `MIN_CARS 6`, `MAX_CARS 6`, `UNLOCKED 1`,
  icon `ELIMINAT`.
- `TXT_GAME_MODE_ELIMINATION_RACE_HELP` (`game/LANGUAGE/TLATE_*.DAT`): "A race
  against 5 opponents over 3 laps, the last two vehicles are knocked out on
  each of the first two laps, the final lap is a head to head race to the
  finish!"
- `TXT_GAME_MODE_ELIMINATION_RACE_DES`: "Every lap the last two vehicles get
  eliminated from the race. Can you survive long enough to win?"
- `QRACE_4.DAT`: BAYAF, `:GAMEPLAY ELIMINATION`, `:NUMBER_OF_LAPS 3`, six
  participants.

So the field goes from 6 cars to 4 after lap 1, to 2 after lap 2, and lap 3
decides 1st and 2nd.

### Choices this engine makes

None of these are confirmed against `fr3.exe`; they are the engine's own
reading of the rule above.

- **Cut timing.** On laps 1 and 2, the cut happens in the frame where every car
  still racing except the last two has completed that lap. The two cars that
  have not are knocked out at once, without waiting for them to reach the line.
  If the player finishes lap 3 before a cut has fallen, any pending cuts
  resolve at the finish using the same crossing order and progress.
  (`RaceManager.applyEliminationCuts` in `engine/src/game/raceManager.ts`.)
- **Locked places.** Knocked-out cars keep the bottom places: 5th and 6th after
  lap 1, 3rd and 4th after lap 2. The car further along the lap gets the better
  of the two places.
- **Ties.** The cut follows the lap-crossing order. Cars that complete the lap
  in the same frame are ordered by their progress along the lap after that
  frame, then by grid slot. So a cut never depends on the order the cars are
  listed in.
- **The final lap.** The two cars left race lap 3; whoever completes it first
  is 1st.
- **The player knocked out.** The race ends there, as it does when the player
  finishes: the HUD shows `TXT_RACE_RESULTS_PLAYER_ELIMINATED` ("ELIMINATED!"),
  the AI takes over the player's car, and results open 2.2 s later. The
  player's car stays on screen until then so the camera has something to follow.
- **Knocked-out AI cars leave the race.** They are no longer stepped, collided
  with or drawn, other AI cars stop seeing them as traffic, and they drop off
  the minimap (`racersStillRacing` in `engine/src/game/raceStep.ts`). The HUD
  shows a short notice: the cars' names followed by `TXT_INRACE_ELIMINATED`.
  It uses the launch banner's panel and timing, one panel lower.
- **Position.** The HUD reads the player's position against the cars still
  racing (for example 3/4 after lap 1).
- **Results.** RCRES shows `TXT_RACE_RESULTS_PLAYER_ELIMINATED` in place of a
  finishing position when the player was knocked out. Knocked-out cars sit at
  the bottom of the list, in the order they were cut, and read
  `TXT_INRACE_ELIMINATED` instead of a time. If the race ended with the
  player's knock-out, the cars still racing read `--:--.--` rather than a
  laps-down count.
- **Fixed field.** Elimination always runs 6 cars over 3 laps. When it is the
  CMODE choice, ROPT shows LAPS 3 and OPPONENTS 5 and those two rows cannot be
  selected. Other lap counts and grid sizes are out of scope.
- **No boost.** As in `RACING`, there are no boost charges, the player's boost
  key does nothing, the AI never boosts, and the HUD has no boost bar.

### Checking it

`engine/tests/gameModes.test.ts` covers the cuts, ties, the player knocked out
on lap 1 and lap 2, the player winning, knocked-out cars leaving collisions and
AI traffic, and no boost. `engine/tests/app.test.ts` and
`engine/tests/menuHud.test.ts` cover CMODE, ROPT, the Quick Race rotation and
RCRES.

## Racing Line

### The rule and its sources

- `RULES.DAT` `:TYPE RACELINE`: icon `RACELINE`, `:INGAME_TEXT_ENUM
  TXT_GAME_MODE_RACING_LINE` ("RACING LINE"), `MIN_CARS 6`, `MAX_CARS 6`,
  `MAX_LAPS 99`, `UNLOCKED 0`.
- `TXT_GAME_MODE_RACING_LINE_DES`: "USE YOUR BOOST TO KEEP UP WITH THE PACK.
  CHARGE YOUR BOOST BY DRIVING ON THE TRACKS RACING LINE".
- `TXT_GAME_MODE_RACING_LINE_PERCENT`: "% OF LAP ON THE LINE".
- `GAMEDATA.DAT` `:AI_RACELINE_POWER_BOOST`, "AI's power boost on RaceLine
  mode": 0.15 on EASY, 0.25 on MEDIUM, 0.45 on HARD.
- No `QRACE_*.DAT` preset uses the mode, so it is not in the Quick Race
  rotation. Cups 7, 8, 9, 11, 12, 13 and 14 race it.

**A conflicting string.** `TXT_GAME_MODE_RACING_LINE_HELP` describes a
different game: "BEAT THE TARGET TIME WHILE DRIVING ON THE 'BEST RACING LINE'
THAT IS MARKED ON THE TRACK - WHEN YOU DRIVE OFF THE LINE IT CHANGES FROM GREEN
TO RED AND YOU INCUR A TIME PENALTY!" A target time and time penalties do not
fit a six-car race against a pack, and nothing else in the data gives the mode
a target time. The engine follows `_DES`, `RULES.DAT` and `GAMEDATA.DAT`, and
takes only the green and red line from `_HELP`.

### Choices this engine makes

None of these are confirmed against `fr3.exe`; they are the engine's own
reading of the sources above.

- **Field.** Six cars: the player and five rivals. When it is the CMODE choice,
  ROPT shows OPPONENTS 5 and that row cannot be selected; LAPS stays free (1–9,
  ROPT's own limit). A cup round uses the cup's car, its five `:CAR` rivals and
  its laps.
- **On the line.** The racing line is the line the AI drives: the track's
  `TRACK_TOOL_RACING_LINE_POINTS` centre plus each point's authored offset,
  kept on the road. The car is on it while its lateral distance from that line
  is at most **2.5 m** (`RACELINE_TOLERANCE`; `racingLineDistance` in
  `engine/src/game/raceManager.ts`).
- **Charging.** The player's boost energy fills while they are on the line,
  moving forward along the lap at **5 m/s** or more and not driving the wrong
  way. **8 s** on the line fills an empty bar (`RACELINE_CHARGE_SECONDS`).
  Nothing charges off the line, below that speed, backwards, during a burn, or
  after the finish. There are no per-lap charges.
- **Spending.** A full bar is one burn. The boost key starts it, it runs for
  the same 7 s as a `RACING_BOOST` burn (`BOOST_BURN_SECONDS`), and it empties
  the bar. A part-full bar cannot be spent.
- **Boost bar.** The `PANEL/panbst` bar shows the energy on its energy path:
  the lower row fills while charging, a full bar shows as one stored charge,
  and a burn shows its elapsed time as in `RACING_BOOST`
  (`racelineBoostInput` in `engine/src/ui/hudModel.ts`).
- **Percentage.** Under the bar, the HUD shows the current lap's share of
  distance driven on the line, in whole percent, followed by
  `TXT_GAME_MODE_RACING_LINE_PERCENT` ("73% OF LAP ON THE LINE"). It reads in
  the front end's focus gold while the car is on the line. The share counts
  forward progress along the lap; a frame that crosses the finish line is split
  between the lap it closes and the one it opens.
- **The ribbon.** A 0.45 m wide strip marks the racing line on the road from
  3 m to 63 m ahead of the player's car: green on the line, red off it (the
  colours `_HELP` names). The game files have no line texture, so it is a flat
  colour drawn just above the road. It is drawn only in this mode and only
  until the player finishes (`racingLineRibbon` in `raceManager.ts`, the ribbon
  pass in `engine/src/render/sceneRenderer.ts`).
- **The pack.** Every AI car races with a power multiplier of `1 +
  AI_RACELINE_POWER_BOOST` for the race's difficulty: 1.15, 1.25 or 1.45
  (`aiPowerMultiplier`). `CarControlOutput.powerMultiplier` (the AI's
  catch-up scalar) never reached the physics, so the boost goes through
  `VehiclePhysics`'s own `powerMultiplier`. It scales the torque the clutch
  passes to the wheels (engine torque above `CLUTCH_MAX_POWER` never gets
  there) and a driven tyre's longitudinal grip while it drives the car forward:
  launches and corner exits are mostly grip-limited, so torque alone gave the
  AI almost no extra pace (+0.4% distance in the race sweep). That extra grip
  stays inside the friction circle the tyre has at multiplier 1: a driven tyre
  that is also cornering gets no more combined grip than without the boost. The AI
  also knows its car's multiplier (`AiDriverOptions.powerMultiplier`): above 1
  it adds steering along the rate at which its slip angle changes
  (`boostedSlipDamping`), so it catches a growing slide sooner and lets off
  the counter-steer as a slide unwinds instead of swinging into one the other
  way. Without that (#196) the boosted pack spun out and faced the wrong way
  two to four times as often as the same field in `RACING` (issue #197;
  `docs/race-sweep.md` has the measurements). With it, on Node 24, the sweep's MEDIUM field
  (1.25) in `npm run race-sweep -- --mode RACELINE` covers 3.4% more distance
  in 45 s over 125 tracks than the same field in `RACING`, with 9 spin-outs
  (against `RACING`'s 8), 22.6 s facing the wrong way (17.8 s) and no flips.
  On HARD (1.45, `--difficulty HARD`) it covers 5.4% more than `RACING` on
  HARD, with 21 spin-outs against 16 and 51.9 s wrong way against 34.6 s.
  The default sweep and every `RACING`, `RACING_BOOST` and `ELIMINATION` race
  are unchanged, since the multiplier is exactly 1 there.
  AI cars never boost and never charge energy. Other modes run every car at 1.
- **Results.** RCRES and cup points work as they do for `RACING`: the finishing
  order decides, whatever the line percentage was.

### Checking it

`engine/tests/racelineMode.test.ts` covers charging on and off a synthetic
line, the tolerance against an offset line, speed, reversing, spending and the
burn, the percentage across a lap boundary, the AI multipliers from
`GAMEDATA.DAT`, the physics with and without the multiplier, the boosted AI's
slide damping (and that a multiplier of 1 steers bit for bit as before), two
spin-outs the pack had before #197 (JUNGC and THOCKEN, short six-car races),
the HUD and the ribbon geometry. `engine/tests/app.test.ts` and `engine/tests/menuHud.test.ts`
cover CMODE, ROPT and a cup's Racing Line round; `engine/tests/render.test.ts`
covers the ribbon draw.

## Overtake

### The rule and its sources

- `RULES.DAT` `:TYPE OVERTAKE`: icon `OVERT` (`MODEICON\OVERT.PSD`),
  `:INGAME_TEXT_ENUM TXT_GAMEMODE_OVERTAKE` ("OVERTAKE"), `MIN_CARS 6`,
  `MAX_CARS 6`, `MAX_LAPS 9`, `UNLOCKED 1`. Its `:HELP` is
  `TXT_GAME_MODE_STANDARD_RACE_HELP`, the standard race's help, so it says
  nothing about this mode.
- `TXT_GAMEMODE_OVERTAKE_DES`: "OVERTAKE AS MANY VEHICLES AS YOU CAN BEFORE THE
  TIME COUNTS DOWN. DO YOU HAVE THE SKILLS?"
- `TXT_GAME_RULE_OVERTAKE_NUMBER` ("REQUIRED NUMBER OF OVERTAKES:"),
  `TXT_GAME_RULE_OVERTAKE_NUMBER2` ("NUMBER OF OVERTAKES:"), `TXT_INRACE_TIME`
  ("TIME") and `TXT_RACE_RESULTS_TIME_REMAINING` ("TIME REMAINING").
- Five tables in `game/DATA/ASCII/TUNING/`. Each has one `:TRACK` per track
  (127 tracks, every installed track among them) and, per track, one row for
  each of `CLASSIC`, `MODERN`, `OFFROAD`, `PERFORMANCE` and `VINTAGE` with
  EASY, MEDIUM and HARD values. They parse with `parseTrackGroupValues` and
  load together through `loadOvertakeTables` (`engine/src/formats/databases.ts`).
  - `OT_TIME.DAT`, "OVERTAKE TIME LIMIT", "used DIRECTLY to determine the time
    limit for an overtake race": 75–180 s.
  - `OTLIMIT.DAT`, headed "OVERTAKE NUM OPPONENTS: Defines the number of
    opponents in each race": 5–100, mostly 20, 23 and 25. The largest are
    ALASBF's `OFFROAD` row, 40, 70 and 100.
  - `OTSPC1.DAT`, headed "OVERTAKE INRACE SPACING", with the note "Defines the
    distance between opponent cars at the start of the race": 5–150.
  - `OTSPC2.DAT`, headed "OVERTAKE START SPACING", with the note "Defines the
    spacing between cars once the race has started": 10–84.
  - `OTMOD.DAT`, "OVERTAKE AI MOD": "the extent of blocking in overtake mode.
    1.0 is standard": 0.0–1.4.
- The row a race reads is the player car's `CARDATA.DAT`
  `:TIME_CAR_GROUP_TYPE`. 146 of the 148 cars use one of the five groups.
- `GAMEDATA.DAT` `:AI_OVERTAKE_POWER_MODIFIER`, "AI's power modifier for
  overtake mode": 1.0 on EASY, MEDIUM and HARD.
- No `QRACE_*.DAT` preset uses the mode, so it is not in the Quick Race
  rotation. `COMPETITION10` races it in two rounds, alongside `DRAFTING`
  (see [Cups](#cups)).

**Three conflicts in the data.**

- **`OTLIMIT`'s header.** It says the file holds "the number of opponents in
  each race", but its values (mostly 20–25) are far above the 5 opponents that
  `MIN_CARS 6` and `MAX_CARS 6` allow. The engine reads it as the required
  number of overtakes, the number `TXT_GAME_RULE_OVERTAKE_NUMBER` names.
- **The spacing headers.** Each file's title and note disagree: `OTSPC1`'s
  title says "INRACE" while its note says "at the start", and `OTSPC2`'s title
  says "START" while its note says "once the race has started". The engine
  follows the notes: `OTSPC1` spaces the start grid, `OTSPC2` spaces cars moved
  ahead during the race. The notes' values fit that reading: the start spacing
  is the smaller one on most rows (20 m against 60 m for ENGAF's `CLASSIC`).
- **`HIGH_PERFORMANCE`.** `SHELBY_SUPERSNAKE` and `RS200_EVOLUTION` have
  `TIME_CAR_GROUP_TYPE HIGH_PERFORMANCE`, which no table has. The engine reads
  their `PERFORMANCE` rows (`OVERTAKE_GROUP_FALLBACK`, `overtakeCarGroup`).

### Choices this engine makes

None of these are confirmed against `fr3.exe`; they are the engine's own
reading of the sources above. The code is in `engine/src/game/raceManager.ts`
(`overtakeRules`, `RaceManager.updateOvertake` and `recycleRivals`).

- **Field.** Six cars: the player and five rivals. When it is the CMODE choice
  (BUTTON5), ROPT shows OPPONENTS 5 and LAPS "-", and neither row can be
  selected. Difficulty, FIELD and CATCH UP stay free, but catch-up never
  applies: it would hold the pack around the player (`aiReferenceGap`).
- **The numbers.** The time limit (`OT_TIME`), the target (`OTLIMIT`), the
  start spacing (`OTSPC1`) and the in-race spacing (`OTSPC2`) come from the
  row for the track, the player car's group and the race's difficulty. On
  ENGBF a `MODERN` car gets 125 s and 18, 23 or 30 overtakes; a `PERFORMANCE`
  car gets 100 s and 20, 23 or 25.
- **Spacing limits.** Neither spacing goes below **8 m**
  (`OVERTAKE_MIN_SPACING`; `OTSPC1` has a 5 m row, which would leave less than
  a car's length between noses). The start spacing is also capped so the grid
  spans at most **40%** of the lap (`OVERTAKE_MAX_GRID_SPREAD`), which only
  matters on short tracks with large values.
- **Start.** The player starts at the back, where the first slot of the usual
  grid is. The rivals start ahead of them in single file on the racing line
  (the line the AI drives), one start spacing apart: the first rival one
  spacing ahead of the player, the fifth five spacings ahead.
- **Time.** The clock counts down from the time limit once the race starts
  (GO), and stops at 0. A frame that runs past 0 is cut short there.
- **Counting.** An overtake counts when the player's race distance goes from
  level with or behind a rival's to ahead of it within one frame, while the
  player moves forward along the line and neither car faces the wrong way (the
  wrong-way flag `RaceManager` keeps for every car). A pass that fails that
  test does not count, and the rival can still be counted later. Once a rival
  has counted, it cannot count again until it has been recycled, however often
  it re-passes the player.
- **Recycling.** A rival at least **40 m** behind the player
  (`OVERTAKE_RECYCLE_BEHIND`) moves ahead of the frontmost car, rival or player,
  by the in-race spacing: on the racing line, facing along it, rolling at that
  car's speed in a gear the automatic box would hold there
  (`VehiclePhysics.placeRolling`), with its AI reset. A car is never placed
  faster than its own `CAR_APPROXIMATE_TOP_SPEED` (`RaceEntrant.topSpeed`), so a
  `MODEL_T` is not dropped in ahead of a GT at a GT's speed. When that cap
  slows it, the spacing grows by 2 s of the speed difference
  (`OVERTAKE_RECYCLE_HEADWAY`), so the faster car does not run into it at
  once. It can then be counted
  again. A rival that would land more than **45%** of a lap ahead of the
  player (`OVERTAKE_MAX_AHEAD`) waits behind until there is room. Each rival
  moved is handed to the app (and the race sweep) through
  `RaceManager.takeRecycles`, which places the car's body there before the next
  frame.
- **Win and loss.** Reaching the target wins, and the race ends at once.
  Otherwise the race ends with a loss when the clock reaches 0. Laps never end
  the race: an OVERTAKE race is built with one lap (`OVERTAKE_LAPS`), and
  completing laps finishes no car. As in the other modes, the AI then takes
  over the player's car and results open 2.2 s later.
- **AI power.** `AI_OVERTAKE_POWER_MODIFIER` is read as the AI's power
  multiplier itself (`aiPowerMultiplier`). It is 1.0 on every difficulty, so the
  rivals race at normal power.
- **Blocking (#253).** `OTMOD` (the race's `aiMod`) sets how hard each rival
  defends its place against the player (`overtakeBlock` in
  `engine/src/game/aiDriver.ts`, `overtake_block` in the Rust port). While the
  player closes from behind, the rival moves its lane toward the player's
  (`overtakeBlockLane`): 0 changes nothing, 1 is full strength, above 1 blocks
  fully over more of the approach, and below 0 moves the rival a clearance out
  of the player's way. Rivals block only the player, never each other, and let
  go before the player draws alongside. The game's own blocking routine is not
  byte-checked, so the rule and its constants are a reimplementation choice;
  [race-sweep.md](race-sweep.md#overtake-204) gives them and the sweep's
  results.
- **No boost.** As in `RACING`, there are no boost charges, the player's boost
  key does nothing, the AI never boosts, and the HUD has no boost bar.
- **HUD.** The position panel shows `TXT_INRACE_TIME` and the time left in
  whole seconds, rounded up (`1:23`, `overtakeTimeText` in
  `engine/src/ui/hudModel.ts`). The lap panel shows
  `TXT_GAME_RULE_OVERTAKE_NUMBER2` and the count against the target
  (`7/23`). There are no lap timer rows.
- **Results.** Places mean nothing in this mode, so RCRES shows no finishing
  order. In place of the finishing position it shows `TXT_RACE_RESULTS_WON`
  ("YOU WIN") or `TXT_RACE_RESULTS_LOST` ("YOU LOSE"). Its list then has the
  rows `TXT_GAME_RULE_OVERTAKE_NUMBER2` with the count,
  `TXT_GAME_RULE_OVERTAKE_NUMBER` with the target and, on a win,
  `TXT_RACE_RESULTS_TIME_REMAINING` with the time left
  (`overtakeResultRows` in `engine/src/app.ts`).
- **Not yet.** The overtake bonus and its callouts (`TXT_INRACE_OVERTAKE_GOOD`
  to `_PERFECT`, `OVERTAKE BONUS`, `CLEAN`, `SECONDS`) and the collision
  penalty (`TXT_INRACE_OVERTAKE_COLLISION_PENALTY`) are not implemented: the
  data has no amounts for them. `COMPETITION10`, the only cup with OVERTAKE
  rounds, scores them from the race's final standings, as every round (see
  [Cups](#cups)).

### Checking it

`engine/tests/overtakeMode.test.ts` covers the table lookups against the real
files (ENGBF's `MODERN` and `PERFORMANCE` rows, `HIGH_PERFORMANCE`, and every
installed track and group), the start grid and its clamps, counting a pass,
not counting a re-pass or a wrong-way pass, recycling and waiting for room,
the win, laps not ending the race, the loss at 0, the HUD, the RCRES rows,
`placeRolling` and the race sweep's OVERTAKE mode. `engine/tests/app.test.ts`
and `engine/tests/menuHud.test.ts` cover CMODE, ROPT and RCRES.
`npm --prefix engine run race-sweep -- --mode OVERTAKE` races every installed
track (`docs/race-sweep.md` has the results).

## Drafting

### The rule and its sources

- `RULES.DAT` `:TYPE DRAFTING`: icon `CATCH` (`MODEICON\CATCH.PSD`),
  `:INGAME_TEXT_ENUM TXT_GAME_MODE_DRAFTING` ("DRAFTING"), `MIN_CARS 6`,
  `MAX_CARS 6`, `MAX_LAPS 9`, `UNLOCKED 0`.
- `TXT_GAME_MODE_DRAFTING_RACE_DES`: "CATCH AND ELIMINATE YOUR OPPONENTS
  BEFORE YOUR TIME RUNS OUT. ELIMINATE YOUR OPPONENTS BY DRIVING IN THEIR
  SLIPSTREAM."
- `TXT_GAME_MODE_DRAFTING_RACE_HELP`: "YOU MUST GET BEHIND YOUR OPPONENT AND
  FOLLOW THEM CLOSELY WITHOUT TOUCHING THEM, THE POWER BAR ON THE SCREEN
  DECREASES AS YOU FOLLOW YOUR OPPONENT BUT INCREASES IF YOU HIT THEM".
- In-race and result strings: `TXT_INRACE_TIME` ("TIME"),
  `TXT_INRACE_CARS_LEFT` ("VEHICLES LEFT"), `TXT_INRACE_CAUGHT` ("CAUGHT"),
  `TXT_INRACE_TIME_EXTENSION` ("TIME EXTENSION!"),
  `TXT_RACE_RESULTS_OPPONENTS_CAUGHT` ("OPPONENTS DRAFTED") and
  `TXT_RACE_RESULTS_TIME_REMAINING` ("TIME REMAINING").
- Two tables in `game/DATA/ASCII/TUNING/`, laid out like OVERTAKE's: per track,
  one row for each of `CLASSIC`, `MODERN`, `OFFROAD`, `PERFORMANCE` and
  `VINTAGE` with EASY, MEDIUM and HARD values. They load through
  `loadDraftingTables` (`engine/src/formats/databases.ts`).
  - `DRTIME.DAT`, "DRAFTING TIME LIMITS", with the note "Any value other than
    0.0f will override the default of 90 seconds". Most values are 30 s; some
    are 45 s or 15–25 s. Every `VINTAGE` row is 0, so a `VINTAGE` car reads
    the 90 s default on every track.
  - `DRMOD.DAT`, "DRAFTING AI MOD", with the note "Any value other than -0.1f
    will override the defaults set in gamedata.dat". Its values run from -0.75
    to 0.02, mostly -0.12 and -0.1.
- `GAMEDATA.DAT` `:AI_DRAFTING_POWER_MODIFIER`: -0.05 on EASY, MEDIUM and HARD.
- No `QRACE_*.DAT` preset uses the mode, so it is not in the Quick Race
  rotation. `COMPETITION10` has `DRAFTING` rounds.

**Two quirks in the data.**

- **`DRTIME`'s repeated tracks.** The file has 141 `:TRACK` blocks for 127
  tracks: fourteen reverse tracks (`ENGAR` first, then the other England,
  Japan, Pacific, Alaska and oval reverse tracks) appear twice, each time with
  the same rows. The shared parser, `parseTrackGroupValues`,
  rejects a repeated track, and still does for every other file (the Rust
  `fr3-formats` corpus test records `DRTIME.DAT` as its one failure). Only the
  DRAFTING loader passes `identicalDuplicateTracks`, which drops a repeat whose
  rows match row for row and still rejects one that differs.
- **The modifiers are offsets.** `AI_DRAFTING_POWER_MODIFIER` (-0.05) and
  `DRMOD` (-0.75 to 0.02, with -0.1 meaning "use GAMEDATA") cannot be power
  multipliers the way OVERTAKE's `AI_OVERTAKE_POWER_MODIFIER` (1.0) is: as
  multipliers they would leave every rival with no power. The engine reads them
  as offsets from full power, like `AI_RACELINE_POWER_BOOST`.

### Choices this engine makes

None of these are confirmed against `fr3.exe`; they are the engine's own
reading of the sources above. The code is in `engine/src/game/raceManager.ts`
(`draftingRules` and `RaceManager.updateDrafting`).

- **Field.** Six cars: the player and five rivals. When it is the CMODE choice
  (BUTTON6), ROPT shows OPPONENTS 5 and LAPS "-", and neither row can be
  selected. Difficulty, FIELD and CATCH UP stay free, and catch-up works as in
  a standard race.
- **Start.** The usual staggered grid, with the player in its last slot and the
  five rivals in the five slots ahead, so every rival starts in front.
- **Time.** The clock starts at the `DRTIME` value for the track, the player
  car's group (looked up as OVERTAKE does, so `HIGH_PERFORMANCE` reads
  `PERFORMANCE`) and the difficulty; 0, or no row, reads the 90 s default. It
  counts down from GO, and each catch adds the same value again, shown with
  `TIME EXTENSION!`. The values (mostly 30 s against a 90 s default) read best
  as time per catch: a single 30 s limit for five catches would leave about
  6 s a rival. Adding, rather than resetting, rewards a quick catch.
- **Following.** The player follows a rival while the rival's nose is
  **5–20 m** ahead of the player's along the racing line
  (`DRAFTING_MIN_GAP`, `DRAFTING_MAX_GAP`; closer than 5 m, about a car length,
  the cars are bumper to bumper), their lateral offsets differ by at most
  **1.5 m** (`DRAFTING_LATERAL`, so the player is behind it, not beside it),
  they are not touching, the player drives forward at **5 m/s** or more
  (`DRAFTING_MIN_SPEED`) and neither faces the wrong way. With several rivals
  in that window, the nearest is followed.
- **The bar.** Each rival has its own bar (the help text's "power bar"),
  full at the start. Following a rival drains its bar in **3 s**
  (`DRAFTING_DRAIN_SECONDS`): short enough to finish inside a 15 s clock,
  long enough to need real following. The bar keeps its level when the
  player drops back. Contact between the player and a rival (a car-to-car
  impulse above **50**, `DRAFTING_CONTACT_IMPULSE`, the sweep's contact
  threshold) gives back **25%** of that rival's bar once per hit
  (`DRAFTING_CONTACT_REFILL`), and the bar does not drain while they touch.
  A contact lasts **0.3 s** after its last such impulse
  (`DRAFTING_CONTACT_HOLD`): collisions report an impulse only while the cars
  close on each other, so two cars pressed together read 0 on some frames,
  and without the hold each of those gaps would make the next frame a new hit.
  Contact between two rivals does nothing.
- **A catch.** An empty bar catches the rival. It leaves the race the way an
  ELIMINATION knock-out does: it is no longer stepped, collided with, drawn or
  seen as traffic (`RaceManager.isEliminated`), and it takes the last place
  still open in the standings. The HUD shows the car's name with `CAUGHT`, and
  `TIME EXTENSION!` under it, unless it was the last rival.
- **Win and loss.** Catching all five wins, and the race ends at once.
  Otherwise the race ends with a loss when the clock reaches 0. A frame that
  runs past 0 is cut short there. Laps never end the race: a DRAFTING race is
  built with one lap (`DRAFTING_LAPS`), and completing laps finishes no car.
  As in the other modes, the AI then takes over the player's car and results
  open 2.2 s later.
- **AI power.** The rivals race at `1 + DRMOD` power where `DRMOD` overrides
  (any value but -0.1), else at `1 + AI_DRAFTING_POWER_MODIFIER` (0.95)
  (`DraftingRules.aiPower`). On ENGAF a `CLASSIC` car's rivals get 0.84; on
  ENGBF a `MODERN` car's get 0.94.
- **No boost, no slipstream physics.** As in `RACING`, there are no boost
  charges, the player's boost key does nothing and the AI never boosts. The
  slipstream is only the rule above: following a car gives no speed.
- **HUD.** The position panel shows `TXT_INRACE_TIME` and the time left in
  whole seconds, rounded up, as OVERTAKE's does. The lap panel shows
  `TXT_INRACE_CARS_LEFT` and the rivals still to catch (`3/5`); like
  OVERTAKE's count label, a wider translation moves left to end at the screen
  edge. The boost panel shows the followed rival's bar, the ten lower segments
  lit in proportion, with the rival's name under it in the focus gold while the
  player follows it. When the player drops back, the last rival followed stays
  on the panel until it is caught. There are no lap timer rows
  (`buildHudDrawList` in `engine/src/ui/hudModel.ts`).
- **Results.** RCRES shows `TXT_RACE_RESULTS_WON` ("YOU WIN") or
  `TXT_RACE_RESULTS_LOST` ("YOU LOSE") in place of the finishing position,
  then `TXT_RACE_RESULTS_OPPONENTS_CAUGHT` with the count (`2/5`) and, on a
  win, `TXT_RACE_RESULTS_TIME_REMAINING`, in OVERTAKE's wider label column
  (`draftingResultRows` in `engine/src/app.ts`).
- **Cups.** Cups race every mode the engine plays (`SUPPORTED_RACE_MODES`), so
  `COMPETITION10`'s two DRAFTING rounds (ENGBF and FUKUOKA) play, and the cup
  is unlocked in both builds. A round scores from the race's final standings:
  the rivals still racing in their order, then the caught ones in the last
  places, the first caught last (see [Cups](#cups)).
- **The Rust build.** The rules above (the `DRTIME`/`DRMOD` tables, the clock
  and its extensions, the slipstream bars, contacts and catches) are ported to
  `fr3-physics` (`RaceMode::Drafting`, `drafting_rules`, `RaceManager`), and
  `fr3-formats` loads the two tables with the same `identicalDuplicateTracks`
  check. `fr3-play` plays the mode (`PLAYABLE_MODES`): CMODE offers it as
  `BUTTON6`, ROPT fixes 5 opponents and shows LAPS as `-`, `?mode=DRAFTING`
  and `--mode DRAFTING` start it, and `?cup=COMPETITION10&round=2` (or 4)
  races a cup round. Its session loads `DRTIME`/`DRMOD`, builds the race with
  `drafting_rules` for the player car's group and the difficulty, races the
  rivals at the rules' power, and reports every car-to-car impulse to the race
  (`report_contact`), as the sweep does. Its HUD (`hud.rs`) shows the clock in
  place of the position, `VEHICLES LEFT` in place of the lap, the followed
  rival's bar with its name (gold while following), and the `CAUGHT` and
  `TIME EXTENSION!` callouts for 2 s after a catch; the finish banner reads
  YOU WIN or YOU LOSE, and RCRES shows the rows above (`TimedResult` in
  `ui/menu.rs`).

### Checking it

`engine/tests/draftingMode.test.ts` covers the table lookups against the real
files (the 0 and -0.1 fallbacks, `HIGH_PERFORMANCE`, and every installed track
and group), `DRTIME`'s repeated tracks, the start grid, following in and out
of the window, the nearest rival, contact refills, a catch, the win, laps not
ending the race, the loss at 0, the HUD, the RCRES rows, DRAFTING cup rounds
and the race sweep's DRAFTING mode. `engine/tests/app.test.ts` and
`engine/tests/menuHud.test.ts` cover CMODE, ROPT and RCRES in every installed
language. `npm --prefix engine run race-sweep -- --mode DRAFTING` races every
installed track ([race-sweep.md](race-sweep.md#drafting-257) has the results).

In Rust, the `fr3-physics` unit tests cover the table fallbacks, the
constructor's errors, the grid, following, refills and held contacts, catches,
the win and the loss. `engine/scripts/rust-oracle-race-rules.ts` plays DRAFTING
scenarios (with a chasing player and reported contacts) and, with `--races`,
real DRAFTING races, which `race_oracle.rs` replays bit for bit;
`rust-oracle-ai.ts`'s `--races` sweeps include DRAFTING for `ai_oracle.rs`, and
`rust-oracle-sound.ts` checks the `DRTIME`/`DRMOD` parse, with fuzzed repeated
tracks, against `fr3-formats`. In `fr3-play`, `tests/race.rs` holds the player
in a rival's slipstream, rams it (the contact refills its bar by a quarter
through `report_contact`) and catches it, `tests/drafting_menu.rs` checks CMODE,
ROPT and the RCRES rows, `rust-oracle-field.ts` writes DRAFTING's five-rival
fields for `field_oracle.rs`, and `bench.mjs --mode DRAFTING` (or `--cup
COMPETITION10 --round 2`) races it in the browser build.

## Cups

The front end's **SHUFFLE COMPETITION** entry runs the cups in
`game/DATA/ASCII/COMP.DAT`. All 14 cups can be played. `COMPETITION10`, the
last to unlock, races `OVERTAKE`, `DRAFTING` and `ELIMINATION` rounds. A cup
with a round in a mode the engine does not play (`DUEL` or a locked mode) is
shown but locked; no `COMP.DAT` cup has one. As with the modes above, everything below the data
list is this engine's own reading, not byte-checked evidence of how `fr3.exe`
runs cups.

### What comes from the data

- `COMP.DAT`, one `:NAME COMPETITIONn` record per cup: `:TYPE` (the title
  string, `TXT_COMPETITION_TITLE_n`), `:ICON_FILENAME` (the CMPSL icon,
  `GRAPHICS\GAME\CMPICON\<name>.PSD`), `:CUP_FILENAME` (a picture in
  `GRAPHICS\GAME\CUPS\`), `:DIFFICULTY_LEVEL`, `:CAR_TYPE`, five
  `:CAR` entries, and 3 to 6 rounds of `:TRACK`, `:NUMBER_OF_LAPS` and
  `:GAMEPLAY_TYPE`. Parsed by `parseCompetitions` in
  `engine/src/formats/databases.ts`.
- The screens are the game's own scripts: `CMPSL.UI` (cup select), `CMPDS.UI`
  (cup details), `CMPR.UI` (standings), `ERND.UI` (end of round) and `ENDC.UI`
  (final result). Their texts are the `TXT_COMPETITION_*`, `TXT_COMP_*` and
  `TXT_TITLE_COMPETITION_*` strings in `game/LANGUAGE/TLATE_*.DAT`.
- `COMP.DAT` has no points table, and nothing in the data says what retiring
  does.

### Choices this engine makes

- **Who drives what.** The player drives `:CAR_TYPE` against the five `:CAR`
  entries: six cars, which is exactly Elimination's and Racing Line's fixed
  grid. Cups 4, 5 and
  6 list their `:CAR_TYPE` among the five `:CAR` entries as well, so in those
  cups one AI rival drives the player's model. The field is used as listed:
  no car is swapped out or added (`RaceSetup.fixedField`).
- **Rounds.** Each round races its own track, lap count and mode with the
  cup's difficulty and car. Catch-up stays on, as in Quick Race. Elimination,
  Racing Line, Overtake and Drafting rounds play exactly as described above.
- **Points.** 10, 8, 6, 4, 2 and 1 points for 1st to 6th (`CUP_POINTS` in
  `engine/src/game/cupSession.ts`). The places are the round's RCRES order. A
  car knocked out of an Elimination round scores from its locked place (5th
  and 6th after lap 1, 3rd and 4th after lap 2). If the player is knocked out,
  the cars still racing score in the order RCRES lists them. Overtake and
  Drafting rounds, whose RCRES shows YOU WIN or YOU LOSE instead of an order,
  score from the race's final standings: in Drafting, the caught rivals hold
  the last places, the first caught last.
- **Ties.** Level on points, the car with more 1st places is ahead, then more
  2nd places, and so on. If still level, the better place in the latest round
  decides, then the round before. A car that never finished a round sorts
  after those that did, in field order (the player, then the `:CAR` order).
- **Flow.** GAMEF's SHUFFLE COMPETITION (the script's `BUTTON5`, below
  OPTIONS) opens CMPSL. Left and right step through the 14 cups, and a click on
  an icon selects it. CMPSL shows the cup's title, and `TXT_COMPETITION_DES_n`
  for a playable cup or `TXT_CHALLENGE_DETAILS_LOCKED` for a locked one.
  Locked icons are faded. Enter, or a click on the selected icon, opens CMPDS.
  CMPDS lists each round's track and race type, with the player's place and
  points so far, plus the difficulty, the car and the total points. The round
  that ENTER COMPETITION (or, later, NEXT ROUND) starts is spelled out in full
  under the car: full track name, race type and laps. A round's laps appear
  only there, because the row "MOUNTAIN DRIVE (REVERSE), ELIMINATION, 3 LAPS"
  does not fit before the place column. After the race, RCRES
  continues to CMPR, which shows the standings after that round. CMPR then
  goes to ERND, which offers NEXT ROUND (back to CMPDS), MAIN MENU and RETIRE
  FROM COMPETITION. After the last round, CMPR goes to ENDC instead: the cup's
  title, `TXT_COMP_RESULTS_1ST`/`2ND`/`3RD` (or `TXT_COMP_RESULTS_4TH`, "YOU
  FINISHED OUT OF THE TOP THREE"), and, for a top-three finish, the cup's
  icon in the laurel. Confirming ENDC returns to the main menu.
- **Saving a cup.** After each round, when its finishing order is
  recorded, the cup is saved in the browser under one `localStorage` key,
  `fr3.cupProgress.v1` (`engine/src/game/cupProgress.ts`). The save holds the
  cup's id and, per round raced, the entrants in their RCRES places
  (Elimination knock-outs in their locked places). Standings are not stored:
  resuming replays the rounds through the same scoring
  (`CupSession.restore`), so places, points and tie-breaks are identical to
  the cup played without a break. This build has no driver profiles or save
  slots (`FILE.UI`), so the one key and what it holds are the engine's own
  choice, not how `fr3.exe` saves. Only one cup is in progress at a time.
- **Resuming a cup.** CMPSL opens on the saved cup, and its text starts with
  `TXT_COMPETITION_DETAILS_NEXT_ROUND` and `TXT_COMP_ROUND_INTRO_n` for the
  round it resumes at ("NEXT ROUND: ROUND 2"). Entering it opens CMPDS with
  the places and points so far and NEXT ROUND on the button. Entering a
  different cup leaves the save alone until that cup's round 1 is launched,
  which replaces it.
- **Leaving a cup.** MAIN MENU on ERND keeps the save: the player is pausing
  the cup, not retiring from it. RETIRE from the pause menu, Esc while a round
  loads, or closing the tab mid-round also keep it, so the unfinished round is
  raced again when the cup is resumed. RETIRE FROM COMPETITION (back to
  CMPSL) removes the save. So does the last round, since nothing is left to
  resume, and confirming ENDC. Esc on CMPDS before round 1 drops the cup it
  had not started. Quick Race and Single Player run exactly as they do outside
  a cup. Esc on ERND goes back to the standings rather than dropping the cup.

### The Rust build

The Rust build (`rust/crates/fr3-play`) shares every choice above rather than
making its own: `fr3_play::cup` (`rust/crates/fr3-play/src/cup.rs`) ports
`cupSession.ts`, with the same points table, row matching, `restore` errors and
tie-breaks, and `tests/cup_oracle.rs` replays every `COMP.DAT` cup and seeded,
fuzzed seasons from `engine/scripts/rust-oracle-cup.ts` with no differences
allowed. Like the TypeScript build it plays all 14 cups (`COMPETITION10`'s
DRAFTING rounds included). Its cup screens are ported from the TypeScript
build's (`rust/crates/fr3-play/src/ui/menu.rs`): GAMEF's SHUFFLE COMPETITION
opens CMPSL, then CMPDS, each round, RCRES, CMPR, ERND and, after the last
round, ENDC, with the same layout fixes, locked cups, controls and Esc rules
as above, and `tests/cup_menu.rs` drives a whole cup through them. A cup round
launched from CMPDS races exactly what `?cup=COMPETITIONn&round=k` in the page
(or `--cup COMPETITIONn --round k` natively) races: the round's car, fixed
field, track, laps, mode and difficulty. It saves cup progress as this
build does (`fr3_play::cup_progress`, a port of `cupProgress.ts`): the same
`fr3.cupProgress.v1` value, written after each round but the last, kept and
removed on the same events, and checked the same way on loading, so a save
written by either build resumes in the other. In the browser it is kept in
`localStorage` under that key. Natively it is the file `cup-progress.json` in
the per-user data directory (`$XDG_DATA_HOME/fr3-play`, else
`~/.local/share/fr3-play`; `~/Library/Application Support/fr3-play` on macOS;
`%APPDATA%\fr3-play` on Windows), or in `--save-dir DIR`. It is written to a
temporary file that is then renamed over the save, so a crash cannot leave
half of one. `tests/cup_oracle.rs` checks that the Rust writer writes every
fuzzed season's save byte for byte as `saveCupProgress` does, and that the
parser accepts or refuses each save the oracle lists exactly as
`parseCupProgress` does: the seasons' saves, every kind of bad save below,
and valid saves written in other ways. The JSON reader is stricter in three
corners neither build writes: a lone UTF-16 surrogate escape, a number beyond
the double range, or nesting deeper than 128 levels anywhere in the value
makes the save ignored. If storage is missing, blocked or full, or the
directory cannot be written (one log line natively), the cup is still kept in
memory: CMPSL resumes it until the game is closed or the page reloaded. Only
rewards remain. The Rust build is never research evidence: its cup rules are
the same reimplementation choices.
  The confirmation prompts (`TXT_COMPETITION_CONFIRM_*`) are not shown.
- **Bad or missing saves.** A save with an unknown version, a cup that is
  not in `COMP.DAT` or cannot be played, no round raced or none left, an id
  outside the cup's field, an entrant placed twice, more places than the
  field, or JSON that does not parse is ignored and removed. If the browser's
  storage is missing, blocked or full, cups play as they did before saving
  existed: nothing is kept once the cup is left.
- **No retries.** A cup round's RCRES only continues to the standings. RCEND
  (RETRY / EXIT) is not shown, so a round cannot be replayed for more points.
  RESTART in the pause menu still restarts the round before it finishes.
- **Not in this build.** VIEW REPLAY on ERND is greyed out and cannot be
  selected. SAVE GAME is greyed out too, because the cup saves itself after
  every round. CMPDS's rewards rows and VIEW LEADERBOARD are hidden.
  `REWARD.DAT` unlocks, prize money, trophies, driver profiles and save slots,
  and the `CMPIN`/`RNDIN` intro movies are later work.
- **Layout set by code.** `CMPSL.UI` writes `COMP_ICON_6`'s position without
  the leading `:`, so the parser skips it and the icon would sit on top of cup
  1. The engine places it at the coordinates those lines give. CMPDS's table
  rows use font 2, the headers' font; the lists name no font, so they would
  otherwise use the wide font 0. A row still wider than the name column is cut
  at the end with "..." ("THE FISHING TOWN (REVERSE), STANDAR..."), since the
  game strings have no shorter forms. The place column is right-aligned against
  the points column. The laurels on CMPDS and ENDC hold the cup's CMPSL icon,
  which is round and transparent. The `CUPS\` pictures are opaque 60×44
  photos and are not shown.

### Checking it

`engine/tests/cupSession.test.ts` covers the points, standings and
tie-breaks, Elimination places, round progression, finishing, unknown cars,
and the playable/locked check against the real `COMP.DAT`.
`engine/tests/menuHud.test.ts` covers the cup states, back and Esc on each
cup screen, and leaving a cup. `engine/tests/app.test.ts` opens every cup
screen from the real scripts and paints it.
