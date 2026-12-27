# AI driver

Sources: fr3.exe `entity\people\driver\ai\*`, `behave\*`, `dr_updt.c` (0x4e6210..0x4eac8f), the per-car limits 0x4e0cd0..0x4e1925, the
catch-up 0x4e10e0, `ss_in*.c` 0x4ebf00. The plugin patches nothing in these functions; it only maps car classes in the tuning lookup (section 2).

**Everything below is verified by a line-by-line port**, `scripts/reference/probes/ai-driver_port.py`: about 20000 random six-car situations (modes
RACING, OVERTAKE, RELAY; all three difficulty rows; sliding and spinning tyres) give the same behaviour, driver memory, throttle, brake and steering (< 2e-5) as the original machine code, and 400
random cases of skill, catch-up (up to 3 humans), power, grip and boost agree. Read that file beside this text: it is the executable form of the specification.
A basic-block count over these runs shows that every branch below was executed except assertions, a few clamp ends and code no caller reaches; the low clamp of the corner speed and the water surfaces were checked by direct calls.
**The Rust port is `rust/crates/fr3-sim/src/ai/`**. It has the bits of the original in every field of cars, models, drivers, bodies and slots; its test data comes from
`scripts/reference/probes/sim-ai_vectors.py` (2460 random situations on five tracks, races of RACING, RACING_BOOST, OVERTAKE, DUEL and RELAY, recoveries: 14,900 calls, no difference; and about 9800 calls more of the `wide` kind on 15 tracks with 1 to 6 cars: other road widths, radii, cambers, difficulty rows, grips, no human or two, modes 1 to 11, speeds to 130 m/s, the end of the race). Whole races that the port runs alone (`loop`, test `sim-ai_races`) stay equal to the original's too, see section 11. The Python port rounds a few intermediate values that the original keeps on
the x87 stack; where a last bit matters, the Rust code has the exact stores.
`ai-driver_vectors.json` (same folder) holds 70 complete cases on JAPBF (all inputs and the ORIGINAL's outputs; all three difficulty levels) for unit tests.

Arithmetic: x87, 53 bit, **round toward zero**; every named value is stored as f32. `S()` in the port marks each store.

**There is no randomness and there are no scripted mistakes.** No function here calls either RNG. Rivals differ by skill, weave phase,
car and gaps only. There is no rescue or teleport in this code. AI steering, throttle and brake have no smoothing here.

## 1. When it runs

One tick (race-flow spec): for each physics substep k: bodies, model step (uses the pedals the AI wrote last substep), list 3 CAR, list 5 DRIVER.
So the AI runs **every substep**. Once per tick: positions 0x4dd2c0, then catch-up 0x4e10e0 (0x49a820; not in race state 4). The CATCH UP race option
does **not** switch 0x4e10e0 off: it only belongs to the two-human catch-up.

- CAR update (0x4dfe50, jump table 0x4dfe30) for control types **1 and 2**: `limits()` 0x4e0cd0 (section 4), boost timer, then progress 0x4d2770, then lateral 0x4e0350.
- DRIVER update 0x4e66f0: only if the car's **control type is 1 (AI_ACTIVE)** and time scale 0x8e3544 > 0 -> 0x4e6c20. Drivers are updated in participant
  order (grid index 0, 1, ... 5; memory). The order matters: a later car sees the behaviour id an earlier one chose this substep (6.1 step 4). Type 2 (AI_INACTIVE) cars are not driven.
- 0x4e6c20: clear P (0x6c bytes) and O (0x38 bytes); O.speed = session+0x64 = **200.0** m/s; O.rmul = 1.0; think (section 6); mode 4 -> 7.1; mode 8 ->
  7.2; apply (section 8); pedals (section 9). car+0x1f8 = O.id right after thinking.

### Fields

Vehicle data `car = *(entity+4)`: +0x12 i16 track node; +0x14 right, +0x24 up, +0x34 forward, +0x44 position, +0x54 velocity (vec4); +0x64 progress (laps),
+0x68 `u` 0..1; +0x78 rigid body (+0x20 contact bits, +0x24 dot(forward, wall normal)); +0xc0 MODEL; +0xd4 speed `v` m/s (always >= 0); +0xe0 brake, +0xf8 steer,
+0xfc throttle (published); **+0xe4 `a` braking limit m/s2** (5.0 at creation); +0xec catch-up -1..1; **+0x100 `off` metres right of the racing line, +0x104 `rl`
racing line's own offset from the centre line** (so `lat = off + rl` is the offset from the centre, + = along the node's lateral vector); **+0x108 `g`
cornering limit m/s2**; +0x11c control type; +0x1d9 boosts, +0x1f8 behaviour id, +0x200 boost charge (-5.0 at creation), +0x204 skill; +0x208 CARDATA (+0x154 class,
+0x168 AI_LATERAL_GRIP_MODIFIER, +0x194 model size: +0x4c width W, +0x54 length L).

Driver data (0x40 bytes): +0x20 reverse timer s; +0x28 player index (-1 = AI); +0x2c grid index `i` (participant +0x58; the player is 0, pole is 5); +0x34 turn type (2);
+0x38 gap index (-1); +0x3c committed gap index (-1). Brackets: value at creation (0x4e6370).

Contact bits (rigid body +0x20), reset to 1 in the first substep of each tick only (0x4fd5e0, k = 0) and then accumulated, set by 0x5079b0 from the direction t = normalised(contact point - car position): dot(t, forward) > 0.707 = nose, < -0.707 = tail, else right (dot(t, right) > 0) or left.
Two sets, both from the car's wall routine 0x504ff0 (collision spec): **touching a wall** (0x505340): nose 2, tail 4, left 8, right 0x10; **wall inside the car's bounding sphere** (tested first, 0x505194): nose 0x20, tail 0x40, left 0x80, right 0x100. Car contacts use 0x200.. and 0x2000.. and are not read here.
+0x24 = dot(forward, wall normal) of the last of these calls. The AI tests `front = bits & 2` (nose touches) and `rear = bits & 0x44` (tail touches or is near a wall).

