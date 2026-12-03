# Measuring AI traffic stability: the race sweep

The race sweep races six AI cars from the grid on every installed track, with no
browser, and counts how often they lose control. Its solo mode races each car
alone instead, which isolates single-car handling from traffic. It measures the browser build's
AI and physics: it runs the same race step as `FordRacing3App.stepRace`. The
per-car AI step, the grid hold and the pairwise car collisions live in
`engine/src/game/raceStep.ts`, and both the app and the sweep call them.

## Running it

```sh
npm --prefix engine ci
npm --prefix engine run race-sweep                                   # all 125 installed tracks
npm --prefix engine run race-sweep -- --tracks ICECR,TMONZA,JUNGC    # only these tracks
npm --prefix engine run race-sweep -- --out artifacts/race-sweep/after.json
npm --prefix engine run race-sweep -- --solo --tracks TMONZA,SUN1R          # all 148 cars, each alone
npm --prefix engine run race-sweep -- --solo --tracks TMONZA --cars MODEL_T,F150
```

`--out` defaults to `artifacts/race-sweep/race-sweep.json` (git-ignored). A
relative `--out` or `--game` is resolved from the directory npm was run in.
`--seconds` changes the race length. `--cars A,B,…` replaces the car list in
either mode. The full sweep takes about 5 minutes on one core; a solo sweep of
all 148 cars takes about 2 minutes per track. Progress goes to stderr, one line per track. A track that fails to
load or race is reported as `ERR` with the message, and the command then exits
non-zero.

## What a run does

Every track gets the same race:

- Lineup: `SHELBY_GR1`, `FORD_GT`, `MODEL_T`, `RS200`, `F150`, `CHAMP_CAR`, in
  grid order, all AI-driven, with the automatic gearbox.
- Mode and difficulty: `RACING`, MEDIUM, and the track's own MEDIUM difficulty
  scales.
- Pack slots: spread evenly from −1 to 1 along the grid.
- Start: the app's grid, intro (1.4 s) and countdown, with the cars held on the
  grid as the app holds them.
- Length: 45 s of racing from GO, at a fixed 60 Hz frame step.
- Catch-up: on. The first car stands in for the player, because `RaceManager`
  needs one, so every gap is measured against it. The race has 99 laps, so it
  never finishes and every car stays AI-driven.

With `--solo`, every car in the list (by default all 148 installed cars, as the
car menu lists them) races that same race alone: a one-car lineup from pole,
pack slot 0, and no catch-up effect, since the only car is its own reference.

## What the report holds

`sweep` is `traffic` or `solo`, and `cars` the car list (the traffic report
also keeps it as `lineup`). `totals` sums every car-track pair. `carTotals` sums
each car over every track: pairs, spin-outs (and those after contact), flip
resets, wrong-way pairs, NaN pairs and distance. `tracks` lists each car on
each track:

| Field | Meaning |
|---|---|
| `distance` | Metres along the racing line from the grid, net of any backwards travel |
| `spinOuts` | Each spin-out's race time and `afterContact` (see below) |
| `wrongWaySeconds` | Time spent facing more than 90° against the racing line while the AI drives forward (not during its reverse manoeuvre) |
| `reversingSeconds` | Time spent in the AI's back-up manoeuvre (`driveDirection` −1) |
| `flipResets` | Upright resets after staying inverted (physics 1 s auto-right or AI 2 s reset) |
| `nan` | Whether position or velocity ever became non-finite |

A **spin-out** starts when the car's heading is more than 60° off its direction
of travel, at more than 5 m/s, while the AI drives forward. It ends when the
heading is back within 30° of the travel direction, or the car slows below
2 m/s. A spin-out counts as **after contact** when the car had a wall or ground
impact (`lastImpactImpulse`) or a car-to-car impulse above 50 within the 1.5 s
before it. A **wrong-way pair** is a car-track pair with more than 2 s of
`wrongWaySeconds`.

The report holds no timestamps or timings, so two runs on the same Node version
write byte-identical files. Different V8 versions round some `Math` functions
differently, so Node 22 and Node 24 give slightly different races.

## Before and after the AI traffic fix (#144)

All runs were on 2026-12-02. "After" is the fix described below, with both
physics 1 s rollover auto-rights (`VehiclePhysics.rolloverResets`) and AI 2 s
resets counted. "Before" is the pre-fix AI and collision code from commit
`6c281fc` (`engine/src/game/aiDriver.ts` and `engine/src/physics/collision.ts`)
measured with the same sweep runner and rollover counter, changing no behaviour.
Node 22 is what CI runs.

```sh
# Before (from a clean checkout): restore 6c281fc's AI and collision code, run the sweep, then restore HEAD
git show 6c281fc:engine/src/game/aiDriver.ts > engine/src/game/aiDriver.ts
git show 6c281fc:engine/src/physics/collision.ts > engine/src/physics/collision.ts
npm --prefix engine run race-sweep -- --out artifacts/race-sweep/before.json
git checkout -- engine/src/game/aiDriver.ts engine/src/physics/collision.ts

# After: at HEAD
npm --prefix engine run race-sweep -- --out artifacts/race-sweep/after.json
```

| All 125 tracks, 750 car-track pairs | Node 24.22.0 before | after | change | Node 22.23.5 before | after | change |
|---|---|---|---|---|---|---|
| Spin-outs | 269 | 60 | **−78%** | 253 | 68 | **−73%** |
| … within 1.5 s of a contact | 222 | 43 | −81% | 208 | 47 | −77% |
| Car-track pairs with a spin-out | 162 | 52 | −68% | 163 | 58 | −64% |
| Tracks with a spin-out | 91 | 37 | −59% | 90 | 42 | −53% |
| Wrong-way pairs (> 2 s) | 112 | 13 | **−88%** | 106 | 12 | **−89%** |
| Wrong-way seconds | 544.6 | 86.9 | −84% | 534.8 | 92.6 | −83% |
| Reversing seconds | 13.2 | 2.7 | −80% | 9.9 | 3.8 | −62% |
| Flip resets | 10 | 0 | −100% | 9 | 0 | −100% |
| Pairs with NaN | 0 | 0 | | 0 | 0 | |
| Distance, all pairs (m) | 731,036 | 788,212 | +7.8% | 732,358 | 787,878 | +7.6% |

