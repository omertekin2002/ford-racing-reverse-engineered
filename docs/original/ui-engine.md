# UI engine of fr3.exe (label ui-engine)

Scope: the object system behind every menu, loading and message screen (`modules5\ui\*`), the game layer over it
(`fr3\source\ui\ui_3d, ui_funcs, ui_inter, ui_outpt, ui_sbar`), and the `.UI` script tags. Individual screens
(what each handler stores) belong to the screen specs. All addresses are virtual addresses in `game/fr3.exe`.

Evidence: disassembly at the given addresses; vtable contents read from `artifacts/reference/snap_race0`; numbers in
§13 computed by the original code (`scripts/reference/probes/ui-engine_vectors.py`); live runs at 640x480 with
`ui-engine_tree.py` (dumps the live object tree) sampled at ~100 Hz. Anything not proven is marked UNVERIFIED.

Probe scripts: `ui-engine_attrs.py` (attribute id → setter per type), `ui-engine_callbacks.py` (§11),
`ui-engine_tree.py` (live tree), `ui-engine_vectors.py` (test vectors), `ui-engine_draw.py` (rectangles, quads, clips, text pens),
`ui-engine_port.py` and `ui-engine_live.py` (test data of the Rust engine, §14).

**Arithmetic.** The game runs the x87 at 53-bit precision, **round toward zero** (control word 0x1e7f, race-flow.md). Every store to
f32 and every float→integer conversion here (`FISTP`, also the "round" helper `40a070`) therefore **truncates**. Seen live: a
JUSTIFY_OFFSET that puts a text at x 353.00 ... 353.99 draws the same pixels, 354.00 moves it by one; a fill at (324.84, 183.52)
covers pixels from (324, 183).

## 1. Overview

- A **screen** is a tree of objects made from one `.UI` file. Screens live in a stack; all visible screens of the
  stack are drawn bottom to top each frame.
- Scripts hold data only. **There are no function names in `.UI` files**: the exe attaches C callbacks by looking an
  object up by id (`FUN_0047d780/0047d790`, **exact, case-sensitive** UTF-16 compare `5344b0`; the object, everything below it, then its *later
  siblings*, depth first) and storing a pointer (§11). Only tag names and the words of TYPE are compared without case.
- Every animated property has one of four independent, **linear** clocks per object (§5). There is no easing anywhere.
- Coordinates in scripts are fractions of the **parent's** current width/height, added to the parent's current
  position; resolved results are in screen pixels.

## 2. Object layout

Object handle, 0x20 bytes, pooled (`FUN_0047d150` allocates N of them, free list `0x590840`, used list `0x590844`):

| off | meaning |
|---|---|
| +0 | type: 0 UNKNOWN, 1 AREA, 2 BASIC, 3 BUTTON, 4 GRAPHIC, 5 TEXT, 6 SCREEN, 7 LIST_BOX |
| +4 | data pointer |
| +8/+c | pool next / previous |
| +14/+18 | screen stack: screen below / screen above |
| +1c | u16 stack number |

Behaviour is dispatched through tables indexed by type: `table[slot + type*4]`, slots 0x20 bytes apart in
`0x8c86f0..0x8cb950`, filled by `FUN_00480f30`. AREA, BUTTON, SCREEN and LIST_BOX share the "basic" property code;
GRAPHIC and TEXT have their own layouts after +0x11c. BASIC has no colour, texture or text (its setters are stubs).

### 2.1 Common data (all types)

Positions come in three state groups: **normal** +0, **highlighted** +0x30, **pressed** +0x60 (layout repeats).

| off | meaning |
|---|---|
| +0,+4 | current x, y in pixels (recomputed each frame by `FUN_00484d70`) |
| +8,+c | current width, height in pixels |
| +10,+14 | x end, x start (fractions when flag bit 2 set) |
| +18,+1c | y end, y start |
| +20,+24 | size end w, h |
| +28,+2c | size start w, h |
| +30.. | highlighted group: cur x,y,w,h +30,+34,+38,+3c; x end/start +40/+44; y +48/+4c; size end +50,+54; start +58,+5c |
| +60.. | pressed group: same at +60.. (+70,+74,+78,+7c,+80,+84,+88,+8c) |
| +90 | user pointer (attr 7) |
| +94,+98,+9c,+a0 | parent, first child, next sibling, previous sibling |
| +a4 | flags, below |
| +a8..+ab | channel active bytes: 0 value, 1 colour, 2 position, 3 size |
| +ac..+af | channel animation type bytes (§5) |
| +b0 | ITEM_NUMBER (i32, default −1; default 0 for GRAPHIC) |
| +b4 | user data (e.g. the 3D view of §12) |
| +b8 | OBJECT_ID, UTF-16 |
| +bc..+c8 | channel t values (0..1), f32 |
| +cc..+d8 | channel elapsed seconds |
| +dc..+e8 | channel OFFSET_TIME |
| +ec..+f8 | channel TIME_LENGTH |
| +fc | activate callback |
| +100 | draw callback |
| +104 | event callback |
| +108,+10c,+110,+114 | end-of-animation callbacks: value, colour, position, size |

Flags +a4:

| bit | meaning (getter) |
|---|---|
| 0 | disabled: focus movement skips it (`486340`) |
| 1 | highlighted, i.e. has focus (`4863b0`) |
| 2 | coordinates are fractions of the parent (`486380`); set by every fractional setter |
| 3-4 | state: 0 normal, 1 pressed, 2 highlighted (`486130`) |
| 5 | DRAWABLE (`486180`) |
| 6 | CLEAR: 1 = no background fill (`486310`) |
| 7 | attr 0x43 (`4861c0`): set on the rows of a LIST_BOX |
| 8-11 | event callback mode (`487240`), default 3 |
| 12-15 | activate callback mode (`487200`), default 1, SCREEN 4 |
| 16-19 | sound event id (`487280`), default 0 |

### 2.2 AREA / BUTTON / SCREEN / LIST_BOX data

| off | meaning |
|---|---|
| +11c,+120 | value end, start (attr 9, 0xb); animated by channel 0 |
| +124,+128 | texture offset x, y, in fractions of the object's size (attr 0x2b) |
| +12c,+130 | JUSTIFY_OFFSET x, y |
| +134 | tab stop as a fraction of width, default 0.1 |
| +138 | text rotation in radians, default 0 |
| +13c | bits: 0 auto-size flag b0; 1 AUTOSIZE; 2 STRETCH_GRAPHIC; 3 flip x; 4 flip y; 5-7 fill type (0 plain rectangle, 1 texture); 8-10 font style; 11-14 TEXT_JUSTIFY; 15 WORD_WRAP |
| +140,+141,+142 | pressed font, HIGHLIGHTED_FONT, FONT (i8) |
| +144/+148 | font scale end/start; +14c/+150 highlighted; +154/+158 pressed; all default 1 |
| +15c | text pointer (UTF-16, set from code); +160 text id (from TEXT) |
| +164,+168,+16c | texture pointer: normal, pressed, highlighted (set from code) |
| +170 | texture index (TEXTURE_ENUM), used when the pointers are null |
| +174/+178 | COLOUR end / start |
| +17c/+180 | HIGHLIGHTED_COLOUR end / start |
| +184/+188 | pressed colour end / start |
| +18c/+190 | FONT_COLOUR end / start |
| +194/+198 | HIGHLIGHTED_FONT_COLOUR end / start |
| +19c/+1a0 | pressed font colour end / start |
| +1a4,+1a8,+1ac,+1b0 | BUTTON only: focus links left, right, up, down |
| +1b4 | BUTTON only: attr 0x55 (unused by scripts) |

Colours are stored as bytes B,G,R,A (a D3DCOLOR). `FUN_00482e50` and friends receive R,G,B,A.

### 2.3 GRAPHIC and TEXT data

GRAPHIC: +11c,+120 texture offset; +124 bits: 0 AUTOSIZE, 1 STRETCH_GRAPHIC, 2 flip x, 3 flip y, 4-6 fill type;
+128 texture, +12c pressed texture, +130 highlighted texture, +134 texture index; +138/+13c COLOUR end/start,
+140/+144 HIGHLIGHTED_COLOUR, +148/+14c pressed colour. No text.

TEXT: +11c,+120 JUSTIFY_OFFSET; +124 tab stop; +128 rotation; +12c bits 0-2 font style, 3-6 TEXT_JUSTIFY, 7 WORD_WRAP,
bytes +130/+131/+132 = pressed/highlighted/normal font (i8, read as `(i32 at +12d/+12e/+12f)>>24`); +134/+138 font
scale, +13c/+140 highlighted, +144/+148 pressed; +14c text, +150 text id; +154/+158 FONT_COLOUR, +15c/+160
HIGHLIGHTED_FONT_COLOUR, +164/+168 pressed. No fill and no texture.

### 2.4 Defaults

`FUN_0047c960` builds one template object per type (`0x8b84f0` TEXT, `f4` AREA, `f8` GRAPHIC, `fc` BUTTON, `8500`
SCREEN, `8504` LIST_BOX); `FUN_0047d3c0` copies it into every new object and then clears links, callbacks +fc, +100,
+104, +10c, +110, +114 and the active bytes of channels 1-3. Read from the snapshot:

| property | default |
|---|---|
| position | 0,0 |
| SIZE | 1,1 (fraction of parent) |
| flags +a4 | 0x1324 (0x4324 for SCREEN): relative, drawable, **CLEAR 0**, enabled |
| STRETCH_GRAPHIC | **1** |
| AUTOSIZE, WORD_WRAP, TEXT_JUSTIFY, FONT | 0 |
| ANIMATION_TYPE | 0 on all channels |
| TIME_LENGTH | value channel 0; colour, position, size channels **1.0** |
| OFFSET_TIME | 0 |
| AREA, BUTTON, LIST_BOX: COLOUR, HIGHLIGHTED_COLOUR, all three font colours | 255 255 255 255; the pressed fill colour is 0 0 0 0 (never drawn) |
| GRAPHIC | COLOUR 255 255 255 255; HIGHLIGHTED_COLOUR and pressed 0 0 0 0 (never drawn as a tint; a highlighted, untextured GRAPHIC would fill with it) |
| TEXT: all font colours | 255 255 255 255 |
| SCREEN | COLOUR 255 255 255 255; every other colour, the font scales and the tab stop 0 (a SCREEN cannot show text as created) |
| tab stop, font scales (not SCREEN) | 0.1, 1 |

## 3. Script files

### 3.1 Loading

