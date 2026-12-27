# Race setup screens: mode, car, track, options, quick race, loading (label ui-race-setup)

Modules CMODE (3 collection, 27 split screen), CAR (1; 5 cup, 29 network), TRACK (63), ROPT (57), loading (25, 26).
The object system, the standard show/accept/back behaviour, the selection bar and text rules are in `ui-engine.md`; pages
and plugin rules in `addons-plugin.md` 4-5; the race rules behind ROPT and the quick race in `modes-standard.md` 1-2; routing in
`race-flow.md` 4. This document gives what these screens do on top. Coordinates are 640x480 pixels measured live
unless they are written as fractions; node positions not listed come unchanged from the `.UI` files.

**Evidence.** Annotated disassembly of the running code (`ui-race-setup_asm.py START END`), live sessions at 640x480 and
1280x720 (`ui-race-setup_live.py`, `ui-race-setup_timeline.py`, ~200 Hz), the original code in the emulator
(`ui-race-setup_vectors.py`), data files (`ui-race-setup_lists.py`). Reference pictures and object trees:
`artifacts/reference/work/ui-race-setup/` (a_, b_ race setup; c_ropt1..11 options per mode; d_ off-road and split screen; e_ 1280x720;
f_ quick race and loading). Unproven statements are marked UNVERIFIED.

`ui-race-setup_sounds.py` records every interface sound and announcer sample the running game asks for, key by key.

**Easily missed, all seen live:** (1) a location or class that is not allowed is **not** skipped by the focus; it takes the focus, shows
a message and refuses Enter. (2) The cars of a refused class are **not** hidden. (3) A GRAPHIC with STRETCH_GRAPHIC 0 is cropped to its
box (`48aa20`; `ui-engine.md` 6): the drawn part is the picture's top left `min(box, picture)`. (4) **Backspace** and pad button 1 are "back" like ESC on
the car page and the track page, and only there (`4ab170`, `4c5620`; on CMODE and in the other menus Backspace does nothing).

## 1. Flow

GAME_FLOW > SINGLE PLAYER > FORD COLLECTION > CMODE > CAR (class page, then car page) > TRACK (location page, then track
page) > ROPT > race. Split screen: MULTIPLAYER > SPLIT-SCREEN > CMODE > CAR (class page, player 1 car page, player 2 car
page) > TRACK > ROPT. ESC goes back one *page*; a screen reached with ESC opens directly on its second page (car page, track page)
(`49c6a0()` = 1, "how the last change was made" = back). CAR and TRACK keep their focus because the last choice is remembered.

Every accept uses the standard 0.33 s exit (blinking focus object, everything else returns to its start); ESC changes screen in the
next frame. Between the two pages of one screen there is no exit: the picture and windows switch in one frame (section 3.3).

## 2. CMODE (`4ad890` init, `4ad950` show, `4adc40` focus, `4adcd0` accept, `4add30` layout)

Title 0x1b9 `CHOOSE A RACE TYPE`, back icon and text on. Buttons are given to the modes in RULES.DAT order (= enum order 1..11);
in split screen only modes with `:MULTIPLAYER` 1 (all 11 here). BUTTON(n+1).. BUTTON11 are hidden; 12..17 never shown.
Picture `GRAPHICS\GAME\COMMON\MODEICON\<ICON_FILENAME>.PSD`.

| button | mode | icon | name | description | speech on accept |
|---|---|---|---|---|---|
| 1 | RACING | RACING | STANDARD RACE | TXT_GAME_MODE_STANDARD_RACE_DES | UI_COLL_STANDARD |
| 2 | RACING_BOOST | BOOST | BOOST | "YOU GET TWO BOOSTS PER LAP. ..." | UI_COLL_BOOST |
| 3 | ELIMINATION | ELIMINAT | ELIMINATION | "EVERY LAP THE LAST TWO ..." | UI_COLL_ELIMINATION |
| 4 | OVERTAKE | OVERT | OVERTAKE | "OVERTAKE AS MANY ..." | UI_COLL_OVERTAKE |
| 5 | DUEL | VERSUS | GAUNTLET | "A 3 LAP RACE IN WHICH ..." | UI_COLL_DUEL |
| 6 | DRAFTING | CATCH | DRAFTING | "CATCH AND ELIMINATE ..." | UI_COLL_DRAFTING |
| 7 | RACELINE | RACELINE | RACING LINE | "USE YOUR BOOST ..." | UI_COLL_RACING_LINE |
| 8 | RELAY | RELAY | RELAY | "GET THE BATON ..." | UI_COLL_RELAY |
| 9 | DRIVING_SKILLS | SKILLS | DRIVING SKILLS | "COMPLETE ONE LAP ..." | UI_COLL_DRIVING_SKILLS |
| 10 | SECONDS_OUT | SMASH | TOKEN GRAB | "COLLECT THE REQUIRED ..." | UI_COLL_SECONDS_OUT |
| 11 | TIMEATTACK | TIMEATTA | TIME ATTACK | "IT'S JUST YOU ..." | UI_COLL_TIME_ATTACK |

Always use the mode's own keys: name `:INGAME_TEXT_ENUM`, text `:DESCRIPTION_TEXT` (a locked mode shows `:HOWTO`), speech `:SPEECH_TYPE`.

**Layout** (`4add30`, on every show; fractions of the screen). `h` = BUTTON1's **height** fraction (AUTOSIZE 60x59 at 640x480:
h = 0.1227; note that a height is used as a width), `gap = (0.796893 - 6 h) / 6`. BUTTON1 at (0.152083, 0.152083).
With `p = 0.15166`:

- normal: for n = 2..11: `q = p + h`; n even: `x = q + gap/2 - h/2`, y = 0.291667 (p unchanged); n odd: `x = q + gap`, y = 0.152083,
  then `p = x`. Zigzag: odd buttons in the top row, even ones between them in the lower row.
  Live x: 97.3 139.6 182.1 224.6 267.1 309.6 352.1 394.6 437.1 479.6 522.1; y 73.0 (odd) and 140.0 (even).