On both versions `SHELBY_GR1` has no spin-out on ICECR after the fix. On the
three tracks the issue named (ICECR, TMONZA and JUNGC), the fix cuts:
- spin-outs from 13 to 4 on Node 24 and from 16 to 6 on Node 22;
- wrong-way pairs from 6 to 1 and from 7 to 2.

`engine/tests/raceSweep.test.ts` races those three tracks on every test run.
Nine tracks have more spin-outs on Node 24 than before, eight of them by one or
two (DESDR goes from 5 to 9). No track loses more than 10% of its distance.

### What was wrong

Run alone, the same cars rarely spin. Turning off parts of the race showed where
the extra spins came from. On a 25-track sample at the base commit, the lineup
spun 48 times in traffic. Alone, the same six cars spun 13 times between them.
Without pulling out to pass, they spun 20 times, and without car-to-car
contact, 38 times. Frame-by-frame traces of the remaining spins showed four
mechanisms:

1. **Passing swung the steering.** To pass, the AI moved its target lane
   across the road at an exponential rate of 8/s, i.e. metres in a fraction of a
   second. At racing speed that steering input started a weave that grew until
   the tail let go.
2. **Steering gain was the same at every speed.** At 50 m/s on a narrow road,
   the 1.6-per-radian heading gain asked for far more yaw than in a hairpin, and
   the steering oscillated with growing amplitude.
3. **The AI drove through slides.** It held full throttle at 20–30° of slip
   (heading off the direction of travel), which keeps a sliding rear axle
   sliding, until the car hit a wall.
4. **Car contacts were one hard kick.** One resolve took out the full closing
   speed at the contact point (`1.05 ×`, a 5% bounce). That point sits far from
   the centre of mass, so the kick can yaw the struck car hard. Softening it cut
   spin-outs in the removal runs below.

### What changed

All of this is AI driving or contact response. Single-car physics, tyres and
handling are unchanged.

- `AiDriver` (`engine/src/game/aiDriver.ts`):
  - It moves its lane across the road at no more than 1.5 m/s.
  - It keeps 1 m, not 0.25 m, between its body and the road edge.
  - Above 38 m/s its steering gain falls as 1/speed.
  - It catches slides. From 0.1 rad of slip it lifts off, fully by 0.3 rad. It
    adds 2.5 × slip of counter-steer, i.e. it steers the wheels further toward
    the direction of travel. It reads the slip from the car's velocity, which
    the race step now passes in.
  - Three things turn the slide handling off: travel below 3 m/s along the
    nose, rolling backwards, and pointing up a steep grade (the existing 5.7°
    climbing threshold). Lifting off never takes the throttle below the uphill
    hold pedal. Without those exceptions a heavy classic car crabbing up the
    loose ICECR grid lifted off and stalled (`physics.test.ts`'s hill test, which
    now passes the velocity as the app does).
- `resolveCarCollision` (`engine/src/physics/collision.ts`): a car-to-car
  contact takes out 30% of the closing speed per resolve, down from 105%. The
  penetration correction still separates the cars every frame. A hit becomes a
  shove over a few frames instead of one kick.

Each part was checked on all 125 tracks (Node 24) by removing it. These removal
runs were done before the climbing and hold-pedal exceptions were added, on a
version that scored 46–49 spin-outs and 12–14 wrong-way pairs with every part
in:

| Removed | Spin-outs | Wrong-way pairs |
|---|---|---|
| Lane-change rate cap | 163 | 59 |
| Lift-off | 86 | 35 |
| Counter-steer | 88 | 31 |
| Lift-off and counter-steer | 121 | 43 |
| Contact impulse change\* | 55 | 19 |
| 1 m edge margin\* | 63 | 18 |

These tuning runs used experiment flags that are no longer in the code. Races
are chaotic: two near-identical variants can differ by about ±5 wrong-way pairs
and ±15 spin-outs, so the small rows say less than the large ones. Three ideas
were tried and dropped:
- holding the turn direction when the car faces backwards (no measurable
  difference);
- capping speed while turning round after a spin (no measurable difference);
- braking hard when rolling backwards after a spin (more wrong-way pairs).

\* These two rows still had the first two dropped ideas switched on.

Goldens: the AI race golden (`raceAiCamera.test.ts`) and the synthetic two-car
physics golden (`physics.test.ts`, which includes a car-to-car collision) were
re-recorded for Node 22 and Node 24. The single-car ENGAF golden did not change.

## Single-car spin-outs, before and after (#151)

#144 fixed the traffic mechanisms. The cars that still spun with no contact
spun alone too: `MODEL_T` on 9 of the 10 tracks where it spun in traffic, at the
same race times. This section is about those single-car mechanisms.

All runs were on 2026-12-02 with the solo mode above. "Before" is commit
`5231517`, which only adds the solo mode and changes no behaviour: its default
traffic sweep reproduces the #144 "after" totals exactly (60 / 13 on Node 24,
68 / 12 on Node 22). The solo sample is all 148 cars alone on TMONZA, SANTA2F,
SUN1R, THOCKEN3, TSEBRING, NTOWN2R, ICECR, JUNGA, DESDR, PACBF, TFUKUOKA and
ALASCR: 1,776 races.

