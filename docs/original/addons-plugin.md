# FR3AddOns.asi 0.9.1 with the shipped ini

What the plugin changes in the shipped game, and what a rebuild must do. The plugin is part of the reference game: where
another document describes the bare exe, this one wins.

**Evidence.** Ghidra listing of the DLL, the code of `fr3.exe` compared before and after loading (254 changed runs, read
from `artifacts/reference/snap_race0`), the live game at 640x480 and 1280x720, and the plugin's own code run in the
emulator (`scripts/reference/probes/addons-plugin_vectors.py`; more live checks in `addons-plugin_live.py`). `P:xxxx` is an address in the DLL at image base
0x10000000; plain addresses are `game/fr3.exe`. The DLL's own table uses addresses of the April 2005 exe; all addresses
here are translated to the shipped October 2004 exe (link time 0x41640844; all 368 found).

**Ini.** `game/SCRIPTS/FR3AddOns.ini`, which differs from the README's defaults in: `MSAA=0`, `HUD=centered`,
`Backgrounds=stretch`, `StickDeadZone=0.05`, `LodDistance=2.0`, `ModelLod=0`, `CustomTracksName=TOTAL IMMERSION RACING`,
two extra classes, `[Freecam] Enabled=1 FOV=90 FovStep=10`. `FR3AddOns.log` in `game/` is a history of older versions
and settings; only its last block fits the shipped ini.

## 1. Every setting, and what a rebuild must do

| setting (shipped) | effect on the original | rebuild |
|---|---|---|
| WindowMode=borderless, Width=Height=0 | window covers the monitor, render size = monitor size, 32 bit | borderless at the monitor's size by default |
| VSync=1, RefreshRate=0, FrameCap=0 | drawing at the monitor rate, race simulated in fixed frames (§3) | §3 |
| Anisotropy=16 | none: linear min filters become anisotropic, but the game sets MAXANISOTROPY back to 1 (`415a08`) after the plugin has set 16 | no anisotropy (`render-world.md` 4.2) |
| MSAA=0 | none | none |
| (always) | depth buffer D24S8 (0x4b) in place of the game's D16 | 24 bit depth: pictures of coplanar and distant surfaces agree with 24 bits, not with 16 |
| FOV=1.0 | no change | - |
| Widescreen=1 | wider 3D view, vertical angle kept (§2.1) | §2.1 |
| UndoExeWidescreen=1 | takes the exe's own 16:9 hex patch out: 106 runs of code restored, including all 853x480 coordinates | use the 640x480 coordinates and 4:3 angles everywhere; never the 853-wide values in `game/fr3.exe` |
| (always) | `4a1e40`, the game's screen shape setting, always returns 1 = standard (it returned `[8d9834]`) | the exe's second, wide HUD layouts and wide split-screen rectangles are never used |
| Menus=pillarbox, HUD=centered, Backgrounds=stretch | 2D rules (§2.2) | §2.2 |
| FreeMouse=1, DPIAware=1 | Windows cursor free; the game's cursor follows it (§2.4) | §2.4 |
| XInput, SplitPedals, Rumble, PadInMenus... | §9 | §9 |
| PauseOnFocusLoss=1 | losing the window's focus runs the game's focus-lost callback (`[58c874]` = `499eb0`), see below; getting it back runs `[58c878]` once and clears it; rumble stops | same |
| [Graphics] all 1, ModelDetail=VisualRange=2 | effect bits `[8ccc48]`=0x1F (shadows, environment map, depth of field, heat haze, bloom = bits 0..4), `[8ccc44]`=2, `[594b3c]`=2 | all five effects on, highest detail and range |
| ModelLod=0 | `436320` always returns 0 | always draw the most detailed LOD. `LodDistance=2.0` has no effect while ModelLod >= 0 |
| TextEnums, Graphics=1 | new text names, 1024 menu pictures instead of 240 | §7; no limits |
| CustomTracks=1 | location ARENA usable (§5) | §5 |
| TrackPages=CarPages=1 | §4 | §4 |
| TrackTextures=1 | 4096 render states a track (was 256), 2048 textures a list (was 8..64) | no limits |
| ProfileName=12 | §8 | §8 |
| [FR2Tracks] Grid=1 | §6 | §6 |
| [Classes] | §5 | §5 |
| [Rules] all 0 | **retail rules stay**: §5.4 | §5.4 |
| [Audio] | §10 | §10 |
| [Freecam] Enabled=1 | §11 | §11 |

**Focus loss** (`P:c880`, `499eb0`). In the menus without a race: nothing, except that the attract demo ends. In a race (state 3): the pause menu of
player 1 opens, and it stays open when the focus returns (seen live). In race state 6 (intro, countdown): time scale 0, back to 1 when the focus returns (`499ea0`).

**Announcer volume.** On Wine only, the plugin's own announcer plays at `min(0, table[trunc(255 v)] + 1000)` hundredths of a dB (`P:dbf0`), 10 dB more than
the effects table gives for the same slider value v. So the harness is not a reference for the announcer's level on Windows.

