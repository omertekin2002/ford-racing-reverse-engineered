# Effects: particles, tyre smoke, dirt, skid marks, sparks, snow, leaves, boost flame and blur

Original: `game/fr3.exe`, library particle code 0x468ef0..0x471f30 and game code 0x515xxx..0x51cxxx (`wheeleff.c` 0x517750..0x519f20, `efftex.c` 0x519f20..0x51a440).

**Evidence.** Every formula below was read from the machine code. Those marked **[P]** also exist as Python and were run against the original code in the emulator on random states, with the x87 control word of the running game (0x1e7f):

| probe (`scripts/reference/probes/`, tools venv python) | what | agreement |
|---|---|---|
| `effects_port.py check` | curves, emitters with whole particle lives, spawn, colours, smoke amount, all six wheel effects | 1111/1111, 299/300 (the odd one: a last-digit difference of 2.5e-6 m/s in one velocity component of a 5.6 m/s particle), 400/400 each, 1000/1000 |
| `effects_ring.py` | sparks (emit, move, vertices), snow (start, 90 ticks) | 11/12 (one spark 1e-4 m off after 1 s: rounding), 3078/3078 vertices, 4/4, 4/4 |
| `effects_billboard.py` | particle quads: visibility, pixels, vertex colours, blend states | 200/200 |
| `effects_leaves.py` | leaves thrown up by wheels | 60/60 |
| `effects_rest.py [vectors]` | skid strips, falling leaf boxes, boost flame, exhaust smoke, speed streaks, blur table, shuffle and wedges, slow sparks, half particles | 40/40, 20/20, 100/100, 100/100, 20/20, 32/32 and 60/60, 4/4, 2/2 |
| `effects_defs.py` | dump of the effect table the original parsed | - |
| `effects_emitters.py [TRACK]` | emitters, leaf boxes, snow of every track, from the files | - |
| `effects_live.py N DIR` | photographs and pool counts in the running game | - |
| `render-effects-2d_draws.py random` | every corner that all passes give to Direct3D, against `fr3-render`: random states at 640x480 (JAPBF, ENGAF, OVAL1F, JAPAF, split screen) and at other window sizes (PACBF, DESA, RELAY split screen 1280x720; JUNGC 1920x1080; PACAF 2560x1080; ALASBR 800x600) | all; places within 1e-5 of the picture, colours and states equal |
| `render-effects-2d_live.py N DIR [--cars]` | pictures of five steps after each other, with and without cars, against `fr3-render` | 99.97 % of the pixels within 2 of 255 |
| `effects_live2.py N DIR` | control word, split-screen share, leaf boxes, slot textures, blur while paused, in the running game | - |
| `sim-effects_whole.py` | whole races **with their pictures** (0x49a6a0 with drawing, on a stand-in for Direct3D) against races that the port runs alone from the files: leaves, snow, waterfalls, chimneys, mist in split screen, boost, sparks at a wall, slipstream, relay, OVERTAKE, time attack with a ghost (7600 ticks), a car taken out, demo, 60 and 120 Hz and two substeps in a tick; 900 to 1300 ticks each | every number of the world equal |
| `sim-effects_vectors.py` | the port (`fr3-sim/src/effects`): whole ticks of wheel effects, flames, sparks, particles, snow, leaves, streaks, car parts, light on cars, on random cars on four tracks and with two players; the same calls inside real races; colours | every stored number equal: 270 episodes of 1 to 30 ticks, 310 calls of races, 600 colours |

**The Python probes are the authoritative form of this spec**; the text gives the same rules. Not here: exhaust flame *meshes* and lamp flares (`render-cars.md` 3.5, 11), sun and street-lamp flares
(`render-world.md` 7), bloom, depth of field (`render-world.md` 9), movable cones, barrels, fragments (`collision.md` 8), gate and mode cones (modes specs).
**There is no rain**, no wet-road spray, no puddle effect and no glass or bodywork debris effect in this game. Precipitation is snow only (section 7).

Conventions: metres, seconds, y up. **Arithmetic: f64 operations; every stored variable is a f32, truncated toward zero** (the game thread runs the x87 at 53 bits, round toward zero: read live here as 0x0e7f). Constants are f32 rounded to nearest. `T` = tick length `[8e3550]`. `trunc` = toward zero (0x5336da + FISTP). Colours are ARGB dwords; `R G B A` in the .PSE files. `right, up, fwd` = rows of the car matrix.
`unit(v)` of a zero vector = 0. `frac(x)` (0x42acd0) = x - trunc(x) under that rounding mode, so negative for negative x (an emulator left in round-to-nearest gives x minus the nearest integer, which is wrong).

Random generators: `r16` = engine 16-bit LCG at 0x899220: `s = (s*0x196611 + 0x3c6ef35f) & 0xffff`, value `s/65536` (from 1: 22896, 33743, 11806, 63325); used by all particles and wheel effects.
`r15` = the ANSI generator `s = s*0x41c64e6d + 0x3039`, value `((s >> 16) & 0x7fff) * 3.05185094e-05` (0..1 inclusive); engine seed 0x58f3d4 (snow, sparks, leaves), app seed 0x59261c (boost flame). Only their statistics matter to the eye. The engine and the app generator begin with the time of day at program start (0x42ade0; the state before the first flake of a run equals the app seed), so no two runs of the original are the same.

## 1. Order

Simulation, per tick:
0. For every car, after its boost flame strength (0x4e05c0): boost flame emitters 0x4e06b0 (section 4.4). The exhaust smoke (4.5) is set later, while the picture is drawn (0x4df0d0 -> 0x4dc1e0), so its emitters stand where the car was one tick before.
   In a picture: light of the cars 0x514ac0 (by the places of the picture before), cars and exhaust smoke 0x4df0d0, opacity bytes 0x5152f0, cars in the view 0x5154c0. The smoke therefore goes by the opacity and the view of the picture before.
   With FR3AddOns the ticks draw nothing: this happens in the pictures between them, with cars and cameras where the picture has them and with the time of the ticks since the picture before (`race-flow.md` 5.4).
   The first picture of a race still has the cameras of the race's creation (0x4eb5c0: camera 0, looking back at the player's car), so only that car is in it; from the second one on it is the intro.
1. For every car, at the end of its update (0x4e0059, only for cars that are updated): **wheel effects** 0x517930 (section 4): switches the wheel emitters on or off and writes the skid strips.
   A car that is taken out of play has all its emitters switched off (0x4dcee0).