`FUN_0047dac0(path, parent)` parses a file and returns the first object made with `:TYPE`. `FUN_0047d810(id)` returns
the loaded SCREEN with that OBJECT_ID (each screen's id is its path or a short name), or loads the file of that name.
Boot order (`FUN_004a5230` → `FUN_004a4e90`): `ui\common.ui` (texture registrations), PC button icons
(`PCENTER`, `PCESCAPE`, `PCKEYC`), matrix icons, `ui\graphics.ui`, `ui\netbkg.ui`; `UI\COMOBJ\COMOBJ.UI` is the
template screen (`FUN_0047d9c0`, pointer `0x8b8510`); its SELECT_BAR gets its blinking ring and Enter icon (`4a7220`) and SELECT_BAR_2 its icon (`4a72b0`)
**before** the other scripts are read (`4c32f4`..), so INHERIT copies carry them. Parsed screens stay in memory: **a screen keeps its objects'
state between visits**; code re-initialises what it needs on show.

### 3.2 Tags

Tokens are read by the shared ASCII scanner (`FUN_0042e530` finds the tag in the table at `0x590868`; `42e610` int,
`42e680` float, `42e760` string). Every float goes through `FUN_0047e580`: rounded to the nearest multiple of 1/4096
(half away from zero for positives, §13.1). "cur" is the current object; after `E}` the current object is the parent
again, so tags that follow modify it.

| # | tag | arguments | effect on cur |
|---|---|---|---|
| 1 | ANIMATION_TYPE | n | all four channels' type bytes (`481610`) |
| 2 | AUTOSIZE | n | flag; size becomes the texture's when the screen is shown (§4.4) |
| 3 | CLEAR | n | flag a4 bit 6 |
| 4 | COLOUR | r g b a | **both** end and start colour (`482e50`) |
| 5 | COLOUR_END | r g b a | end colour, and activates channel 1 |
| 6 | COLOUR_START | r g b a | start colour, and activates channel 1 |
| 7 | CONNECTION | src up down left right | five ids looked up in the last SCREEN made; src's links; `NONE`/unknown → null; unknown src → error text only |
| 8 | CREATE_TEXTURE_GRAPHIC | name a b | registers texture `name.PSD` (`47e7a0`), from its folder's collection; ignored numbers |
| 9 | CREATE_TEXTURE_GRAPHIC_COLLECTION | path a b | opens a collection (`47e6f0`), at most 20 |
| 10 | DRAWABLE | n | flag a4 bit 5 |
| 11 | `E}*****<<<` | | pop: cur = parent |
| 12 | FLIP_GRAPHIC | x y | flip flags |
| 13 | FONT | n | normal font |
| 14 | FONT_COLOUR | r g b a | **both** end and start |
| 15 | FONT_COLOUR_START | r g b a | start only |
| 16 | HIGHLIGHTED_COLOUR | r g b a | both end and start of the highlighted colour |
| 17 | HIGHLIGHTED_FONT | n | highlighted font |
| 18 | HIGHLIGHTED_FONT_COLOUR | r g b a | both |
| 19 | HIGHLIGHTED_FONT_COLOUR_START | r g b a | start only |
| 20-23 | HIGHLIGHTED_POSITION, _POSITION_START, _SIZE, _SIZE_START | none read | no effect |
| 24 | INHERIT | id | cur = deep copy (`47d960`, children included) of the object with that id in COMOBJ.UI, else in the last SCREEN made; then it is attached to the open block's parent. Not found: error text, cur unchanged |
| 25 | ITEM_NUMBER | n | +b0 |
| 26 | JUSTIFY_OFFSET | x y | §9 |
| 27 | OBJECT_ID | id | +b8 |
| 28 | OFFSET_TIME | s | all four channels |
| 29 | POSITION_END | x y | fractional end of **all three** state groups; sets the relative flag; does not activate the channel |
| 30 | POSITION_START | x y | fractional start, same |
| 31 | READ_SCRIPT_FILE | path | parses another file under the open block's parent |
| 32 | SIZE | w h | end **and** start size of all groups |
| 33 | SIZE_END | w h | end size, activates channel 3 |
| 34 | SIZE_START | w h | start size, activates channel 3 |
| 35 | STRETCH_GRAPHIC | n | flag |
| 36 | `S{*****>>>` | | push cur as the parent of what follows (up to 20 deep) |
| 37 | TEXT | name | `0` → none; else index of the name in the translation enum table (`0x590848`), which holds the plugin's names too (START.UI's title is 0x680); unknown → −1. XBSET.UI names a text that does not exist and crashes in the lookup; the exe never opens it |
| 38 | TEXT_JUSTIFY | n | §9 |
| 39 | TEXTURE_ENUM | name | index of the registered texture, exact spelling; `NONE` → unchanged; unknown → error text |
| 40 | TIME_LENGTH | s | all four channels (`4816d0`) |
| 41 | TYPE | name | cur = new object, attached to the open block's parent |
| 42 | WORD_WRAP | x | float truncated toward zero, bit 0 kept |

Because COLOUR, FONT_COLOUR and SIZE write start and end, **order matters**: `:COLOUR_START … :COLOUR …` loses the
start colour (LEFTARROW and RIGHTARROW in COMOBJ.UI are written that way, so they do not fade), while
`:COLOUR … :COLOUR_START …` keeps it. Setting a texture index or pointer also sets the fill type to 1 (texture), a
null one sets it to 0.

## 4. Screens

### 4.1 Stack

`0x8cb974` bottom, `0x8cb970` top. `FUN_0048b280(screen)` shows a screen (pushes it, or pops down to it when it is
already in the stack); `FUN_0048b4a0(quiet)` pops the top one. Pushing sets DRAWABLE 0 on the old top and 1 on the
new one; popping the reverse. Showing a screen that is already in the stack pops the ones above it with quiet = 1, calls the hook of
each popped one and finally AUTOSIZE and the hook of the target, all **without looking at the hook mode**. The normal menus keep one screen: `FUN_004a5f70(module, output)` first pops the old
screen, then pushes `FUN_004a5d50(module)`.

### 4.2 Module numbers (`FUN_004a5d50`; names at `0x59192c`, all prefixed `UI_MODULE_`)

1 CAR_SELECT, 5 COMPETITION_CAR_SELECT, 29 NET_CAR_SELECT → `4a9e60` CAR.UI
2 CHALLENGE_SELECT → `4abfa0` CHALL.UI
3 COLLECTION_MODE, 27 MULTIPLAYER_MODE → `4adc30` CMODE.UI
4 COLLECTION_STATUS → `4c3bc0` STATE.UI
6 COMPETITION_DESCRIPTION → `4aed60` CMPDS.UI
7 COMPETITION_SELECT → `4af090` CMPSL.UI
8 DRIVER_DETAILS → `4b2650` DRDET.UI
9 DRIVER_NAME_ENTRY, 21 HIGH_SCORE_NAME_ENTRY → `4b6b00` KEYBD.UI
10 DRIVER_RATING → `4d0100` DRRAT.UI
11 DRIVER_RECORDS, 22 HIGH_SCORE_TABLE → `4b59c0` HIGH.UI
12 DRIVER_SELECT → `4b2d00` DRSEL.UI
13 DRIVER_SETTINGS, 51 OPTIONS_GAME → `4b4ab0` GMOPT.UI
14 DRIVER_STATS → `4c4130` STATS.UI
15-18 FILE_AUTOSAVE, FILE_LOAD, FILE_LOAD_AT_BOOTUP, FILE_SAVE → `4b35a0` FILE.UI
19 GAME_FLOW → `4b44a0` GAMEF.UI
20 GAME_FLOW_MULTIPLAYER → `4b8bf0` MULTI.UI
23 INSTRUCTIONS, 52 PAUSE_INSTRUCTIONS → `4b61a0` INSTR.UI
24 LANGUAGE → `4b7270` LANG.UI
25 LOADING_ATTRACT_MODE, 26 LOADING_RACE → `4b7330` (loading)
28 NET_ALTER_SETTINGS, 30 NET_CREATE → `4b93f0` NTCRE.UI
31 NET_GAMES → `4ba3f0` NTGMS.UI
32 NET_LOBBY → `4ba860` NTLOB.UI
33 NET_MENU → `4bb660` NTMEN.UI
34 NET_QUICK_MATCH → `4cd8b0` NTQM.UI
35, 37, 39, 41 NET_SEARCH, NET_QUICK_SEARCH, NET_OPTI_SEARCH, NET_CONNECTING_TO_SERVER → `4cd230` NTSER.UI
36 NET_POSITIONS, 68 ROUND_RESULTS, 69 COMPETITION_STATUS, 70 COMPETITION_RESULTS → `4cb560` CMPR.UI
38 NET_OPTI_SEARCH_SETTINGS → `4cdec0` NTGSE.UI
40 NET_OPTI_MATCH_LIST → `4ce660` NTGLI.UI
42 OPTIONS → `4bc190` OPTS.UI
43 OPTIONS_AUDIO → `4a7d70` AUDIO.UI
44 OPTIONS_CONTROLS_BUTTON_CONFIG → `4c9cc0` PCCON.UI
45 OPTIONS_CONTROLS_CALIBRATION → `4a8e10` CALIB.UI
46 OPTIONS_CONTROLS_PLAYER → `4bd500` PLAYR.UI
47 OPTIONS_CONTROLS_STEERING_WHEEL → `4c8410` WHEEL.UI
48 OPTIONS_CONTROLS_TYPE → `4b0d50` CTRLS.UI
49 OPTIONS_CREDITS → `4b08b0` CRED.UI
50 OPTIONS_DISPLAY → `4b1db0` DISP.UI
53, 54 PAUSE_OPTIONS_PLAYER_1/2 → `4bcca0` PAUSE.UI
56 RACE_END → `4bd8c0` RCEND.UI
57 RACE_OPTIONS → `4c2b10` ROPT.UI
58 RACE_RESULTS → `4bdfe0` RCRES.UI
59 REWARDS → `4c0670` REWRD.UI
60 SCREEN_FREQUENCY → `4b40d0` FREQ.UI
61 SINGLEPLAYER_MODE → `4b3d30` FORD.UI
62 START → `4c3770` START.UI
63 TRACK_SELECT → `4c4880` TRACK.UI
64 TROPHY_COLLECTION → `4c5bf0` TROPH.UI
66 ROUND_INTRO → `4cbe00` RNDIN.UI
67 COMPETITION_INTRO → `4cba40` CMPIN.UI
71 END_OF_ROUND → `4cc440` ERND.UI
72 END_OF_COMPETITION_SEQUENCE → `4cc800` ENDC.UI
73 END_OF_ALL_COMPETITIONS → `4cd110` ENDFC.UI
74 DRIVERP_HIGH_SCORES → `4cf2b0` DHSC.UI
75 ENTER_GAME_SERVER → `4d13b0` SERVR.UI
(From 67 on the names here are shifted by one against the string table, which has one entry for 0x42 and 0x43 together: `race-flow.md` 4.)
55 POSITION_SCREEN, 65 VIEW_CAR → no case: assertion "Unknown UI MODULE type %d"

### 4.3 Show and hide

On show: DRAWABLE = 1, `FUN_00482a00` applies AUTOSIZE to the tree, then the screen's activate callback runs with
`(screen, &screen.data+0x1a4)` if its mode is 4 (show) or 3 (show and hide). On hide it runs if the mode is 5 or 3.
The hook tells the two apart by the DRAWABLE flag.

