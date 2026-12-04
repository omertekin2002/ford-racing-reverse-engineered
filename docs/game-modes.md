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

## Cups

The front end's **SHUFFLE COMPETITION** entry runs the cups in
`game/DATA/ASCII/COMP.DAT`. `COMPETITION1` to `COMPETITION6` can be played;
`COMPETITION7` to `COMPETITION14` are shown but locked, because each has at
least one round in a mode the engine does not play yet (`RACELINE`,
`OVERTAKE` or `DRAFTING`). As with the modes above, everything below the data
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
  entries: six cars, which is exactly Elimination's fixed grid. Cups 4, 5 and
  6 list their `:CAR_TYPE` among the five `:CAR` entries as well, so in those
  cups one AI rival drives the player's model. The field is used as listed:
  no car is swapped out or added (`RaceSetup.fixedField`).
- **Rounds.** Each round races its own track, lap count and mode with the
  cup's difficulty and car. Catch-up stays on, as in Quick Race. Elimination
  rounds play exactly as described above.
- **Points.** 10, 8, 6, 4, 2 and 1 points for 1st to 6th (`CUP_POINTS` in
  `engine/src/game/cupSession.ts`). The places are the round's RCRES order. A
  car knocked out of an Elimination round scores from its locked place (5th
  and 6th after lap 1, 3rd and 4th after lap 2). If the player is knocked out,
  the cars still racing score in the order RCRES lists them.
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
  otherwise use the wide font 0. The place column is right-aligned against the
  points column. The laurels on CMPDS and ENDC hold the cup's CMPSL icon,
  which is round and transparent. The `CUPS\` pictures are opaque 60×44
  photos and are not shown.

### Checking it

`engine/tests/cupSession.test.ts` covers the points, standings and
tie-breaks, Elimination places, round progression, finishing, unknown cars,
and the playable/locked check against the real `COMP.DAT`.
`engine/tests/menuHud.test.ts` covers the cup states, back and Esc on each
cup screen, and leaving a cup. `engine/tests/app.test.ts` opens every cup
screen from the real scripts and paints it.