Behaviour ids: 0 none, 1 pass a car, 4 alongside, 7 follow a car, 8 racing line, 9 grid, 10 off the road, 11 reverse, 13 tuck in, 14 spin turn.

Output O: +0x00 dir vec4, +0x10 brake (<= 0), +0x14 target speed, +0x18 acceleration, +0x1c offset from the racing line, +0x20 radius factor (always 1.0), +0x24 look
distance for steer type 3, +0x28 stage, +0x2c id, +0x30 steer type (1 dir is final, 2 offset point, 3 offset point at +0x24 metres, 4 normalise dir),
+0x34 pedal type (1 final, 2 final, 3 plan).

## 2. Data

GAMEDATA.DAT (0x4ebf00) -> session + 0x80 + level*0x48, level 1 EASY, 2 MEDIUM, 3 HARD. The loader takes the 18 values **by position**, ignoring the names:

| order | tag | offset | EASY | MEDIUM | HARD |
|---|---|---|---|---|---|
| 1 | DIFFICULTY_LINE_VARIATION `var` | +2c | 1.5 | 1.0 | 0.95 |
| 2 | DIFFICULTY_OVERTAKE_CLEARANCE `clear` | +30 | 1.5 | 1.5 | 0.8 |
| 3 | CATCHUP_ADDITIONAL_START_POWER | +00 | 0.5 | 0.75 | 0.9 |
| 4 | CATCHUP_SUBTRACTIVE_START_POWER | +04 | 0.4 | 0.75 | 0.85 |
| 5 | CATCHUP_ADDITIONAL_POWER | +08 | 0.2 | 0.3 | 0.15 |
| 6 | CATCHUP_SUBTRACTIVE_POWER | +0c | 0.25 | 0 | 0.15 |
| 7 | CATCHUP_RANGE_AHEAD | +10 | 100 | 70 | 50 |
| 8 | CATCHUP_RANGE_BEHIND | +14 | 150 | 70 | 10 |
| 9 | CATCHUP_START_FADEOUT | +18 | 4000 | 3500 | 2000 |
| 10 | CATCHUP_STOP_FADEOUT | +1c | 5000 | 4500 | 3000 |
| 11-13 | CATCHUP_PACK_SPREAD, SHIFT, RATE | +20..28 | **no effect**: 0x4e0fa0 computes a position from RATE and the result is dropped; SPREAD and SHIFT are never read | | |
| 14 | CAR_BASE_DIFFICULTY_LEVEL | +34 | 0 | 0.5 | 0.7 |
| 15 | CAR_DIFFICULTY_LEVEL_SPREAD | +38 | 0.01 | 0.01 | 0.02 |
| 16 | AI_OVERTAKE_POWER_MODIFIER | +3c | 1 | 1 | 1 |
| 17 | AI_DRAFTING_POWER_MODIFIER | +40 | -0.05 | -0.05 | -0.05 |
| 18 | AI_RACELINE_POWER_BOOST | +44 | 0.15 | 0.25 | 0.45 |

**The MEDIUM row's catch-up values are never used**: catch-up and power interpolate between the EASY and HARD rows by skill. MEDIUM uses its own `var`, `clear`, BASE, SPREAD and 16-18 only.

