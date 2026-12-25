# Track line, progress, lap line, grid, positions, wrong way, ghost car

Sources: `ai_track\ai_track.c` 0x527b10..0x52a1c0, `entity\trigs\trigs.c` 0x4ef490..0x4efa00, car update 0x4dfe50, progress 0x4d2770, ghost 0x4e1930..0x4e2e10.
Evidence tags: CODE = read in the machine code, EMU = original function run by `emu.py`, LIVE = read from the running game. Arithmetic: x87 at 53 bits, round toward zero, every store truncated (control word 0x1e7f, `PORT.md` "Numbers"); the JAPBF tables of sections 2 and 3 and the grid values were made with it.
Probes (all in `scripts/reference/probes/`): `track-progress_vectors.py` (all EMU tables here), `track-progress_tracks.py` (data survey), `track-progress_live.py` (LIVE grid, line, wrong way), `track-progress_ghost.py`, `track-progress_ghost_live.py` (LIVE time attack).
Related: `modes-standard.md` (events, laps), `modes-special.md` (gates, relay, recycled cars), `ai-driver.md` (camber, steering points), `collision.md` (ground query 0x4676b0), `hud.md` (map, sign), `race-flow.md` (tick order).

**Correction to `modes-standard.md` §4:** the lap trigger is at **u = 1.0** (a lap fraction, = the start line), not 1.0 m past the line. 0x49f5aa pushes 1.0 as INTERPOLANT; the trigger in the snapshot holds (type 4, u 1.0); EMU below.