- split screen: one row, `x = p + h + gap`, y = 0.152083, p = x: 11 buttons run off the right edge; from button 7 they are cut or
  invisible (seen live). Keep this.

(The same `set position` call writes start and end, so the buttons do not slide.) LEFT/RIGHT only, in button order with wrap
(1-2-3-...-11-1), so the focus alternates between the rows. UP/DOWN do nothing.

**Colours** (picture tint): allowed (199,255,255,255), focused (255,255,124,255); locked mode (50,50,50,102), focused (128,128,64,255). No mode is locked in
this game.

MODENAME takes its row's place: at first show its position := MENUBAR's end position (89.1, 217.0). On focus: set MODENAME
and MODEDESC, restart both objects' animations; remember the mode (`591bb4`). The bar does not move. MODEDESC (115.9, 252, w 448) is word-wrapped.
Start focus: the remembered mode if it is offered (even if locked), else the first unlocked one in button order, else BUTTON1.

**Help box** (not when reached with ESC): collection, profile flag [2] = 0: text 0x1c3 TXT_HELP_BOX_COLLECTION, speech 0xb0; split screen, flag [4] = 0:
text 0x1c4 TXT_HELP_BOX_MULTIPLAYER, speech 0xbb. Icon `!`, one OK button; closing it stops the speech (`51d650`). It covers the screen:
the first Enter only closes it. Closing does not set the flag: the box comes back on **every** entry until a race of that kind has been finished (`4a0d80`, called when the results close; `save-profile.md`). Seen live twice in a row.

## 3. CAR

### 3.1 Data

Car record `r = node + 0x20` (list `594c90`, CARDATA.DAT order, `51ee10`):

| off | tag | | off | tag |
|---|---|---|---|---|
| +0 u8 | index in file | | +0x15c | challenge theme 0..7 |
| +1 u8 | CAR_APPROVED: 0 = never listed | | +0x160 | SPEECH_TYPE sample |
| +2 u8 | number of VALID_LIVERY lines | | +0x164 | CAR_APPROXIMATE_TOP_SPEED |
| +3 | CAR_TYPE name | | +0x170 + 4k | CAR_PERFORMANCE k: 1 ACCELERATION, 2 BHP, 3 AGILITY, 4 SPEED, 5 WEIGHT, 6 WEIGHT_IN_KILOS |
| +0x44 | INGAME_TEXT_ENUM | | +0x190 u16 | CAR_MODEL_YEAR |
| +0x50 + 0x14 i | livery i: picture name[16], then +0x60 + 0x14 i its letter | | +0x194 | body record; body + 0x5c = folder under `3ddata\cars\` and model name |
| +0x154 | CAR_GROUP_TYPE class | | | |

Livery letters (enum `590ab0`): 1 A, 2 A1, 3 A2, 4 B, 5 B1, 6 B2, 7 C, 8 C1, 9 C2, 10 DEFAULT, 11 D1, 12 D2.
**The profile stores one livery letter per car** and per player (`4a20c0(player, car)`, `4a2090` sets); in a new profile it is the car's
**first** VALID_LIVERY line (`4a2030`), which is not always DEFAULT (e.g. BOSS_302 starts with A).

**Thumbnail** = picture `GRAPHICS\GAME\MATRIX\<picture name of the car's current livery>` (`4a5140`). Cars whose lines name `QUESTION`
show the `?` sign: it is their picture, **not a lock**; they can be chosen like any other car. All 148 cars are approved and unlocked.

Classes in button order and grid order (page = 16):

- VINTAGE (6): MODEL_T MODEL_A 46_CONVERTIBLE 49_COUPE 49_COUPE_MOVIE F1_1948_CLONE
- CLASSIC (27): THUNDERBIRD TBIRD_62 GALAXY_64 THUNDERBIRD_66 FAIRLANE_500 FAIRLANE_66 MUSTANG_68 MUSTANG_68B ESCORT_DX BOSS_302 FALCON_XY_HO CAPRI_RS2600_70 GT70 BOSS_351 MACH1_AGENT RANCH_1972 | CAPRI_1600_GT MACH1_SIXTY FALCON_XB_GT ESCORT_RS2000_73 GRAN_TORINO RANCH_1975 CAPRI_78 46_CONVERTIBLE_CLASSIC 49_COUPE_CLASSIC 49_COUPE_MOVIE_CLASSIC BRONCO_66_CLASSIC
- MODERN (20): CAPRI_85 CAPRI_87 MUSTANG_1993 POWERSTROKE EXPEDITION_98 TAURUS_SHO PUMA FORTYNINE CROWN_VICTORIA FOCUS_SVT THUNDERBIRD_2002 THUNDERBIRD_MOVIE MUSTANG_GT03 FALCON_XR6 MONDEO_ST220 MONDEO_TDCI | FIESTA_ST MUSTANG_2005_V6 MUSTANG_2005_V6_CLONE F150_STX
- PERFORMANCE (28): 66_GT40 RCODE SHELBY_GT500 BOSS_429 RS200_PERFORMANCE RS500 ESCORT_RS MACH3 TICKFORD_TS50 COBRA_1999 SVT_THUNDER FOCUS_FR200 LIGHTNING_SVT FALCON_XR8 VISOS MUSTANG_CON | LIGHTNING_SVT_2004 MUSTANG_2005 GT70_PERFORMANCE EX_PERFORMANCE CAPRI_RS2600_EV VEMAC_320R MCLAREN_F1_GTR PANOZ_GTR1 SINTURA_GTS AUDI_TT NOBLE_M12_GTO QUAIFE_GT1
- HIGH_PERFORMANCE (24): SHELBY_SUPERSNAKE RS200_EVOLUTION GT90 INDIGO FR500 COBRA TAURUS_STOCK_A FORD_GT FPV_BOSS_290 FR100 ADRENALIN MUSTANG_GTR FOCUS_AIR_FORCE SHELBY_GR1 2006_FORD_GT BMW_M3_GTR | AUDI_R8 BENTLEY_SPEED_EIGHT BMW_LMR DOME_S101 LISTER_LMP PANOZ_LMP_SPIDER PILBEAM_MP84 CHAMP_CAR
- OFFROAD (30): F1_1948 F100_1956 F100_1965 BRONCO_66 F150 EXPEDITION_98_XLT EQUATOR 2001_ESCAPE MIGHT350 F350 EXPLORER F150_2004 F150FX4 BRONCO SUPERCHIEF RANGER | EXPLORER_2008 SPORTRAC EXPED ESCAPE F250SD F350SD F150_09 RANCH_1975_OFFROAD DEFEND DISCO3 FREEL2 RRSPORT STORMER SVX
- RALLY (13): SRP_BRONCO_66 MUSTANG_RALLY GT70_OFFROAD CAPRI_1600_GT_RALLY ESCORT_RS2000_73_RALLY RS200 RS500_RALLY ESCORT_RS_RALLY FOCUS_WRC PUMA_RALLY EX FIESTA_RALLYE EXPLORER_ADR

