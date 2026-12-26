# In-race HUD: `overlay\hud.c` (0x52a3d0..0x52fafb), `overlay\huditems.c` (0x52fb00..0x532338)

**Evidence.** The live machine code (the plugin undoes the exe's 16:9 hex patch, so `fr3re.py` shows chopped-up functions here; read
`probes/hud_sym.py`), the original's own draw calls recorded in the emulator (`probes/hud_draw.py`, `hud_scenes.py`, `hud_anim.py`), and live screenshots at
640x480 and 1280x720. **`probes/hud_vectors.json`** holds the complete draw lists of 34 situations and 8 message timelines: test the rebuild against it (§13).

**Port:** `fr3-ui/src/hud/`, `fr3-sim/src/overlay.rs`, `overlay/stunts.rs`; what was compared: §13.

Related: mode state and when each message is fired: `modes-standard.md`, `modes-special.md`; start of the race: `race-flow.md`; pause menu: `ui-career.md` §7;
widescreen: `addons-plugin.md` §2.2; bests in the profile: `save-profile.md` §5.

There is no damage display, no rear-view mirror, no race clock, no opponent name tags, no split times, no gap times (except DRAFTING's distance), no "WRONG WAY" text,
no finish banner and no HUD fade. Everything the HUD can show is listed below.

## 1. Coordinates and drawing

All numbers are in a 640x480 layout, x to the right, y down. Pictures are drawn at their natural size times the given scale, bilinear, clamped, normal alpha blending, `texture * colour`.

**Half pixel.** For a picture edge at layout X the code passes X + 0.5 and 0x420d90 takes 0.5 off, so the vertex is at X **in Direct3D 9 coordinates, where pixel centres are at whole numbers**. In an API with pixel centres
at .5 (wgpu, D3D11, OpenGL) that is the edge **X + 0.5**. At 640x480 every picture is therefore soft: pixel (X + i, Y + j) is the mean of the texels (i - 1, i) x (j - 1, j), clamped at the first one, and covers the same pixels X .. X + w - 1
(checked on the digit `1` of LAP, live: 152 predicted 151, 155 predicted 155). Exceptions, add this to the vertex for such an API:

| primitive | D3D9 vertex | modern edge |
|---|---|---|
| pictures, needles, digits | X | X + 0.5 |
| boost cells (§8.2; drawn without the + 0.5) | X - 0.5 | X (crisp) |
| map line and dots (§5; not through 0x420d90) | the computed point | point + 0.5 |
| text | whole pixel n, texture coordinates already shifted by half a texel (both axes by 0.5 / *width* of the font texture) | n (crisp) |
| plain rectangles (0x418470) | whole pixels | n |

**Text**: text without a scale (0x40e6f0) in a window of exactly 640x480 is point sampled, all other text bilinear (0x41f961), also one with a scale that happens to be 1: the first picture of a closing banner, and most names over network cars. In a font texture only the glyphs' own rectangles are white; everything between them is black and transparent, because
the white fill of 0x41e7f0 goes through 0x418470, which does nothing outside a scene. So scaled glyphs have a dark, nearly invisible outermost column (live: 1280x720 menus equal pixel for pixel only so).

Screens of 4:3 or narrower: x times W/640, y times H/480. Wider (plugin, `HUD=centered`, checked live at 1280x720): **uniform scale H/480 and the 640-wide layout centred**, `x = W/2 + (X - 320) H/480`, dials, map and the draft bar's clip
included. Exceptions:
- a polygon as wide as the screen is not squeezed: the strip behind `FINISH - nTH` (§8.4) goes from edge to edge (live);
- picture sizes are cut to whole pixels after scaling with W/640 and H/480 (a 49 high panel is 73, a 23 high digit 34 pixels at H = 720);
- the **boost cells** step by `trunc(6 W/640) + 1` pixels before the squeeze: 13 x 0.75 = 9.75 at 1280x720, not 10.5 (live: cells at 217, 227, 236.5 ..);
- text starts at a whole pixel before the squeeze.

Needles are rotated in layout space first, so they are never sheared (0x420d90 stretches the picture to square pixels, turns it and stretches it back, with the aspect 1.33333004).
The far edges of every picture are computed from the size of a texel, `k = (x1 - 0.5 - x0') / used * width; x1' = k * u + x0'`, and can be one unit in the last place nearer than x1 - 0.5.
The map line keeps its thickness in proportion: the plugin (`P:cab0`) multiplies the width of each point by the same factor as its x. The exe's own second layout set (wide = 1) is never used: 0x4a1e40 returns 1 with the plugin.

All float-to-int conversions truncate (x87 control word 0x1e7f: 53-bit, chop).

### 1.1 Colours (ARGB; set in 0x52ac10)

| name | value | | name | value |
|---|---|---|---|---|
| yellow `8fc2a4` | fffff987 | | dark `8fc2bc` | ff323232 |
| icon `8fc2a8` | ffcccccc | | blue `8fc2c0` | ff8bbaca |
| red `8fc2ac` | ff9b1734 | | grey `8fc2c4` | ffdcdcdc |
| black `8fc2b0` | ff000000 | | half grey `8fc2c8` | 80dcdcdc |
| orange `8fc2b4` | ffd3600e | | green `8fc2cc` | ff06ae06 |
| panel `8fc2b8` | 80000000 | | map blue `8fc2d0` | ff468ee7 |

Two shades of the boost bar's light: `595310` fff0c65f, `59530c` ffe19337.

### 1.2 Picture alignment (0x52df60, argument 1..11), w and h after scaling

| j | x0..x1 | y0..y1 | | j | x0..x1 | y0..y1 |
|---|---|---|---|---|---|---|
| 1 | x - w/2 .. x + w/2 | y - h .. y | | 7 | x - w/2 .. x + w/2 | y .. y + h |
| 2 | x .. x + w | y - h .. y | | 8 | x .. x + w | y .. y + h |
| 3 | x - w .. x | y - h .. y | | 9 | x - w .. x | y .. y + h |
| 4 | x - w/2 .. x + w/2 | y - h/2 .. y + h/2 | | 10 | **x + w .. x** (mirrored left-right) | y .. y + h |
| 5 | x .. x + w | y - h/2 .. y + h/2 | | 11 | **x .. x - w** (mirrored) | y .. y + h |
| 6 | x - w .. x | y - h/2 .. y + h/2 | | | | |

Text uses 1..9 with the same meaning, w = string width, h = line height.

### 1.3 Pictures (`GRAPHICS/HUD/<list>/graphics.pcg`; loader 0x52afc1; sizes measured)

| list | pictures (w x h) |
|---|---|
| NUMBERS | `0`..`9`, `N` 25x23; `R` 23x23; `slash` 19x23; `colon`, `fullstop` 9x23 |
| GENERIC | `start1` `start2` `start3` 80x80, `start0` (GO) 110x51; `turnrnd` 84x84; `air` `drift` `wspin` 32x32; `minus1` `plus1` 64x64; `speed` 32x32, `tcs` `abs` 16x16 (loaded, never drawn); `mirror` 148x43, `cheqflag` 256x141 (in the file, never loaded) |
| PANEL | `panpos` `panlap` `pantime` `pantarg` 173x49; `pantimer` 173x15; `panclip` 256x16; `panbst` 120x68; `panbst2` 120x48; `boostbit` 6x22; `bonpan` 256x256; `powover` 190x10; `colpan` 512x64 |
| REV | `needle` 73x121; `revc`, `revcn4 6 7 8 9 10` 128x256; `revb`, `revbn4 6 7 8 9 10` and `spd` 256x128 |
| MPH / KPH | `spdn90m`, `spdn140m`, `160m`, `180m`, `200m`, `240m` / `spdn140k`, `240k`, `280k`, `320k`, `320k`, `400k` 256x128 (one list, by the units setting) |
| REVM (split screen, instead of REV, MPH, KPH) | **`needlem` 6x164**, `spdm`, `spdmn4 6 7 8 9 10` **256x128**, in the places of `needle`, `revc`, `revcn..` |
| ATTRACT | `fordrace` 362x46 (asked for as `fordrace.psd`) |
| `3DDATA/MISC` list GENERIC_CAR | `MAP_TRACK` (line), `MAP_DOT`, 16x16 each |

### 1.4 Text

Fonts are the slots of `FONTS/fontbase.dat` (line heights 26, 23, 17, 20, 48, 13). The HUD uses **font 2** (17 px) everywhere, **font 3** (20 px) for the bonus word,
**font 1** (23 px) in the attract mode. One plain layer: no shadow, no outline (style 0 in 0x41f140).

Position (0x52c760): `px = X * W/640 + 0.5`, minus the width by alignment; then x and y are **truncated to whole pixels** (0x41f140). Right-aligned text ends exactly at X.
Widths (0x40e5e0): the sum of `left bearing + width + right bearing` and kerning of all glyphs, less the last glyph's trailing part. Font 2: POSITION 64, LAP 26, CAUGHT 55, `LAST 01:35.12` 108.
A glyph's quad starts at its left bearing, is one pixel wider than its bitmap (w + 1) and as high as it.

### 1.5 Numbers made of pictures (0x52c8f0)

A string of digits and codes drawn with the NUMBERS pictures. Codes change the state for the following characters and take no space: `>` large (scale 1), `<` small
(scale 0.615000010, also the state at the start), `L` grey (start), `D` blue, `X` red, `G` green. `/ . :` and `N R` are pictures; **a space is drawn as the picture `0`**.
Advance = `picture width * scale - 2`; total width W = sum of the advances. Height for alignment = the tallest picture unscaled, 23. Start x by alignment as text (centre: x - W/2, right: x - W),
top y (large) or as table 1.2; **all pictures hang from the same top line**, so small digits (14.145 high) stand level with the top of the large ones.
A picture is therefore 2 px wider than its advance, and right-aligned numbers stick out by 2 px.

## 2. Frame

`hud_draw_all` 0x52bcd0, once per drawn frame in the render sets that contain it (6 = race + HUD, 4 = demo). **While a replay plays (0x524680 == 3) it draws nothing at all**: the queued text is dropped and the message queue is drawn with argument 0,
which shows only items whose flag +0xe is set, and no code sets it (0x52d190 has no caller). Render set 3 (network pause) calls 0x52c480 = the same queue with argument 0: **also nothing**. The timers of the queue still run (0x52d1d0).
Two more switches exist and are always on in the shipped game: `[8fa770]` (whole HUD) and `[8fa778 + 4 p]` (player p), set to 1 at race start and restart. For every view (director; player p, layout L of §3):

1. The view's **camera group** decides. Group 9 (mirror) uses the group of the next active camera (+0x88); no camera of the shipped game is active with it. Group 7 (intro): skip the view.
2. Map position (§5) follows groups 1, 2, 3. A pending start message (§9.4) is turned into a banner.
3. One player: group 1 (bonnet): two dials (§4.2); groups 2, 3 (chase): tachometer (§4.1). Split screen: §4.3 for 1, 2, 3.
4. If the group is not 1, 2 or 3 (**look back 0xb, 0xc**, outro 0xa, TV 0xf, transition 0xd, ...): the queued text is dropped and nothing else is drawn. So holding "look back" hides the whole HUD except messages.
5. Turn-round sign (§6), map (§5), stunt counters (§7; single view only), the mode's panels (§8, callback `[8fa760]`), then the queued text and numbers of this view.

After all views: the message queue (§9), on top, whatever the camera group.
Within a view all pictures are drawn first, in call order, and all text and digits after them, in call order. Screens after the finish have no HUD (outro camera).
F9 of the plugin hides the HUD: 0x52bcd0 then does nothing at all (`P:1e80`), so no queued sound or speech is played, start messages wait, and nothing of §7 and §8 that counts while it is drawn goes on. In the attract demo (`[8fa764]`) only this is drawn: `fordrace` in grey at (32, 32) j8; text 0x187 "DEMO" font 1 grey, right-aligned at (608, 45);
text 0x245 "PRESS ANY KEY" font 1 grey, centred at x 320 with its bottom at y 440. Nothing blinks (live: 16 pictures over 11 s, the text always the same; `race-flow.md` §10 says it blinks, which is wrong).

## 3. Layout table (0x52a3d0; 0x124 bytes each; as used)

One player, and split screen p1 / p2 (top / bottom half). "+204" means the p2 value is p1's + 204.

| +off | what | x, y | p2 |
|---|---|---|---|
| 00 / 08 / 10 | position panel j8 / its text j9 / number j9 | (0, 36) / (166, 39) / (160, 58) | y +204 |
| 18 / 20 / 28 | lap panel j9 / text j8 / number j8 | (640, 36) / (473, 39) / (470, 58) | y +204 |
| 30 / 38 / 40 | clock panel j9 / text j8 / number j8 | (640, 36) / (470, 39) / (470, 58) | same as p1 |
| 48; 4c, 50, 54 | lap time rows, panels j9 | x 640; y 91, 108, 125 | y +204 |
| 58; 5c, 60, 64 | lap time rows, text j9 | x 604; y 91, 108, 125 | y +204 |
| 68, 6c | boost / clean panel j8 | (0, 91) | y +204 |
| 70; 74, 78 | boost cells: x; y of the rows | x 38; y 96, 120 | y +204 |
| 7c, 80 | word BOOST under two rows | (37, 142) | y +204 |
| 84, 88 / 8c, 90 | draft bar back / bar | (0, 125) / (37, 128) | y +204 |
| 94, 98 / 9c, a0 | list panel / list text, first row | (0, 108) / (36, 108) | y +204 |
| a4; a8, ac | banner centre x; y of panel, of text | 320; 120, 122 | 320; 324, 326 |
| b0 / b8 / c0 / c8 | split dial: gear / speed / dial / needle | (595,204) (581,222) (679,286) (603,324) | (595,416) (581,434) (679,490) (603,528) |
| d0 / d8 / e0 | target panel j8 / text j9 / number j9 | (0, 36) / (170, 39) / (165, 58) | same |
| e8, ec | turn-round sign, centre | (320, 160); split p1 (320, 120) | (320, 360) |
| f0 / f8 | name line panel / text | (0, 91) / (36, 91) | y +204 |
| 100 / 108,104 | second line panel / text | (0, 108) / (36, 108) | y +204 |
| 10c.. | stunt rows, x 480 | y 156, 185, 214 | - |

## 4. Speedometer and tachometer

`rpm` = model +0x8c, `maxrpm` = the car's ENGDATA MAX_RPM (+0x30), `v` = car +0xd4 in m/s.
Shown speed = trunc(v * 3600 * 0.00100000005) km/h or trunc(v * 3600 * 0.000621504034) mph, format `D%3d` (small, blue): a space is drawn as `0`, so 70 shows as `070` (seen live). Units: profile option (1 km/h, 2 mph), read at race load and again after UI pages (0x49e020, from the module handler 0x49cbb0), set by 0x52d8c0. There is no unit text.

**Needle** 0x52e290(x, y, value, max, start, sweep): `f = clamp(value / max * sweep + start, start, start + sweep)`, angle `a = 3.14159274 * f`. The picture `needle` hangs from the
pivot: unrotated quad x - w/2 .. x + w/2, y .. y + h (`needle` 73x121, `needlem` 6x164), moved by the usual half pixel to the left and up; rotated about (x, y), **which is not moved by it**
(so in Direct3D 9 coordinates the picture hangs from a point half a pixel left of and above the one it turns about), so that a point (dx, dy) goes to `(dx cos a - dy sin a, dx sin a + dy cos a)`: 0 points down, growing clockwise. Colour grey. No damping: the
needle shows the model's rpm of this frame.

**Dial number** by `maxrpm`: <= 4000 -> 4, <= 6000 -> 6, <= 7000 -> 7, <= 8000 -> 8, <= 9000 -> 9, else 10. The needle uses `maxrpm`, not the dial's number (a 7500 rpm car has the 8 dial and reads high).

### 4.1 Chase views (0x52bf90)

1. `revc`, then `revcnN`, both grey, j3 at (627, 466): 499..627 x 210..466.
2. Needle pivot (627, 350), rpm / maxrpm, start 0.239999995, sweep 0.680000007.
3. Speed `D%3d` centred (j4) at (576, 365); gear centred at (576, 341).

### 4.2 Bonnet view (0x52c0e0)

1. `revb`, `revbnN` grey, j4 at (190, 425). Needle pivot (190, 491), start 0.660000026, sweep 0.670000017.
2. `spd` and the car's speed face, j4 at (450, 425). Needle pivot (450, 491), same start and sweep, value = speed in the unit, max = the face's top.
3. Gear centred at (190, 432); speed `D%3d` centred at (450, 432).

Speed face (0x52db80): `t = trunc(topspeed + 5)` mph, or `trunc((topspeed + 5) * 1.60934401)` km/h, topspeed = CARDATA CAR_APPROXIMATE_TOP_SPEED; the first face i with `t <= top[i]`:
mph 90, 140, 160, 180, 200, 240; km/h 140, 240, 280, 320, 320, 400 (face 4 and 3 have the same picture; face 4 is never chosen). Above the last top (the one 240 mph car, mph only) the original reads one entry before the table:
it draws the `plus1` picture (64x64) in the middle of the dial and the needle against max 0 (stands at the end while moving). A bug; copy it or use face 5.

### 4.3 Split screen (0x52c270), all three views

`spdm` + `spdmnN` (REVM list) j3 at L+c0 = 423..679 x 158..286 (p1), so 39 units hang over the right edge; needle `needlem` pivot L+c8, start 0.714999974, sweep 0.280999988; gear centred at L+b0, speed centred at L+b8.

Gear (0x52e750): > 0: `D%d`; 0: `DN`; -1: `DR` (blue).

## 5. Track map

Only with one human in the race and the option TRACK MAP on. Built at load (0x52f330), n = number of line points of the track (`[8f9e30]+0x94`), P[i] = position (+0, x y z, stride 16):

```
step = n / 127 + 1;  Q = P[0], P[step], P[2 step] ... (index < n), then P[0] again
s0 = 13.1999998 / |P[1] - P[0]| ;  k = s0 * 0.075000003 ;  box of (x k, -z k) over Q without Q[1]
s = s0 * 100 / max(box width, box height) ;  k = s * 0.075000003 ;  c = centre of the box for this k
screen = (mx + x k - cx,  my - z k - cy)              the longer side is 100 units; +x right, +z up
```
The box leaves out the second point: 0x52f640 counts on twice after the first one (0x52f6b9, 0x52f6ed). On PACBR that point is the outermost one in x, and the map is 100.14 units wide.
(mx, my) = (85, 390) in the chase views, **(85, 310) in the bonnet view**: it is built with (0, 0) and 0x52f740 moves the finished points in pixels, which leaves small rounding errors that depend on the changes of view; it jumps when the group changes among 1, 2, 3 and keeps its place otherwise.

Draw (0x52f8b0): 1. closed polyline through Q with texture `MAP_TRACK`, white, 8 units wide (4 to each side), in strips of at most 47 points that share their end points.
All strips go into one buffer and out as **one** triangle strip (0x415560, 0x41df50): two more triangles join the last pair of points of a strip with the first pair of the next (live).
Strip (0x41a300, a triangle strip): at each point `d = normalise(normalise(P - previous) + normalise(next - P))` (pixels), at the two ends of a **strip** only the one segment (so also where two strips meet, and at the start line: no join there);
vertices `P + 4 (-d.y, d.x)` with u = 0 and `P + 4 (d.y, -d.x)` with u = 1. No mitre lengthening: bends get thinner. **v is 0 everywhere**: only the first texel row is seen, across the line. Bilinear, no mipmaps, alpha blended.
The strips are **one** strip for Direct3D: 0x415560 appends corners and indices to the same buffer (0x5b6664, at most 377 corners), which is drawn when something else comes. So two more triangles, (a0, a1, b0) and (b0, a1, b1), join the last pair of a strip
to the first pair of the next and are drawn over their ends: a slightly brighter joint, at the 47th and 93rd point (live, and `render-effects-2d_draws.py flat`).
0x41a300 sets blending, filters and texture stages without emptying the buffer of what was drawn before; in the game that is always a blended picture, to which it makes no difference.
2. `MAP_DOT` 12x12, colour b4dcdcdc, centred on Q[0] (start line). 3. every other car in list order: `MAP_DOT` 10x10, b4468ee7; not when it is out (+0x1f4 == -2) or hidden.
4. the viewer's car: 12x12, b49b1734 (red). Cars use their real position (car +0x44 x, +0x4c z), not their lap position; with FR3AddOns the one that the picture shows (`addons-plugin.md` 3).

Vector (JAPBF: n 327, step 3, 110 points): s 0.9065079, c (-42.876175, -32.491268); Q[0..2] -> (63.489, 394.317), (64.817, 396.750), (65.764, 399.347); car at (-896.45593, 263.30023) -> (66.928, 404.590).

## 6. Turn-round sign (0x52e390), all modes, each frame, no delay

Shown when both hold: `|lateral offset| - 0.5 * track width[segment] < 25` and `dot(line direction, car forward) < -0.2` (double -0.2). The line direction is taken at
`u = a + b` (a, b = lap position now and before), halved when |a - b| < 0.1, then `-1` while > 1.
Picture `turnrnd`, centred at L+e8 = (320, 160), colour 80dcdcdc. No text, no sound, no speed condition. The car's forward (+0x34) is that of the picture (`addons-plugin.md` 3).

## 7. Drift, jump and wheelspin counters (0x52e950)

Race state 3 only, one view only, cars with control type 5. Three independent rows with the same machine; running value r, race best b, last result l, timer t (model offsets):

All values start at 0 in each race (0x5141a1), so b is this race's best.

| row | y | icon | r, b, l, t | counts while | adds | shown from | cap | unit |
|---|---|---|---|---|---|---|---|---|
| drift | 156 | `drift` | 10c 110 114 118 | flag 2 of +0xfd (body slip > 10 degrees above 8.94 m/s) and body contact flags +0x20 == 1 (nothing near) | speed (+0xe4) * dt | 50 | 999 | m / ft |
| air | 185 | `air` | 12c 130 134 138 | both driven wheels airborne (0x5121a0 == 2) | abs(dot(velocity, car forward)) * dt | 10 | 999 | m / ft |
| spin | 214 | `wspin` | 11c 120 124 128 | (the car has no traction control and flag 2 is clear and throttle +0x30 > 0.25 and 0x5121a0 == 1 and gear <= 2 and contact flags == 1) | dt | 1 | 99 | s |

Each frame, while counting: if r >= threshold: panel + icon + text `r` in yellow (`%0.0f%s`, spin `%0.1f%s`); then r += add (0..cap), l = r, t = 3.
Otherwise: t -= dt; if t < 2: r = 0 (so an interruption shorter than 1 s continues the count) and the text colour becomes grey; if l >= threshold: if l > b: b = l and it is stored in the profile (even when the stored one is higher: `save-profile.md` §5); if t > 0: panel + icon + text
`l (b)`: `%0.0f%s (%0.0f%s)`, spin `%0.1f%s (%0.1f%s)`: yellow during the first second, grey for two more.
Units: metres with text 0x308 "m"; mph users feet (x 3.28083992) with 0x303 "ft"; 0x599 "s".
Panel `pantimer` j5 at (480, y), panel colour; icon j5 at (464, y), icon colour ffcccccc; text left-middle (j5) at (496, y + 1).
If the car has traction control the whole spin row is skipped, its last result included.
**Rounding** (the original's own 0x401b80 run in the emulator): decimal, **halves away from zero**, not to even: 62.5 -> `63`, 64.5 -> `65`, 0.5 -> `1`, 3.25 -> `3.3`; 3.05 (single 3.04999995) -> `3.0`.
Vectors: 63 m, best 80: `207ft (262ft)`; 3.15 s, best 4.0: `3.2s (4.0s)`.

## 8. Panels of the modes

`P(j, pos)` = panel picture in panel colour. All text font 2 grey. Text ids with English texts.

**8.1 Building blocks**

| function | draws |
|---|---|
| place 0x52fb00(text, n, max, warn) | `panpos`; text right-aligned at (166, 39); number at (160, 58) j9: `>n<D/max`, with `X` in front when warn. n is limited to 0..max. n large grey (red), `/max` small blue |
| count 0x52fbb0(text, n) | as above, number `<n`: small, grey; at 0 `G<0`: green |
| lap 0x52fc60(text, n, max) | `panlap` j9 at (640, 36); text at (473, 39); number `>n<D/max` at (470, 58) j8. n is limited to 0..max |
| times 0x52fd00(cur, last, best) | up to three rows without gaps (y 91, 108, 125): `pantimer` j9 at (640, y), text right-aligned at (604, y): text 0x300 "LAP" when cur >= 0; 0x30b "LAST" when last > 0; 0x2fd "BEST" when best > 0; each `NAME mm:ss.cc`. **Split screen: only the LAP row** |
| clock 0x5306d0(text, t, warn) | `pantime` j9 at (640, 36); text at (470, 39); `>mm:ss<.cc` at (470, 58): blue; red when warn and t < 10 |
| target 0x530950(t) | `pantarg` (0, 36); text 0x310 "TARGET" right-aligned at (170, 39); `>mm:ss<.cc` blue, right-aligned at (165, 58) |
| attempt 0x530870(n, max) | `pantimer` j8 at (0, 87); text 0x2fc `ATTEMPT n/max` right-aligned at (170, 87) |
| line 1 / line 2 0x5308f0, 0x530570 | `panclip` j10 (mirrored, 0..256) at (0, 91) / (0, 108); text at (36, same y) |
| draft bar 0x5305d0(v, max) | `panclip` j10 at (0, 125); r = clamp(v / max, 0, 1); if r > 0, at least 0.02: `powover` in red at (37, 128), clipped to x 37..37 + 190 r, y 128..138 |
| clean 0x530a20(n) | `panbst` (0, 91); 0x323 "CLEAN" and 0x324 "OVERTAKE" right-aligned at (115, 94) and (115, 109); number `>n` blue, right-aligned at (115, 128) |

Time split (0x52dd90, 0x52de60): `c = trunc(t * 100)` (t single, product exact), minutes c / 6000, seconds, hundredths; `%02d:%02d.%02d`; negative times get `-` in front.
Vectors: 0.01 -> 00:00.00; 0.29 -> 00:00.28; 1.15 -> 00:01.14; 83.456 -> 01:23.45; 59.999 -> 00:59.99; 6000.5 -> 100:00.50; -3.21 -> -00:03.21.

**8.2 Boost cells.** Ten `boostbit`, x = 38 + 7 i, y 96 (upper) and 120 (lower); half a pixel left of and above other pictures (§1), step at other resolutions: §1.

RACING_BOOST 0x52ff40(value, max, boosts, refill): `panbst` (0, 91); below the rows text 0x32c "BOOST" at (37, 142). `s = value / max * 10`, n = trunc(s).
- refill = 0 (value = burn time left, max 7): boosts 2: both rows orange. boosts 1: lower row orange, upper row animated. boosts 0: upper row dark, lower row animated.
  Animated: dark if value <= 0 or i > n; else orange, with a light at `h = trunc(frac(s) * 10) - 10 + n`: cell h yellow, h + 1 `595310`, h + 2 `59530c`. The light runs from right to left once per tenth of the burn (0.7 s).
  (`i <= n` is lit, so 3.4 s shows 5 cells.) With boosts 1 and no burn the upper row is dark.
- refill = 1 (value 0..1, max 1): both rows filled up to n; cell n yellow, n - 1 `595310`, n - 2 `59530c`, the rest orange, i > n dark.

RACELINE 0x530280(value, 5, pulse, state): `panbst2` (0, 91), one row at y 96, text 0x1f3 "BOOST" at (37, 120).
States: 1 (ready): i <= n orange. 2 (burning): the running light as above. 3 (empty): all dark. 4 (charging): i <= n orange, and cell n fades orange -> yellow per channel
`trunc(orange + (yellow - orange) * pulse)`, pulse = frac(2 * charge). Dark beyond n or when value <= 0. Vector: charge 2.6, state 4: cell 5 = ffdb7e26; 4.9: cell 9 = fff6da6e.

**8.3 Per mode** (callback; draw order as listed)

| mode | HUD |
|---|---|
| RACING, BOOST 0x4f4260 | place(0x30a "POSITION", pos, cars); lap(0x306 "LAP", clamp(lap, 1, laps), laps); times(lap, last, best); BOOST: cells(burn, 7, boosts, 0), or during the refill cells(r, 1, 2, 1) and then r += dt; at r = 1 the refill ends (r = 0) with speech 2; two humans, one finished: finish line (8.4) |
| ELIMINATION 0x4f2c10 | lap(n, 3) (n = 0 before the first crossing shows `0/3`: not raised to 1, unlike RACING, DUEL, RACELINE); if pos <= left: place(pos, left, warn = left - pos < 2, but not when left == 2 and pos == 1); times; then a due name list (§9.3) |
| DUEL 0x4f2620 | place(min(pos, s + 1), s + 1, warn = pos > 1); lap(clamp(n, 1, 3), 3); times; due list of new opponents |
| OVERTAKE 0x4f35f0 | place(0x2ff "CAUGHT", count, needed); clean(streak); clock(0x32e "REMAINING", t, 1) |
| DRAFTING 0x4f21b0 | count(0x2fe "VEHICLES LEFT", 5 - caught); line 1 = the target car's name; line 2 = distance; draft bar(v, 4); clock(REMAINING, t, 1) |
| RACELINE 0x4f3d10 | place; lap; times; charge cells |
| RELAY 0x4f51d0 | lap(n, laps), also from 0; if the change-over is open: draft bar(v, 4); place(clamp(pos, 1, 2), 2); times; finish line; if change-over time > 0: line 2 = 0x319 "CHANGE NOW" + " " + mm:ss.cc |
| DRIVING_SKILLS 0x4f61f0 | place(0x304 "GATES", passed, passed + missed + hit); clock(REMAINING, t, 1); flying +1 |
| SECONDS_OUT 0x4f57e0 | count(0x485 "TOKENS NEEDED", left); clock(REMAINING, t, 1); flying -1 / +1 |
| TIMEATTACK 0x4f68a0 | target; attempt(lap, laps); clock(0x311 "TIME", current lap, no warning); times(-1, last, best): LAST and BEST only |
| network 0x4f71c0 | place(pos, members who race or have finished (0x8e1770)); lap; times; nothing at all when the own car has finished (+0x1f4 == 1) |

DRAFTING's distance (0x4f0f10) is written once per second (timer 1.0; after a change of the unit in the pause menu the old text stays until then): `AHEAD 476ft` / `BEHIND 12ft`: text 0x315 / 0x316, a space, trunc(value), "m" or "ft" (formula: modes-special §3).
Flying sprites: modes-special §7.1; centre x 320, y 71.04 (0.148 of the height), half size 32 x scale. They do not wait for the text queue: they are drawn with the pictures.

**8.4 Finish line, two players** (0x530b90): `FINISH - n` + ST / ND / RD / TH (texts 0x201, 0x2cd, 0x2cb, 0x2cc, else 0x2ce), font 3 grey, centred at (320, 120) / (320, 360), on a plain rectangle
x 0..640 (the full screen width on wide screens too, §1), y 110..130 / 350..370 in panel colour, for the human who is done.

## 9. Messages (the overlay queue)

### 9.1 Machine

Items of 0x60 bytes (80 of them) in two lists: pictures `8fbb2c`, text `8fbb28`. New items go to the **front**; drawing: first the picture list, then the text list, each from the front. An item is a chain of steps; a step has a duration D and time left `left`.
Per race tick (0x52d1d0, tick_dt, not while the race is frozen): left -= dt; when left <= 0 the step's callback runs and the next step starts at its full D (no carry-over); no next step: gone.
The next step goes to the **end** of its list; when several steps end in the same tick their successors are appended in reverse order (so rows of a name list swap their drawing order at every step). The picture list is updated before the text list, so text added by a picture's
callback already loses this tick's dt.
On its first draw a step plays its sound (0x51ce20) and its speech (0x51d600). With p = (D - left) / D:

- position = pos + offset * left / D (an entry slide ends at pos);
- picture scale x = x0 + dx p, y = y0 + dy p; text scale = the larger of the two, about the anchor point (glyphs scaled around it);
- fade in (if set): alpha * (D - left) / 0.1 during the first 0.1 s; fade out: alpha * left / 0.1 during the last 0.1 s; truncated;
- flash (if set): colour A when trunc(10 left) is odd, B when even. A fade during a flash uses the **alpha of the step's own colour**, not of A or B: a panel (own alpha 80) flashing at alpha ff jumps to 7f when the last 0.1 s begins and fades from there.

In split screen a message uses the layout that was set last: ELIMINATION and RELAY banners select the player's half first (0x52d810), and so does the HUD pass for start messages and name lists.
The views are drawn from the last player to the first, so between two pictures it is the layout of player 1.

Queued messages do not wait for each other: two banners at once overlap.

### 9.2 Countdown (0x531670)

`start3`, `start2`, `start1`, `start0` one after the other, yellow, anchored at the middle of the bottom edge (j1), x 320. Each picture:

| step | D | bottom y | scale y | sound |
|---|---|---|---|---|
| drop | 0.15 | 260 - 300 left/D | 1 | speech 0x68, 0x69, 0x67, 0x66 (3, 2, 1, GO) at the start |
| squash | 0.05 | 290 - 30 left/D | 1 -> 0.25 | 6 |
| rebound | 0.05 | 260 + 30 left/D | 0.25 -> 1.25 | 6; for `start0` 7, and **its end releases the cars** (0x4ecb50) |
| settle | 0.05 | 260 | 1.25 -> 1 | |
| hold | 0.6 | 260 | 1, fade out in the last 0.1 s | |

0.9 s per picture, 3.6 s in all; release at 2.95 s after the queueing (tick quantisation: `race-flow.md`). At 60 Hz: i = 0 `start3` at y -120..-40, i = 9 180..260, i = 12 270..290, i = 15 160..260, i = 18 180..260.

### 9.3 Name lists

Rows 17 units apart from y 108 (split p2: 312), `panclip` 256 wide mirrored (0..256), text at x 36 = the car's name. Sound 0xe when they come in (first row) and when they go.

- **Eliminated** 0x530cf0 (k cars, worst last): row i slides in from the left in 0.33333 s, offset -(256 + 42.66752 i) for panel **and** text (text offset 36 less). Then 3 s. Rows that stay (i < k - 1; with k > 2: i < k - 2) are grey on panel colour, for 2 s more; at the end the **panel** fades out, the text goes at once (0x530ec3 sets the fade of the panel a second time instead of that of the text). The second sound 0xe belongs to row 0's 2 s step: none when row 0 itself is out (k = 1).
  The rows of the cars that are out: the panel flashes red (odd) / yellow (even), text black, for 3 s; then grey on panel colour they slide out to the left in 0.25 s.
  In split screen the callback queues this list once per view, in each half's own place (p2: y + 204), both from the left. The mirrored version 0x530f50 (from the right, `panclip` j9 at x 640, text right-aligned at 604) is chosen only when 0x4a1e40 != 1,
  which never happens with the plugin: **do not port it**.
- **Beaten** (DUEL) 0x5311b0: slides as above, but the text moves rigidly with its panel; speech 0x4e (one or two rows) or 0x4f. Row 0 (the player) stays grey; the others flash red / yellow 3 s, black text, then slide out left in 0.25 s. Then row 0 moves down by 17 k units in 0.25 s and
  its callback 0x4f2700 requests the list of new opponents at the end of the move; it stays 3.33333 s more and fades out.
  In a split screen DUEL the list of new opponents stands in the half of the player whose view is drawn first after the request: player 2's, below; that of the beaten ones in player 1's.
- **New opponents** 0x5314b0: slides in 0.33333 s, speech 0x4d, then all rows flash green (odd) / yellow (even) with black text for 3 s, panel fading out at the end, text gone at once.

### 9.4 Banner 0x531e70(text), two-line banner 0x532090(a, b)

Text font 2 grey, centred (j4) at (320, 122); behind it `colpan` in panel colour, centred at (320, 120), scale y 1, scale x `w / (512 * 0.779999971) + 0.0500000007` (w = text width).
Open 0.25 s: panel grows from 0 in x and y, text scale 0 -> 1, fade in; 1.5 s; close 0.25 s: reversed, fade out. In DRAFTING and RELAY (modes 6, 8) panel and text are 50 lower.
Two lines: w of the wider line, panel scale y 1.5; line a centred with its bottom at y 122 (j1), line b with its top at 122 (j7); only in DRAFTING 60 lower. TIMEATTACK's `UNLUCKY... KEEP TRYING!` has the difference to the target as second line, `+%02d:%02d.%02d` (0x4f0de0).

Used for: COLLISION PENALTY..., OUT OF TIME!, ELIMINATED!, the relay lines, UNLUCKY / NEW LAP RECORD / TIME EXTENSION (two lines), and the **start messages** in every mode: 0x32f "SUPER START!!!", 0x330 "GOOD START!",
0x331 "OVER REVS...", 0x332 "SHORT REVS..." (requested by 0x50cef0 through 0x52d970, shown on the next HUD frame of that player; in split screen in his half).

### 9.5 Bonus 0x531b70(word, follow)

`bonpan` 256x256 in panel colour, anchored bottom centre at x 320; the word in font 3 grey, centred, 45 above the panel's bottom (middle at y).

| step | D | panel bottom y | word y | |
|---|---|---|---|---|
| in | 0.33333 | 105 - 105 left/D | 60 - 105 left/D | |
| up | 0.1 | 95 + 10 left/D | 50 + 10 left/D | end: `follow` |
| hold | 5 | 95 | 50 | word flashes grey (odd) / yellow (even) |
| down | 0.1 | 105 - 10 left/D | 60 - 10 left/D | |
| out | 0.33 | 0 + 105 left/D | -45 + 105 left/D | |

`follow` adds two lines for 5 s with both fades, font 2, centred at x 320: at y 70 blue 0x321 "OVERTAKE BONUS" (0x531d30) or 0x32b "CLEAN SECTION" (0x531dd0); at y 85 grey `+5 SECONDS` / `+3 SECONDS` (`+%d ` + 0x322). Total 5.87 s.

## 10. Options that change the HUD

TRACK MAP on/off (map), SPEED UNITS (speed, faces, feet), camera view (dials, map place), traction control (no spin row; the shipped game never turns it on), F9.

## 11. Mode start and end

`hud_reset` 0x52b660 at a restart empties text, queue and start messages. The map stays as it is, with its place (0x49f6e9; 0x52ae90 runs only when a race is loaded, and zeroes 0x8fa760..0x8fbb3f first). Pausing (render set 2) removes the HUD and freezes the queue; the pause overlay is the menu system's (`ui-career.md` §7).
After the finish the outro camera hides all panels at once; queued messages go on.

## 12. Screenshots

`artifacts/reference/work/hud/shots/640x480` and `1280x720`: chase, bonnet, countdown, one per mode panel set (mode HUDs forced by writing `[8fa760]` and the mode's variables during a RACING race, so background and positions are of that race), start message, pause. In the 1280x720 set the files `mode_*`, `view2/3`, `group12` show a TV camera without HUD; use
`work/hud-check/1280x720` instead: boost, draft, finish, bonnet dials (`stunt.png`).

## 13. Vectors and comparison

**`probes/hud_dump.py`** runs the original's HUD in the emulator and records what reaches Direct3D: the vertices of each quad behind 0x420d90 (Direct3D 9 coordinates, before the squeeze of wide screens), texts, lines, fills, clips, all as bits,
with sounds, speech, callbacks and stored bests. The port equals all of it in every bit (`fr3-ui/tests/hud.rs`, `hud_races.rs`):

- **5760 random states** (360 in the crate, 5400 more by `HUD_SCENES`; about 130000 primitives): all 11 modes and the network HUD, camera groups 1, 2, 3, 7, a, b, c, f, both halves of a split screen, km/h and mph, demo, replay, eight screen sizes from 640x480 to 2560x1080;
  also what the drawing changes in the race, start messages left over, bests for the profile.
- **All messages tick by tick** (40 runs, 10582 primitives): every kind of §9 with one to six rows, in both halves, in DRAFTING and RELAY, at four other screen sizes, and five of them at once.
- **13 whole races with their HUD in every tick**, made and run by the port, a pilot's controls repeated, by a digest of each list and all sounds of rules and HUD (65870 ticks): RACING_BOOST and ELIMINATION on a split screen, ELIMINATION, DUEL, TIMEATTACK, OVERTAKE, DRAFTING,
  RACELINE, RELAY of two humans, DRIVING_SKILLS, SECONDS_OUT with one and with two humans, and the attract demo (9000 ticks). Four of them are in the crate, others can be named in `HUD_RACES`.
- `hud_vectors.json`, 33 of its 34 scenes (not the exe's own wide layout).

- **Unusual states** (`--wild`, 2600 lists, 144 in the crate): track PACBR, numbers at the limits, map lines of 3 to 500 points of any shape, up to six changes of the view before the picture, a mirror as the active camera.
- **Finished pictures** (`probes/hud_live.py`, `fr3-render/tests/hud_pictures.rs`): 156 pictures of the running original on a plain background, 96 of random states and 60 of messages (all kinds, both halves), at 640x480, 1024x768 and 1280x720, on
  PACBR, TMONZA and DTOWN1F: the port's HUD and renderer give every pixel within 2 of 255. 34 of them are in the crate.

In the lists wide screens are compared before the plugin's squeeze (§1), except for the flying sprites, which the emulator squeezes too; the pictures have it.

`probes/hud_vectors.json` is older and rounded to 4 decimals: `scenes[name]` = list of primitives in draw order; `timelines[kind]` = `[t, events, primitives]` at dt 1/60 (every frame for the countdown, every 5th for the others; events are the sounds, speech and callbacks since the last entry).
Regenerate with `hud_scenes.py --json`. Primitives:

| kind | fields |
|---|---|
| pic | name, x0, y0, x1, y1 as given to 0x420d90 (subtract 0.5 from all four for D3D9 vertices; **use them as they are** with pixel centres at .5, §1), colour, and for needles pivot x, y (not to be moved, §4), angle, aspect |
| text | string, x, y (truncate), `font`, slot, colour, optional `scale` s `about` x y |
| fill | x0, y0, x1, y1, colour (map dots; D3D9 vertices: add 0.5 with pixel centres at .5; the same for `line`) |
| line | point count, points, colour (map outline) |
| clip | x0, y0, x1, y1 |
| rect | x0, y0, x1, y1, colour (whole pixels) |

In the vectors the word RANGE stands for a text without meaning (banner2 test). Picture names are the entry names of the `.pcg` files. The split-screen scenes were run with one human in the race, so they also contain the map, which a real split-screen race does not draw.

| input | output |
|---|---|
| chase, rpm 7867.126, max 10000 | needle angle 2.434623 |
| bonnet, same rpm | 3.729377 |
| bonnet, 46.867332 m/s, face 160 mph | 3.452950, text 104 |
| split, same rpm | 2.940739 |
| 10 m/s | 36.0000017 km/h, 22.3741452 mph |
| POSITION 4/6 | `4` 113.94..138.94 x 58..81; `/` 136.94..148.625 x 58..72.145; `6` 146.625..162 |

## 14. Not determined

- The plugin sets a flag around the bonnet dials (`P:1950`), read by its HUD code for `HUD=edges`; at 1280x720 with the shipped ini they follow the normal rule (live).
- Seen live in made-up states only: the network HUD, the name lists and the bonus message (pictures of §13). In a real race: split screen (ELIMINATION on OVAL1F, both halves, and GO! in the middle).
- Answered since: the counters kept inside the HUD's draw code (drift, air, spin, boost refill, drafting distance timer) add tick_dt per draw, and during a drawn frame the plugin sets tick_dt to the time of the steps made since the last drawn frame, 0 if none (`addons-plugin.md` §3).
  They run at the right speed: advance them by the step time, once per step.
- Glyph bitmaps, kerning table and shades: the font files' document.