2. 0x514f60(T), once per pass of the main loop, after all entities: particles 0x4697f0, snow 0x46b4a0, sparks 0x46bb70, leaf boxes 0x46cc10, thrown leaves 0x46d040, speed streak phase 0x51a470, blur phase 0x51a570 (`+= T`). T is the tick length, also for particles.
   All of these use the **camera** position of each player (0x4ebd30; the camera entity, not the car).

Drawing (0x51ba30, pass 12 of `render-world.md` 1: after the bloom and flares, before name tags; main view only, once per player):
particles, snow, thrown leaves, leaf boxes, sparks. (A mirror view, switched off in this game, would get only the particles.) Skid marks are drawn with the ground in pass 4 (after car shadows), also into the reflection picture. Boost blur or speed streaks come at the very end (pass 15), under the HUD.

Common state: no fog, Z test on (LESSEQUAL), **no Z write**, no culling, no alpha test, texture stage: colour = texture * vertex colour, alpha = texture * vertex alpha, linear min/mag filter.

## 2. Effect definitions (`game/EFFECTS/*.PSE`)

0x4699e0 loads `EFFECTS\INCLUDE.INC`: the `#include` list in that file, in order (24 effects). **BK_SMOKE, DUST, DUST_LOW, GRAVEL and TYRE.PSE are not included and are never loaded.** Table 0x899330, 0xf8 bytes each, count 0x590648:

| off | field | tag |
|---|---|---|
| +00 | name[0x80] | NAME |
| +80, +8c | f32 start size[3], end size[3] | START_SIZE:(a):(b):(c), END_SIZE |
| +98, +a4 | u32 ARGB start[3], end[3] | START_COLOUR:(R,G,B,A):..., END_COLOUR |
| +b0, +bc | f32 life[3], 1/life[3] | LIFE |
| +c8 | f32 gravity m/s^2 | GRAVITY |
| +cc | f32 spread, radians (file: degrees) | SPREAD |
| +d0 | f32 particles per second | RATE |
| +d4, +d8 | fade distance, 1/it | FADE_DISTANCE |
| +dc | update radius **squared** | UPDATE_RADIUS |
| +e0 | texture slot | TEXTURE_SLOT |
| +e4, +e8, +ec | number of sizes, colours, lives | - |
| +f0, +f1, +f2 | u8 curve of GROWTH, COLOUR_CHANGE, FADE | |
| +f3 | bit 1: GROWTH_ORIGIN_BASE. Bit 0 would be ROLL, but the ROLL handler (0x46ace0) ignores its argument and **clears it**: nothing ever rotates | ROLL |
| +f4..+f7 | u8 BOUNCE, DRAG, ZWRITE, ADDITIVE | |

`//` starts a comment anywhere in a line. A missing tag leaves 0. Loaded values (life s, sizes m; `start > end`):

| effect | slot | life | size start > end | colour RGBA start > end | gravity | spread deg | rate | growth, colour, fade | flags |
|---|---|---|---|---|---|---|---|---|---|
| SAND | DUST | 1.4 | .238 .238 .238 > .651 .991 1.537 | 222 212 148 0 > 182 172 108 125 | 0 | 2.8 | 40 | 10 0 6 | base |
| SAND_LOW | DUST | 0.2 | .138 x3 > .651 .391 .537 | 222 212 148 0 > 47 47 47 120 | 0 | 10 | 25 | 1 0 6 | base drag |
| GRASS | GRASS | 0.9 | .3 .3 > .3 .3 | 0 0 0 100 > 0 0 0 0 | 9.81 | 10 | 30 | 0 0 3 | base bounce **additive** |
| MUD | DUST | 1.2 | .3 .4 .5 > .5 1.5 3 | 0 0 0 150 > 0 0 0 0 (x3) | 4 | 10 | 40 | 1 0 3 | base drag |
| MUD_LOW | DUST | 0.4 | .3 .4 .5 > .5 1.5 3 | 0 0 0 120 > 0 0 0 0 (x3) | 0 | 10 | 20 | 0 0 3 | base drag |
| STREAM | STREAM | 0.5 | .5 .3 > 1.5 2 | 148 145 145 128, 188 180 180 128 > 0 0 0 0 | 25 | 5 | 15 | 1 0 1 | base |
| BOOST | BOOST | 0.05 | 0 > 0 (code) | 0 (code) | 0 | 0 | 650 | 4 4 1 | additive |
| EXHAUST | EXHAUST | 0.4 | .4 > 1 | 160 160 160 16 > 255 255 255 16 | 0 | code | code | 1 0 9 | drag |
| RUBBER | DUST | 2 (code) | .238 x3 > .951 .85 .937 | 100 100 100 0 > 255 255 255 195 (code) | 0 | 5.8 | 25 (code) | 10 0 6 | base |
| SNOW | DUST | 1.4 | as SAND | 255 255 255 0 > 255 255 255 125 | 0 | 2.8 | 40 | 10 0 6 | base |
| SNOW_LOW | DUST | 0.2 | as SAND_LOW | 255 255 255 0 > 255 255 255 120 | 0 | 10 | 25 | 1 0 6 | base drag |
| MIST | DUST | 2.2 | 5 > 5 | 200 200 200 0 > 200 200 200 100 | 0 | 180 | 8 | 0 0 8 | fade distance 50, radius 200 |
| SPRAY | SPRAY | 2.2 | 5 > 5 | 200 200 200 0 > 200 200 200 150 | 0 | 40 | 4 | 0 0 6 | drag |
| FIRE | FIRE | 1.4 | .5 x3 > 1.8 2 1.5 | 255 204 51 0 (x2) > 223 169 6 100, 202 80 32 100 | 0 | 20 | 15 | 6 10 6 | additive, radius 250 |
| FIRE_SMALL | FIRE | 1 | .5 x3 > 1.5 1.8 1.3 | as FIRE | 0 | 15 | 15 | 6 10 6 | additive, radius 250 |
| INDUSTRIAL_CHIMNEY_SMOKE | DUST | 6 | 0 > 6 7 8 | 90 90 90 200 > 140 140 140 0 | 0 | 15 | 3 | 7 1 3 | |
| HOUSE_CHIMNEY_SMOKE | DUST | 7.6 | 0 > 7 | 255 255 255 76 > 255 255 255 0 | 0 | 40 | 3 | 7 1 3 | |

