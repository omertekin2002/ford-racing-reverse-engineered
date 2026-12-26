# Progression: competitions, challenges, rewards, unlocks, driver rating, statistics, cheat

Sources: machine code of `game/fr3.exe` (addresses below), the data files, the live game with FR3AddOns.asi, emulation. Probes (in
`scripts/reference/probes/`): `progression_emu.py` (vectors from the original code), `progression_live.py` (plays cups and challenges with forced places,
logs every module and takes pictures), `career-progression_vectors.py` (test data of `fr3-career`: 42 random careers (1050 rounds, 466 challenges, 1712 reward chains) played through the gameflow functions 0x49b790, 0x49a8e0, 0x4d05f0, a third of them with random goal lists; and 400 random states of all three profiles with single steps from each), `progression_check.py` (independent check: places behind the results screen, full reward chain, warning box, ESC, the end of cup 14, REWARDS after a new start, the cheat's keys). "EMU" / "LIVE" mark those results; the rest is read from the listing. The profile's memory layout, save file, record
tables and best drift/spin/air are in `save-profile.md`; layout, animation, camera and light of the screens in `ui-career.md`; module ids and the stage machine in `race-flow.md` sections 3 and 4; mode rules in `modes-*.md`.
All arithmetic rounds toward zero (control word 0x1e7f).

**Not used by the game** (no loader opens them): `UNLOCK/UNLOCK.DAT`, `REWARD/REWARD_normal.DAT`. `WORLD.DAT` *is* parsed (0x4d2310: 6 rating scores 0, 5, 15, 32, 65, 102 to
world +0x24.., 3 difficulty points 1, 2, 3 to +0x40..) but the values have no effect: every function that computes or shows the rating (0x4a1020..0x4a11b0, 0x4a22a0, 0x4a25f0..0x4a2670, 0x4d05f0..0x4d1240)
reads only the exe's tables (section 5).
There is no prize money, no buying, no car damage or tokens to spend; the help text that speaks of prize money is only text.

## 1. Items and unlock lists (unlock.c)

12 byte arrays, bit s = profile slot s (0x498590 creates, node +0x40 count, +0x44 = 1, +0x48 data). `unlocked(type, i)` = 0x4988f0 (current profile), `set` 0x498870(type, slot, i, on),
`count(type)` 0x498940 (starts at index 1 for types 3, 4, 5, 12, else 0), `size(type)` 0x4989c0.

| type | list | index | size here | new profile has (EMU, LIVE) |
|---|---|---|---|---|
| 1 CAR | Cars | car database order (CARDATA.DAT, from 0) | 148 | 148 |
| 2 CHALLENGE | Challenges | the car's index | 148 | the 28 challenge cars |
| 3 COMPETITION | Competitions | 1..14 | 15 | all 14 |
| 4 CUP | Cups | competition index | 15 | 0 |
| 5 GAMEMODE | Game modes | mode enum 1..11 | 12 | all 11 |
| 6 LIVERIES | Liveries | car index | 148 | 145: not 49_COUPE_MOVIE, THUNDERBIRD_MOVIE, VISOS, which have one livery only |
| 7 MOVIE, 8 PICTURE_PACK | | | 12, 11 | 0, nothing gives any |
| 9 SHIELD | Shields | challenge theme 1..7 | 8 | 0 |
| 10 TOKEN | Tokens | the car's index | 148 | 0 |
| 11 TRACK | Tracks | track database order (TRACKS.DAT) | 125 | 125 |
| 12 TROPHY | Trophies | 1 CHALLENGE, 2 COLLECTION, 3 COMPETITION, 4 FR3 | 5 | 0 (2 is never given) |

**So every car, livery, track, mode, challenge and cup is open from the first start.** Only cups, tokens, shields and three trophies are left to earn. The code still draws
locked items (section 6) if the data locks them. The unlocks are per profile and saved; creating or overwriting a profile clears all of its bits (0x498c00) and grants the
INITIALISATION goal again (0x4a0a70 -> 0x4994e0(slot, 7)). Cars marked clone are in the lists like the others.

## 2. REWARD.DAT (reward.c, loader 0x498f90)

`:OBJECTIVE name` starts an objective (**inserted at the head** of the list, so objectives are walked in reverse file order); `:GOAL` + `:TYPE` + its values adds a goal (also at the head: goals
are walked in reverse order inside an objective); `:REWARD` ... `:REWARD_END` lines `:TYPE kind item` are appended (file order) and flagged for the goal just read. A goal may hold several
`:REWARD` blocks (alternatives, n = byte +0x7d); the shipped file uses one each.

Goal data (list node +0x20): `+0x00` type · `+0x04 + block*4 + (r >> 5)*0x14` bit r: reward number r of the objective belongs to the goal · `+0x7c` u8 done bits, one per slot · `+0x7d` u8 blocks ·
`+0x80, +0x84, +0x88` values. Reward data: `+0` kind, `+4` item (-1 = CURRENT).

| goal type | values | matches when (a, b, c are the caller's numbers) |
|---|---|---|
| 1 CHALLENGE_COUNT | v | a == v; a = challenges with a result >= 1. Not in the file |
| 2 CHALLENGE_POSITION | v pos, difficulty, name (-1 CURRENT) | name == a or -1; b == pos (b = 1 won, 6 lost); difficulty == c or -1 |
| 3 CHALLENGE_THEME | theme (-1 CURRENT) | theme == a or -1; b == c (b = the theme's challenges, c = those with a result >= 1, **any difficulty**) |
| 4 COMPETITION_POSITION | pos, competition | competition == a or -1; b == pos |
| 5 COMPETITION_ROUND_POSITION | pos, competition | same with the round's place |
| 6 CUP_AND_TOKEN_COUNT | cups, tokens | a == cups and b == tokens (exactly) |
| 7 INITIALISATION | - | always |
| 8 SHIELD_COUNT, 9 TOKEN_COUNT | v | a == v (exactly) |

A goal whose done bit is set for the slot is skipped. `grant` 0x499670(type, a, b, c, block): for **every** matching goal, for every flagged reward: if the item is not CURRENT, set the
goal's done bit; resolve CURRENT (0x499a20: CAR/CHALLENGE/LIVERIES/TOKEN = current car, SHIELD = that car's theme, CUP/COMPETITION = current competition, GAMEMODE, TRACK = current); set the unlock bit.

**What the shipped file gives** (EMU; rewards a new profile already has are left out, they are granted without effect and never shown):

| event | reward |
|---|---|
| challenge won on HARD | TOKEN of that car |
| challenge won on MEDIUM or EASY | nothing |
| the 4 challenges of a theme all won (any difficulty) | SHIELD of the theme |
| 7 shields | TROPHY 1 "SHUFFLE CHALLENGE TROPHY" |
| cup k won (1st) | CUP k |
| cup 14 in place 1, 2 or 3 | also TROPHY 3 "SHUFFLE COMPETITION TROPHY" (LIVE: second after END RACE in round 6: rating screen with 6 points, TROPHY COLLECTED, competition select) |
| 14 cups and 28 tokens | TROPHY 4 "FORD RACING 3 SHUFFLE TROPHY" |
| cup places 2, 3 elsewhere; round wins | nothing visible (cars, liveries, next cups, track, mode are open already). One hidden bit: cup 1 in place **2** sets LIVERIES 4 (49_COUPE_MOVIE, one livery: never shown, not counted anywhere) (EMU); in the same way a MEDIUM or HARD win with VISOS sets its LIVERIES bit |
| cup place 4..6 | no goal |

EMU: 6 shields nothing, 7 trophy 1; (14 cups, 27 tokens) nothing, (13, 28) nothing, (14, 28) trophy 4; cup 14 place 4 nothing, place 3 trophy 3; theme with 3 of 4 nothing. Winning cup 1 twice gives the cup once.

### 2.1 The reward chain after a race (0x49a8e0)

State at 0x8d9790..0x8d97c0: difficulty c, chain step s 0x8d9798, goal 0x8d979c, reward 0x8d97a4, position b 0x8d97ac, second step t 0x8d97b0, stage to come back to 0x8d97b4, second reward 0x8d97b8,
block chosen 0x8d97bc, item a 0x8d97c0. Prepared by 0x49c240 (challenge: a = -1, b = won ? 1 : 6, c = the difficulty played, stage 2), 0x49c2b0 (competition: a = competition, b = the player's place in the
standings, stage 3), 0x49c2f0 (round: b = the round's place, stage 4); each also switches the race view off and stops the music.

Each check first **shows** the rewards of the matching goals one by one (next goal 0x499770, next reward 0x499960), then grants them all at once, then goes on:

1. stage 2 (challenge): s = 0 CHALLENGE_POSITION, s = 1 CHALLENGE_COUNT, s = 2 CHALLENGE_THEME, then stage 0x17. Stage 3 (competition): COMPETITION_POSITION, then 0x17. Stage 4 (round):
   COMPETITION_ROUND_POSITION; then rounds raced += 1, standings recomputed, module 0x45.
2. stage 0x17: t = 0 TOKEN_COUNT, t = 1 CUP_AND_TOKEN_COUNT(cups, tokens), t = 2 SHIELD_COUNT, then stage 5. The counts are taken anew each time, so a token just granted counts.
3. stage 0x15 shows one reward: skipped if already unlocked; a LIVERIES reward of a car with one livery counts as unlocked. Else module 0x3b REWARDS, whose DONE returns to the stage in 0x8d97b4.
   With two blocks the two alternatives are shown side by side and LEFT/RIGHT chooses (not reachable with the shipped file).
4. stage 5: challenge -> module 0x38 RACE_END over the race + autosave; competition -> unload, competition select + autosave.

Order on screen for the last possible hard win: token, shield, (FR3 trophy if 14 cups), challenge trophy (LIVE: 27 tokens, 6 shields, 14 cups set by hand, then the last challenge won on HARD: TOKEN, SHIELD, TROPHY 4, TROPHY 1, then RACE_END). LIVE: cup won -> rating screen -> "CUP COLLECTED"; hard challenge won -> records -> rating ->
"CHALLENGE TOKEN COLLECTED" -> autosave -> RACE_END.

**REWARDS screen** (module 0x3b, REWRD.UI, 0x4c0da0; layout in the UI documents): title by kind, item name, turning 3D model, speech:

| kind | title | name under it | model or picture | speech (id) |
|---|---|---|---|---|
| CAR 1 | CAR COLLECTED | car text | `3ddata\cars\` body | UNLOCKED_CAR 0xd1 |
| CHALLENGE 2 | CHALLENGE UNLOCKED; with alternatives SELECT CHALLENGE TO UNLOCK | - | car, track, mode icon | 0xd2 |
| COMPETITION 3 | COMPETITION UNLOCKED | cup title | CMPICON | 0xd3 |
| CUP 4 | CUP COLLECTED | cup title | `3ddata\ui\` + CUP model (+0x34 of the competition) | UNLOCKED_CUP 0xd4 |
| GAMEMODE 5 | RACE TYPE COLLECTED | mode | mode icon, colour (255,249,135) | 0xdd |
| LIVERIES 6 | LIVERY PACK COLLECTED | car text | `paint_can` | 0xda |
| SHIELD 9 | CHALLENGE SHIELD COLLECTED | theme text | SHD_* | 0xde |
| TOKEN 10 | CHALLENGE TOKEN COLLECTED | token text (`:TOKEN_TEXT_ENUM`) | `:TOKEN_FILENAME` | UNLOCKED_TOKEN 0xdf |
| TRACK 11 | TRACK COLLECTED | track text | map ribbon + track picture | 0xe0 |
| TROPHY 12 | TROPHY COLLECTED | see trophy names | TRO_CHAL, TRO_COMP, TRO_RACE | 0xe1 |

Details of the chain (EMU): each check, each found reward and each stage 0x15 takes one pass of the main loop, so with nothing to show a challenge needs 6 passes or more with the old module closed. A matching goal **without** rewards ends its stage at once: nothing of
that stage is granted, and stage 0x17 or 5 follows (not in the shipped file). A CHALLENGE_POSITION goal that names a car never matches, because a = -1. The search in 0x499770 goes on behind the goal shown last; goals with the done bit are passed over.
The reward bits of a goal have room for 192 rewards per objective; bits 192 to 199 would fall on the done bits. Only INITIALISATION has more (471) and its done bits are always set again before they are read, so nothing shows; the largest other objective, Competition, has 187.
When a used profile is chosen (module 0xc), 0x499b00 sets the lost done bits of CHALLENGE_COUNT goals with alternatives again if one of their CHALLENGE items is open: nothing in the shipped file.
The place in stages 3 and 4 is looked up by the *grid index* of the player's car (driver +0x2c, 0x527370), not by its entrant number; in a cup both are 0.

## 3. Shuffle Competition

### 3.1 COMP.DAT (db_comp.c, loader 0x51fad0)

Record (list node +0x20), index counted from 1: `+0x00` index · `+0x04` NAME[32] · `+0x24` ICON_FILENAME[16] · `+0x34` CUP_FILENAME[16] · `+0x44` title text (:TYPE) · `+0x48` :CAR_TYPE car · `+0x4c` :CAR rivals[5+] ·
`+0x60` tracks[6..8] · `+0x78` number of rivals · `+0x7c` number of rounds · `+0x80` laps[] · `+0x98` difficulty 1..3 · `+0x9c` modes[] · `+0xb4` speech. (The arrays overlap if a cup has more than 5 rivals or 6 rounds.)

| cup | title (TLATE_EN) | diff | class shown (group) | recommended car | rounds (track, laps, mode) |
|---|---|---|---|---|---|
| 1 | QUALIFYING CUP | EASY | CLASSIC | RANCH_1975 | JAPBF 2 RACING, ENGAF 2 RACING, OVAL1F 3 RACING |
| 2 | CHROME CARS | MEDIUM | CLASSIC | THUNDERBIRD_66 | JAPCF 3 RACING_BOOST, JAPAF 2 RACING, ENGCR 3 ELIMINATION |
| 3 | DIRTY DRIVIN' | MEDIUM | OFFROAD | F150 | PACAF 3 RACING, ALASBF 3 ELIMINATION, PACBF 2 RACING |
| 4 | GRAND TOURING | MEDIUM | CLASSIC | MUSTANG_68B | ENGAR 3 RACING, JAPCF 3 ELIMINATION, ENGCF 3 RACING, JAPBF 3 RACING_BOOST |
| 5 | HEAVYWEIGHT BATTLES | MEDIUM | MODERN | POWERSTROKE | JAPBR 3 RACING_BOOST, JAPAF 3 RACING, ENGBR 3 RACING_BOOST, ENGCF 3 RACING |
| 6 | F-SERIES FURY | MEDIUM | OFFROAD | F150_2004 | PACBR 3 RACING_BOOST, ALASCF 3 RACING, PACCF 3 ELIMINATION, ALASAF 2 RACING |
| 7 | NEW EDGE | HARD | MODERN | FOCUS_SVT | OVAL2F 3 ELIMINATION, ENGCR 3 RACELINE, FUKUOKA 3 RACING_BOOST, ENGAF 4 RACELINE, JAPAR 3 RACING |
| 8 | VINTAGE VITRIOL | HARD | VINTAGE | 49_COUPE | JAPCR 1 RACING, ENGAF 2 RACELINE, OVAL1F 3 ELIMINATION, ENGCF 1 RACING_BOOST |
| 9 | RALLY RIDERS | HARD | RALLY | ESCORT_RS2000_73_RALLY | ALASAF 3 RACING_BOOST, PACAR 3 RACING, JAPBF 2 RACING, PACBF 3 RACING, ALASBR 4 RACELINE |
| 10 | CHALLENGE GAUNTLET | HARD | PERFORMANCE | VISOS | ENGAF 3 OVERTAKE, ENGBF 3 DRAFTING, ALASCR 3 ELIMINATION, FUKUOKA 3 DRAFTING, ENGCF 3 OVERTAKE |
| 11 | SPEEDY STALLIONS | HARD | PERFORMANCE | MUSTANG_2005 | JAPAR 3 RACING, OVAL2F 4 RACING_BOOST, ENGCF 3 ELIMINATION, JAPCF 3 RACING, ENGAR 3 ELIMINATION, JAPBR 3 RACELINE |
| 12 | ANTIQUE ADVENTURES | HARD | CLASSIC | FALCON_XB_GT | ALASAR 2 RACING, PACAF 3 RACING, ALASBF 3 ELIMINATION, PACBF 3 RACELINE, ALASCF 3 RACING, PACCR 3 RACING_BOOST |
| 13 | ELECTRIFYING ENDURO | HARD | HIGH_PERFORMANCE | FR500 | OVAL1F 16 RACING_BOOST, JAPBF 6 RACING, OVAL2F 8 RACELINE |
| 14 | THE FINAL FIGHT | HARD | HIGH_PERFORMANCE | FORD_GT | ENGAR 4 RACING_BOOST, JAPBF 3 RACING, OVAL1F 6 RACELINE, ENGBF 3 RACELINE, JAPCR 3 ELIMINATION, FUKUOKA 4 RACING |

Rivals (:CAR, five each) are the file's; every cup has at most 6 rounds, so round 6's arrays just fit.

### 3.2 Cup in progress (0x8f9c20 + slot*0xac; one per profile, saved; layout in `save-profile.md` 1.1)

- **Choosing a cup** (module 7 DONE, 0x49d0b0): if a cup is active, has rounds left (0x527310: rounds raced < rounds) **and is the chosen one**, it is resumed; otherwise a new one starts at once
  (0x527700: record cleared, car = recommended car, livery = that car's default, active = 1, 0 rounds), so *opening the details of another cup throws the old progress away*, even if the player then presses BACK.
  **Warning first** (0x4af3a0): Enter on a *different* cup while the active one has rounds left **and at least one round raced** opens a box, text 0x512 "ENTERING THIS COMPETITION WILL RETIRE YOU FROM: (NAME)" with the active cup's title, OK / CANCEL, focus CANCEL; ESC does nothing in it.
  CANCEL changes nothing, OK goes on to the details and the old cup is gone (LIVE). A cup without a raced round is replaced silently. Choosing also runs the round setup below at once, so the profile's difficulty already changes here.
- Module 6 details -> no round raced yet: 5 car select -> 0x43 -> 0x42; else straight to 0x42. The **car can only be chosen before round 1** and is kept for the whole cup.
- **Car select in a cup** (0x4a9b90, module 5): the class page is skipped; the grid of the class (CAR_GROUP) of the recommended car opens with that car in focus. Any car of that class is allowed (LIVE: cup 1 shows the
  27 CLASSIC cars, page 2, '75 RANCHERO). ESC goes straight back to the details, never to the class page (LIVE); the car choice can then be opened again.
- **Setting up a round** (0x527770): track, mode, difficulty, laps from the cup; participants: the player with the cup car and livery, then the five rivals in file order (control 1, livery 0 = picked at
  random when the race is made, 0x526fa0). The profile's own difficulty is **overwritten** with the cup's (0x4a14d0). The grid puts the player last (`modes-standard.md` 3). A rival may be the player's own model.
- Entrant index: 0 = player, i = rival i of COMP.DAT.

### 3.3 Points (0x5274d0, 0x527450, 0x527630)

Points for places 1..6: **10, 6, 4, 2, 1, 0** (0x5952a8). Computed from the stored places each time; nothing else scores (no fastest lap).

At the moment RACE_RESULTS is **closed** (module 0x3a DONE, 0x49bbd4): place[entrant][round] = race position (car +0x1d8). If the human did **not finish** (results +4 = 0) the cars are sorted again (0x4f9ac0): human last, the
others by race position; the places 1..6 are renumbered (and written back to +0x1d8), so rivals move up.

- **results +4 = 0 only after END RACE of the pause menu.** Being eliminated and losing OVERTAKE, DRAFTING on the clock set it to 1 (0x4f35b0, 0x4f2160; `modes-standard.md` 8, `modes-special.md` 2.2, 3): the race position counts, nobody is moved. LIVE: OVERTAKE out of time in place 6: results +4 = 1,
  places 6 / 1 2 3 4 5.
- **The race goes on behind the results screen and the positions are still updated every tick** (0x49a780 -> 0x4dd2c0, race state 1). Finished cars (+0x1f4 = 1) keep their place; taken-out cars (-2) stay behind all others; but rivals still on track, and in OVERTAKE and DRAFTING **also the player's car**
  (never "finished", now driven by the AI), can change places until Enter closes the screen. So waiting there can change the points. LIVE: OVERTAKE ended in place 6; the player's +0x1f4 set to 1 by hand while the results were open -> position 1, and 1 / 2 3 4 5 6 was recorded.
- In OVERTAKE and DRAFTING rounds the emblem page of RACE_RESULTS reads **"0TH"**: it prints results +0x28 (0x4bdd98), which only 0x4f1670 sets, and these two modes do not call it (LIVE: OVERTAKE lost; by the code a win reads 0TH too). The place used for the points is the one above.

Standings (0x527630): entries (entrant, points) in entrant order, **stable bubble sort by points, descending** (swap only when strictly less). So a tie goes to the lower entrant index: **the player wins every tie**, then the rivals in file order.
No count-back. `place(entrant)` = 0x5276d0.

| places by entrant (rounds) (EMU, LIVE) | standings (entrant, points) |
|---|---|
| 1 2 3 / 2 1 4 / 3 3 1 / 4 4 2 / 5 5 5 / 6 6 6 | 0:20, 1:18, 2:18, 3:10, 4:3, 5:0 |
| 2 1 6 / 1 2 5 / 3 3 4 / 4 4 3 / 5 6 2 / 6 5 1 | 1:17, 0:16, 5:11, 2:10, 3:8, 4:7 |
| 1 6 / 6 1 / 2 5 / 5 2 / 3 4 / 4 3 | 0:10, 1:10, 2:7, 3:7, 4:6, 5:6 |
| LIVE cup 1: 1 1 6(DNF) / 3 2 1 / 2 3 2 / 5 4 3 / 4 5 4 / 6 6 5 | 0:20, 1:20, 2:16, 3:7, 4:5, 5:1 -> player 1st, cup won |

### 3.4 Order of screens after a round

RACE_RESULTS (0x3a: place or DNF; rows DIFFICULTY and BEST LAP if > 0, OVERTAKE and DRAFTING their own rows; `ui-career.md` 8) -> 0x44 "FINISHING POSITIONS" -> round rewards (nothing visible) -> 0x45 "COMPETITION STATUS" -> modes RACING, ELIMINATION: 0x16 TRACK RECORDS -> autosave
-> 0x47 END_OF_ROUND; other modes: autosave -> 0x47. After the last round END_OF_ROUND -> 0x48 END_OF_COMPETITION -> *if the count of unlocked competitions equalled size(3) = 15*: 0x49 (never: the count is at most 14)
-> **if the place is 1..3 and better than the stored one, or none is stored** (0x4a28d0): 0xa DRIVER_RATING, which stores the result -> rewards (stage 3) -> competition select + autosave. Otherwise the result is stored (0x527340)
and the rewards follow directly.

Stored cup result (0x4a26d0): lower place kept, **places 4, 5, 6 are stored too** (EMU), they give no points and are shown on the select screen.

END_OF_ROUND (ERND.UI, 0x4cc450). Rounds left: NEXT ROUND (focus), VIEW REPLAY, SAVE GAME, MAIN MENU, RETIRE FROM COMPETITION. After the last round only CONTINUE (same button, text 0x240) and VIEW REPLAY. VIEW REPLAY is greyed
if there is no valid replay (0x525540, 0x5255b0).
- NEXT ROUND -> stage 0xb: unload, set up the next round, module 0x42.
- MAIN MENU asks 0x595 "ARE YOU SURE YOU WANT TO RETURN TO THE MAIN MENU?" (YES / NO, focus NO, LIVE) -> unload -> **competition select** (module 7), the cup stays in progress.
- RETIRE asks 0x594 "ARE YOU SURE YOU WANT TO RETIRE FROM THE COMPETITION? YOU WILL LOSE YOUR CURRENT PROGRESS IN THE RACE STANDINGS." -> the same cup is reset to round 1 with the recommended car, changed flag set (autosave), competition select.
- SAVE GAME opens the save module (0x12) and VIEW REPLAY plays the race; both return here (0x49c430, stage 0x10). ESC does nothing (LIVE).
In a cup race the pause menu has CONTINUE, RACE RULES, OPTIONS, END RACE: **no RESTART** (LIVE). END RACE (question, focus NO) counts as a DNF of that round; the cup goes on.

### 3.5 Texts of the screens (values; layout in the UI documents)

- **CMPSL** (module 7, title "CHOOSE A COMPETITION"): button = cup title; under it `"%s : %s\n%s : %s"`: COMPETITION STATUS : *status*, DIFFICULTY : EASY/MEDIUM/HARD. *status* (0x4af860): LOCKED if not unlocked; IN PROGRESS if it is the
  active cup with 1 or more rounds raced and rounds left; else by stored result 0..6: NOT RACED, 1st, 2nd, 3rd, 4th, 5th, 6th. Icon tint R,G,B: never raced or 4th to 6th (126,159,171),
  1st (255,249,135), 2nd and 3rd (165,233,239), locked (102,102,102). Focus opens on the last chosen cup. First visit shows the help box 0x1c5 (flag, section 7).
- **CMPDS** (module 6, title COMPETITION DETAILS): ACCEPT = cup title; table ROUNDS / POSITION / POINTS, rows `"%d:"`, track text (region - name, full), place `1ST`..`6TH` or `-`, points (0 if not raced); `TOTAL POINTS: %d`; EASY/MEDIUM/HARD
  under the icon. `VEHICLE CLASS:` class text; `REWARDS:` the rewards of a win still missing: cars (short name, with " + LIVERY PACK" if the livery is missing too and the car has more than one), liveries, "COMPETITION CUP"; a line break follows each line if the goal has any later reward, also when that one writes nothing (so the shipped texts end with one: `"COMPETITION CUP\n"`).
  With the shipped data: `COMPETITION CUP` until the cup is won. Afterwards the line is **empty in the same session** (the goal's done bit hides it, LIVE) and `COLLECTED` (0x1d2) after a restart, because done bits are not saved (LIVE, with a real save and a new start).
  With 1 or more rounds raced: key icon C + VIEW LEADERBOARD: C swaps the table for the standings (DRIVER / - / POINTS; label becomes VIEW ROUNDS) and back.
- **0x44**: title FINISHING POSITIONS, `ROUND : n`; rows by place: number, car short name, the points of that place. **0x45**: COMPETITION STATUS, same `ROUND : n`, standings with total points. Player row (255,255,153), others (204,204,204).
  Column headers POSITION, VEHICLE, POINTS. Rows name cars, never drivers. (Module 0x46 COMPETITION RESULTS exists but nothing opens it.)
- **ENDC** (0x48): cup icon in a laurel, cup title, FINAL RESULT, `"%s%s %s"` 1ST PLACE .. 6TH PLACE. Same picture for every place. Speech: 1st UI_COMP_FIRST 0x9d, 2nd UI_COMP_SECOND 0xa6, 3rd UI_COMP_THIRD 0xaa, 4th to 6th UI_COMP_LOST 0xa1.
- **0x43 COMPETITION INTRO**: movie `anims\ui\comp.wmv`; **0x42 ROUND INTRO**: movie `anims\ui\round.wmv` before every round, both skippable with a key, no menu. Over the movie (0x4cbae0, 0x4cbea0; fractions of the screen):
  black band alpha 175 from y 0.71875, height 0.4167 (runs off the bottom); text colour (206,206,206), first line font 1 at y 0.754167, the others font 2 directly below each other;
  right edge of every line at x 0.892647: target x = 0.892647 - text width; each line starts at x = -1 - target and moves `x += target * dt * 2` until the target. Line k starts to move 0, 0.5, 1.0, 1.5 s after the start.
  (Speed is constant, `2 * target` per second, so a line arrives after `(1 + 2 * target) / (2 * target)` s after it starts to move.) The overlay runs as long as the movie: comp.wmv 7.80 s, round.wmv 5.67 s (`music-speech-movies.md` 4.1, 4.2; the lengths in the file headers are wrong).
  0x43: cup title; `DIFFICULTY: EASY`. 0x42: `ROUND: n`; `TRACK: region - name`; `LAPS: n`; `RACE TYPE: name`.

## 4. Shuffle Challenge

28 challenges, each belongs to a car: CARDATA.DAT `:CHALLENGE_FILENAME` (car +0x33; race file in DATA/ASCII/GAMEPLAY), `:CHALLENGE_THEME_TYPE` (car +0x15c), `:TOKEN_FILENAME` (+0x23), `:TOKEN_TEXT_ENUM` (+0x48).
Challenge id = car index. Screen CHALL.UI (module 2): first a theme, then one of its four cars; themes in this order on screen (0x4ace70), cars in car database order.

| # on screen | theme id | text | shield model | car (index), race file, track, mode, laps |
|---|---|---|---|---|
| 1 | 6 | OPEN-TOPS | SHD_TBRD | 46_CONVERTIBLE (2) OPEN_1: JAPAF RACING 1; GALAXY_64 (7) OPEN_2: FUKUOKA DRIVING_SKILLS 2; INDIGO (69) OPEN_3: TOVAL1F RACELINE 6; EX (114) OPEN_4: ICEBF SECONDS_OUT 1 |
| 2 | 4 | EURO DESIGNS | SHD_MUS | CAPRI_RS2600_70 (16) EURO_1: BAYB ELIMINATION 3; PUMA (34) EURO_3: OVAL2F RELAY 3; MONDEO_ST220 (42) EURO_2: NTOWN1R RACING_BOOST 4; RS200 (109) EURO_4: JUNGB DRIVING_SKILLS 2 |
| 3 | 2 | TRACK BEASTS | SHD_GEN | TAURUS_STOCK_A (72) TRACK_3: FUKUOKA DUEL 3; FORD_GT (73) TRACK_1: BAYAF TIMEATTACK 3; FR100 (75) TRACK_2: ENGCR DRAFTING 2; SHELBY_GR1 (79) TRACK_4: OVAL1F DRIVING_SKILLS 2 |
| 4 | 1 | OLDIES | SHD_CON | TBIRD_62 (6) OLD_3: BEACH1F DUEL 3; FALCON_XY_HO (15) OLD_2: FLORA RELAY 3; GRAN_TORINO (25) OLD_1: DTOWN2F TIMEATTACK 3; F1_1948 (81) OLD_4: PACCF SECONDS_OUT 1 |
| 5 | 3 | BASE MODELS | SHD_GT | ESCORT_DX (13) BASE_1: JAPAR SECONDS_OUT 1; CAPRI_78 (27) BASE_2: ENGAF DRAFTING 2; MUSTANG_2005_V6 (45) BASE_3: SANTA1F OVERTAKE 2; F150 (85) BASE_4: ALASCF DRIVING_SKILLS 2 |
| 6 | 7 | WORKHORSES | SHD_TRCK | POWERSTROKE (31) WORK_1: SANTA2F DRIVING_SKILLS 2; F100_1956 (82) WORK_3: ALASBF OVERTAKE 2; F350 (90) WORK_4: DESAR DUEL 3; F150_2004 (92) WORK_2: PACAR SECONDS_OUT 2 |
| 7 | 5 | HOT HATCHBACKS | SHD_SVT | FOCUS_FR200 (59) HATCH_3: TOPAN2F OVERTAKE 2; VISOS (62) HATCH_1: FWAY1F DUEL 3; FOCUS_AIR_FORCE (78) HATCH_2: TSCHILT RELAY 3; RS500_RALLY (110) HATCH_4: PACBR TIMEATTACK 4 |

CHALL.UI texts: title "SELECT CHALLENGE THEME" (0xc7), then "CHALLENGE" (0xc6); second page: car text, `TRACK : name`, `CHALLENGE : mode name`, map, mode icon. Each car picture has three dots INDICATION_EASY / _MEDIUM / _HARD: result r
lights the first r dots, green (94,204,74), yellow (255,255,102), red (204,51,0), others (52,52,52) (0x4acf60, 0x4ad490). A locked challenge: picture tinted (155,155,155), LOCKED banner, no entry. The first page shows the four pictures of
the focused theme. Theme speech 0x80, 0x82..0x87 for theme ids 1..7 (0x51d7e0).

Flow: module 2 DONE sets the current car and loads the race file (0x49cff0). INSTRUCTIONS (0x17, INSTR.UI): mode name, icon, rules text, the rewards as models (paint can if the car has more than one livery, the car, the token; present
whatever is unlocked already, but the can and the token are **faded by the chosen difficulty**: EASY both faint, MEDIUM can solid, HARD both solid; `ui-career.md` 6), DIFFICULTY EASY/MEDIUM/HARD (starts with the profile's, stored back, a change sets the changed flag) and "LET'S RACE!!!" which starts the race. The player's car, the rivals and all rules are the file's.

After the race: RACE_RESULTS (CHALLENGE RESULT PASSED/FAILED ...) -> modes RACING 1, ELIMINATION 3, DUEL 5, TIMEATTACK 11: TRACK RECORDS -> **won and the difficulty played is higher than the stored result** (0x4a28d0): DRIVER_RATING ->
rewards; otherwise straight to the reward chain -> RACE_END (VIEW REPLAY, RETRY, EXIT) + autosave. EXIT returns to the challenge select. Storing (0x4a2710, only when won = results +0): `if value(new) > value(old)`: result = difficulty 1..3.
Winning on HARD at once stores 3; EASY and MEDIUM never have to be done. A lost challenge changes nothing.

## 5. Driver rating (gd_funcs.c)

Static tables in the exe: challenge value by result 0x591860 = 0, 1, 2, 5 (none, EASY, MEDIUM, HARD); cup value by place 0x591844 = 0, **10, 6, 4** (0 for 4th to 6th); rating thresholds 0x591870[1..6] = 0, 20, 50, 100, 180, 280.

`points` = sum of the 28 challenge values + sum of the 14 cup values (always recomputed, 0x4a22a0; most 28*5 + 14*10 = 280). `rating` = the highest i with points >= threshold[i]. Profile +0xbc points, +0xc0 rating (0 = nothing done yet, shown as 1).

| rating | text |
|---|---|
| 1 | QUALIFIED (`TXT_DRIVER_RATING_ROOKIE`) |
| 2 | AMATEUR |
| 3 | SEMI-PRO |
| 4 | PRO |
| 5 | EXPERT |
| 6 | SHUFFLE LEGEND (`..._FORD_LEGEND`) |

Bar inside the rating (0x4a10c0): 0 if points == threshold[r], else `ceil((points - threshold[r]) / (threshold[r+1] - threshold[r]) * 100)`. Percent complete (0x4a1140): `ceil(points * 100 / 280)` limited to 0..100. Both ceilings are real
(0x5343c4), computed in 53 bits with truncation, and give:

| points (EMU) | 0 | 1 | 5 | 7 | 10 | 11 | 15 | 17 | 19 | 20 | 21 | 27 | 49 | 50 | 75 | 99 | 100 | 107 | 147 | 179 | 180 | 200 | 279 | 280 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| rating | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 2 | 2 | 2 | 2 | 3 | 3 | 3 | 4 | 4 | 4 | 4 | 5 | 5 | 5 | 6 |
| bar | 0 | 5 | 25 | 35 | 50 | 55 | 75 | 85 | 95 | 0 | 4 | 24 | 97 | 0 | 50 | 98 | 0 | 9 | 59 | 99 | 0 | 20 | 99 | 0 |
| complete | 0 | 1 | 2 | 3 | 4 | 4 | 6 | 7 | 7 | 8 | 8 | 10 | 18 | 18 | 27 | 36 | 36 | 39 | 53 | 64 | 65 | 72 | 100 | 100 |

Sequence (EMU, points after each): challenge EASY 1 · same again 1 · same HARD 5 · same MEDIUM 5 · another MEDIUM 7 · cup 1 third 11 · second 13 · first 17 · third 17 · cup 2 fifth 17 · fourth 17 · first 27.
LIVE: cup 1 won: 10, rating 1; then one challenge on HARD: 15, summary shows 6%.

**DRIVER_RATING screen** (module 0xa, DRRAT.UI, 0x4d05f0): title "DRIVER RATING POINTS AWARDED", rows challenge HARD / MEDIUM / EASY or cup 1st / 2nd / 3rd, `RATING: name`, and the bar of the rating, starting at the old percentage.
Only the rows newly earned are shown lit and counted: from the row above the old result up to the new one (old none, new HARD: EASY, MEDIUM, HARD; cup old 3rd, new 1st: 2nd, 1st). 1.5 s after the screen opens, and 1.5 s after the previous step ended (0x55bb50), the next row starts, bottom first: its bar, which stood at full length, **drains to 0 in 1.0 s**, and the rating bar
grows in the same 1.0 s by (value of the row - value of the row below) / (threshold[r+1] - threshold[r]). Colours: bottom row (255,249,135), middle (113,194,0), top (173,44,75); the growing part of the rating bar has the row's colour. When the rating bar is
full it empties, the next rating's name flashes in and its speech plays (0xd5 AMATEUR, 0xd9 SEMI-PRO, 0xd8 PRO, 0xd6 EXPERT, 0xd7 LEGEND), and the rest is added, rescaled to the new range. At LEGEND it stays full. Sound 0xf loops while a bar moves.
The flash of a new rating also takes 1.0 s. The Enter prompt is there from the start and Enter leaves at any time (the result is already stored when the screen opens, 0x4d05f0). Exact state machine and live times: `ui-career.md` 14.

## 6. Ford Collection, quick race, split screen

Free races (flow type 2 subtype 3, 1, 3): mode, car, track, options (`modes-standard.md` 2). They give **no points, no rewards, no cup or challenge results**; only lap records (`save-profile.md` 4.3), and TIMEATTACK in the collection chases the profile's own record.
Locked items (never in the shipped data): a car, track, race type or cup whose bit is clear is drawn dark (car picture 0x60) and cannot be chosen (0x4abe80 car: also MODEL_T is always allowed in the cup car select).

## 7. Details, statistics, trophies, help boxes, cheat

**Help boxes.** Profile +0x8c, i32[5]: set to 1 when results are closed: [1] challenge, [2] collection, [3] cup, [4] quick race or split screen (0x4a0d80). While 0, entering the page shows a message box (icon `!`, OK) over it and plays a speech:
[1] challenge select 0x1c2 / 0xad, [2] collection mode page 0x1c3 / 0xb0, [3] competition select 0x1c5 / 0xb1, [4] split-screen mode page 0x1c4 / 0xbb (0x4ac01b, 0x4adb52, 0x4af16c). Not shown when the page is reached with BACK. They come
again at every entry until a result has been seen. (So this field *is* read, contrary to the note in `save-profile.md`; and cup results 4..6 are stored, section 3.4.)

**DRIVER DETAILS** (module 8): SUMMARY, RECORDS, TROPHIES.
- SUMMARY (STATS.UI, 0x4c3c50, title "VIEW YOUR GAME STATISTICS"): `PLAYER:` profile name · `RATING:` rating text · big percentage `%3d` + `%` counting up from 0 at `complete * 1.4285714626312256` per second (0.7 s) ·
  VEHICLES `%d/%d` = count(1)/size(1) (148/148) · RACE TYPES count(5)/(size(5)-1) (11/11) · TRACKS count(11)/size(11) (125/125) · TROPHIES count(12)/(size(12)-2) (n/3).
- RECORDS (module 0x4a, DHSC.UI): `save-profile.md`.
- TROPHIES (TROPH.UI, module 0x40; rows in this order LIVE): SHUFFLE CHALLENGE TOKENS (28 icons, 2 rows of 14), SHUFFLE CHALLENGE SHIELDS (7), SHUFFLE COMPETITION CUPS (14), FORD RACING TROPHIES (3). Collected icons are bright, others dim. Enter
  goes into the icons; a collected one shows its turning 3D model (`3ddata\ui\`), any one shows its name. Orders: tokens by theme 6, 4, 2, 1, 3, 7, 5, inside a theme in car database order (names `:TOKEN_TEXT_ENUM`, so e.g. EURO DESIGNS
  reads 1, 3, 2, 4); shields theme 1..7 with the theme texts; cups 1..14 with the cup titles; trophies 1 CHALLENGE, 3 COMPETITION, 4 FR3: "SHUFFLE CHALLENGE TROPHY", "SHUFFLE COMPETITION TROPHY", "FORD RACING 3 SHUFFLE TROPHY".

**Cheat** (ga_cheat.c, 0x49ff10; LIVE). Main menu (module 0x13) only: **hold C** and press UP, DOWN, LEFT, RIGHT, LEFT, DOWN, UP, RIGHT, DOWN, UP (table 0x591808 of key codes, 10 keys). Only the four arrow keys are listened to; a wrong arrow resets to the start (and is not itself taken as a first key); after a complete sequence it can be typed again; releasing C ends it.
C only starts it while the main menu is open and not closing (0x49ff10). **While C is held nothing but the four arrows and the release of C is bound** (0x477a90 puts the key set 0x49ffe0 over that of the menu): the cursor stays where it is and Return does nothing (LIVE), so the page cannot change in the middle of it.
Effect (0x4a0250): all bits of types 1, 2, 3, 4, 5, 6, 9, 10, 11, 12 (except trophy 2) set, every challenge result HARD, every cup 1st, points 280, rating 6; sound 0xb, speech UI_MAIN_CHEAT_ACTIVATED 0xaf, changed flag set (saved
when the main menu is left). HARD goes to **all 148 cars**, not only the 28 with a challenge, and the 280 points are set, not counted: the next recount (any challenge won, any cup ended in place 1 to 3) gives 148 * 5 + 14 * 10 = **880** points, still rating 6 and 100% (EMU). Summary then: 100%, SHUFFLE LEGEND, 3/3. No other cheat exists; the profile's cheat flag is never set.

## 8. Not determined

- The movies are not visible in the harness (stubbed), so the look of the intro overlays is from code only (UNVERIFIED live).
- Poses, scales and lights of the 3D models on INSTRUCTIONS, REWARDS and TROPHIES: see `ui-career.md` 6, 13, 16, 17.

## 9. A whole career beside the port

`career_walk.py` plays the plans in `career_walk.txt` in the running original and in the port, with the same keys, the same clock and the same changes of the races, and compares after every pass of
the main loop: gameflow, clocks, generators; at every page and event the 223 pieces of memory that the save file holds (section 2 of `save-profile.md`); the race bit by bit when it is loaded and every
half second; the finished pictures of the pages; the save files. Cars are put before the finish of each lap (0x50b1f0), so most races end by their own rules in the wanted place; DRIVING_SKILLS, SECONDS_OUT, DRAFTING and some OVERTAKE races
are ended with END RACE and get their result by writing the results record.

| plans | what | passes | races | found |
|---|---|---|---|---|
| `one` .. `five`, `end` | from no save file to 280 points, 14 cups, 28 tokens, 7 shields, 3 trophies: every cup won, cups 1, 2, 3, 6, 10 and 14 also in lower places, with rounds in place 1 to 6 and unfinished, resumed, retired and replaced; all 28 challenges won, some lost, repeated or won on easier levels before | 166157 | 135 | nothing in the career; save files equal byte for byte |
| `new` | the same kinds of events in short (test `fr3-play/tests/career.rs`, with `end`) | 17851 | 13 | nothing |
| `free`, `rest`, `record`, `split`, `choice` | quick races 1 to 6, FORD COLLECTION in all modes, TIMEATTACK against the driver's own time, split screen | 46000 | 28 | the port took the car of a quick race for the chosen one: the car page of the collection opened with its class. In the original only the car page, a challenge and a cup's round choose a car (0x49c780) |
| `damaged ..` | save files with a wrong hash, empty, cut in the header or in the records, with a missing piece, without a driver, with a free slot chosen, with results, options and places that do not exist | 30000 | 3 | byte +3 of a record, which nothing writes, stays 0 after a cut file |
| `others`, `cheated`, `manual` | two and three drivers in one save file, each with his own cup and results, one replaced by a new one; the cheat, then a challenge (880 points) and a cup; cups 4, 5, 7, 8, 9, 11 and 13 also in the places 2 to 6; results that are no better; AUTOSAVE off with SAVE GAME by hand | 76841 | 60 | nothing; save files equal byte for byte |
| `flags` | a save file whose flags are neither 0 nor 1, with 100 challenges and 9 cups that count and results that do not exist | 8744 | 4 | flags came back as 1; the dots of a result above 3 were lit; TRACK RECORDS shows only rows marked exactly 1 |
| `drive1` .. `drive4` | races driven with the arrow keys from the start to their own end: DUEL, DRIVING_SKILLS, RACELINE, OVERTAKE, SECONDS_OUT, DRAFTING, RELAY and a round of cup 1; none was won | 84364 | 8 (and 2) | nothing |

With `-- --drawn` the port draws every picture, not only the compared ones. Then moving textures, water and fans behind the pages stand as in the original too: FWAY1F behind DRIVER RATING
differs in 8 pixels instead of 15228. The large differences of walks without it come from there.

In the RELAY races (FLORA, TSCHILT) the exhausts of a car that fades in smoked a tick too early in the port (`effects.md` 4.5); with that mended the same race is equal in every pass.