Almost every hook calls one of these on show:

- `FUN_004a2940(screen, title text id, menubar icons on, back icon on)`: set up MENUBAR (§8.4); show or hide
  MENUBAR_ICONS, BACK_ICON, BACK_TEXT; hide XBOX_LIVE_ICON/TEXT; give BACK_ICON the PCESCAPE picture; set the TITLE
  text; standard button colours (§8.1); `FUN_004a3950(screen, 1)`: enter animation (§8.3).
- `FUN_004a29f0(screen, colours)`: the same without title and visibility; BACK_TEXT = text 0x2a8; screen mode 3.
- `FUN_004a2a90(screen)`: overlay screens (pause, race end, results, round intro): CLEAR 0 and COLOUR (0,0,0,64), so
  the whole screen is darkened over the race.

### 4.4 AUTOSIZE (`FUN_00482a50`)

Runs on show, and at once when a picture is set on an object whose flag is on (so a SIZE tag *before* TEXTURE_ENUM is lost). Needs a parent and a loaded texture (state 4 at +40; the pixels of most menu
pictures are thrown away during a race). `tw,th` = natural texture size in pixels: the PSD size at 640 wide, otherwise
`trunc(w*screenW/640)`, `trunc(h*screenH/480)` (`FUN_004235e0`). For each axis, if the parent's current size is not 0:
relative objects get `size = tw / parentW` (`/ parentH`), others `tw / parentW * screenW`. So an autosized graphic
covers its natural size in the 640x480 layout.

### 4.5 UI state

`0x591a80` (names at `0x55464b`): 0 invalid, 1 BACK, 2 DONE, 3 READY, 4 RUNNING. A screen sets 2 when finished; back
sets 1; the game flow manager (`FUN_0049b790`) polls it, closes the screen (`FUN_004a5ff0`: state 3, all objects'
state bits to 0) and opens the next one (state 4).
Order of a pass: poll and handlers, game flow manager, drawing. While the old page is hidden and the new one shown the gameflow's module number (`49c680`) is already the new one.
The loading modules 25 and 26 install no input handlers: no key does anything in them.

## 5. Animation channels

Channel 0 value, 1 colour (fill, texture tint **and** text colour), 2 position (also font scale), 3 size. Each frame,
for each object (`FUN_00484ed0`, `485170`, `485430`, `4856e0`):

```
dt = frame time (0x5879f4); 0 while the UI is frozen (0x590948 set, FUN_00484d20)
if dt > 0.5: dt = 0.05
type 0 FORWARD:  el += dt; if el - offset > length: t = T(); end(); [active = 0 for channels 0 and 1 only]
type 1 BACKWARD: el -= dt; if el < 0:              t = T(); end(); active = 0   (position channel: active = 0 first, then end())
type 2 LOOP:     el += dt; if el - offset > length: t = T(); end(); el = 0; active = 1
type 3 PINGPONG: el += dt; if el - offset > length: t = T(); end(); type = 4; active = 1
type 4 PONG:     el -= dt; if el < 0:              t = T(); end(); type = 3; el = 0; active = 1
T() = length <= 0 ? 0 : clamp((el - offset) / length, 0, 1)
end() = the channel's end callback(obj, 0), then sound event 7 (never sounds: see below)
```

Afterwards `FUN_00484d70` stores `T()` of all channels in +bc.. and recomputes the current geometry. The clocks run
whether or not a channel is active (exceptions: roots and LIST_BOX objects do not advance channel 0); `end()` fires every frame once a FORWARD channel is past its length, so callbacks
detach themselves. Because `end()` runs before `active = 0`, a colour end callback that restarts its own FORWARD or BACKWARD channel
leaves it inactive (its clock still runs; only `active` is lost).

Sound events (`FUN_00484e80(obj, code)`, codes 4 after drawing, 6 each frame, 7 end of a channel, 8 after the activate callback) play only
when bits 16-19 of the object's flags equal the code. They default to 0, no script tag sets them, and the slot that should
return the sample (`8c92b0`) is null for every type: this path makes no sound.

Values:

- colour channel by channel: `c = u8(start) + u8(trunc((end - start) * t))` (`FUN_00482f10`, truncation toward zero).
  If channel 1 is inactive, `t` is 1 for types 0, 2, 3 and 0 for types 1, 4 (`FUN_00485b50`).
- text colour (`FUN_00484470`): same formula, always with the running `t`; the pressed one is always its start value. The highlighted one (`484750`) works out `t` anew from
  the elapsed time; it shows only when code asks for it after changing a clock (a new row of a LIST_BOX, `48d2e0`).
- x, y: `start + (end - start) * t`; when channel 2 is inactive the **start** value.
- width, height: same with channel 3; when inactive the end value, or the start value if the type is 1.
- relative objects: `x = parent.x + v * parent.w`, `w = v * parent.w` (y, h likewise); for a root the parent is
  (0, 0, screen width, screen height). The parent's group is chosen by the parent's state (pressed, highlighted,
  normal); only the *highlighted* position counts from the parent's highlighted position, whatever the parent's state.
  Inactive highlighted and pressed sizes are always the end value.
- The setters of position and size (`8cb910` ...) refresh at once (`484e30`): first the children, then the later siblings, at last the object itself, so
  the children still see the parent's old geometry until the next pass.

Helpers: `FUN_004825d0(obj)` restarts all channels of the object alone; `482610` value, `482640` colour, `482670` position, `4826a0` size
of the object and everything below it, `4825f0` all four of these (each standard show routine calls it on the screen after the enter animation is set up): `el = (type == 1) ? offset + length : 0`, `active = 1`. `FUN_00481610(obj, type)` sets
all types.

## 6. Drawing

`FUN_0047c5c0` → `FUN_0048b6f0`: for each screen of the stack from the bottom, if drawable: advance channels 1-3,
draw it, set the clip rectangle to the screen's box, then its children. `FUN_00489fb0` (child): advance the four
channels, recompute geometry; if DRAWABLE: draw it when its vertical extent meets the clip (`y + h >= clip top` and
`y <= clip bottom`; there is no horizontal test), then its children **whether or not it was drawn**; then the next sibling. So the
order is **depth first, parent before children, siblings in script order**; children of an undrawable object are neither
drawn nor advanced. LIST_BOX (`48db30`) does the same without the vertical test, without channel 0, and with other clips: its own fill is cut to its
parent's box, its rows to its own box; when it is done the object clip becomes the *draw clip*, or, if a sibling follows, the parent's box as it is.

**Clipping.** Two rectangles are in force:

- The *object clip* `0x8cba50..5c` (bottom, top, right, left). For every object below the root it is its own box cut to the
  clip of its parent (`48a09d..48a132`), so it **nests**; it is put back (floored) after its children. Fills are cut to it.
- The *draw clip* `0x73a470..7c` (left, top, right, bottom), to which textured quads and glyphs are really cut, with their u, v
  (`41a940`, `40f730`). It is the root screen's box; **AREA, SCREEN and GRAPHIC set it to their object clip while they draw themselves**
  (picture, text and draw callback) and restore it.

So the picture and the text of an AREA and the picture of a GRAPHIC are cropped to the object's own box and all its
ancestors' boxes. BUTTON, TEXT and LIST_BOX pictures and texts are cropped only by the screen. Seen live: MENUBAR_ICON and BACK_ICON with
STRETCH_GRAPHIC 0 and half the box show only the top left part of the picture. Vectors: §13.8, §13.9.

The box that is drawn, and that clips, is the highlighted one whenever the object has the focus, even in the pressed state (`485990`). The boxes from which children
compute their geometry ask the state first (`488ef0`, `489ec0`): pressed, highlighted, then the focus, then normal.

All box edges are converted with `FUN_0053415d` (C `floor`) after layout: left, top = floor(x), floor(y);
right, bottom = floor(x) + floor(w), floor(y) + floor(h).

For AREA and SCREEN (`483540`), BUTTON (`48b8c0`), GRAPHIC (`48aa20`), LIST_BOX (`48d7c0`):

1. Fill type 1 (texture; LIST_BOX: whenever it finds one): texture = pressed one if state 1 and set, else highlighted one if highlighted and set, else
   the normal pointer, else the registered texture of the index. If it is not loaded nothing is drawn.
   - STRETCH_GRAPHIC 1: quad = the box; flips swap the edges.
   - STRETCH_GRAPHIC 0: quad = natural texture size from the top left corner. Flips: AREA, SCREEN, GRAPHIC anchor the mirrored
     picture at the right edge (flip x) or the bottom edge (flip y); BUTTON and LIST_BOX mirror it in place, still from the
     top left corner. The quad then gets the crop described above.
   - quad += texture offset * object size. AREA, SCREEN, GRAPHIC: **only with STRETCH_GRAPHIC 0**, offset negated on a flipped axis,
     not rounded. BUTTON: always, never negated, product floored. LIST_BOX: always, never negated, not rounded.
   - tint = current COLOUR, for every state; **only BUTTON uses HIGHLIGHTED_COLOUR** when highlighted and not
     pressed.
2. Fill type 0: if CLEAR is 0 the box is filled with a plain rectangle: normal colour for states 0 and 1,
   HIGHLIGHTED_COLOUR when highlighted (`48e410`; also for GRAPHIC). The floored box is cut to the object clip, whose own edges
   are not floored, and then truncated. A BUTTON's rectangle (`48e2b0`) is skipped if it is less than 2 px wide or not more than
   2 px high, and has a one-pixel inset that depends on whether the cut changed an edge: left + 1 if the left edge was not moved,
   top + 1 if the top edge was not moved, and if neither was moved also right − 1 and bottom − 1. An edge with a fractional position counts as
   moved, so a BUTTON at whole pixels is inset on all sides and one at fractional x and y not at all (§13.8). An object without texture and without CLEAR 1 is therefore a
   **white** box unless COLOUR says otherwise.