MOLTERN, SPARK and the five BARN_ON_FIRE effects are loaded but nothing uses them (no code looks them up except TRK_PART.TPE, and no track has a BARN locator). The visible sparks are section 6, not SPARK.PSE. `.PSE` and `TRK_PART.TPE` numbers are read with `sscanf("%f")` and are rounded to the nearest f32 (0.238 is 0x3e73b646), unlike those of the .DAT files (0x42d430). A half is rounded away from zero, -0 becomes 0, denormal numbers become 0.
The loader stops at a file that lacks one of the 19 tags from NAME to DRAG (mask 0x89b234); only FADE_DISTANCE and UPDATE_RADIUS may be missing (then 0; FADE_DISTANCE 0 is ignored). It also stops when START and END lists of colours or of sizes have different lengths, at BEGIN:EFFECT
within an effect and at END:EFFECT outside one. Lines are cut after 255 characters and the rest is read as a line of its own. (`formats-content_changed.py`)

**Texture slots** (0x519f20 creates, 0x51a130 binds at each race start). Name looked up in the track's textures (T) or in `3DDATA/MISC` (M); not found: `SMOKEANDDUST` of the track:
TYRE_SMOKE = M `TYRE` (no loaded effect uses it), DUST = T `SMOKEANDDUST`, BOOST = M `BOOST`, GRASS = T `GRASS` (required), SPARK = T `SPARK` (no fallback), SPRAY = T `SPRAY`, EXHAUST = M `EXHAUST`, FIRE = T `FIRE`, STREAM = T `STREAM`.
Other effect textures: skids T `TYRE_SKID`, `TYRE_DENT` (fallback the same); M `SNOW_FLAKE` 32x32, `SPARK` 64x64, `LEAFS` 64x64 (2x2 leaves), `SPEED_STREAK` 64x32.

**Curves** (table 0x89c474, 0 <= t <= 1) **[P]**: 0 NONE: 0. 1 LINEAR_UP: t. 2 LINEAR_DOWN: 1-t. 3 SQUARE_UP_ACC: t^2. 4 SQUARE_UP_DEC: 1-(1-t)^2. 5 SQUARE_DOWN: 1-t^2.
6 SQUARE_UP_DOWN_20: t <= 0.2: 1-(t/0.2-1)^2, else 1-((1-t)/0.8-1)^2. 7 SQUARE_UP_20: t <= 0.2: 1-(t/0.2-1)^2, else 1. 8 SIN: sin(pi*t). 9 SIN_HS: sin(2.64159274*t + 0.5). 10 SIN_RAMP_SUSTAIN: t < 0.5: 1-(2t-1)^2, else 1.

| k \ t | 0 | .1 | .2 | .4 | .6 | .8 | 1 |
|---|---|---|---|---|---|---|---|
| 3 | 0 | .01 | .04 | .16 | .36 | .64 | 1 |
| 4 | 0 | .19 | .36 | .64 | .84 | .96 | 1 |
| 6 | 0 | .75 | 1 | .9375 | .75 | .4375 | 0 |
| 7 | 0 | .75 | 1 | 1 | 1 | 1 | 1 |
| 8 | 0 | .309017 | .587785 | .951057 | .951056 | .587785 | -8.7e-08 |
| 9 | .479426 | .69193 | .856432 | .9999 | .870706 | .504082 | -8.7e-08 |
| 10 | 0 | .36 | .64 | .96 | 1 | 1 | 1 |

## 3. Particle system [P]

One pool of **1500** particles (0x590688, 0x50 bytes; free list 0x89c4a4, free count 0x89c4a0). Empty pool: nothing is born. A *group* (0x30 bytes, list 0x590684, newest first) has emitters (0xb0 bytes) and a list of its particles.

Emitter: +00 on, +04 effect handle (index*2+1), +08 position, +18 previous position, +28 unit direction, +38 speed, +3c timer, +40 spread, +44 rate, +48 life[3], +54 start size[3], +60 end size[3], +6c start colour[3], +78 end colour[3], +84 slot,
+88/8c/90 counts, +94/98/9c running indices (size, colour, life), +a0 "has a previous position", +a8 the four bytes f0..f3 of the effect (copy, can be changed per emitter), +ac group.
Particle: +00 position, +10 velocity, +20 start colour, +24 end colour, +28 emitter, +2c slot, +2d size index, +2e bucket, +30 t, +34 life left, +38 life, +3c birth height, +40 size, +44 roll (never drawn), +48 curves, +4c next.

Per tick, for each group: every emitter, then every particle (newest first), including the ones just born.

**Emitter** 0x46dcc0, skipped when off, or when the effect has an update radius and the distance to camera **1** is larger (then the timer also stands still):

    move = has_prev ? (prev - pos) * (1/T) : 0                      // minus the emitter's velocity
    timer -= T
    if rate > 0: while timer < 0:
        age = -timer
        p.position = pos + (dir * speed + move) * age               // as if born 'age' seconds ago on the way
        life, size pair, colour pair = entry [index] of each list; each index += 1, wraps at its own count
        spawn(p, age); timer += 1 / rate
    prev = pos; has_prev = 1

The size, colour and life lists therefore run round-robin, independently. Switching an emitter off (0x46dc40) clears on and has_prev, but not the timer.

**Spawn** 0x46e5e0: life left = life - age, size = 0, t = 0, birth height = position.y.
**Two humans (split screen): every second birth is dropped.** 0x49f847 sets the share `[58fef0]` to 0.5 with two local players, else 1 (read live: 0.5 and 1). One counter `[89c470]` for all emitters: +1 per request; if 1/share > counter: no particle (and no random numbers); else counter = 0. The emitter's lists still advance. Applies to all particles, not to sparks, snow or leaves.
Velocity = dir * speed, or with spread s > 0:

    a = (r16() - 0.5) * s * 2;  b = (r16() - 0.5) * s * 2                           // -s..s: a square, not a cone
    local = (cos b * sin a, sin b, cos b * cos a) * speed
    M = rotation with yaw = atan2(dir.x, dir.z), pitch = asin(dir.y);  velocity = local * M
    M rows: (cy, 0, -sy), (-sy*sp, cp, -cy*sp), (cp*sy, sp, cp*cy)

