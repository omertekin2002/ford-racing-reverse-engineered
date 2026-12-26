# Front-end screens: title, profiles, main menu, options, message boxes (label ui-front)

Read `ui-engine.md` first (objects, animation, selection bar, input); it defines "show A" (`4a2940`), "accept transition" (`4a3670`, 0.333 s) and all colours
named here. Other owners: SINGLE PLAYER, competition, challenge, driver details, pause → `ui-career.md`; collection, split screen setup → `ui-race-setup.md`;
save file, autosave, what a profile stores → `save-profile.md`.

Evidence: code at the given addresses (`ui-front_code.py` makes the compact listings), object trees and screenshots of the running game at 640x480 (`ui-front_live.py`,
`ui-front_timing.py`), static tables and vectors (`ui-front_tables.py`), and runs that log every sound and speech request per key (`ui-front_check.py`; "logged" below). **Every live box, colour, text and font of every screen state below is in
`scripts/reference/probes/ui-front_trees.json`** (37 states; `d` depth, `box` x y w h in 640x480 pixels, `col` fill or tint, `fcol` text, `hfcol` highlighted text, `len` channel lengths): use it
as the test oracle. Screenshots: `artifacts/reference/work/ui-front/{a,b,c,d}/*.png` (not in git; same names as in the probe's runs).

## 0. Conventions of all screens here

- "show A(title)": menu bar set up, BACK_ICON/BACK_TEXT on, button colours text (50,50,50,255), focused (0,0,0,255), disabled (50,50,50,102), all fonts 2, enter animation 0.1667 s. Labels are therefore dark on dark in many places
  (GAMEF rows, AUTOSAVE's value, message texts): **that is how the original looks**; do not lighten them.
- "Done" = module state 2: the next frame closes the screen and opens the next one, no exit animation unless "accept transition" is written.
- UP/DOWN follow CONNECTION links only, sound 0x10 VERTICAL on a move, **silence when there is nowhere to go**. Rows listed below wrap unless said otherwise.
- ESC: BACK sound 2 and the screen's back handler, or module state 1. **Refused with sound 9 and no effect** on: DRIVER SELECT (also when opened by CHANGE PROFILE: seen live; `save-profile.md` 6.1 guessed otherwise), NAME ENTRY, and
  while a message box is open (flag `5918d8` = 0 for modules 3c 3e 0c 3a 3b 09 15 16 42..49 0a 38; `49b7dd`; the box test is separate, `4a5450`). On START every key but Enter is **silent**, ESC too: §1 (logged).
- Enter on a row that has nothing to do: sound 9 LOCKED, nothing else.
- Values: `4a5c10(id)` + `4a61c0(int)` / `4a61d0(float)` / `4a61f0(text)` append (id, value) to the closed module's list; the value ids are given in brackets [0x..].
- Speech samples play through `51d5d0(n)`: stops a running sample first. Names `UI_MAIN_*`: ac AUDIO, ad CHALLENGE_INTRO, ae CHANGE_PROFILE, b0 COLLECTION_INTRO, b1 COMPETITION_INTRO, b2 CONTROLS, b3 CREDITS, b4 DISPLAY, b5 DRIVER_DETAILS,
  b6 EXIT, b8 GAME, ba MULTIPLAYER, bb MULTIPLAYER_INTRO, bc NETWORK, bd OPTIONS, bf PLAYER_1, c0 PLAYER_2, c2 QUICK_RACE, c4 SINGLE_PLAYER.
- **Key B on any menu except START** (DIK 0x30, action 0x15, `4978c0`) toggles a TV safe-area overlay (`58c894`): everything outside the rectangle x 0.05..0.95, y 0.075..0.925 (640x480: 32..608, 36..444) is covered with (255,0,255) at half alpha, over all screens, until B is pressed again. It
  was seen on CTRLS, PCCON and PLAYR. **A `b` typed into the name box does both**: the letter is entered and the overlay toggles (live: `58c894` 0 → 1 → 0 on two presses). Live, pixels: (148,158,156) → (202,79,206).

## 1. START, module 0x3e (`4c35f0` init, `4c3680` show, key `4c3650`/`4c3780`)

STARTUS.PSD full screen. TITLE band: box 0 144 640 18, fill (95,95,90,255), text `TXT_SHUFFLE_TITLESCREEN` = `[WORK IN PROGRESS] Ford Racing 3 Shuffle [GitHub]`, left (justify 4), (206,206,206,255). Set from the script, static (no enter animation is started: this screen does not call show A).
VERSION: no text. BUTTON1: text 0x243 `PRESS ENTER`, right aligned (2), box 0 410.9 607 28.8, font 2, it has the focus.

Pulse: all channel lengths of BUTTON1 = 1.0 s, colour channel type 3 (ping-pong); highlighted text colour from (98,96,86,0) to (98,96,86,255). When the position channel ends (after the first 1.0 s) the start alpha becomes 100 (`4c37a0`).
So: alpha 0 → 255 in the first second, then 255 → 100 → 255 ..., one second each way. (Dark on the grey floor; hard to see.)

First show of the session only (flag `591f70`): speech 0x56 `FR3_WELCOME` (`51dbb0`, logged; a speech output volume above 0.7 is first set to 0.5).

**Only keyboard Enter** starts: on the key press (own **exclusive** event context `UI_START Events`, `4c3650`: it replaces the menu bindings and registers a single control, device keyboard, scan 0x1c. So ESC, C, B, the arrows and pad button 0
do nothing and make no sound; keyboard logged, pad from code; live: module 0x3e left 0.06 s after the key went down, the key still held); sound 1, done, no transition. Boot with a save: 0x11 opened 0.09, done 0.36, DRIVER SELECT 0.65 s. After 60 s idle the demo starts (`race-flow.md` 10). Then: profile active → main menu; else FILE_LOAD_AT_BOOTUP → DRIVER SELECT.

## 2. DRIVER SELECT, module 0xc (`4b2bb0` init, `4b2c40` show, `4b2e80` refresh, focus `4b2d10`, accept `4b2d40`)

Show A(0x1a5 `YOUR DRIVER PROFILE`) with **back icon and text off** (both visits). Background GRADY; LOGO_BKGND bar 0 80 640 43.9 (204,204,204,229) with FORD_RACING_LOGO at 66.1 82.0. TITLE 253 139 640 18.
Rows BUTTON1..3 at 250 170 / 196.1 / 222, `"%d: %s"` of slot number and name or T[0x14d] `EMPTY`; LOAD and SAVE hidden. DOWN from row 3 → row 1 (skips the hidden ones), UP from 1 → 3.
Focus: current profile, else slot 0. Each focus change and show runs the refresh:

| focused slot | SELECT_ICON (Enter) 67 333, SELECT_TEXT 102 339.4 | DELETE_ICON (C) 67 384, DELETE_TEXT 102 390 |
|---|---|---|
| used | 0x47f `CONTINUE PLAYING WITH PROFILE "(NAME)"` | 0x481 `OVERWRITE PROFILE "(NAME)" WITH A NEW PROFILE` |
| empty | 0x480 `CREATE A NEW DRIVER PROFILE` | both hidden |

Texts black, top-left. `(NAME)` is replaced by the slot's name (`4f97f0`).

- Enter: value [0x19] = slot, done at once (no accept transition, sound 1). Used → main menu, empty → name entry.
- C (own event context `UI_DRSEL overwrite event overlay`, scan 0x2e, on press): used slot only: message box 0x513, YES/NO, focus NO (§9). YES: `4a0a70(slot)` resets the profile, refresh, [0x19], done → name entry. NO: nothing. C pressed while the box is open does nothing (logged).

## 3. NAME ENTRY, module 9 (`4b67e0` init, `4b6a00` show, accept `4b6d80`)

Show A(0x1a7 `INPUT YOUR NAME`), back icon off. Same background, logo bar and title as §2. The plugin's PROFILE_NAME_TEXTBOX replaces the three letter wheels, which stay in the tree at size 0 off screen (`addons-plugin.md` 8 for accepted characters):
box 192 206.4 160 18 fill (95,95,90,255); text left, font 2, (206,206,206,255), followed by a caret that toggles `_` / space every 0.5 s (`4a7980`, period from `frame dt` sum > 0.5).
OK: text 0x2b9 centred in 375.9 193.9 32 48, font 2; it has the focus from the start, text (50,50,50) drawn. OK_SELECT_BAR 377 202 120.5 28.9 BUTTON.PSD tint (255,255,0,76); at its right end BAR_PULSE + Enter icon 27 x 28.9 at 470.5; the ring blinks 0.2667 s (`ui-engine.md` 8.4).
LEFT, RIGHT, UP, DOWN do nothing: OK keeps the focus (live, all four).

Enter: [0x17] = name (trimmed; empty → the wheels' `AAA`), done → SETTINGS. **ESC does nothing** (live). The box is emptied each time the screen opens (live: coming back from SETTINGS with ESC shows an empty box). Characters come through the window (WM_CHAR, `478440`), so before the keys of the pass,
and until the page is hidden: what is typed after Enter still shows in the last picture, but the name is taken already.

## 4. GAME OPTIONS / PROFILE SETTINGS, GMOPT.UI (`4b46e0` init, `4b4830` show, texts `4b4ac0`, keys `4b4d30`, accept `4b4ff0`, leave `4b5020`)

One screen, two modules:

| | 0xd DRIVER_SETTINGS (new profile) | 0x33 OPTIONS_GAME |
|---|---|---|
| title | 0x1a9 `SELECT YOUR DRIVER PROFILE SETTINGS` | 0x1b8 `ADJUST GAME OPTIONS` |
| VERTICAL_BOTTOM_BAR (Enter prompt: icon 307.8 383.4 27x27.2 with blinking ring on a vertical yellow bar down to the bottom edge, 27 x 99.6) | shown | hidden |
| Enter | sound 1, stores the values, done → main menu + autosave | refused (9) |
| ESC | module state BACK → **NAME ENTRY again** (live) | stores the values, done → OPTIONS |

Background BKGNDS\F150. TITLE 0 39 640 18 centred. MOVINGWINDOW y offset −0.2 (−96 px). BACK_ICON 280 265, BACK_TEXT 214.1 255 (black on black: only the ESC icon is visible). INSTRUCTIONS: empty. MENUBAR_ICONS hidden for good: the bar shows arrows only.

| row | label (right aligned to 336-ish, justify 2) | value | initial |
|---|---|---|---|
| SAVE | 0x10a `AUTOSAVE`, box −304.1 73 640 28.8 | `ON` 0x2ba / `OFF` 0x2b8 at 347 73 | profile autosave; for 0xd the reset default ON |
| GEARS | 0x109 `GEARS`, −304.1 103 | `AUTOMATIC` 0x113 / `MANUAL` 0x114 at 347 103 | profile |

Focus on every show: SAVE. UP from SAVE → GEARS; UP from GEARS → SAVE; DOWN from SAVE → GEARS; **DOWN from GEARS stays** (its script link points at itself). LEFT and RIGHT both toggle, sound 8.
Enter on 0x33, and DOWN on GEARS: see above; LEFT/RIGHT on either row always changes it. The skill level is read (`4a1500`) but has no row.
Stored on leaving: [0x21] autosave: when it is not what this driver had, all three slots get it (`49e26a`), otherwise the others keep theirs (a new driver starts with ON in his own slot only); [0x1e] gears (1 = automatic, 0 = manual). Value text colour: **AUTOSAVE's value is always (50,50,50)**, focused or not (`4b4b92`..`4b4bd4` overwrites the copied look); GEARS' value takes the label's look: (50,50,50), black when focused.

**Value rows, arrows and bar** (same code in §7.3): with v = value text object (x, justify 1), W screen width, L = LEFTARROW (fixed x from the script), tw = text width in pixels:

    X = floor(v.x*W) + 1;  gap = X - floor(L.x*W) - floor(L.w*W)          // 348 - 320 - 19 = 9
    right.x = (X + tw + gap + 0.05) / W                                    // ON (19 px): 376.05; MPH (32): 389.05; ON km/h ...
    arrows y = row.y + (bar.h - arrow.h) / 2                                // +4 px
    bar.x = right.x + right.w - 1 (+ MENUBAR_ICON x offset, 0);  bar.y = row.y      // fractions: the bar is 1.0 wide, its right end = the arrow's right end

The bar and both arrows then slide linearly from their old end to the new one in 0.1667 s, on row change **and on value change** (the bar's right end follows the text).

## 5. MAIN MENU, module 0x13, GAMEF.UI (`4b42d0` init, `4b4430` show, focus `4b44b0`, accept `4b4590`)

Show A(0x1aa `WELCOME TO SHUFFLE`, font 3, (200,200,200,255), on GRADIENT band 328.9 156.9 640 22 (0,0,0,76)). BACK shown (308.9 418.9).

Background GRAPHICS\GAME\BKGNDS\GAMEF.PSD.

| row | y | text | value [0x1b] | next | speech |
|---|---|---|---|---|---|
| BUTTON1 | 183.5 | `QUICK RACE` 0xbc | 1 | loads the next quick race | c2 |
| BUTTON2 | 209.2 | `SINGLE PLAYER` 0xbe | 2 | 0x3d (`ui-career.md` 1) | c4 |
| BUTTON3 | 234.6 | `MULTIPLAYER` 0xba | 3 | 0x14, §6 | ba |
| BUTTON4 | 259.9 | `OPTIONS` 0xbb | 4 | 0x2a, §7 | bd |
| BUTTON5 | 284.3 | `CHANGE PROFILE` 0x123 | 5 | 0xc, §2 | ae |
| BUTTON6 | 310.8 | `EXIT TO OS` 0xb8 | 7 | question | b6 |

Rows x 324.8, text start 353.8. Focus on show: last focused row of this session (`591cc0`, initially 2). GAME_VERSION_INFO hidden. Accept transition, speech at the same time. Rows 1..5 arrive one after the other (`ui-engine.md` 8.3).
EXIT: no transition; box 0xb9 `DO YOU WANT TO QUIT SHUFFLE?` with button texts `OK` (0x2b9) and `CANCEL` (0x2aa), focus CANCEL; OK sets the quit flag (`49a7d0`: `5917c8` = `5917b8` = 1), the program ends without saving. Speech b6 plays as the box opens (logged).
While C is held the screen also reads the unlock code (`49ff10`; `progression.md` 7). The end of C gives the keys back at once: a pad button in the same pass is the menu's again.
On every show: `4a18a0` checks each player's stored controller; one that is not plugged in is replaced by the keyboard (type 1, preset default) and box 0x46d `INVALID CONTROLLER SELECTED - DEFAULTING TO KEYBOARD` opens. ESC → START.

Live times: OPTIONS key at 0.86 s → state 2 at 1.265 → 0x2a opened 1.35 (0.49 s incl. frame time); ESC 0.05 s after the key → main menu.

## 6. MULTIPLAYER, module 0x14, MULTI.UI (`4b8a70`, `4b8b80`)

Background GAMEF.PSD like the main menu. Show A(0x1aa), but the title is **invisible** (script colours with alpha 0, fill and text). Live tree and screenshot:

| object | box | |
|---|---|---|
| BUTTON1 | 348 267.4 640 28.8, text at 377 | `SPLIT-SCREEN` 0xc2, value [0x1b] 3 → 0x1b; speech c5 `UI_MAIN_SPLIT_SCREEN` only if help flag 4 is set, else silent (the next page's help box speaks) |
| BUTTON2 | 348 296.8 640 28.8, 0.1 s later | `NETWORK` 0xc3, value 6 → 0x21; speech bc |
| bar | 348 267.4 640 27 | |
| BACK_ICON, BACK_TEXT | 308.9 418.9 27 27, 336.9 409 | text black |

Rows (50,50,50), focused black. Links 1 ↔ 2 both ways. Focus: last of the session (`591d7c`), first BUTTON1. Accept transition starts before the speech. ESC → main menu, cursor on MULTIPLAYER.

## 7. OPTIONS, module 0x2a, OPTS.UI (`4bbf80` init, `4bc130` show, `4bc350` layout, focus `4bc1a0`, accept `4bc2a0`)

Two layouts. "In race" (`49c960`) = player car exists and race state 3 or 6, i.e. opened from the pause menu.

| | from the main menu | in race |
|---|---|---|
| background | BKGNDS\49.PSD | none (CLEAR 1): race visible **undarkened** except IN_GAME_DARK_STRIP 0 208 640 152 (0,0,0,128) |
| TITLE | 0x1ae `SELECT OPTIONS CATEGORY`, 315 208 | hidden |
| rows | BUTTON1 `GAME` 243, 2 `AUDIO` 270, 3 `DISPLAY` 297, 4 `CONTROLS` 322, 5 `CREDITS` 349; x 309.1 | only AUDIO at (0.390625, 0.4582520) = 250 220 and DISPLAY at (0.3500980, 0.5124510) = 224.1 246; GAME, CONTROLS, CREDITS disabled and hidden |
| text colours | 50 / black | (155,155,155) / focused (206,206,206) |
| BACK_ICON y, BACK_TEXT y | 0.87083, 0.847917 (418, 407), text black | 0.681263, 0.664565 (327, 319), text (204,204,204) |
| accept | transition | **at once**, no animation |

In race with two human players DISPLAY is disabled, text (50,50,50,102). Focus: last one (`591e48`, first GAME; in race 1, 4, 5 become AUDIO; DISPLAY becomes AUDIO if disabled). Values [0x30]: GAME 6, AUDIO 1, DISPLAY 5, CONTROLS 3, CREDITS 4; speech b8, ac, b4, b2, b3.
Next: GAME 0x33 (§4), AUDIO 0x2b, DISPLAY 0x32, CONTROLS 0x2e, CREDITS 0x31. ESC → main menu or pause (cursor on OPTIONS); autosave on leaving if something changed.

### 7.1 AUDIO, module 0x2b (`4a7ac0` init, `4a7bc0` show, keys `4a7d80`, steps `4a8290`/`4a8430`, slider `4a85a0`, layout `4a88a0`, leave `4a80f0`)

Title 0x1af `ADJUST AUDIO OPTIONS`, right aligned in a band ending at x 294; background FAIRLAN4. Rows, x −345, right aligned to 266: ENGINE `ENGINE / EFFECTS` 72, SPEECH `SPEECH` 100, INGAMEMUSIC `RACE MUSIC` 130, MENUMUSIC `MENU MUSIC` 160. SOUNDTRACK and AUDIOOUTPUT hidden (skipped). Focus: last (session), first ENGINE.

n = trunc(volume * 10 + 0.5), 0..10. RIGHT n+1, LEFT n−1, clamped; sound 8 only if n could move (at 0/10 the key is silent). Slider area 307 y+3 (ENGINE y+1.9) 179x20:

- BKGND = VOLBAR.PSD 168x9 at area + (0.03072626·w, 0.275·h) = +5.5, +5.5, natural size, tint (50,50,50,102);
- VALUE = the same picture cut to width n·0.1 of it, tint (50,50,50,255);
- BUTTON = VOLSLIDE.PSD 11x20 at area.x + (1 − 11/179)·w·n/10 = 307 + 16.8 n; white, in the focused row **(255,255,102,255)**.
- arrows: left = floor(area.x) − 19 − 5 = 283, right = area right + 5 = 491; y = row.y + 4; the bar's right end is at right.x + 19 = 510 (bar.x −130).

Heard at once: ENGINE / EFFECTS (`51cf40` → sound volume `4742e0(n·0.1)`, so the key sounds themselves change) and MENU MUSIC (`51cf90`, and the profile's volume 3 is written at every step with the changed flag). SPEECH and RACE MUSIC are heard only after leaving: on hide `51cfe0` applies the profile's race music (in race) or menu music, effects and speech volumes. No test sound is played.
Both music rows run the same code (`4a8331`, `4a84c4`): a step on RACE MUSIC also writes *its* value into the profile's volume 3, that of the menu music, without a sound. Leaving the page writes both volumes right again.
MENU MUSIC steps set the one music output to n·0.1·0.45 (`51cf90`) even in race, where that output belongs to the race music, until `51cfe0` restores it on leaving. Enter: refused (9).
Leave: [0x38] engine n·0.1, [0x3e] speech, [0x3a] race music, [0x3b] menu music, [0x3c] output, [0x3d] soundtrack. `49ddc0` stores a volume and sets the changed flag only if it differs from the old one by more than 0.001; this happens before the old screen is hidden, so `51cfe0` applies the new values.

In race: no picture, title hidden, IN_GAME_DARK_STRIP 0.9 52 640 282 (0,0,0,128); rows (155)/(206); BKGND (155,155,155,255), VALUE (206,206,206,255); BACK y 0.627573 / 0.606297 (301.2, 291), text (204,204,204). Menu: 0.70625 / 0.685417. The flag CLEAR, which the layout over a race sets, is not taken back in the menu
(`4a8a7e`; OPTIONS and DISPLAY do it), but the picture covers the window.

### 7.2 CREDITS, module 0x31 (`4afcb0`)

Background MACH1BG, BACK_ICON 383 261.9, BACK_TEXT 415 267, no title. LISTBOX x 62; 124 lines: `FOR RAZORWORKS` and `FOR EMPIRE INTERACTIVE` in font 3 (line 20 px), all others font 2 (17 px), text (50,50,50,255), left. Order (| = next line, empty = blank line):

`FOR RAZORWORKS | | PRODUCTION | Kevin Bezant | Steve Hart | | DESIGN | Terry Watts | | ART | James Morris | Mika Valimaa | Simon Davies | Gavin Clark | Steven Crow | Marco Segers | Paul Amesbury | Andy Debus | Kam Chana | Matt Nightingale | Dan Zelcs | Rick Nath | | PROGRAMMING | Todd Gibbs | Dave Proctor | Dave Lomas | Jeff Sheard | Graham Blackwood | Dan Clarke | Mark Petty | Ioannis Venetsanopoulos | Konstantinos Patarisis | Jason Turner | | OFFICE MANAGER | Lisa Hill | | ART SUPPORT | Alive Interactive | | QA SUPPORT | Gavin Clark | Richard Hughes | | MUSIC PRODUCTION | Muddy Funkers | Paul Stroud | Tim Follin | | ADDITIONAL SOUND DESIGN | Sam Toms | Richard Jacques | Greg Hill - Soundwave Concepts | | CASTING AND VOICE PRODUCTION | Phillip Morris - Allinthegame Ltd | | VOICE CAST | Tina Stewart | Steffan Boje | | GERMAN VOICE DIRECTOR | Aletta Lohmeyer | | FOR EMPIRE INTERACTIVE | | HEAD OF INTERNAL DEVELOPMENT | Simon Prytherch | | PRODUCER SUPPORT | Steve Metcalf | | QA MANAGER | Dave Cleaveley | | ASSISTANT QA MANAGER | Steve Frazer | | LEAD TESTER | Mark Jones | | TESTERS | Olivier Banal | Philip Octave | Ryan Kalis | Darren T Bennett | | GROUP DEVELOPMENT DIRECTOR | Dr Dave Pringle | | HEAD OF FUTURE PRODUCTS | Roger Cheung | | MARKETING | Mark Cook | Paul Benjamin | Doug Johns | | PRODUCTION | A J Bond | | PACKAGING: ARTWORK AND DESIGN | Jayshree Mistry | Tom Hodge | Rob Cubbon | | EMPIRE USA | Jimmy Lamorticelli | Tricia Gray | Tadasu Hasegawa | Yuko Hayashi | | EMPIRE EUROPE | Philipe Dao | Stephanie Mueller | Mark Wardenga | Laura Maestri | Alison Ryan | | SPECIAL THANKS TO | The Beanstalk Group | Mark Klocek | `

H = content height / screen height (2114 / 480 = 4.404167). The box starts at y = 1.0 (bottom edge) and moves linearly to −H in **15·H seconds** (66.0625 s), position type LOOP, then starts again. Speed (1 + H)/(15 H) = 0.0818 screens/s = 39.3 px/s. Live: y 337.3 → 144.9 in 4.9 s; length read 66.0618.
Enter: refused (9). ESC → OPTIONS.

### 7.3 DISPLAY, module 0x32 (`4b19c0` init, `4b1b70` show, keys `4b1dd0`, texts `4b2150`, layout `4b2400`, leave `4b23b0`)

Background BKGNDS\350.PSD. BACK_ICON 280 248, BACK_TEXT 212 238 (y 0.51666, 0.495833), text black. Title 0x1b7 `ADJUST DISPLAY OPTIONS`; band ends at x 336. Rows: SPEEDO `SPEED UNITS` y 104 (`MPH` = 2 / `KM/H` = 1), TRACKMAP `TRACK MAP` y 131 (`ON` 1 / `OFF` 0); values at x 347; SCREEN and POSSCREEN hidden. LEFT/RIGHT cycle, sound 8. MOVINGWINDOW y +0.075. Geometry as §4 (left arrow 320). UP and DOWN swap the two rows. Focus: last (session), first SPEEDO.
Enter: refused (9). Leave: [0x3f] screen mode, [0x42] units, [0x43] map.
In race: **SPEED UNITS hidden and disabled**, only TRACK MAP; strip 0 53 640 152; colours 155/206 (value of the focused row 206); BACK y 0.364518 / 0.34585 (175, 166), text 204. Focus TRACK MAP.

### 7.4 CONTROLS: player, module 0x2e, PLAYR.UI (`4bd3c0`)

Show A(0x1b0 `ADJUST CONTROL OPTIONS`), background F150. PLAYER1 `PLAYER ONE` 265.9 330, PLAYER2 `PLAYER TWO` 357. Focus: last, first PLAYER1. Accept transition, speech bf / c0, [0x11] player.

### 7.5 CONTROLS: device, module 0x30, CTRLS.UI (`4b08e0` init, `4b0ac0` show, keys `4b0d70`, texts `4b10e0`, bar `4b14a0`, accept `4b1320`, ESC `4b1440`)

Title 0x1b0, band 0 40 335 17. MOVINGWINDOW y −0.01. d = device index, −1 keyboard, 0.. = pads (`51c690()` count; with the plugin one pad `XInput Controller 1` is always listed). t = type, 1 keyboard, 2 joystick, 3 wheel.

| row | y keyboard / pad | text at | content |
|---|---|---|---|
| DEVICE | 69.1 | value x 150 | `KEYBOARD` 0xf2, else `"%d: %s"` (d+1, name), too long: letters are added until the width reaches 490 px, then `...` |
| CONTROLTYPE | hidden / 94.1 | value x 150 | `JOYSTICK` 0xf1 / `STEERING WHEEL` 0xf3 |
| MAPPING | 94.2 / 120.2 | right aligned to 440 | `BUTTON MAPPING` 0xd0 |
| SETTINGS | hidden / 147.2 | right aligned to 370 | `SETTINGS` 0xf0 |

VIBRATION rows always hidden. (CONTROL_WINDOW: y −0.002 for the keyboard, 0.052079 for pads, positions relative to MOVINGWINDOW.) Focus: last row of this session, if it is hidden or disabled DEVICE; first DEVICE.
DEVICE LEFT/RIGHT: d−1 / d+1, wrapping over −1..count−1, sound 8; the type becomes keyboard for −1, else 2 or 3 from the device's class (`4795d0`). CONTROLTYPE LEFT/RIGHT: 2 ↔ 3 (1 is skipped).
On DEVICE and CONTROLTYPE the arrow pair is shown and the bar's icons are hidden; geometry with bar right edge R = text.x + text.w + 0.0625: bar.x = R − 1; left arrow x = text.x − 0.01094 − aw; right arrow x = R − 0.01094 − aw; arrow y = row.y + 0.00833. (KEYBOARD: 124, 234; bar −380.) On MAPPING/SETTINGS the bar goes to the row and MENUBAR_ICON2 (right end) shows.
**Enter on any row** and ESC first test for the conflict (`4b1970`): d ≥ 0 and the other player's stored device id (16 bytes at slot + 0x1bc + 16·player; all zero for the keyboard) is that of device d → box 0x476 `The selected controller device is used by the other player. Please choose a different controller device to continue.` (OK) and nothing else (logged on DEVICE, MAPPING, SETTINGS and with ESC: Enter gives sound 1, ESC sound 2).
Then Enter: DEVICE and CONTROLTYPE refused (9); MAPPING → 0x2c (also sends [0xf] = 0), SETTINGS → 0x2f (also [0x12] = 1), both with the accept transition. Values [0xb] device, [0x13] type. ESC → PLAYR.
Storing the device (`49e380`) also picks the mapping type: 6 if this player already has own bindings for that device (keyboard, or pad type + id), else keyboard preset 1 / 2 by player, else 4 (pad). So own bindings come back when the device is chosen again.

### 7.6 BUTTON MAPPING, module 0x2c, PCCON.UI (`4c9b20` init, `4c9c00` show, accept `4c9d10`, capture `4c9da0`, texts `4c9f50`, conflicts `4ca100`, key names `4ca610`)

Title 0x1b1 `SELECT CONFIGURATION`, band 0 60 640 15. The menu bar is off screen: **only the black text of label and value shows the focus**; once the mapping is an own one (type 6), `4ca100` repaints every value (50,50,50), so then only the label is black (live). Labels right aligned to 303 (x −305.9), values at x 335, in this order from y 91.1 (118, 146, 173, 199, 225, 252, 279, 306, 333):
BRAKE, ACCELERATE, STEER LEFT, STEER RIGHT, GEAR UP, GEAR DOWN, HANDBRAKE, CHANGE VIEW, LOOK BEHIND, BOOST. Focus: BRAKE every time. BACK_ICON 280 375.

| preset | BRAKE | ACCEL. | LEFT | RIGHT | UP | DOWN | HANDBRAKE | VIEW | BEHIND | BOOST |
|---|---|---|---|---|---|---|---|---|---|---|
| keyboard 1 (player 1) | DOWN | UP | LEFT | RIGHT | `.` | `,` | SPACE | RETURN | BACKSPACE | RIGHT CTRL |
| keyboard 2 (player 2) | A | Q | Z | X | V | C | S | 1 | TAB | W |
| pad (live, XInput) | Z AXIS | RZ AXIS | X AXIS | X AXIS | BUTTON 6 | BUTTON 5 | BUTTON 1 | BUTTON 4 | BUTTON 3 | BUTTON 2 |

Enter: box 0x413 `Press the desired button`, icon `!`, no button, all menu input consumed. The next key of the keyboard (**also Escape, Return and B**; not left Shift, Ctrl, Alt: `input-controls.md` 5), or pad button, or axis that moved more than 0.1 from its first reading, or POV, is bound to the row, silently; box closes; mapping type becomes 6 (user defined; all bindings of the preset are copied first), changed flag set. The focus stays on the row.
An axis on a row that has no axis action (gears, handbrake, view, behind, boost) closes the box with sound 9 and binds nothing (`4966e0`, `4963d0`).
Pad texts: `BUTTON %d` (number + 1), `POV %d`, axis names. **Conflicts are looked for between pad buttons and between POV bindings** (`4ca100`, only with mapping type 6: same device kind, same control id ≥ 8 (8 = POV, 9 = button), same number, for POV also the same angle): the value turns (173,44,75,255) in the row that has
a **later** row with the same control (in the order of the items: ACCELERATE, BOOST, BRAKE, STEER LEFT, STEER RIGHT, HANDBRAKE, CHANGE VIEW, LOOK BEHIND, GEAR UP, GEAR DOWN), not in the last of them: each row starts with (50,50,50) when its turn comes. ESC, if something was bound in this visit, opens box 0x472 `There are conflicts with the current mapping. Please change before continuing.`. The same key, or the same axis, on several rows is accepted silently (live: A on three rows, ESC leaves).
ESC → **PLAYR** (not CTRLS; live, both devices). The menu keys of this page are those of the page's player (`5918e8`); after the first control of a visit they are player 1's, after every further one the page's player's again (`4c9e7a` sets the player after the bindings were installed).
The next page always listens to player 1: closing the page (`477c80`) takes its own bindings away first and installs the page's basic ones once more, which uses up `5918e8` (live: tables `8b6b40`, `8b7b40`; an earlier version of this spec had it wrong).
**To wait is a change**: the capture handler runs for every event of a pass (event 0 of each key, every reading of an axis) and sets the changed flag also when it catches nothing (`4c9dff`), with a keyboard and with a pad (live: +0xc98 0 → 2 in the first pass after Enter).
So Enter on a row and then the same key again leads to an autosave when OPTIONS is left. While the window has no focus an XInput pad reads as at rest: that is a movement of an axis that was held, and it is caught.

Key names (DIK → text): letters and digits as themselves (0x02 `1` .. 0x0b `0`); 0c `-` 0d `=` 0e BACKSPACE 0f TAB 1a `(` 1b `)` 1c RETURN 1d LEFT CTRL 27 `;` 28 `'` 29 `` ` `` 2a LEFT SHIFT 2b `/` 33 `,` 34 `.` 35 `\` 36 RIGHT SHIFT 37 `*` 38 ALT 39 SPACE 3a CAPS LOCK 3b..44 F1..F10 45 Numlock 46 Scroll
47 Numpad7 48 Numpad8 49 Numpad9 4a `-` 4b Numpad4 4c Numpad5 4d Numpad6 4e `+` 4f Numpad1 50 Numpad2 51 Numpad3 52 Numpad0 53 DECIMAL 56 OEM_102 57 F11 58 F12 9c NUMPADENTER 9d RIGHT CTRL b5 DIVIDE b8 ALT GR c7 HOME c8 UP c9 PAGE UP cb LEFT cd RIGHT cf END d0 DOWN d1 PAGE DOWN d2 INSERT d3 DELETE db LWIN dc RWIN dd APPS;
01 `???`; F13..F15 and the Japanese and other extra keys have names too, anything else `?` (full list: `ui-front_tables.py`). `(`, `)`, `/`, `\` for `[ ] \ /` are the original's own mistakes.

### 7.7 CONTROLLER SETUP, module 0x2f, WHEEL.UI (`4c7eb0` init, `4c7fa0` show, keys `4c8450`, texts `4c8690`, accept `4c89f0`)

Title 0x1b4. Pads only. Rows: FFENABLED `FORCE FEEDBACK` 103 (`ON`/`OFF`, font 1, x 307), FFSTRENGTH `STRENGTH` 128, DEADZONE 156, LINEARITY 183, CALIBRATE 208.9; labels right aligned to 273. VIBRATION, PRESSURE, PEDALS hidden.
**FFENABLED always opens as OFF**, whatever the profile holds: both branches of `4c8238` zero it (`4c8252`, `4c8356`). So a visit that does not switch it on again stores OFF (live, stored flag slot + 0x170 + 4·player: 1, open and ESC → 0, switch ON → 1, open and ESC → 0).
If the device has no force feedback (`479160` = 0): FFENABLED disabled, label and value (50,50,50,102), focus DEADZONE; UP and DOWN go round DEADZONE, LINEARITY, CALIBRATE (live with `479160` patched to 0). FFENABLED OFF: STRENGTH disabled (50,50,50,102), its slider's filled part and marker hidden; ON: normal, but its label stays (50,50,50) when focused. Always opens with focus FFENABLED (if enabled).
Sliders n 0..10, n = trunc(v·10 + 0.5), clamped, sound 8 if it could move: VOLBAR 168x9 at 310, (150,150,150) and the first n parts black; marker VOLSLIDE at 310 + 16.8 n − 5.5, (204,204,204), focused (255,255,124,255). DEADZONE and LINEARITY are the joystick or the wheel set of the profile by type.
Arrows for rows 1..6: right.x = value.x + text w + 0.0125 for ON/OFF; y = row.y + 0.148148·bar.h (`4c8d9b`); bar.x = right.x + aw + 0.00625 − 1. CALIBRATE: Enter icon at the right end, bar.x = row.x + row.w − 0.95.
Enter: only CALIBRATE (accept transition → 0x2d); others refused. ESC and CALIBRATE store [0x14] vibration, [0x10] pressure, [0xc] ff, [0xd] strength, [0xe] linearity, [0xa] dead zone (n·0.1); ESC → CTRLS.

### 7.8 CALIBRATION, module 0x2d, CALIB.UI (`4a8bd0`, `4a8d70`, per frame `4a8eb0`)

Title 0x1b3. No focus of its own, no menu bar. **Enter locks the menus for good** (live): it presses CALIBRATE of the hidden page before, whose exit animation takes the input away and never ends, as the page is not drawn (`deviations.md`). The arrow keys move the focus and the values of that hidden page, with their sounds. Six rows y 94, 120, 146, 172, 198, 224.1: labels `X AXIS`, `Y AXIS`, `X AXIS` (the file repeats text 0xd2), `RX AXIS`, `RY AXIS`, `RZ AXIS`; per axis minimum seen (font 1, right aligned to 265), slider at 271.6 (value 0..1 → trunc(v·10+0.5) of 10 parts), maximum seen (x 450). Starts from 99999 / −99999.
ESC: box 0x475 `Are you sure you wish to use this calibration?` YES / NO; YES stores the ranges, NO closes the box only.

### 7.9 LANGUAGE (0x18, LANG.UI), SCREEN FREQUENCY (0x3c, FREQ.UI)

Built but never opened on PC: all pages are opened by 0x49c190, 0x49fd80, 0x49fe50 and 0x49fe20, and none of their callers, with a fixed number or a computed one (0x13, 0x2a, 0x37, 0x3e, 2, 3 or the page that is open), gives 0x18 or 0x3c. LANG: title 0x2d8, five buttons, value [0x22]. DRIVR.UI (`4b2830`) is unused as well.

## 8. FILE screens, 0xf..0x12

`save-profile.md` 3.

## 9. Message box (`4b7700` build, `4b8040` open, `4b84c0` close, `4b89d0` per frame)

One box for the whole game, a tree of code-made objects attached to the top screen; it **covers the whole screen, opaque** (GRADY.PSD 0 0 640 480, also over a race).

| object | box | look |
|---|---|---|
| icon | 277 100.8 84 84 | tint (255,249,135,255); QUESTION.PSD with two buttons, EXCLA.PSD otherwise |
| title | 0 38.4 640 67.2 | `CONFIRM?` 0x1ab / `FORD RACING 3 SHUFFLE` 0x1ac: **never drawn** (DRAWABLE 0) |
| text | 32 144 576 220.8 | font 2, centred both ways, word wrap, (50,50,50,255): barely readable on GRADY |
| buttons | two: 106.9 374.4 213.1 26.4 and 320 374.4; one: 256 374.4 128 26.4 | BUTTON.PSD, tint alpha 0; focused (255,255,0,76); text centred, font 2, (50,50,50) in both states |
| ring + Enter icon | 26.4 x 26.4 | only on the focused button: inside its left end (left and single button), right end (right button); ring blinks 0.2667 s |

- Two buttons: `YES` 0x2cf / `NO` 0x2b6 by default, **focus on the right one**; LEFT/RIGHT switch (links both ways, sound 8). One button: `OK` 0x2b9. Item numbers: left 0x64, right 0x65, single 0x67.
- Opening: background fades in for 0.1667 s (its colour channel; alpha 0 → 1), then icon, text and buttons appear at once (`4b87c0`). Live: box visible 0.05 s after the key, contents 0.18 s later. Input works from the first frame. Enter on the focused button: sound 1, closes at once, then the callback runs with the button. The object that had the focus gets it back. (`4b84c0`: the box is hidden, the focus goes back with its callback, and only then the box leaves the page's tree.)
- `4b85f0(text)`: information with OK. `4b8630(text)`: no button, closed by code (key capture). `4b8660(text, callback)`: help box with OK. `4b8860` (key icon animation, network page only); `4b8610`, `4b8950`, `4b87e0`, `4b8790` have no caller.
- ESC: refused, sound 9.

**Help ("tutorial") boxes**, shown when a page is opened forwards (not with ESC) and the profile's flag at +0x8c + 4·i is 0; icon `!`, OK stops the speech (`51d650`). The flag is set only when a race of that kind has been finished (`race-flow.md` 4), so the box returns until then:

| i | page | text | speech |
|---|---|---|---|
| 1 | CHALLENGE SELECT | 0x1c2 `SHUFFLE CHALLENGE BOASTS A NEW SET OF CHALLENGES FOR YOU TO COLLECT CARS FOR YOUR FORD COLLECTION. WIN A CAR'S CHALLENGE TO COLLECT THAT CAR, TRACK, AND RACE TYPE.` | ad |
| 2 | FORD COLLECTION mode page | 0x1c3 `FORD COLLECTION ALLOWS YOU TO CREATE YOUR OWN CHALLENGES USING THE CARS, TRACKS, AND RACE TYPES YOU HAVE COLLECTED. THERE ARE A FEW LITTLE SURPRISES IN STORE THAT AREN'T ANYWHERE ELSE...` | b0 |
| 3 | COMPETITION SELECT | 0x1c5 `SHUFFLE COMPETITION ALLOWS YOU TO COMPETE IN A NEW SERIES OF COMPETITIONS. THESE COMPETITIONS GRANT YOU PRIZE MONEY TO PERMANENTLY PURCHASE CARS FOR YOUR FORD COLLECTION. WINNING A RACE WILL ALSO GRANT YOU THE TRACK THAT YOU DROVE ON.` | b1 |
| 4 | split-screen mode page | 0x1c4 `MULTIPLAYER ALLOWS YOU TO RACE AGAINST A FRIEND USING ANY OF YOUR COLLECTED CARS AND TRACKS IN PROBABLY FOUR DIFFERENT RACE TYPES.` | bb |

All other boxes of the PC game without network: 0x512 (enter another cup), 0x594 (retire), 0x2a3 (restart), 0x1fb (retry), 0x1f8 (exit), 0x2d4 / 0x2d5 (load / save failed): see `ui-career.md`, `save-profile.md`.

## 10. Test vectors

From the live trees, 640x480; more in `ui-front_trees.json`.

| case | expected |
|---|---|
| START, t s after opening, alpha of PRESS ENTER | 0: 0 · 0.5: 127 · 1.0: 255 · 1.5: 177 (start alpha now 100) · 2.0: 100 · 3.0: 255 |
| GMOPT SAVE = ON: left, right arrow, bar | 320 77 · 376 77 · −245 73 |
| GMOPT GEARS = AUTOMATIC / MANUAL: right arrow x, bar x | 440, −181 / 416, −205 (both y 103, arrows 107) |
| DISP SPEEDO = MPH | arrows 320, 389 (y 107.9); bar −218.9 104 |
| AUDIO n = 7 | value width 117.6, marker x 424.6; n = 6: 100.8, 407.8 |
| WHEEL n = 7 / 2 / 8 | marker 422.1 / 338.1 / 438.9 |
| CTRLS KEYBOARD, JOYSTICK, pad name | right arrow 234, 230, 324; bar −380, −384, −290 |
| credits | 124 lines, 2114 px, 66.0625 s |

## 11. Not determined

- Mouse in these screens: moving the pointer changed nothing in the harness and no UI handler for it exists (`ui-engine.md` 7.6).
- Pads on START, from the original's own poll (emulated, `ui-front_keys.py`), not seen in the running game, which has no pad input in the harness: button 0 of an ordinary pad does nothing; **A of XInput pad 1 starts**, as the plugin makes it the Enter key while no profile has chosen that pad.

## 12. From one page to the next (live, `ui-front_walk.py`)

State 2 (DONE) or 1 (BACK) → in the same pass of the main loop the gameflow takes the values, names the next module and sets state 3; **the old page is drawn once more**, its clocks go on → in the next pass, after the poll,
the new page opens (state 4) and is drawn. So one picture of the old page lies between a key and the next page. The work of a FILE page and its wait of 0.2 s happen while it
opens, so it ends at once: it is drawn twice.

## 13. The Rust pages and what they were compared with

`rust/crates/fr3-ui/src/screens/front/`; `store.rs` is the gameflow's part, which writes the values into the profile (`49cbb0` for the modules 9, 0xd, 0x2b, 0x2e, 0x2f, 0x30, 0x32, 0x33). LANGUAGE and SCREEN FREQUENCY (7.9)
are not ported: nothing on a PC opens them.

Compared are, after every step (a key press, a pass, a typed character), every word of every object of the page, every primitive with its clip, every sound, the end of the
page with its values, and all settings of the profiles. A page starts from the same profile and devices on both sides.

| data | what | result |
|---|---|---|
| `ui-front_keys.bin` | **from the devices up** (`ui-front_keys.py`): keyboard, the plugin's XInput pad and up to two more pads or wheels at random, window with and without focus, through the original's own poll `477ec0`, stack of bindings, capture, calibration, page code and `49cbb0`, in the order of the main loop; 640x480, 1280x720, 1024x768. The crate keeps the characters of the name box and 7 of 59 walks of 60 to 300 passes | all equal; it found what 3, 4, 5, 7.1, 7.6 say about late characters, autosave, the end of C, CLEAR and waiting for a control |
| `ui-front_pages.bin` | the original's page code under `emu.py` (`ui-front_port.py pages`), its handlers called directly: every page with every key; 640x480, 1280x720 and (not kept in the crate) 1024x768, 800x600 | equal |
| `ui-front_random.bin` | walks of 220 random steps through these pages with random keys, frame times, profiles and three devices (`random`); 640x480, 1280x720, 1366x768, 640x400, and (not kept) 800x600, 1920x1080, 1280x1024, 2560x1080, 1600x900 | 58 walks equal; 8 are kept |
| `ui-front_live.bin` | the running game (`ui-front_walk.py`), led by its own gameflow, words of the objects only: all pages above, the FILE page for the autosave, for SAVE GAME, for loading at the start and for a damaged file with its box, at 640x480 and 1280x720; OPTIONS, AUDIO, DISPLAY over a paused race with one and with two drivers at 640x480 | 2392 steps, 56678 lines equal |
| pictures (not kept) | the back buffer of the running game at 92 moments of those walks (`PICTURES=DIR ui-front_walk.py`), every page, pages on their way in and out, boxes, against what `fr3-render` draws of the port's page (Mesa's rasteriser on both sides), 640x480 and 1280x720; not the pages over a race | every pixel within 1 of 255 |

Code of the pages that no run reached (basic blocks counted over all emulated runs): complaints about impossible values, the letter wheels of name entry, LOAD and SAVE of DRIVER SELECT, rows for consoles.

Given to the port, not computed by it: how far the clocks of the FILE page, of START and of the rings of DRIVER SELECT are when the page opens (live), as they go on from the start of the game.
In the emulated runs file work, sound, drawing and the device driver are replaced. The pad of the running game is the one that Wine reports, at rest; moved axes on CALIBRATION, pressed pad controls, the missing controller and the cheat are compared under `emu.py` only.