Always on: registry opened read-only when access is refused, `SAVEDATA\AUTOSAVE` created, saves of any size (§5.3),
unknown record car (§5.3), record names of 3 letters (§5.3).
The README's "side bars stay black" clearing (`P:a1d0`) runs only with Backgrounds=pillarbox, so **not** in the shipped game: the sides show whatever
full-screen picture was drawn there.

## 2. Screens wider than 4:3

`a = (4 H) / (3 W)` (single precision). The 2D rules, the menu viewport and the mouse mapping below apply only when `a < 0.999`; on 4:3 or narrower
screens the 640x480 layout is stretched over the screen. The 3D view rule (§2.1) has no such limit (a 5:4 screen gets a narrower hfov).

### 2.1 3D view (`P:bea0`, after `5167a0` computes a view)

For a view (struct: +0x04 type, +0x10..+0x1c left, top, right, bottom in pixels, +0x248 horizontal and +0x24c vertical
angle in radians) with type 0 and a non-empty rectangle:

    vfov = 2 atan(tan(vfov / 2))                       (unchanged, FOV = 1.0)
    hfov = 2 atan(tan(vfov / 2) * width / height)

The near distance (+0x250) stays as `5167a0` computed it, from the 4:3 angle. vfov comes from `5167a0`, which uses the camera's angle F (+0x2b4), its kind
(+0x2a0) and an aspect pair A = +0x2b8 / +0x2bc (4 / 3; 4 / 1.5 for the halves of a split screen):

| kind | vfov | hfov before the plugin |
|---|---|---|
| 0 race cameras | 2 atan(tan(F/2) / A) | F |
| 1 car page | 2 atan(0.75 tan(F/2)) | 2 atan(0.75 A tan(F/2)) |
| 2 | F | 2 atan(A tan(F/2)) |

The plugin's rule uses the view's own rectangle, so with A matching the rectangle nothing changes at 4:3. Split screen at 640x480, live: hfov 1.2217302, vfov
0.5135621 for both halves; at 1280x720: 1.5021536, 0.5135621. It also holds for the menu's car views. At 1280x720 in a
race: hfov 1.5021536, vfov 0.9671379 (read live). That is the 70 degree camera of the data files: `CAMERA_SYSTEM_CAMERA_FOV` is
the **horizontal** angle at 4:3, so `vfov = 2 atan(0.75 tan(fov / 2))` at every screen shape (one player; 0.375 instead of 0.75 in split screen).

The viewport of a 3D area object (`4a4190` calls `516c90` at `4a4238`: x0, y0, x1, y1 in 0..1; used by the objects drawn with `4a6c20`) is narrowed first:
`x' = (x - 0.5) a + 0.5` for x0 and x1. The car page does not go this way: its own call (`4ab6a4`) sets the whole window and is not patched. With vfov
kept, its car still sits in the middle at the same size as in 4:3.

### 2.2 2D (`P:cff0`)

Hooks on the five places that draw a transformed polygon: `421250` sprites and text (kind 0), `41fb61` polygons (1),
`4187af` rectangles (2), `4276c3` movies (3), `4185a7` plain fills (4). The input is a linked list of vertices (+0x10 x,
+0x14 y, +0x18 u, +0x1c v, +0x28 next) in screen pixels. The original vertices are put back after the draw. The first
match decides:

1. Not in 2D mode (`[58f3c0]` = 0): unchanged. Exception: the flying "+1" / "-1" sprites of the gate modes (drawn through
   `421520` from `4f5a60` and `4f645b`) get rule C.
2. Movies: unchanged (stretched), because Backgrounds=stretch. (The game does not cut them to the clip rectangle either.)
3. The polygon's box covers the screen (min x <= 0.005 W, max x >= 0.995 W, and the same for y): unchanged (stretched).
4. In a menu (not inside `515b00` / `52c480`, the race view and HUD passes called from `5257e0`): rule C, and an
   upright quad that reaches past the 4:3 area is first cut to `[0, W]` with u cut in proportion. A quad completely
   outside becomes empty.
5. In the race HUD: a polygon as wide as the screen is unchanged; every other one gets rule C.

Rule C: `x' = (x - W/2) a + W/2`. In 640x480 units X: `x' = W/2 + (X - 320) H / 480`. y, u and v keep their values.

Consequences, all checked on screen at 1280x720: full-screen backgrounds and loading pictures are stretched to 16:9;
all other menu parts sit in the middle 960 px; bars that run off the 4:3 edge (title bars, the selection bar) end at
x = 160 or x = 1120 and do not continue to the screen edge; the HUD keeps its 4:3 arrangement in the middle 960 px (it is
NOT at the screen edges); a full-width HUD or fade bar covers the whole width.

An outside quad collapses to x = W/2; the cut of a partly outside polygon is made only when it is an upright quad (every x is the minimum or the
maximum), others are drawn uncut over the side area.