(These are the lines as `ui-race-setup_lists.py` reads the shipped CARDATA.DAT; a rebuild reads the file.)

**Allowed**: `4abe80(car)` = unlocked(type 1, index), or MODEL_T in the cup car select. A class: `4abeb0(class, mode)`: VINTAGE is refused in
modes 4, 5, 6, 8, 9, 10, 11.

### 3.2 Class page (`4a9b90`, `4a9e70`; focus `4a9f70`; accept `4aa270`)

Background CAR.PSD, title 0x19c `CHOOSE A VEHICLE CLASS`, GROUPWINDOW visible, CARNAMEWINDOW and CARINFOWINDOW hidden, no 3D car.
MATRIXWINDOW is moved up by half a screen (y = -0.5), so **the class page shows the dark panel and the focused class's
thumbnail grid at the top** of the screen: panel (10.9, 48, 640x120), black, alpha 76; slots at y 57.6 and 110.6.

Rows (BUTTON1..7, right-justified to x 337, live y): 211.1 VINTAGE, 236.0 CLASSIC, 261.0 MODERN, 283.9 PERFORMANCE, 310.0 HIGH PERFORMANCE,
335.0 OFF-ROAD, 360.0 RALLY; BUTTON8 hidden. UP/DOWN with wrap 7-1 (the links skip the hidden button).

On show: `class` = the selected car's class, or 1 (CLASSIC) when no car was chosen in this session. In the cup it is the cup's class and
the page is skipped (straight to the car page).
On focus: the grid is refilled with the page that holds the selected car, else page 1 (`addons-plugin.md` 4): each filled slot is shown with its thumbnail,
tint white if allowed, (96,96,96,255) if locked, and its animation restarts (the thumbnails drop in again, section 3.4); empty slots are hidden. If the class
is refused, WRONGCAR (box 32, 78, 576x125; font 1, justify 0, wrapped, white) shows text 0x514 over the thumbnails, which stay visible at full
brightness. The bar slides to the row.
Accept: allowed: speech of the class (`addons-plugin.md` 5.1), standard exit of GROUPWINDOW only, then 3.3. Refused: nothing is spoken and nothing changes,
**but the sound is still 1 ACCEPT** (`4aa270` does not set 9; recorded live: sound 1, no speech).

### 3.3 Opening the car page (`4aa330`, `4aa3c0`, `4aa3e0`)

After the exit (or at once when reached with ESC), in one frame: input off; background := `GRAPHICS\GAME\COMMON\GRADB.PSD`; GROUPWINDOW and GLOWBUTTON hidden;
MATRIXWINDOW y = 0; its objects' animations restart: the thumbnails slide from their old place on the screen down to the bottom.
When slot 0 has arrived (its position-end callback, 0.1333 s), `4aa3e0`: input on; CARINFOWINDOW, CARNAMEWINDOW and GLOWBUTTON shown; title 0x199
`CHOOSE A VEHICLE` (split screen: 0x19a `PLAYER 1 - CHOOSE A VEHICLE`, then 0x19b `PLAYER 2 - ...`); standard enter animation
of CARINFOWINDOW; rotation angle := 8.8 rad; camera slide start 10.0, target 0.75. Focus: the player's selected car if it is in this
class (and allowed), else the first allowed car of the page, else slot 0.

### 3.4 Thumbnail grid

16 BUTTONs made by code (`4a9630`), children of MATRIXWINDOW after DARKPANEL and GLOWBUTTON; slot = row * 8 + column. All sizes are computed once
when the screens are created (at start-up, from the back buffer size W x H):

    w = 0.103125, h = 0.102083 (fractions, snapped to 1/4096 like script values)
    x[0] = 0.064131,  x[c+1] = x[c] + (floor(w * W) + 5) / W
    y[0] = 0.62,      y[1]   = y[0] + (floor(h * H) + 5) / H
    slide: start y = y - 0.5, end y = y; TIME_LENGTH 0.133333 s, OFFSET_TIME = column * 0.033333 s

The products are truncated values just below 66 and 49, so the pitch at 640x480 is 70 and 53 px, **and the gap is 4-5 screen
pixels at every resolution** (1280x720: pitch 136 x 78). Boxes at 640x480: x 41.04 111.04 181.04 251.04 321.04 391.04 461.04 531.04; y 297.6
and 350.6; size 66 x 49.