3. Text, if it has a text id > 0 or a text pointer (§9). Not GRAPHIC, not LIST_BOX. The box is the floored one, with one exception: **a BUTTON that
   has just drawn a picture passes its left and top unfloored** (`48baca` reads the box again for the picture's offset into the same two variables), right and
   bottom floored as before. Its text can so stand one pixel further right or down than on the same BUTTON without picture.
4. The draw callback (+100). Not LIST_BOX, not TEXT: neither calls it. A LIST_BOX with zero width or height draws nothing.

BASIC (`485f80`): fill only if CLEAR 0 (every BASIC of the files has CLEAR 1; without it the colour would be a byte of an unrelated table, `8cb9d8`). TEXT (`48c0c0`): text only.

Uncompressed (raw) PCG pictures such as BKGNDS\GAMEF and STARTUS: the live screens show the cars **red**; the current
Rust decoder gives the same pixels with R and B exchanged (mean difference 0.0 after exchanging them, over a 43x39
sample grid of both screens). See the picture format spec.

Textured quads (`FUN_00420d90`): vertex positions −0.5 px, colour and alpha = texture × tint (D3DTOP_MODULATE), alpha
blending on when the texture has alpha or the tint's alpha is not 255. Rectangles: `FUN_00418470`, alpha blending on
when alpha is not 255. Blend factors when on (`415ca0`): source SRCALPHA (5), destination INVSRCALPHA (6); alpha test off for UI quads.
Fill rectangles get no −0.5: with integer corners they cover pixels x0..x1−1, y0..y1−1, like the textured quads.

### 6.1 LIST_BOX rows

`FUN_0048d2e0(text, list, user pointer, item number, font, colour)` appends one row; `48d260` deletes all rows. The row is an **AREA** with CLEAR 1, size
(1, lh / list height), position (0, H / list height), lh = line height of `font` (font < 0: the row's FONT is the list's, but lh is read from a font
that does not exist and is garbage; no caller does it), H = (greatest row y + that row's
height + list data +1a4) − list y, 0 for an empty list. +1a4 is the gap between rows in pixels. The text colour is the
argument; HIGHLIGHTED_FONT and its colour, TEXT_JUSTIFY, JUSTIFY_OFFSET, tab stop, WORD_WRAP and both callback modes are copied from the list. With
WORD_WRAP the row's height is lh × number of lines (wrap width as in §9). Selecting a row calls the **list's** activate callback with
(row, row number from 1) (`48d0a0`). The engine has **no scrolling**: rows past the list's box are cropped or culled (their object clip is
empty; a fill or picture disappears, and because rows are AREAs so does their text). Rows move only if a screen's
own code moves them.

## 7. Input

### 7.1 Bindings (`FUN_00495ad0`, context 5 = UI)

| action | keyboard (DIK) | pad / wheel | handler |
|---|---|---|---|
| 0x13 up / 0x0d down | 0xc8 / 0xd0 arrows | POV hat (action 0x14 → `496a40`), all four directions | `4a54c0` / `4a5580` |
| 0x0f left / 0x11 right | 0xcb / 0xcd arrows | | `4a5640` / `4a5700` |
| 0x12 select | 0x1c Return | button 0 | `4a53f0` |
| 0x0b back | 0x01 Escape | button 1 | `4a5450` |
| 0x0c | 0x2e C | | `49ff10` / `49ff80` (screen specific: main-menu cheat, overwrite profile, livery) |
| 0x15 | 0x30 B | | `4978c0` |

Space, Backspace, numpad Enter and P do nothing in menus. Hat values: exactly 0 up, 9000 right, 18000 down, 27000 left; diagonals do nothing.
Each action has five handler slots (axis, press, release, held, other; table `0x8d8a20 + 20 * action`). The directions and the hat have press and held;
select, back, C and B only press (C also release). **No release of select is ever delivered.**

Axis handlers exist (`4a57c0` x, `4a5870` y: below 0.3 = left / down, above 0.7 = right / up, once, re-armed in between), but no axis is
bound to them in context 5, so **analog sticks do not move the menus**.

### 7.2 Key repeat (`FUN_004a59a0`, one timer **per player**, dt = frame time)

The timer index is the event's player number, not the direction: all four directions (and the hat) share timer 0. A new
press restarts it, and while two directions are held both decrement it, so it runs at double speed and the held keys take turns
(live: Down, then Right 0.3 s later on GAMEF: next moves at .56, .76, .85 s).

On the press: fire, `rate = timer = 0.4`. Each following frame, for each held direction: `rate = clamp(rate - 0.5*dt, 0.1666659,
0.4)`; `timer -= dt`; if `timer < 0`: `timer = rate`, fire. Arrays `0x5918ec` (rate) and `0x5918fc` (timer).

### 7.3 Focus

Focus object `0x5918e4` (`FUN_004a5980`). A direction follows that link of the focus object (then the same link of the
object reached) until it finds one that is DRAWABLE and not disabled, or the chain ends or returns to the start.
**Only CONNECTION links are used; there is no geometric search.**

- Found: `FUN_004a5920(new)`: old object's highlighted flag 0, new one's 1, then the new object's event callback
  with `(obj, NULL)`; sound 0x10 VERTICAL for up/down, 8 HORIZONTAL for left/right.
- Not found: the current object's event callback with `(obj, &code)`: code 1 down, 2 left, 3 right, 4 up. This is how
  value rows change (the handler plays its own sound, normally 8).

Event callbacks run only if the mode bits 8-11 are 3 or 6. (The code also compares the mode with the second argument, but that is a pointer
to the code; so apart from 3 and 6 only mode 0 with NULL, i.e. gaining focus, passes.) The default is 3.

### 7.4 Select and back

Select (`4a53f0` → `FUN_00486bf0(focus, pressed)`), only on key down (§7.1): the state becomes 1 (pressed), then the
activate callback runs if the mode is 1 (default) or 3. The state is not cleared by a key release: the handlers clear it themselves with `FUN_004a6060(obj)`
(object and children to state 0) or through the accept transition, so the pressed look is not visible (live: state 0 while Return is
still down on GAMEF, GMOPT, AUDIO, DISP, PLAYR and CTRLS rows).
If a callback ran, sound `0x5918e0` plays (1
ACCEPT unless the callback changed it, e.g. to 9 LOCKED) and the variable is reset to 1.

Back (`4a5450`): only while `0x5918d8` is 1 (menus accept input) and neither of two message screens is
shown (`4b3430`, `4b8770` return their DRAWABLE flags); otherwise sound 9 LOCKED. Plays `0x5918dc` (2 BACK), then calls the screen's own back handler
`0x8d9f30` if set (`FUN_004a5990`) or sets state 1 at once. **Back has no exit animation.**

### 7.5 Sounds (`FUN_0051ce00(n)`, bank `SND\ui.spc`, names at `0x594bb4`)

1 ACCEPT, 2 BACK, 3 BOOST_EMPTY, 4 BOOST_ON, 5 CLOCK, 6 COUNTDOWN, 7 GO, 8 HORIZONTAL, 9 LOCKED, 10 NEGATIVE,
11 POSITIVE, 12 RACE_ICON_ON, 13 RECHARGE, 14 SLIDE, 15 TIMER_SLIDE, 16 VERTICAL, 17 WARNING (each
`SOUND_SAMPLE_UI_<name>`). Playback volume and pitch are 1.0.

### 7.6 Mouse

**The mouse does nothing in menus.** The exe binds no mouse input to the UI (no type for it in §7.1). The comment in FR3AddOns.ini says "the
Windows mouse cursor drives the menus" (`FreeMouse=1`), but all the plugin does is keep the Windows cursor free and write its position into the
game's own mouse position (addons-plugin.md 2.4); no UI handler for mouse events exists. Live at 1280x720 and 640x480: moving the X pointer over other
rows and clicking changed neither focus nor screen. UNVERIFIED for a real Windows mouse device.

## 8. Standard look and transitions

### 8.1 Colours set by code (`FUN_004a5230`, globals `0x8d9f24..53`)

| global | R G B A | use |
|---|---|---|
| 8d9f38 | 50 50 50 102 | text of a disabled button |
| 8d9f3c | 206 48 0 255 | blink colour A of the accepted item |
| 8d9f40 | 155 155 155 255 | light text (over a race) |
| 8d9f44 | 50 50 50 255 | text of a button |
| 8d9f48 | 255 255 124 255 | blink colour B (highlighted fill) |
| 8d9f4c | 206 206 206 255 | light highlighted text |
| 8d9f50 | 0 0 0 255 | text of the highlighted button |
| 8d9f24 / 28 / 2c | 123 212 0 255 / 200 175 0 255 / 200 83 30 255 | green / amber / red status colours |

`FUN_004a2d30(screen)` walks the tree and gives **every BUTTON**: FONT 2, HIGHLIGHTED_FONT 2; enabled: font colour
(50,50,50,255) and highlighted font colour (0,0,0,255); disabled: font colour (50,50,50,102). It replaces whatever the
script says, on every show. That is why the main menu's rows are dark: dark grey 50 on the mod's dark backgrounds;
only the focused row is readable (black on the yellow bar). Confirmed in the live tree and screenshots (QUICK RACE and
the other rows `fcol=(50,50,50,255)`).

If the button has a texture index it also copies its geometry into the highlighted group.

### 8.2 Icons

MENUBAR_ICON, MENUBAR_ICON2, SELECT_ICON, BAR_ICON = PCENTER; BACK_ICON = PCESCAPE; helper = PCKEYC.

### 8.3 Enter and exit animation (`FUN_004a3950(screen, enter)`)

For every object of the tree: if it is named MENUBAR only its colour channel gets type `enter ? 0 : 1` and restarts.
Otherwise, if its position type is 0 or 1, all four types are set to `enter ? 0 : 1`; then all channels restart
(objects with other types only restart). On exit the focus object is skipped. So everything slides from
POSITION_START to POSITION_END and fades from the START to the END colours in its own TIME_LENGTH (0.166748 s for the
usual 0.166667), and does the reverse on exit. Rows
staggered by OFFSET_TIME (GAMEF: 0, .1, .2, ... .5 s) arrive one after the other (live: row 1 home at 0.17 s while row 4
is still at x 640), but leave together, because a backward clock starts at offset + length. Children of the skipped focus object are still processed.

### 8.4 The selection bar (MENUBAR)

On show (`FUN_004a2af0`): icons set; MENUBAR_PULSE and MENUBAR_PULSE2: colour type 2 (loop), colour length
0.2666670084 s (0x3e888894), colour-end callback `4a3b50`; the bar's start position := its end position.

`4a3b50`: if the ring's current colour is (255,255,255,128) both its colours become (255,255,255,0), else
(255,255,255,128). So the ring **blinks hard**, 0.2667 s on, 0.2667 s off; it never fades.

When the focus moves, the screen's event handler calls `FUN_004a2f10(bar, button)`: `start := bar's old end`,
`end := button's end` (x and y), and restarts the position channel only. **The bar slides linearly** to the new row
in its TIME_LENGTH (0.1667 s); its colour does not fade again. Live, GAMEF row 2 → 3: y 209.2, 213.8 (t .183), 216.6
(.290), 222.0 (.503), 226.9 (.696), 232.2 (.906), 234.6.

Rows with values use `FUN_004a3d60(screen, button, on, isText, animate)`: on = 1 shows LEFTARROW/RIGHTARROW and hides the
four bar icons, else the reverse; then moves the bar. Arrows sit at both sides of the value text with a gap of 0.3 arrow
widths (`FUN_004a42a0`: arrow w, h as screen fractions; left x = text.x − w − 0.3w, right x = text.x + text.w + 0.3w,
y = text.y + (text.h − h)).

### 8.5 Accept transition (`FUN_004a3670(screen)`), 0.33 s

Called by most accept handlers (car, challenge, mode select, competition, controls, driver details, single player,
main menu, multiplayer, options, player, race options, track, trophy, wheel):