Lines (`419700`: grids in menus) get rule C on both end points in 2D mode (`P:c0c0`), keep their thickness, and are not subject to rules 3 to 5.
The minimap's outline is another function (`41a300`, up to 48 points a call, `P:cab0`): rule C for x **and the line width times a** (width 6 -> 4.5 at 16:9).

Not touched: 3D effects that draw their own full-screen quads, and all light and sun flares. `446520` draws those straight through Direct3D in the 3D
pass (mode `[58f3c0]` = 2), never through one of the five hooked calls.

The OK-button glyph of the name screen is `27 W / 640` px wide before rule C, so it is round on any size.

### 2.3 Vectors (from the plugin's own code; input in 640x480 units)

| screen | what | x0 | x1 | u0..u1 |
|---|---|---|---|---|
| 1920x1080 | menu quad X 100..300 | 465 | 915 | 0..1 |
| 1920x1080 | menu bar X 260..640 | 825 | 1680 | 0..1 |
| 1920x1080 | menu quad X -100..200 | 240 | 690 | 0.33333..1 |
| 1920x1080 | menu quad full screen | 0 | 1920 | 0..1 |
| 1920x1080 | menu bar X 0..640, Y 50..90 | 240 | 1680 | 0..1 |
| 1920x1080 | HUD quad X 20..150 | 285 | 577.5 | 0..1 |
| 1920x1080 | HUD bar X 0..640, Y 50..90 | 0 | 1920 | 0..1 |
| 1280x720 | menu quad X 100..300 | 310 | 610 | 0..1 |
| 1280x720 | HUD quad X 20..150 | 190 | 385 | 0..1 |
| 2560x1080 | menu quad X 100..300 | 785 | 1235 | 0..1 |
| 2560x1080 | HUD quad X 20..150 | 605 | 897.5 | 0..1 |
| 1024x768 | menu quad X -100..200 | -160 | 320 | 0..1 |

| view size | hfov in, vfov in | hfov out | vfov out |
|---|---|---|---|
| 640x480 | 1.2217305, 0.9671379 | 1.2217304 | 0.9671379 |
| 1280x720, 1920x1080 | same | 1.5021536 | 0.9671379 |
| 2560x1080 | same | 1.7880522 | 0.9671379 |
| 640x240 (half of 640x480) | 1.2217302, 0.5135621 | 1.2217302 | 0.5135621 |
| 1280x360 (half of 1280x720) | same | 1.5021536 | 0.5135621 |

### 2.4 Mouse

After the game reads the mouse (`47a4a0`), its cursor position is replaced by the Windows one, in render pixels:
`x = client_x W / client_w`; if `a < 0.999`: `x = (x - W/2) / a + W/2`, limited to 0..W-1; `y = client_y H / client_h`.
The Windows arrow is never drawn over the client area. Not used while the free camera is on. (`ui-engine.md` §7 covers
what the UI does with the mouse.)

## 3. Frame timing

The bare exe simulates one step per drawn frame. The plugin splits this while a race runs (`[592278]` != 0, time scale
`[8e3544]` = 1.0, `[5917bc]` = 0, and the display ready `[58c87c]` != 0). Paused, in slow motion and in menus the game keeps its
own loop of one step per frame.

**Step.** Each race step measures the real time its own work took (not the time since the last step), at least 0.0001 s,
and passes it to the game's `4f8f90`, which picks a row of a table (row i is 16 bytes at `592c18 + 16 i`: number of
substeps, rate in Hz = 1/step, step, substep):

| row | step s | substep s | n | row | step s | substep s | n |
|---|---|---|---|---|---|---|---|
| 1 | 0.0083 | 0.0083 | 1 | 13 | 0.0166 | 0.0166 | 1 |
| 2 | 0.0086 | 0.0086 | 1 | 14 | 0.0181 | 0.0181 | 1 |
| 3 | 0.0090 | 0.0090 | 1 | 15 | 0.0199 | 0.0199 | 1 |
| 4 | 0.0095 | 0.0095 | 1 | 16 | 0.0210 | 0.0105 | 2 |
| 5 | 0.0099 | 0.0099 | 1 | 17 | 0.0222 | 0.0111 | 2 |
| 6 | 0.0105 | 0.0105 | 1 | 18 | 0.0235 | 0.01175 | 2 |
| 7 | 0.0111 | 0.0111 | 1 | 19 | 0.0249 | 0.01245 | 2 |
| 8 | 0.0117 | 0.0117 | 1 | 20 | 0.0266 | 0.0133 | 2 |
| 9 | 0.0124 | 0.0124 | 1 | 21 | 0.0285 | 0.01425 | 2 |
| 10 | 0.0133 | 0.0133 | 1 | 22 | 0.0307 | 0.01535 | 2 |
| 11 | 0.0142 | 0.0142 | 1 | 23 | 0.0333 | 0.01665 | 2 |
| 12 | 0.0153 | 0.0153 | 1 | 24 | 0.0363 | 0.01815 | 2 |

