# Race modes in the WebGL build

`game/DATA/ASCII/GAMEPLAY/RULES.DAT` defines 11 race modes. The TypeScript +
WebGL2 engine (`engine/`) plays three of them: `RACING`, `RACING_BOOST` and
`ELIMINATION`. Everything on this page describes how the engine plays them. It
is reimplementation behaviour, not byte-checked evidence of how `fr3.exe`
plays them.

| Mode | CMODE icon | Name / description strings | Cars | Laps |
| --- | --- | --- | --- | --- |
| `RACING` | `MODEICON\RACING.PSD` | `TXT_GAME_MODE_STANDARD`, `TXT_GAME_MODE_STANDARD_RACE_DES` | 1–6 | 1–9 (ROPT) |
| `RACING_BOOST` | `MODEICON\BOOST.PSD` | `TXT_GAMEMODE_BOOST`, `TXT_GAMEMODE_BOOST_DES` | 1–6 | 1–9 (ROPT) |
| `ELIMINATION` | `MODEICON\ELIMINAT.PSD` | `TXT_GAME_MODE_ELIMINATION`, `TXT_GAME_MODE_ELIMINATION_RACE_DES` | 6 | 3 |

The other modes (`OVERTAKE`, `DRAFTING`, `RACELINE`, `DUEL` and the locked
ones) are not implemented yet.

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