GLOWBUTTON: picture `GRAPHICS\GAME\CARGLOW.PSD`, stretched, yellow (255,255,0,255), 4 px outside the slot. From the slot's highlighted box
(x' = x - 0.004, y' = y - 0.005, w' = 0.111125, h' = 0.112083), all in pixels: `gx = floor(x' W) - 4 + 0.05`, `gy = floor(y' H) - 4 + 0.05`,
`gw = floor(w' W) + 8 + 0.05`, `gh = floor(h' H) + 8 + 0.05`. Slot 0: 34.05, 291.05, 79.05 x 61.05; slot 1 x = 104.05. It jumps to the focused slot.
Its alpha animates 0 to 255 in 0.1667 s once, when the page opens (delayed by the focused slot's own offset).
On focus GLOWBUTTON and then the focused thumbnail are moved to the end of the parent's child list (`4a3410`): **draw order = other thumbnails, glow,
focused thumbnail.**

Keys on the car page: LEFT/RIGHT wrap inside the row of 8 (slot 7 -> 0, 15 -> 8, seen live); hidden slots are passed over. UP/DOWN: other row, or page change
when the class has several pages (`addons-plugin.md` 4, with PGUP/PGDN, `[ ]`, wheel). FR3_PAGE_COUNTER `PAGE 1/2` (150,150,150,255) and
FR3_PAGE_HELPER_TEXT `PGUP/PGDN PAGE`, empty with one page.

### 3.5 Focus on a car (`4aa900`)

1. Allowed: read its stored livery letter; livery index i = first line with that letter. Remember the letter for the race. All thumbnails of the page get
   the picture of the present player's letters again (`4aa2b0` through the plugin's P:c180): on player 2's page the colours that player 1 picked are gone.
2. The old model is removed **at once** and the new car's files (`3ddata\cars\<folder>`) load in the background; the turntable is empty until they are in (9 passes, 0.15 s live; `ui-engine.md` 12.1).
3. CARNAME := the car's name, animation restarted: it slides in from x 677 to 37.03 in 0.1667 s at y 81 while the bar stays (the bar is at CARNAME's end place).
4. LOCKEDTEXT empty if allowed; locked: 0x4c6 (cup car) or 0x4c7 (challenge car, `r+0x15c` != 0), glow colour (255,0,0,255), and the four bars hidden.
5. COLOUR_ICON (PCKEYC) and COLOUR_TEXT `CHANGE LIVERY` are shown when the car is allowed, the liveries are unlocked (list 6) and it has more than one livery line.
6. The bars restart (3.6), the glow moves.

Sound: the standard 8/16, recorded live. **C** (`4ab260`): only if the model is on show, allowed, liveries unlocked and more than one: i = (i + 1) mod count (line order);
the letter is stored for this car in the profile, the thumbnail changes to that livery's picture, sound 1 ACCEPT, the model is built again with the new skin **where the old one stood, angle
and x kept** (`4ab8d0`: only a model put on an empty turntable starts at x = 10). Otherwise sound 9 LOCKED.
The set of keys is put on by `4ab170` when the page opens: C is bound first, **in every car select, the cup's (module 5) and the network one (0x1d) included**; the test for these two modules
comes after it and only leaves out the page's own back keys (ESC, Backspace, pad button 1), so there ESC is the standard back and leaves the screen instead of
going to a class page. (Live with the module variable set to 5: C changed the livery with sound 1, ESC left CAR.)

Enter: locked: sound 9. Else the car is the player's choice, the car's own speech sample (`r+0x160`) plays, and either player 2 chooses (split screen: directly
`4aa3e0` again, without exit animation and without a class page) or 3.7. ESC (Backspace, pad button 1): sound 2, back to the class page in the same frame, player index 0, also from player 2's page. In split screen C on player 2's page
stores the letter for player 2 only (live: letters DEFAULT, A for the same car).

### 3.6 Rating bars (`4aab14`, `4ab360`)

Rows SPEED, HANDLING, ACCELERATION, WEIGHT = TOPSPEED (performance 4 SPEED), AGILITY (3 AGILITY), ACCELERATION (1), WEIGHT (5).
RATING0.PSD (grey, always full) under RATING1.PSD (orange, 105x15 px, 8 segments of 13.125 px). Both have STRETCH 0: the picture is **cropped** to the box.

    segments = trunc((f64(f32(value)) + f64(0.05f)) * 8)     do NOT round the sum to f32: 0.45 gives 3 and 0.7 gives 5
    width    = segments * 0.125 of the parent (105 px)

There is no upper limit: values 4..10 of the add-on trucks give a box up to 1050 px wide, but only the picture's own 105 px exist, so 8 full segments show.

Animation: stage 1, start width 0, end 1.0, alpha 0 to 255, TIME_LENGTH 0.15 s, OFFSET_TIME 0, 0.1, 0.2, 0.3 s for the four rows; when a row's position channel ends: offset 0, white, start width 1.0, end = the
value, restart: every bar sweeps to full in 0.15 s, then shrinks to its value in 0.15 s. Total 0.3, 0.4, 0.5, 0.6 s.

### 3.7 Leaving with a car (`4aa710`)

MATRIXWINDOW y = +0.5 and all thumbnails restart (they slide down off the screen, staggered); the focused thumbnail's position channel is off and its place stays;
GLOWBUTTON (y - 0.5 relative) stays round it and becomes the focus object, so **the yellow frame blinks** (0.025 s loop) and then fades out. The four bars get alpha 0 colours. CARINFOWINDOW and CARNAMEWINDOW: only
CARINFOWINDOW leaves with the standard exit. Turntable target := 10: the car slides out to the right (0.167 s). The next screen comes when both the exit transition and the last thumbnail's slide have
ended (0.38 s after the key, live). Only the last visible slot **of the top row** is waited for (`4aa850`). If that slot is the focused one, whose channel is
off, the screen still changes (tried with slot 7 of the car page and slot 5 of the track page).

## 4. Turntable (`4ab480`, draw callback of MATRIXWINDOW)

Drawn after CARNAMEWINDOW and before DARKPANEL, the thumbnails, GROUPWINDOW and CARINFOWINDOW: the car covers the name bar, and
the panel, thumbnails and texts cover the car. The background picture stays behind it.