Rows 25..34, step / n: 0.0399/2, 0.0444/3, 0.0499/3, 0.0600/4, 0.0666/4, 0.0799/4, 0.0999/5, 0.1999/10, 0.5/25, 1.0/50. A step
is run as n equal substeps of physics.

Rows faster than the monitor are skipped: with refresh R Hz (`[5b3488]`), a row of rate r = 1/step is not
allowed if `r > R` and `(r - R) / R > 0.01`. With `target = 1 / measured`, a row is a candidate if `r <= target`, or if
`|r - target| <= 0.05 |r - next row's rate|`, or if it is the last; the candidate nearest to the target wins. On any
machine fast enough, the step is therefore fixed by the monitor:

| refresh Hz | step s | | refresh Hz | step s |
|---|---|---|---|---|
| 59 | 0.0181 (row 14) | | 75 | 0.0133 (row 10) |
| 60 | 0.0166 (row 13) | | 120, 144, 240 | 0.0083 (row 1) |

So the README's "always as at 122 fps" is only true from 120 Hz up; the reference harness (Wine, 60 Hz) steps by 0.0166.
**A rebuild should implement the table and choose the row by refresh rate**, with 0.0083 s as the row to use when the
refresh rate is unknown and 0.0166 for comparisons with the harness. (`[5b3488]` = 0 allows every row, so it gives row 1.) In a replay (`524680` = 3) the row
is at least the recorded one, `[592c14]`; that variable is set to 0 after every step.

**Clock** (`P:b890`). The real time between steps is not the step itself but `wait = trunc(step * 10000)` units of 0.1 ms, and the stored steps are floats just
below their decimal values, so **wait is one unit short**: 82 for row 1 (8.2 ms for 0.0083 s of game time), 165 for row 13, 132 for row 10, 180 for row 14 (all in
`race-flow.md` 5.2). Schedule: `t_next = t_prev + wait`; if now is more than `8 wait` past that, `t_next = now`. So the game clock runs slightly fast, exactly as in
the bare exe: **x 1.0061 at 60 Hz, x 1.0122 from 120 Hz up**. Live, 60 Hz: 20.134 s of game time in 20.000 s, factor 1.0067.

**Drawing between steps** (`P:8590`). Until the next step is due, frames are drawn with everything placed between the
last two steps: `f = clamp((now - t_prev) / wait, 0, 1)`, t_prev = the time the newest step was due; `now` is the frame's vsync time when it is less than 50 ms
old. For each car, driven or AI (up to 32 matrices, captured in `512ad0`), and each of the 6 views' camera matrix
(+0x258): all 16 elements are interpolated linearly, then each of the three axes is normalised. The matrix is not
interpolated (it jumps to the newest) if it moved more than `150 m/s * wait`, or if the sum of the three axis dot
products between the two steps is below 2.5. Only positions of cars and cameras are interpolated: particles, skid
marks, wheel spin, HUD values and the free camera change once per step. The matrices are written into the cars (+0x14) and taken back behind the HUD, so what the HUD
reads there is interpolated too: the dots of the map and the turn-round sign (`probes/menu_walk.py`, races at 60 and 144 Hz). Only views that are on at the start of the tick are kept (P:cd10): one that F1 has
switched off in this pass keeps the place of the tick before, and its first picture later goes on from there. Input is read once per step.
These pictures come **at the start of a pass** (hook at 0x49a559, P:91d0 -> P:bad0), before the input is read: input, mixer, gameflow and the tick follow without another
picture, so a key acts in the tick right after it was read, and what the HUD says while it is drawn (countdown, announcer) is heard in the same pass (`probes/sound_calls.py`).
Whether the plugin has a pass is decided there: a race that is stopped by the input of a pass still ends that pass by P:b890, and one that goes on from the pause menu makes its first tick in the exe's own loop.
A tick at 60 Hz comes every 16.5 ms and a picture every 16.67 ms: about every hundredth tick has no picture before the next one.
Code that adds up time while drawing (HUD counters, caret, fades) also runs at the right speed: during a drawn frame `[8e3550]` and `[5879f4]` hold the time of the
steps made since the last drawn frame, so **0 on every frame that shows no new step**, and `[8e354c]` = 1 / that (3.4e38 for 0). The snapshot, taken at a
low frame rate, shows 0.0664 = 4 x 0.0166.

**Pacing.** With VSync=1 one frame per refresh. Menus and the pause screen follow the same limit, at most 122 fps.

## 4. Pages on the car and track screens

`CAR.UI` shows 16 cars (2 rows of 8, slots at `8da168`), `TRACK.UI` 6 tracks (slots at `8da910`). Lists keep the
database order, and a page is `index / 16` or `index / 6` of that list. Without the plugin the lists stop at the first page.

