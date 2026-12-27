# Career and race-end screens (label ui-career)

Modules: SINGLE PLAYER 0x3d · COMPETITION select 7, details 6, intros 0x43, 0x42 · CHALLENGE 2 · INSTRUCTIONS / RACE RULES 0x17, 0x34 · PAUSE 0x35, 0x36 ·
RACE_RESULTS 0x3a · ROUND_RESULTS 0x44, STATUS 0x45 · TRACK RECORDS 0x16 · END_OF_ROUND 0x47 · END_OF_COMPETITION 0x48 · DRIVER_RATING 0xa · REWARDS 0x3b · RACE_END 0x38 ·
DRIVER DETAILS 8, SUMMARY 0xe, RECORDS 0x4a, TROPHIES 0x40.

This document gives what the code does **on top of the `.UI` files**. Every position, size, colour, timing and connection not mentioned here is the file's. Read first: `ui-engine.md` (objects, channels, bar,
standard show 8.3, accept 8.5, message boxes), `progression.md` (rules, order of screens, points, rewards, texts), `race-flow.md` 4 (routing), `save-profile.md` (records).

**Evidence.** Listing of the running code (`scripts/reference/probes/ui-career_lift.py START END` prints it with resolved values), data tables in the exe, and live sessions at 640x480 (`ui-career_live.py`, 100 Hz
object tree; `ui-career_check.py` also logs every UI sound). Pictures and object trees of every screen: `artifacts/reference/work/ui-career/{a,b,c,d,e,f}/*.png, *.txt, *.jsonl`. Not proven = UNVERIFIED.