```sh
T=TMONZA,SANTA2F,SUN1R,THOCKEN3,TSEBRING,NTOWN2R,ICECR,JUNGA,DESDR,PACBF,TFUKUOKA,ALASCR
npm --prefix engine run race-sweep -- --solo --tracks $T --out artifacts/race-sweep/solo-after.json
npm --prefix engine run race-sweep -- --out artifacts/race-sweep/after.json
```

Node 22.23.5 and Node 24.22.0 give the same solo results, to the byte in every
total, so the solo table has one column per side.

| Solo sample, 1,776 races | Before | After | Change |
|---|---|---|---|
| Spin-outs | 366 | 89 | **−75.7%** |
| … within 1.5 s of a contact | 344 | 81 | −76.5% |
| Races with a spin-out | 280 | 65 | −76.8% |
| Tracks with a spin-out | 11 | 5 | |
| Wrong-way races (> 2 s) | 128 | 41 | −68% |
| Wrong-way seconds | 651.7 | 171.9 | −74% |
| Reversing seconds | 64.9 | 7.0 | −89% |
| Flip resets | 11 | 5 | |
| Races with NaN | 0 | 0 | |
| Distance (m) | 1,826,459 | 1,885,625 | +3.2% |

| Track | Spin-outs | Wrong-way races | Distance |
|---|---|---|---|
| ALASCR | 152 → 0 | 46 → 0 | +19.0% |
| DESDR | 147 → 72 | 58 → 32 | +6.6% |
| JUNGA | 12 → 14 | 8 → 6 | +2.3% |
| SUN1R | 12 → 0 | 0 → 0 | +0.2% |
| PACBF | 10 → 1 | 5 → 1 | +6.5% |
| TMONZA | 8 → 0 | 0 → 0 | +1.0% |
| TFUKUOKA | 7 → 0 | 4 → 0 | +2.2% |
| NTOWN2R | 6 → 0 | 4 → 0 | +2.2% |
| TSEBRING | 5 → 1 | 1 → 1 | +0.7% |
| THOCKEN3 | 4 → 1 | 0 → 1 | 0.0% |
| SANTA2F | 3 → 0 | 2 → 0 | +3.7% |
| ICECR | 0 → 0 | 0 → 0 | 0.0% |

`MODEL_T` goes from 12 spin-outs to 1 and `F1_1948_CLONE` from 13 to 2, all
three on DESDR (see "What is left"). The 6 truck and SUV flip resets on NTOWN2R
are gone; JUNGA now has 5, one each for five cars.

| All 125 tracks, traffic, 750 car-track pairs | Node 24.22.0 before | after | Node 22.23.5 before | after |
|---|---|---|---|---|
| Spin-outs | 60 | 33 (**−45%**) | 68 | 34 (**−50%**) |
| … within 1.5 s of a contact | 43 | 24 | 47 | 24 |
| Wrong-way pairs (> 2 s) | 13 | 12 | 12 | 15 |
| Wrong-way seconds | 86.9 | 56.1 | 92.6 | 63.3 |
| Reversing seconds | 2.7 | 1.1 | 3.8 | 1.1 |
| Flip resets | 0 | 0 | 0 | 0 |
| Pairs with NaN | 0 | 0 | 0 | 0 |
| Distance, all pairs (m) | 788,212 | 791,204 (+0.4%) | 787,878 | 791,336 (+0.4%) |