**Cars** (`P:1210`, `P:1520`)
- A class (highlighted on the class page's preview grid, or opened) shows the page that holds the profile's current car,
  otherwise page 1.
- More than one page: UP on the top row goes to the previous page, DOWN on the bottom row, or in the top row with no car
  below, to the next. PageUp or `[` = previous, PageDown or `]` = next (once per press), mouse wheel up = previous, down =
  next. Pages wrap around (wheel tested live by writing `[590804]`, its only input; > 0 is up). These work while a car button has the focus, not during the exit animation (`[5918cc]` != 0).
- Focus after a change, column c = old index & 7: next page, top row column c; previous page, bottom row column c, else top row
  column c. If that place is empty, the last car of the page. The change plays the same sound as moving the focus
  (`51ce00` with the same id).
- `FR3_PAGE_COUNTER` shows `PAGE %d/%d` (page from 1, count) and `FR3_PAGE_HELPER_TEXT` shows `PGUP/PGDN PAGE`. With a
  single page both are empty and UP/DOWN wrap between the two rows as in the bare exe.
- Checked live with CLASSIC (27 cars): page 1 has 16, page 2 has 11; UP from the first car of page 1 lands on page 2,
  row 2, column 1.

**Tracks** (`P:9250`, `P:d920`)
- A location (highlighted on the location page's preview, or opened) shows the page of the last chosen track (`[591fe0]`),
  otherwise page 1. Seen live: after leaving the last page of TOTAL IMMERSION RACING the preview shows that page's single track.
- LEFT on the first slot: previous page, focus on its last track. RIGHT on the last slot, or on the last track of a
  page that is not full: next page, focus on its first track. Pages wrap. With one page LEFT/RIGHT wrap inside it.
- There is no page text on this screen.
- Checked live: ENGLAND has 11 tracks, page 2 shows 5; ARENA has 19, page 4 shows 1 ("SPRINGFIELD SHORT - DAY").

## 5. Classes, locations, records

### 5.1 Classes

| id | CARDATA name | label key -> text | locations mask | rules as | announcer sample |
|---|---|---|---|---|---|
| 1 | CLASSIC | TXT_CAR_THEME_ROAD_1 CLASSIC | 0x3C | - | 0x89 COLL13.wav |
| 2 | MODERN | TXT_CAR_THEME_ROAD_2 MODERN | 0x3C | - | 0x8F COLL14.wav |
| 3 | OFFROAD | TXT_CAR_THEME_OFF_ROAD OFF-ROAD | 0x7E | - | 0x90 COLL16.wav |
| 4 | PERFORMANCE | TXT_CAR_THEME_PERFORMANCE | 0x3C | - | 0x92 COLL15.wav |
| 5 | VINTAGE | TXT_CAR_THEME_VINTAGE | 0x3C | - | 0x98 COLL17.wav |
| 6 | HIGH_PERFORMANCE | TXT_CAR_THEME_HIGH_PERFORMANCE | 0x3C | 4 PERFORMANCE | 55 GEN12.wav |
| 7 | RALLY | TXT_CAR_THEME_RALLY | 0x7E | 3 OFFROAD | 56 GEN12.wav |

"Rules as" means: difficulty multipliers (`4d1700`), a track's AI difficulty column (`4d1910`) and the time targets in
`DATA\ASCII\TIME` (`523f80`) are read with class 4 for 6 and 3 for 7. The first location offered for a class is its rule class's too: 6 PACIFIC for 3 and 7, 3 ENGLAND for the others. Everything else sees the class itself: car lists, opponents,
records. Both names are also valid in `:TIME_CAR_GROUP_TYPE`.

The class page has one button per class with cars, in the order the classes first appear in `CARDATA.DAT`: VINTAGE,
CLASSIC, MODERN, PERFORMANCE, HIGH PERFORMANCE, OFF-ROAD, RALLY (seen live).

### 5.2 Locations

Ids: 1 ALASKA, 2 ARENA, 3 ENGLAND, 4 JAPAN, 5 OVAL, 6 PACIFIC. A class may race on location L if bit L of its mask is set
(`490b50`). The plugin sets ARENA's bit for classes 1, 2, 4 and 5 (0x38 -> 0x3C; OFFROAD had it). So ALASKA and PACIFIC are
for OFF-ROAD and RALLY only.

The location page has one button per location with tracks, in `TRACKS.DAT` order: ENGLAND "FORD RACING 2", PACIFIC
"(temp) other offroad", JAPAN "FORD RACING 3", OVAL "FORD STREET RACING (PC & PSP)", ALASKA "FORD RACING: OFF ROAD", ARENA
"TOTAL IMMERSION RACING". The last text is the ini's `CustomTracksName` and replaces `TXT_TRACKS_THEME_ARENA` ("ARENA")
from the language file, in every language. A location not allowed for the class is **not** skipped: it takes the focus, shows a message over the
thumbnails and refuses Enter (`ui-race-setup.md` 5.2, seen live).

Announcer on choosing a location (`51d750`): ALASKA 0x79 TRA01, ARENA 0x7D TRA17 (the plugin points it at OVAL's line;
the bare exe reports an error and says nothing), ENGLAND 0x7B TRA16, JAPAN 0x7A TRA09, OVAL 0x7D TRA17, PACIFIC 0x7C TRA05.

### 5.3 Track records

- Each class has its own table: 8 class slots x 5 places x 20 bytes = 800 bytes a track (bare exe: 6 slots, 600 bytes).
  A place is at `class * 0x64 + place * 0x14`: +0, +1, +2 three
  bytes set to 1 when used, +4 time (sorted ascending), +8 car, +0xc name, 4 UTF-16 units.
- The name is cut to 3 characters and terminated (`P:cfa0`). A long profile name appears in full in the records tables of
  TRACK.UI and DHSC and in the race's results table when its first 3 letters (ignoring case) are the record's (`P:d670`); other names show their 3 letters.
- A record whose car does not exist shows `UNKNOWN CAR`.
- TRACK.UI's records panel goes through classes 1..7 in id order by itself, one every 4 s, wrapping (`4c5a10`, limit patched from 5 to 7 at `4c5a2d`); no key changes it:
  CLASSIC, MODERN, OFF-ROAD, PERFORMANCE, VINTAGE, HIGH PERFORMANCE, RALLY. The leaderboard screen (DHSC) has the same classes in its class selector.
- When the track page opens the panel starts at CLASSIC, on ALASKA and PACIFIC at OFF-ROAD (`P:42d0` in `4c57a0`); there it now cycles too (the bare exe
  kept it on OFF-ROAD and disabled DHSC's button). Moving to another track sets it back to CLASSIC, except on ALASKA and PACIFIC, where the class stays
  (`4c5a70`). A class with no records shows an empty table (seen live: PERFORMANCE, VINTAGE, HIGH PERFORMANCE on MOUNTAIN PASS).
- Save files have no size limit. Two chunks with the same id load in order instead of stopping the game.

### 5.4 Rules that stay retail

With `[Rules]` all 0: VINTAGE cannot be chosen in modes 4, 5, 6, 8, 9, 10, 11 (`4abeb0`; its button takes the focus, shows text 0x514 and refuses Enter, `ui-race-setup.md` 3.2); DUEL
keeps its own car filter (`4abe80`); in modes 9 and 10 (Driving Skills, Seconds Out) ALASKA and PACIFIC show text 0x514 (TXT_VINTAGE_RESTRICT, "NOT AVAILABLE FOR USE WITH CURRENTLY SELECTED RACE TYPE") in place of
their tracks and cannot be entered (`4c4bd4`; it replaces the "off road only" text). RALLY and HIGH_PERFORMANCE are not restricted by mode.

### 5.5 Opponents

`526350` picks AI cars (EBX = the ROPT opponents option). Value 2 (MATCH): every opponent drives the player's own car model, only the livery differs. Value 1 (MIX, the default): drawn from the candidates, which are **all**
cars, locked or not, whose class id equals that of the first participant's car (class 6 and 7 are their own classes; up to 1024 cars, the bare exe crashed above 20). The plugin
only makes the lists longer; it adds no class rule here. For each opponent: take the lowest use
count among the candidates (the player's own cars start at 1 each), then draw random candidates until one has that count (every rejected draw also advances the seed); add 1. The
random number is `seed = seed * 0x41C64E6D + 0x3039; r = (seed >> 16) & 0x7FFF; index = r % count`, seed at `[592620]`. So no car
repeats before every other car of the class was used, and the player's own car can only come after that. RELAY (mode 8) builds its teams in the same function.

## 6. Start grid of Ford Racing 2 tracks

`5268f0`: slot k (0 = pole) starts at `-(20 k + 10)` m along the track from the line; for a track whose folder
`3DDATA\TRACKS\<track>` has a file `FR2PORT.TXT`: `-(15 k + 20)` m. The result goes through `529d10` (metres to track
position) and is wrapped into 0..1.

| slot | 0 | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|---|
| FR3 track, m behind the line | 10 | 30 | 50 | 70 | 90 | 110 |
| FR2 port, m behind the line | 20 | 35 | 50 | 65 | 80 | 95 |

FR2 ports in `game/`: BAYAF BAYB BAYC DESA DESB DESC FLORA FLORB FLORC FUKUOKA JUNGA JUNGB JUNGC OVAL2 OVAL3 SPRING SPRING2.
Modes with their own start (`race_assign_super_starts`) are not changed here.

## 7. Display names

Text is found by name (`TXT_...`, exact case). Any name used in the data files is valid, also names the exe does not know.
Sources, first match wins:

1. `CustomTracksName` for `TXT_TRACKS_THEME_ARENA`;
2. `LANGUAGE\ADDON_xx.DAT` for language `TLATE_xx.DAT` (not shipped);
3. `LANGUAGE\TLATE_xx.DAT`;
4. `LANGUAGE\ADDON.DAT` (shipped, 218 lines, English in every language);
5. `TXT_ADDON_MISSING_CAR` -> `UNKNOWN CAR`; any other name -> the name itself is shown.

**Text ids** (`P:c300`): the exe's 1649 names have 0..1648; new names get the next number when they are first met: 1649 TXT_ADDON_MISSING_CAR, 1650 and 1651 the two class names, then the unknown names of the language file in its order, `ADDON_xx.DAT`,
`ADDON.DAT`, the databases **in the order TRACKS, RULES, CARDATA, COMP** (`51dbe0`; English has a text for every name, the other languages do not, so only they show the order). 2281 in English (all names and texts read from memory and
rebuilt from the files: `career-profile_golden.py`), 2114 in each of US, FR, GR, IT, SP (live, all ids and texts: `career-profile_languages.py`, which also has files with odd lines). In another language the numbers above 1651 are others.
A name whose add-on line has no text shows nothing, not its name.
The language number (`8ecf24`) comes from the registry at start (`40c1f0`: `HKLM\Software\Empire Interactive\Ford Racing 3`, `Language`, a Windows language number: 7 -> 3 GR, 10 -> 5 SP, 12 -> 2 FR, 16 -> 4 IT, all others and no entry -> 0 EN; US = 1 is never chosen).
In the language file (`4f94a0`, `42ea60`) names and texts alternate: a name without a text takes the next line as its text.

Add-on files are UTF-16LE with a BOM. A line is `NAME text`: leading blanks skipped, `//` lines ignored, the name ends at a
space or tab, blanks around the text are cut, a repeated name takes its last line.

Vectors: `TXT_CARS_RANGER` -> `2008 RANGER FX4` (TLATE_EN wins over ADDON's `2008 FORD RANGER FX4`); `TXT_CARS_FOCUS_RS` ->
`2002 FOCUS RS` (not `FOCUS RS`); `TXT_TRACKS_THEME_ARENA` -> `TOTAL IMMERSION RACING`. Shown as their own name in English:
TXT_TRACK_OVAL_A, TXT_TRACK_OVAL_B, TXT_MENU_BUTTON_XBOX_LIVE, TXT_CAR_THEME_STOCK,
TXT_OPTIONS_DISPLAY_REAR_VIEW_MIRROR, TXT_OPTIONS_DISPLAY_MIRROR.

## 8. Typed profile names

`UI\KEYBD.UI` has `PROFILE_NAME_TEXTBOX`, so the three initial wheels are replaced by a text box. OK has the focus and
keeps it (its up and down links are removed).

- Accepted: letters, digits, space, `-`, `.`, `_`; both cases kept; at most 12. Other printable keys and further letters do
  nothing. Backspace deletes the last letter. Enter (or pad A) presses OK.
- OK: blanks at both ends are cut; an empty name uses the initials instead.
- The box shows the text with a `_` cursor behind it, which blinks: `_` and a space change every time 0.5 s have passed (`4a7980`, the box is kept highlighted). Seen live: `Tester -4abc`, then `def` ignored, Backspace gives
  `Tester -4ab`; the menus then use the full name.

## 9. Game pads (XInput)

Pads are listed as "XInput Controller 1".."4". Buttons 0..9 = A B X Y LB RB Back Start L3 R3, 10/11 = LT/RT above half. Default
layout: RT accelerate, LT brake (separate axes, both at once), left stick steer, A handbrake, B boost, X look back, Y
change view, LB/RB gear down/up, Start pause.

- Sticks: `s = v / 32767` (limited to -1..1), length m; m <= 0.05: 0, otherwise direction kept and length `min(1, (m - 0.05) / 0.95)`. (0.05 is 0x3d4ccccc: the ini is read with the
  game's truncating number mode; the plugin computes with SSE, to nearest. `input_vectors.py`.)
- The game's own steering dead zone `[5916a4]` becomes 0.02 (was 0.1).
- Triggers: `clamp((t - 0.05) / 0.95, 0, 1)` straight to the pedal in a race. D-pad as a POV; the left stick beyond 0.5
  acts as D-pad outside races (only when no D-pad button is down; the larger axis wins). A held direction, D-pad or stick, in menus and races alike, is reported for 470 ms, then 70 ms off, 70 ms
  on, and so on (`P:3e40`): first repeat after 540 ms, then every 140 ms.
- As long as the current profile has not chosen an XInput pad with the type JOYSTICK for player 1 (`P:3de0`; the type STEERING WHEEL does not count), pad 1 acts as keys, in menus and in races: A = Enter, B or Start = Esc, D-pad or stick beyond 0.5 = arrows, and as a pad it is at rest, for player 2 too.
- Rumble: both motors at `min(1, strength)` of the game's force effect.

## 10. Sound

- 64 voices at once instead of 16 (`472d34`).
- Starting a sound always plays it from its beginning, also after it ended by itself.
- PitchFloor: when a sound is started and its frequency is below 1000 Hz, it plays at its own rate.
- Music, announcer and effects use the same device.
- The announcer goes through DirectSound only on Wine; on Windows it is DirectMusic. No audible difference is intended.
- **Tunnel reverb.** Zones: `DATA\ASCII\SOUND\<TRACK_GROUP_TYPE>\<track>\REVERB.DAT`, lines `:SOUND_EFFECT x, y, z, radius` (46
  tracks have the file, 10 of these hold no line, so **36 tracks have zones**). `4dc100` tests every step whether the player's listener is in at least one sphere (d <= radius); entering
  switches the effect on, leaving off, for all sounds of that listener with effect flag 4 (engine, tyres, collisions; `audio-effects.md` 8), not ambience. Effect: DirectX WavesReverb with input gain -1 dB, reverb
  mix -8 dB, reverb time 1500 ms, high-frequency ratio 0.3. The dry signal goes down by 1.75 dB (`audio-effects.md` 8). When the effect
  changes the sound is stopped and started again (a looping one keeps looping).

## 11. Free camera (races only; keys read once per step, on the press)

| key | action |
|---|---|
| F10 | camera on / off. On: starts at the game camera's place and direction, roll 0. Off: game camera |
| F11 | back to the game camera's place and direction, roll 0, on the next drawn frame (stays on; the field of view is kept) |
| F9 | hide / show the HUD |
| F7 | freeze / continue the race (`4f8d90` / `4f8da0`); freezing also turns the camera on |
| W S A D | forward, back, left, right; W and S follow the look direction, height included |
| Q / E | up / down (world) |
| Ctrl; Shift / Alt | meant for down; 95 m/s / 7 m/s instead of 28 m/s. **They do nothing**, see below |
| mouse | yaw and pitch, 0.002 rad per pixel; pitch limited to +-88 degrees; cursor hidden, held in the middle |
| Z / C / X | roll left / right at 90 degrees a second / roll 0 |
| PageUp / PageDown | horizontal angle +10 / -10 degrees, 10..150, starts at 90; vertical `2 atan(tan(h/2) H/W)` |

Exact form: `fr3-sim/src/camera/free.rs`, compared bit for bit with the plugin's own code over 540 passes (`sim-camera_addons.py`; `between.rs`, the rule of section 3, over 400 pairs of matrices).
The plugin comes at the start of the exe's input function (the instruction at 0x477ec0 -> P:9190 -> P:c880: free camera, then the focus), before the exe asks DirectInput. So it sees the list of keys 0x8b3000 as the pass before has left it:
a key acts one pass later than in the game, and left Ctrl, Shift and Alt, which `MapVirtualKey` gives for the three names (0x1d, 0x2a, 0x38), are always up, because the exe clears those three bytes after each look (0x47824c). Seen in the running plugin with
the keys going in through GetDeviceState (`lockstep.py exit_replay`, `keys`): the matrix of the camera is that of 28 m/s with Shift held, and stands still with Ctrl.
A press is a key that was up when it was asked for last, and all keys but F10, F9 and F7 are asked for only while the camera films: PageUp held while it is switched on widens the angle at once. The camera takes its place at the first picture
after it was switched on or reset; keys and mouse of that pass are ignored. It keeps the handedness of the game's camera axes (an axis that points the other way changes its sign for good). 0.002 is 0.0019999999 (0x3b03126e).
Only the first view (player 1) is replaced; the picture that cars reflect is a view of its own (type 2) and is still seen from the game's camera (live). The near plane stays that of the game's camera; the distance factor k (`render-world.md` 3) follows the free camera's angle (live: 1.4281 at 90 degrees, 1.1984 at 80; for ground and scenery 1 above 70 degrees).
Time step: the performance counter now minus that of the last call (`100c9640`, P:1f37), limited to 0.1 s; so not the length of the tick, but at 60 Hz mostly 1/60 s, between two pictures of the display. While on, the far plane is 30000 m instead of 4000 (`515f1c`) and the 18 scenery radii at
`8f6e70` are multiplied by 4 (at most 255). With the camera at 100 degrees and 1280x720 the live view had hfov
1.7453300, vfov 1.1811129. The race ending switches it off.

## 12. Small facts found on the way

- The key B in the menus shows or hides a translucent magenta frame over the outer 5% / 7.5% of the screen (a leftover safe-area guide of
  the exe). It also toggles in races and while typing a name.
- The purple frame and full-screen fades follow §2.2 rule 3 / 5 (full width).

## 13. Not determined

- WavesReverb: settled, `audio-effects.md` 8 (Microsoft's own code run in the emulator).
- The rows for monitors other than 60 Hz come from the original function in the emulator, not from a live run.
- Pads and rumble are from the code; no pad was available.
- Announcer samples 55 and 56 are two of the ids 3..58, one per car, which all play the same file GEN12.wav (`music-speech-movies.md`); not listened to.