1. Event stack replaced by "Consume_Events": all input is ignored.
2. Focus object state 0; `FUN_004a3950(screen, 0)` for the rest: everything slides and fades back to START.
3. MENUBAR_PULSE and _PULSE2: type 0, length = MENUBAR's colour length, colour start (255,255,255,128) end
   (255,255,255,0), no callback: the ring fades out.
4. Focus object: colour channel type 2, length 0.025 s, OFFSET_TIME 0, colour-end callback `4a3a40`, which at each
   loop swaps text and fill between {highlighted text (0,0,0,255), fill (255,255,124,255)} and {text (206,48,0,255), fill
   (206,48,0,255)}. A loop takes at least 0.025 s, so at 30-60 fps the text blinks every 1-2 frames.
5. TITLE's position-end callback = `4a3bb0`, which fires when TITLE is back at its start (0.1667 s): removes itself,
   stops the blink and fades the focus object **out**: highlighted text from (0,0,0,255) to (0,0,0,0), highlighted fill
   from (255,255,124,255) to (255,255,124,0), colour type 0, length = its position length, restart, colour-end callback
   `4a3ce0`.
6. `4a3ce0` (0.1667 s later): clears the callback, runs the deferred function set with `FUN_004a3d40` if there is one,
   else sets state 2 (DONE). Either way it sets gameflow +0xc9c (`49ca70`), and `49a8e0`,
   which runs after the next poll, takes "Consume_Events" off the event stack again: a page that goes on (class and car page, track page) has its input back one poll later.

Live (GAMEF → MULTI): key at 0, blink from 0.06 s, TITLE home at 0.20 s, focus colour 0→1 0.20-0.375 s, state 2 at
0.40, 3 at 0.43, new screen at 0.45 s. Total 0.333 s + frame quantisation.

`FUN_004a3860(screen, alsoSlide)`: the same without blink; without slide it finishes at once. Screens without either
(START, FILE, message boxes, back) change in the next frame.

### 8.6 SELECT_BAR (`ui_sbar.c`)

`FUN_004a7340(parent, target, side)`: side 1 puts the ring to the left of target (x = target.x − ring.w), 2 to the
right (x = target.x + target.w), 3 centred on the parent; y = target.y. Sets BAR_PULSE_BG, BAR_PULSE and SELECT_ICON there and
stretches HIGHLIGHT_AREA over target. BAR_PULSE blinks with `4a3b50` like the bar's ring. SELECT_BAR_2 (`4a72b0`)
does the same for BAR_ICON.

Text boxes (`4a7720`, TEXT_OBJECT inside TEXT_BOX): typed characters are appended to the text followed by `_`; text is
left-justified (1) while it fits, right-justified (2) when its width reaches the box's; caret blink 0.5 s (`4a7980`).

## 9. Text

`FUN_0048e840(obj, box)`; box = floored edges of §6. Font, colour and scale by state: pressed (state 1) → pressed
set; else highlighted → highlighted set; else normal set. String = translation[text id] if the id is > 0, else the text pointer; empty → no
draw. (The functions that *measure* a text, `4a46a0` and `4a3150`, take the pointer first.) `FUN_0048eb80` finds the anchor. With tw = text width, lh = line height (`FUN_00420ca0`, scaled by
screenH/480 unless the mode is 640x480), ox = JUSTIFY_OFFSET.x × object width, oy = JUSTIFY_OFFSET.y × object height:

| justify | x | y |
|---|---|---|
| 0 | centre − tw/2 | middle − lh/2 |
| 1 | left + ox | middle − lh/2 |
| 2 | right − tw − ox − 2 px | middle − lh/2 |
| 3 | centre − tw/2 | top + oy |
| 4 | left + ox | top + oy |
| 5 | right − tw − ox − 2 px | top + oy |
| 6 | centre − tw/2 | bottom − lh − oy − 2 px |
| 7 | left + ox | bottom − lh − oy − 2 px |
| 8 | right − tw − ox − 2 px | bottom − lh − oy − 2 px |

The offsets are ignored on a centred axis. The 2 px are screen pixels, not layout units. The anchor is then rounded to
whole pixels by truncation (100.99 → 100). Then the anchor is not rounded again: in wrapped text a half pixel from (lines − 1)·lh/2 stays. Rotation: |angle| < 0.02 → none; π/2 ± 0.02, π ± 0.02 and everything else select the three
other orientation branches (same rule turned, not needed: no tag sets a rotation, and the only attribute lists with
attribute 0x78 are those of the templates, `47c960`, with 0).

- A string that contains a TAB (`48e8f2`): the string is cut at the tabs. The first column is drawn at the anchor (computed with the width of the
  whole string); **every later column at the same** `x = ceil(x_anchor / stop) * stop`, stop = +134 × object width
  (`FUN_0048f6a0`, `48e8b8`). x is the screen x, not relative to the box, and is computed from the previous column's *start*, so the
  second and third columns overlap, and an anchor on a multiple of the stop puts all of them on top of each other (§13.10). Usable for two columns only.
  The columns go through one buffer (`8cba70`, also used for wrapped lines), and `40e490` copies **the last column without an end mark**: when an earlier text left a longer
  line there, its tail shows behind the column ("LONG⇥B" draws "BONG" in the second column). Only texts with a TAB are affected.
- WORD_WRAP 1 and no rotation: wrap width = box width − 2 × JUSTIFY_OFFSET.x × box width; first line y for justify 0-2
  = middle − lh/2 − (lines − 1)·lh/2, for 6-8 = that anchor − (lines − 1)·lh; each line is anchored with
  its own width; line step lh.
- Otherwise one line. Glyph drawing and wrapping belong to the font spec.

## 10. Screen size

The engine has no fixed layout size: roots are the back buffer's size (`0x58cf90`; width `418150`, height `418170`), so
the exe alone stretches the 4:3 layout over any window. Pictures and font sizes scale by width/640 and height/480.
FR3AddOns.asi changes this on screens wider than 4:3 (`game/SCRIPTS/FR3AddOns.ini`: `Menus=pillarbox`,
`Backgrounds=stretch`, `HUD=centered`). Measured at 1280x720 on DRSEL and GAMEF:

- The object tree still uses the whole 1280x720 (GAMEF row x 649.7, w 1280).
- **Full-screen pictures (the SCREEN's background texture) stay stretched over the whole window**, so the side areas
  show the background, not black.
- Everything else is drawn squeezed into the centred 4:3 area: `x' = (W - H*4/3)/2 + x * (H*4/3)/W`, here
  `160 + 0.75 x`, y unchanged; text and icons keep their 4:3 proportions, and bars that run off the right edge are cut at
  the edge of the 4:3 area (x = 1120), not at the window's.

## 11. Callbacks

Every non-null function pointer attached to UI objects, found by scanning calls through the seven setter slots
(+fc `8ca330`, +100 `8ca4d0`, +104 `8ca4b0`, +108 `8ca3f0`, +10c `8ca3d0`, +110 `8ca430`, +114 `8ca290`). "Object" is
the last id looked up before the call: it names the object or, for buttons made in a loop (BUTTON%d), the last named one.
Signatures (Watcom registers EAX, EDX): activate(obj, screen data +1a4), draw(obj, 0), event(obj, code* or NULL),
end-callbacks(obj, 0). TITLE's `4a3bb0` (position-end) is attached through `FUN_00481be0`.

| function | kind | object / screen | attached at | effect |
|---|---|---|---|---|
| `0x4a3b50` | colour-end | MENUBAR_PULSE2, MENUBAR_PULSE, BAR_PULSE, TITLE | `4a2b9a`, `4a2c12`, `4a4d59`, `4a7278`, `4a732b`, `4b6a54`, `4b7f5a`, `4ceb8b`, `4cebfb` | selection ring blink (§8.4) |
| `0x4a3a40` | colour-end | MENUBAR_PULSE2 | `4a3708` | accepted-item blink (§8.5) |
| `0x4a3ce0` | colour-end | MENUBAR | `4a3cc5` | finishes the exit transition (§8.5) |
| `0x4a4860` | draw | RIGHTARROW | `4a4833` | network signal-strength icon: draws CONTIK.PSD in dark grey then over it a colour by ITEM_NUMBER threshold. Dead code: `4a47a0`, which attaches it to CONNECTION_INDICATOR, has no caller |
| `0x4a6c20` | draw | (3D area) | `4a6550` | draws the 3D model view of the area (§12) |
| `0x4a7980` | draw | BAR_PULSE | `4a772c` | text box caret: toggles the last character between `_` and space every 0.5 s while highlighted |
| `0x4a7bc0` | activate | UI\AUDIO.UI | `4a7aed` | screen show/hide hook (mode bits, §4.3) |
| `0x4a80d0` | activate | RIGHTARROW | `4a7b83` | button accept handler |
| `0x4a7d80` | event | RIGHTARROW | `4a7b9b` | button focus / direction handler (§7.3) |
| `0x4a8d70` | activate | UI\CALIB.UI | `4a8bf1` | screen show/hide hook (mode bits, §4.3) |
| `0x4a8eb0` | draw | UI\CALIB.UI | `4a8c17` | per-frame hook, run after the object is drawn |
| `0x4a8ea0` | activate | UI\CALIB.UI | `4a8d49` | screen show/hide hook (mode bits, §4.3) |
| `0x4a93d0` | draw | UI\CALIB.UI | `4a9233`, `4a92a3` | per-frame hook, run after the object is drawn |
| `0x4a9b90` | activate | UI\CAR.UI | `4a9672` | screen show/hide hook (mode bits, §4.3) |
| `0x4ab480` | draw | MATRIXWINDOW | `4a9694` | per-frame hook, run after the object is drawn |
| `0x4ab460` | activate | WRONGCAR | `4a9880` | button accept handler |
| `0x4aa270` | activate | WRONGCAR | `4a9c94` | button accept handler |
| `0x4a9f70` | event | WRONGCAR | `4a9ca4` | button focus / direction handler (§7.3) |
| `0x4abfb0` | activate | UI\CHALL.UI | `4abf63` | screen show/hide hook (mode bits, §4.3) |
| `0x4ad5c0` | draw | MAP_AREA | `4abf8a` | per-frame hook, run after the object is drawn |
| `0x4ac050` | event | MENUBAR | `4ac711`, `4ac77f` | button focus / direction handler (§7.3) |
| `0x4ac1d0` | activate | MENUBAR | `4ac728`, `4ac793` | button accept handler |
| `0x4ad950` | activate | UI\CMODE.UI | `4ad8bc` | screen show/hide hook (mode bits, §4.3) |
| `0x4adcd0` | activate | MENUBAR | `4ada19` | button accept handler |
| `0x4adc40` | event | MENUBAR | `4ada29` | button focus / direction handler (§7.3) |
| `0x4ae160` | activate | MENUBAR | `4adf00` | button accept handler |
| `0x4ae320` | activate | ACCEPT | `4adf5b` | button accept handler |
| `0x4ae310` | event | ACCEPT | `4adf6b` | button focus / direction handler (§7.3) |
| `0x4af0a0` | activate | UI\CMPSL.UI | `4af029` | screen show/hide hook (mode bits, §4.3) |
| `0x4af290` | event | MAIN_COM_BUTTON | `4af04d` | button focus / direction handler (§7.3) |
| `0x4af3a0` | activate | MAIN_COM_BUTTON | `4af05d` | button accept handler |
| `0x4af9d0` | draw | LINE_PLOTER | `4af07a` | per-frame hook, run after the object is drawn |
| `0x4afcb0` | activate | UI\CRED.UI | `4afc79` | screen show/hide hook (mode bits, §4.3) |
| `0x4b08c0` | activate | LISTBOX | `4afd12` | button accept handler |
| `0x4b0ac0` | activate | UI\CTRLS.UI | `4b0914` | screen show/hide hook (mode bits, §4.3) |
| `0x4b1320` | activate | VIBRATION_VALUE | `4b09d3`, `4b0a75` | button accept handler |
| `0x4b0d70` | event | VIBRATION_VALUE | `4b09eb`, `4b0a89` | button focus / direction handler (§7.3) |
| `0x4b1b70` | activate | UI\DISP.UI | `4b19f4` | screen show/hide hook (mode bits, §4.3) |
| `0x4b2390` | activate | MENUBAR_ICONS | `4b1aa5` | button accept handler |
| `0x4b1dd0` | event | MENUBAR_ICONS | `4b1ab9` | button focus / direction handler (§7.3) |
| `0x4b2660` | activate | UI\DRDET.UI | `4b2628` | screen show/hide hook (mode bits, §4.3) |
| `0x4b26c0` | event | UI\DRDET.UI | `4b27b3` | button focus / direction handler (§7.3) |
| `0x4b26f0` | activate | UI\DRDET.UI | `4b27c7` | button accept handler |
| `0x4b2950` | activate | UI\DRIVR.UI | `4b2856` | screen show/hide hook (mode bits, §4.3) |
| `0x4b2b80` | activate | LOAD | `4b28e9` | button accept handler |
| `0x4b2ae0` | event | LOAD | `4b28fd` | button focus / direction handler (§7.3) |
| `0x4b2c40` | activate | UI\DRSEL.UI | `4b2bdb` | screen show/hide hook (mode bits, §4.3) |
| `0x4b2d40` | activate | DELETE_TEXT, SAVE | `4b3115`, `4b31a1`, `4b31da` | button accept handler |
| `0x4b2d10` | event | DELETE_TEXT, SAVE | `4b312c`, `4b31b4`, `4b31ed` | button focus / direction handler (§7.3) |
| `0x4b3520` | activate | UI\FILE.UI | `4b34cb` | screen show/hide hook (mode bits, §4.3) |
| `0x4b3700` | activate | BUTTON1 | `4b3515` | button accept handler |
| `0x4b3ce0` | activate | UI\FORD.UI | `4b3c20` | screen show/hide hook (mode bits, §4.3) |
| `0x4b3e00` | activate | MENUBAR | `4b3cad` | button accept handler |
| `0x4b3d40` | event | MENUBAR | `4b3cc1` | button focus / direction handler (§7.3) |
| `0x4b3fb0` | activate | UI\FREQ.UI | `4b3ee0` | screen show/hide hook (mode bits, §4.3) |
| `0x4b4250` | draw | TESTSCREEN | `4b3f1a` | per-frame hook, run after the object is drawn |
| `0x4b4140` | activate | TESTSCREENTIMER | `4b3f8f` | button accept handler |
| `0x4b40e0` | event | TESTSCREENTIMER | `4b3fa3` | button focus / direction handler (§7.3) |
| `0x4b4430` | activate | UI\GAMEF.UI | `4b4317` | screen show/hide hook (mode bits, §4.3) |
| `0x4b46d0` | draw | UI\GAMEF.UI | `4b432a` | per-frame hook, run after the object is drawn |
| `0x4b4590` | activate | GAME_VERSION_INFO | `4b43f6` | button accept handler |
| `0x4b44b0` | event | GAME_VERSION_INFO | `4b440a` | button focus / direction handler (§7.3) |
| `0x4b4830` | activate | UI\GMOPT.UI | `4b472b` | screen show/hide hook (mode bits, §4.3) |
| `0x4b4ff0` | activate | VERTICAL_BOTTOM_BAR | `4b480b` | button accept handler |
| `0x4b4d30` | event | VERTICAL_BOTTOM_BAR | `4b481f` | button focus / direction handler (§7.3) |
| `0x4b58a0` | draw | TABLE_BACKGROUND | `4b50bf` | per-frame hook, run after the object is drawn |
| `0x4b52d0` | activate | TABLE_BACKGROUND | `4b50d2` | button accept handler |
| `0x4b5540` | activate | TABLE_BACKGROUND | `4b5274` | button accept handler |
| `0x4b5410` | event | TABLE_BACKGROUND | `4b528f` | button focus / direction handler (§7.3) |
| `0x4b5d40` | activate | UI\INSTR.UI | `4b5c4e` | screen show/hide hook (mode bits, §4.3) |
| `0x4b61b0` | activate | DIFFNUMBER | `4b5cb0`, `4b5cd6` | button accept handler |
| `0x4b6240` | event | DIFFNUMBER | `4b5cc3`, `4b5ce9` | button focus / direction handler (§7.3) |
| `0x4b6a00` | activate | UI\KEYBD.UI | `4b6801` | screen show/hide hook (mode bits, §4.3) |
| `0x4b6d80` | activate | UI\KEYBD.UI, OK | `4b68d8`, `4b692f` | button accept handler |
| `0x4b6b10` | event | UI\KEYBD.UI, OK | `4b68f1`, `4b6942` | button focus / direction handler (§7.3) |
| `0x4b7210` | activate | UI\LANG.UI | `4b7101` | screen show/hide hook (mode bits, §4.3) |
| `0x4b72a0` | activate | UI\LANG.UI | `4b716e` | button accept handler |
| `0x4b7280` | event | UI\LANG.UI | `4b7182` | button focus / direction handler (§7.3) |
| `0x4b85d0` | activate | TITLE | `4b830c`, `4b831f`, `4b8332` | button accept handler |
| `0x4b89c0` | draw | TITLE | `4b8894` | per-frame hook, run after the object is drawn |
| `0x4b8b80` | activate | UI\MULTI.UI | `4b8aa1` | screen show/hide hook (mode bits, §4.3) |
| `0x4b8d40` | draw | UI\MULTI.UI | `4b8ab4` | per-frame hook, run after the object is drawn |
| `0x4b8cc0` | activate | BUTTON1, BUTTON2 | `4b8afd`, `4b8b45` | button accept handler |
| `0x4b8c00` | event | BUTTON1, BUTTON2 | `4b8b10`, `4b8b58` | button focus / direction handler (§7.3) |
| `0x4b8f90` | activate | UI\NTCRE.UI | `4b8d9a` | screen show/hide hook (mode bits, §4.3) |
| `0x4b9ea0` | draw | UI\NTCRE.UI | `4b8dad` | per-frame hook, run after the object is drawn |
| `0x4b9ae0` | activate | RIGHTARROW | `4b8f43` | button accept handler |
| `0x4b94b0` | event | RIGHTARROW | `4b8f57` | button focus / direction handler (§7.3) |
| `0x4ba340` | activate | UI\NTGMS.UI | `4ba1c9` | screen show/hide hook (mode bits, §4.3) |
| `0x4ba400` | draw | UI\NTGMS.UI | `4ba1ef` | per-frame hook, run after the object is drawn |
| `0x4ba4a0` | activate | SERVERINFO | `4ba297` | button accept handler |
| `0x4ba410` | event | SERVERINFO | `4ba2ab` | button focus / direction handler (§7.3) |
| `0x4ba870` | activate | UI\NTLOB.UI | `4ba748` | screen show/hide hook (mode bits, §4.3) |
| `0x4ba9c0` | draw | UI\NTLOB.UI | `4ba76e` | per-frame hook, run after the object is drawn |
| `0x4baa50` | event | SELECT_CAR_BUTTON, SETTINGS_BUTTON, START_MATCH_BUTTON | `4ba79a`, `4ba7cf`, `4ba804` | button focus / direction handler (§7.3) |
| `0x4ba9d0` | activate | SELECT_CAR_BUTTON, SETTINGS_BUTTON, START_MATCH_BUTTON | `4ba7ad`, `4ba7e2`, `4ba817` | button accept handler |
| `0x4baba0` | draw | LINE_PLOTER | `4ba834` | per-frame hook, run after the object is drawn |
| `0x4bab50` | draw | DESTROY_SESSION_HELPER_OBJECT | `4baafa` | per-frame hook, run after the object is drawn |
| `0x4bb5d0` | activate | UI\NTMEN.UI | `4bb406` | screen show/hide hook (mode bits, §4.3) |
| `0x4bb7b0` | activate | MENUBAR | `4bb599` | button accept handler |
| `0x4bb670` | event | MENUBAR | `4bb5ad` | button focus / direction handler (§7.3) |
| `0x4bb9d0` | activate | UI\NTSEA.UI | `4bb844` | screen show/hide hook (mode bits, §4.3) |
| `0x4bbeb0` | draw | UI\NTSEA.UI | `4bb85c` | per-frame hook, run after the object is drawn |
| `0x4bbdd0` | activate | UI\NTSEA.UI | `4bb980` | button accept handler |
| `0x4bbc10` | event | UI\NTSEA.UI | `4bb994` | button focus / direction handler (§7.3) |
| `0x4bc130` | activate | UI\OPTS.UI | `4bbfa6` | screen show/hide hook (mode bits, §4.3) |
| `0x4bc2a0` | activate | BUTTON5 | `4bc07b` | button accept handler |
| `0x4bc1a0` | event | BUTTON5 | `4bc08f` | button focus / direction handler (§7.3) |
| `0x4bca20` | activate | UI\PAUSE.UI | `4bc8d8` | screen show/hide hook (mode bits, §4.3) |
| `0x4bcd90` | activate | PAUSEICON | `4bc96f` | button accept handler |
| `0x4bccb0` | event | PAUSEICON | `4bc983` | button focus / direction handler (§7.3) |
| `0x4bd4a0` | activate | UI\PLAYR.UI | `4bd3d8` | screen show/hide hook (mode bits, §4.3) |
| `0x4bd5e0` | draw | UI\PLAYR.UI | `4bd3fe` | per-frame hook, run after the object is drawn |
| `0x4bd590` | activate | PLAYER1, PLAYER2 | `4bd430`, `4bd478` | button accept handler |
| `0x4bd510` | event | PLAYER1, PLAYER2 | `4bd443`, `4bd48b` | button focus / direction handler (§7.3) |
| `0x4bd710` | activate | UI\RCEND.UI | `4bd60b` | screen show/hide hook (mode bits, §4.3) |
| `0x4bd980` | activate | WHITEBKG | `4bd6a9` | button accept handler |
| `0x4bd8d0` | event | WHITEBKG | `4bd6bd` | button focus / direction handler (§7.3) |
| `0x4bdc50` | activate | UI\RCRES.UI | `4bdb08` | screen show/hide hook (mode bits, §4.3) |
| `0x4be000` | activate | BUTTON1 | `4bdb3d` | button accept handler |
| `0x4bdff0` | event | BUTTON1 | `4bdb50` | button focus / direction handler (§7.3) |
| `0x4c0680` | activate | UI\REWRD.UI | `4c04db` | screen show/hide hook (mode bits, §4.3) |
| `0x4c0760` | event | SELECT_BAR | `4c0633` | button focus / direction handler (§7.3) |
| `0x4c0700` | activate | SELECT_BAR | `4c0646` | button accept handler |
| `0x4c2040` | draw | TITLE_TEXT | `4c112b` | per-frame hook, run after the object is drawn |
| `0x4c25a0` | draw | TITLE_TEXT | `4c14f5` | per-frame hook, run after the object is drawn |
| `0x4c2210` | draw | TITLE_TEXT | `4c18c1` | per-frame hook, run after the object is drawn |
| `0x4c2980` | activate | UI\ROPT.UI | `4c2804` | screen show/hide hook (mode bits, §4.3) |
| `0x4c3210` | activate | RACE | `4c2875`, `4c295c` | button accept handler |
| `0x4c2f50` | event | RACE | `4c2888`, `4c2970` | button focus / direction handler (§7.3) |
| `0x4c3680` | activate | UI\START.UI | `4c361b` | screen show/hide hook (mode bits, §4.3) |
| `0x4c3830` | activate | UI\STATE.UI | `4c37f8` | screen show/hide hook (mode bits, §4.3) |
| `0x4c3bf0` | draw | UI\STATE.UI | `4c380b` | per-frame hook, run after the object is drawn |
| `0x4c3bd0` | activate | RATING | `4c38ce` | button accept handler |
| `0x4c3cf0` | activate | UI\STATS.UI | `4c3c18` | screen show/hide hook (mode bits, §4.3) |
| `0x4c3dd0` | draw | UI\STATS.UI | `4c3c2b` | per-frame hook, run after the object is drawn |
| `0x4c45c0` | activate | UI\TRACK.UI | `4c4182` | screen show/hide hook (mode bits, §4.3) |
| `0x4c56d0` | draw | UI\TRACK.UI | `4c4195` | per-frame hook, run after the object is drawn |
| `0x4c56c0` | activate | TRACKNAME | `4c42ee` | button accept handler |
| `0x4c4d50` | activate | HSC_TABLE_TIMER | `4c47cb` | button accept handler |
| `0x4c49a0` | event | HSC_TABLE_TIMER | `4c47db` | button focus / direction handler (§7.3) |
| `0x4c5c00` | activate | UI\TROPH.UI | `4c5bab` | screen show/hide hook (mode bits, §4.3) |
| `0x4c5cd0` | event | ICON_HIGHLIGHT | `4c61f5` | button focus / direction handler (§7.3) |
| `0x4c5d00` | activate | ICON_HIGHLIGHT | `4c6209` | button accept handler |
| `0x4c5f10` | event | TROPHY_ICON | `4c63ac`, `4c6450` | button focus / direction handler (§7.3) |
| `0x4c61a0` | activate | TROPHY_ICON | `4c63c5`, `4c6460` | button accept handler |
| `0x4c7fa0` | activate | UI\WHEEL.UI | `4c7edd` | screen show/hide hook (mode bits, §4.3) |
| `0x4c89f0` | activate | RIGHT_ARROW | `4c7f4c` | button accept handler |
| `0x4c8450` | event | RIGHT_ARROW, MENUBAR | `4c7f64`, `4c92a9` | button focus / direction handler (§7.3) |
| `0x4c9320` | draw | MENUBAR | `4c9193`, `4c9203` | per-frame hook, run after the object is drawn |
| `0x4c9c00` | activate | UI\PCCON.UI | `4c9b40` | screen show/hide hook (mode bits, §4.3) |
| `0x4c9d10` | activate | UI\PCCON.UI | `4c9be2` | button accept handler |
| `0x4c9cd0` | event | UI\PCCON.UI | `4c9bf6` | button focus / direction handler (§7.3) |
| `0x4cb350` | activate | UI\CMPR.UI | `4cb31a` | screen show/hide hook (mode bits, §4.3) |
| `0x4cb3e0` | activate | MENUBAR | `4cb337` | button accept handler |
| `0x4cba50` | activate | UI\CMPIN.UI | `4cba28` | screen show/hide hook (mode bits, §4.3) |
| `0x4cbe10` | activate | UI\RNDIN.UI | `4cbde8` | screen show/hide hook (mode bits, §4.3) |
| `0x4cc450` | activate | UI\ERND.UI | `4cc3da` | screen show/hide hook (mode bits, §4.3) |
| `0x4cc710` | event | UI\ERND.UI | `4cc403` | button focus / direction handler (§7.3) |
| `0x4cc630` | activate | UI\ERND.UI | `4cc417` | button accept handler |
| `0x4cc810` | activate | UI\ENDC.UI | `4cc7a9` | screen show/hide hook (mode bits, §4.3) |
| `0x4cc980` | activate | VERTICAL_BOTTOM_BAR | `4cc7e6`, `4cc8a5` | button accept handler |
| `0x4cce20` | draw | COMPETITION_CENTRE_GRAPHIC_1 | `4ccd78` | per-frame hook, run after the object is drawn |
| `0x4cd120` | activate | UI\ENDFC.UI | `4cd0d8` | screen show/hide hook (mode bits, §4.3) |
| `0x4cd150` | activate | TITLE | `4cd0fa` | button accept handler |
| `0x4cd240` | activate | UI\NTSER.UI | `4cd1e8` | screen show/hide hook (mode bits, §4.3) |
| `0x4cd290` | activate | SIGHN_GRAPHIC | `4cd218` | button accept handler |
| `0x4cd690` | draw | SEARCHING_TXT | `4cd331` | per-frame hook, run after the object is drawn |
| `0x4cda30` | activate | UI\NTQM.UI | `4cd7e9` | screen show/hide hook (mode bits, §4.3) |
| `0x4cdaa0` | activate | ACCEPT_GAME, NEXT_GAME | `4cd818`, `4cd854` | button accept handler |
| `0x4cdad0` | event | ACCEPT_GAME, NEXT_GAME | `4cd828`, `4cd864` | button focus / direction handler (§7.3) |
| `0x4cdb10` | draw | LINE_PLOTER | `4cd8a0` | per-frame hook, run after the object is drawn |
| `0x4cded0` | activate | UI\NTGSE.UI | `4cde78` | screen show/hide hook (mode bits, §4.3) |
| `0x4cdef0` | event | START_BUTTON | `4cde9f`, `4ce07e` | button focus / direction handler (§7.3) |
| `0x4cdf60` | activate | START_BUTTON | `4cdeb2`, `4ce092` | button accept handler |
| `0x4ce670` | activate | UI\NTGLI.UI | `4ce559` | screen show/hide hook (mode bits, §4.3) |
| `0x4ce720` | event | STATUS_INFO | `4ce587` | button focus / direction handler (§7.3) |
| `0x4ce730` | activate | STATUS_INFO | `4ce597` | button accept handler |
| `0x4ce780` | draw | LINE_PLOTER | `4ce64b` | per-frame hook, run after the object is drawn |
| `0x4cf2c0` | activate | UI\DHSC.UI | `4cf1e8` | screen show/hide hook (mode bits, §4.3) |
| `0x4cfda0` | draw | LINE_PLOTER | `4cf20a` | per-frame hook, run after the object is drawn |
| `0x4cf390` | event | CAR_TYPE_BUTTON, TRACK_TYPE_BUTTON | `4cf22c`, `4cf261` | button focus / direction handler (§7.3) |
| `0x4cf440` | activate | CAR_TYPE_BUTTON, TRACK_TYPE_BUTTON | `4cf23f`, `4cf274` | button accept handler |
| `0x4d0110` | activate | UI\DRRAT.UI | `4d00ab` | screen show/hide hook (mode bits, §4.3) |
| `0x4d0250` | activate | VERTICAL_BOTTOM_BAR | `4d00d7` | button accept handler |
| `0x4d13c0` | activate | UI\SERVR.UI | `4d1308` | screen show/hide hook (mode bits, §4.3) |
| `0x4d1560` | activate | SERVER_ADDRESS_TEXTBOX | `4d132a` | button accept handler |
| `0x4d1420` | event | SERVER_ADDRESS_BUTTON, CONNECT_BUTTON | `4d134c`, `4d1381` | button focus / direction handler (§7.3) |
| `0x4d1440` | activate | SERVER_ADDRESS_BUTTON, CONNECT_BUTTON | `4d135f`, `4d1394` | button accept handler |

The message box (`FUN_004b8040`, calls at `4b8131`, `4b8141`, `4b8151`) attaches to its three buttons (`8da598`, `8da59c`, `8da594`) the function its caller
passes in ECX, or `4b85d0` when that is 0.

## 12. 3D view areas (`ui_3d.c`)

`FUN_004a6410(area)` attaches a 0x180-byte view: +0 area, +4 model db, +8 loaded flag, +c ready, +10 model, +14
second model (shadow), +18 object translation (3 f32), +24 object rotation in degrees, +30 camera
translation, +3c camera rotation in degrees, +48 model name, +c8 file name, +148 livery flag, +14c loaded callback, +150
after-draw callback, +160 ambient colour default (128,128,140,255), +164 light colour default (192,192,192,255), +174
light pitch 85°, +178 light yaw 30°, +17c centre the model (default 1; `4a6f00`, only the page of rewards `4c1b60` turns it off): the shape first moves by −(min + max) / 2 of its box in x and z.
The callback +150 runs after each drawing of the loaded model (it turns the models of INSTR and REWRD a little further). The draw callback `4a6830` renders the model into the area's
rectangle (`4a4190`: START position limited to 0..1 of the window, plus the size) with horizontal FOV 0x3f91361e = 1.1344640 rad (65°) of view kind 1, i.e. vertical
angle 2 atan(0.75 tan(fov / 2)) whatever the shape of the area (`addons-plugin.md` 2.1), reflected copy first when +170
is set (the default) (car standing on a mirror floor: the reflection's alpha byte +72 is 0 with flag 0x20), then the shadow and the
model. Used by CAR.UI, INSTR.UI, REWRD.UI and TROPH.UI.

### 12.1 The files come in passes

The background loader has no thread. The main loop calls it once at the start of each pass (`49a565` → `408bd0`), and it does one thing: it **opens** the first
file of the queue, or it **reads** the open one, whole. A file that is asked for while the queue is empty is opened at once (`408ac0`). So the first file is there
after 1 pass, each further one after 2 more. A model set is five files (`438900`): **9 passes**, 0.15 s at 60 Hz, and 10 more for a set behind it in the queue.

- `4a65a0` drops the set that the view had (`43ac00`): its files leave the queue, but one that is open already still costs a pass (`408b60`, `408c62`).
- The first pass of the draw callback that finds the set makes the object and calls +14c (`4a6be0`, `4a6610`); it is drawn from the next pass on. Until then the area is empty.
- `4a6d70` with the name of the model that is there already does nothing: the model and its pose stay. With ECX = 1 the shape comes from a set that is always there.
- An archive of pictures with load type 2 (`423a30`; the crest of ENDC, the pictures of REWRD) is one file in the same queue; it is unpacked in the pass that has read it (`423880`).
  Dropping it does not take it out of the queue (`423d00`). `408bd0` with EAX = 0 (REWRD, `4c114d`, `4c185f`) only reads.
- `408af0`: the queue is empty. The contents of REWRD wait for it.

- `408960` stops the game with `Trying to asynchronously load the same file more than once!` when a file is asked for that still waits. No page does it: between two pages there are passes.
- COMPETITION INTRO, ROUND INTRO and NTSER ask `408af0` too (`4cba5e`, `4cbe1e`, `4cd131`), and do nothing with the answer.

Measured with the original's code (`ui_loader_vectors.py`) and in the running game: the car page (`ui_loader_live.py`), and INSTRUCTIONS, TROPHY COLLECTION and REWARDS one after the
other, also left while their files still waited (`ui_loader_live_pages.py`: 6084 passes of two runs, queue, models, places and angles equal to the port).

## 13. Test vectors

From `ui-engine_vectors.py` and `ui-engine_draw.py`, the original code with control word 0x1e7f.

### 13.1 Float snapping (`FUN_0042ad40`, step 1/4096)

| in | out |
|---|---|
| 0.948437 | 0.948486328125 |
| 0.06 | 0.06005859375 |
| 0.856 | 0.85595703125 |
| 0.166667 | 0.166748046875 |
| 0.045352 | 0.04541015625 |
| −0.3 | −0.300048828125 |
| 0.00012207 | 0 |
| 0.0001220703125 (half a step) | 0.000244140625 |
| 0.0003662109375 (1.5 steps) | 0.00048828125 |
| 0.68125 | 0.68115234375 |

### 13.2 T() (`FUN_00482310`)

| offset | length | elapsed | t |
|---|---|---|---|
| 0 | .166667 | 0 | 0 |
| 0 | .166667 | .1 | 0.5999987721 |
| 0 | .166667 | .2 | 1 |
| .1 | .5 | .05 | 0 |
| .1 | .5 | .35 | 0.4999999702 |
| 0 | 0 | 1 | 0 |

### 13.3 Colour (`FUN_00482f10`)

| start | end | t | result |
|---|---|---|---|
| 255 255 0 0 | 255 255 0 76 | .5 | 255 255 0 38 |
| 206 206 206 0 | 206 206 206 255 | .3 | 206 206 206 76 |
| 255 0 10 255 | 0 255 200 0 | .25 | 192 63 57 192 |
| 0 0 0 255 | 255 255 255 1 | .999 | 254 254 254 2 |

### 13.4 Position (`FUN_00487330`): parent x 100, w 400; start .2, end .7

| active | t | x |
|---|---|---|
| 1 | 0 | 180 |
| 1 | .5 | 279.9999847 |
| 1 | 1 | 379.9999695 |
| 0 | .5 | 180 |

### 13.5 Text anchor: box (100,50)-(300,90), tw 60, lh 17, object 200x40, JUSTIFY_OFFSET .1 .2

| justify | x | y |
|---|---|---|
| 0 | 170 | 61 |
| 1 | 120 | 61 |
| 2 | 218 | 61 |
| 3 | 170 | 58 |
| 4 | 120 | 58 |
| 5 | 218 | 58 |
| 6 | 170 | 63 |
| 7 | 120 | 63 |
| 8 | 218 | 63 |

(The y results of rows 0-2 are 61.5 before the truncation of §9.)

### 13.6 Key repeat, held from t = 0 at 60 fps: fires at

0, .400, .600, .767, .933, 1.100, 1.267, 1.433, 1.600, ... (every 1/6 s from then on).
Live with Down held 1.6 s on GAMEF: focus changes at .05, .46, .66, .88, 1.08, 1.26, 1.46 s, wrapping from row 6 to
row 1 through the CONNECTION links.

### 13.7 Live boxes at 640x480 (x y w h)

START: BUTTON1 0 410.9 607 28.8; TITLE 0 144 640 18. GAMEF: rows x 324.8, y 183.5 209.2 234.6 259.9 284.3 310.8,
h 28.8; bar 324.8 209.2 640 27; ring and icon 27x27 at the bar's left; TITLE 328.9 156.9 640 22, start x 393.0;
BACK_ICON 308.9 418.9 27 27; BACK_TEXT 336.9 409.0 64.1 48. MULTI: BUTTON1 slides 640 → 348.0 at y 267.4.

### 13.8 Fills (640x480, parent = screen unless given) → rectangle x0 y0 x1 y1, x1 and y1 exclusive

| box x y w h | parent x y w h | AREA | BUTTON |
|---|---|---|---|
| 80 60 40 30 | | 80 60 120 90 | 81 61 119 89 |
| 80.5 60 40 30 | | 80 60 120 90 | 80 61 120 90 |
| 80 60.5 40 30 | | 80 60 120 90 | 81 60 120 90 |
| 80.5 60.5 40 30 | | 80 60 120 90 | 80 60 120 90 |
| 324.84375 183.515625 640 28.828125 | | 324 183 640 211 | 324 183 640 211 |
| 80 60 40 30 | 40 30 60 120 | 80 60 100 90 | 81 61 99 89 |
| 80 60 2 30 | | 80 60 82 90 | 81 61 81 89 (empty) |
| 80 60 40 2 | | 80 60 120 62 | nothing |

The fifth row was also set up live on GAMEF (BUTTON1 with CLEAR 0 and red): pixels 324..639 × 183..210.

### 13.9 Textures, natural size 64x32, box 80 60 40 30 → quad x0 y0 x1 y1 (x0 > x1 or y0 > y1: mirrored)

| settings | AREA, GRAPHIC (then cropped to 80 60 120 90) | BUTTON (cropped by the screen only) |
|---|---|---|
| STRETCH 1 | 80 60 120 90 | 80 60 120 90 |
| STRETCH 1, offset .5 .5 | 80 60 120 90 | 100 75 140 105 |
| STRETCH 0 | 80 60 144 92 | 80 60 144 92 |
| STRETCH 0, offset .5 .25 | 100 67.5 164 99.5 | 100 67 164 99 |
| STRETCH 0, flip x | 120 60 56 92 | 144 60 80 92 |
| STRETCH 0, flip y | 80 90 144 58 | 80 92 144 60 |
| STRETCH 0, flip x, offset .5 0 | 100 60 36 92 | 164 60 100 92 |

### 13.10 Text pens (font 0, line height 26 at 640x480)

"A⇥B⇥C", justify 1, tab stop .25 of width 200: box left 110 → A 110, B 150, C 150; box left 100 → A, B, C all at 100.

"one two three four five six", WORD_WRAP 1, box (100,50)-(180,150), JUSTIFY_OFFSET .05 .1: lines one / two / three / four / five six, line
step 26. First line y: justify 0-2 → 35, 3-5 → 60, 6-8 → 8. x per line: justify 0, 3, 6 → 122 122 113 120 106; 1, 4, 7 → 104; 2, 5, 8 → 139 139 121 135 106.

### 13.11 Text of a BUTTON with and without picture (640x400, box 107.97 300 640 24.02, justify 1, JUSTIFY_OFFSET .045410156)

x of the text: 136 without picture (107 + 29.0625), 137 with one (107.96875 + 29.0625).

## 14. The Rust engine and what it was compared with

`rust/crates/fr3-ui/src/engine/`. Every property method of `tree.rs` and every shared routine of `handle.rs` names the slot or function it stands for; the interface for the
screens is described in `engine/mod.rs`. Test data comes from the original's code (`ui-engine_port.py`, control word 0x1e7f) and from the running game (`ui-engine_live.py`):

| data | what | result |
|---|---|---|
| `ui-engine_scripts.bin` | all .UI files that the original can read (91, 1832 objects) parsed at 640x480: every word of every object | equal |
| `ui-engine_frames.bin` | 33 sequences at 640x480, 1280x720, 1920x1080, 1024x768: standard show routines, focus, value rows, arrows, bars, lists, text boxes, message box, transitions, FILE page, and random setters on 8 pages; after each of 2774 calls every primitive with its clip (10761), every sound, every changed word | equal |
| `ui-engine_numbers.bin` | key repeat (800 steps), 1200 text widths, 30 line heights, 300 windows of 3D views in 5 window sizes; border of the B key | equal (3D windows on wide screens: within 0.001 px, the plugin's shift is the renderer's) |
| `ui-engine_more.bin` | random calls on every page with a SCREEN at 640x480, 800x600, 1280x720, 1366x768, 1280x1024, 2560x1080, 640x400 (`ui-engine_more.py`): all setters of all looks and clocks, getters, pictures, shared routines, focus, input events with the POV hat and key repeat, ESC, Enter, message box, lists, transitions | equal; 44000 further calls with other seeds too (not kept) |
| `ui-engine_keys.bin` | main menu of the running game at 640x480 and 1280x720 with real keys of the keyboard, held and tapped, and the game's own frame times: key repeat, focus, EXIT question, ESC in the box (`ui-engine_live.py N keys`); every word of every object after every pass | equal |
| `ui-engine_live.bin` | main menu of the running game at 640x480, 1280x720, 1024x768, 423 passes: opening, focus moves, EXIT question, accept transition; every word of every object | equal |
| `fr3-play/tests/data/menus_*.bin` | whole ways through the menus of the running game with the clock of `lockstep.py` (`menu_walk.py`, ways in `menu_walk.txt`): finished pictures of port and original after **every pass**, 640x480, 1280x720 and 1920x1080, English, French, German, new, half finished and unlocked drivers, also over a race, results and rewards | pages without a race equal to 2 of 255 but for up to 4 pixels at edges of 3D models and up to 66 faint ones in the mirror image of a car; the test keeps mean colours of 32 x 24 boxes of every 10th or 30th picture |

Against `ui-front_trees.json` (37 live states) the bare engine, without the code of the pages, gives 496 of 932 boxes; the others are placed by that code
(rows of the selection bar, sliders, arrows, moved windows) and are the business of the pages.

The templates of §2.4 are made when the window exists: their current size (+8, +c, +38, ...) is the window's, not 640x480. It shows in the geometry that children
compute before their parent's first pass.
