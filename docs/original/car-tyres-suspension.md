# Tyres, wheels, suspension, ground contact, surfaces, aerodynamics, steering, slipstream

Original: `game/fr3.exe`, `physics.c` part (0x004fc000..0x00508500) and `model\model.c` (0x0050b1f0..0x00513000). Read from the machine code.
Two probes make every statement executable:
- `scripts/reference/probes/car-tyres-suspension_model.py`: each formula below as plain Python (chopped f64 operations, truncating f32 stores), compared with the original code in the
  emulator on random states (section 15: **0 bits differ**). **It is the authoritative form of this spec**, including the exact points where a value is stored; `--vectors` prints section 14.
- `scripts/reference/probes/car-tyres-suspension_sim.py`: runs the ORIGINAL full substep on an infinite plane for any car, controls, step rate and
  surface, and prints the trajectory: the acceptance test for a port (section 16).
- `scripts/reference/probes/sim-tyres_vectors.py`: single calls of the original on random states and inside whole race ticks, as memory images for the Rust port (`fr3-sim/tests/sim-tyres.rs`, section 15).
- `scripts/reference/probes/sim-tyres_live.py N OUT`: whole races of the running game, tick by tick, for `fr3-sim/tests/sim-tyres_race.rs` (section 15).
- `scripts/reference/probes/car-tyres-suspension_live.py N`: the same port compared with the functions of the RUNNING game (section 15).

Companions: `car-drivetrain.md` (engine, brakes, wheel spin, TC/ABS; its MODEL table is used here), the physics-core spec (rigid body, body and wall contacts).
Correction to the drivetrain table: MODEL `+0x44` is the steering **input** -1..1 (quantised to 1/127 for humans); the front angle in radians is `+0xcc`.

**Arithmetic** (physics-core.md section 1; the live control word gives 53 bits, round toward zero): every `+ - * / sqrt` is rounded to 53 bits **toward zero**, and every store to memory **truncates** to f32. The formulas below do not mark the stores; the model probe does (`S(..)`).
**Ordinary (nearest) f64 operations with truncating stores are not enough here** (they are for the integrator; `F64=1` runs the probe that way: 6 % of the tyre values get other bits). Two places decide it: `Fx = F/W.b0*ROAD_GRIP` with W.b0 = ROAD_GRIP (every AI car, all the time): the chopped quotient makes Fx one f32 step smaller than F, nearest gives F;
and the normalisation of near-unit vectors (0x42b6d0), where `x*(1/l)` gives 0.99999994 instead of 1.0 (camber `W.b8`, slip angle). Use the chopped operations of physics-core.md section 1 (two_sum / mul_add) at least there.
The truncation is visible: `u = v/|v|` is slightly too short, so driving dead straight gives a slip angle of about 0.000345 rad (acos(0.99999994)), not 0, and a lateral target of cy = 0.0026 (about 65 N per wheel). Its sign follows the last bits of the side speed (s = +1 at exactly 0), so it opposes any drift and the car still runs straight (section 16: |x| < 1e-6 m while undisturbed). A port that rounds to nearest gets 0 here.

Conventions: `clamp`, `lerp(a,b,t) = (b-a)*t + a`. `S` = substep dt (0x5948c8), `1/S` (0x5948d0),
`T` = tick dt (0x8e3550, `model_dt` 0x594a7c). Left-handed axes: x right, y up, z forward. Matrix rows: row0 right, row1 up, row2 forward (stride 16).
`cross(a,b)` is the ordinary formula; the velocity of a point is written `V + cross(r, w)` with the original's w (positive yaw turns forward towards +x).
Wheels 0 FL, 1 FR, 2 RL, 3 RR; `a` = 1 front, 2 rear. "human" = control type 5 (car+0x11c), "AI" = 1. `g` = 0x5948e0 = **12.753** (9.81 * 1.3), `1/g` = 0x5948c4 = 0.07841292.
**speed** (state+0x234, 0x8f256c, entity data +0xd4) = |V - bodyUp*dot(V, bodyUp)|: the length of the velocity in the car's own floor plane, never negative (also when reversing or sliding sideways). Written by 0x512ad0 after the model step of every substep, so every reader in the next substep sees the old value.
Shipped step: S = T = 0.0166, one substep (60 Hz display); 0.0083, one substep (120 Hz and more). With one substep all factors T/S are 1 (race-flow.md has the table).

## 1. Order inside a substep (per tick n substeps k = 0..n-1)

1. `0x4fd070(k)`: for each body refresh world offsets `p+0x50 = M*p.local`, `W+0x50 = M*anchor`, CG offset ph+0x6c = M*ph+0x3c, w (ph+0x8c = M * body-axes w; **latched here for the whole substep**), heading ph+0x1c = atan2(fwd.x, fwd.z);
   then the ground probes (0x501e30, section 4).
2. `0x4fd5e0(k)`: per body 0x5018f0 (cars: 0x502760: first the body points push the car out of the ground (collision.md 5), then sections 5 and 6: contact test of the 4 wheels, then wheel by wheel suspension state and **tyre forces**), walls 0x504ff0, body pairs 0x503830; then per body the integrator 0x4ff090
   (section 7) and the angular damping coefficients 0x4fdbf0 (section 12); force and torque accumulators are cleared after the integration; 0x4fcb90 replaces NaN or out-of-range values (position 99999, velocities 0) and deactivates the body.