**Particle step** 0x46dfe0, 0x46e4c0:

    if life_left <= 0: free it
    if life_left < life:                                            // false only for age exactly 0
        k = DRAG ? 1.8 * T : 0
        pos += vel * T;  vel.x -= vel.x * k;  vel.z -= vel.z * k;  vel.y -= gravity * T        // no drag on y
    t = clamp(1 - life_left / life, 0, 1)
    if BOUNCE and pos.y < birth height: pos.y = birth height; vel.y *= -0.4
    old = size;  size = growth curve id != 0 ? (end - start) * curve(t) + start : start
    if BASE: pos.y += size - old                                    // the first step lifts it by the whole size
    life_left -= T

Then the group's bounding sphere is rebuilt from boxes of +-size/2.

Vector (T = 0.0166, emitter at the origin just switched on, first particle, `effects_port.py vectors`):

| effect, velocity, r16 seed | after ticks | position | velocity | size | life left | drawn BGRA |
|---|---|---|---|---|---|---|
| RUBBER, (3, 0, 4), 1234; next timer 0.0234 | 1 | .105271 .2572595 .127997 | 3.341629 -.253952 3.710663 | .2614751 | 1.9668 | 100 100 100 15 |
| | 10 | .6045102 .4129124 .6823699 | same | .4550687 | 1.8174 | 100 100 100 128 |
| | 30 | 1.71393 .6448521 1.91431 | same | .7713214 | 1.4854 | 100 100 100 194 |
| SAND, (0, 0, 10), 1234; timer 0.0084 | 1 | .007177282 .2532842 .3317947 | .4323664 -.2452759 9.987637 | .2573557 | 1.3668 | 148 212 222 14 |
| | 30 | .2153184 .4944604 5.139838 | same | .6166082 | .8853996 | 148 212 222 120 |
| GRASS, (1, 2, -1), 7; timer 0.0167333 | 1 | .02799233 .3687104 -.0328044 | .6862851 1.976337 -.9761692 | .3 | .8668 | 0 0 0 99 |
| | 30 | .3583698 .2226011 -.5027318 | .6862851 -2.746197 -.9761692 | .3 | .3853996 | 0 0 0 69 |

### 3.1 Drawing particles [P]

Collect (0x46faa0): groups whose sphere touches the frustum, at most 128, sorted by depth of the group centre, **near first** (so the 512 go to the nearest groups; the insertion is not exact: a group farther than the one before it goes behind the first one that is not nearer); at most **512** particles per view. Drawing starts at the far end. Buckets: additive (2), then normal (3) (0 and 1 are the ZWRITE variants, unused).
Inside a bucket by group order and then depth, far first (three groups at 10, 20, 30 m come out as 33 30 28 25 22 19 12 11 8).

    view = world - camera, rotated;  z = view.z;  W = viewport width in pixels;  f = projection scale (457.007 px at 640x480, 70 deg)
    px = 2 * size * f / z                      // the quad is 2*size metres wide: "size" is the HALF width
    if colour curve or fade curve != 0:
        rgb = trunc(start + (end - start) * colour_curve(t));  a = trunc(start.a + (end.a - start.a) * fade_curve(t))     else start colour
    if px > W: skip                            // too close
    if px > 0.75 W: a = trunc(a * (W - px) / (0.25 W))
    if fade distance and z < it: a = trunc(a * clamp(z / fade distance, 0, 1))
    if a < 8: skip
    skip if z < near plane or the quad is outside the viewport

So with COLOUR_CHANGE NONE (curve 0) the rgb stays the **start** colour for ever; the end rgb is never seen.
Quad 0x470180 (screen space, x, y, z of the projection, rhw = 1/z): centre +- size*f/z, uv (0,0) top left .. (1,1) bottom right. **The two bottom corners have rgb = trunc(rgb * 0.5)**, same alpha: smoke is lit from above.
Bucket 3: SRCALPHA / INVSRCALPHA. Bucket 2 (additive): **ONE / ONE** and rgb is first multiplied by a/255 (corner values `trunc(c*m)`, `trunc(c*m*0.5)`).

Vector (640x480, camera of `snap_race0`): z 51.8003120, size 5.56242928, BGRA (159, 249, 255, 75), additive: half height 49.07445, top corners (46, 73, 75, 75), bottom (23, 36, 37, 75).

### 3.2 Track emitters

`DATA/ASCII/TRK_PART.TPE` (0x469380) maps a locator group name to an effect and a speed: FIRE>FIRE 5, FIRE_SMALL>FIRE_SMALL 5, FAST_STREAM_MIST>MIST 5, WATERFALL_SPRAY>SPRAY 10, WATERFALL_TOP>SPRAY 10, INDUSTRIAL_CHIMNEY_SMOKE 7.5,
HOUSE_CHIMNEY_SMOKE 7.5, five BARN_ON_FIRE names 8. At track load (0x469110) every record of every child shape of `<TRACK>_PARTICLES` whose link word (low half of word 1) is the index of such a name in bininfo table 5 becomes one group with one emitter,
always on, at the record's position, velocity = **up axis** of its rotation (rows of 0x42a410(-yaw, -pitch, roll)) * speed. They never move. Other names (FR2 tracks: WATER_SPRAY, BLACK_SMOKE, MOLTEN_SPARK, DRAGON_FIRE, FIRE_WORK) give nothing.

JUNGC has its own `SPRAY` texture (the slot is not the `SMOKEANDDUST` fallback, read live); in PACAF, JAPBF and ALASBF, too, all nine slots have their own texture. Shipped (`effects_emitters.py`): ALASAF/R 6 mist; ALASCF/R 7 industrial; JAPBF/R 5 house; JAPCF/R 4 house + 4 industrial; PACAF/R 4 mist; PACBF/R 6 fire; JUNGC 14 waterfall top. JAPBF positions: (-1474.401, -15.562, 779.634), (-1556.957, 17.868, 615.682),
(-1527.403, 8.494, 819.610), (-1513.119, 12.338, 564.439), (-1459.835, -14.0, 598.021); each has 23 live particles in the snapshot (3/s * 7.6 s). At race start they begin empty.

## 4. Wheel effects 0x517930 (every car, every tick)

Each car has 4 x 0x3c bytes (car data +0x280): +00 skid state, +04 skid timer, +08 smoke amount, +0c skid strip, +10 ground cache, +14 group, +18 GRASS, +1c SAND, +20 SAND_LOW, +24 MUD, +28 MUD_LOW, +2c STREAM, +30 RUBBER, +34 SNOW, +38 SNOW_LOW emitters.