`SHELBY_GR1` still has no spin-out on ICECR. In traffic, `MODEL_T` goes from 23
to 5 spin-outs (Node 24) and from 25 to 4 (Node 22), and `F150` from 6 and 7 to
0. On Node 22, wrong-way pairs went from 12 to 15 while wrong-way seconds fell by
a third: 11 pairs crossed the 2 s line upwards and 8 downwards, mostly
`FORD_GT` and `RS200` on tracks outside the solo sample. That is inside the
±5 pairs a near-identical variant moves (see #144 above).

### What was wrong

Frame-by-frame traces of the first spins showed three single-car mechanisms.

1. **Every car was driven as if it stopped and cornered alike.** The AI
   planned braking points at 8 m/s² and corner speeds at about 9 m/s² of grip
   for every car (the race step never passed it a car's own figures). Measured
   on a flat road, `MODEL_T` stops at 5.6 m/s² and corners at 8.2 m/s²,
   `F1_1948_CLONE` at 7.0 and 6.3, and the 1940s–60s classics, `BRONCO_66`,
   `F100_1956`, `POWERSTROKE`, `F350` and `F150_2004` stop at 5–7.5 m/s²,
   while a `FORD_GT` stops at 14.4. That list is the issue's list of solo
   spinners. On TMONZA's chicane `MODEL_T` arrived at 21–28 m/s for a 25 m
   corner (about 14 m/s), braked at 100% while turning in, locked its rear
   wheels (slip ratio 1.0) and spun. `F1_1948_CLONE` on SUN1R shed only
   2.4 m/s² at full brake, ran wide with its front tyres saturated and hit the
   wall.
2. **The pedal follows the braking curve late.** The pedal is proportional to
   the speed error and only reaches full brake 6 m/s over the target. A braking
   curve planned at a car's full deceleration therefore puts the car into the
   corner several m/s too fast, and on a downhill grade gravity's share along
   the slope (`g · sin(pitch)`) takes even more off. `MODEL_T` down PACBF's
   descent, pitched about 20° down, could barely slow at all.
3. **#144's lane-change cap also held the lane back from the racing line.**
   #144 capped how fast the AI moves its lane across the road at 1.5 m/s,
   which stopped passing manoeuvres from starting weaves. But the cap applied
   to the whole lane, including following the authored racing-line offset. At
   ALASCR's junction the authored offset swings from +7.6 m to −11.1 m within
   about 35 m. The lane could not follow, so every car drove the centerline,
   which jogs 17–32° per 11 m segment there, at the speed the racing line
   allows (its authored radius is 300–1,500 m). 152 of the 366 spins were on
   that one corner.

### What changed

All of it is AI driving. Single-car physics, tyres and handling are unchanged,
and so is every golden.

- `measureAiCarLimits` (`engine/src/game/aiCarLimits.ts`) measures a car's
  braking (a full-pedal stop, timed from 25 to 12 m/s) and cornering (peak
  lateral acceleration while the steering winds to full lock at 16 m/s) by
  driving it through `VehiclePhysics` on a flat, featureless road. It is
  deterministic, takes about 90 ms per car (320 ms at worst), and is cached per
  car id. The app and the sweep pass it to every `AiDriver`.
- `AiDriver` (`engine/src/game/aiDriver.ts`):
  - It plans braking at 0.6 of the car's measured deceleration and corner
    speeds at 0.85 of its measured grip, never above the old 8 and 9 m/s². A
    typical road car stops at 12–14 m/s², so 0.6 leaves weak cars the same
    headroom 8 m/s² left it. 91 of the 148 cars plan below 8 m/s², and 16 plan
    below 9 m/s² of grip. Cars that stop and corner well, such as
    `SHELBY_GR1`, `FORD_GT` and `CHAMP_CAR`, plan exactly as before.
  - Pointing downhill, it takes `g · sin(pitch)` off its planned deceleration.
  - The 1.5 m/s cap now applies only to how far the lane sits off the authored
    racing line (passing, the pack spread). The authored offset itself is
    followed as drawn.

Tried and dropped:
- A feed-forward brake pedal sized to the deceleration the next corner needs
  (no measurable difference on top of the planning shares).
- Corner radii measured from the line's points where tighter than the
  authored ones. On the centerline this fixed ALASCR, but only because the
  cars were driving the centerline. On the racing line the authored radii are
  right, and the lane fix above is the real cause.
- Scaling grip by the surface under the tyres (off-road grip share times
  friction, `SURFACE_AI_GRIP_MODIFIER` is 1 everywhere). It changed none of
  the DESDR spins.
- An AI anti-lock that eases the brake when a grounded wheel locks. It did not
  help on DESDR, where the locked wheels carry almost no load.
- Capping how fast the lane follows the authored offset at 3–10 m/s. It cut a
  few traffic wrong-way pairs but gave back most of the ALASCR fix.

### What is left

- **DESDR's ramp (72 of the 89 solo spins).** At about (631, 87), where the
  road narrows from 24 m to 8.5 m into a left-hander, the gravel rises about
  0.5 m over 6–8 m. Fast cars meet it with the front bumper ground probes
  (`BUMPER_HEIGHT`), which lift the nose. All four suspensions sit past full
  extension and the body takes ground impacts every frame, so even 0.1 brake
  locks the unloaded front wheels and the car cannot steer: 19° of lock with
  no yaw for 1.5 s. Planning at grip 4 everywhere still only just gets
  `SHELBY_GR1` through, so this is a physics or track-geometry lead, not an AI
  one. `MODEL_T` and `F1_1948_CLONE` are launched there at about 20 m/s. A
  related lead on the same track: `CHAMP_CAR`'s 1→2 upshift is at 31.4 m/s,
  which it never reaches on DESDR's high-drag gravel, so it races in 1st gear
  on the limiter and every lift becomes heavy engine braking on the rear axle.
- **JUNGA (14 spins, 5 flip resets)** and the five cars that now spin once or
  twice where they did not before (`FAIRLANE_66`, `MACH1_AGENT`,
  `EXPEDITION_98`, `SVT_THUNDER`, `RS200`, all on DESDR or JUNGA).
- **Distance.** 23 of the 1,776 races lose more than 10% of their distance.
  Most are DESDR and JUNGA races that now spin at a different moment. Three
  are slow classics on TFUKUOKA (`46_CONVERTIBLE`, `49_COUPE`,
  `49_COUPE_MOVIE`, 12–16%) that brake earlier than before and never spun
  there.

## DESDR's hidden ground layer (#157)

#151 left one lead: 72 of the 89 solo spin-outs were on DESDR, at one place,
where the gravel rises about 0.5 m over 6–8 m into a left-hander. This section
traces it and fixes it. The cause turned out not to be the ramp's slope, the
bumper probes or the positional correction. It was which of two ground surfaces
the wheels stand on.

### What was wrong

DESDR's sector mesh (slot 52) carries two opaque ground surfaces over the
gravel from about (622, 69) to beyond (634, 120): part 3 (texture 5), the
visible one, and part 0 (texture 6), which runs 0.14–0.41 m under it and is
never seen. At (625, 80) the hidden surface is at 4.455 m and the visible one at
4.599 m; at (630, 100), 4.698 and 4.987; at (634, 120), 5.306 and 5.720. Part 0
is the same surface as the road before the gravel, so the visible gravel
starts with a 0.15 m step up.

`TrackSpatial.queryGroundInto` returns the triangle closest to the queried
height. A wheel queried it at its own bottom. At the step, the wheel bottom was
still at road level, nearer the hidden surface than the visible one, so every
wheel stayed on the hidden surface. The body's floor probes (y = 0.08 m at the
sides, y = 0.1 m at each wheel station, and the bumper probes on cars with no
`BUMPER_HEIGHT`, which default to 0.08 m) sit above the body origin. The origin is
at ground level at static ride height, so the probes met the visible surface and
pushed the body up onto it. From then on:

- The body rode on its floor probes, with a probe contact (`resolveStaticContact`
  and a penetration correction) in most frames.
- Every wheel reached down to the hidden surface, past its suspension's
  natural length. Its spring force was negative, so its load was 0.
- With no load, the tyres had no grip. Even 0.1 brake locked the front wheels,
  and the steering produced no yaw.

`MODEL_T`, frame by frame (base commit, solo on DESDR, 45 s race), from the
foot of the ramp:

| Where | Speed | Steer | Yaw rate | Wheel loads (N) | Wheel contact heights (m) | Deepest probe |
|---|---|---|---|---|---|---|
| (624.9, 79.1), before the ramp | 21.4 m/s | −0.5° | −0.17 rad/s | 1974, 1536, 798, 361 | 4.45 (hidden) | side floor probe, 0.001 m, normal (0, 1, 0) |
| (625.6, 82.2), ramp foot | 21.2 | 0.0° | −0.18 | 0, 0, 0, 1876 | 4.43–4.45 | wheel-station probe, 0.006 m, normal (−0.005, 0.997, −0.077) |
| (627.7, 91.2), on the ramp | 20.2 | −1.2° | −0.05 | 0, 0, 0, 0 | 4.69–4.78 | none this frame |
| (631.8, 108.4), braking 0.18 | 19.1 | −12.2° | 0.01 | 0, 0, 0, 0 | 4.63–4.73 | wheel-station probe, 0.001 m, normal (−0.043, 0.999, −0.009) |
| (634.2, 119.3), braking 0.71 | 18.0 | −23.3° | −0.02 | 0, 0, 0, 0 | 5.12–5.38 | side floor probe, 0.001 m, normal (0.026, 0.997, −0.077) |

`MODEL_T` hung all four wheels for 132 of its 257 frames within 45 m of
(631, 87), and a body probe touched the ground in 158 of them. It held 19–24° of
lock for over a second with no yaw, ran into the wall at (634.8, 122), and spun
(speed from 17.7 to 10.1 m/s in three frames, yaw rate −5.8 rad/s). The wheels
hung so far because `MODEL_T`'s `SUSPENSION_MAX_EXTENSION` is 2.5 m, against a
natural length of 0.82 m. `F1_1948_CLONE` hung all four wheels for 133 of 372
frames there, with probe contacts in 172. It has no `BUMPER_HEIGHT`, so its
bumper probes sit at 0.08 m and touched too: these are the bumper contacts #151
saw. `SHELBY_GR1`, with 0.95 m of travel, hung all four for only 9 frames.

The same profile without the hidden surface shows nothing of this. A synthetic
road onto a gravel bed that starts 0.15 m up and rises 0.5 m over 7 m
(`gravelRamp` in `engine/tests/physics.test.ts`), driven at 20 m/s with 0.1
brake and then 0.4 steering: on the single surface, the base commit never hangs
all four wheels, has no probe contact and turns the car. With a hidden surface
0.15–0.2 m under the visible one, the base commit hangs all four wheels for 25
of 90 frames, takes probe contacts, locks the front wheels (slip ratio 0.87)
with the rear wheels unloaded, and the rear lets go: about 1 s into the steering
the car has turned 95° and is still yawing at 3.2 rad/s. So the
defect is in the ground query, not in the track's slope or in the probes.

### What changed

`TrackSpatial.queryGroundBelowInto(x, top, z)` returns the highest ground
triangle at or below `top`: the first surface a ray cast straight down from
`top` meets. Where no triangle lies below `top`, it falls back to the closest one,
as `queryGroundInto` does. `VehiclePhysics.wheelContact` now casts from the
wheel's suspension mount instead of querying at the wheel's bottom, so a wheel
always stands on the top surface under it. The body's probes, the positional
correction and every other ground query are unchanged.

With the fix, `MODEL_T` keeps load on its wheels up the ramp (for example 4428,
4861, 2892 and 3343 N at (624.8, 79.1)), the body touches the ground in 5
frames instead of 158 (cresting the ramp), and it takes the left-hander
with 0.2–0.4 rad/s of yaw and no spin.

Player handling: where one ground triangle covers a wheel's spot, both queries
return it, so nothing changes. The change shows only where ground triangles
overlap under a wheel, and there the car now drives on the top surface, the one
that is drawn. The ENGAF single-car golden, the synthetic two-car golden, the AI
race golden and the hill-start tests did not change on Node 22 or Node 24.

### Before and after

All runs were on 2026-12-03. "Before" is commit `70b30d0`, the base of this
change. Its sweeps reproduce the #151 "after" figures exactly.

```sh
T=TMONZA,SANTA2F,SUN1R,THOCKEN3,TSEBRING,NTOWN2R,ICECR,JUNGA,DESDR,PACBF,TFUKUOKA,ALASCR
npm --prefix engine run race-sweep -- --solo --tracks DESDR --out artifacts/race-sweep/desdr.json
npm --prefix engine run race-sweep -- --solo --tracks $T --out artifacts/race-sweep/solo.json
npm --prefix engine run race-sweep -- --out artifacts/race-sweep/traffic.json
```

| DESDR solo, 148 races | Before | After |
|---|---|---|
| Spin-outs | 72 | 14 (**−81%**) |
| … within 1.5 s of a contact | 72 | 13 |
| Races with a spin-out | 52 | 10 |
| Wrong-way races (> 2 s) | 32 | 7 |
| Wrong-way seconds | 129.3 | 33.6 |
| Distance (m) | 126,915 | 134,876 (+6.3%) |

Node 22.23.5 and Node 24.22.0 give the same DESDR results. `MODEL_T` and
`F1_1948_CLONE` no longer spin there. 13 of the 14 spin-outs left come within
1.5 s of a contact. The four traced (`SHELBY_GR1`, `FALCON_XY_HO`, `F150FX4`,
`RCODE`) spin later in the lap, at (608–628, 135–146), past the gravel.

| Solo sample, 1,776 races | Before | After |
|---|---|---|
| Spin-outs | 89 | 31 (**−65%**) |
| … within 1.5 s of a contact | 81 | 22 |
| Races with a spin-out | 65 | 23 |
| Tracks with a spin-out | 5 | 5 |
| Wrong-way races (> 2 s) | 41 | 16 |
| Wrong-way seconds | 171.9 | 76.2 |
| Reversing seconds | 7.0 | 1.3 |
| Flip resets | 5 | 5 |
| Races with NaN | 0 | 0 |
| Distance (m) | 1,885,625 | 1,893,562 (+0.4%) |

Only DESDR's spin-outs change: JUNGA keeps its 14 spin-outs and 5 flip resets,
and THOCKEN3, TSEBRING and PACBF keep one each. Races change at all on four of
the twelve tracks: DESDR, TFUKUOKA, ICECR and NTOWN2R. Node 22 gives the same
totals, except for 0.1 m of distance in one ICECR race.

| All 125 tracks, traffic, 750 car-track pairs | Node 24.22.0 before | after | Node 22.23.5 before | after |
|---|---|---|---|---|
| Spin-outs | 33 | 34 | 34 | 33 |
| … within 1.5 s of a contact | 24 | 25 | 24 | 23 |
| Wrong-way pairs (> 2 s) | 12 | 13 | 15 | 16 |
| Wrong-way seconds | 56.1 | 58.1 | 63.3 | 63.6 |
| Reversing seconds | 1.1 | 1.1 | 1.1 | 1.1 |
| Flip resets | 0 | 0 | 0 | 0 |
| Pairs with NaN | 0 | 0 | 0 | 0 |
| Distance, all pairs (m) | 791,204 | 791,281 (+0.01%) | 791,336 | 791,449 (+0.01%) |

Races change on 20 of the 125 tracks, the same 20 on both versions, so ground
triangles overlap under the racing line elsewhere too. On both versions the
only spin and wrong-way change is one `FORD_GT` race on ICECR, which spins once
after a contact at 42 s and spends 2.03 s facing the wrong way. On Node 22,
DESDR's spin-outs go from 3 to 1. `SHELBY_GR1` still has no spin-out on ICECR.

Benchmark (`npm --prefix engine run bench`, the four default tracks, the base
and the fix built into two sites and run alternately twice under SwiftShader):
`updateMs` p50 was 4.3 and 4.1 ms before against 3.7 and 4.5 ms after on ENGAF,
5.1/5.2 against 5.1/5.2 on DTOWN1F, 7.8/7.7 against 7.5/7.4 on TMONZA, and
4.7/5.0 against 4.8/4.9 on ICEAF: within run-to-run noise. The wheel query
scans the same triangles as before.

## JUNGA's verge and crests (#163)

After #157, JUNGA was the track with the most single-car trouble in the solo
sample: 14 spin-outs and all 5 flip resets (`ESCORT_RS2000_73`, `SVT_THUNDER`,
`FOCUS_FR200`, `F150` and `2001_ESCAPE`). This section traces both and fixes
them in the AI's speed plan and steering. It also fixes the one flip the AI
changes exposed in traffic: a kerb face that the body's ground probes took as
a wall.

### What was wrong

Both happen on the same stretch: a fast left-hander from u ≈ 0.20 to 0.22
(authored radius 300–700 m) that ends on a crest, then a short straight that
drops off a second crest at u ≈ 0.2575. The heights below are the ground under
the racing line (`TrackSpatial.lineHeights()`, 259 points 14.3 m apart); the
authored line points sit near y = 0 and carry no usable height.

| Racing-line point | u | Ground height (m) | Crest radius (m) | Speed at which a car goes weightless (m/s) |
|---|---|---|---|---|
| 56 | 0.216 | 3.15 | 380 | 70 |
| 57 | 0.220 | 3.99 | 240 | 55 |
| 58 | 0.224 | 3.97 | 165 | 46 |
| 59 | 0.228 | 2.70 | 250 | 56 |
| 65 | 0.251 | −5.99 | 276 | 59 |
| 66 | 0.255 | −6.75 | 137 | 42 |
| 67 | 0.259 | −9.01 | 107 | 37 |

Over a crest of radius R a car keeps 1 − v²/(g·R) of its weight, and goes
weightless at √(g·R) (the simulation's g is 12.75 m/s²). The AI planned its
speed from the corner's horizontal radius alone. It took the first crest at
42–44 m/s, keeping about 16% of its weight, and the second at 42–56 m/s, off
which it flew.

**The flips.** All five happen at one place, (1110.2–1110.7, 409–410.4),
u ≈ 0.233, just past the first crest. Through the left-hander the authored
offset swings from −2.4 m to −6.5 m, and the cars drift outward of the lane they
aim for: `F150` (base commit, Node 24) is at −5.9 m against a lane of −4.0 m at
u = 0.2006 and at −9.8 m against −5.8 m at the crest. Three things let the
drift build up:

- The car's velocity points a few degrees outward of its nose (it crabs
  through the corner; `F150` 1.3–1.7°). Heading pursuit aimed the nose at the
  lookahead point, so the car's actual course ran wide of it, and the
  counter-steer on that slip (`slideCounterSteer`, 2.5 × slip) cancelled part
  of the pursuit steering.
- At 42 m/s the lookahead is 28 m and the steering gain is 1.45, so 4 m of
  lateral error asks for only about 0.2 of lock.
- Over the crest the wheels unload and cannot correct anything.

So the cars reach u ≈ 0.233 at line-lateral −10.2 to −10.5 m. The road's
half-width there is 11.0 m and the lane limit 9 m. The right-hand wheels run
onto a raised verge mound. Its plateau triangles have normal
(−0.091, 0.995, −0.037), tilted 12° against the road's (0.027, 0.990, 0.141),
so a car crossing onto it at 42 m/s meets it at about 8.6 m/s along its
normal; its ridge triangles have normal (−0.317, 0.923, 0.216). `F150`, at
t = 24.50 s, (1110.4, 409.1), 42.7 m/s, −10.36 m: the right wheel-station
ground probe takes an impulse of 10,343 N·s in one frame and the roll rate goes
from 0.07 to 4.03 rad/s. The right wheels then ride the ridge, the car keeps
rolling at 2.4–3.9 rad/s, and 0.25 s later its up vector is at 46° (up.y 0.69).
Across the five cars the probe impulse is 3.8–10.3 kN·s and the roll rate
4–6.7 rad/s.

**The spins.** Every JUNGA spin at u 0.27–0.35 follows a flight off the second
crest. `RS200` (base commit) leaves the ground at u = 0.2578 at 51.4 m/s and
flies for 74 frames (1.23 s). Its velocity is fixed in the air, but heading
pursuit keeps steering the wheels (−1.4° to −9.7°) and the car keeps yawing,
so it lands 11.4° off its direction of travel. The AI then counter-steers and
brakes at 0.5–0.9, the car weaves across the road (line-lateral +2.9 m to
+10.6 m) and spins at 26.9 s, sliding to a stop at 126° of slip.

### What changed

Three changes to AI driving (`engine/src/game/aiDriver.ts`), and one to the
body's ground probes:

- **Crest-aware corner speeds.** `TrackSpatial.lineHeights()` returns the
  ground height under each racing-line point, and the app and the sweep pass it
  to `AiDriver` as `lineHeights`. The driver turns it into a crest curvature
  per point, c = −(h[i−1] − 2·h[i] + h[i+1]) / spacing², kept only where it is
  positive (a crest, not a dip). Over a crest the car's weight, and so its
  grip, falls as g − v²·c, so the corner speed it plans with grip a and radius r
  is v² = a·r / (1 + a·r·c / g) instead of a·r. On a straight this is the
  weightless speed √(g / c); on the flat it is unchanged. Without line heights
  (or with a list of the wrong length) nothing changes.
- **Course pursuit.** The steering command pursues with the direction of
  travel instead of the nose: course error = heading error − slip. The
  counter-steer on slip stays on top of it. Below `slideMinSpeed` (3 m/s) and
  without a velocity, slip is 0 and nothing changes.
- **Edge guard.** While the car moves outward, it steers back toward the
  centre with 0.3 of lock for every metre its lateral offset, projected 0.5 s
  ahead at its outward rate, lies past the lane limit. Three rules keep it to
  the drift it is for:
  - It acts only when the car is outward of the lane it aims for, so a lane
    change out to a passing lane at the limit is left alone.
  - It fades in from 25 m/s to 38 m/s (`steerGainFadeSpeed`). Below that,
    pursuit has the gain to bring the car back. Without the fade, it fired on
    slow cars shoved wide by contacts, and on ICECR, whose authored widths
    leave a lane limit of 0–2 m. It cost 17% of the distance on ICECR, TMONZA
    and JUNGC in traffic.
  - It stands down while another car is within 60 m along the track. Next to
    traffic it turned contacts into second contacts. On SUN1F, a car shoved
    sideways at 10 m/s asked for 1.7 of lock at 36 m/s. Over the full traffic
    sweep it took spin-outs from 34 to 43 and wrong-way pairs from 13 to 24
    (Node 24). On nine of the worst tracks, a cap on its output (0.3–0.4 of
    lock) or on the outward rate (3 m/s) still left 15–22 spin-outs, against 6
    without the guard and 7 with the 60 m rule.

With the fix, `F150` slows from 42 to 38.5 m/s before the first crest (30% of
its weight left on it instead of 16%), peaks at
−9.6 m against a lane of −5.7 m on the crest (u = 0.224) and passes u = 0.233
at −8.6 m, 1.8 m inside where it rolled, with a roll rate under 0.15 rad/s.
`RS200` reaches the second crest at 33.3 m/s instead of 51.4, flies for 33
frames (0.55 s) instead of 74, and lands 0.7° off its direction of travel.

**A kerb face under the body probes** (`engine/src/physics/vehiclePhysics.ts`).
With the AI changes and the guard out of traffic, the full traffic sweep had one
flip: `SHELBY_GR1` on DTOWN1R. At (10.5, −261.9), 2.3 m off the racing line,
the tarmac steps up 0.153 m, from 0.860 m to 1.013 m, through one triangle with
normal (−0.824, 0.566, 0), a 55° face. The car crossed it diagonally at
29.5 m/s with about 14 m/s of velocity across the step. A side floor probe met the
face 0.001 m deep and `resolveStaticContact` took the whole step as an impact
along the face's normal: 13,874 N·s in one frame, after which the car turned at
8.6 rad/s about a horizontal axis and went over. On the base commit the same
car hits the same kerb (5,730 N·s) and spins; that is one of DTOWN1R's three
base spin-outs. The ground set holds every triangle whose normal has an up
component of at least 0.05, so a kerb's face is ground to the probes.

Body probes now rest only on ground no steeper than 45° (normal up component
≥ cos 45°). The wheels are unchanged: they cast down from their suspension
mounts onto the top surface (#157), so they climb the kerb. A synthetic kerb in
`engine/tests/physics.test.ts` (0.15 m over 0.1 m, crossed at 29.5 m/s, 27°
across): on the base commit the face takes a 4,252 N·s impulse; with the fix it
takes none, the car climbs the kerb on its wheels and its roll rate stays under
0.73 rad/s.

Tried and dropped:

- Raising the wheel-station probes to the full-bump height (a physics change).
  It took JUNGA's flips from 5 to 2 but left the spins at 13, and
  `ESCORT_RS2000_73` still flipped.
- A dead band on the counter-steer (no counter-steer below 0.05 rad of slip):
  7 spins and 3 flips.
- Proportional or integral feedback on the lateral error from the lane: worse
  in every variant, up to 23 flips.
- The edge guard without the outward-only rule: ICECR went from 0 to 56 solo
  spin-outs, as cars parked against its walls were yanked across the road.

Player handling: the AI changes do not touch the player's car. The physics
change does, only where a body probe meets ground steeper than 45°: the face of
a kerb or step. There the car no longer takes a near-horizontal impulse from
the face, and climbs it on its wheels. On road no steeper than 45° nothing
changes. `TrackSpatial` gains only the read-only
`lineHeights()`. The ENGAF single-car golden, the synthetic two-car golden, the
AI race golden, the hill-start tests and the DESDR ramp test did not change on
Node 22 or Node 24. The AI race golden reports no velocity or line heights, so
only the edge guard could touch its steering, and it came out identical.

### Before and after

All runs were on 2026-12-03. "Before" is commit `b829bd3`, the base of this
change. Its sweeps reproduce the #157 "after" figures.

```sh
T=TMONZA,SANTA2F,SUN1R,THOCKEN3,TSEBRING,NTOWN2R,ICECR,JUNGA,DESDR,PACBF,TFUKUOKA,ALASCR
npm --prefix engine run race-sweep -- --solo --tracks JUNGA --out artifacts/race-sweep/junga.json
npm --prefix engine run race-sweep -- --solo --tracks $T --out artifacts/race-sweep/solo.json
npm --prefix engine run race-sweep -- --out artifacts/race-sweep/traffic.json
```

| JUNGA solo, 148 races | Before | After |
|---|---|---|
| Spin-outs | 14 | 0 |
| … within 1.5 s of a contact | 8 | 0 |
| Races with a spin-out | 10 | 0 |
| Flip resets | 5 | 0 |
| Wrong-way races (> 2 s) | 6 | 0 |
| Wrong-way seconds | 31.7 | 0 |
| Distance (m) | 223,685 | 225,959 (+1.0%) |

| Solo sample, 1,776 races | Before | After |
|---|---|---|
| Spin-outs | 31 | 1 (**−97%**) |
| … within 1.5 s of a contact | 22 | 1 |
| Races with a spin-out | 23 | 1 |
| Tracks with a spin-out | 5 | 1 |
| Wrong-way races (> 2 s) | 16 | 1 |
| Wrong-way seconds | 76.2 | 5.1 |
| Reversing seconds | 1.3 | 2.2 |
| Flip resets | 5 | 0 |
| Races with NaN | 0 | 0 |
| Distance (m) | 1,893,562 | 1,910,577 (+0.9%) |

Node 22.23.5 gives the same results, except for 0.1 m of distance in one PACBF
race. JUNGA solo is identical on both.

| Track | Spin-outs |
|---|---|
| DESDR | 14 → 1 |
| JUNGA | 14 → 0 |
| THOCKEN3 | 1 → 0 |
| TSEBRING | 1 → 0 |
| PACBF | 1 → 0 |
| the other seven | 0 → 0 |

The one spin left is `F150_STX` on DESDR at 39.8 s, after a contact. DESDR's
other 13 spin-outs are gone too; they were not traced one by one. The reversing seconds are `F1_1948_CLONE` on
NTOWN2R and `F150_STX` on DESDR, 1.1 s each.

| All 125 tracks, traffic, 750 car-track pairs | Node 24.22.0 before | after | Node 22.23.5 before | after |
|---|---|---|---|---|
| Spin-outs | 34 | 28 | 33 | 31 |
| … within 1.5 s of a contact | 25 | 24 | 23 | 26 |
| Wrong-way pairs (> 2 s) | 13 | 15 | 16 | 13 |
| Wrong-way seconds | 58.1 | 63.5 | 63.6 | 70.1 |
| Reversing seconds | 1.1 | 2.2 | 1.1 | 6.6 |
| Flip resets | 0 | 0 | 0 | 0 |
| Pairs with NaN | 0 | 0 | 0 | 0 |
| Distance, all pairs (m) | 791,281 | 794,836 (+0.45%) | 791,449 | 795,026 (+0.45%) |

Every track's races change, since the corner speeds and the steering change
everywhere. On Node 24, JUNGA's traffic spin-outs go from 5 to 0, DTOWN1R's
from 3 to 0 and PACCR keeps 5. The largest gains are NTOWN3R (0 → 4) and ENGBR
(0 → 3). `SHELBY_GR1` has no spin-out on ICECR.

Benchmark (`npm --prefix engine run bench`, the four default tracks, the base
and the fix built into two sites and run alternately twice under SwiftShader):
`updateMs` p50 was 3.8 and 4.3 ms before against 4.2 and 4.0 ms after on ENGAF,
4.9/5.3 against 5.4/5.5 on DTOWN1F, 6.9/7.7 against 7.5/7.4 on TMONZA, and
5.0/5.0 against 5.2/4.9 on ICEAF: within run-to-run noise. The crest
curvatures are computed once per driver; per frame the AI adds one array read
per planned point and a scan of the other cars for the edge guard.

### What is left

- **Running wide at the grip limit.** Through JUNGA's left-hander, the heavy
  trucks and saloons (`LIGHTNING_SVT`, `MUSTANG_2005_V6_CLONE`) still run up to
  4 m outside their lane at 44–45 m/s with their front tyres saturated (4–4.5°
  of slip angle at a flat lateral force). The edge guard catches them before
  the verge, but the plan's grip share (0.85 of the grip measured at 16 m/s on
  a flat road) is optimistic for them at 45 m/s on a climbing, bumpy road.
- **Traffic contacts.** 24–26 of the 28–31 traffic spin-outs follow a contact,
  most on PACCR, NTOWN3R, ENGBR and NTOWN1R. The AI does not yet plan around a
  car it is about to touch beyond braking for it.
- **Verges and slopes under 45°.** The body probes still rest on them. JUNGA's
  verge ridge (normal (−0.317, 0.923, 0.216), 23°) is one: the AI now keeps
  cars off it, but a car pushed onto it at speed still takes the probe impulse
  that rolled the five cars here.
- **DESDR's one spin** (`F150_STX` at 39.8 s, after a contact).