**View**: viewport the whole screen, on wide screens too, with a wider horizontal angle (`addons-plugin.md` 2.1): the car stands where it does at 4:3, and on its way in and
out it is seen up to the edge of the window, beyond the 4:3 area where all pictures and texts end (live, 1280x720). Horizontal FOV 1.134464 rad (65 degrees), aspect 4:3: vertical = 2 atan(0.75 tan(hfov/2)) = 0.891465 rad.
Left-handed, x right, y up, z into the screen. Camera at (0, 0, -8), looking down 0.0757473 rad (4.34 degrees): `yaw 0, pitch -0.0757472887, roll 0`.
There is no sway, zoom or user control. Near plane tan(0.4749913559302881) / tan(hfov/2) = 0.8072284, far 4000 (`5167a0`, `515f00`).
It draws, turns and slides only while CARINFOWINDOW is shown; loading files are also picked up there (`4ab480`, first test).

**Object**: with a bounding box (min, max) and row vectors `p' = p * C * R * T`. The box of C is that of the shape's own mesh or first part (`43f240`), the one
of L that of **the second mesh that the shape's record names** (`43e360`: file word `control_words[1]`, else `[0]`, else like C; all 148 cars live, `ui-race-setup_cars.py`):

    C = translate(-(minx + maxx)/2, 0, -(minz + maxz)/2)
    R = rotation about y by angle a (matrix [cos a, 0, -sin a; 0 1 0; sin a, 0, cos a], rows)
    T = translate(tx, ty, tz)
    L  = clamp(maxz - minz, 4.2, 6.5)
    tz = -(6.2 - L) * 1.1
    ty = -0.8 - 0.1 * tz
    tx: see below

Each drawn frame **with a model on show**, after drawing with the old values: `a += 0.17453292 * dt` (10 degrees a second; a full turn takes 36 s), and tx moves toward its target at 55.500023 units
a second, ending exactly on it. The angle starts at 8.8 rad when the page opens and runs on over car changes; it stands still while no model is loaded.
tx starts at 10 for every new car and goes to 0.75: the car **slides in from the right** in 0.167 s; on leaving the target is 10.
dt is the frame time `5879f4`, not limited here.

**Parts drawn** (`4abad0`): headlight, brake and reversing light parts in their OFF version, no exhaust flames, static wheels with rotation 0, moving wheel blur hidden. Livery = the chosen letter (`4abe10`).

**Passes**, in order:

Every pass (`51a830`) first clears **the depth buffer only** (`51a6a0` with colour 0, stencil 0, depth 1): the background stays, and each pass is drawn over the
one before it whatever its depth. The environment map is `ENVIRO_3`, no fog (`render-cars.md` 13).

1. Reflection: the same matrix with its second row (the car's up axis) negated: mirror image in the plane y = ty below the wheels. Flags +0x70 = (flags & 0xff00ffed) | 0x200012: opacity byte 0x20, bit 1 "mirrored" (culling
   reversed), bit 4 "use opacity". An object with opacity goes through three passes of its solid surfaces, Z test on (`render-cars.md` 4.7): depth only (ZERO/ONE); diffuse, SRCALPHA/INVSRCALPHA;
   environment and highlight, ONE/ONE; then its glass, no Z write (4.6). The opacity used is 32/256 = 0.125.
2. Shadow model `<name>_SHADOW` if the database has it, normal matrix, opacity byte 255 and bits 1 and 4 off (an ordinary object: its solid surfaces are opaque, its translucent ones blend by texture alpha), lit with ambient 0 and a black light.
3. The car, normal matrix, opaque.

**Light**: ambient (128,128,140)/255 x 1.0; one directional light (192,192,192)/255, direction the light travels (-0.0435779, -0.9961947, 0.0754791) (yaw -30, pitch -85 degrees). A locked car
would use ambient (90,90,100) x 0.5 and light (160,160,160); it is never loaded. (The value 172 in `591b06` only selects these lights; every pass writes its own opacity byte.) Material, environment map and reflection on the paint are the car renderer's (renderer documents).
The areas of `ui_3d.c` (INSTR, REWRD, TROPH) are the same scheme with ambient factor 0.7 (`ui-engine.md` 12).

## 5. TRACK

### 5.1 Data

Track record r = node + 0x20 (TRACKS.DAT order, `522ed0`): +0 index, +1 name[20], +0x15 ICON_FILENAME, +0x38 UNLOCKED, +0x3c REVERSE, +0x40 headlights flag, +0x44 surface, +0x48 INGAME_TEXT_ENUM, +0x4c location, +0x50 records, +0x54 terrain, +0x58 SPEECH_TYPE.
Pictures: `GRAPHICS\GAME\TRACKS\<icon>.PSD` (thumbnail; the reverse-direction arrow is part of the picture) and `GRAPHICS\GAME\RIBBONS\<icon>.PSD` (track map).

Locations in button order with their tracks (page = 6; `[icon]` where it differs):