Session +0x7c = level: 0x4a1520 (cup's own / profile, race-flow spec); **MEDIUM when there is no human in the race** (attract). Only `var` is read with a fresh 0x4a1520 call every substep (0x4e73c0), everything else with +0x7c; the two agree in every race. Session +0x4c = number of humans, +0x1b4[p] = human cars.

Session +0x6c `tuning` = value for (track name, **CAR_GROUP class of the car at the head of the participant list** (0x49f65a: normally a rival's; `modes-special.md` 1.2), level): modes 1, 2, 3, 5, 8 AIMOD.DAT; 7 RLMOD.DAT; 6 DRMOD.DAT; 4 OTMOD.DAT; else 0.
The plugin reads classes HIGH_PERFORMANCE as PERFORMANCE and RALLY as OFFROAD here. No -0.1 "default" sentinel exists: only 0.0 means "not set".
TRACKS.DAT `:DIFFICULTY_DATA` is **parsed and then overwritten with zeros** (0x523163..0x523175): it has no effect at all. DIFFMULT\*.DAT belongs to time targets, not to the AI.
SURFACE_AI_GRIP_MODIFIER is 1 for every surface.

**Skill** (0x4df860; at car creation, for the human's car too, and again for every non-human car when GAMEDATA.DAT has been read, 0x4ec3a0): `base = CAR_BASE_DIFFICULTY_LEVEL`; in modes 1, 2, 3, 5, 8, if tuning != 0: `base = clamp(tuning, 0, 1)`.
`skill = clamp(base + (i*0.2f*SPREAD - SPREAD*0.5f), 0, 1)`.

| level, tuning | i = 0 .. 5 |
|---|---|
| EASY 0.1 | 0.095 0.097 0.099 0.101 0.103 0.105 |
| MEDIUM 0.6 | 0.595 0.597 0.599 0.601 0.603 0.605 |
| HARD 0.92 | 0.91 0.914 0.918 0.922 0.926 0.93 |
| HARD 0 (base 0.7) | 0.69 0.694 0.698 0.702 0.706 0.71 |

## 3. Track queries

File `DATA/ASCII/TRACKS/<name>.DAT` (missing -> AI_DFLT.DAT), loader 0x527c10. Per node (order in the file): position xyz, lateral xyz, tangent xyz (both normalised on load), road width, racing line
offset, racing line radius (signed). Position y is replaced by the ground height under (x, z). After loading: `radius[n-1] = radius[0]`
(all 327 JAPBF nodes compared with the file: this is the only difference; JAPBF: file 224.1086, memory 517.2159).
Runtime record `[0x8f9e30]`: +0 position, +4 lateral, +8 tangent (vec4 arrays), +0x24 `u[k] = (1/n)*k`, +0x28 `width`, +0x2c `line`, +0x30 `radius`, +0x34 `camber`, +0x40 `seg` = length/n, +0x44 n (float),
+0x48 `len`, +0x4c `1/len`, +0x94 n.

- camber (0x529e10): for node k: `u = clamp((seg*(1/len))*k, 0, 1)`, points = spline of `position + lateral*(+-width[k]*0.5)` (0x529440) **evaluated with segment index max(k-1, 0)**, `t = wrap((u - u[max(k-1,0)])*n)`; h1 (+), h2 (-) = ground heights there (0x4676b0);
  `camber[k] = asin(clamp((h2 - h1)/width[k], -1, 1))`. t is 0.99999.. (node k) or wraps to ~0 (then node k-1 is measured: 62 of JAPBF's 327 nodes). Recomputed for 7 nodes: equal to memory. Radians; JAPBF range -0.13198 .. 0.094335. It is added with its sign whatever the direction of the bend.
- `wrap(u)`: subtract 1 while u >= 1, add 1 while u < 0 (f32 each time).
- `node(u)`: n-1 if u >= u[n-1], else k with u[k] <= u < u[k+1].
- Spline: `t2=t*t; t3=t2*t; h0 = 2t3-3t2+1; h1 = 3t2-2t3; h2 = t+(t3-2t2); h3 = t3-t2`; value = h0*p1 + h1*p2 + h2*(p2-p0)*0.5 + h3*(p3-p1)*0.5 for the nodes k-1, k, k+1, k+2 (mod n).
- `rl(u)` (0x529ae0): spline of `line` with `t = wrap((u - u[k])/(u[k+1] - u[k]))`. **Quirk**: in the last segment u[k+1] is 0, t is a small negative number, wraps to ~0.99, so the value is ~line[0] over that whole segment.
- `line_point(u, o)` (0x528950): spline of `position + lateral*clamp(line + o, -50, 50)`, `t = wrap((u - u[k])*n)`. `centre(u)` (0x5293a0): the same on `position`.
- `across(u)` (0x529350): spline q of `position + lateral*line`; d = max(5/len, 0.001) **in units of t** (centimetres, not 5 m); if t >= 1-d use q(1-d), q(1) else q(t), q(t+d); (x,y,z) = normalised difference; result = (z, y, -x).
- Car lateral (0x4e0350): `rl = rl(u)`; `off` = sign * distance in x and z only (0x42b9f0) from the car to `line_point(u, 0)`; sign = -1 if dot(car - point, side(u)) < 0 (3D dot), else +1, side(u) = normalised **spline** of `lateral` at u (0x529640), not the node's own vector. The previous `off` is kept in +0x10c.

JAPBF (u = nearest f32 of the decimal): rl: u=0 -2.699564; .001 -2.4864576; .25 -2.884382; .5 0.99540746; .777 1.4282109; .9975 -2.6997895. line_point(0, 0) = (-949.2417, -27.60828, 412.82916); (.25, 1.5) = (-485.75858, .40937993, 205.16406);
(.5, -3) = (95.853065, -31.669115, 930.13226); (.9975, 0) = (-955.7229, -28.216257, 422.39523). across(.25) = (.8902106, 1.94e-6, .4555491).

## 4. Car limits, power and catch-up

**Catch-up** 0x4e10e0, once per tick, all cars, walking them in race order (leader first):
```
k = skill of the LAST car walked, human or not (its values overwrite the others and serve for all; a human in last place has the skill of grid index 0); E, H = EASY and HARD row
AHEAD = E.ahead + (H.ahead-E.ahead)*k;  BEHIND likewise;  START likewise
FADE = ((H.stop-E.stop) - (H.start-E.start))*k + E.stop          # sic, 5000 with the shipped data, not stop-start
ref = mean progress of control type 5 cars; without humans the mean of the AI cars (types 1 and 2)
types 1, 2:  d = (progress - ref)*len                             # metres in front of the human(s)
  d > 0:  c = clamp(-d/AHEAD, -1, 0) * (1 - clamp((d-START)/FADE, 0, 1))
  else:   c = clamp(-d/BEHIND, 0, 1)
others: c = 0                                                     # car+0xec = c
```
**Power** (0x4e0cd0, every substep) -> MODEL+0x154, the engine torque multiplier:
```
base = 0; mode 6: DRAFTING_POWER of the level, replaced by tuning if tuning != 0;  mode 7: RACELINE_POWER_BOOST, same rule
c > 0:  p = lerp(E.addstart, H.addstart, skill) + base + lerp(E.add, H.add, skill)*c
else:   p = lerp(E.substart, H.substart, skill) + base + lerp(E.sub, H.sub, skill)*c
if v < 25:  p = (max(p, 1) - p)*(1 - v*0.04) + p                  # full power off the line
p = clamp(p, 0, 2)    (mode 7: 0 .. 10)
```
So a rival level with the player has only 0.45 (EASY) .. 0.81 (HARD) of its engine. If skill >= 0.9 and class != 3 OFFROAD, MODEL+0x150 = 1.2, which **has no effect**: no code reads it (whole substeps with a read watch, `ai-driver_mult150.py`: +0x154 is read by the engine torque 0x50e074, +0x150 never). In mode 4 the power has no base term: OTMOD and AI_OVERTAKE_POWER_MODIFIER act elsewhere (7.1).

**Note on DRAFTING and RACELINE**: 0x4e0cd0 reads session+0x6c (DRMOD / RLMOD) and rows +0x40 / +0x44 in modes 6 and 7 (`mov eax,[edx+eax+0xc0]` at 0x4e0d2e, `+0xc4` at 0x4e0eb6, `+0x6c` at 0x4e0d4a). The function is missing from the decompiler's list, so searches there do not find it; the emulator runs of modes 6 and 7 with different tuning values confirm the formula.

**Cornering limit g** (0x4e1500) and **braking limit a** (0x4e17f0), every substep. A0[w], A4[w] = wheel W+0xa0 (lateral force at 14 degrees), W+0xa4 (longitudinal force at 14 % slip) of the tyre spec; thr, brk = MODEL+0x30, +0x34; surf = surface id under wheel 0; s = its AI grip modifier (1):
```
mix(x, y) = (max - min)*s + min
F = mix(A0[0], A0[1])*2;  B = mix(A0[2], A0[3])*2;  D = mix(A4[0], A4[1])*1.9
x = clamp(min(thr*.66+.33, (1-brk)*.5), 0, 1);  y = clamp(min(brk*.66+.33, (1-thr)*.5), 0, 1)
kF = .66 + x*.33;  kB = .66 + y*.33;  surf 31 or 32 (water): F = B = D = 24000
g = (kF*F + kB*B)/mass * (1 + 0);   a = D*2/mass
```
| mode, level, tuning, i=3 | c | p at v = 0 / 12.5 / >= 25 |
|---|---|---|
| 1 EASY 0.1 | -1 / 0 / 1 | 1 .602775 .20555 / 1 .722725 .44545 / 1 .867675 .73535 |
| 1 MEDIUM 0.6 | -1 / 0 / 1 | 1 .740275 .48055 / 1 .835225 .67045 / 1 .955175 .91035 |
| 1 HARD 0.92 | -1 / 0 / 1 | 1 .82855 .6571 / 1 .90745 .8149 / 1.0227 (all speeds) |
| 7 HARD 0.5 | -1 / 0 / 1 | 1.0361 / 1.2159 / 1.4457 (all speeds) |
| 6 EASY -0.16 | -1 / 0 / 1 | 1 .495275 0 / 1 .620225 .24045 / 1 .770175 .54035 |

| catch-up, JAPBF, d (m) | -200 | -100 | -50 | -10 | 10 | 50 | 100..2500 | 3300 | 4500 | 5200 |
|---|---|---|---|---|---|---|---|---|---|---|
| last skill .1 | 1 | .73529 | .36765 | .073529 | -.10526 | -.52631 | -1 | -1 | -.86 | -.72 |
| last skill .6 | 1 | 1 | .75758 | .15152 | -.14285 | -.71428 | -1 | -.9 | -.66 | -.52 |
| last skill .92 | 1 | 1 | 1 | .4717 | -.18518 | -.92592 | -1 (2500: -.932) | -.772 | -.532 | -.392 |

Two-human catch-up (0x511fc0) acts on the humans' MODEL+0x78 only (drivetrain spec).

## 5. Helpers

- heading `h = dot(forward, tangent[node])`; `lat = off + rl`; `hw = width[node]*0.5`.
- width across the road (0x4e8b80): `ext = |dot(across(u), right)|*W + |dot(across(u), forward)|*L`.
- distance ahead (0x4e8b10): (other.progress - my.progress)*len, brought into [0, len].
- look-ahead (0x4e9df0): `x = clamp((v-7)*0.013333334f, 0, 1)*0.6f; k = x > 0 ? 0.5*sqrt(x)+0.5 : 1; D = max(v*k, 1)`. v -> D: 0 1; 3 3; 7 7; 7.01 3.53635; 10 5.774596; 20 13.2249; 30 21.43428; 40 30.27618; 60 49.53458; 82 72.75845.
- corner speed (0x4e8660) for |radius| R at node k: `q = sqrt(max(g,1)*R)`; `f = q >= 40 ? M : 1 + (M-1)*clamp((q-20)*0.05, 0, 1)` with M = AI_LATERAL_GRIP_MODIFIER; `G = g*f; G = G + sin(camber[k])*G; vmax = sqrt(max(G,1)*R)`.
  g = 15, M = 1.35: (R 10, k 0) 12.25892; (30, 0) 21.45729; (50, 1) 29.15258; (100, 2) 44.68954; (300, 100) 77.94228. g = 0.5: (10, 0) 3.162278; (300, 0) 17.32051.
- `time_to_stop, distance` (0x4e8950) from va to vb: if vb < va and a > 0: `t = (va-vb)/a; dist = (va+vb)*t*0.5`, else 0, 0.
- `scan(dist, m)` (0x4e8780): `dist = clamp(dist, 0, 1000)`; from the car's node, while x < dist (x += seg): for each node whose R = |radius*m| is **smaller than every R seen so far**, dv = vmax - v; return the smallest dv (3.4e38 if dist <= 0). It compares
  with the speed now: a corner inside the braking distance counts at full weight, there is no braking curve.

## 6. Thinking (0x4e6a10): stages 2 -> 3 -> 4 -> 1

**Stage 2 grid** (0x4e6780). If race state is 6 or 4, or 2 with at least one human: dir = forward, steer type 1, `accel = (sin(0.01f*crank)+1)*0.5*a` (crank = MODEL+0x90, engine crank phase), pedal type 2, id 9, done. The cars rev up and down against hold and handbrake;
the launch bonus ("super start") is assigned by level, see modes-standard section 3. Else stage 3.

**Stage 3 recover** (0x4e67b0). stage = 4.
```
if not (front and rear):
  if id == 11:  if rear or timer <= 0: id = 0  else reverse()
  elif v < 20 and front and (h <= 0 or |wall normal dot| > 0.707f): timer = 10.0; reverse()
if stage != 1 and |lat| > hw + ext*0.5: off_road()
if stage != 1 and (id == 14 or h < -0.1): wrong_way(); stage = 1; return      # id = value of the previous substep (or 0 above)
if handbrake (MODEL+0x38) > 0: release it (unless held on the grid); turn = 2
```
- `keep_wheels(k)` 0x4e8420: if dot(forward, velocity)*k > 1: dir = normalised sum of the two front wheels' directions (W+0x20), steer type 1, true. (Rolling the wrong way: hold the wheel still.)
- `reverse()` 0x4e81f0, id 11: keep_wheels(+1); if it did not act: timer -= substep; h > 0.92f: dir = forward, timer = 0; else dir = right*(-10) (full left lock). speed 10, brake = -a (full brake pedal: the drivetrain selects reverse), pedal type 1, stage 1.
  So it backs off with full lock until it faces along the track within 23 degrees, its tail hits something, or 10 s pass. No other stuck detection exists.
- `off_road()` 0x4e8050, id 10: `x = -(lat - sgn(lat)*hw)`; look at the centre line `(1 - clamp(|x|,0,5)*0.2f)*10` metres ahead (10 m at the edge, 0 m when 5 m out); if dot(forward, normalised(point - position)) < 0.5 and spin_turn() -> done. Else offset x **from the racing line**, steer 2, pedals 3, speed 200.
- `spin_turn()` 0x4e7c10, id 14: keep_wheels(-1) (its result is overwritten next); yaw = angular velocity about the car's own up axis.
  turn 2: `o = sgn(lat)*hw; offset = o - sgn(o)*3.5 - rl; look = clamp(v/15,0,1)*(-15) - 5` metres (behind the car), steer 3. turn 1: dir = -right; 3 (or 4): dir = right; steer 4.
  speed = h < -0.25 ? 30 : 5. If v > 22: turn = lat >= 0 ? 1 : 3. If |yaw| > 2.5 or v < 5: turn = 2.
  If h > 0.707f or (h > 0.2f and |yaw| < 0.25): turn = 2, handbrake off, stage 4, return false. Else id 14, pedals 3, stage 1, handbrake on if turn != 2 else off, return true.
- `wrong_way()` 0x4e8010: keep_wheels(-1) -> tuck_in(); else dir = right*10 (full right lock), accel = 10 - v (negative: brake), pedal type 1, id 0.

**Stage 4 drive** (0x4e6a90). Mode 2: boost decision (section 10; so none while recovering, spinning, reversing, off the road or on the grid). Then gaps (6.1), then:
`if alongside and alongside(): done; if traffic(): done; follow_line(); done`.

### 6.1 Gaps between cars (0x4e9960, 0x4e99e0)

The others are taken in race order walking towards the leader from the car itself and wrapping (0x4e8f50). At most 6 entries. Skipped: control types 2 and 6, itself. `lo = -hw, hi = hw` (my node).
1. For each car o: `Ls = (L + o.L)*0.5; d = distance ahead; if len - d <= Ls: d = len - d`. Dropped if d >= 500. `D = d - Ls; w = ext(o); span = o.lat -+ (w*0.5 + clear)`. Dropped when the span lies outside o's road half width. If |d| < Ls it is **beside**: my lat > o.lat: `lo = max(lo, o.hi)` else `hi = min(hi, o.lo)`.
2. If any is beside: drop every car with `o.lo > hi or o.hi < lo` (this also drops a beside car whose span is now outside).
3. For each remaining: closing `c = v*sgn(h) - o.v*sgn(o.h)`; `T = c > 0 ? max(((o.u + (u > o.u ? 1 : 0) - u)*len - Ls)/c, 0) : inf`; T = 0 for a car beside. Keep it if |D| < 6 or (c > 0 and T < 20) (a car beside reuses the c-flag of the previous car); then `hi = min(hi, o.hw); lo = max(lo, -o.hw)`; if o.lo < hi < o.hi: hi = o.lo; if o.lo < lo < o.hi: lo = o.hi.
   The smallest T (first wins) is the **target car**: P.car, P.ttc = T, P.close = c, P.dist = smallest D met while T kept improving, P.side = beside.
4. Predict (0x4e9580): `s = v*clamp(T, 0, 10); u' = 0 < s < 1000 ? wrap(o.u + s/len*0.5) : o.u; m = rl(u') + (o.id == 8 ? 0 : o.off)`; span = m -+ (w*0.5 + clear). (A rival on the racing line is expected to be on it.)
5. Sort by span low (dropped ones last; the comparison is int((a-b)*100), so cars within 1 cm are equal; the C library's sort 0x534858 is for so few entries a Shell sort: first entry 0 with entry 3, then an insertion sort). Sweep `lo..hi` and list the free intervals (exact order in the port, `gaps`; 0x4e9750). lo >= hi gives the single interval -0.01..0.01.
6. Choose (0x4e99e0), my ext as needed width: for each interval k (size s, middle m): `d = |m - lat|; if d > ext: d -= s - ext`. Candidates have s >= ext; smallest d wins, provided the look distance (no target: D of section 5; target: v*ttc) is < 1000 (otherwise only P.found = 1).
   Target lateral `tlat = m`, or if s > ext: `near = the edge closer to the centre line; tlat = near + sgn(far - near)*ext*0.5`: **it passes as close to the centre as fits**. P.lo, P.hi = the interval, gap = its index*2, P.found = 1. No candidate: P.lo, P.hi = first interval, gap = -1.

### 6.2 Traffic (0x4e6e40): 0 = nothing to do
```
no target car: return 0
r = 1; want = 0
if found:
  R = clamp((a > 0 ? v*v/a : 0) + W*0.5, 5, 1000);  dy = tlat - lat
  ingap = want = (lo <= lat - W/2 and lat + W/2 <= hi)
  if close > 0:
    x = sqrt(max((R - |dy*0.5|)/R, 0));  need = acos(x)/(2 pi) * (2 pi R) * 2 / v + 0.5     # two arcs, seconds
    spare = ttc - need
    if spare < 10:  if ttc > need: r = ttc/need;  r = clamp(r, 0.5, 100);  radius = R*r
    want = 1
  # hysteresis 0x4e6db0
  if ingap: found = 1
  elif (gap2 < 0 or gap != gap2) and spare <= 0.5: found = 0    else: gap2 = gap
if not ingap and radius[node] < 500 (signed) and sgn((lo+hi)/2) == sgn(radius[node]):
    return r > 0.5 ? 0 : follow_car()                        # does not start a pass towards that side of a bend
return (want and found) ? pass_car() : follow_car()
```
(acos and 1/(2 pi) = 0x55e58c 0.159154937, 2 pi = 6.28318548. spare, radius are 0 when not computed. Standing still, `need` is infinite or, with dy = 0, no number; the tests of `spare` compare the bits as integers, so both count as "no time left".)

- `pass_car` 0x4e7760, id 1: not ingap: `offset = sgn(tlat - lat)*max(radius - sqrt(max(radius^2 - v^2, 1)), 0)` (the sagitta after 1 s, used as the offset from the racing line); ingap: hold the lateral: `offset = lat - line[node(wrap(u + max(v*0.5,1)/len))]`. speed 200, pedals 3.
- `follow_car` 0x4e7150, id 7: `need = a > 0 ? close/a*close + 5 : 5`. If dist < 5 and v > 5: `tuck_in()` id 13: target speed **0**, offset = off (full braking until the gap opens). If dist >= need: return 0. Else follow_line's offset and `half = need*0.5`;
  dist < half or a*0.5 < close: speed = v - close*1.1f; else `speed = (v - o.v)*clamp((dist-half)/half, 0, 1) + o.v`; at least 0.
- `alongside` 0x4e7670, id 4 (whenever the target is beside; always succeeds): `offset = clamp(tlat - line[node(wrap(u + max(v,1)/len))], P.lo, P.hi)`. speed 200.
- `follow_line` 0x4e7380, id 8, the default:
```
k = clamp((v-10)/30, 0, 1)
p = wrap(i*0.16f*14 + u);  w = ((min(p,.5) - (max(p,.5) - .5))*4 - 1)*var        # triangle wave over the lap: -var at u=-phase, +var half a lap later
lim = max(hw - 1, 0);  w = clamp(w, min(-lim, rl), max(lim, rl))
offset = clamp((w - off)*k + off, min(-lim, off), max(lim, off));  speed 200
```
Rivals therefore weave slowly around the racing line, once per lap, by at most 1.5 / 1.0 / 0.95 m; phase by grid index. Below 10 m/s they keep their present offset.

## 7. Mode extras (after thinking, also when a recovery behaviour ran)

### 7.1 OVERTAKE (mode 4, 0x4eaae0)
`h` = next car **behind** in race order (the last one gets the leader). If h is the human (type 5) and |progress difference|*len < 200: `x = h.lat - lat; m = min(both road widths)*0.5 - W*0.5`; if |h.lat| < m: `q = (clamp(v,10,30)-10)*0.05; q = |q*q*tuning(OTMOD)*x|; offset = clamp(x, -q, q)`.
Always: O.speed = **30 m/s**; `a = max(a*AI_OVERTAKE_POWER_MODIFIER, 7)`. And in apply(): **brake = 0** (OVERTAKE rivals never brake). OTMOD 0 = no blocking; the sign is irrelevant.

### 7.2 RELAY (mode 8, 0x4ea880)
cur = the car carrying the baton (0x8e1354[team]), nxt = the team mate being started (0x8e135c[team]); nothing for other cars.
- I am cur: `side(nxt)`; g = distance ahead to nxt. g <= 10/len (sic: metres against 10/len) or g >= len/2: speed 0. Else speed = unlimited, b = braking distance from v to nxt.v; if b > 0 and g - 10 < b: speed 0.
- I am nxt: `offset = lane - line[node(wrap(u + max(v,1)/len))]`, lane = -2 for an even car+0x1dc, +2 for odd. If nxt.progress - cur.progress <= 30/len: speed 25. Else if nxt.v - cur.v > -5: speed = cur.v - 2.5; speed = max(speed, 25).
- `side(h)` (0x4ea530) only if my progress < h's: x = off + (h.lat - lat), limited to +-|q*q*x| as in 7.1 (no OTMOD). If a target car n is beside me: z = lat + offset - h.lat; if (n.lat - lat > 0 or < 0) and z < W: n not ahead: speed = n.v + 20; n ahead and AI: speed = max(n.v - 5, 10); offset = rl + off - rl(progress + v/len).

## 8. Apply (0x4e6ce0)

Steering, types 2 and 3: keep_wheels(-1) (rolling backwards); else `point = line_point(wrap(u + dist/len), offset)` with dist = D (section 5) or O.look (type 3); `dir = normalised(point - position)`.
Pedals, type 3 (0x4e9fa0): `dv = scan(braking distance v -> 0, 1.0)`; `if speed < v and speed - v < dv: dv = speed - v`; dv < 0: accel 0, brake dv; else accel dv, brake 0. Then
- 0x4e84f0: A = max over wheels of clamp(slip angle in degrees/90, 0, 1), B = max of clamp(slip%/100, 0, 1); if A >= B and B > 0.5: accel = 0.5.
- 0x4e8580 slide: n = normalised velocity; if v > 5 and |dot(n, forward)| < 0.97: dir = n (steer into the slide), accel = 0.
Mode 4: brake = 0.

## 9. Pedals (0x4e03c0)

`throttle = clamp(accel/a, 0, 1); brake = clamp(|brake|/a, 0, 1)` (both 0 if a <= 0). `m = STEERING_ANGLE_ARRAY[0] in rad` (0x512530 at speed 0; COBRA 0.51504663); `steer = clamp(dot(right, dir), -m, m)/m`.
car+0xfc, +0xe0, +0xf8. MODEL: throttle > 0: accA(+0x28) = throttle, brkA(+0x2c) = 0; else accA = 0, brkA = brake. MODEL+0x44 = steer (what the model does with it per speed: tyres spec). So dv of 1 m/s gives throttle 1/a (~0.05): the AI eases near the corner speed, and is flat out when dv >= a.
AI cars: automatic gears, no TC/ABS, unquantised controls, tyre bonus x1.5 while boosting (drivetrain and tyre specs).

## 10. Boost (mode 2 only, 0x4ea1e0; called every substep that reaches stage 4, but adds the whole **tick** time dt = 0x8e3550 each time)

Not while the own boost burns or progress <= 0. q = car+0x200 (starts at -5), H = the human nearest in progress (none: q unchanged).
```
m = boosts > 0 ? max(u*boosts, 0.5) : 1
gap = (progress - H.progress)*len;  near = 1 - clamp(|gap|/80, 0, 1);  x = 0;  duel = no
near > 0: x += dt*0.125          progress > laps - 250/len: x += dt*near      H boosting: x += dt*0.5*near
0 < gap < 50: x += dt*0.22222222*near, duel    elif gap > -50: x += dt*0.25*near, duel    elif gap < -75: x += dt*1.3333334
n = q + x*m
if n <= 0.9 or (straight and (not duel or -150 < gap < 100)): q = n         # else q unchanged
if q >= 1: q -= 10 (also when the start is refused), fire (0x4dd650: race state 3, a charge left, none burning: 7 s, MODEL+0x74 = 2)
```
`straight` = no node with |radius| < 50 in the next 250 m. (The "last quarter, more than one boost left: double" line multiplies 0.) At -75 .. -50 m nothing but the 0.125 term is added.

## 11. After the finish

0x49f120 -> 0x4e6210: every car with control 5 or 6 gets type 1 at once (0x4e6270), its MODEL inputs are cleared (0x50c760), vibration and wheel force of the player off (0x498510 with 0). Then 0x477c80 removes the whole stack of input bindings, the race's and the "Event Stop" below them (seen in memory: `Time acceleration Events`, `Model Events`, `Event Stop` before, nothing after); it is not a queue of events. From the next substep it is an ordinary AI car: skill of grid index 0, limits and **reduced engine power** (section 4), racing line, traffic. There is no blending from the player's inputs. Without humans the
catch-up reference becomes the AI mean. The other cars simply continue; finished AI cars also drive on at race pace.

### Live reference: QRACE_1 (JAPBF, 4407.4 m; grid index 1 VISOS, 2 TICKFORD_TS50, 3 SHELBY_GT500, 4 EX_PERFORMANCE, 5 COBRA; player 0 CAPRI_RS2600_EV)

`scripts/reference/probes/ai-driver_race.py`, about 9 drawn frames per second, substep 0.0166 s; T = seconds since GO, progress in laps / speed in m/s. "handed over": the player's car is AI from GO, so nobody is human and the catch-up reference is the AI mean. A race is not repeatable to the metre
(the tick length follows the frame rate), so compare within a few percent. The logged power equals section 4 (numbers under the table).

| run | car | T 2 | 5 | 10 | 20 | 30 | 45 | 60 | 80 | 100 | lap 1 done | max m/s |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| EASY, player parked | 1 | -.0176/9.6 | -.0068/20.6 | .0191/22.5 | .0698/22.7 | .1229/23.7 | .2134/27.4 | .2992/23.7 | .4186/34.8 | .5853/39.4 | > 125 | 46.2 |
| (all rivals c = -1) | 3 | -.0064/19.4 | .0081/23.0 | .0372/27.4 | .1066/32.7 | .1806/32.6 | .2911/29.0 | .4097/42.7 | .5861/40.8 | .7812/32.4 | > 125 | 49.1 |
| | 5 | .0034/21.4 | .0221/29.7 | .0554/29.7 | .1234/31.9 | .1956/29.5 | .2993/29.2 | .4126/40.6 | .5892/41.5 | .7770/29.1 | > 125 | 48.1 |
| EASY, handed over | 0 | -.0222/11.9 | -.0084/28.0 | .0263/37.3 | .1389/58.3 | .2375/44.3 | .3706/43.7 | .5238/41.7 | .7443/43.7 | .9155/35.0 | 110.2 | 58.6 |
| | 3 | -.0063/20.7 | .0108/30.4 | .0496/37.5 | .1490/40.7 | .2299/37.6 | .3634/46.7 | .5198/41.0 | .7421/44.0 | .9074/30.7 | 111.4 | 55.9 |
| | 5 | .0037/22.8 | .0233/33.3 | .0614/35.3 | .1516/43.7 | .2466/40.1 | .3730/43.5 | .5248/41.6 | .7434/42.3 | .9007/30.2 | 112.1 | 56.3 |
| HARD, handed over | 0 | -.0189/20.4 | -.0041/37.7 | .0549/53.2 | .1916/47.7 | .2874/36.7 | .4678/55.3 | .6421/58.2 | .8645/34.2 | 1.0723/55.1 | 94.2 | 64.2 |
| | 3 | .0029/40.1 | .0284/59.1 | .0898/51.7 | .2111/42.4 | .3042/45.4 | .4720/50.5 | .6430/57.4 | .8639/31.1 | 1.0663/50.2 | 94.9 | 63.8 |
| | 5 | .0110/37.8 | .0351/56.4 | .0988/57.0 | .2212/42.9 | .3124/42.0 | .4829/46.2 | .6529/59.5 | .8684/32.6 | 1.0748/54.6 | 94.2 | 62.1 |
| MEDIUM, crash | 0 | -.0226/1.3 | -.0266/13.1 | -.0112/30.9 | .1048/62.1 | .2220/38.9 | .3682/49.0 | | | | | 62.9 |
| | 3 | -.0049/24.3 | .0180/38.8 | .0672/47.0 | .1826/46.2 | .2754/26.1 | .4175/45.8 | | | | | 54.3 |
| | 5 | .0051/29.2 | .0336/53.7 | .0904/50.1 | .2067/38.6 | .2950/32.1 | .4398/47.0 | | | | | 55.9 |

"MEDIUM, crash": Up + Left held from GO, the player's car given to the AI at T = 6.26 (47 s traced). Skills in memory .595, .597 ... .605 as in section 2. The AI took over at once with full lock (steer -.88, throttle 1), was "off the road" (id 10) for 0.3 s and then on the racing line.

Share of frames per behaviour, cars 1-5: racing line 70-99.9 % (parked), 66-92 % (handed over); alongside 0-6 % / 6-16 %; passing 0-25 % / 5-22 %; follow, tuck in < 1 %; off the road <= 1.2 %; reverse and spin turn never (neither in the MEDIUM run). In the parked run two of the five cars never braked.
Logged MODEL+0x154 against the formula of section 4, all frames: median difference 3e-8, 9e-5, 2e-7 and (MEDIUM) 3e-6 (larger ones are frames where c changed between the two reads).

### Recovery with the original physics (emulator, `ai-driver_recover.py`, whole substeps from the race0 snapshot, car 1, road 10.01 m wide)

| start | what happened (t s: id, heading h, speed) |
|---|---|
| nose at 90 degrees to the road, lateral +3, 1 m/s | 0: id 8, full right lock, throttle 1. 0.71: nose touches the wall, **id 11**, h .20, full left lock, brake 1. 1.96: id 8, h .93. 2.61: nose at the other wall, id 11 again. 5.38: tail near a wall ends it, id 8, h .45. 6.97: h .99, drives on |
| facing backwards while still moving along the track at 21.9 m/s | 0: id 13 (rolls the wrong way: brakes, wheels held). 2.59: id 0, h -.58, 4.8 m/s, full right lock, throttle .78. 2.99: id 8 (h > -0.1). 4.98: h .99, 18.6 m/s |

So a car facing the wrong way **on** the road never uses the spin turn (id 14); that starts only from "off the road".

The spin turn with the original physics (`sim-ai_vectors.py recover`, whole ticks, first rival, road of FLORB 10.1 m wide), put 14 m left of the centre, turned by 160 degrees, at 30 m/s:
0: id 14, throttle 1, steers back (.39). 0.65: on the road, id 0, handbrake .7, brake 1, full right lock. 1.48: id 8, h -.09. 1.91: nose at the wall, id 11. 3.39: id 8, h .93. 3.98: h 1, drives on.
Below 22 m/s the handbrake is not used and the car makes a wide curve beside the road; at ALASBF (25 m/s, turned by 120 degrees to the right, open snow) it did not find back within 6 s.

### Whole races of the port

The Rust tick alone, started once from the original's memory, against the original's own tick (`sim-ai_vectors.py loop`): every bit of cars, engines, drivers, bodies, slots and rules after each listed tick (0.0166 s).

| race (all cars AI unless noted) | ticks compared | result |
|---|---|---|
| RACING: JAPBF EASY, FLORB HARD, DESBF MEDIUM, DTOWN1F HARD, ENGCF EASY | 1, 60 .. 3000 (JAPBF 600, ENGCF 5000) | equal |
| RACING_BOOST: PACBF EASY and HARD | 1 .. 5000, 1 .. 3000 | equal |
| OVERTAKE OVAL1F MEDIUM; DUEL FUKUOKA HARD; RACELINE ALASAF HARD; RELAY JAPBR HARD; ELIMINATION ENGBR MEDIUM; SECONDS_OUT DESBF EASY | 1 .. 3000 | equal |
| DRAFTING OVAL2F MEDIUM | 1 .. 1200 | equal; then the port needed a HUD message that was not written yet |
| split screen ENGAF MEDIUM, two humans at full throttle, two rivals | 1 .. 1800 | equal |
| JAPBF with rows 1, 26 and 32 of the frame table | 1, 60, 300 | equal |

(After tick 1 of JAPBF eight last bits of wheel directions differ: the emulator's `cos` of 7e-9 is 1, a real x87 gives 0.99999994 like the port. Not compared here: cameras, particles, lamps and moving parts, which have tests of their own.)

Recoveries: all six cars of JAPBF put beside the road, against the walls or backwards at up to 35 m/s and left alone: id 14 in 585, id 11 in 450 and id 0 in 830 car ticks of 700 ticks, no difference. Finish: the human crosses the line with full throttle, his car goes on under the AI for 7 s in traffic, no difference.
Both also come up by themselves in ordinary races: id 11 in 33 car ticks of 50 s of RACING_BOOST on PACBF, id 14 in 10 of 50 s of RACELINE on ALASAF, both at HARD.

## 12. Not determined
Nothing in the AI. Left out of the port because nothing reaches or reads it: assertions; the clamps of the pass time below 0.5 and above 100 (time / need is above 1 and below 21 there) and of values that cannot leave their range; the last argument 0 of 0x4ea530; MODEL+0x150.
