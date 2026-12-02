# Measuring AI traffic stability: the race sweep

The race sweep races six AI cars from the grid on every installed track, with no
browser, and counts how often they lose control. It measures the browser build's
AI and physics: it runs the same race step as `FordRacing3App.stepRace`. The
per-car AI step, the grid hold and the pairwise car collisions live in
`engine/src/game/raceStep.ts`, and both the app and the sweep call them.

## Running it

```sh
npm --prefix engine ci
npm --prefix engine run race-sweep                                   # all 125 installed tracks
npm --prefix engine run race-sweep -- --tracks ICECR,TMONZA,JUNGC    # only these tracks
npm --prefix engine run race-sweep -- --out artifacts/race-sweep/after.json
```

`--out` defaults to `artifacts/race-sweep/race-sweep.json` (git-ignored). A
relative `--out` or `--game` is resolved from the directory npm was run in.
`--seconds` changes the race length. The full sweep takes about 5 minutes on
one core. Progress goes to stderr, one line per track. A track that fails to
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

## What the report holds

`totals` sums every car-track pair. `tracks` lists each car on each track:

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