- ENGLAND 3 "FORD RACING 2" (11): BAYAF BAYB BAYC FLORA FLORB FLORC | OVAL2 OVAL3 SPRING SPRING2 FUKUOKA
- PACIFIC 6 "(temp) other offroad" (18): JUNGA JUNGB JUNGC DESA DESB DESC | PACAF PACAR PACBF PACBR PACCF PACCR | ALASAF ALASAR ALASBF ALASBR ALASCF ALASCR
- JAPAN 4 "FORD RACING 3" (15): ENGAF[NEWAF] ENGAR[NEWAR] ENGBF[NEWBF] ENGBR[NEWBR] ENGCF[NEWCF] ENGCR[NEWCR] | JAPAF JAPAR JAPBF JAPBR JAPCF JAPCR | OVAL1F OVAL2F FR3TPF[OVALB]
- OVAL 5 "FORD STREET RACING (PC & PSP)" (38): BEACH1F BEACH1R BEACH2F BEACH2R DTOWN1F DTOWN1R | DTOWN2F DTOWN2R DTOWN3F DTOWN3R FWAY1F FWAY1R | NTOWN1F NTOWN1R NTOWN2F NTOWN2R NTOWN3F NTOWN3R | SANTA1F SANTA1R TOPAN1F TOPAN1R TOPAN2F TOPAN2R | BEACH3F BEACH3R HWOOD1F HWOOD1R TOVAL1F TOVAL1R | RIVER1F RIVER1R SANTA2F SANTA2R SKID2F SKID2R | SUN1F SUN1R
- ALASKA 1 "FORD RACING: OFF ROAD" (24): ICEAF ICEAR ICEBF ICEBR ICECF ICECR | ICEDF ICEDR DESAF DESAR DESBF DESBR | DESCF DESCR DESDF DESDR WATAF WATAR | WATBF WATBR WATCF WATCR WATDF WATDR
- ARENA 2 "TOTAL IMMERSION RACING" (19): TFUKUOKA[FUKUOKA1] TFUKUOKA2[TFUKUOKA] THOCKEN THOCKEN2 THOCKEN3 TMONZA | TMONZA2 TROCK TROCK2 TSCHILT TSCHILT2 TSEBRING | TSEBRING2[TSEBRING] TSILVER TSILVER2 TSILVER3 TSPRING TSPRING2 | TSPRING3

### 5.2 Location page (`4c45c0`, `4c4890`; focus `4c49a0`; accept `4c4d50`)

Title 0x1bd `CHOOSE A GAME'S TRACK ROSTER`; background GRADY.PSD (GRAPHICS\GAME\COMMON); GROUPWINDOW on, TRACKINFOWINDOW, glow and record table off; MATRIXWINDOW y = -0.4, so the panel
(24.1, 67.2, 640x144; (95,95,90), alpha 76) and the location's row of six thumbnails (y 73) stand at the top.
Rows x/y: 152/252, 167/276, 190/301.1, 212/325, 222/349, 225/373.9; UP/DOWN with wrap.

First focus: the location of the last track looked at in this session (`591fe0`, set on every track focus), if the class may race there; else the class's default: OFFROAD and RALLY 6 PACIFIC, all others 3 ENGLAND.
Not allowed locations take the focus, look like the others, and show WRONGCAR (32, 69.6, 576x125, font 1) over the thumbnails; Enter gives sound 9 LOCKED and nothing else:

| case | text |
|---|---|
| class not allowed, location 1 or 6 | 0x248 `OFF ROAD VEHICLES ONLY :(` |
| class not allowed, other locations | 0x247 `OFF ROAD VEHICLES AND ROAD CARS ONLY :(` |
| mode 9 or 10, location 1 or 6 (replaces the above) | 0x514 TXT_VINTAGE_RESTRICT |

Enter: location speech (`addons-plugin.md` 5.2), standard exit of GROUPWINDOW, then the same opening as 3.3 (`4c4db0`): background GRADB.PSD, MATRIXWINDOW y = 0, thumbnails slide down, then `4c4e60`: TRACKINFOWINDOW, glow, title 0x1bc
`CHOOSE A TRACK`. Focus: the last track if it is of this location and unlocked, else the first unlocked one, else slot 0.

### 5.3 Track page (focus `4c5230`, accept `4c5590`, draw `4c56d0`)

Six slots, one row, same construction as 3.4 with: w 0.139063, h 0.272917, x[0] = 0.073437, pitch `(floor(w W) + 5) / W`, y = 0.552083 (start 0.152083), TIME_LENGTH 0.133333, offset = column * 0.033333.
At 640x480 x 47 141 235 329 423 517, y 265, 89x131 (1280x720: x 94, pitch 183, 178x196.5). Panel at y 259.2.
Glow: slot box, `floor(x W) - 4 + 0.05` etc., `floor(size) + 8 + 0.05`: slot 0 = 42.05, 260.05, 97.05 x 139.05.
LEFT/RIGHT move and page (`addons-plugin.md` 4); the page is not shown anywhere. TRACKNAME slides from 690 to 50 in 0.1667 s on each focus, bar fixed at (50, 71). BACK_ICON (42, 412), BACK_TEXT (68, 404).

**Track map**: only while UNLOCKTEXT is hidden, right behind the background and **before** all objects of the screen (draw callback of the SCREEN): the ribbon picture, white tint, natural size, with
`x = 0.082 + (bw - rw)/2`, `y = 0.216667 + (bh - rh)/2` (fractions; b = size of RIBBAK.PSD, r = size of the ribbon). RIBBAK is loaded only for its size; the grid is part of the ribbon picture.

**Record table** HSC_TABLE_AREA (184, 103, 413x123, black alpha 90): `VEHICLE_CLASS_TXT` = `"%s : %s"` of 0x381 `VEHICLE CLASS` and the class name; headers DRIVER, VEHICLE, TIME (50,50,50); five rows from y 142, pitch 17, colour (204,204,204,255), x 188 / 320 / 507:
name, the car's **short** name (list column cut at 185.8 px), time `m:ss.cc` (`4f7a10`).
- It appears **together with the page**, in the frame slot 0 has arrived (0.1333 s; the focus call `4c5230` shows it), with the class left from before (CLASSIC at the first
  visit). When slot 5 arrives 0.1667 s later, `4c57a0` sets the first class and restarts the 4 s: 1 CLASSIC; on locations 1 and 6: 3 OFFROAD. So there the table shows CLASSIC for 0.17 s (seen live on ALASKA or PACIFIC with an off-road car). Hidden for a locked track.
- **It changes to the next class by itself every 4 s** (HSC_TABLE_TIMER, TIME_LENGTH 4, end callback `4c5a10`: class = class % 7 + 1, timer and area restart). No key changes it: UP and DOWN do nothing on the track page (live; `addons-plugin.md` 5.3 says otherwise).
- Focus on another track restarts the timer and the area; the class goes back to 1, except on locations 1 and 6 where it stays.