**Corrections to other documents (all seen live).**
1. DRIVER_RATING: a row's bar does not grow. All newly earned bars stand at full length from the start; one after the other they **drain to 0** while the rating bar fills (section 14). The Enter prompt is there from the start.
2. The INSTR.UI reward models fade with the chosen difficulty (section 6); they are not "always shown" at full strength.
3. The font parser accepts a tag **without its leading colon** (`POSITION_START` in CMPSL.UI's COMP_ICON_6): the icon stands at the file's (0.314063, 0.510417). A rebuild's parser must do the same.
4. The leading `!!clone!!` of car names is **displayed** (records tables, live). It is not stripped.
5. `:COLOUR 96 96 90 255l` style numbers with a trailing letter are read as the number.

## 0. Conventions

"show A" = `4a2940` (title, bar icons on, back icon and text on, standard button colours, enter animation). "show B" = `4a29f0` (no title). "overlay" = `4a2a90`: SCREEN CLEAR 0, colour (0,0,0,64), bar set up, button colours,
enter animation; **no title or back icon handling**. "accept" = `4a3670` (0.333 s, `ui-engine.md` 8.5). "quick exit" = `4a3860(screen, 0)`: input off, focus object unpressed, module DONE **in the same frame, no animation**.
"restart X" = `4825f0`: restart all channels of X and its children. "bar to X" = `4a3d60(screen, X, 0, ..)`: arrows off, icons on, bar slides to X's position (0.1667 s).
Colours are R G B A. `T[..]` are text names' English values. Sounds: moving focus 16 vertical / 8 horizontal, accept 1, back 2, refused 9.

Light overlay button colours ("light"): text (155,155,155,255), focused (206,206,206,255); disabled (50,50,50,102). They replace the menu's (50,50,50) / black on PAUSE, RCEND and VIEW REPLAY.

**Message box** `4b8020(text, two buttons, callback, clear)` (geometry: `ui-front.md` 9): full-window gradient, sign (question mark with two buttons, else exclamation mark), text, buttons. The code also sets a title (`CONFIRM?` 0x1ab with two buttons, else 0x1ac) but its object MSGBOX_OBJ_4 is **always hidden: no title is ever shown** (every box captured). With two buttons they are placed at x = 0.5 - w and 0.5, **focus on the second (right)**, which is NO / CANCEL; one button: OK, centred. LEFT/RIGHT move.
Closing gives the focus back to the object that had it. ESC does nothing while a box is open (`ui-engine.md` 7.4: sound 9).

**List boxes** (`48d2e0` add, `48d0f0`): a row is an AREA of the list's width, `h = lineheight(font) / list height`. The first row stands at the list's top; the next one at `y = (max row y + its h + spacing - list y) / list h`, in pixels at the moment of filling
and stored as **fractions of the list box**, so rows stretch if the box changes its size later (RCRES). spacing = list data +0x1a4 in pixels, set by code: CMPDS 1.7, HIGH 4.3, RCRES 0, CMPR 0.

Ordinals = digits T[0x2c3..0x2c8] `1`..`6` + suffix T[0x2cd] `ST`, T[0x2cb] `ND`, T[0x2cc] `RD`, T[0x2ce] `TH`.

**Wide window** (live: CHALL at 1280x720; CMPSL, CMPDS, PAUSE at 854x480): every box above keeps its place inside a 4:3 column in the middle of the window (854x480: 640 px starting at x 107). Banner, title and highlight bars, tables and the pause menu's dark box end at the
column's edges; only the background gradient and the 3D race fill the window. Rules: `addons-plugin.md`. All screens of this file at 1280x720 and 1920x1080: `ui-career_port.py`.

## 1. SINGLE PLAYER, FORD.UI (`4b3c10`, show `4b3ce0`, focus `4b3d40`, accept `4b3e00`)

Show A, title T[0x1bb] `CHOOSE A GAME TYPE`. Rows (texts set by code): 1 `SHUFFLE COMPETITION` 0xc0, 2 `SHUFFLE CHALLENGE` 0xb5, 3 `FORD COLLECTION` 0xb6, 4 `DRIVER DETAILS` 0xb7, 5 `SAVE GAME` 0xbd; UP/DOWN wrap.
Focus on show = the row of the last chosen type (gameflow `+0xb98`: 1 competition, 2 challenge, 3 collection, 4 driver details, 5 save game; only read when the flow type is 2), else row 1. Live boxes: rows x -288, y 168 / 193.9 / 221 / 249 / 277, right edge of the text 325; title y 136.1; bar at the row, icons at its right end (ring x 325).

Accept with speech, played only if the help flag of the page is already set (then the page itself stays silent): row 1 flag[3] UI_COMP_COMPETITION_INTRO 0x9b, row 2 flag[1] UI_CHALL_FORD_CHALLENGE 0x81, row 3 flag[2] UI_COLL_COLLECTION_INTRO 0x8a,
row 4 always UI_MAIN_DRIVER_DETAILS 0xb5, row 5 none. If the flag is 0 the page plays its own help speech instead.

## 2. Competition select, CMPSL.UI (`4af010`, show `4af0a0`, keys `4af290`, accept `4af3a0`)

Show A, title T[0x1be] `CHOOSE A COMPETITION`. The only focus object is MAIN_COM_BUTTON; the arrow keys call its event handler, which moves the *selected cup* s = 0..13.

**First cup on show**: the last cup looked at since the program started (`591be4`); on the first visit always **cup 1** (`591be4` starts at -1 and `4af139` makes it 0), also when another cup is in progress. (The code before it computes the chosen
cup, or the first unlocked one if that is locked, but its result is always overwritten at `4af14f`. Live: chosen cup 3 → cup 1 shown.)

**Icons** (`4af520`, every show): COMP_ICON_n texture `GRAPHICS\GAME\CMPICON\<ICON_FILENAME>`; tint by stored result r:

| state | tint (both ends of the colour channel) |
|---|---|
| locked | 102 102 102 255 |
| r = 0 not raced | 126 159 171 255 |
| r = 1 | 255 249 135 255 |
| r = 2, 3 | 165 233 239 255 |
| r = 4, 5, 6 | 126 159 171 255 |

Cup 14 is skipped by this code when index >= 14 only, i.e. never (cup 14 is index 13); it has the same tints (live).

**Halo** (`4af730`): COMP_HALO box = icon box grown by 2 px on each side: `x = ix - 2/W, y = iy - 2/H, w = iw + 4/W, h = ih + 4/H` (W, H = back buffer in pixels, icon values are its fractions). It **jumps**; start = end, no animation. Live cup 1: 46, 179.1, 72 x 72.

**Lines** (LINE_PLOTER's draw callback `4af9d0`, so above the banner and bar, **below** halo and icons): straight lines between icon centres, half thickness `H * 0.004881999921` (`419700` draws **that much on both sides** of the line, so it is 4.7 px wide at 480: measured 5 rows), colour (51,51,51,255) if the *target* cup is unlocked, (102,102,102,255) if locked.
From each cup (1-based) to: 1: 2,3 · 2: 4,5 · 3: 5,6 · 4: 7 · 5: 7,8 · 6: 8 · 7: 9,10 · 8: 10,11 · 9: 12 · 10: 12,13 · 11: 13 · 12: 14 · 13: 14. They do not fade with the screen.

**Keys** (jump tables `4af1b0..4af288`; new cup for cup 1..14; `-` = no neighbour: **the cup stays and no sound is played**, `4af31c`; every key of every cup pressed live):

| from | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| RIGHT | 2 | 5 | 5 | 7 | 7 | 8 | 10 | 10 | 12 | 12 | 13 | 14 | 14 | - |
| LEFT | - | 1 | 1 | 2 | 2 | 3 | 5 | 5 | 7 | 7 | 8 | 10 | 10 | 12 |
| UP | - | - | 2 | - | 4 | 5 | - | 7 | - | 9 | 10 | - | 12 | - |
| DOWN | - | 3 | - | 5 | 6 | - | 8 | - | 10 | 11 | - | 13 | - | - |

A key that moves plays sound 8; every key refreshes halo and texts. Locked cups are selectable. Key repeat as usual.
MAIN_COM_BUTTON = cup title; COMP_DESC_TEXT = `"%s : %s\n%s : %s"` (`progression.md` 3.5). No text animation; the bar stays.

**Enter**: locked: sound 9. If a *different* cup is active, has rounds left and at least one round raced: message box T[0x512] with that cup's title in it, buttons `OK` 0x2b9 / `CANCEL` 0x2aa (focus CANCEL); OK does the same as below. Else accept, module value = the cup, speech = the cup's `:SPEECH_TYPE` (record +0xb4).
ESC: back. **Help box** when not reached with BACK and flag[3] = 0: text 0x1c5, speech UI_MAIN_COMPETITION_INTRO 0xb1; it covers the screen; closing it stops the speech.
Live boxes: title 113, 96, 640x18; button and bar 120, 315; text 147, 345; back icon 148, 413.

## 3. Competition details, CMPDS.UI (`4ae160` show, `4ae330` fill, `4aeef0` page turn)

Show A, title T[0x2dc] `COMPETITION DETAILS`. Focus ACCEPT (text = cup title). LAUREL as in the file; TABLE_BODY_GRAPHIC_CENTRE = the cup's CMPICON picture, tint (255,255,124,255) from the file. TABLE_DIFFICULTY = EASY / MEDIUM / HARD.

Order of appearance: header, list, footer texts, laurel and centre picture are hidden until TABLE_BACKGROUND (grows from the middle, 0.1667 s) has arrived (`4aeca0`); then they are shown and restarted (they slide in from the right in 0.1667 s).

List rows: font 2, spacing 1.7 (section 0), colour (200,200,200,255). Live: first row top 163, pitch 18.7 at 640x480.

| page | header 1 / 2 / 3 | columns |
|---|---|---|
| ROUNDS (start) | T[0x2dd] ROUNDS / T[0x30a] POSITION / T[0x2df] POINTS | `"%d:"` n · full track text (`PACIFIC DRIVE - WHITE SANDS`, never cut, no mode) · place `1ST`.. or `-` · points of the round, `0` if not raced |
| LEADERBOARD | T[0x2ae] DRIVER / hidden / POINTS | `"%d:"` place · car text (short name `527970`) · - · total; the player's row (255,255,153,255) |

Footer: `"%s: %d"` TOTAL POINTS of the player. Texts below: `VEHICLE CLASS:` + class of the recommended car; `REWARDS:` + list (`progression.md` 3.5).

**C** (only when at least one round has been raced; else icon and text are hidden and the key is not bound): text and list turn: `4aeef0(1)`: the three text areas get animation type 1 (BACKWARD) and restart, so they slide out to the right in 0.1667 s; when the header (TABLE_HEADER_TEXT_AREA) has left, the
page's texts are exchanged and they slide in again (type 0). VIEW_LEADER_BOARD_TEXT changes at once: page rounds T[0x2e0] `VIEW LEADERBOARD`, page leaderboard T[0x499] `VIEW ROUNDS`. Icon PCKEYC. The page is ROUNDS again on every show. No sound is played (live).

Enter: accept (header, list, footer, laurel and centre picture are hidden first, `4adf80`). ESC: back to CMPSL. Going back does not restore a cup dropped by opening this one.

## 4. Intros 0x43 and 0x42 (CMPIN.UI, RNDIN.UI: empty screens)

Movies `anims\ui\comp`, `anims\ui\round` with sound volume = the profile's effects volume; text overlay as in `progression.md` 3.5, per drawn frame:

    band: rectangle (0, trunc(H * 0.71875)) - (W, trunc(H * 0.4167000055 + H * 0.71875)), (0,0,0,175)
    x_k(target) = 0.8926470279693604 - textwidth_k / W;  first frame: x = -1.0 - target
    y_1 = 0.75416702 (font 1); y_2 = lineheight(font 1)/H + 0.7541670203 + (8 / H as INTEGER division = 0); next: + lineheight(font 2)/H, again + 0
    then each frame: if x < target (and clock > 0, 0.5, 1.0, 1.5 for line 1..4): x += target * dt * 2, not beyond target;  clock += dt

Each line is drawn with x W and y H **cut to whole pixels** (`40e720`, `41f1b8`), at 640x480 without a filter. Text colour (206,206,206,255). Module DONE when the movie ends or is skipped.

## 5. Challenge select, CHALL.UI (`4abf50` init, `4abfb0` show, keys `4ac050`, accept `4ac1d0`, layout `4ac430`, `4aca30`)

One screen, state `8da2a0`: 1 theme page, 2 leaving it, 3 car page, 4 leaving it. Theme order on screen → theme id: 6, 4, 2, 1, 3, 7, 5. Buttons (ids): the file's seven `*_BUTTON`; row pitch is made equal: `y_k = y_1 + (k-1)(y_2 - y_1)` (`4ad810`), live 151.. pitch 23.

| | theme page | car page |
|---|---|---|
| background | GRADB.PSD | GRADY.PSD |
| title | T[0xc7] `SELECT CHALLENGE THEME`, y 0.2583329976 | T[0xc6] `CHALLENGE`, y 0.1666660011 |
| CAR_BKGND_STRIP y | 0.6812499762 | 0.2895829976 |
| shown | banner, logo, 7 theme buttons, 4 pictures | THEME_TITLE_TEXT (car name), TRACK_DESC, CHALLENGE_DESC, 4 pictures, map, mode icon |
| pictures y start → end | 1.6895829439 → 0.6895830035 | 0.6895830035 → 0.3000000119 |
| pictures offset, k = 1..4 from the left | k * 0.0333329998 s | **(5 - k)** * 0.0333329998 s: the right one starts first |

While a page is left (states 2 and 4; table `591b38`) the pictures stand still at their end y.

Pictures: CAR_ICON_1..4 = thumbnails (`ui-race-setup.md` 3.4; the livery that **player 2** chose last for the car: `4ac8c8` passes 1, and the players are 0 and 1) of the theme's cars in car database order. Three dots each (`4ad3c0`): GRAPHICS\GAME\DOT.PSD, child of the picture, size 0.167 x 0.205882 of it, y 0.764705, x = 1 - 0.167 k for k = 1 HARD, 2 MEDIUM, 3 EASY;
colour off (52,52,52,255), lit EASY (94,204,74), MEDIUM (255,255,102), HARD (204,51,0). A result r lights the dots 1..r. Locked picture tint (155,155,155,255), else white.

Theme page: a theme without any unlocked car is greyed (50,50,50,127) and skipped (its neighbours are linked round it); none here. Focus on the first show: OPEN-TOPS, else the last chosen theme. Moving the focus: bar slides, the pictures change and **restart**: they come from below the screen again with their offsets.
Enter: speech of the theme (id 1..7: 0x80, 0x82..0x87), state 2: the buttons slide out to the right during the accept animation (0.333 s) while the pictures and the strip stay; then background, title and strip change at once, state 3 opens with the standard enter animation and **only now** the pictures travel from y 0.6896 to 0.3, the right one first (0.1667 s each). (Live: `b/chall_acc.jsonl`.)

Car page: focus = first unlocked car of the theme; LEFT/RIGHT (file connections), UP/DOWN nothing. When the pictures have arrived (`4acef0`): highlight, map and mode icon appear.
On focus: ICON_SELECTION_HIGHLIGHT := picture box moved by (-2/W, -2/H) (its size is the file's), colour (255,255,51,255), locked (255,0,0,255) with the LOCKED_BANNER (slides in; LOCKED_TEXT when it has arrived); THEME_TITLE_TEXT = the car's text (record +0x44, long name);
`TRACK : <track text>`, `CHALLENGE : <mode name>`; RACE_TYPE_GRAPHIC = mode icon; map = ribbon picture of the track drawn over MAP_AREA's box (stretched to it, white, no fade seen). All at once.
Enter: unlocked: speech UI_CHALL_CHALLENGE_SELECTED 0x7f, accept with ICON_SELECTION_HIGHLIGHT as the focus object (so the yellow frame blinks); the strip and the three other pictures fade out (their colour start gets alpha 0 for the way back, `4acb23`, `4accb9`; from the code), the chosen one stays opaque; then DONE. Locked: nothing happens, **but the accept sound 1 is played** (live).
The highlight (88.4 x 72 at 640x480, picture 84.7 x 68) is drawn **below** the pictures: 2 px show at the left and the top; at the right the next picture covers it, and the 2 px at the bottom look much thinner (live; at 1280x720 all four sides of the first picture show).
ESC on the car page: state 1 at once with the theme focused (the pictures come up from below again); on the theme page: back. Reached with BACK from INSTRUCTIONS: opens directly on the car page (state 3); the focus is the first unlocked car, not the last one (from the code).
Help box on entry, flag[1] = 0: 0x1c2, speech 0xad.

## 6. Instructions and race rules, INSTR.UI (`4b5d40` show, keys `4b6240`, accept `4b61b0`)

Mode record (`4b5da3`), before and during the race alike: flow 1 the mode of the current race (`+0x30`); flow 2 type 2 the mode in the challenge's race file; all others the chosen mode (`+0xc2c`).

| | before a challenge (0x17) | from the pause menu (0x34) |
|---|---|---|
| show A | title = mode name, bar icons + back | title = mode name, **bar icons off**, back on; then TITLE and MENUBAR are hidden |
| screen | GRADB.PSD, CLEAR 0 | no picture, CLEAR 1; IN_GAME_DARK_STRIP shown |
| text colours | INSTRUCTIONS (50,50,50), MODETITLE black, BACK_TEXT black | (206,206,206), (206,206,206), (204,204,204) |
| BACK_ICON y / BACK_TEXT y | 0.8520799875 / 0.8333330154 | 0.6207979918 / 0.6020479798 |
| rows, models | DIFF, DIFFNUMBER, RACE; models | all hidden |
| focus | DIFFICULTY | RACE (hidden): Enter gives sound 9, ESC goes back |

MODEICON centred on the screen in x (its y is the file's): mode icon, colour (255,249,135) from the file. MODETITLE = mode name, INSTRUCTIONS = record +0x68, which is the file's DESCRIPTION_TEXT, not HELP (+0x60).

DIFFICULTY row: LEFT / RIGHT 1..3 with wrap, sound 8; value text EASY 0x10d / MEDIUM 0x10f / HARD 0x10e; arrows both sides. Starts with the profile's skill. Enter on it: sound 16, focus to RACE. Enter on RACE: **quick**: models freed, value stored, DONE at once, speech UI_MISC_LETS_RACE 0xca. UP/DOWN toggle.

Models (`4b6550`, 3D areas, section 16); shown only in a challenge:

| area | model | rotation yaw, pitch, roll (deg) | camera pos | camera rot yaw, pitch | light, ambient | reflection |
|---|---|---|---|---|---|---|
| CAR_SCENE_AREA | the challenge car, its current livery | 128.498642, 0, 0; **yaw += 0.05 per drawn frame** | car with > 1 livery line: (-0.3, 0.34, -12.2401848), else (2.5, 0.34, -12.2401848) | 1.0, 7.79999495 | default | yes |
| SPRAY_CAN_SCENE_AREA (only if > 1 livery) | `paint_can` of the always loaded set `3ddata\misc` (`517340`) | 182.501938, 0, 0 | (3.4999969, 0, -9.91013145) | 0, 9.39999962 | (200,200,200) / (200,200,200) | no |
| TOKEN_SCENE_AREA | `3ddata\ui\<TOKEN_FILENAME>` | 155.900314, 0, 180 | (-9.70012665, 0, -27.2505283), with one livery x = -7.61007881 | 0, 6.09999704 | (200,200,200) / (200,200,200) | yes |

Strength by difficulty (alpha byte with blending, `4a6ea0`): EASY can 45, token 35; MEDIUM can opaque (255), token 35; HARD both opaque (`4b62a3`; all three live). The car is always solid.

## 7. Pause, PAUSE.UI (`4bca20` show, accept `4bcd90`)

Overlay. Rows (object: shown text): RESUME `CONTINUE`, RESTART `RESTART`, RULES `RACE RULES`, OPTIONS `OPTIONS`, RETIRE `END RACE` (EXITREPLAY only in a replay: then RESUME and EXITREPLAY only). RESTART is missing in a cup and while there is a network session (`4bd290`: flow 2 and type 1, or `4929b0`; live); **RULES** is missing in a network game (`4bd06b`). **When a row is missing, the rows below it move up** to the previous row's y, but keep their own x (`4bd180`).
Item values: RESUME 1, RESTART 2, RULES 3, OPTIONS 4, RETIRE 5 (EXITREPLAY 5). Light colours. Player 2's pause (module 0x36): RULES and OPTIONS disabled (50,50,50,102), and the menu takes the keyboard and **player 2's pad** instead of player 1's (`4bcbdb` pushes `4a53b0`: `[5918e8]` = 1, so `4a53d0` installs his menu set).
Focus: RESUME (`8da7e4`) when opened, the last focused row when coming back from RULES or OPTIONS.
DARKBKG is fitted: `y = y(first visible row) - 12/H`, `h = y(last) + h(last) - y + 12/H`; it widens from the middle in 0.1667 s, and only then BUTTONSWINDOW (all rows) is shown (they do not slide).

PAUSEICON (the file's picture): three linear steps, starting when the screen opens; x 0.417 and w 0.166 throughout:

| step | y | h | seconds |
|---|---|---|---|
| 1 | -0.425 → 0.204 | 0.404 → 0.15 | 0.166667 |
| 2 | 0.204 → 0.031 | 0.15 → 0.256 | 0.066667 |
| 3 | 0.031 → 0.121 | 0.256 → 0.219 | 0.066667 |

RESUME, RULES, OPTIONS, EXITREPLAY: DONE in the same frame. RESTART: box T[0x2a3], END RACE: box T[0x2a2]; `YES` 0x2cf / `NO` 0x2b6, focus NO; YES = DONE with the row's value. ESC: no effect at all (its handler is empty; the back sound plays).

## 8. Race results, RCRES.UI (`4bdc50` show, Enter `4be000`, rows `4be240`, animation `4bf1b0`, `4bf930`, `4bfdc0`)

Overlay. Three pages of one screen, `591eac` = 0 emblem, 1 table, 2 leaving. No back.

**Emblem text** MODEICON and MODETITLE: quick race and challenge the mode of the race (`+0x30`), all others the chosen mode (`+0xc2c`) (`4bdcfd`, `4bddf9`); the rows always go by `+0x30`. MODETITLE = mode name; BUTTON1 (always the highlighted look, text (255,255,124)): flow 1, 2 (quick race, single player): results +4 = 0 → T[0x21a] `DNF`; else competition: the place `1ST`..`6TH`; else +0 won ? T[0x216] `WON` : T[0x215] `LOST`. Split screen: either player unfinished → `DNF`; won: +0x48 = 0 T[0x20c] `PLAYER 1 WINS`, 1 T[0x20d] `PLAYER 2 WINS`;
else T[0x207] `YOU LOSE`. Speech on show: modes ELIMINATION 3 and DUEL 5 when lost ELIMINATED_YOU 0x52, all other cases END_OF_RACE_FINISH 0x53; none for DNF, split screen and network.

**Enter 1** (page 0 → 1): `4bf930`, and speech except in split screen: won END_OF_RACE_YOU_WIN 0x55; lost END_OF_RACE_YOU_LOSE 0x54 (not in a competition). **Enter 2** (1 → 2): `4bfdc0`; when REEF has faded: DONE. Input stays on during the animations; Enter pressed early jumps to the next page's animation.

Boxes as x, y, w, h fractions; linear; "→" start to end. Delay / length in s.

| object | on show | then |
|---|---|---|
| REEF (laurel) | -0.1,-0.1,1.2,1.2 → 0.337,0.177,0.33,0.379, colour (255,249,135) (**alpha 0** → 255); 0 / 0.2333331; the next column starts when all its channels have ended | 0.309,0.145,0.384,0.438 in 0.0666666 |
| MODEICONBKG | 0.423,-0.365 → 0.423,0, size 0.156 x 0.365, (255,255,255,102); 0 / 0.1666665 | - |
| MODEICON | 0.437,-0.4 → 0.437,0.4, 0.13 x 0.092; 0.3999996 / 0.1999998 | → y -0.07, h 0.23 in 0.0666666 → y 0.168, h 0.169 in 0.0999999 |
| FLAGS | 0.292,-0.458 → 0.292,0.458, 0.42 x 0.175; 0.3999996 / 0.1999998 | with MODEICON: → y 0.088, h 0.408 (0.0666666) → y 0.279, h 0.31 (0.0999999) |
| MODETITLE | x 0.5 → 0, y 0.6, w 0 → 1, h 0.042; fill black 0 → 102, text (206,206,206) 0 → 255; 0.3999996 / 0.1999998 | |
| BUTTON1 | the same at y 0.652; 0.8333325 / 0.1666665. Its band **never** fades (in, or out on page 2): the attributes for end and start of the highlighted colour, 0x2f and 0x30, set those of the highlighted font colour (`47f6a4`, `47f6f2` call `8ca730`, `8ca830` like 0x32, 0x33) | |
| MENUBAR (Enter prompt) | hidden | shown when MODEICON's third step starts |

Page 1 (all delay 0, 0.1999998 s): REEF → 0.367,0.099,0.266,0.302 · MODEICONBKG → 0.447,0,0.108,0.25 · MODEICON → 0.458,0.117,0.084,0.115 · FLAGS → 0.358,0.19,0.288,0.213 · MODETITLE → y 0.419 · BUTTON1 → y 0.47 ·
LISTBOXBKG x 0.5 → 0, y 0.516665, w 0 → 1, h 0.281252, black 0 → 102; both lists shown (their texts are children, rows fade in with the list's channel). MENUBAR shown.
Page 2: REEF stays, alpha 255 → 0, 0.1333332 / 0.1666665 (its end = DONE, 0.30 s after the key) · MODEICONBKG y 0 → -0.25, same time · MODEICON y → 0.214, h → 0.083 in 0.0999999, then y → -0.214, h → 0.108 in 0.1666665 · FLAGS y → 0.27, h → 0.154 in 0.0999999, then y → -0.27, h → 0.213 in 0.1666665 ·
MODETITLE and BUTTON1 x 0 → 0.5, w 1 → 0, fading, 0.1333332 / 0.1666665 · LISTBOXBKG x 0 → 0.5, fading, **w stays 1** · lists hidden at once.

**Table rows** (every text but the two parts of `1ST - ELIMINATED!` goes through a buffer of 32: 31 characters are left of a longer one, which happens to the Spanish `NÚMERO DE RECOMPENSAS POR COMBOS:`) (left column LISTBOX1, right LISTBOX2; `"%s:"` unless noted; text (206,206,206,255), fading in from alpha 0; font 2):

1. Challenge: `CHALLENGE RESULT:` `PASSED` 0x20a / `FAILED` 0x200. Quick race, collection: `RACE RESULT:` `WON` / `LOST`. Competition and split screen: no such row.
2. Not in split screen or network: `DIFFICULTY:` + level, coloured EASY (123,212,0), MEDIUM (200,175,0), HARD (200,83,30), alpha 0 → 255. (Challenge uses text 0x1d8, others 0x194; both read DIFFICULTY.)
3. For each human p (split screen: first a row `PLAYER 1` 0x2bc / `PLAYER 2` 0x2bd with an empty right cell, and an empty row after the block). R = results record, all fields from `[0x5917b4]+0xc44`: +0 won, +4+4p finished, +0xc target, +0x10 count, +0x14 humans, +0x18 hit, +0x1c missed / needed, +0x20 gates, tokens or defeated, +0x24 combos, +0x28+4p place, +0x30 time left, +0x34 target time, +0x3c+4p best lap:

| mode | rows |
|---|---|
| RACING, BOOST, ELIMINATION | `TARGET POSITION:` `1ST` (not in split screen) · `YOUR POSITION:` place or `DNF` · if best lap > 0 `BEST LAP:` time. In a competition **only BEST LAP** if > 0 |
| RACELINE | the same, but TARGET POSITION also in split screen (`4bec5d` does not test it) |
| RELAY | the same as RACING, but in a competition too all rows (`4bedbf`) |
| ELIMINATION | place > 1 has ` - ELIMINATED!` added |
| OVERTAKE | `REQUIRED NUMBER OF OVERTAKES:` n · `NUMBER OF OVERTAKES:` n (both fixed English) · `FINISHING TIME:` = field +0x30 |
| DUEL | `DEFEATED:` `"%d / 6"` · `BEST LAP:` if > 0 |
| DRAFTING | `TIME REMAINING:` · `OPPONENTS DRAFTED:` `"%d / %d"` |
| DRIVING_SKILLS | `TIME REMAINING:` · `GATES PASSED:` · `GATES HIT:` · `GATES MISSED:` · `NUMBER OF COMBO REWARDS:` |
| SECONDS_OUT | `TIME REMAINING:` · `TOKENS COLLECTED:` · `TOKENS NEEDED:` |
| TIMEATTACK | `TARGET TIME:` · `BEST LAP:` (always) |

RACELINE and TARGET POSITION: `1ST` is one text (0x218). Times: `52dd90` (`modes-standard.md` HUD time format).
The two lists are centred vertically in the dark box: `f = height of the rows / list height`; `y = f < 1 ? (1 - f) * 0.5 : 0`, both lists the same y, computed **when the screen opens**, with the file's box height 0.245834 (118 px). The box is then 0.281252 (135 px) high on page 1,
so the row pitch is 17 / 118 * 135 = 19.45 px at 640x480. Live: 4 rows: list y 276.6 (= 248 + 0.2119 * 135), rows 276.6, 296.1, 315.5, 334.9; 1 row: 305.8.

## 9. Finishing positions and status, CMPR.UI (`4cb350` show, `4cb400` fill, Enter `4cb3e0`)

Overlay. 0x44: title T[0x227] `FINISHING POSITIONS`, `ROUND : n` with n = rounds raced **+ 1** (the round just raced; not yet counted), rows by place of this round, points 10 6 4 2 1 0. 0x45: T[0x2db] `COMPETITION STATUS`, `ROUND : n` with n = rounds raced (already counted, same number), standings. 0x46 T[0x226]: never opened.
Columns: `"%d"` · car short name · `"%d"`; font 2; player (255,255,153,255), others (204,204,204,255).
All texts and lists are hidden until SCREEN_BG_PANEL has opened (0.2 s), then all appear at once, without animation. ESC: nothing. Rows: pitch 17, first at y 270.8 (live).
Enter: `4a3860(screen, 1)`: input off, everything runs back to its start: SCREEN_BG_PANEL and TABLE_BKGND close to the middle. The lists **stay visible** (`4cb3e0` passes 1) and, as children of TABLE_BKGND, are squeezed with it (x → 320, w → 0; live); title, round text and headers stay in place. DONE comes when the SCREEN's own position channel (0.166667 s) is back at its start.

## 10. Track records, HIGH.UI (`4b52d0` show, Enter `4b5540`)

Show B, CLEAR 1 (over the race, no darkening but the file's panel). TRACK_RECORDS title and table areas are hidden until the object at `8da50c` (SCREEN_BG_PANEL, 0.2 s) has arrived; `TRACK : <track>`, `VEHICLE CLASS : <class>`, header and rows until TABLE_BACKGROUND (`8da4fc`, 0.1667 s) has. Title texts from the file (`TRACK RECORDS`). Header DRIVER / VEHICLE / LAP TIME, 5 rows: `"%d"`, 3-letter name, car **long** text, `m:ss.cc`, from one hour on `h:mm:ss.cc` (`4b56e0` -> `4f7a10`). Row colour (200,200,200,255); a row made in this race (255,255,153,255).
Spacing 4.3: rows at y 265.4 + 21.3 k (live). Lines between the rows: `4b58a0` asks for 4 horizontal lines at y + k * 0.2 h of TABLE_RECORDS_BACKGROUND, half thickness 0.5 px, colour `5b1ccc` = **black**, alpha = elapsed / length of the panel's colour channel. **Draw none**: the loop leaves out lines without length, but its test (`4b5987`..`4b5991`) compares y with itself, so it leaves out all four.
Class = the player's car class, track = the race's. (The hidden buttons of module 0xb are filled too, `4b5800` before `4b5730`: the class button names the class of the visit before.) Enter: texts and table hidden, then as CMPR (panel closes, DONE). (The same file as module 0xb has selectable class and track; module 0xb is never opened.)

## 11. End of round, ERND.UI (`4cc450`)

Show B in init, no title; screen CLEAR 1 without darkening: **the race stays bright**. Fonts 2. Buttons: NEXT_ROUND (value 46), VIEW_REPLAY (70), SAVE_GAME (47), MAIN_MENU (45), RETIRE_COMP (55). Focus NEXT_ROUND on every show. Texts: NEXT ROUND 0x2e8, or after the last round `CONTINUE` 0x240 with SAVE, MAIN MENU and RETIRE hidden (UP/DOWN pass over them).
Only VIEW REPLAY gets the light colours; the others keep the file's. Without a valid replay it is disabled and (50,50,50,102).
Enter: NEXT, REPLAY, SAVE: DONE at once, no animation. MAIN MENU / RETIRE: music paused, box 0x595 / 0x594 YES / NO (focus NO); NO resumes the music. ESC does nothing.

## 12. End of the cup, ENDC.UI (`4cc810`)

Background GRADY (the race is still loaded behind). Laurel + cup icon drop in three stages, each its own AREA with the file's times: AREA_1 (falls 0.2 s; waits until the icon's picture is loaded), then AREA_2 (0.1 s), then AREA_3 (0.1 s, stays). Same picture and colours for every place, 4th to 6th included.
Title text = cup title, FINAL RESULT, `"%s%s %s"` e.g. `1ST PLACE` (T[0x2de] PLACE) slides in from the left (file: 0.4 s after 0.4 s). When the SCREEN's position channel ends (1.0 s) the moving text is replaced by the flashing one: text colour loops linearly from (255,255,153,255) to the file's (204,204,204,255) in 0.3333 s, jumping back;
and the Enter prompt appears. (Enter itself already works before: the select handler checks neither hidden nor disabled, `486bf0`.) Speech on show: 1st 0x9d, 2nd 0xa6, 3rd 0xaa, others 0xa1. The focus is on VERTICAL_BOTTOM_BAR, which is always visible, not on the prompt (`4cc892`). Enter: DONE at once.

## 13. Rewards, REWRD.UI (`4c0680`, `4c0da0`, items `4c0eb0`)

Show B with button colours, GRADY background. TITLE_BAR opens (0.1333 s) at y 0.3020829856. **Title, name, speech and picture/model all come only about 1.0 s after the opening** (`4c06e0`: when the position channel of the hidden SELECT_BAR, 1.0 s, has ended and the background loader is idle;
live 0.94 and 0.99 s), at once and in steady (206,206,206,255). The blink of TITLE_TEXT, 2 passes of 0.18 s between (255,249,135) and (206,48,0) (`4c2650`, `4c2700`), starts when the bar is open and is over long before: the text is still empty, so **nobody sees it**.
REWARD_NAME at y 0.3583329916. Enter prompt from the start. Titles, names, speech: `progression.md` 2.1. Enter is ignored until the contents are there (`4c070c`), then DONE at once. ESC nothing.

3D items use SCENE_AREA_1 (whole box of the file) with the car at rest, **yaw += 10 degrees/s** (`frame time * 10`):

| kind | camera position | camera yaw (+0x3c), pitch (+0x40) | model yaw, roll start | light pitch | light, ambient |
|---|---|---|---|---|---|
| CAR | (0, 1.9, -7.3) | 0, -4.5 | 151.6, 0 | 85 | default |
| TOKEN | (0, 0.437, -12.17) | 0, 3.6 | 40.5, 180 | 30 | both (170,170,170) |
| SHIELD, CUP, TROPHY | (0, 0, -d) | 0, 15.2 | 133, 0 | 30 | both (170,170,170) |
| LIVERIES `paint_can` (of `3ddata\misc`) | (0, 0, -4.78001499) | 0.4, 14.8 | 160.7, 0 | 85 | both (200,200,200); not centred |

d = max(2.185386896 * max(w, dz), 3.243628979 * h) with w, h, dz the x, y, z extents of the model's bounding box (`4c1de0`). "Ambient (170,170,170)" is the view's +0x160 colour, "light" its +0x164.
With the shipped data only TOKEN, SHIELD, CUP and TROPHY ever appear (everything else is open from the start). The unreachable kinds, for completeness: GAMEMODE mode icon 0.13125 x 0.175 centred, (255,249,135); COMPETITION CMPICON picture 0.095 x 0.175 centred, same colour;
TRACK (`4c10a0`) a ribbon, GRAPHIC_1, at (0.334375, 0.414583) size 0.195313 x 0.262501, and the track picture, GRAPHIC_2, at (0.548437, 0.420833) size 0.118750 x 0.256250 (tables `4c0400` positions, `4c0410` sizes); CHALLENGE two blocks from tables `4c0430..4c04a8`.

## 14. Driver rating, DRRAT.UI (`4d0110`, steps `4d0320`, `4d0b10`, `4d0cf0`, `4d0df0`)

Show B over the race (CLEAR 1). Rows MAX / MED / MIN: challenge HARD, MEDIUM, EASY; competition T[0x48f] `1st`, T[0x490] `2nd`, T[0x491] `3rd`.
Rows not earned now: bar hidden; the label stays, (204,204,204,255). The *_BG bars are hidden for every row, earned or not. Earned rows: bar in its colour: MAX (173,44,75), MED (113,194,0), MIN (255,249,135). RANKING_TEXT `"%s: %s"` RATING, name.
Which rows are lit: from the row above the old result up to the new one (`progression.md` 5).

Live positions: rows x 180, y 181.1 / 205 / 230, widths 344.1 / 175.9 / 82, h 15; rating bar 143.4, 297, 353 x 26, dark (51,51,51), value (125,125,125).

State machine; p = rating bar value 0..1 (start = old bar percentage * 0.01), v_k = (value of row k - value of row k-1) / (threshold[r+1] - threshold[r]):

1. wait until 1.5 s of tick time have passed (`4d0320` runs every frame).
2. next lit row, lowest first: its bar's width goes from full to 0 in 1.0 s (length of its size channel); at the same time DRIVER_RATING_BAR_VALUE grows from p to p + v_k in 1.0 s and DRIVER_RATING_BAR_INCREASE (the row's colour) stands at p and grows from 0 to v_k; when done it is hidden. Sound 0xf (loop, `51ce50`) from the start of the step, stopped (`51ce70`) in the wait.
3. If p + v_k < 1 - 0.0001: go to 1 for the next row. If it is 1 (within 0.0001) or more: the bar fills only to 1; remainder m = p + v_k - 1.
4. Full: the VALUE bar stays full and loops red (255,0,0) → yellow (255,255,0) in 1.0 s; speech of the new rating; rating r += 1, the v_k are recomputed for the new range; RANKING_TEXT gets the new name, red (255,0,0) fading to (204,204,204) in 1.0 s.
5. After that second: bar grey again (125,125,125) and empty (at r = 6 it stays full and everything ends). If m > 0: p := 0 and step 2's bar growth with m * (old range) / (new range) in the row's colour; then 1.
6. All rows done: nothing more. Enter works at any time: quick exit, the rest is skipped (the result is already stored).

Live (cup 1 won, old points 0): steps start 1.6, 4.1, 6.65 s after opening, value 0 → 0.2 → 0.3 → 0.5.

## 15. Race end, RCEND.UI (`4bd710`, accept `4bd980`)

Overlay. Rows REPLAY (value 1), RETRY (2), EXIT (4), light colours. Focus EXIT. REPLAY without a valid replay: disabled and grey. WHITEBKG opens first (0.1667 s), then the rows appear at once. In the "demo kiosk" setting (`4929b0`) REPLAY is hidden: not here.
REPLAY: DONE at once. RETRY: music paused, box T[0x1fb], EXIT: box T[0x1f8]; YES / NO, focus NO; NO resumes the music. ESC: nothing.

## 16. Driver details

**DRDET.UI** (`4b2660`): show A, title T[0x1a0] `SELECT DRIVER DETAILS CATEGORY`. Rows SUMMARY (value 1, speech UI_MAIN_SUMMARY 0xc7), RECORDS (4, 0xc3), TROPHIES (5, 0xc8). Focus: the last one (kept for the session), first SUMMARY. Accept.

**SUMMARY, STATS.UI** (`4c3cf0`): show A, title T[0x1a2] `VIEW YOUR GAME STATISTICS`; focus BACK_ICON (nothing to select; Enter plays nothing). Values: `progression.md` 7. Labels `PLAYER:`, `RATING:` with colon. Counter: per drawn frame `c += tick_dt * P * 1.4285714626312256`, not beyond P (tick_dt `[8e3550]` is a row of the frame table also in the menus: 0.0166 at 60 Hz, live, while the measured frame time `[5879f4]` runs all animations; DRIVER_RATING's 1.5 s use it too); text `"%3d"` of c converted by `40a070` = fistp with the running control word, i.e. truncated;
PERCENTAGE_SIGN x = x of the number + width of its text.

**RECORDS, DHSC.UI** (`4cf2c0`): show A, title T[0x12e] `RECORDS`. Upper block: header DRIVING SKILLS / BEST; BIG AIR and DRIFT `"%0.0f %s"` metres, WHEELSPIN `"%0.1f %s"` SECONDS (`4cf7af`: only the third row; the library rounds halves up: 0.25 is `0.3`, 2.5 is `3`); metres, or feet = m * 3.2808 (`4a1e80`, see `save-profile.md` 5) by speed unit: `0 FEET`.
Row positions are recomputed (`4a4b00`): each INFO bar directly under the previous one; background boxes span them; lines black with alpha 50, half thickness `H * 0.0010410000` (1 px in all at 480), between them (`4cfda0`).
Two value rows: TRACK (focus on show) and VEHICLE CLASS, LEFT/RIGHT with wrap: track 0..124 in TRACKS.DAT order, class 1..7 (1 at every show; track 0 at every show). A track with OFFROAD terrain (record +0x54 = 1) sets the class to 3 OFF-ROAD, but the class can then still be changed (rows may be empty). Value texts take the row's colours (50 / black).
Table: `INFO_BAR_TYPE_2` header DRIVER, VEHICLE, LAP TIME; 5 rows place, name, long car text, time; hidden until the header bar has arrived. Enter on a row: nothing but the accept sound. ESC back.

**TROPHIES, TROPH.UI** (`4c5c00`): show A, title T[0x24e] `SELECT TROPHY`. State `592008` 1 rows, 2 in the icons. Rows: TOKENS, SHIELDS, CUPS, RACING TROPHIES; focus kept.
Which token, shield, cup and trophy stands where: `progression.md` 7. Icon grids made by code from the first icon of each kind (`4c6330`): 28 tokens in 2 rows of 14, pitch 0.062537998 x 0.0791660026; 7 shields pitch 0.1254999936; 14 cups in 2 rows of 7, pitch 0.1265999973 x 0.1124999970; 3 trophies pitch 0.3251999915. OFFSET_TIME: first row k * 0.1 s, second row the same as the icon above.
On row focus: only that row's icons are shown and restart (they drop from above, 0.1667 s + offset). TROPHY_BKGND is fitted to the icons: `y = y(first) - 4/H`, `h = y(last) + h(last) + 4/H - y` with last = the first icon of the last row (15 of the tokens, 9 of the cups) (x and w are the file's). Live: tokens 35, 81, 563 x 80; in the icon state cups 35, 303, 563 x 112; shields y 329.9 h 85; trophies y 303 h 109.
Tint: owned white, not owned (150,150,150,255). Pictures `GRAPHICS\GAME\TOKENS\, SHIELDS\, CUPS\, TROPHIES\<model name>.PSD`.

Enter on a row (accept, 0.333 s, while the icons fly up), then `4c74f0`: rows and bar hidden; TITLE moved by (+0.4734379947, +0.1958339959) and left-justified (1), TROPHY_BKGND and all icons lowered by 0.5104159713 (they travel from the place where they stood; only on the way back to the rows they enter from y - 1.0); focus the first icon; when the last icon of the **first row** (7, 14, 7, 3) has arrived the ICON_HIGHLIGHT appears and the model starts to move. Arrow keys that lead nowhere run the focus routine again (rows and icons): the icons drop in once more.
Focus on an icon: TITLE = its name. Owned: the icon grows by 2 px on each side (and shrinks back when left), highlight (255,255,0,255), 3D model. Not owned: highlight (255,0,0,255) and the INFST.UI strip (`LOCKED` 0x1d3, `THIS ITEM IS LOCKED` 0x59a, exclamation picture) raised by 0.260417 of the screen (`4d0000(0.239583)`), no model.
Highlight box = icon box grown by 2 px. LEFT / RIGHT wrap **within the row**, UP / DOWN change the row (same column; with one row nothing). Enter on an icon: only the accept sound. ESC: back to the rows at once, everything restored, focus the same row; ESC again leaves.

3D model (`4c5f10`, pose `4c77f0`, per frame `4c79c0`), in 3D_SCENE_AREA; w, h, dz = extents of the bounding box:

- view: light pitch 15, yaw 130 degrees, light and ambient (170,170,170) ((200,200,200) from the show until the first icon); with reflection; model centred in x and z;
- camera: `d = max(2.5 * max(w, dz), 2.75 * h)`; position (0, 0.5 d, 0.8660254 d), yaw 180, pitch -30, roll 0;
- object yaw -40, tokens -130; tokens have roll 180 and position y = 3h * 0.8660254, z = -3h * 0.5; the model CMP_GT has y = 1.5; others y = 0;
- object x starts at 10 for each newly focused icon and goes down by 0.5 **per drawn frame** to 0 (it slides in, 20 frames); only then the yaw grows by 10 degrees a second. On entering, the movement starts when the last icon has arrived.

## 17. 3D areas (`4a6830`), what INSTR, REWRD and TROPH need beyond `ui-engine.md` 12

- Viewport = the AREA's fractional box (x, y clamped to 0..1); on wide screens narrowed like all menu views. Horizontal FOV 1.1344640255 rad whatever the box; The vertical one is `2 atan(0.75 tan(hfov / 2))` whatever the box (draws in the emulator with boxes of other shapes, `render-cars_menus.py draws`); the plugin makes the horizontal angle that is drawn from it and the shape of the box in pixels.
- Order of the drawing: the area's place in the tree (INSTR: after the texts, before the rows if the file says so). Each area is drawn alone, clearing depth.
- object matrix = rotation(yaw, pitch, roll from +0x24, +0x28, +0x2c) with translation (+0x18..), after the centring translation `-(minx + maxx)/2, 0, -(minz + maxz)/2` if +0x17c = 1. Camera matrix the same function on +0x3c.. and +0x30.. (`42a410`; vectors in `ui-race-setup_vectors.py`).
- light: ambient colour +0x160 at factor **0.7**, one directional light colour +0x164 at 1.0, yaw = -(+0x178), pitch = -(+0x174) in degrees.
- passes: reflection (y axis negated, alpha 0x20) if +0x170; the `<name>_SHADOW` model with ambient 0; the model with alpha +0x16c, blended when +0x168 = 1. Livery: only when asked for (cars): the profile's livery of that car; lamps OFF, wheels static.
- Files load in the background, 9 passes for a model (`ui-engine.md` 12.1); until they are in the area is empty.

## 18. Test vectors

`ui-career_vectors.py` (original code, control word 0x1e7f). Box = (minx, maxx, miny, maxy, minz, maxz).

| box | REWRD d (camera z = -d) | TROPH camera (x, y, z) |
|---|---|---|
| -1 1 0 1 -1 1 | 4.37077 | 0, 2.5, 4.33013 |
| -1 1 0 3 -.5 .5 | 9.73089 | 0, 4.125, 7.14471 |
| -4 4 0 1 -.5 .5 | 17.4831 | 0, 10, 17.32051 |
| -1 1 0 1 -3 3 | 13.11232 | 0, 7.5, 12.99038 |
| -1 1 -1 1 -1 1 | 6.48726 | 0, 2.75, 4.76314 (token: object y 5.19615, z -3, yaw -130, roll 180) |

Live timelines (640x480, seconds after the key or the opening; frame quantisation about 0.02 s):

| event | seen |
|---|---|
| FORD → CMPSL | key 0, DONE 0.43, new module 0.45, its objects 0.49 |
| CMPSL → CMPDS | key 0, DONE about 0.34, table texts appear 0.17-0.2 s after the module opens |
| RCRES on show | emblem 0.17; mode icon and flags fall 0.4-0.6; bounce to 0.77; place text 0.83-1.0 |
| ENDC | areas 1, 2, 3 at 0, 0.2, 0.32; place text 0.45-0.83; flashing and Enter at 1.0 |
| DRRAT cup 1 won from 0 points | drains start 1.6, 4.1, 6.65; value 0 → 0.2 → 0.3 → 0.5 |
| DRRAT cup 1 won from 15 points (rating 1 → 2), `g/drrat.jsonl` | value 0.75 → 0.95 (1.95-2.95) → 1.0 with the second row (4.37-5.4) → full, red-yellow, `RATING: AMATEUR` 5.4-6.4 → 0 → 0.0333 in green (6.4-7.4) → third row 0.0333 → 0.1667 (8.9-9.9) |

## 19. Unused files

`POSN.UI` (module 55 has no code), `STATE.UI` (module 4: exists, prints fixed 2/2 numbers, never opened), `ENDFC.UI` (0x49, needs 15 unlocked cups: never), `DRIVR.UI`, `CONTINUE.UI`, `FORDBAR.UI`: no reachable screen uses them. `INFST.UI` is only the LOCKED strip of TROPHIES.

## 20. The Rust build against the original

- `ui-career_port.py` runs the original's own code of all pages under the emulator (files, sound and the drawing of models replaced) with random careers, keys and frame times at two window sizes and writes down sounds, values, everything drawn and every word of every object; `ui-career_screens.bin`.
- `ui-career_more.py` does the same in all six languages and other windows (5:4, 16:9, 21:9, upright), with a race that is not what was chosen last, few results (low ratings), negative and very long times, passes without time, a clock that differs from the
  frame time, ESC on every page, and drivers who arrive while RACE RESULTS of a network race is up; `ui-career_more.bin`.
- `ui-career_live_pages.py` lets the running game show 20 of the pages (all but the intros and those that nothing opens), again with random careers and keys, and writes down every word of every object after each pass of its main loop; `ui-career_live.bin`. Fourteen of them were compared at 1280x720 too.
- `ui-career_pictures.py` takes the back buffer of the running game on 15 pages (those that lie over a race: over black), 640x480 and 1280x720; `fr3-render/tests/ui-career_pictures.rs` draws the same with pages and renderer of the rebuild. 64 pictures at
  640x480 and 51 at 1280x720: within 1 step of 255, but for one or two pixels at the edges of 3D models in nine of them.

`rust/crates/fr3-ui/src/screens/career/tests.rs` replays the first three and finds no difference. One thing is left out: how far the clocks of the closed message box are (+bc..+c8; their times are compared). The original brings them up to date once more when a page moves its bar
while the box goes; nothing of it can be seen.

## 21. Not determined

- END_OF_ROUND's "4 lines" of network module 0x24 and network texts are out of scope; the network variants of RCRES and PAUSE were compared with the original's code under the emulator, also while drivers arrive, not in a network session (UNVERIFIED live);
- the movies behind the intros (stubbed in the harness); their text overlay is compared with the original's code.