Once per call: `big = trunc(r16()*3) + 2` (2, 3 or 4: which rear wheel throws the big cloud this tick; 4 = none).
Per wheel i (0 FL, 1 FR, 2 RL, 3 RR; needs a known ground surface under it):
- pos = car matrix * place of the hub **in the drawn model** (first node of `HUB_*`, +0x10; `render-cars.md` 3.1: as the last picture left it) + car position, with y replaced by the wheel's ground height (wheel +0x98);
- dir, speed = unit and length of the body velocity (body +0x5d0); rpm = |W+0xc4|; grounded = wheel +0xfc;
- lat = clamp(slip angle in degrees / 90, 0, 1) (0x512460); slip = clamp(slip percentage * 0.01, 0, 1) (0x5123d0);
- tex = average colour of the ground texture; ground = tex * ground vertex colour / 255 per channel (trunc).

A wheel without a known ground surface (0x519a30 = 0: no triangle, an unset material field or surface 0, INVALID) is left out of everything below: its emitters keep the state of the last tick, its smoke amount stands still and an open skid strip stays open.

Then, if the car is in play (body +2; if not, all emitters go off and nothing else happens): skid marks (section 5) for all four; the smoke amount of each; **all** its emitters off; and for each grounded wheel, while the car is visible (car data +0x80: a bit for each view that has the car in its picture, written by 0x5154c0 when the 3D world is drawn, i.e. at the start of the tick with the cameras of the last one; bit 0 player 1, bit 2 player 2; the bounding sphere against the planes of the view, 0x43f470), the emitter of the ground's EFFECT_TYPE (`SURFACE.DAT`):

| EFFECT_TYPE | no. | effect |
|---|---|---|
| CONCRETE, KERB, PAVING, STONE, TARMAC | 1, 6, 12, 17, 19 | tyre smoke, 0x5189b0 |
| DRYGRASS, GRASS | 2, 4 | GRASS, 0x519040 |
| FOLIAGE | 3 | thrown leaves, 0x5199a0 (section 8) |
| GRAVEL, MUDSOFT, MUDHARD, MUDHARD_WET | 5, 9, 10, 11 | MUD, 0x519300 |
| SANDPACKED, SANDLOOSE | 14, 15 | SAND, 0x5195c0 |
| SNOW | 16 | SNOW, 0x519100 |
| STREAM, WATERFALL | 18, 20 | STREAM, 0x5197c0 |
| INVALID, LAVAHOT, LAVACOLD, RAILWAY, WOOD | 0, 7, 8, 13, 21 | none |

### 4.1 Smoke amount 0x518630 [P]

Computed for every wheel on every surface (it keeps running off the tarmac). Three targets, each approached from the current amount; the largest result wins, at most 1.

    burn = side = brake = 0
    if grounded:
        if speed < 7 and engine rpm >= 4500 and no super start running (MODEL+0x80 <= 0) and gear is 1 or 2 and slip > 0.9: burn = 0.9
        if lat > 0.2: side = (lat - 0.2) * 5 * 0.625;  front wheels below 10 m/s: side *= 0.1
    if speed > 2:
        if brake pedal > 0.8: w = wheel 0: 1 + steer, wheel 1: 1 - steer, rear: 0;   brake = (pedal - 0.8) * 5 * w * 0.6     // steer = MODEL+0x44
        if handbrake > 0.95 and rear wheel: brake = max(brake, 0.9)
        if speed < 10: brake *= (speed - 2) * 0.125
        brake = clamp(brake, 0, 1)
    amount = min(1, max(ramp(burn, up 1.5/s, down 0.25/s), ramp(side, 1.75, 1), ramp(brake, 1.75, 0.75)))

One tick of 1/60 s from 0.3: side slip 0.6 at 20 m/s rear: 0.3291667; full brake steer +0.5, wheel 0: 0.3291667, wheel 1: 0.3 (target 0.3); handbrake at 8 m/s: 0.3291667; burn: 0.325; nothing: 0.2958333.
Live (`effects_live.py`): 0.52 s of handbrake at 61 km/h: rear 0.55; after 0.8 s 0.9; the pool goes from 1375 to 1256 free.

### 4.2 Tyre smoke 0x5189b0 [P]

    a = trunc(amount^2 * 96);  off if amount <= 0 or a == 0            // so nothing below 0.103
    colour = lit(rgb (220, 226, 238), 0.75);  start = colour with alpha 0, end = colour with alpha a
    vel = dir * speed * 0.2 - fwd * (rpm * 0.001 * 3)
    vel += right * (0.5 - r16()*1.375)  left wheels;  right * (r16()*1.375 - 0.5)  right wheels        // one r16 per component x, y, z, w
    vel += fwd * ((r16() - 0.5) * 2)   (again one per component);   vel.y = 0
    speed <= 7.5: life 2, rate 8;  >= 45: life 1, rate 100;  between: k = (speed - 7.5) * 0.0266666673 (0..1): life 2 - k, rate 8 + 92k
    life += life * 0.4 * r16()
    pos.y += 0.08;  pos += right * (r16() * tyre WIDTH) (one per component) - right * WIDTH/2

The order of the draws is: 4 (side), 4 (forward), 1 (life), 4 (position).