## 0. What does not exist
- No sectors, split times or checkpoints. `CHECKPOINT!` in the language file is unused text (HILLCLIMB).
- No point-to-point track. All 126 line files are closed loops (last point to first = one spacing, worst file ICEAF 0.68 of it). 125 are in TRACKS.DAT; `OVAL1.DAT` is not listed.
- No cut-track rule, off-track penalty, or progress validation other than §3. The only rescue is the automatic reset of an **overturned** car (below); a car stuck, off the road or driving backwards is left alone. There is no reset key (0x512760 has no caller, `collision.md` §11).
- Overturned car (condition and blinking: `collision.md` §11; placing: CODE 0x5127b0 -> 0x512810 -> 0x50b1f0): total is **kept**, u = wrap01(total), node(u), prev total = total, prev u = u, so the reset never makes a lap event. Position = at_offset(u, **0**) = the road **centre** (not the racing line), heading = **forward(u)** (centre line; not the grid's 15 m racing-line direction), speed 0. The live reset in `collision.md` fits: (-956.10, 427.51) lies on the centre line, 1.9 m before P[326], and the racing line is 2.7 m away.
- No pit lanes: no shipped line file has PITLANE or GARAGE tags; the code that samples them (0x528550, 0x528610, 0x529730, 0x529810, 0x529a00) has no outside caller.
- Direction: F and R are separate track records with separate line, gate, cone, bonus files. Nothing is mirrored or reversed at run time. TRACKS.DAT `:REVERSE` (record +0x3c) is not read by the line loader, progress, trigger or grid code.
- Never read in game code found by the scan (CODE): `TRACK_EDGE_MODIFIER` (+0x84), `FLYING_LAP_START_INTERPOLANT` (+0x88), `REVERSE_FLAG` (+0xa4). The track pointer is stored only at 0x8f9e30 and never handed on: a linear scan of every instruction after each of its 130-odd loads found no store to other memory, return value or argument that is the pointer itself, so there is no read through a copy. In particular the TIMEATTACK start is -450 m (-375 m on JAPCF), not the flying-lap value.

## 1. Line file and its struct
`DATA\ASCII\TRACKS\<track>.DAT` (`<track>` = the race's track name); when missing, `ai_dflt` in the place of `TRACKS\<track>` (0x5283c0). Current track pointer `[0x8f9e30]`.
Token order inside the file is free. 12 numbers a point, in this order; the file's y is read and thrown away.

| off | content | from |
|---|---|---|
| +0x00 | centre points P[i], vec4 (x, y, z, 0) | 1, -, 3. **y = ground height at (x, z)** (0x4676b0, with the query cache 0x897140 that all callers without their own share: where there is no ground, the height is that of the query before) |
| +0x04 | side vectors S[i], vec4, normalised | 4..6 |
| +0x08 | tangents, vec4, normalised (AI only, never used for progress) | 7..9 |
| +0x28 | road width w[i], **full** width, m | 10 |
| +0x2c | racing line offset o[i], m along S | 11 |
| +0x30 | radius r[i], m (last := first, 0x52848a) | 12 |
| +0x34 | camber angle, computed (0x529e10, `ai-driver.md` 3; the same shared cache, right edge before left: both edges off the ground give 0, as on DESA nodes 181, 190, 191, 217, 218; an edge at height -0 gives the camber -0) | |
| +0x24 | node position `u[i] = (1 / n) * i` | |
| +0x40 / +0x44 | spacing = length / n ; n as float | |
| +0x48 / +0x4c | length, m ; 1 / length | RACING_LINE_LENGTH |
| +0x84, +0x88 | EDGE_MODIFIER, FLYING_LAP_START | |
| +0x94 | n, number of points | NUM_RACING_LINE_POINTS |
| +0xa4 | 1 - 2 * REVERSE_FLAG | |
| +0x0c/+0x38/+0x98/+0x50 | pit points, u, count, length (unused) | |
| +0x10/+0x3c/+0x9c/+0x58 | garage points, u, count, length (unused) | |

Forward = (S.z, S.y, -S.x), so S = (-forward.z, 0, forward.x). Positive lateral = along S. Never re-derive or flip the sign from the curve. Length is the file's value, not the sum of chords.

## 2. Sampling
u is a lap fraction. `wrap01(x)` 0x42b070: while x >= 1 subtract 1; while x < 0 add 1. The result can be exactly 1.0: a negative x smaller than about 3e-8 rounds up (EMU -1e-9 -> 1, -3e-8 -> 0.99999994); node(1.0) = n - 1.

- The functions below get the node as an argument and do not look it up. All callers pass node(u), but the camber takes max(k - 1, 0) and progress (section 3) the stored node, which need not be node(u): the cones and tokens of the modes keep node 0 from their creation until they are hit (90 cones of the JAPBF gates).
- `node(u)` 0x5284d0: i = n - 1 if u >= u[n-1], else the i with u[i] <= u < u[i+1] (binary search). The second argument (a hint) is ignored.
- Four neighbours 0x42b0c0: i-1, i, i+1, i+2, all modulo n.
- `t = wrap01((u - u[i]) * n)` (+0x44).
- Cubic 0x42b320 (vectors), 0x42b210 (scalars), Catmull-Rom as Hermite: `m1 = (p2 - p0) * 0.5`, `m2 = (p3 - p1) * 0.5`, t2 = t*t, t3 = t2*t;
  `w0 = 1 + (2 t3 - 3 t2)`, `w1 = -2 t3 + 3 t2`, `w2 = t + (t3 - 2 t2)`, `w3 = t3 - t2`; `out = ((w0 p1 + w1 p2) + w2 m1) + w3 m2`.

| function | value |
|---|---|
| 0x5293a0 centre(u) | cubic of P |
| 0x529640 side(u) | cubic of S, normalised |
| 0x5296e0 forward(u) | side = s: (s.z, s.y, -s.x, 0) |
| 0x529440 at_offset(u, d) | cubic of `P[k] + S[k] * d` (the four nodes are moved first; no clamp) |
| 0x5286d0 line(u) | cubic of `P[k] + S[k] * o[k]` |
| 0x529ae0 line_offset(u) | cubic of o, with `t = wrap01((u - u[i]) / (u[i+1] - u[i]))` (in the last segment u[0] = 0 is used unwrapped, so t is a wrapped wrong value: EMU keeps it) |
| 0x528950 line_plus(u, d, limited) | cubic of `P[k] + S[k] * c(k)`, `c = clamp(o[k] + d, -h, h)`, `h = limited ? w[i] * 0.5 - 1.0 : 50.0` (i = own node, for all four) |
| 0x529350 line_dir(u) | normalised `line(t + e) - line(t)` in the same segment, `e = max(5.0 * (1/length), 0.001)` in t units; if t >= 1 - e it uses 1-e and 1 (0x528f70) = d; result **(d.z, d.y, -d.x)**, i.e. across the line, like forward from side |
| 0x529d10 to_u(m, wrap) | `m / length`; if wrap: first m brought into 0..length |

Lateral 0x529c40 (each substep): `rel = distance(car, line(u)) in x and z only (0x42b9f0) * sign`, sign = +1 when dot(car - line(u), side(u)) (3D) >= 0, else -1. Car +0x100 = rel (previous in +0x10c), +0x104 = line_offset(u).
Distance from the road centre = +0x100 + +0x104 (0x4e8a40). It includes any offset along the track, not the height.

EMU, JAPBF (n 327, length 4407.40430, spacing 13.4783001):

| u | node | centre x, y, z | side x, z | forward x, z | at_offset 2.5 x, z | line x, z | line_offset |
|---|---|---|---|---|---|---|---|
| 0 | 0 | -947.041626 -27.6082802 414.393555 | 0.81498152 0.579486847 | 0.579486847 -0.81498152 | -945.00415 415.842255 | -949.241699 412.829163 | -2.699564 |
| 0.0005 | 0 | -945.837097 -27.4747391 412.489014 | 0.81755513 0.575850248 | 0.575850248 -0.81755513 | -943.793152 413.928589 | -947.970276 410.983582 | -2.611074 |
| 0.0015 | 0 | -943.514832 -27.1941547 408.677948 | 0.824617445 0.565690815 | 0.565690815 -0.824617445 | -941.453247 410.092163 | -945.44165 407.35199 | -2.339145 |
| 0.25 | 81 | -486.988983 0.409379929 204.528992 | -0.889296234 -0.457331598 | -0.457331598 0.889296234 | -489.21228 203.38562 | -484.424622 205.850082 | -2.884382 |
| 0.5 | 163 | 94.1040344 -31.6691151 929.151855 | -0.872319698 -0.488935918 | -0.488935918 0.872319698 | 91.9232941 927.929565 | 93.2361908 928.665466 | 0.9954075 |
| 0.7531 | 246 | -887.809143 -66.4110641 893.526001 | 0.722257972 -0.691623807 | -0.691623807 -0.722257972 | -886.003296 891.796753 | -889.553589 895.207825 | -2.42543 |
| 0.9985 | 326 | -950.871399 -27.987999 420.175598 | 0.814471364 0.580203772 | 0.580203772 -0.814471364 | -948.834839 421.626373 | -953.117737 418.577209 | -2.700192 |

line_plus(0.25, d, limited): d 0 -> (-484.424683, 205.850113); 3 -> (-487.092682, 204.478073); 10 -> (-493.317932, 201.276642); -10 -> (-478.801636, 208.739487); 60 not limited -> (-531.455383, 181.661652).
line_dir: u 0 -> (-0.82165277, 0.0577423237, -0.567056119); 0.25 -> (0.890210629, 1.94267341e-06, 0.455549121); 0.5 -> (0.870720685, 0.000624083041, 0.49177745).
to_u(m, no wrap): -110 -> -0.0249580008; -10 -> -0.00226890916; -450 -> -0.102100912; 0.0001 -> 2.26890911e-08. With wrap: -450 -> 0.897899088; 5000 -> 0.134454582.

## 3. Progress of a car (0x4d2770)
**Not a nearest-point search.** Each substep moves the stored position by projecting the car on the segment it was last in. Car data `v = *(car+4)`: +0x12 i16 node, +0x44 position (model origin, x y z), +0x64 total laps, +0x68 u, +0x6c / +0x70 the previous total / u.

```
prev_total = total; prev_u = u                    # +0x6c, +0x70
i = node; j = i + 1, minus n if j >= n
f = forward(u)                                     # at the old u, not at P[i]
d = dot(f, pos - P[i])                             # x, y and z; f.y is 0 in every file
q = clamp(d / spacing, -0.001, 1.001)              # -0.001 if below the double -0.001; 1.00100004673 (0x3f8020c5)
b = u[j]; if b < u[i]: b += 1
u' = wrap01(u[i] + (b - u[i]) * q)
D = u' - prev_u; if D > 0.5: D -= 1; if D < -0.5: D += 1
total += D; u = u'; node = node(u')
```
Consequences the rebuild must reproduce: at most one segment (length / n, 11..20 m) per substep, so a teleported or cutting car catches up gradually along the line, and can stick at a node while its projection is behind;
driving backwards lowers total (it can go below 0 and below the last lap line); u differs from the spline parameter of the closest point by up to 2.3 m on JAPBF (EMU, also for a car on the centre line);
right after being placed, a car's u therefore jumps by a few cm (LIVE: -110 m becomes -109.82 m on the first substeps).
It runs for every car (control types 1, 2, 4, 5, 6; type 3 network cars after their own interpolation) in every race state, countdown included.

EMU (JAPBF): start (total, u) , car at `at_offset(u1, off)` -> total, u, node ; rel, line_offset

| start | u1, off | result |
|---|---|---|
| 0, 0 | 0.001, 0 | 0.00101700728, 0.00101700728, 0 ; 2.4875, -2.481744 |
| -0.0068, 0.9932 | 0.995, 2.5 | -0.00611317577, 0.993886828, 325 ; 6.951632, -2.516826 |
| -0.001, 0.999 | 0.0005, 0 | 2.96731014e-06, 2.98023224e-06, 0 ; 3.412807, -2.69917 |
| 0.0005, 0.0005 | 0.9995, 0 | -3.1227828e-06, 0.999996901, 326 ; 3.60242, -2.700793 |
| 1.5, 0.5 | 0.5015, -4 | 1.50153208, 0.501532078, 164 ; -4.872107, 0.8669388 |
| 1.5, 0.5 | 0.52, 0 | 1.50153208, 0.501532078, 164 ; 81.14365, 0.8669388 |
| 1.5, 0.5 | 0.48, 0 | 1.4984678, 0.498467863, 162 ; 79.08125, 1.057352 |
| 1.5, 0.5 | 0.5, 30 | 1.5000149, 0.500014961, 163 ; 29.00417, 0.9945074 |

(First car positions: -944.663391 -27.3365726 410.584625; -957.995789 -28.6567516 434.12738; -945.837097 -27.4747391 412.489014.)

Distances between cars: ahead-or-behind 0x4e8a70(a, b) = `|total_b - total_a| * length`, reduced modulo length; 0x4e8b10(a, b) = `(total_b - total_a) * length` brought into 0..length (metres from a forward to b).
EMU (total a, b -> both): 1.0, 1.01 -> 44.074, 44.074; 1.01, 1.0 -> 44.074, 4363.33; 0.1, 1.3 -> 881.4805, 881.4805; 1.3, 0.1 -> 881.4805, 3525.924.

## 4. Car update order around the line (0x4dfe50, once per physics substep, dt = 0x5948c8)
0. If the car object is hidden (render object `*(car+4)+0xc4`, +0x70 bit 0 clear: a car taken out in modes with retired cars), only its emitters are switched off (0x4dcee0) and **everything below is skipped**: progress, clocks and laps stand still.
   Before that test, for every car: camera opacity of both views := 1, the 7 bytes slot +0x30c are copied to +0x313 (nothing reads the copies), total, u and node go to the slot (+0x224, +0x228, +0x208).
1. race clock +0x1e0 += dt while race state == 3 and +0x1f4 != 1. 2. mode callback +0xcc, flames, AI limits and boost. 3. progress (§3).
4. `+0x1f4 == -1 and total > 0` -> +0x1f4 = 0 (lap 1 starts). 5. lateral (§2). 6. If +0x1f4 == 0 and race state == 3: current lap time +0x1ec += dt, then triggers (§5), then the ghost (§8).

The substep in which the line is reached already counts into the lap. LIVE, JAPBF: line reached with race clock 6.889 s, lap clock 0.1162 s when first sampled; total 0.000517 (2.3 m past the line).

## 5. Triggers (0x4ef490 create, 0x4ef7a0 test, 0x4ef940 crossing)
Race record: count +0x24, list +0x40 of {type, offset, radius, u, next}. Entity data: +0x1c offset, +0x20 radius, +0x24 radius^2, +0x28 u, +0x2c position (types 4, 5: at_offset(u, offset)), +0x3c type, +0x40 / +0x44 the two cones (types 1, 2).

| type | name | made by | effect |
|---|---|---|---|
| 1 | GATE_LEAD | no shipped file | cones LEADERCONE, material CONE, at offset -+ radius ; **no event**, only the next trigger (jump table 0x4ef78c) |
| 2 | GATE_MAIN | `GATE\MAIN\<track>.DAT` in mode 9 only | cones MARKER_CONE ; event 13 |
| 3 | RELAY_PARTNER_START | RELAY init 0x4f452a, u = 1 - x/length (`modes-special.md`) | event 13 |
| 4 | START_FINISH_LINE | **every race**, u 1.0, offset 0, radius 0 (0x49f590) | event 8 |
| 5 | TARGET_POINT | none found in a race | event 13 when distance^2 < radius^2 (3D), then **all** cars get the next trigger |

Triggers are kept in ascending u; of several with the same u the one made **last** comes first (0x4ef6ac stops at the first that is not below; EMU 24 random lists). A car has one next trigger (+0x1fc), first = lowest u. Only that one is tested; after it fires the car gets its successor (the last one is followed by the first). In mode 9 the lap line therefore comes after all gates.

Crossing test, `fired(t)`:
```
if total <= prev_total: no
if prev_u > u (wrapped):  t > prev_u or t <= u
else:                     prev_u < t <= u
```
Type 4 then also needs `last + 0.1 < total` (last = +0x110, total at the last lap event, 0 at the start); it sets last = total and sends event 8. Failing that test still advances to the next trigger.
So laps count on the substep in which u wraps, crossing the line from the grid is not a lap (0.1 rule), going back over the line and forward again gives nothing until total has grown by a lap, and no part of the lap has to be driven.

EMU total, prev total, u, prev u, t -> fired: (1.0002, .9999, .0002, .9999, 1.0) 1; (.9999, .999, .9999, .999, 1.0) 0; (1.0002, .9999, .0002, .9999, .00022689) 0; (1.0003, 1.0002, .0003, .0002, .00022689) 1; (.51, .49, .51, .49, .5) 1; (.49, .51, .49, .51, .5) 0; (.5, .49, .5, .49, .5) 1; (.51, .5, .51, .5, .5) 0.

## 6. Grid
Order (0x5261b0): player first (index 0), then the others; **the player starts last**. Cars are added player, AI1 .. AIn (file or menu order), each to the **front** of the list, and the list is sorted with an unstable library sort (0x534858: for fewer than 16 entries insertion passes with gap 3, then 1), so (EMU, index 0 first; the last one is on pole):
player + 1 AI: P 1; + 2: P 2 1; **+ 3: P 2 1 3**; + 4: P 4 3 2 1; + 5: P 5 4 3 2 1 (AI1 on pole, also LIVE). Two humans: `multiplayer.md` §2.
With k = cars - 1 - index: metres = -(20 k + 10), or -(15 k + 20) on the 17 FR2 tracks (plugin, folder has FR2PORT.TXT); lateral -2.5 m for even index, +2.5 for odd. Other modes, two-human case and AI super starts: `modes-standard.md` §3.
u of slot k, JAPBF (0x5268f0): -0.00226890901, -0.00680672703, -0.0113445455, -0.0158823635, -0.0204201806, -0.0249579996.

Placing (0x4dea40 then 0x50c800 -> 0x50b1f0):
- total = prev total = -metres/length, **negative**; u = wrap01; node; lap = 1; state -1; +0x104 = line_offset(u), +0x100 = lateral - line_offset(u).
- heading: 3D unit vector from line(u) to line(wrap01(u + 15/length)) (**racing line, 15 m ahead**, 0x55d428), so the car also points up or down the slope. Not the centre-line tangent. The matrix is made from yaw and pitch (0x42ca40). On a level straight the pitch is below 1e-8 and its cosine on the real processor
  stores as 0.99999994; the emulator gives 1, so its matrices differ in the last bit there (OVAL3, SPRING, SPRING2, BEACH2F ...).
  EMU at u 0.975042: (0.8650768, 0.0223601, -0.5011408), as LIVE below; the tangent would be (0.8807349, 0, -0.4736098).
- position: at_offset(u, lateral), y = ground height; then the car rests on its wheels.

LIVE quick race JAPBF, 6 cars, player: metres -110.0000, lateral -2.5000, u 0.975042, node 318, position (-1028.62, -29.7805, 487.2), forward (0.865056, 0.0241821, -0.501093), +0x100 0.3417687, +0x104 -2.841769, place 6, lap 1, state -1.

## 7. Race positions (0x4dd2c0, once per tick after the mode events)
Two bubble sorts of the car list (0x4f9900, only neighbours are swapped, equal cars keep their order): first by **u** descending; then the pair (a before b) is swapped when b.state > a.state (+0x1f4: 1, 0, -1, -2); both 1 or both -2: when b's old place < a's old place; both 0: when b.total > a.total; both -1: not swapped.
Place +0x1d8 = index + 1. Before the line (state -1) the order is therefore by u, i.e. grid order; a car that has crossed the line is ahead of all cars that have not. Finished cars keep the place they had. EMU of the swap test 0x4f9a20 agrees in all nine state pairs tried; the sort stops at the first pass without a swap.
The first sort also reorders car list 0x13, which AI and HUD walk.

## 8. TIMEATTACK ghost car (mode 11 only)
Created with each human car (0x4de2f4 -> 0x4e1930): same model, no collision.
**Its livery is not that of the player's car but the letter that the car pages remember** (gameflow +0xc08 + 4 * player, `ui-race-setup.md` 3.5: the car that had the focus last; 10 DEFAULT for player 1 at program start, 0 for player 2). In FORD COLLECTION both are the same. In the three challenges with TIMEATTACK (TRACK_1, OLD_1, HATCH_4) the race file decides the car's livery and the ghost still wears the menu's letter: LIVE, TRACK_1 with the letter 4 (B): ghost with livery B, the player's FORD_GT without a variant. A letter that the car does not have leaves the ghost on DEFAULT.
 One ghost entity a player, data 0x8ee8 bytes. It shows the player's **best lap of this race**; nothing is loaded from or saved to disk.
LIVE (`track-progress_ghost_live.py`, JAPBF, player's Cobra): a see-through car of the player's model and livery, lights off, driving the recorded path; hidden at 0.02 s, up at 1.05 s, stopped (playing 0, index 5 = count - 1) and gone after 2.51 s of a 2.905 s lap with count 6. Kept samples at 0, 0.5146, 1.0126, 1.5106, 2.0086, 2.5066 and the closing 2.9050 s = best time.
It goes on playing behind the results screen when the lap ended the race.

Data: +0x120 playing, +0x124 have a best lap, +0x128 samples recorded, +0x12c best samples - 1, +0x130 play index, +0x134 best time, +0x138 lap time, +0x13c play time, +0x140 record time, +0x144 total at the last crossing (init -1.0), +0x148 next sample time;
recording: +0x20c positions[500], +0x214c rotations (quaternions)[500], +0x408c times[500]; best: +0x485c, +0x679c, +0x86dc.

At the line (0x4dcf40; when the car crosses u = 0 in either direction, 0x4df590, while its state is 0, after the lap event):
```
if last + 0.5 >= total: return
if lap_time < best_time and total > 0.5 and have_best: keep the recording as best (no closing sample)
if not have_best and total > 0.5: if samples < 500: record one sample; keep it as best
lap_time = record_time = next_sample = 0; samples = 0; index = 0; play_time = best.times[0]; playing = 1; last = total
```
Keep (0x4dd070): best_time = lap_time, +0x12c = samples - 1, copy the three arrays, have_best = 1.

Each tick (0x4e26d0, after the car passes, dt = tick dt 0x8e3550):
1. If total >= 0: if record_time >= next_sample and samples < 500: store position, rotation, record_time; next_sample += **0.5**. Then lap_time += dt, record_time += dt.
2. If not (have_best and playing): hidden. Else play_time += dt; while play_time >= T[index + 1]: index++, and if index > count - 2 (count = +0x12c): playing = 0, stop (it disappears next tick).
   When the index moves, 0x4e2840 stores both points and slopes of the new segment (+0x14c). At index 0 nothing has moved, so the (hidden) car runs on the last spline of the lap before; the first visible tick turns the wheels by the jump from there.
3. s = (play_time - T[i]) / (T[i+1] - T[i]); position = cubic of §2 through samples i-1, i, i+1, i+2; rotation = quaternion slerp 0x42b540(q[i], q[i+1], s): negate q[i+1] when the dot is < 0; plain linear weights (1 - s, s) when 1 - dot <= 1e-5; result not normalised.
   The wheels are not recorded; 0x4e1c00 derives them from the move of this tick, delta = new position - old position, n = delta normalised, r / f = dot of n with the ghost's old right / forward vector:
   steer = atan(r / f) clamped to -0.8 .. 0.8 rad, wheels 0 and 1; wheels 2 and 3: 0. Without any move it is -0.8 (NaN takes the first branch, 0x4e1d6d).
   spin = |delta| * 0.454728395 * 6.28318548 (= distance / 0.35 m wheel radius), negative when f < 0; added to the wheel angle, wrapped to -pi .. pi. Camber 0. WHEEL_MOVING mesh when spin > 1.5707963268 in this tick (never backwards), else WHEEL_STATIC.
   EMU delta (right, up, forward) -> steer, spin, mesh: (0, 0, 0.3) -> 0, 0.857143, static; (0, 0, 0.551) -> 0, 1.574286, moving; (0.1, 0, 0.3) -> 0.321751, 0.903508; (1, 0, 0.3) -> 0.8, 2.982945; (0.1, 0, -1) -> -0.099669, -2.871393, static.
   Its lights are set once at creation (0x4e1a50): headlights by the track's setting, brake and reverse lights off, exhaust parts off.
   Its hubs are never posed: x, y and z stay as in the model file (LIVE, FORD_GT: y 0.3287 front, 0.3536 rear, x +-0.8104, while those of the car move with the springs and stand at +-0.799 and +-0.82). The body of the car holds the same places 0.3 m higher (wheel +0x40, raised by 0x50c5e0).
4. Opacity 0x4e2c30: index 0: hidden, 0. Else `a = clamp((dist^2 - 16) * 0.0025, 0, 1) * 200` with dist = 3D distance to the player's car (invisible within 4 m, full from 20.4 m);
   `b = 200 *` : index 1: (play - T1)/(T2 - T1); index == count - 2: 1 - (play - T[count-2]) * 2; otherwise 1; clamped 0..1. Opacity = min(a, b) / 255 (maximum 0.784), stored as the ghost's opacity in view 0 and in view 1 (0x515290: the two split-screen halves), so both players' views fade by the distance to its **own** player.

EMU, lap 1: 5.00 s at 50 ticks/s, x = 10 t^2; kept: 11 samples, times 0, .5, 1.02, 1.52, 2.02, 2.52, 3.02, 3.52, 4.02, 4.52, 5.0, x .004, 2.704, 10.816, 23.716 ... 250; best 5.0. Lap 2, player 30 m ahead:

| play time | index | x | opacity |
|---|---|---|---|
| 0.30 | 0 | - | hidden |
| 0.70 | 1 | 5.21193 | 0.301659 |
| 0.90 | 1 | 8.50625 | 0.603318 |
| 1.10 | 2 | 12.556 | 0.784314 |
| 4.10 | 8 | 169.787 | 0.658824 |
| 4.30 | 8 | 186.901 | 0.345098 |
| 4.52 | 9 | 204.378 | gone |

A quicker second lap (4.74 s) replaces the best **without** the extra closing sample: count = 9.

## 9. Wrong way (0x52e390)
Only a picture: the yellow U-turn sign `turnrnd` (HUD\GENERIC, 84x84) centred at (320, 160) of 640x480, colour 0x80dcdcdc (alpha 128). No text, sound, timer, blink, speed test or penalty; evaluated every drawn frame for the viewed car, camera groups 1, 2, 3 (chase, bonnet, bumper), all modes.
```
off = |rel + line_offset| - 0.5 * w[node];             if off >= 25.0: hidden
a = |u - prev_u|;  U = u + prev_u;  if a < 0.1: U *= 0.5;  while U > 1.0: U -= 1.0
shown = dot(forward(U), car forward +0x34) < -0.2 (double)
```
EMU at u 0.5 (w 9.97677): dot -0.19 no, -0.21 yes; dot -1 with lateral 0, 25, 29 yes, +-31 no. LIVE: photographed at dot -0.55 (sign up while the car was sliding round, no delay).

## 10. Settled later
- **A replay shows the ghost.** It re-runs the race from the recorded inputs (`race-flow.md` 9), makes the ghost entity like a race and records and plays laps again. LIVE (`sim-track_ghost_live.py`, challenge TRACK_1, two laps by the stored progress, then VIEW REPLAY): replay mode 3, ghost playing, shown (bit 0 of its render flags) at the same places as in the race, its opacity byte written again by every drawn picture (120 to 157 at 13 to 20 m).
- Slot bytes +0x313..+0x319 hold what +0x30c..+0x312 were in the substep before (0x4dfee9). Their reader 0x512390 has no caller.

## 11. What the port was compared with
`fr3-sim/src/track/`, all bit for bit (`fr3-sim/tests/sim-track*.rs`, probes `sim-track_tracks.py`, `sim-track_vectors.py`):
- Line of all 125 tracks as the running game had loaded it: length, spacing, points on the ground, sides, tangents, u, width, racing line, radius, camber. DTOWN3F and DTOWN3R crash the original while the track loads, so their files were loaded on the ground of DTOWN2F.
- Grid of six cars on the 123 other tracks (live start progress, u, line distances) and the pose of 0x4dea40 on all 125, run on the real processor.
- Start progress and lateral in all eleven modes on JAPBF and FLORB, TIMEATTACK on JAPCF, two humans with 0, 1, 2 and 4 AI (live; **two humans without AI: progress 0, lateral -2.5 and 2.5**, as read in the code).
- On every track the ten sampling functions at about 55 lap fractions, and 20 random moves through 0x4d2770 and 0x4e0350.
- 250 states of the position sort, 150 distances, 300 crossings, 24 trigger lists with 600 tests, 250 wrong-way tests, 400 car updates (functions of other areas left out), the 90 cones of the JAPBF gates.
- The ghost over 2650 whole ticks with five crossings and three best laps, samples included.
- A second round with other inputs: 34375 calls on all 125 lines (sampling at random places and at the bits next to the nodes, offsets to 70 m, up to 8 steps of progress from cars whose stored node is not the one of u), all identical.
- The whole car update 0x4dfe50 with everything that it calls, 188 updates of all cars in all eleven modes and in split screen: every bit of the world afterwards (`sim-track_update.py`; 19 of them in the crate). Not with network cars.
- 240 single ticks and line crossings of the ghost from random states, samples at the end of the arrays included (`sim-track_vectors.py states`).