3. `0x50c910(k)`: the car model. For k = 0 all of it: overturn check, pedals and steering input, slide flags and boosts (0x50cef0), grip factors (section 9; humans only), engine..gearbox, camber (10), anti-roll (11), steering (8), Ackermann (8), differential, brakes, wheel x offsets (section 3), wheel spin, skid state, TC/ABS, slipstream and aero (12, 13).
   For k > 0 only grip factors (0x50cb42 is outside the k = 0 branch, and uses the tick's dt T each time), brakes and wheel spin. Publishing (0x512ad0) follows for every k; for the human in system state 6 (running) also rumble and force feedback (section 17). Inactive bodies (ph+2 = 0) are only published.
So model forces (camber, anti-roll, aero, boost, brakes) act in the **next** substep's integration, springs and tyres in the same one. Once-per-tick forces are applied in one substep, hence the factor T/S on them.

Before a race, 0x4f9eb0 settles all cars: global state 5, T = 1/30, S = 1/50 (0x5948ac = 50 Hz), 150 full rounds of 1-3 with k = 0 (3 s), then state 6; the published wheel travel (state+0x240) is saved and restored around a reset of the state record.
(These are values of the *system* state 0x8f2060.) The **race state** is still 2 (loading) and [0x8d9780] = 0, so the integrator zeroes the horizontal displacement: the cars drop straight down from the placing height, **0.5 m above the ground** under the origin (0x50bc40), aligned to the ground normal of wheel 0's probe (0x50c090), all p.y = 0, neutral gear (0x50b8d0).
Each point then starts with probe 1 at the ground under it, probe 2 = probe 1 + bodyForward*1.0 m, both normals equal, e8 = e4, ec = 0, active (0x50b1f0). Section 16 lists the resulting pose.
0x4fda80(slot, 0) only writes output fields of the slot: +0x1f8 = 1, +0x20c (gear) = 2, +0x204, +0x208, +0x224, +0x228, +0x234 (speed) = 0, +0x210[4], +0x240[4], +0x250[4], +0x260[4], +0x270[4], +0x280[4] = 0, +0x230 = 1000, +0x22c (rpm) = 1500, +0x238 = +0x23c = 100, wind = 0, +0x2e0 = 0. No physics state changes.

Force helper `body_add_force` 0x4fe350(point eax, vector edx, scalar k, part id, phys): `force += vec*k; torque += cross(vec, point - CGoffset)*k` (points are offsets from the model origin, in world axes).
Accumulators: body+0x490 force, +0x440 torque.

## 2. Data

Record offsets start at the 20-byte name. Pairs are (front, rear) and are indexed `base + 4*a` (`base` = first offset - 4).

SETUP (state+0x294, `cars\carsetup`): +0x18 RELAXATION_LENGTH, +0x70/74 ANTI_ROLLBAR_STIFFNESS, +0x7c/80 ANTI_DIVE_STIFFNESS (**only +0x7c is used**), +0x88/8c SUSPENSION_MOE `K`, +0x94/98 SUSPENSION_DAMPING `D`,
+0xa0/a4 SUSPENSION_NATURAL_LENGTH `L0`, +0xac/b0 = 1/L0, +0xb8/bc SUSPENSION_MIN_EXTENSION, +0xc4/c8 SUSPENSION_MAX_EXTENSION (both negative numbers), +0xd0/d4 UPPER_TIE_LENGTH, +0xdc/e0 LOWER_TIE_LENGTH,
+0xe8/ec INNER_TIE_SPACING, +0xf4/f8 OUTER_TIE_SPACING, +0x10c/110 WHEEL_TOE_IN (0 in all shipped data), +0x58/5c AEROFOIL_ANGLES, +0x64/68 CAR_GROUND_CLEARANCE (added to the initial y of body contact points: 4, 5 front value, 6..9 rear value).
**The simulation does not read WHEEL_SPACING (+0x100/104), ANTI_DIVE_STIFFNESS[1] (+0x80), BRAKE_PAD_FRICTION or WET_MAGIC_GRIP_PERCENTAGE**: a read watch on these fields of all cars during complete game ticks recorded no access. The physical track width comes from the car model (section 3); WHEEL_SPACING only places the drawn hubs (render-cars.md).

TYRE (state+0x2b4 front, +0x2b8 rear): +0x14 parent, +0x18 ROAD_MAGIC_GRIP_NUMBER, +0x1c OFFROAD_MAGIC_GRIP_NUMBER (both times 0x594d4c = 1.0), +0x20 WET_MAGIC_GRIP_PERCENTAGE (never read),
+0x24 TYRE_GRIP_DEPTH, +0x28 RADIUS `R`, +0x2c TYRE_PATCH_LENGTH, +0x30 WIDTH, +0x34 MASS `m`, +0x38 1/m, +0x3c 1/R, +0x40 ROLLING_RESISTANCE, +0x44 LONGITUDINAL table (9 rows x 11), +0x48 LATERAL table (10 x 21),
+0x4c VERTICAL_LOAD[10], +0x50 CAMBER_THRUST[10], +0x54 SOUND_INFO. INHERIT_TYPE copies the scalars; a table that is not authored is 0 and is looked up through the parent chain.
All shipped cars therefore have values; there are no built-in defaults (an unauthored value is 0).

CONTROL (state+0x298, `cars\ctrldata`): +0x18, +0x1c = 1.0 (set by the loader; factors of the steering angle and rate), +0x20 DPAD_INPUT[10], +0x48 JOYPAD_PC_INPUT[10], +0x70 WHEEL_INPUT[10], +0x98 WHEEL_ANGLE[10], +0xc0 STEERING_ANGLE_ARRAY[10], +0xe8 STEERING_ANGLE_MAX_SPEED,
+0xec STEERING_SPEED_ARRAY[10], +0x114 STEERING_SPEED_MAX_SPEED, +0x118 STEERING_RETURN_SPEED. The first column of the arrays is discarded (row index = position); the PS2 and XBOX arrays are parsed and thrown away.

BODY (state+0x2a0): +0x24 aerofoil list, +0x3c MODEL_CD_FACTOR, +0x40 MODEL_DOWNFORCE_FACTOR.

SURFACE (`surface.dat`, table 0x8f9574, 0x24 bytes per type id): +0x00 RUMBLE, +0x04 type id, +0x08 u8 EFFECT_TYPE, +0x09 u8 SURFACE_SCALE_BUMPS, +0x0a u8 VALID_RACING_SURFACE, +0x0c DRAG, +0x10 FRICTION, +0x14 BUMP_AMPLITUDE, +0x18 BUMP_FREQUENCY,
+0x1c SURFACE_AI_GRIP_MODIFIER (clamped 0..1; all 1), +0x20 SURFACE_SINK_FACTOR. Loader 0x523440; tag order in the file is fixed.
Ids: 0 INVALID, 1 DIRT_ALASKA, 2 GRAVEL_ALASKA, 3 SNOW_ALASKA, 4 SNOW_DRIVEABLE_ALASKA, 5 STREAM_ALASKA, 6 TARMAC_ALASKA, 7 WOOD_ALASKA, 8 CONCRETE_ENGLAND, 9 DIRT_ENGLAND, 10 GRASS_ENGLAND, 11 GRASS_GRIPPY_ENGLAND, 12 GRAVEL_ENGLAND, 13 LEAVES_ENGLAND,
14 TARMAC_ENGLAND, 15 TARMAC_MOTORWAY_ENGLAND, 16 DIRT_JAPAN, 17 GRASS_JAPAN, 18 TARMAC_JAPAN, 19 CONCRETE_OVAL, 20 GRASS_OVAL, 21 KERB_OVAL, 22 SAND_OVAL, 23 TARMAC_OVAL, 24 DIRT_PACIFIC, 25 GRASS_LONG_PACIFIC, 26 GRASS_SHORT_PACIFIC, 27 SAND_PACIFIC,
28 SAND_WET_PACIFIC, 29 SEA_BED_PACIFIC, 30 SEA_SHORE_PACIFIC, 31 STREAM_FAST_PACIFIC, 32 STREAM_PACIFIC, 33 TARMAC_PACIFIC, 34 WOOD_PACIFIC, 35 CONCRETE, 36 GRASS, 37 GRAVEL, 38 PAVING, 39 STONE, 40 STREAM, 41 TARMAC, 42 WATERFALL, 43 WOOD, 44 UNKNOWN.

Texture to surface: at track load 0x523290 / 0x5233b0 compare each track texture name with all 45 type names, `strnicmp(typeName, textureName, len(typeName)) == 0`, longest type name wins; no match = UNKNOWN = the track's DEFAULT_TRACK_SURFACE (0x501870 builds map 0x8f2070[texture index]).
Vehicle MATDATA.DAT has nothing to do with tyres (MOVEABLE, SPARKABLE, MASS_SCALING_FACTOR, COLOUR for loose objects).

DRAG, FRICTION, BUMP amplitude, frequency, SINK by id in memory (checked against the file):
1: 0.018, 0.95, 0.04, 0.8, 0.02;  2: 0.75, 0.93, 0.02, 0, 0.01;  3: 1, 0.85, 0.03, 0.5, 0.02;  4: 0.018, 0.95, 0.04, 0.8, 0.02;  5: 1, 0.95, 0.04, 0.4, 0.02;  6: 0.001, 0.95, 0, 0, 0;  7: 0.05, 0.9, 0.01, 0.75, 0;  8: 0.01, 0.85, 0.04, 0.8, 0.02;  9: 0.5, 0.9, 0.01, 0.8, 0.02;  10: 5, 0.8, 0.007, 1, 0;  11: 0.001, 0.95, 0, 0, 0;  12: 2, 0.72, 0.04, 1.2, 0.01;  13: 0.1, 0.9, 0, 1, 0;  14: 0.001, 0.95, 0, 0, 0;  15: 0.001, 0.95, 0, 0, 0;  16: 0.01, 0.9, 0.01, 1.2, 0.01;  17: 5, 0.55, 0.03, 0.5, 0.02;  18: 0.02, 0.95, 0, 0, 0;  19: 0.2, 0.95, 0, 0, 0;  20: 0.5, 0.5, 0.028, 0.75, 0.05;  21: 0.01, 0.85, 0.03, 3, 0;  22: 0.04, 0.6, 0.02, 1, 0.05;  23: 0.02, 0.95, 0, 0, 0;  24: 0.02, 0.93, 0.03, 1.2, 0.01;  25: 1.5, 0.75, 0.028, 0.75, 0.05;  26: 1.5, 0.9, 0.03, 0.5, 0.02;  27: 0.1, 0.95, 0.03, 1, 0.05;  28: 4, 0.4, 0.04, 0.8, 0.02;  29: 40, 0.4, 0.04, 0.8, 0.02;  30: 5, 0.4, 0.04, 0.8, 0.02;  31: 1, 0.9, 0.007, 2.5, 0;  32: 1, 0.9, 0.007, 2.5, 0;  33: 0.02, 0.95, 0, 0, 0;  34: 0.02, 0.94, 0.04, 0.5, 0;  35: 0.02, 0.95, 0, 0, 0;  36: 0.5, 0.5, 0.028, 0.75, 0.05;  37: 5, 0.82, 0.075, 1, 0.1;  38: 0.01, 0.9, 0.008, 3, 0;  39: 0.01, 0.9, 0.007, 2.5, 0;  40: 1, 0.9, 0.007, 2.5, 0;  41: 0.001, 0.7, 0, 0, 0;  42: 1, 0.85, 0.01, 0.75, 0;  43: 0.002, 0.95, 0.025, 0.75, 0.

TRACK_TERRAIN_TYPE (track record +0x74): 1 OFFROAD, 2 OVAL, 3 ROAD. It alone selects the grip number (section 9), not the surface under the wheel.

## 3. Wheel state

Contact point record `p` = ph+0x9c + i*0x10c (0..3 wheels, 4..13 body box points): +0x00 [5] local position of the contact point, one vec4 per integrator stage (x; **y = height of the tyre's lowest point in the body frame**; z), +0x50 world offset, +0x60 kind (2 = wheel, 1 = body), +0x64/68 texture / material id,
+0x6c friction, +0x70 restitution, +0x74 ground normal, +0x84 probe direction, +0x94 ground point, +0xa4/b4 probe 1 point/normal, +0xc4/d4 probe 2 point/normal, +0xe4 probe length, +0xe8 progress, +0xec time on surface, +0xf0 bump height, +0xf4 1/|p2-p1|, +0xf8 mesh cache, +0xfc u8 grounded,
+0x100 W, +0x104 u8 index, +0x105 u8 active, +0x106 u8 surface id, +0x107 u8 part id, +0x108 u8 spin state (drivetrain).

Wheel record `W` (0x158 bytes): +0x00 basis rows right/up/forward of the contact patch, +0x40 anchor (hub) local, +0x50 anchor world, +0x60 wheel direction (sin, 0, cos of the steer angle), +0x70 tyre force world (negated sense), +0x80 relaxed lateral force, +0x90 lateral force, +0x98 longitudinal force for the wheel spin,
+0xa0 lateral force available at 14 degrees, +0xa4 longitudinal force available at 14 % slip (both read by the AI), +0xa8 grip force F, +0xac friction used, +0xb0 grip number, +0xb4 extra grip (always 0), +0xb8 camber against the body (rad), +0xbc camber against the ground, +0xc0 its cosine, +0xc4 rpm, +0xc8 angle step, +0xcc angle,
+0xd0 steer angle, +0xd4 slip angle (rad), +0xd8 slip percent, +0xdc signed cos of the slip angle, +0xe0 signed slip percent, +0xe4 lateral coefficient, +0xe8 longitudinal coefficient, +0xec last deflection change, +0xf0[5] spring force, +0x104[5] acceleration, +0x118[5] damper force, +0x12c[5] vertical velocity, +0x140[5] deflection, +0x154 driven.

**Anchors** come from the car model, not from the data files: the translation of the nodes HUB_FRONT_LEFT, HUB_FRONT_RIGHT, HUB_BACK_LEFT, HUB_BACK_RIGHT; the right wheels are then overwritten with the left ones and x negated. After that **anchor.y += 0.3** (0x50c5e0).
`p.y` starts at 0, `x[s] = anchor.y - L0`, forces 0. z of the contact point = anchor.z.
Contact x (0x5101d0, once per tick, stage 0): `p.x = side*0.5*WIDTH*0.8 + anchor.x`, side = +1 for anchor.x >= 0 else -1.
Examples (x, y after +0.3, z): VISOS F (-0.7559822, 0.6703791, 1.42951) R (.., -1.51995); CAPRI_RS2600_EV (-0.6861004, 0.5914645, 1.146909), z rear -1.392689; TICKFORD_TS50 (-0.809271, 0.626602, 1.50165), -1.28994; SHELBY_GT500 (-0.738832, 0.6422, 1.490767), rear y 0.6421819 z -1.326478; EX (-0.8331, 0.6795, 1.2783), rear (-0.8358, 0.6790363, -1.3202); COBRA (-0.7517, 0.6205, 1.2041), rear (-0.7766999, 0.6205, -1.339501).

## 4. Ground under a wheel 0x5068a0 (every substep) with look-ahead probes 0x506d60
Bit-exact port: `contact_query`, `resample`, `probe_restart` in `collision_port.py` (collision.md section 4, also for the body points); step 3 is `bump` in the model probe.

The mesh is **not** sampled under the wheel each step. Each point keeps two samples and interpolates between them:
1. cur = body position + p.50. If p.e8 > p.e4, or p.e8 < 0 (p.e8 = the progress of the **previous** substep, so a pair is left one substep late and t exceeds 1 once), or |perp| > 0.25*p.e4 with perp = dot((n84.z, 0, -n84.x), cur - p.c4): take new probes:
   - dir = horizontal velocity of the point (V + cross(p.50 - CG, w), y = 0), normalised if its length is > 1 m/s, else the body forward axis (negated if dot(fwd, that velocity) < 0).
   - p.e4 = clamp(|dot(V, bodyForward)| * 0.125, 0.25, 5.0) metres (0.125 s ahead).
   - p2 = cur + dir*p.e4; p2 += cross(p2 - bodyPos, wb)*S, where wb is the angular velocity in **body** axes (state+0x530) used as if it were world axes (sic). p1 = cur. Walls (list 0x45e560 of the cell of cur, then of p2): p1 goes to 0.01 m in front of the nearest wall crossed by cur -> **old p1**; p2 goes to 0.05 m in front of **every** wall crossed by p2 -> p1, in list order, each test with the already moved p2.
   - ground query 0x4676b0 at p1 and p2 gives heights and normals (a4, b4 and c4, d4). It ignores y: the first triangle found that contains (x, z), searched from the point's last triangle (collision.md 3.5; the limit y + 11 is passed but not read). A miss uses cur.y and the normal in the point's query cache, i.e. that of its last query that found ground (0x4676b0, end), for b4 as for d4.
   - Then **p.e4 = |p2 - p1| in 3D** (this replaces the clamped length), p.84 = (p2 - p1)/p.e4 (3D), p.f4 = 1/p.e4; if p.e4 = 0: p.84 = (0,0,1), p.f4 = 1.
2. progress p.e8 = dot2D(cur - a4, n84) (x and z only, but n84 is the 3D unit vector: on a slope of angle b the progress at p2 is p.e4*cos(b)^2, sic); t = p.e8*p.f4; ground = lerp(a4, c4, t) (t **not** clamped), normal p.74 = lerp(b4, d4, clamp(t,0,1)) (not renormalised).
3. Wheels only: bump 0x5077f0: p.ec += S (starts at 0 on a new surface); lim = SINK * min(p.ec, 0.5)*2; sink = clamp(lim, -AMPLITUDE, AMPLITUDE) (so surfaces with amplitude 0 have no sink); p.f0 = sin(FREQUENCY * W.cc) * AMPLITUDE (W.cc = wheel angle in rad, not wrapped by this code); h = p.f0 - sink; ground += normal*h.
4. If `|h| - SINK < 0.01` (h = 0 for body points; false e.g. on GRAVEL while the bump is large): the material of the point's **cached triangle** p.f8 is read (0x466ed0). That is the triangle of the last ground query, i.e. the one under **p2**: the surface type changes as soon as the new probe pair is taken, up to 5 m before the wheel reaches it.
   Ignored when there is no material (nibble or byte fields all ones). When the surface **type** differs from p.106: p.ec = 0, W.c8 = W.cc = 0, p.68 and p.64 updated; p.106 = map[texture]. After a change of texture with the same type nothing is reset.
Ground point p.94, normal p.74. At 40 m/s a wheel therefore rolls on straight 5 m chords of the track.

## 5. Wheel contact and suspension state 0x502760 (wheels part; `wheels_contact` in the probe, bit-exact)

The contacts of all four wheels are tested first (0x50296e, after the body points have lifted the car, before their friction acts); each contact adds 1 to the body's count of touching points (phys+6). Then wheel by wheel:
For each wheel: dist = dot(bodyPos + p.50 - p.94, n). In contact (p.fc = 1) when dist <= TYRE_GRIP_DEPTH (0.1): a wheel up to 10 cm above the ground still grips. Otherwise p.fc = 0, W.a8, d8, ac, 90..9c = 0 and d4, dc, e4, e8 = 1, no tyre force.
In contact, d = -dist * (1 - |local n.x|) (local n = M^T n; positive d = below the ground). If d > 0, for **all five** stages s:
```
vup = dot(bodyUp, V + cross(p.50 - CG, w));  rel = d*(1/S) - vup
y[s] += d;  v[s] = max(v[s], rel);  acc[s] = 0
damper[s] = D * v[s]
spring[s] = -((x[s] + d) * K) * (1/L0)          // x is not updated here: d is ADDED to the old deflection (sic)
```
The tyre force of the wheel then uses this new spring[0]. A wheel hovering 0..0.1 m above the ground (d <= 0) keeps spring and damper of the last integration and still has a tyre force.
(The clamp of d to the travel limits is computed but its result is only subtracted for an unused maximum.) Then tyre forces, section 6.

Effect of v = max(..): even at rest D*v carries part of the weight. The rest state is a limit cycle of the algorithm, not `K*x/L0 = m*g/4`; do not compute the static height analytically (section 16 gives it).

## 6. Tyre force 0x4ff9d0 (per grounded wheel, every substep)

```
if i <= 1: basis from n and angle A = W.d0 + heading:  up = n; fwd = norm(sin A, -(n.x sin A + n.z cos A)/n.y, cos A); right = cross(up, fwd)     (identity if |n.y| <= 1e-4)
else:      right = cross(n, bodyFwd); fwd = cross(right, n)                                        (not normalised)
load = spring[0]*(1/g) + m                                                                       // kg; no damper, no anti-roll
if load <= 0: outputs zeroed as in section 5, return
v = V + cross(p.50, w)       // latched w; p.50 is relative to the model origin, NOT to the CG;  v is not projected onto the ground
sp = |v|; u = v/sp
ws = rpm*(1/60)*R*2pi;  vl = dot(v, fwd)
slip = vl == 0 ? 20 : clamp(|1 - |ws/vl||*100, 0, 100);   sg = ws > vl ? -1 : 1            // vl = 0 only when exactly 0
F = grip(load)                                                                                   // below
Fy = F;  Fx = W.b0 > 0 ? F/W.b0*ROAD_GRIP : F
if boost (MODEL+0x74) > 0:  Fx *= 2;  Fy *= 1.25;  Fy *= AI ? 1.5 : 1.25
t = clamp((0.4*sp)^4, 0, 1)                                                                      // 1 from 2.5 m/s
c = min(|dot(fwd, u)|, 1);  ang = acos(c);  s = dot(right, u) < 0 ? -1 : 1
cx = longTable(slip, ang);  cy = latTable(slip, ang)
X = cy*s*Fy;  Z = cx*sg*Fx
if |rpm| > 60 and RELAXATION != 0:   k = |W.c8*(1/2pi)*RELAXATION|;  if |W.80| > |X|: k *= 5;   X = (X - W.80)*min(k,1) + W.80;  W.80 = X
else W.80 = 0
W.a0 = latTable(slip, 0.244346097)*Fy;  W.a4 = longTable(14, ang)*Fx
if t < 1:                                                                                        // low speed: force that stops the contact
    X0 = dot(v, right)*(1/S)*mass*0.25;   Z0 = longTable(slip, 0)*sg*(|ws - vl|*(1/S)*mass)
    X = lerp(X0, X, t); Z = lerp(Z0, Z, t); W.90 = lerp((X0,0,0), W.80, t); e4 = cy*t; e8 = lerp(longTable(slip,0), cx, t); dc = c*s*t; d4 = ang*t; d8 = slip; e0 = sg*slip
else W.90 = W.80; e4 = cy; e8 = cx; dc = c*s; d4 = ang; d8 = slip; e0 = sg*slip
W.70 = X*right + Z*fwd
hi = clamp(|rpm|/300, 0, 1)
limX = min(Fy, |dot(v,right)*load*(1/S)|);  limZ = min(Fx, |(ws - vl)*load*(1/S)|);  limW = min(limZ, (2*hi + 1)*|(ws - vl)*m*(1/S)|*R)
X = clamp(X, -limX, limX);  Z = clamp(Z, -limZ, limZ);  Zw = clamp(Z, -limW, limW)
W.98 = lerp(Zw, Z, hi)                                                                           // reaction used by the wheel spin
k = clamp(|state speed|/70, 0, 1);  P = p.50 + bodyUp*(0.9*cg.y)*k - bodyRight*(R*0.5*side)*k        // side = -1 if p.x < 0 else 1; cg.y = ph+0x40
body_add_force(P, X*right + Z*fwd, -1)
```
(`acos`, tables and the clamp chain: stores as in the probe. In grip(), a wheel-speed term `mu -= 0.02*|wheel speed|*[0x5948f8]*mu` exists but [0x5948f8] = 0 and nothing writes it.)
There is no friction circle beyond the tables: X and Z are clamped separately. The force point rises to 0.9 of the CG height and moves inwards with speed (that is the original's anti-roll-over aid).

**grip(load)** 0x500ed0:
```
area = PATCH_LENGTH*WIDTH; if W.c0 != 0: area *= |W.c0^108|      (computed as ((((c^2)^3)^3)^3)^2);  area = max(area, 0)          // 0x5222e0
mu = clamp(FRICTION of p.106, 0, 1) * (0.85 + (1 - clamp(area/0.1, 0, 1))*0.15)         -> W.ac
F  = (W.b0 * n.y) * (area*5.4 + 0.8) * (lerp10(VERTICAL_LOAD, load*0.01)*100) * mu * 0x595230(= 1.0);   AI: F *= 1.25
```
W.c0 is the value of the previous tick. `lerp10` 0x5017a0: i = clamp(trunc(x), 0, n-2), t[i] + (t[i+1]-t[i])*clamp(x-i, 0, 1).

**Tables** 0x5010c0 / 0x501250, input slip percent and angle in rad: deg = |ang|*57.29578. Row r = first row with row[0] >= deg, minus 1, at least 0; af = (deg - row[r][0])/(row[r+1][0] - row[r][0]). Column position c = slip*0.1 (longitudinal, i = clamp(trunc c, 0, 8)) or slip*0.19 (lateral, i = clamp(trunc c, 0, 18)); cf = clamp(c - i, 0, 1).
Interpolate rows first, then columns i and i+1 of the values after the angle column. (Lateral reaches column 19 only at 100 % slip: 5.263 % per column.)

## 7. Suspension integration (inside 0x4ff090)

Per substep the force on the body from the springs is computed **once** (0x4fe210) from stage 0 and is constant over the four stages:
for each wheel k = damper[0] + spring[0]; if grounded, or k < 0 (hanging wheel pulls): body_add_force(M*(anchor.x, p.y, p.z), bodyUp, dot(bodyUp, n)*k). Gravity: (0,-1,0)*g*mass at the CG (no torque).

The wheels are integrated in the body frame with four stages; `(base i0 = 0, eval s, out n, h)` = (0,0,1,S/2), (0,1,2,S/2), (0,2,3,S), (0,3,4,S). Before each stage 0x500990(s, h):
```
old = x[s];  x[s] = anchor.y - y[s] - L0;  spring[s] = -(K*x[s])*(1/L0);  if airborne: spring[s] += m*g*bodyUp.y;  damper[s] = (old - x[s])*(1/h)*D      // W.ec = old - x
```
then 0x4fed90 (two-iteration implicit estimate, h3 = h*0.333):
```
q = (-spring[0] - damper[0])*(1/m)*h3 + v[0];  z = q*h3
F1 = -((x[s] + z)*K)*(1/L0);  d1 = D*q
q2 = (-F1 - d1)*(1/m)*h3 + q;   z += h3*q2
spring[s] = (F1 - ((x[s] + z)*K)*(1/L0))*0.5;   damper[s] = (d1 + D*q2)*0.5
acc[s] = (-spring[s] - damper[s])*(1/m);   y[n] = y[0] + v[s]*h;   v[n] = v[0] + acc[s]*h
```
After the four stages: y[0] += (v0 + 2(v1 + v2) + v3)*S/6; v[0] += (a0 + 2(a1 + a2) + a3)*S/6 (0x4f9bc0).
Travel limits: hi = MIN_EXTENSION + 2R, lo = MAX_EXTENSION + 2R. over = y - hi; if over > 0.035 the "THUMP" rumble (id 10, 0.5 s, 0x5082e0) plays; if over > 0: push = over*bodyUp.y, or 0 when bodyUp.y < 0.8; the largest push of the four wheels moves the body along bodyUp. y = clamp(y, lo, hi). The velocity is not changed. There is no bump-stop spring.

## 8. Steering

Input (MODEL+0x44): keyboard and d-pad 0x4976c0 (left) / 0x4977c0 (right): u = clamp((value - 0.02)/(1 - 0.02), 0, 1) with key value 1, then lerp10(DPAD_INPUT, |10u|) with the sign of u, clamped to -1..0 (left) or 0..1 (right): a key gives +-1 at once. Joystick 0x497440: a = 2*value - 1, |a| <= 0.1 gives 0, else u = clamp((a - 0.1)/(1 - 0.1), -1, 1), then sgn(u)*lerp10(JOYPAD_PC_INPUT, 10|u|).
Wheel 0x497590: dead zone 0.01, u = clamp((a - 0.01)/0.99, -1, 1), no table. Dead zone and range globals: 0x59169c/98, 0x5916a4/a0, 0x5916ac/a8 (for negative a the code subtracts the positive dead zone too, 0x4974be; sic).
AI writes -1..1 directly (0x4e03c0).

0x50f320, once per tick, v = state speed (last published), cur = MODEL+0xcc:
```
mx   = lerp10(STEERING_ANGLE_ARRAY, |v|*10/ANGLE_MAX_SPEED)*(pi/180)             // AI: v = 0 here, always the full low-speed lock
target = mx*input
rate = lerp10(STEERING_SPEED_ARRAY, |v|*10/SPEED_MAX_SPEED)*(pi/180)              // rad/s
if flag 1 (counter-steer):
    (bx,_,bz) = norm(M^T V);  be = atan2(bx, bz);  w = |body yaw rate|
    cs = ((1.3 - 0.6)*(((|be|/1.22173047)^2 + w/2)*0.5) + 0.6)*|input| * be
    q = (1 - clamp(w,0,1))*target;   target = input > 0 ? max(q, cs) : min(q, cs)
    if cur*cs <= 0 or |cs| >= |cur|: rate *= RETURN_SPEED (4.5)
elif flag 2 (sliding): rate *= RETURN_SPEED
elif target*cur < 0 or |target| < |cur|: rate *= RETURN_SPEED
AI: rate *= 10
cur += clamp(target - cur, -rate*T, rate*T);   cur = clamp(cur, -2*mx, 2*mx)
```
Flags (MODEL+0xfd, cleared and set again in 0x50cef0 each tick, before the steering, when speed > 8.938889 m/s (20 mph)): lat = dot(norm V, bodyRight); |lat| > 0.17453293: flag 2; and if additionally lat*sgn(input) > 0.17453293 **and** input*lat > 0: flag 1. So when the player steers into the slide the game itself aims the wheels along the slide: this is the only steering assist.

Steering-wheel mode (0x511920 returns 3: the controller type of the profile; in a replay, that of the recording): mx = lerp10(WHEEL_ANGLE, |v|*10/ANGLE_MAX_SPEED) deg (without the factor CONTROL+0x18); e = profile linearity (0x4a1de0) + 0.5; x = |input|*10; i = clamp(trunc x, 0, 9), j = clamp(trunc(1 + x), 1, 10);
f = clamp(x - i, 0, 1); angle = sgn(input)*mx*lerp(WHEEL_INPUT[min(i,8)]^e, WHEEL_INPUT[min(j,9)]^e, f), set directly without a rate, then limited to +-2*mx like the other modes (0x50f50b).

**Ackermann** 0x50f870(cur): all W.d0 = 0. If cur != 0: d = p0.z - p2.z (wheelbase); w = (p1.x - p0.x)*0.5; r = d/tan(clamp(cur, +-pi/2)); W0.d0 = atan2(d, r + w) - toeF; W1.d0 = atan2(d, r - w) + toeF; if r < 0 both -= pi. (The contact x of the previous tick is used, and rear wheels never get toe. The clamp to +-pi/2 is written back to MODEL+0xcc.) With cur = 0 there is no toe either.

## 9. Grip factors 0x511d30 (humans, every substep with the tick's dt T) and AI

G = (OFFROAD_GRIP if track terrain is OFFROAD(1), else ROAD_GRIP) of the **rear** tyre; st = input, th = throttle, B = W2.b0:
```
tgt = G - ((0.6*th + 0.4)*|st|)*(B - 0.5*G);   rate = tgt < G ? 0.75 : 1.25;   lat = dot(V, bodyRight)
if st == 0:                       tgt = (1 + clamp(rate/50, 0, 0.25))*G;  rate = 1.25      // = 1.025 G (the rate variable is used where a speed was meant; sic)
elif st*lat > 0 and |st| > 0.05:  tgt = G;  rate = 0.1
B += (tgt - B)*rate*T;   W2.b0 = W3.b0 = B
W0.b0 = W1.b0 = ROAD_GRIP(front)*(1 + (1 - th)*0.08)
```
So full lock lets the rear grip decay towards about 0.75 G (power oversteer) and lifting off adds 8 % front grip. The front uses ROAD_GRIP on every terrain.
AI (0x4de8b0, at car set-up): W.b0 = ROAD_GRIP, or OFFROAD_GRIP on OFFROAD tracks, per axle, constant; plus the factor 1.25 in grip().

## 10. Camber 0x50e940 (once per tick, all wheels)

Double wishbone in the hub plane, x outwards (side = sgn(anchor.x)), h = (UPPER + LOWER)*0.5, y,z of the contact point:
```
Ui = anchor + (0, -0.3 + INNER*0.5, 0);   Li = anchor + (0, -0.3 - INNER*0.5, 0)
Uo = (anchor.x + side*h, y + R + OUTER*0.5, z);   Lo = (anchor.x + side*h, y + R - OUTER*0.5, z)
hub = norm(Ui + norm(Uo - Ui)*UPPER - Li - norm(Lo - Li)*LOWER)
H = M*hub;   nn = norm(n - bodyFwd*dot(n, bodyFwd))
W.b8 = -(dot(H, right) < 0 ? -1 : 1)*acos(hub.y)
s = dot(H, cross(nn, bodyFwd)) < 0 ? -1 : 1;   c = clamp(dot(H, nn), -1, 1);   W.bc = s*acos(c);   W.c0 = s*c
if grounded: body_add_force(p.50, W.right, lerp10(CAMBER_THRUST, |W.bc*57.29578|*0.1)*s * W.a8*0.02 * (T/S)*(T/S))      // T/S twice (sic)
```

## 11. Anti-roll and anti-dive 0x50f100 (once per tick)
Pairs (0,1,+0x70), (2,3,+0x74), (0,2,+0x7c), (1,3,+0x7c): f = (stiffness*0.001)*((spring[i] - spring[j])*0.5); body_add_force(W_i.50, bodyUp, f*T/S), body_add_force(W_j.50, bodyUp, -f*T/S). Only torque on the body; tyre loads are not changed.

## 12. Aerodynamics 0x511290 (second half) and damping

Body aerofoil element (0x7c bytes): +0 kind (1 FRONT_SPOILER, 2 FRONT_GRILL, 3 BONNET, 4 FRONT_SCREEN, 5 ROOF, 6 REAR_SCREEN, 7 BOOT_SPOILER, 8 REAR_SPOILER, 9 BACK, 10 FLOOR_PAN, 11 GROUND_EFFECT_SPOILER), +4 area, +8 normal, +0x18/28/58/68 the four authored corners P1 P2 P3 P4 in :POSITION order, +0x38, +0x48 working corners, +0x78 next.
Setup AEROFOIL_ANGLES (front, rear, degrees; front changes FRONT_SPOILER, rear REAR_SPOILER; 0x512900): a = angle*(pi/180); m1 = mid(P1, P2), m2 = mid(+0x58, +0x68), chord = |m1 - m2|, span = |P1 - P2|; normal = (0, sin(a + pi/2), cos(a + pi/2)); centre = m2 + (0, sin a, cos a)*chord; +0x38 / +0x48 = centre +- norm(P1 - P2)*span/2. Area unchanged.
(A setup changes the body record with its **own name** (0x51e660); names are unique, so every body has one setup. INHERIT_TYPE of a body copies the elements of the parent if the body has none yet, in reversed order (0x51e440); INHERIT_TYPE of a setup sets the angles too (0x522dbf, 0x522e32).)
```
rel = wind - V   (wind = state+0, always 0: only cleared, by 0x4fda80; not written during a race tick);  q = |rel|^2 * 0.5 (air density constant 1.0);  u = M^T norm(rel)
for each element: d = dot(normal, u); if d < 0:                       // only surfaces facing the flow
    Fl = (CD*q*d*area*normal.x, DF*q*d*area*normal.y, CD*q*d*area*normal.z)
    body_add_force(M*mid(+0x38, +0x58), M*Fl, T/S)
```
All body drag and downforce come from these elements (usually just two spoilers); there is no frontal-area drag. Reversing gives none. Drag from the ground is in the drivetrain spec (13.3) and only exists when some wheel's surface has BUMP_AMPLITUDE > 0.

Linear damping: force -0.02*mass*V per stage (ph+0xb8 = 0.02). Angular damping 0x4fdbf0 -> used by the next substep, torque -= ph.5c[k]*mass*w[k]:
t = clamp(speed/60, 0, 1); c = lerp((0.85, 1.5, 1.25), (1.75, 3.1, 2.75), t) + |wb|*t (wb = angular velocity in **body** axes, state+0x530, although the coefficients are then applied per world axis; sic); if counter-steer flag 1 and world w.y != 0: c.y += clamp(c.y, -100, 100) (doubles it).

**Flowing water does not push cars.** 0x4fdbf0 computes a current force for contacts 0 and 1 on types 29..32, but adds it to the accumulators after the integration, and 0x4fd5e0 clears them right after the call (0x4fd714 .. 0x4fd777). Props never call 0x4fdbf0. (Emulator: the state after the substep is bit-identical, physics-core.md 4.2.) Do not implement a current; streams act only through DRAG, FRICTION, bumps and sink.

## 13. Slipstream 0x511290 (first half, once per tick), MODEL+0xe8
```
slip = 0;  o = me
loop: o = the car before o in the session's car list 0x13 (by lap fraction, descending; not race order); at the head of the list: stop (no wrap at the line)
      if o.lap (car+0x64) <= my lap: continue;   gap = (o.lap - my.lap)*track length (wrapped into 0..length); if gap >= 45: continue
      lat = |lateral(o) - lateral(me)| (car+0x100 + car+0x104); if lat > 2.0: continue
      slip = (gap <= 22.5 ? 1 : 1 - clamp((gap - 22.5)*0.0444444455, 0, 1)) * clamp(1 - lat*0.5, 0, 1);  stop
```
For slip > 0, human or AI cars (active, system state not 5) send message 12 with slip to the game mode (0x4ee650). **It has no physical effect**: drag, speed and power do not read it (0x511290 only stores it and sends the message). It is a scoring input for the mode (DRAFTING, see the modes specs).

Skid state for effects and sound 0x510b50 (state+0x210[i]): 0 unless |rpm| > 300 or |speed| > 5; l = clamp(slip*0.01, 0, 1) > 0.25: 2; then a = clamp(deg(W.d4)/90, 0, 1): > 0.5: 1, > 0.55: 3 (later tests overwrite).

Thresholds in words: slip above 25 % = 2; slip angle above 45 degrees = 1, above 49.5 degrees = 3. An airborne wheel has d8 = 0 and d4 = 1 rad (57.3 degrees), so it reports 3 while the car is faster than 5 m/s (sic; the readers must test contact themselves).

Published (0x512ad0): matrix, position, velocity, engine rpm (+0xdc), steering angle (+0xe8), speed (+0xd4) to the entity data; state+0x234 speed, +0x22c engine rpm, +0x20c gear, +0x23c = 100, per wheel +0x240 y[0], +0x250 W.d0, +0x260 W.b8, +0x270 rpm.
Not present in the original: stability control, launch or hill-start aid, load-limited braking, traction control on any shipped car, yaw-moment limits. (There **is** an automatic reset of an overturned car: 0x50cd90, first call of the k = 0 model step, collision.md 11.)

## 14. Test vectors (emulator with control word 0x1e7f, 9 digits = exact f32; cars of the race0 grid: 0 CAPRI_RS2600_EV human, 1 VISOS, 2 TICKFORD_TS50, 3 SHELBY_GT500, 4 EX, 5 COBRA; all AI but 0; `--vectors`)

(The table, steering and slipstream values below are rounded to the digits shown.)
Tables of tyre 05_MUST-F (DEFAULT_ROAD): slip % 0, 5, 14, 55, 100
| deg | longitudinal | lateral |
|---|---|---|
| 0 | 0, 0.3565, 0.761, 0.72, 0.72 | 0, 0, 0, 0, 0 |
| 3 | 0, 0.307375, 0.67155, 0.701, 0.71775 | 0.360833, 0.332175, 0.306487, 0.189975, 0.077 |
| 14 | 0, 0.207, 0.4936, 0.663, 0.715 | 0.999, 0.9363, 0.86992, 0.59635, 0.302 |
| 40 | 0, 0.114833, 0.289, 0.5655, 0.713667 | 0.999, 0.96005, 0.91436, 0.708943, 0.510571 |
| 90 | 0, 0.066, 0.1744, 0.493, 0.713 | 0.999, 0.8508, 0.83304, 0.7814, 0.71 |

Steering tables (rad, rad/s) at 0, 5, 20, 45, 95, 130 m/s: EXPERIMENT 0.5150467/0.418879, 0.4931864/0.4147453, 0.4276057/0.4023443, 0.3377212/0.3816759, 0.2255838/0.3403392, 0.1972222/0.3114035; MODERN_ROAD 0.5150467/0.7417649, 0.4739441/0.7277053, 0.3647738/0.6855265, 0.2530727/0.6152285, 0.2007129/0.514523, 0.2007129/0.514523.

State for the rest: car upright (M = identity) at the origin, heading 0, n = (0,1,0), y = 0, S = T = 0.0166, tarmac 18, W.b0 = ROAD_GRIP, W.c0 = 1.
**grip 0x500ed0: car, wheel, surface, worldCamberCos, load kg -> patch W.ac F**

| | | | | | | | |
|---|---|---|---|---|---|---|---|
| 1 | 0 | 18 | 1 | 400 | 0.0199999977 | 0.921499908 | 20729.5723 |
| 1 | 0 | 18 | 1 | 651.3 | 0.0199999977 | 0.921499908 | 25825.6973 |
| 1 | 0 | 18 | 1 | 1200 | 0.0199999977 | 0.921499908 | 29287.1641 |
| 1 | 0 | 18 | 0.99 | 651.3 | 0.00675509404 | 0.940373898 | 24278.7168 |
| 1 | 2 | 18 | 1 | 651.3 | 0.0199999977 | 0.921499908 | 31034.541 |
| 1 | 0 | 17 | 1 | 651.3 | 0.0199999977 | 0.533499897 | 14951.7188 |
| 1 | 0 | 27 | 1 | 651.3 | 0.0199999977 | 0.921499908 | 25825.6973 |
| 0 | 0 | 18 | 1 | 651.3 | 0.0156799965 | 0.927655935 | 21766.5195 |
| 4 | 2 | 37 | 1 | 500 | 0.0234399978 | 0.791168749 | 17200.293 |

**tyre 0x4ff9d0: car wheel | speed side yaw | rpm W.f0 W.80in steer | slip% angle Fy(a8) cx cy | W.80 W.98 | force x y z | torque x y z** (W.c8 = rpm/60*2pi*0.0166)

| | | | | | | | | | | | | | | | | | |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 0 | 30 | 0 | 0 | 870 | 7500 | 0 | 0 | 2.64630628 | 0.000345266977 | 25313.8926 | 0.188482687 | 0.00256612198 | 11.7266369 | -4771.22998 | 0 0 4771.22998 | 1088.67444 -3738.51367 0 |
| 1 | 0 | 30 | 1.5 | 0 | 870 | 7500 | -3000 | 0 | 2.64630628 | 0.0499580577 | 25313.8926 | 0.163455516 | 0.333799094 | -933.033447 | -4137.69482 | 933.033447 0 4137.69482 | 944.117737 -4381.42139 -212.89473 |
| 1 | 1 | 30 | 1.5 | 0.4 | 870 | 7500 | -3000 | 0.08 | 1.56456625 | 0.0494192354 | 25313.8926 | 0.09674187 | 0.337088972 | -3998.85083 | -2448.91309 | 4181.76514 0 2121.51367 | 484.075989 -3443.98535 -954.173462 |
| 1 | 2 | 30 | -2 | 0.2 | 1000 | 7500 | 3000 | 0 | 18.6614151 | 0.0567964427 | 30419.5078 | 0.734542072 | 0.311748445 | 409.729279 | -22344.4062 | -409.729279 0 22344.4062 | 5098.43066 -18216.2012 93.4898987 |
| 1 | 3 | 30 | 0 | 0 | 0 | 7500 | 0 | 0 | 100 | 0.000345266977 | 30419.5078 | 0.719940603 | 0.000544014329 | 0 | 18325.2988 | 0 0 -21900.2363 | -4997.08203 -17160.0059 0 |
| 1 | 0 | 1 | 0.2 | 0 | 20 | 7500 | 0 | 0 | 29.2094402 | 0.00546567468 | 25313.8926 | 0.764657736 | 0.0199979153 | 0 | 913.803528 | -7446.94971 0 -10876.0615 | -3987.94263 18376.8379 2730.58472 |
| 1 | 0 | 0 | 0 | 0 | 0 | 7500 | 0 | 0 | 20 | 0 | 25313.8926 | 0.832999945 | 0 | 0 | 0 | 0 0 0 | 0 0 0 |
| 1 | 0 | 0 | 0 | 0 | 300 | 7500 | 0 | 0 | 20 | 0 | 25313.8926 | 0.832999945 | 0 | 1299.396 | -25313.8906 | 0 0 25313.8906 | 9402.77734 -21668.2363 0 |
| 0 | 2 | 45 | 3 | -0.3 | 1650 | 9000 | 2000 | 0 | 9.25114536 | 0.057024885 | 23387.8652 | 0.461697042 | 0.364175856 | 4231.3584 | -10798.1064 | -4231.3584 0 10798.1064 | 1921.57312 -13081.1221 752.989868 |
| 4 | 3 | 20 | -4 | 0.8 | 400 | 3500 | 1000 | 0 | 23.335434 | 0.140848577 | 15274.458 | 0.690784335 | 0.635092437 | 111.842644 | 10551.3555 | -111.842644 0 -10551.3555 | -2839.08496 -9643.48926 30.0938358 |
| 1 | 0 | 30 | 0 | 0 | 870 | -500 | 100 | 0 | 0 | 1 | 0 | 1 | 1 | 0 | 0 | 0 0 0 | 0 0 0 |

**steer 0x50f320, dt 0.0166: car(ctl) | speed input angle_in flags slide(x,z) yawrate -> angle**

| | | | | | | | |
|---|---|---|---|---|---|---|---|
| 0 | 0 | 1 | 0 | 0 | (0, 0) | 0 | 0.00695339125 |
| 0 | 20 | 1 | 0 | 0 | (0, 20) | 0 | 0.00667891465 |
| 0 | 45 | 1 | 0.05 | 0 | (0, 45) | 0 | 0.056335818 |
| 0 | 45 | 0 | 0.05 | 0 | (0, 45) | 0 | 0.0233895574 |
| 0 | 45 | -1 | 0.05 | 0 | (0, 45) | 0 | 0.0233895574 |
| 0 | 45 | 1 | 0.05 | 2 | (0, 45) | 0 | 0.0766104385 |
| 0 | 30 | 1 | 0 | 3 | (8, 30) | -0.7 | 0.0274750404 |
| 0 | 30 | -0.5 | 0.02 | 3 | (8, 30) | -0.7 | -0.00747504085 |
| 1 | 30 | 0.3 | 0 | 0 | (0, 30) | 0 | 0.1091296 |
| 1 | 30 | 0.05 | 0.02 | 0 | (0, 30) | 0 | 0.0257523302 |

**ackermann 0x50f870: car angle -> left right**

| | | | |
|---|---|---|---|
| 0 | 0.1 | 0.0970453992 | 0.103139497 |
| 0 | -0.1 | -0.103139639 | -0.09704566 |
| 1 | 0.5 | 0.440622687 | 0.575838149 |
| 1 | -0.5 | -0.575838327 | -0.440622807 |
| 3 | 0.3 | 0.276387423 | 0.327865809 |

**aero 0x511290: car speed side -> force, torque**

| | | | | |
|---|---|---|---|---|
| 0 | 20 | 0 | 0 -125.071007 -161.096008 | -29.1509781 -2.91379274e-06 2.26219731e-06 |
| 0 | 60 | 0 | 0 -1125.63904 -1449.86414 | -262.358887 -2.62241356e-05 2.03597774e-05 |
| 1 | 30 | 0 | 0 -281.40976 -346.147644 | 22.5500793 -1.24850794e-05 1.01500718e-05 |
| 1 | 60 | 0 | 0 -1125.63904 -1384.59058 | 90.2003174 -4.99403177e-05 4.06002873e-05 |
| 1 | 30 | 5 | 0 -285.291443 -350.922272 | 22.8611145 -1.26572941e-05 1.02900785e-05 |
| 1 | -20 | 0 | 0 0 0 | 0 0 0 |
| 2 | 40 | 0 | 0 -550.473816 -920.432068 | 317.064331 -2.04969165e-05 1.22583915e-05 |
| 3 | 40 | 0 | 0 -549.031311 -1062.26392 | -0.542724609 -3.450453e-05 1.78336722e-05 |
| 4 | 40 | 0 | 0 -498.001465 -1256.45264 | 26.0991821 -4.34288158e-05 1.7213235e-05 |
| 5 | 40 | 0 | 0 -559.449341 -1087.45911 | 295.563293 -4.10714383e-05 2.112943e-05 |

**grip factors 0x511d30, player car 0, dt 0.0166: throttle steer side rear_in -> front rear**

| | | | | | |
|---|---|---|---|---|---|
| 1 | 0 | 0 | 53 | 52.1149979 | 53.0354691 |
| 0 | 0 | 0 | 53 | 56.2841949 | 53.0354691 |
| 1 | 1 | 0 | 53.375 | 52.1149979 | 53.0427399 |
| 0 | 1 | 0 | 53.375 | 56.2841949 | 53.2420959 |
| 0.5 | -0.6 | 0 | 40 | 54.1995964 | 40.0969048 |
| 1 | 0.5 | 2 | 45 | 52.1149979 | 45.0139008 |
| 1 | 0.5 | -2 | 45 | 52.1149979 | 44.9902725 |
| 1 | 0.03 | 2 | 45 | 52.1149979 | 45.0974274 |

**camber 0x50e940, W.a8 = 15000: car wheel y -> W.b8 W.bc W.c0**

| | | | | | |
|---|---|---|---|---|---|
| 1 | 0 | -0.05 | 0.0382194966 | -0.0382194966 | -0.999269724 |
| 1 | 1 | -0.05 | -0.0382194966 | 0.0382194966 | 0.999269724 |
| 1 | 2 | -0.05 | 0.0706789717 | -0.0706789717 | -0.997503281 |
| 1 | 0 | 0 | -0.00371864135 | 0.00371864135 | 0.999993086 |
| 1 | 1 | 0 | 0.00371864135 | -0.00371864135 | -0.999993086 |
| 1 | 2 | 0 | 0.0289952196 | -0.0289952196 | -0.999579668 |
| 1 | 0 | 0.05 | -0.0492366999 | 0.0492366999 | 0.998788118 |
| 1 | 1 | 0.05 | 0.0492366999 | -0.0492366999 | -0.998788118 |
| 1 | 2 | 0.05 | -0.0158711839 | 0.0158711839 | 0.999874055 |
| 3 | 0 | -0.05 | 0.00765062356 | -0.00765062356 | -0.999970734 |
| 3 | 1 | -0.05 | -0.00765062356 | 0.00765062356 | 0.999970734 |
| 3 | 2 | -0.05 | 0.0539588593 | -0.0539588593 | -0.998544574 |
| 3 | 0 | 0 | -0.00142357231 | 0.00142357231 | 0.999998987 |
| 3 | 1 | 0 | 0.00142357231 | -0.00142357231 | -0.999998987 |
| 3 | 2 | 0 | 0.00954340491 | -0.00954340491 | -0.999954462 |
| 3 | 0 | 0.05 | -0.0103176953 | 0.0103176953 | 0.999946773 |
| 3 | 1 | 0.05 | 0.0103176953 | -0.0103176953 | -0.999946773 |
| 3 | 2 | 0.05 | -0.0339503475 | 0.0339503475 | 0.999423742 |

**anti-roll 0x50f100, spring forces (9000, 6000, 8000, 7000): car -> force, torque**

| | | |
|---|---|---|
| 1 | 0 0 0 | -8.34465027e-06 0 529.187439 |
| 3 | 0 0 0 | -7.74860382e-06 0 886.598145 |

Slipstream (one car ahead, others far): gap 1, 10, 22.4 m -> 1; 30 -> 0.666666; 33.75 -> 0.499999; 44 -> 0.044445; 46 -> 0. At 10 m, lateral 0.5 -> 0.75, 1 -> 0.5, 1.9 -> 0.05, 2.1 -> 0. First car 5 m off line at 10 m and the second at 30 m, 0.5 m: 0.499999.

## 15. Agreement of the model probe with the machine code (control word 0x1e7f, random attitude, velocity, spin, surface, contact, wind; 150 rounds x 6 cars, tick 0.0166 with 1 and 2 substeps)
**Every compared value has the original's bits.** Values the original stored and the port did not are reported too; none is a physics value.

| part | values | bits different |
|---|---|---|
| tables 0x5010c0 / 0x501250, grip 0x500ed0 | 3600 | 0 |
| tyre 0x4ff9d0 (all wheel outputs, force, torque) | 28010 | 0 |
| wheel contact + tyres of the car 0x502760 (section 5) | 159336 | 0 |
| bump and sink 0x5077f0 | 2700 | 0 |
| steering 0x50f320, slide flags, Ackermann 0x50f870 | 13500 | 0 |
| camber 0x50e940, anti-roll 0x50f100, aero 0x511290 | 26118 | 0 |
| grip factors 0x511d30, contact x 0x5101d0, skid state 0x510b50, publish 0x512ad0 | 28500 | 0 |

Suspension stages, spring force, integration, travel limits, angular damping: `physics-core_check.py` (0 bits differ). Ground probes: `collision_check*.py` (0 bits differ).
The Rust port (`fr3-sim/src/tyres`), all functions of this document with the slipstream loop, the steering-wheel mode, travel limits and section 17: see below. Not covered: the input curves (`input-controls.md`).

**Rust port** (`fr3-sim/src/tyres`), compared by `tests/sim-tyres.rs` with images of `sim-tyres_vectors.py`. After each call the whole body with all points and wheels, the slot, the model and the car data must have the original's bits:
- `calls`: 600 random states (100 per car; four pairs of tick and substep length, all surfaces, terrain types, wheel mode, slipstream from other cars, wheels beyond the upper stop), each with 18 functions: 0 bits differ. (55 of the 600 used the wheel mode, 400 had a slipstream, 18 hit the THUMP.) A file of 7 states is in the crate.
- `race`: the same calls inside whole ticks of the JAPBF race (ticks 0, 5, 30, 60, 90, 200 with steering, braking, handbrake): 0 bits differ, but for one thing that is the emulator's: its FSIN/FCOS of angles near 1e-8 give x and 1.0, the hardware's (and the port's) are a little smaller and are stored one step lower
  (FSINCOS of 0x32008d34 on this machine's CPU with 0x1e7f: 0x32008d33 and 0.99999994).
- `calls .. wild`: 240 more states that a race hardly has: control types 1, 2, 3 and 5, speed exactly 0 and up to 160 m/s, any attitude, steep slopes, wheels at 0, 60 and 300 rpm, tyres with grip number 0, all surfaces with water,
  replay modes with a recorded controller that is not the profile's (0x511920), front wheels beyond a right angle: 0 bits differ. Ten of them are in the crate.
- `runs` (`tests/sim-tyres_runs.rs`): section 16's scenarios with the ported drivetrain, chained tick after tick with **only the controls** given: launch, corner (human and AI car), slalom, brake, handbrake, slalom on GRASS_JAPAN, corner on GRAVEL,
  slalom at 0.0083 s and the 3 s before a race: 1770 ticks, every position, velocity, spin, wheel height, wheel speed, spring, steering angle, speed, grip number and skid state has the original's bits, and at the end the whole body, model and slot.
  The runs start with a heading of 0.7 rad because of the emulator's sine near 0.
- `rumble`: 0x498010 over 400 changes of surface, contact, speed, side and vibration setting: the same 549 stops, starts and scales.

**Races of the running game** (`sim-tyres_live.py`, `tests/sim-tyres_race.rs`): from the world at GO the port runs the physics, car model, track line, AI and catch-up with the controls that the player's car got (pseudo-random throttle, brake, handbrake, steering).
16 races, 7540 ticks, 15 tracks (ALASBF ALASAF PACAF PACBR PACCF ENGAF ENGBF ENGCR JAPBF JAPCF OVAL1F DESAF FLORB JUNGA ICEAF), about 70 different cars, 18 surface types, ticks of 1 pass (120, 85, 60 Hz), 2 (47.6, 37.6 Hz) and 3 (22.5 Hz), steering wheel with
two linearities, split screen: after **every** tick position, velocity, spin, wheel heights and speeds, steering angle, engine speed, grip numbers, skid states and progress of every car have the game's bits, and at the end every field of bodies, models, slots and cars
(left out: particles; differs: the sign of a zero in `Car::catchup` on split screen, where 0x511fc0 was not run). Nine recordings also hold the vibration (seven of them on surfaces that shake): effect and scale of both front wheels are equal in every pass. Four races of 240 ticks are in the crate.
**Live game, single functions** (`car-tyres-suspension_live.py`, quick race JAPBF, 6 cars, frozen every 45 ticks after GO, the original functions called on the game's own thread): tyre, contact x, steering, Ackermann, camber, anti-roll, skid state, publish: 10 080 values, 0 bits different.
Seen in it: control word 0x0e7f (= 0x1e7f), S = T = 0.0166, 1/S = 60.24097; wind, W.b4 and [0x5948f8] always 0; probe lengths p.e4 0.5..4.9 m; at the start grid p.e4 = 1.000 or 0.25 for cars that took new probes while settling.

## 16. Whole-car reference runs (original code, control word 0x1e7f, flat plane, tick 0.0166 s, one substep, tarmac 18, no super start)

**Start pose**: after the 3 s settling before a race (150 rounds, T = 1/30, S = 1/50, neutral, race state 2, dropped from 0.5 m; scenario `prewarm`). y = height of the model origin over the plane:
| car | y | pitch | y FL | FR | RL | RR | spring FL | FR | RL | RR |
|---|---|---|---|---|---|---|---|---|---|---|
| 0 | -0.028217 | 0.0041139 | 0.012949 | 0.012949 | 0.024471 | 0.024471 | 6219.8 | 6219.8 | 5572.7 | 5572.7 |
| 1 | -0.015934 | -0.012383 | 0.018198 | 0.018198 | -0.013757 | -0.013757 | 7212.6 | 7212.6 | 5077.8 | 5077.8 |
| 2 | 0.0062917 | -0.0094226 | -0.0066402 | -0.0066402 | -0.029109 | -0.029109 | 7287.4 | 7287.4 | 5394.5 | 5394.5 |
| 3 | -0.0050191 | -0.0078879 | 0.0011014 | 0.0011014 | -0.019422 | -0.019422 | 7257.5 | 7257.5 | 6510.6 | 6510.6 |
| 4 | -0.00057885 | -0.0069593 | -0.00077472 | -0.00077473 | -0.017053 | -0.017053 | 4850.9 | 4850.9 | 3995.9 | 3995.9 |
| 5 | -0.030093 | -0.0055765 | 0.022681 | 0.022681 | 0.011474 | 0.011474 | 7613.1 | 7613.1 | 6000.5 | 6000.5 |

Rest state after 4 s from a 5 cm drop at the shipped tick, no input (car 1..5 creep forward: idle engine in first gear). It is not the same as the start pose: the equilibrium depends on S.
| car | y | pitch | y FL | FR | RL | RR | spring FL | FR | RL | RR |
|---|---|---|---|---|---|---|---|---|---|---|
| 0 | -0.028172 | 0.0040342 | 0.015227 | 0.015227 | 0.026352 | 0.026352 | 6163.8 | 6163.8 | 5503.7 | 5503.7 |
| 1 | -0.017166 | -0.012495 | 0.023322 | 0.023322 | -0.010078 | -0.010078 | 7263.5 | 7263.5 | 5118.9 | 5118.9 |
| 2 | 0.0054531 | -0.0099286 | -0.0017294 | -0.0017294 | -0.02639 | -0.02639 | 7351 | 7351 | 5370.8 | 5370.8 |
| 3 | -0.0055493 | -0.0079484 | 0.0056553 | 0.0056553 | -0.01549 | -0.01549 | 7264.6 | 7264.6 | 6497.4 | 6497.4 |
| 4 | -0.0021859 | -0.0073647 | 0.0037199 | 0.0037199 | -0.013977 | -0.013977 | 4932.4 | 4932.4 | 4030.3 | 4030.3 |
| 5 | -0.031503 | -0.005719 | 0.027325 | 0.027325 | 0.015115 | 0.015115 | 7652.7 | 7652.7 | 6031.4 | 6031.4 |
(The four springs carry less than m*g: the rest is the damper term of section 5.)

Columns: t, x, z, vx, vz, yaw rate (body), yaw, speed, gear (255 = reverse), rpm, steer angle, wheel rpm FL, RL, slip % FL, RL.
**launch, car 3** (throttle 1)

| | | | | | | | | | | | | | | |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.498 | -7.3404e-09 | 1.2826 | -1.3579e-11 | 5.4457 | 1.6507e-09 | -7.0286e-10 | 5.4454 | 1 | 4077.3 | 0 | 65.69 | 594.61 | 23.629 | 100 |
| 0.996 | -3.7661e-07 | 5.0188 | 1.7681e-06 | 9.7964 | 1.8012e-05 | 1.3462e-07 | 9.7962 | 1 | 6438.7 | 0 | 233.25 | 690.05 | 2.5107 | 100 |
| 1.494 | 7.9193e-05 | 11.232 | -0.0006207 | 15.251 | -0.00035806 | -1.5295e-05 | 15.251 | 1 | 6619.3 | 0 | 304.96 | 682.67 | 13.696 | 69.696 |
| 1.992 | 5.6548e-05 | 20.006 | -5.194e-05 | 18.96 | 3.8716e-06 | -2.9344e-06 | 18.96 | 2 | 6317.8 | 0 | 353.62 | 384.38 | 18.233 | 20.93 |
| 2.49 | 3.383e-05 | 30.291 | -6.5095e-05 | 23.277 | -9.2921e-06 | -2.0341e-06 | 23.276 | 2 | 4631.1 | 0 | 552.42 | 779.45 | 10.229 | 21.331 |
| 2.988 | 7.7718e-06 | 43.145 | -5.8959e-05 | 28.416 | 1.0201e-06 | -2.0841e-06 | 28.416 | 2 | 5616.7 | 0 | 680.51 | 905.66 | 9.6718 | 17.818 |
| 3.486 | -2.3425e-05 | 58.415 | -6.4732e-05 | 32.914 | -1.9451e-07 | -1.9958e-06 | 32.914 | 2 | 6105.6 | 0 | 801.62 | 977.69 | 9.6287 | 11.077 |
| 3.984 | -5.7344e-05 | 75.065 | -7.138e-05 | 34.325 | -9.4487e-08 | -2.0779e-06 | 34.324 | 3 | 5364.4 | 0 | 814.48 | 1030.6 | 11.424 | 5.1789 |
| 4.482 | -9.4447e-05 | 93.042 | -7.8169e-05 | 37.947 | 1.5985e-07 | -2.0592e-06 | 37.947 | 3 | 4980.2 | 0 | 1014.4 | 1108.2 | 1.6115 | 9.706 |
| 4.98 | -0.00013518 | 112.83 | -8.5321e-05 | 41.472 | -7.0308e-08 | -2.0583e-06 | 41.472 | 3 | 5420.2 | 0 | 1129.1 | 1222.1 | 0.086536 | 8.1054 |

**launch, car 0** (throttle 1)

| | | | | | | | | | | | | | | |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.498 | -5.5284e-08 | 1.4403 | 1.1294e-07 | 5.6304 | -6.1375e-07 | -1.6988e-08 | 5.6293 | 1 | 2752.3 | 0 | 333.44 | 177.72 | 9.8898 | 20.954 |
| 0.996 | -5.9279e-07 | 5.3662 | -1.835e-06 | 10.127 | -1.1356e-07 | -1.8016e-07 | 10.126 | 1 | 5519 | 0 | 435.02 | 306.81 | 1.6931 | 15.285 |
| 1.494 | -0.00010099 | 11.471 | -0.0023502 | 14.24 | 0.00043765 | 7.2092e-05 | 14.239 | 1 | 7476.2 | 0 | 514.63 | 640.48 | 3.7079 | 4.2426 |
| 1.992 | -0.00021277 | 19.619 | -0.0055538 | 18.394 | -0.010269 | 0.0001981 | 18.393 | 1 | 7500 | 0 | 620.31 | 623.1 | 14.545 | 15.835 |
| 2.49 | 0.00021177 | 29.773 | -0.0049033 | 22.392 | -0.0092113 | -1.7274e-05 | 22.391 | 1 | 7500 | 0 | 748.12 | 767.79 | 9.9019 | 11.681 |
| 2.988 | -0.0016773 | 41.906 | -0.0057969 | 26.334 | -6.1931e-06 | -0.00022054 | 26.332 | 1 | 7500 | 0 | 919.44 | 915.01 | 5.5732 | 9.39 |
| 3.486 | -0.0047837 | 55.993 | -0.0066612 | 30.21 | 8.5463e-08 | -0.00022052 | 30.208 | 1 | 7500 | 0 | 1059.8 | 1076.9 | 5.0718 | 6.7639 |
| 3.984 | -0.0083148 | 72.007 | -0.0075092 | 34.054 | 2.269e-08 | -0.00022051 | 34.052 | 1 | 7500 | 0 | 1194.8 | 1215.3 | 5.0796 | 6.8816 |
| 4.482 | -0.012265 | 89.922 | -0.0083451 | 37.844 | -3.8051e-09 | -0.00022051 | 37.843 | 1 | 7500 | 0 | 1327.7 | 1351.8 | 5.071 | 6.9846 |
| 4.98 | -0.016629 | 109.71 | -0.0091679 | 41.576 | -7.1745e-09 | -0.00022051 | 41.574 | 1 | 7500 | 0 | 1458.2 | 1486.2 | 5.0432 | 7.0659 |

**corner, car 0** (start 25 m/s, throttle 1, input 0.3 from t = 1 s)

| | | | | | | | | | | | | | | |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.498 | 1.8262e-09 | 13.005 | 2.8169e-08 | 28.012 | 4.6578e-10 | 1.0015e-09 | 28.009 | 1 | 3455.8 | 0 | 995.41 | 1008.9 | 6.4556 | 8.1398 |
| 0.996 | 2.0041e-08 | 28.059 | 7.2771e-08 | 32.341 | 3.3824e-09 | 1.2836e-09 | 32.339 | 1 | 6222.5 | 0 | 1139.2 | 1158.2 | 5.5139 | 7.284 |
| 1.494 | 0.44142 | 45.102 | 2.7195 | 35.831 | -0.63518 | 0.12362 | 35.933 | 1 | 7498.4 | 0.11017 | 1277.4 | 1307.7 | 6.0515 | 7.5576 |
| 1.992 | 3.8308 | 63.274 | 11.435 | 36.425 | -0.7152 | 0.50036 | 38.177 | 1 | 7500 | 0.10759 | 1319.8 | 1376.4 | 6.4855 | 8.4835 |
| 2.49 | 12.126 | 80.621 | 21.648 | 32.731 | -0.50947 | 0.8017 | 39.242 | 1 | 7500 | 0.10638 | 1343.8 | 1400.6 | 6.7721 | 8.3608 |
| 2.988 | 25.251 | 95.382 | 30.661 | 26.373 | -0.42642 | 1.0283 | 40.443 | 1 | 7500 | 0.10514 | 1392.6 | 1452.1 | 5.9915 | 8.1705 |
| 3.486 | 42.399 | 106.63 | 37.791 | 18.729 | -0.49625 | 1.2547 | 42.177 | 1 | 7500 | 0.10361 | 1462.1 | 1522.6 | 5.8631 | 8.2487 |
| 3.984 | 62.583 | 113.71 | 42.84 | 9.6108 | -0.49905 | 1.5078 | 43.905 | 1 | 7500 | 0.10207 | 1517.6 | 1582.6 | 5.9268 | 8.3459 |
| 4.482 | 84.678 | 115.9 | 45.459 | -0.7802 | -0.4659 | 1.7466 | 45.465 | 1 | 7500 | 0.10068 | 1569.7 | 1637.2 | 5.9033 | 8.3498 |
| 4.98 | 107.43 | 112.8 | 45.487 | -11.525 | -0.46362 | 1.9776 | 46.924 | 1 | 7671.1 | 0.099382 | 1616.7 | 1684.8 | 5.6955 | 8.0772 |

**corner, car 1** (start 25 m/s, throttle 1, input 0.3 from t = 1 s)

| | | | | | | | | | | | | | | |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.498 | -4.9607e-08 | 12.676 | -9.0229e-08 | 25.866 | 5.7699e-09 | -3.9915e-09 | 25.863 | 2 | 6342.5 | 0 | 652.77 | 706.56 | 21.058 | 25.831 |
| 0.996 | -3.4704e-08 | 25.879 | 3.5088e-07 | 26.788 | 2.0485e-08 | 1.1801e-08 | 26.786 | 3 | 6489 | 0 | 680.91 | 907.79 | 21.383 | 7.8802 |
| 1.494 | 1.1818 | 39.577 | 6.6733 | 27.709 | -0.85597 | 0.29224 | 28.5 | 3 | 4495 | 0.15451 | 775.46 | 1006.2 | 11.625 | 7.7823 |
| 1.992 | 7.202 | 52.803 | 17.401 | 24.671 | -0.72752 | 0.66125 | 30.191 | 3 | 4663.2 | 0.15451 | 824.11 | 1031.4 | 9.8089 | 5.9843 |
| 2.49 | 18.193 | 63.565 | 26.463 | 17.679 | -0.73516 | 1.0392 | 31.825 | 3 | 4798 | 0.15451 | 951.62 | 1066.3 | 0.58264 | 5.2756 |
| 2.988 | 33.04 | 69.978 | 32.511 | 7.4462 | -0.70876 | 1.4057 | 33.353 | 3 | 5010 | 0.15451 | 987.73 | 1099.1 | 1.2065 | 4.7782 |
| 3.486 | 49.921 | 70.788 | 34.458 | -4.5436 | -0.69649 | 1.7656 | 34.756 | 3 | 5215.1 | 0.15451 | 1020.4 | 1130 | 1.9426 | 4.3897 |
| 3.984 | 66.677 | 65.513 | 31.956 | -16.656 | -0.68348 | 2.1173 | 36.036 | 3 | 5397.8 | 0.15451 | 1053.5 | 1159.7 | 2.2239 | 4.1129 |
| 4.482 | 81.135 | 54.497 | 25.291 | -27.294 | -0.67125 | 2.4624 | 37.21 | 3 | 5564.4 | 0.15451 | 1084.6 | 1187.5 | 2.3782 | 3.8959 |
| 4.98 | 91.395 | 38.82 | 15.261 | -35.114 | -0.66078 | 2.8015 | 38.287 | 3 | 5716.9 | 0.15451 | 1113.6 | 1213.5 | 2.4731 | 3.7227 |

**slalom, car 0** (start 30 m/s, throttle 1, input = sign(sin 3t))

| | | | | | | | | | | | | | | |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.498 | 0.52436 | 15.399 | 3.1256 | 32.323 | -1.027 | 0.19687 | 32.472 | 1 | 3460.1 | 0.19588 | 1163.3 | 1218.4 | 8.2526 | 10.2 |
| 0.996 | 4.09 | 31.49 | 11.32 | 31.156 | -1.3345 | 0.81748 | 33.149 | 1 | 6226.7 | 0.37807 | 931.81 | 1190 | 14.466 | 16.398 |
| 1.494 | 11.743 | 45.231 | 19.214 | 23.598 | -0.94836 | 1.3977 | 30.428 | 1 | 7497.6 | -0.33288 | 1022 | 921.32 | 6.1745 | 16.31 |
| 1.992 | 22.938 | 55.189 | 25.198 | 16.968 | 0.59331 | 1.4896 | 30.378 | 1 | 7500 | -0.46809 | 1053 | 982.42 | 4.1341 | 13.289 |
| 2.49 | 36.583 | 63.071 | 29.171 | 16.082 | 0.77606 | 0.94394 | 33.309 | 1 | 7500 | 0.061406 | 1150 | 1190.3 | 5.284 | 9.6476 |
| 2.988 | 51.324 | 72.336 | 30.778 | 19.795 | -1.0572 | 0.9865 | 36.593 | 1 | 7500 | 0.25564 | 1312.5 | 1329.1 | 6.9315 | 6.6218 |
| 3.486 | 67.958 | 80.629 | 35.912 | 12.818 | -0.70694 | 1.5574 | 38.131 | 1 | 7500 | -0.2206 | 1341.8 | 1367.1 | 5.0737 | 11.624 |
| 3.984 | 86.868 | 85.595 | 39.706 | 8.5709 | 1.2551 | 1.4265 | 40.619 | 1 | 7500 | -0.28024 | 1396.7 | 1424 | 7.0158 | 8.1143 |
| 4.482 | 106.44 | 91.789 | 37.979 | 16.945 | 0.85683 | 0.76997 | 41.588 | 1 | 7500 | 0.10734 | 1424.1 | 1549.8 | 9.7144 | 22.931 |
| 4.98 | 124.49 | 102.49 | 34.899 | 25.305 | -0.56969 | 0.68358 | 43.107 | 1 | 7500 | 0.24841 | 1544.6 | 1572 | 6.0525 | 12.506 |

**brake, car 5** (start 40 m/s, brake 1 (the automatic then reverses))

| | | | | | | | | | | | | | | |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.498 | 6.8931e-09 | 16.89 | -1.8709e-08 | 27.528 | 3.4795e-09 | -6.5646e-10 | 27.513 | 2 | 3228.9 | 0 | 740.27 | 2.9776e-05 | 19.53 | 100 |
| 0.996 | 1.2019e-08 | 27.367 | 3.4933e-08 | 14.969 | 5.8752e-09 | 3.2549e-10 | 14.959 | 1 | 894.49 | 0 | 196.23 | 1.7579e-05 | 0.041519 | 100 |
| 1.494 | 1.8262e-08 | 31.47 | 2.4923e-10 | 1.7089 | -2.8192e-10 | -2.3125e-10 | 1.7026 | 1 | 621.58 | 0 | 1.8812e-06 | 1.2626e-06 | 100 | 100 |
| 1.992 | 9.3956e-09 | 31.354 | -1.2483e-08 | -2.2644 | 2.8491e-08 | 3.6745e-09 | 2.2639 | 255 | 2644.7 | 0 | -62.493 | -189.24 | 4.1529 | 100 |
| 2.49 | 6.5029e-06 | 29.358 | 0.00083267 | -5.4483 | 0.0010682 | -9.2035e-06 | 5.4476 | 255 | 4979.1 | 0 | -83.506 | -659.13 | 81.552 | 100 |
| 2.988 | -0.00099468 | 25.955 | -0.012147 | -8.3947 | 0.030651 | -0.0025389 | 8.3937 | 255 | 6536.2 | 0 | -51.153 | -314.78 | 29.192 | 47.582 |
| 3.486 | 0.0050738 | 21.043 | 0.010661 | -11.602 | 0.05105 | -0.0034639 | 11.6 | 255 | 6280.8 | 0 | -122.5 | -659.13 | 19.674 | 100 |
| 3.984 | 0.042624 | 14.29 | 0.15928 | -15.421 | -0.028346 | -0.01304 | 15.419 | 255 | 6629.9 | 0 | -618.21 | -578.66 | 12.338 | 41.298 |
| 4.482 | 0.16308 | 5.5224 | 0.30802 | -19.512 | -0.050742 | -0.018337 | 19.511 | 255 | 6606 | 0 | -712.14 | -659.13 | 17.392 | 0.078648 |
| 4.98 | 0.3392 | -4.9453 | 0.36112 | -21.979 | -0.072273 | -0.013041 | 21.98 | 255 | 6871 | 0 | -762.59 | -659.13 | 18.304 | 3.2601 |

**handbrake, car 0** (start 25 m/s, handbrake 1, input 1)

| | | | | | | | | | | | | | | |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.498 | 0.48944 | 11.396 | 2.8183 | 20.217 | -1.2627 | 0.21242 | 20.412 | 1 | 3066.5 | 0.19912 | 702.96 | 273.31 | 0.40446 | 62.036 |
| 0.996 | 2.8239 | 19.24 | 4.8822 | 10.887 | -2.8587 | 1.3042 | 11.925 | 1 | 957.23 | 0.46136 | 244.08 | 196.13 | 0.82281 | 41.187 |
| 1.494 | 4.348 | 22.606 | 1.1772 | 3.439 | -1.7852 | 2.5205 | 3.6299 | 1 | 141.8 | 0.49834 | 3.6653 | -9 | 42.605 | 57.822 |
| 1.992 | 4.5648 | 23.181 | 0.0169 | 0.11221 | 0.030624 | 2.8148 | 0.11352 | 1 | 220.45 | 0.5145 | -5.7937 | -1.4761 | 15.746 | 63.345 |
| 2.49 | 4.5682 | 23.202 | 0.0016355 | 0.014237 | 0.0037135 | 2.8087 | 0.014336 | 1 | 139.52 | 0.51498 | -0.7454 | -0.14506 | 19.764 | 72.365 |
| 2.988 | 4.5685 | 23.206 | 8.0885e-05 | 0.0051134 | 0.00114 | 2.8077 | 0.0051145 | 1 | 117.42 | 0.51502 | -0.23204 | -0.048524 | 8.2512 | 74.388 |
| 3.486 | 4.5685 | 23.208 | -0.0001247 | 0.0038593 | 0.00078371 | 2.8073 | 0.0038613 | 1 | 103.51 | 0.51503 | -0.16127 | -0.035596 | 1.6538 | 75.159 |
| 3.984 | 4.5685 | 23.21 | -0.00014938 | 0.0037069 | 0.00074023 | 2.8069 | 0.0037098 | 1 | 385.96 | 0.51503 | -0.15162 | -0.033928 | 0.21886 | 75.362 |

Slides and wheelspin are chaotic to some degree: a port with other rounding agrees to 3-4 digits in the settled phases only, and only when the drivetrain is ported too. The runs are deterministic: a bit-exact port reproduces every digit.

## 17. Rumble and wheel force (human car, every substep in system state 6; compared numerically, section 15)
**Surface rumble** 0x498010, called by the effect player 0x497ed0 once per pass (race state 3, not paused), front wheels 0 and 1 separately: when the wheel is grounded and the surface of its cached triangle has RUMBLE id > 0, effect `id` loops on the player's pad; another id, no contact or no material stops the old one. The update stands in the main loop behind the input and before the tick (0x49a579), so it sees the state after the tick before.
One effect runs only once per player: with both wheels on the same surface the second one gets no handle (0x497db0 returns 0) and tries again in every pass, so it takes over when the first wheel leaves. scale = clamp(ve4*0.04, 0, 1), ve4 = MODEL+0xe4 (signed: 0 in reverse).
With SURFACE_SCALE_BUMPS the product is first multiplied by lateral / width of the node ([track+0x28][node]); a negative lateral therefore gives 0 (sic).
**Bottoming** (section 7): effect 10, only when [race record 0x49c790 +0x6c] (location) is 1 or 6, only when the slot's cooldown +0x2f4 is 0, then +0x2f4 = 0.5 s (also when the profile has the vibration off). Engine and skid rumble 0x498280: car-drivetrain.md.

**Steering-wheel force** 0x512d80 fills MODEL+0x100, 0x5133e0 sends it (only controller type 3 = wheel; times the profile's FFSTRENGTH) and clears it. Each part adds the one of its two values with the larger magnitude (the second when equal), and the sum is clamped to -1..1 after every part (0x513320); nothing is added in a replay. v = |ve4|:
1. self-aligning, v > 1 and a front wheel grounded: 0.5 * sum over grounded front wheels of W.e4*sgn(W.dc).
2. slip shake, v > 2, state speed > 1 and the largest slip W.d8 of the grounded wheels > 50: pair (2*max(W0.d8, W2.d8)*W0.c8, 2*max(W1.d8, W3.d8)*-W1.c8), each 0 if its front wheel is airborne.
3. drag difference: -(v/100)*(DRAG(FL) - DRAG(FR)) (0 for an airborne wheel), if its magnitude > 0.01.
4. idle shake, only in neutral (gear 0): sin(crank angle MODEL+0x90) * rpm/[engine+0x30], if its magnitude > 0.25.
5. bumps: for each grounded front wheel d = |W.ec| (last deflection change; 0 when airborne). Bump height |p.f0| < 0.0001: d = 0 if d < S*0.5, factor 20; else factor 15 without the threshold. FL value -factor*d, FR value +factor*d. If **both** front surfaces have SURFACE_SCALE_BUMPS (the smaller of the two bytes is not 0), both are multiplied by clamp(3*|car+0x100 / width|, 0, 1) (the distance from the racing line, not the lateral).
   The test for KERB_OVAL (21) in 0x5131b7..0x5131f4 only chooses the number of the part, which nothing reads.

## 18. Open points
- The start poses of section 16 are for a flat plane; on a real grid the ground under each wheel changes them. Live, JAPBF, player CAPRI_RS2600_EV in the pre-race state: height over the plane of wheel 0 -0.02770, y (0.01353, 0.01385, 0.02554, 0.02526), springs (6293.4, 6325.6, 5700.5, 5670.7).
- Writers of W.b4 (extra grip) other than the one that clears it (0x50d200, end of the super start) and of the wind: none found; both are 0 at the end of all 16 recorded races.