**lit(c, k)** 0x5181d0: light L (r, g, b) = ambient + directional light of the car's current light area, else of the track (`894dd8` + `894ddc`, both /255); c' = clamp(c*L, 0, 255); result trunc(c + (c' - c)*k); alpha kept.
**scale(c, k)** 0x40ed40: trunc(clamp(c*k, 0, 255)). **jitter(c)** 0x519d30: scale(c, r16()*0.4 + 0.8).

### 4.3 The others [P]

All need speed >= 4 and rpm >= 20. Colours set only the rgb; the alphas stay those of the effect.
- **GRASS**: rgb = tex; velocity = fwd * -2.5 with y = 2.
- **SAND, SNOW**: rgb = scale(lit(jitter(ground), 0.75), 1.4) for start and end. Wheel == big: SAND / SNOW, velocity dir*speed*0.5. All other wheels: SAND_LOW / SNOW_LOW, same velocity, and the **front** wheels also +right*speed*0.1 (right wheel) or - (left wheel).
- **MUD**: as SAND, without the 1.4; colour list = c, scale(c, 0.95), scale(c, 1.05). Growth curve of the emitter: front wheels 0 (none); rear wheels 3 if the car body reaches more than 0.9 m behind the rear axle (0x519ec0), else 1.
- **STREAM**: velocity = unit(up +- right*2) * speed * 0.0153846154 * 3 (+ right wheels, - left). Colours of the file.

### 4.4 Boost flame particles 0x4e06b0

Not at the rear exhausts. Strength F = car data +0x220 (`car-drivetrain.md`: rises 4/s to 1 while boost burns above 15 m/s, falls 1/s). While F > 0 and the car is in play, two BOOST emitters (car data +0x308, +0x30c), at body position + world offset of wheel 2 and wheel 3 (wheel +0x50),
i.e. at the **rear wheels**, velocity 0:

    start size = r15()*0.015 + 0.06;  end size = r15()*0.025 + 0.25          (app seed; new values every tick, same for both)
    start colour (255, 255, 255, trunc(192*F)),  end colour (77, 164, 194, trunc(32*F))

650 per second for 0.05 s: about 32 per side, strung along the path of the wheel. Additive.

### 4.5 Exhaust smoke 0x4dca60

Once per frame per car (from `car_visual_update`): only in play, |speed| < 10 m/s, car model visible with opacity byte > 128 (0x5152f0 sets it for both views in turn, also with one player: it is always that of the **second** view, so the fading near the camera of a single player does not count; the cars are posed before the byte is set, so it is the byte of the **picture before**: a car that fades in smokes one picture later), car data +0x80 != 0; otherwise the emitters are off. One EXHAUST emitter per exhaust point (count car data +0x21c, points +0x25c, emitters +0x2f4..; `EXHAUST` names in the car file):

    q = engine rpm / MAX_RPM;  position and forward axis e = exhaust point * car matrix
    velocity = e * 4 * (MODEL+0x94 > 0.5 ? 1 : q);  velocity += car velocity;  velocity.y = 1 - q
    spread = (1 - q) * 0.5 rad;  rate = q * 5 + 9

Note velocity.y is **set**, not added. Alpha 16 of 255: barely visible.

## 5. Skid marks

Kind of mark per surface id, for (sliding, rolling), table 0x8b0990 set by 0x5173a0 (dumped from the running game). 1 = black rubber (`TYRE_SKID`), 2 = dent (`TYRE_DENT`), 0 none:
- (1, 0): all TARMAC_* and TARMAC, WOOD_ALASKA, WOOD_PACIFIC, WOOD, CONCRETE_OVAL, CONCRETE, PAVING, STONE
- (2, 2): DIRT_ALASKA, DIRT_ENGLAND, DIRT_JAPAN, DIRT_PACIFIC, SNOW_ALASKA, SNOW_DRIVEABLE_ALASKA, SAND_OVAL, SAND_PACIFIC, GRASS, GRAVEL
- (0, 2): GRAVEL_ALASKA, GRAVEL_ENGLAND, GRASS_ENGLAND, GRASS_GRIPPY_ENGLAND, GRASS_JAPAN, GRASS_OVAL, GRASS_LONG_PACIFIC, STREAM   (sic: a mark while rolling, none while sliding)
- (2, 0): SAND_WET_PACIFIC, SEA_BED_PACIFIC, SEA_SHORE_PACIFIC
- (0, 0): CONCRETE_ENGLAND, LEAVES_ENGLAND, KERB_OVAL, GRASS_SHORT_PACIFIC, STREAM_ALASKA, STREAM_PACIFIC, STREAM_FAST_PACIFIC, WATERFALL, no match

    sliding = speed > 0.3 and (slip > 0.9 or lat > 0.25)
    kind = table[surface][sliding];  if kind == 2 and speed < 4 and not sliding: 0;  if not grounded: 0

0x517e60(wheel, kind). half = tyre WIDTH * (kind 2: 0.6, kind 1: 0.5). N = ground normal, X = wheel's right axis; side = cross(cross(N, X), N). Edge points: P = (pos.x, ground height + 0.02, pos.z) +- side * half * N.y; the + point is the first of the pair (u = 0), the - point the second (u = 1). facing = |dot(dir, wheel forward)|.
- State changes to 0: if a strip is open, add a last pair with **alpha 0** and close. Change to another kind: close the same way, open a new strip.
- New strip (0x519b30): first pair with alpha 0; colour black (kind 1) or trunc(ground rgb / 2) + 128 per channel (kind 2, from `ground`).
- Same kind: timer 0 (as after opening a strip): add a pair and set the timer to 1/15 s; else move the last pair and take T off the timer. So the second pair comes one tick after the first, and at the usual T = 0.0166 the others every 6 ticks (5 moves between). Pair alpha trunc(kind 1: (r16()*64 + 96) * facing, kind 2: 64 * facing); a move (0x46f270) changes only positions and normals, not alpha or v. For kind 1 the random number is drawn on every tick, also when it only moves.
- A strip holds 16 points (8 pairs); the 8th pair is added and then a new strip of the same colour starts at the same points **with the same alpha, not 0**, so the mark has no gap.
- The strip belongs to the ground cell under its first point (no cell: no strip) and is drawn when that cell is visible: a cell takes part when its ground is drawn, or, seen or not, when it lies within 2 (dx^2 + dz^2 in cells) of the followed car; beyond dx^2 + dz^2 = 5 none does. The strip's own box is then tested against the picture. 800 strips in all (0x89f4c0, 0x58 bytes, 0x46f0a0); the oldest is reused. Cleared at race start.

Vertex: position, ARGB, u = 0 / 1 across the strip, v = 0.5 for kind 1; for kind 2 v = 0.5 + 0.5 * dot((dir.x, 0, dir.z), unit(L.z, 0, -L.x)), L = track light direction (0x519ac0): the dent texture is a shading ramp.
Draw 0x46f400: kind 1 strips, then kind 2, triangle strips of n-2 triangles, only with n >= 4; alpha *= 1 - clamp((distance from the camera - 50) / 25, 0, 1) per vertex (nothing beyond 75 m); SRCALPHA/INVSRCALPHA, no Z write, alpha test >= 1, no fog,
texture * colour. Marks stay until their strip is reused.

## 6. Sparks 0x46bd50 [P]

Called for a **human** car scraping a METAL or STONE wall (0x508010, `collision.md` 9), every tick of contact, with contact point, car up, velocity V, height of the ground under wheel 0.
Also, for **any** car, human or AI, from 0x503ff0 for each resolved contact with a movable object whose material is SPARKABLE (STONE, METAL, IMMOVEABLE; `collision.md` 7; never car against car): V = 0.8 * the velocity of the **second** body after the impulse (0x5041c0 also works out the faster of the two, but passes the second's), up and ground height of the first body. Read from code, not seen live.
A ring of 600 (0x590668: +0 array of 0x40, +8 accumulator, +c 600, +10 written, +14 allowed). Update, once per tick: accumulator += 55*T; each whole unit > 1 moves "allowed" by 1; when allowed > 600 both counters go back to 0.
An emit call fills the entries from *written* to *allowed*. Consequence: about 55 per second while scraping, but the **first** contact after a pause releases everything saved up (0..600).

    k = clamp(|V| - 15, 0, 30);  d = -unit(V);  a = cross(d, up);  n = cross(d, a)
    f = r15() + 1.2;  s = r15()*0.4 - 0.2;  u = 0.2 - r15()*0.8;  if r15() < 0.09: u = -1 - r15()*0.4
    vel = (d*f + n*u + a*s) * (k * 0.03);   pos = contact + n*u * r15()*0.1 (one draw per component);   age 0;   alive = k > 5      // so visible only above 20 m/s

There is **no speed test before the ring**: a slow scrape (even at 3 m/s) also fills all entries from written to allowed, dead, wiping older sparks in them and using up the saved stock.

Brightness b = r15()*0.35 + 0.6 per ring entry, drawn once at program start. Update (T, live entries only): v.y -= 3T; if y < ground: v.y *= -0.5, y = ground; w = (2 - age)^4 * 0.1; pos += v * **13T**; age += T; tail = v * w; dead after 2 s.

Draw 0x471850, entry i, blend SRCALPHA / ONE, texture M `SPARK`, colour (255, g, g), g = trunc(b*255):

    alpha = 128 - trunc(min(age*0.6, 1) * 128);   if (i & 0x20) == 0: alpha = (alpha * 4) & 255            // wraps: these flicker four times
    w = 0.25, L = 1.8 - b;   if (i & 0x10) == 0: w = L = 0.3;   L *= 0.8
    side = cross(unit(tail), unit(pos - camera));  A = pos + side*w;  B = pos - side*w;  quad A (0,0), A + tail*L (1,0), B + tail*L (1,1), B (0,1)

(tail*L uses the tail vector itself, not its direction.)

## 7. Snow [P]

`SNOW_DENSITY` in `3DDATA/TRACKS/CONFIGS/<TRACK>.CFG`: flakes per player = trunc(density * 600). It is 1 on **ALASBF and ALASBR** only (600 flakes, confirmed live) and 0 elsewhere: the files of ENGCF, ENGCR, PACCF and PACCR
have the tag twice, first 1, then 0, and the last one counts (ENGCF live: 0 flakes).
Flake: +00 position, +10 velocity, +20 floor, +24 age, +28 top alpha. Per tick and player, C = camera position:

    v = (C - previous C) * 45;  v.y *= 0.15                                   // 45 fixed, not 1/T
    newfloor = v.y < 0 ? C.y - 3 + v.y*T*50*32 : C.y
    each flake: age += T; pos += vel*T; if pos.y < floor:
        A = r15()*2pi;  R = r15()*50 + 0.2;  h = (r15() + 0.3)*9
        pos = C + v + (R sin A, h, R cos A);  vel = (x*2.1, -(r15()*8.5 + 7.5), z*2.1) with x, z = -1..1;  age = 0;  floor = newfloor

Draw order of the numbers: A, R, h, x, y, z. Flakes appear ahead of a moving camera because of v. Start state (0x46b140, once at program start): R + 0.5, vel (x*2.5, -(5 + 5r), z*2.5), floor 0, age 0; top alpha r*0.35 + 0.6, never redrawn.
Draw 0x470980: white, alpha trunc(min(age*1.2, top alpha)*255), square of half width **0.12 m** facing the screen, texture M `SNOW_FLAKE`, SRCALPHA/INVSRCALPHA, normal Z test; projection as 3.1.

## 8. Leaves

**Falling boxes.** Each record of `<TRACK>_FALLING_LEAVES` (ENGAF/R 5, ENGBF/R 4, ENGCF/R 15; the five of ENGAF read live) is a box: centre c = record transform * middle of the shape's box; axes X, Y, Z = rotated (max x, 0, 0), (0, max y, 0), (0, 0, max z) of the shape. 128 leaves (0x40 bytes) per box. Start (0x46c480), one draw per component (four, the fourth unused), then velocity (and one unused number before and one after each leaf):
pos = c + Z*(r-0.5) + Y*(2r-0.6) + X*(r-0.5), drawn in the order Z, Y, X (so they lie in memory: +0x20 Z, +0x30 Y, +0x40 X; the box records are 0x80 bytes apart); vel = (+-1 * 2.5*0.9, -(5r+5)*0.25, +-1 * 2.5*0.9). Update 0x46cc10, only while a camera is within 120 m of c: if pos.y < c.y - 11.5 - r: pos = c + Z*(r-0.5) + Y*(2 - 0.3r) + X*(r-0.5), age 0; then age += T, pos += vel*T; box time += T.
Drawn within 120 m, opacity 1 up to 90 m, then (120 - d)/30.

**Thrown up by wheels** (FOLIAGE ground = LEAVES_ENGLAND; 0x5199a0, 0x46d200) **[P]**: only with speed >= 4 and rpm >= 20; velocity given = dir*speed*(-0.8), y += rpm*0.0085. Its length s must exceed 15 (18.75 m/s without wheelspin).

    k = min(s - 14, 8)*0.7;  n = unit(given);  side = cross(n, (0,1,0));  w = k*0.0666666701*1.7
    for the 10 ring entries idx .. idx+9:   if r15() < 0.1: w *= r15()*0.5 + 1.2        // w stays changed for the rest
        vel = n*k + up*(2.8r + 1.9)*w + side*(20r - 10)*w   (one r per component);  pos = wheel position;  age 0
    
One ring of 128 for all cars; idx += 15 per second, back to 0 above 118. So every call overwrites the same ten until idx moves. Update 0x46d040: g = -1.2T; pos += (vel + (0,g,0))*T; vel.y += g; vel -= vel*0.81*T; gone after 4 s.

**Drawing** 0x470fd0 (both): leaf i, k = i & 15, angle a = 2*time + 0.5k. Corners p + (sin, 0, cos)(a + 0, 90, 180, 270 deg)*0.12, y offset +h, +h, -h, -h with h = 0.12*sin(a + 270 deg). One quarter of `LEAFS`: (u0, v0) by the bits (i & 1 set, i & 2 set) = (1,1): (0,0); (1,0): (0.5,0); (0,1): (0,0.5); (0,0): (0.5,0.5).
Colour (205, 205, 205), alpha trunc(box opacity * 255 * min(1.6*age, 1)). SRCALPHA/INVSRCALPHA. In the thrown ring the opacity is 1.

## 9. Boost screen blur 0x51b740

Drawn when the car of the player's view has F > 0 (4.4), the camera mode returned by 0x4d4c70 (director +0xac; 5 for four special car models) is 1, 2 or 3, and the game is **not paused** (session data +0x50, `race-flow.md`: set by the pause menu; live: with it set no wedge is drawn and no copy made, and the old copy stays valid). After the pass the finished 3D picture, **the blur just drawn included, HUD not**, is copied into a 256x256 texture for the next frame (0x45d9f0), so the smear feeds back on itself. No copy is made while nobody boosts, and that marks the old one as invalid: the first boosted frame draws nothing.
The copy is one full-screen quad with **point sampling** (0x44ef00 with last argument 0: min and mag filter 1, mip 0; pictures of five boosted frames agree with it, `fr3-render/tests/render-effects-2d_pictures.rs`), the wedges read it with linear filtering.
32 wedges, table 0x58fcbc (8 floats each) built once at program start (0x45d010, 0x45d110): for j = 0..31, g = j * 0.0322580636 * 0.760854483 + 0.0122718466 (0.0123..0.773 rad, always below pi/4, so all wedges end on the left and right
borders): outer points (x0, y0) = (1 - sin g/32, tan g + cos g/32) and (x1, y1) = (1 + sin g/32, tan g - cos g/32), each coordinate clamped to 0..1; inner points = outer * 0.1 (odd j) or 0.2 (even j). Then entry n = 0..31 is swapped with entry `rand % 32` (ANSI generator 0x58fcc0, seed 1). Resulting order of j, equal to the table of the running game:
6 16 0 11 3 27 25 26 10 22 13 31 28 12 2 8 14 18 21 1 9 4 5 15 23 17 24 30 19 20 29 7.
Per table entry n, s = frac(n/32 + time)*F (time = section 1 phase):  alpha = trunc((1 - y0'^2)*s*255) with y0' = y0; skipped below 32. Drawn 4 times mirrored in x and y about the view centre: position = centre +- p*half size, texture coordinate = the same screen point in the copy,
colour (134, 134, 134) with **MODULATE2X** (so 1.05 times the picture), alpha outer corners a, inner corners a >> 2; SRCALPHA/INVSRCALPHA, linear, clamp. The visible effect is radial smearing of the low-resolution copy, strongest at the left and right borders, pulsing once per second.
First entries as stored in one run (x0 y0 x1 y1): (.99504 .19175 1 .13005), (.98769 .45739 1 .39994), (.99962 .04352 1 0), (.9913 .32001 1 .25998), (.99732 .11725 1 .05498), (.98047 .82474 1 .77595).

Without render-target textures (`[5b370c]` = 0, not the case here) 0x51b8b0 draws coloured speed streaks (section 10) instead.

## 10. Speed streaks 0x51b630 (DRAFTING and RELAY only)

Strength from 0x4f2000, called each tick by the DRAFTING and RELAY modes for the human car: `clamp(speed*0.05, 0, 1) * (slipstream - 0.25)*1.33333337` (MODEL+0xe4, +0xe8); <= 0: off; otherwise limited to 0.1..1. Colour white. Below 0.01 nothing.
42 wedges between the screen border and points at W/8 pixels from the centre: 12 along the top, 9 right, 12 bottom, 9 left. Per wedge: scroll += 1.5/s (mod 1), fade goes 0 > 1 > 0 at 3/s, turning by reflection. Start (0x44d850, once, engine seed, draws a, b per wedge): even wedges fall from fade 0.5 + 0.5a with scroll 0.25b, odd wedges rise from 0.5a with scroll 0.5 + 0.25b. Both run all the time, streaks shown or not. Outer corners colour*fade*strength, inner corners a quarter of it, bottom wedges i = 0..11 also * ((|i-6|)/6)^2.
Texture `SPEED_STREAK`, u = scroll at the border and scroll + 1 at the inner end; v = 1 at the left (or upper) corner and 0 at the right (lower) one on even wedges, the other way round on odd ones. The inner corner is border corner moved toward the centre to exactly W/8 pixels from it; rhw 1 at the border and 0.25 inside (perspective); ONE/ONE. The texture is **point sampled**: the streaks set no filter, and the full-screen pass before them leaves it so. Each wedge is folded: its inner corners are given in the wrong turn, so its two triangles cross. The same holds for the wedges of the blur (section 9).

## 11. What goes on from race to race

Only the program start makes the flakes, the ring of sparks, the ring of thrown leaves, the wedges of the speed streaks and the phase of the blur (0x514f20, 0x436280); loading a race only sets the number of flakes. So a leaf in the air at the end of a race still
falls in the next. The count of the particles left out in split screen (0x89c470) goes on too. Particles, emitters, leaf boxes and skid strips begin anew.
Behind the menus the update (0x514f60) goes on: sparks and leaves of the last race end, streaks and blur phase run, and the stock of sparks fills (55 a second, `lockstep.py`).
When a race is made again (RESTART, RETRY, VIEW REPLAY) the track's own emitters keep timer, last place, list positions and bounding sphere; their particles are gone.

## 12. Not determined
- What a texture `ANIMATED<n>` does to the colour of dirt: the original takes the average of the picture that is shown. No shipped track has one on its ground.
- Sparks from movable objects (section 6): their calls were compared (`collision.md`), but none of the whole races had one.
- Sort order between buckets when ZWRITE effects exist (none do).
- The probes for sections 4 to 10 build their own car and wheel records in memory; `sim-effects_vectors.py race` then compared the calls that the game itself makes (wheels, flames, sparks at walls, the update once per tick).