Locked track (none here): UNLOCKTEXT 0x293 `WIN A CHALLENGE OR RACE ON THIS TRACK TO COLLECT THE TRACK`, red glow, thumbnail 96 grey, no map, no table, Enter = sound 9.

Accept: speech sample 0x7e, table off, exit as 3.7 (window +0.4, glow - 0.4), and the other thumbnails also fade from white to alpha 0 while they slide. ESC (Backspace, pad button 1): back to the location page at once, sound 2.

## 6. ROPT (`4c27d0`, `4c2980` show, `4c2b90` texts, `4c2f50` keys, `4c3210` accept)

Title 0x1ba `CONFIGURE YOUR RACE SETTINGS`, background GRADY. Values, limits and defaults: `modes-standard.md` 2. Live check of every mode (new profile):

| mode | LAPS | OPPS | FIELD | DIFF | disabled rows |
|---|---|---|---|---|---|
| 1, 2 | 3 | 5 | MIX | EASY | none |
| 3 | 3 | 5 | MIX | EASY | LAPS OPPS |
| 4 | N/A | N/A | MIX | EASY | LAPS OPPS |
| 5 | 3 | 6 | MIX | EASY | LAPS OPPS |
| 6 | N/A | 5 | MIX | EASY | LAPS OPPS |
| 7 | 3 | 5 | MIX | EASY | OPPS |
| 8 | 3 | 3 | MIX | EASY | LAPS OPPS |
| 9, 10 | 1 | N/A | N/A | EASY | LAPS OPPS FIELD |
| 11 | 3 | N/A | N/A | EASY | OPPS FIELD |

- Focus on show: always RACE (`LET'S RACE!!!`). UP/DOWN with wrap in the order LAPS OPPS FIELD DIFF CATCH_UP RACE; disabled and hidden rows are passed over.
- CATCH UP row only in split screen (default ON, live).
- OPPS range (`49f3a0`): MIN_CARS - n .. min(MAX_CARS - n, 6 - humans), n = 1, in split screen 2. MIN_CARS of modes 1 and 2 is 1 in RULES.DAT, so alone it goes 0..5, and
  **in split screen -1..4: the row really shows `-1`** (live). -1 gives no opponents, like 0 (`526541`; live: the race starts with the two players' cars).
- With exactly 0 opponents FIELD shows `N/A` and is disabled; in mode 1 RACING DIFF as well (live: DOWN from OPPS then lands on RACE; not in mode 2, and not with -1). RELAY in split screen: OPPS `0`, FIELD and DIFF `N/A` (`4c2d84`, `4c2e34`).
- Sounds: each change of FIELD, DIFF, CATCH UP: 8; LAPS and OPPS: 8 only if the value moves, silent at a limit. LEFT/RIGHT on RACE: nothing.
- LAPS and OPPS stop at their limits (1..99 laps, not 9; no wrap); FIELD (MIX, MATCH), DIFF (EASY, MEDIUM, HARD) and CATCH UP wrap.
- Laps and opponents return to 3 / 5 only when the mode changed since the last visit; FIELD is kept for the whole session; difficulty is read from the profile at each show. DIFF changes the race (0x1c output), CATCH UP is stored in the profile.
- Enter on a value row does not start the race: sound 16 and the focus jumps to RACE. Enter on RACE: speech 0xca, standard exit.
- Colours: value texts (`<row>NUMBER`) take over the row's text colours and fade (`4a2f90`): (50,50,50,255), focused row (0,0,0,255), disabled (50,50,50,102).
- Bar: on RACE at (-227, 357) with the Enter icon. On a value row the icons are replaced by LEFTARROW / RIGHTARROW (19x19) beside the value, and the bar's right end is the right arrow's right edge: LAPS `3`: arrows x 395.3 and 435.7, y 220.9, bar x -185.3; `MATCH`: right arrow x 474.7, bar x -146.3. The bar and right arrow follow at once when the value's width changes.

Row y: 217, 242, 268, 297, 325.9, 357. Values x 420.

## 7. Quick race

QUICK RACE on the main menu: standard exit, then the loading screen, no setup screens (`race-flow.md` 3 stage 0xe). Races in the order QRACE_1, 2, 3, 4, 5, 6, 1, ... starting with 1 at every program start (not saved); QRACE_6 is a DUEL. Track, mode, laps and all cars come from the file; difficulty from the profile. **The player's livery is always the first VALID_LIVERY line of the file's car** (`526b80`: control PLAYER_ACTIVE, no `:LIVERY` tag in any QRACE file);
a letter picked on the car page is never used here (live: with the menu's letter forced to 4 B, the CAPRI of QRACE_1 stayed yellow DEFAULT). The menu's letters (gameflow +0xc08, 10 DEFAULT at program start, `49a471`) are read only when a car select closes (`49cd70`) and for the ghost (`4e1930`).
(Live: first quick race = JAPBF with the yellow CAPRI_RS2600_EV.)

## 8. Loading screen (`4b7330` load, `4b7400` draw)

Archive `graphics\loading\graphics`: picture LOAD over the whole screen (stretched on wide screens), no fade. Text 0x2b3 `LOADING`, font 2, colour (98,96,86,255), right edge at 0.948437 W, top at 0.856 H, **both then cut to whole pixels** (`41f1b8`: `40e720` draws without
a scale; the text of UI objects has one and is not cut): (548, 410) at 640x480. Nothing else is visible.
The code also draws nine bars (`_LOADBAR`, `_LOADBR2`; `race-flow.md` 13), but **nothing of them appears** in this game's pictures (row y 102-110, x 490-640 is black in the captures). No track name, tips or progress.
It closes when loading is done; there is no minimum time. Modules 25 (attract demo) and 26 (race) open it with the same call and arguments (`4a5fd5`), so the demo's loading screen is the same picture and text (code; not watched).
The start of the program shows it too while fonts, databases and menus load (`51c7a8`, without a module).
The screen is drawn only twice, at phase 0 and 0.0167 s (`4b7660`), so bar 0 is drawn with an alpha test at 255 and then 251 (255 - trunc(255 x phase / 0.9)), the others at 255; no pixel of them was seen. LOADING is left out only if font 2 or the texts are not loaded yet.

## 9. Texts

0x199 CHOOSE A VEHICLE; 0x19a / 0x19b PLAYER 1 / 2 - CHOOSE A VEHICLE; 0x19c CHOOSE A VEHICLE CLASS; 0x1b9 CHOOSE A RACE TYPE; 0x1ba CONFIGURE YOUR RACE SETTINGS; 0x1bc CHOOSE A TRACK; 0x1bd CHOOSE A GAME'S TRACK ROSTER; 0x1ce CHANGE LIVERY; 0x1c6..0x1c9 ACCELERATION HANDLING SPEED WEIGHT; 0x2a8 BACK; 0x2b3 LOADING;
0x2b7 N/A; 0x2b8 OFF; 0x2ba ON; 0x192 MIX; 0x193 MATCH; 0x10d / 0x10f / 0x10e EASY MEDIUM HARD. The help lines 0x60d and 0x1cf and the modes' `:HELP` are passed to an empty function (`4a3660`) and never shown.

## 10. Test vectors

Bars (width px of 105; emulated `4ab3d4` with the live control word 0x1e7f): value 0.2 -> 2 (26.25), 0.3 -> 2, 0.4 -> 3, 0.45 -> 3, 0.5 -> 4 (52.5), 0.6 -> 5 (65.625), 0.65 -> 5, 0.7 -> 5, 0.75 -> 6, 0.8 -> 6 (78.75), 0.9 -> 7, 1.0 -> 8 (105), 7.0 -> box 735, drawn 105.
Live: SHELBY_SUPERSNAKE (first car of HIGH_PERFORMANCE) 65.62 52.5 65.62 65.62; RS200_EVOLUTION 52.5 78.75 78.75 39.38; EQUATOR boxes 735 630 735 1050.

Turntable offsets, live: L <= 4.2 -> ty -0.58, tz -2.2 (RS200_EVOLUTION); SHELBY_SUPERSNAKE -0.63869, -1.61307 (L 4.7336); TAURUS_STOCK_A -0.67184, -1.28157 (L 5.0349); 2006_FORD_GT -0.62577, -1.74232 (L 4.6161).

| matrix (emulated `42a410`) | rows |
|---|---|
| object a = 8.8, t = (.75, -.58, -2.2) | (-.8110931, 0, -.584917) (0, 1, 0) (.584917, 0, -.8110931) (.75, -.58, -2.2) |
| camera | (1, 0, 0) (0, .9971325, .0756749) (0, -.0756749, .9971325) (0, 0, -8) |
| yaw .3 pitch .2 roll .1, t (1, 2, 3) | (.956425, -.0978434, -.2750958) (.036957, .9751702, -.2183506) (.2896295, .1986693, .9362932) (1, 2, 3) |

Time line of opening the car page at 60 Hz (seconds after slot 0 arrived): name x 677 (0), 613.8 (.016), 550.4 (.033) ... 37.03 (.166); SPEED bar 11.6 23.1 34.7 ... 105 at .15, then to 65.6 at .30; model loaded at .15: tx 10, 9.084, 8.169, 7.253, 6.337, 5.421 ... 0.75; angle 8.8, 8.80288, 8.80576 (+0.00288 per 0.0165 s).
Accept: key 0; slots gone .15; tx 10 at .18; glow blinks until .18, fades until .35; state DONE .38; TRACK shown .41.

Class allowed on location (mask): classes 1 2 4 5 6: 2 3 4 5; classes 3 7: 1..6.

## 11. How the port was compared

`fr3-ui/src/screens/setup/` holds the pages. Test data, all from the original:

- `ui-race-setup_port.py`: the original's code of CMODE, CAR, TRACK and ROPT with the plugin, from the init functions on, in the emulator, at 640x480 and 1280x720. After every pass:
  each picture, fill and text with its clip, sounds, speech, input state, values and way out, and all words of all objects; also locked cars, tracks, liveries and modes, the
  cup and network car select, all pages of the grids, all modes on ROPT, random keys from random states.
- the same probe with `more`: the last corners (no mode, car or track unlocked, a cup whose only car is MODEL_T, a page without the column that had the focus, the network page without a
  session, which shows nothing: `4a9d7c`) and long walks over several visits with other modes and cars in between, two keys at once and passes of 0 to 0.13 s, at eight more window sizes.
  All code of the four screens has run in these comparisons but for complaints, the parts of the 3D model (`4abad0`, seen in the pictures) and branches that this game's data cannot reach (`4c4d07`: a class barred from a road location).
- `ui-race-setup_live_pages.py`: the four pages in the running game, pass by pass, all words of all objects, both sizes; also the car select of a cup and of a network game, and in other languages (`FR3_LANGUAGE`).
- `ui-race-setup_cars.py`: length box and place of all 148 cars on the turntable of the running game.
- `ui-race-setup_pictures.py`: finished pictures of the running game (its back buffer) with the passes and keys that lead to them. The port's pictures, pages and renderer together, equal them within 1 of 255, but for up to
  13 pixels where the edge of a triangle of the car runs through the middle of a pixel; the car is put at the same angle and place in both. Eight of them are a test (`fr3-render/tests/ui-race-setup_pictures.rs`), with the loading page. The blinking of the
  selection ring goes on while a page waits for the next, so those passes are written down too.

Two things seen on the way: input is off from Enter until slot 0 has arrived (two entries of `_Consume_Events` lie on the stack, `4a3670` and `4aa330`), so keys during the
opening are lost; the plugin's page keys are looked at in the draw callback of MATRIXWINDOW, so the new page is in the same picture.

## 12. Not determined

- The attract demo's loading screen was not seen (the code opens it with the same call).
