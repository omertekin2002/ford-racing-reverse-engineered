# Numeric oracle: running, freezing, driving and comparing the original simulation

What this is: two scripts that turn the original game into a deterministic function
`(race, start state, control script) -> state of every car on every tick`, live or offline, plus the description of the simulation tick and of the car
structures they read. Use them to generate the expected values for any test of the rebuild.

| tool | use |
|---|---|
| `scripts/reference/navigate.py` | live game: open any screen, start any race / challenge / cup round, unlock everything, freeze between two ticks, step, call any function of the exe, take a **clean** snapshot |
| `scripts/reference/trace.py` | run N ticks with scripted controls in the emulator (`emu`) or the live game (`live`), print TSV or JSON, compare traces (`check`, `diff`) |
| `scripts/reference/native.py` | `trace.py`'s `Sim` without the emulator: the functions of a snapshot run as machine code of this processor in a small 32-bit process (`native.c`). 0.3 ms a tick instead of 16, with the x87 of a real processor. The emulator is only needed for hooks that change registers |
| `scripts/reference/probes/numeric-oracle_selftest.py` | the proof: live and emulator compared tick by tick, bit by bit (section 6) |
| `scripts/reference/probes/numeric-oracle_check.py` | second proof: scripted controls against the exe's own input handlers, real gear keys, replay, random generators (sections 3, 6) |

Related: tick order and frame table `race-flow.md` 5; car model `car-drivetrain.md`; tyres and integrator `car-tyres-suspension.md`; AI `ai-driver.md`.

## 1. The simulation in one page

**Entry point: 0x49a6a0 `game_tick`(EAX = draw, EDX = step)**, called by the main loop 0x49a530. `game_tick(0, 1)` is one complete simulation tick and calls nothing
outside the exe and FR3AddOns.asi, so it runs in the emulator from a snapshot.

| what | where |
|---|---|
| frame-table index of the tick | `[0x592c10]`; table entry i at 0x592c18 + 16 i = {i32 substeps, f32 rate, f32 tick dt, f32 substep dt} |
| tick dt / substep dt | `[0x8e3550]` / `[0x5948c8]`, written from the table at the start of the tick (0x4f92a0); both are multiplied by the time scale when it is < 1 |
| time scale | `[0x8e3544]` f32; ticks per loop pass (0x4f90f0): 0 at scale 0 (paused: tick dt = 0, render-only pass), 1 for 0 < scale < 1, else trunc(scale). Only the first tick of a pass draws |
| game time | `[0x5917c4]` f32 += tick dt |
| physics frozen (intro) | `[0x5948a8]` |
| random numbers | game `[0x592620]`, app `[0x59261c]`: `x = x*0x41C64E6D + 0x3039`; value `(x >> 16) & 0x7fff`. Both are part of the state, but **neither moves a car**: with either generator changed in the start state all six cars stay bit-identical over 600 ticks (`numeric-oracle_check.py rng`). In a race the game generator only picks contact, backfire and ambient sounds, TV cameras and camera shake; before it, opponents and liveries (`race-flow.md` 11). Which camera is active therefore changes the generator, not the cars |
| x87 control word | 53-bit precision, round toward zero: **0x0e7f** as read on the game's thread at the gate in every race (`meta.fpcw` 3711); 0x1e7f in other documents is the same setting, bit 12 has no effect. Emulate with `fpcw=0x1e7f`; anything else diverges |

**Which dt?** With FR3AddOns.asi the index is 13 on a 60 Hz display (dt = 0.016599997878074646, 1 substep) and 1 at 120 Hz and more (0.008299998939037323, 1 substep);
one tick per pass. The harness display is 60 Hz, all traces here use index 13 unless stated. The simulation **is not rate independent**: a rebuild has to step with exactly these values.
On a slow machine the live game drifts to larger indices by itself (it measures the time of a tick), so un-gated live recordings are not reproducible; the gate below pins the index.

Order inside `game_tick(0, 1)` (all addresses are functions; "list n" = the entity update list n of 0x4d20f0):

```
0x4f92a0            recording: write the index / replay: read it (0x4f9330; end of data ends the race); dt, substep from table[index]
[draw = 1: render the 3D world here, i.e. the state before this tick]
if not frozen: for k in 0 .. substeps-1:
    0x4fd070(k) 0x4fd5e0(k) 0x50c910(k)     bodies, contacts + integrator, car models
    list 3 CAR (0x4dfe50)   list 5 DRIVER (0x4e66f0, the AI)
game_time += dt;  list 6 GHOST;  list 7 MISC (session timer, gameplay event queue)
if not frozen: list 9 OBSTACLE;  0x505a00;  list 1 BONUS;  0x506520
0x4f7520 faders;  0x52d1d0 HUD timers (the countdown releases the cars from here);  0x514f60;  if race state != 4: 0x49a820
[draw = 1: 2D: HUD or menu]
list 4 DIRECTOR (cameras);  0x4ddfd0;  list 11 SOUND_EFFECT
```

After the last tick of a pass the main loop runs list 11 once more and the car sounds 0x4948d0 (0x49a5f6 .. 0x49a604). The offline rig leaves that out; no compared field, generators included, ever differed because of it.

Controls written before tick n are read by the car model `0x50c910` in tick n, after that tick's integration: pedals, gear, rpm and steering angle change in tick n, velocity and position from tick n + 1.

## 2. Structures

`model list`: root = u32[0x594af0]; node = u32[root+0x10]; next node = u32[node+0x10]; **model = node + 0x20**. The list is newest first; the grid index is u8[phys].

```
model  (0x160 bytes)   +0x00 -> phys          (navigate.py MODEL table; meaning: car-drivetrain.md section 2)
phys   (0x31c bytes)   +0x00 u8 grid index    +0x0c -> car entity      +0x2c -> body      +0x9c -> contact records, 14 x 0x10c (0..3 = wheels FL FR RL RR)
car entity             +0x04 -> car data
body                   +0x000 matrix rows right, up, forward (4 floats each)   +0x580 position   +0x5d0 velocity   +0x530 angular velocity (rad/s)   (vec4; stage 0 of 5)
contact record         +0x04 suspension (tyre bottom y in the body frame)  +0xfc u8 grounded  +0x100 -> wheel record  +0x106 u8 surface id
wheel record           +0xc4 rpm   +0xd8 slip %
state  0x8ecf88 + grid index * 0x31c     (+0x234 speed, equal to car data +0xd4, +0x294.. database records)
```

Car data fields in a trace: `control` +0x11c (1 AI, 2 AI off, 5 human, 6 human off), `progress` +0x64 (laps, negative on the grid), `speed` +0xd4 (m/s, never negative: length of the velocity without its part along the car's own up axis), `place` +0x1d8 (1 = first), `lap` +0x1da,
`nboost` +0x1d9, `finish` +0x1f4 (-1 before the line, 0 racing, 1 finished, -2 out), `race_time` +0x1e0, `lap_time` +0x1ec, `off_line` +0x100 and `line` +0x104 (their sum = lateral metres from the
centre), `catchup` +0xec, `behaviour` +0x1f8.
Model fields: `thr brk hb` pedals in effect, `clutch`, `steer_in` -1..1, `angle` front wheels (rad), `gear` (-1 R, 0 N), `rpm`, `torque`, `drive` axle torque, `axle` axle rpm, `boost`, `ss` super start, `pow` power multiplier.
`world`: game_time, tick_dt, substep, index, race_state, stage, rng, rng_app, frozen, pre_timer.

Units: metres, m/s, radians, seconds; x right, y up, z forward (left-handed).

## 3. Controls

`controls(car, throttle, brake, handbrake, steer, boost, gear_up, gear_down)` leaves the model exactly as the input handlers (0x496b90 .. 0x4978a0) leave it. Call it before every tick. hold = model +0x12, 1 while the cars are held on the grid.

| control | writes in the model |
|---|---|
| throttle / brake v > 0 (0x496fc0 / 0x497060) | +0x04 bit 0x08 / 0x10; +0x14 / +0x18 = v (key 1.0; no dead zone applied here) |
| released (0x497040 / 0x4970e0) | if the bit is set: bit cleared, ramp +0x20 / +0x24 = 0. The target +0x14 / +0x18 **keeps its last value** (without effect: with the target zeroed instead, the WEAVE race is identical) |
| steer (0x4976c0 / 0x4977c0, released 0x4977a0 / 0x4978a0) | bit 0x02 left / 0x04 right (recorded for replays; no effect on the simulation); +0x44 = -1..1 (+ = right). A key gives +-1 at once |
| handbrake (0x497100 / 0x497110) | bit 0x20, and 0x40 (clutch open) if hold = 0; released, if 0x20 is set and hold = 0: both cleared |
| boost (0x497140 / 0x4971c0 / 0x497180) | **0x400 for one tick only, then 0x800 as long as the key is down**; released: both cleared. The start routine runs on 0x400, so a held key uses one charge; the next needs a new press |
| gear up / down (0x496b90 / 0x496c00) | **only with manual gears** (0x5126d0: profile +0xe0 = 0 and control type not 1, 2; otherwise nothing at all). On the press only: bit 0x80 / 0x100, 0x40 if hold = 0, +0xb4 = 0. Holding the key does nothing more: one gear per press |

A gear request ends in the gearbox (0x50e510), not at the key: it serves and clears 0x80 / 0x100 in the next tick and closes the clutch (0x40) itself when +0xb4 has reached the shift time. Releasing the key (0x496bc0, 0x496c30) clears the two bits
only if the request has not been served yet (and hold = 0), so the length of the press does not change the shift.
Bits 0x40, 0x80, 0x100 are also used by the automatic gearbox and at GO (automatic cars get first gear requested with 0x80 on the GO tick; with manual gears the car stays in neutral until the first gear-up).

Evidence. Offline: the car driven through the handlers and through `controls()` is bit-identical (whole model, car data and body of all cars) over 520 ticks with every control used, automatic and manual (`numeric-oracle_check.py controls`).
Live, real keys: 200 ticks of accelerate, then accelerate + right (`numeric-oracle_navtest.py N OUT keys`), and 520 ticks of accelerate with manual gears, two gear-ups and a gear-down held 6 ticks each (`numeric-oracle_check.py live N DIR keys`): every state field identical.
Order in a pass: read keys, gate, tick, so a key read in a pass acts in that pass's tick. Held controls (throttle, brake, steering, handbrake) start on the **second** pass in which the key is down and end one pass after the release; gears and boost start on the first (`input-controls.md` 1.2).
In the harness a key sent while the gate holds before tick t is seen one pass late (DirectInput): gears act in tick t + 1, throttle in t + 2.

## 4. trace.py

```
PY=~/.local/share/fr3-tools/venv/bin/python;  T=scripts/reference/trace.py
$PY $T live 10 300 --race "JAPBF car=COBRA ai=5 laps=2" --cars all --script "0:t=1,150:s=0.3,170:s=0,200:t=0;b=1" --json --out a.json --snapshot snapA
$PY $T check snapA a.json                                    # replay in the emulator, must print "identical"
$PY $T emu snapA 600 --script "0:t=1" --every 10             # another control script from the same start, offline
$PY $T emu snapA 600 --cars all --handover --json --out ai.json     # the human car driven by the AI: an all-AI race
$PY $T diff a.json rust.json --tol 0.001                     # first divergence and the largest difference per field
```

- Tick 0 of a trace is the start state (before the first scripted tick). With `live` and `navigate.py race --wait go` the start is GO: race state has just become 3.
- Script: `TICK:key=value;key=value`, keys t b h s n u d (throttle, brake, handbrake, steer, boost, gear up, gear down); values hold until changed; u and d are single presses (manual gears only: `manual=True`), n is a held key.
- JSON floats are the shortest decimals that parse back to the same f32. **A rebuild test harness should write the same JSON** (`{"meta":{}, "ticks":[{"tick","world":{},"cars":[{...}]}]}`, cars in grid
  order, human first) and use `diff`; fields missing on either side count as different, so emit the fields you compare in both or filter first.
- Speed: emulator about 25 ticks/s with six cars; live gate about 45 ticks/s without drawing (at 60 Hz pacing).
- In Python: `from trace import Sim; s = Sim('snapA')`, then `s.controls(s.cars()[0], throttle=1)`, `s.tick()`, `s.state(car)`, `s.place(car, laps, lateral, speed)` (teleport: position in laps, metres from the
  centre, m/s, correct gear), `s.e` = the `emu.Emu` (memory, `hook(addr, fn, pop)`, `watch(addr, fn)` to look at registers when an address is reached), `s.call(addr, eax=..)`.
- `Sim` uses its own hooks because `emu.Emu` calls Python on every basic block and memory write (about 12 times slower), and gives the CPU a flat GDT: the C runtime's printf pops segment registers and faults without one.
- A snapshot must be taken **between two ticks** (`navigate.py ... --snapshot`, `Game.snapshot`). `fr3ref.py snapshot` stops the process anywhere, also while the plugin has interpolated
  car matrices in place for drawing (`artifacts/reference/snap_race0` is such a mid-frame snapshot: usable for single functions, not as the start of a trace).
- Not simulated offline: the gameflow manager 0x49a8e0 (menus, results, loading) and input. The end of a race itself (0x49f120: human car to the AI, TV camera, race state 1, stage 0x10) happens **inside** the tick, so it does run offline; after it all cars keep racing with race state 1. Live, the next pass opens the results
  (stage 0x18) and is a skipped pass that leaves 1/30 in `tick_dt`; the next tick overwrites it. Cars, times and generators are the same live and offline (case `finish`).
- In Python: `run(sim, n, None, ...)` writes no controls: needed for a replay; `tail=200` stops 200 ticks after the end of the race.

## 5. navigate.py

### 5.1 The gate
At boot the call at **0x49a5db** (`call 0x4f90f0`, once per main-loop pass, after input and gameflow, before the tick) is redirected to 184 bytes of code in the unused tail of .bss (0x8fdc00..0x8fdfff).
It counts the pass, pins the frame-table index, saves the control word, then waits while the pass budget is 0, serving "call this function" requests on the game's own thread. Interface block at B = 0x8fdc00:
+0x00 budget (-1 = free), +0x04 passes arrived, +0x08 request flag, +0x0c function, +0x10 EAX EDX EBX ECX, +0x20 stack argument count, +0x24 / +0x38 result EAX / EDX, +0x30 control word, +0x34 pinned index (0 = off),
+0x40 stack arguments, +0x200 x87 state after the call (ST0 at +28), +0x300 strings, +0x340 scratch.

```python
from navigate import Game
with Game(10) as g:                       # boots and walks to the main menu with the saved profile (about 20 s, waits for one of the 3 machine-wide slots)
    g.unlock_all()                        # 0x4a0250, the effect of the hidden key sequence
    g.screen('TRACK_SELECT', car='COBRA', mode='RACING'); g.shot('track.png')
    g.race('JAPBF', car='COBRA', mode='RACING', laps=2, ai=5, difficulty=2)      # frozen in race state 6 before the first tick
    g.wait_go()                           # skips the intro, runs the countdown, frozen on the GO tick
    g.scripted()                          # keyboard handlers off, drawing off (ticks 3 times faster); g.scripted(False) restores both
    c = g.cars()[0]
    for i in range(120): g.controls(c, throttle=1.0); g.step()
    print(g.state(c)['speed'], g.world()['game_time'], hex(g.fpcw))
    g.snapshot('/path/snap')              # clean snapshot for trace.py / emu.py
    g.scripted(False); g.run(); g.key('Up:2'); g.shot('race.png'); g.leave_race()
```
Command line: `navigate.py N shell < commands` (`help` lists them), `navigate.py N screen CAR_SELECT out.png`, `navigate.py N race JAPBF --car COBRA --mode DUEL --ai 1 --wait ticks:300 --shot out.png --snapshot DIR`.

### 5.2 Screens
`screen(M)` writes the module id to **0x5917d8** (the exe's own "go there next" variable, tested in 0x49b790) and reports the open module DONE (`[0x591a80]` = 2). Works for every menu module from any other
menu. Modules that need earlier choices get them from `select(car, track, mode, cup, flow, fr_type)` (gameflow +0xc24 car, +0xc2c mode, +0xc30 track, +0xc34 cup id, pending race record +0x48), called with defaults (COBRA, JAPBF, RACING, collection)
the first time. First-visit help boxes are marked as seen (profile +0x90..+0x9c = 1; `help=True` leaves them). OPTIONS_CONTROLS_* need the player chosen on the page before: `screen` walks OPTIONS -> 0x2e -> 0x30 by keys and opens 0x2c from there.
0x2f (steering wheel) and 0x2d (calibration) stop the exe with "JOYSTICK: Input device not found with that GUID" when the player's device is the keyboard; the game only offers them for a pad. They were not opened here with a pad (UNVERIFIED in this rig; `ui-front.md` 7.7, 7.8 describe them).
Checked with `probes/numeric-oracle_navtest.py` (all 25 modules of its list open and draw) and `numeric-oracle_check.py live N DIR pages` (0x2e, 0x30, 0x2c). Dead modules of the exe: 0x0b crashes, 0x37 and 0x3c assert, 4 and 0x0e are unfinished pages nothing links to.
`where()` tells stage, module, module state (3 opening, 4 running), race state, flow.

### 5.3 Races
`race(...)` writes `DATA/ASCII/GAMEPLAY/QRACE_1.DAT` in the instance's private copy and starts gameflow stage 0xe with quick-race counter 1. Format (`DUEL`, `:PLAYER_INDEX PLAYER_TWO` for split screen, control `AI_ACTIVE` or `PLAYER_ACTIVE`):
```
:TRACK JAPBF
:GAMEPLAY RACING
:NUMBER_OF_LAPS 2
:PARTICIPANT
	:PLAYER_INDEX PLAYER_ONE
	:CAR COBRA
	:CONTROL PLAYER_ACTIVE
:PARTICIPANT
	:CAR EX_PERFORMANCE
	:CONTROL AI_ACTIVE
:END
```
Grid index = order in the file (human 0). In RACING the human starts last and the last car of the file starts first (tick 0: `place` = 6 - index). `flow=1` quick race, `2` single player with `fr_type` 1 competition, 2 challenge, 3 collection, `3` split screen (`p2=CAR`).
`file='OLD_1'` runs a shipped race file unchanged. `challenge('OLD_1', difficulty)` and `cup_race(cup, round)` use the career flow with its results and rewards. `difficulty` 1..3 goes to profile +0x88, `manual=True` to +0xe0.
`handover()` gives the human car to the AI (0x4e6270). `replay()` ends the race and plays its recording (stage 0x19, what VIEW REPLAY does). `leave_race()` ends the race and leaves through RACE_END / EXIT.
Tracks, cars and modes: `navigate.py tracks | cars | modes`.

### 5.4 Failure handling
Every wait checks for a dead process, an unhandled exception in `wine.log` and the exe's own ERROR box (assertions; a screenshot is saved as `inst/N/assert.png`) and raises with the state. `with Game(N)` always stops the instance.

## 6. Proof: live game against emulator

A script that writes golden numbers should first check one known value, as `career-profile_vectors.py` does (`truncates`): a stale `__pycache__/emu.*.pyc` once made the emulator round to nearest for half an hour.

`numeric-oracle_selftest.py` starts each race in the live game, takes a snapshot, runs the ticks below with the gate and a control script, runs the same ticks in the emulator and compares **every field of section 2 for every car on every
tick, plus both random generators, bit for bit**. WEAVE = `0:t=1,100:s=0.35,140:s=-0.35,180:s=0,260:t=0;b=1,300:b=0;t=1;s=0.6,330:s=0;h=1,350:h=0;s=-0.5,400:s=0`.

| case | track, player car, mode | AI cars | frame index | ticks | script | result |
|---|---|---|---|---|---|---|
| japbf_racing | JAPBF COBRA RACING | 5 | 13 | 600 | WEAVE | identical |
| japbf_racing_i1 | same | 5 | 1 (0.0083 s) | 600 | WEAVE | identical |
| japbf_i23 | same | 5 | 23 (2 substeps) | 300 | WEAVE | identical |
| japbf_intro | same, from the end of the intro cameras through 3, 2, 1, GO | 5 | 13 | 420 | throttle held | identical |
| pacaf_offroad | PACAF F150 RACING, HARD | 5 | 13 | 900 | WEAVE | identical |
| oval_elimination | OVAL2F FORD_GT ELIMINATION | 5 | 13 | 900 | throttle | identical |
| drafting | OVAL1F FORD_GT DRAFTING | 5 | 13 | 600 | throttle | identical |
| duel | FUKUOKA BOSS_302 DUEL | 1 | 13 | 600 | WEAVE | identical |
| overtake | JAPAR COBRA OVERTAKE | 5 | 13 | 600 | throttle | identical |
| raceline | JAPBF COBRA RACELINE | 5 | 13 | 600 | WEAVE | identical |
| relay | JAPBF COBRA RELAY | 3 | 13 | 600 | throttle | identical |
| boost | JAPBF COBRA RACING_BOOST | 5 | 13 | 600 | throttle, boost key down in ticks 60..119 and from 300 on (the second press falls into the running 7 s burn and is lost: one charge used) | identical |
| manual | JAPBF COBRA RACING, manual gears | 5 | 13 | 600 | throttle, gear up at 150 and 300, brake from 420, gear down at 450 | identical |
| skills | JAPBF COBRA DRIVING_SKILLS | 0 | 13 | 600 | WEAVE | identical |
| seconds_out | JAPBF COBRA SECONDS_OUT | 0 | 13 | 600 | WEAVE | identical |
| timeattack | JAPBF COBRA TIMEATTACK | 0 | 13 | 600 | WEAVE | identical |
| split | JAPBF COBRA + FORD_GT, split screen | 2 | 13 | 400 | throttle (player 1) | identical |
| all_ai | ENGAF FORD_GT, all six cars AI, HARD | 6 | 13 | 1800 | - | identical |
| ice | ICEAF F150 RACING | 5 | 13 | 900 | WEAVE | identical |
| town | DTOWN1F COBRA RACING | 5 | 13 | 900 | WEAVE | identical |
| beach | BEACH1F BOSS_302 RACING | 5 | 13 | 900 | WEAVE | identical |
| bayou | WATAF F150 RACING | 5 | 13 | 900 | WEAVE | identical |
| finish | OVAL1F FORD_GT, one lap, all six cars AI, HARD: over the line, end of the race on tick 1869, 200 ticks of the race behind the results | 6 | 13 | 2069 | - | identical, except stage and `tick_dt` after the end (section 4) |
| replay | recording of JAPBF COBRA RACING with WEAVE, from the load (countdown included; GO on tick 195) | 5 | 13 | 780 | none | identical; and the replay equals the race it recorded, all fields of all cars, 580 ticks from GO |

So: the simulation is a pure function of the memory state and the controls, through the finish and in replays; drawing, sound, timing and the plugin's interpolation do not feed back; Unicorn's x87 agrees with the hardware for everything these races execute.
A replay is the shortest end-to-end test of a rebuild's determinism: same start, recorded frame-table index and inputs, bit-identical race (the generator differs at its start, which moves nothing).
In the `finish` case: each car's `finish` turns 1 and `lap` 2 on the tick it crosses the line, its `race_time` stops there; the race ends on the tick the human car crosses, here the last of six.

## 7. Test vectors: `docs/original/numeric-oracle-traces.json`

The traces above condensed by `numeric-oracle_vectors.py`: one entry per case of section 6 except `replay`: `meta` (race arguments, script, index, difficulty as given, control word) and the ticks 0, 1, 2, 3, 5, 10, 20, 30, then every 60th and the last, with
position, velocity, angular velocity, axes, pedals, gear, rpm, progress, place, wheel rpm, suspension, surface ids (all as in section 2). Tick 0 holds more fields and is the initial condition. Full traces (every tick, 1 to 5 MB each) are recreated with the self test.
Use them in this order: (1) one tick from tick 0 with the given state, (2) the human car alone, (3) the AI cars, (4) the whole race, (5) `finish` for finish order and times. Expected agreement of a faithful port in f32/f64 with truncation: exact; with round-to-nearest arithmetic the first
difference appears in the last digit within a few ticks and grows, so compare the first 30 ticks tightly (1e-3 m) and later ticks by behaviour (speed curve, gear changes, order).

Extract, `japbf_racing` (human car, full throttle from GO):

| tick | x | y | z | speed m/s | gear | rpm |
|---|---|---|---|---|---|---|
| 0 | -1028.592 | -29.828241 | 487.19455 | 0.010331664 | 0 | 1060.6833 |
| 1 | -1028.592 | -29.828314 | 487.19458 | 0.010331611 | 1 | 1002.4369 |
| 2 | -1028.592 | -29.82838 | 487.19464 | 0.011874756 | 1 | 976.27386 |
| 3 | -1028.5918 | -29.828436 | 487.19455 | 0.011182096 | 1 | 993.9436 |
| 5 | -1028.5847 | -29.828362 | 487.19058 | 0.3422456 | 1 | 1140.0675 |
| 10 | -1028.5372 | -29.826887 | 487.16336 | 0.92243034 | 1 | 1519.2869 |
| 20 | -1028.2683 | -29.81568 | 487.00815 | 2.691035 | 1 | 2087.1448 |
| 30 | -1027.7819 | -29.794628 | 486.727 | 3.8015501 | 1 | 2865.2673 |
| 60 | -1025.433 | -29.725002 | 485.36832 | 6.8485913 | 1 | 5199.6313 |
| 120 | -1016.31976 | -29.49233 | 479.9966 | 14.343783 | 1 | 6565.9453 |
| 180 | -1003.3167 | -29.348635 | 468.24585 | 19.737411 | 2 | 6102.806 |
| 240 | -982.5486 | -29.257673 | 458.1669 | 27.033756 | 2 | 6391.105 |
| 300 | -965.3443 | -29.18627 | 449.11157 | 9.890151 | 1 | 3469.4077 |
| 360 | -961.341 | -28.872955 | 439.37262 | 12.968215 | 1 | 6187.194 |
| 420 | -952.89545 | -28.300741 | 425.80005 | 19.070793 | 1 | 6703.0605 |
| 480 | -936.84265 | -27.297995 | 413.2846 | 19.785112 | 2 | 6660.1294 |
| 540 | -928.4551 | -26.159101 | 398.01093 | 15.94569 | 2 | 6389.172 |
| 600 | -923.1423 | -24.985321 | 384.7963 | 12.812131 | 2 | 6401.714 |

Extract, `boost` (human car; charges and burn strength):

| tick | speed | gear | rpm | charges | boost |
|---|---|---|---|---|---|
| 0 | 0.010331664 | 0 | 1060.6833 | 2 | 0.0 |
| 60 | 6.8485913 | 1 | 5199.6313 | 2 | 0.0 |
| 120 | 18.754576 | 1 | 5651.7793 | 1 | 2.0 |
| 300 | 38.739544 | 2 | 6258.2944 | 1 | 2.0 |
| 420 | 43.139225 | 2 | 6425.616 | 1 | 2.0 |
| 480 | 35.46473 | 2 | 6488.7554 | 1 | 2.0 |
| 540 | 32.216362 | 3 | 4924.1094 | 1 | 0.0 |
| 600 | 24.208511 | 3 | 5421.6074 | 1 | 0.0 |

Extract, `manual` (human car; neutral until the first gear-up):

| tick | speed | gear | rpm | x | z |
|---|---|---|---|---|---|
| 0 | 0.010331664 | 0 | 1060.6833 | -1028.592 | 487.19455 |
| 60 | 0.10255427 | 0 | 5672.6675 | -1028.6277 | 487.21872 |
| 120 | 0.22121222 | 0 | 6650.328 | -1028.7543 | 487.29572 |
| 180 | 3.2689419 | 1 | 6810.3237 | -1028.3635 | 487.07285 |
| 300 | 18.213129 | 1 | 6547.755 | -1010.73126 | 476.87515 |
| 360 | 24.712599 | 2 | 6550.834 | -992.8557 | 466.53717 |
| 420 | 31.342972 | 2 | 6636.271 | -968.0092 | 451.8275 |
| 480 | 6.7692194 | 1 | 2068.81 | -957.1892 | 437.25357 |
| 540 | 5.2268105 | 1 | 3145.7156 | -956.2751 | 434.53333 |
| 600 | 12.135865 | 1 | 6047.632 | -954.0455 | 426.4022 |

`finish`, grid order: race time 31.024817, 30.82562, 30.809021, 30.111835, 30.526827, 30.643024; places 6, 5, 4, 1, 2, 3.

RNG at GO in the first such race (JAPBF, QRACE_1) after boot is 361751655 (0x158fe467) in every run with the menu path of `navigate.py`: the generator is seeded with 1 at start-up and only steps when it is used.

## 8. Pitfalls found

- `skip_intro`/`wait_go` stop on the tick on which race state becomes 3. The automatic gearbox gets its first-gear request (bit 0x80) on that tick and shifts on the next; clearing the bit leaves the car in neutral.
- During a race the menus move by game time (one tick per pass). On a loaded machine a race with software rendering makes only 4 to 30 passes per second, so keys sent on a real-time schedule are lost: `Game.passes(n)` waits in passes, `drawing(False)` speeds passes up.
- With the plugin the un-gated live game picks its frame-table index from the measured time of a tick (snap_race0: 0x5917c4 steps of 0.0166 and frames of 4 ticks). Never compare un-gated recordings tick by tick.
- The announcer (0x475c80 play, 0x475d40 stop, 0x475d60 is playing) uses the sound device; `Sim` answers 0. An intro that waits for speech (DRAFTING, RACELINE, DRIVING_SKILLS, SECONDS_OUT) therefore ends earlier offline than live unless it is skipped in both.
- Some probes and documents of this folder were made with fpcw 0x7f (24-bit, nearest). Their formulas hold, their last digits do not: re-check vectors with 0x1e7f.
- `leave_race` ends a race with 0x49f120, without the mode's result callback (the game itself goes there only through event 5, 0x4f0530). What the callbacks clear, for example the functions of the boost buttons, then stays for the next race. Where it matters
  call 0x4f0530 and make one tick first.
- Offline, call `game_tick` with draw = 0: drawing needs Direct3D (the render documents' probes hook it).

- Sine and cosine of tiny angles: a real x87 that rounds toward zero gives the next f32 **below** the angle and 0.99999994 (checked with FSIN and FCOS on the machine), Unicorn gives the angle itself and 1. It shows in `wheel.direction` (wheel +0x60) of
  cars that steer by less than 1e-4 rad; nothing else ever differed because of it in 18 races of 700 ticks (`fr3-sim/tests/sim-core_race.rs`).
- A snapshot at GO of `JAPBF COBRA RACING ai=5 laps=2` from a fresh boot always gives the same race: traces of two different boots were identical over 300 ticks (game_time and the app generator differ); so were the first, second and third such race of one boot, all six cars, although the game generator at GO differed (361751655, 2238898428, 83405645).
  One such clean snapshot is kept at `artifacts/reference/work/numeric-oracle/snapA`; regenerate: `navigate.py 10 race JAPBF --car COBRA --snapshot DIR`.

## 9. The Rust side

`fr3_sim::tick::game_tick` is one call of 0x49a6a0(0, 1); `fr3-sim/tests/sim-tick.rs` makes races from a race file, `fr3_career::race_setup` and the files of the game alone. Nothing of the original goes in but what
goes on from race to race: clock (0x5917c4), game generator, ends of the prop segments (tracks with at most 10 props), and the boost buttons after a race that ended without results (`modes-special.md` 4). All results have the same bits:

| compared | what | extent |
|---|---|---|
| the 23 cases of section 7 (recordings of the **running game**) | every field of every row, generator, clock | 112,000 numbers |
| 63 races of `probes/sim-tick_races.py`: the same 23 and 40 more | per tick: all fields of section 2 of all cars, poses of all props, race state, clock, generator; every 50 or 150 ticks the whole world | 243,000 ticks |
| 13 of the 40 again in the **running game**, with the same controls | cars, props, race state on every tick against the emulator; in 9 of them the port directly, with 8 to 19 whole worlds each | 70,000 ticks, 51,000 of them with the port |

The 40: classes from VINTAGE to HIGH_PERFORMANCE, mixed fields, all three levels, frame-table rows 1, 13, 23 and 26, one and two players, 12 races to the end with their results; scrapes and full-speed hits on
walls, driving against the traffic, ramming, blocking the road, props, falls and put-back cars, boosts. A pilot drives the humans; his controls are in the JSON. 15 of them are tests of the crate, the others are made again by
`sim-tick_races.py record N NAME` and compared with `FR3_RACES=.. cargo test --release -p fr3-sim --test sim-tick by_hand`.

Compared later, by a second hand (names `rN`, `t_TRACK`, `ch_FILE`, `cup_C_R` of the same probe):

| compared | extent |
|---|---|
| 64 races drawn by lot (`r1` .. `r64`: any track, any cars, all modes but the shipped line-ups, 1 or 2 players, automatic and manual gears) in which cars are thrown through the air with a spin, put beside the road, behind or a lap back, the row of the frame table changes in the middle of the race (rows 1 to 31) and races are ended early; the same with 900 ticks on each of the 53 tracks that no other race had used (`t_..`), the cars going through the whole list | every tick, whole worlds every 50 or 150 ticks, and **what is said and played** (0x51d600, 0x51ce20, 0x493f80 with place, velocity and volume) on every tick |
| 11 challenges, 5 cup rounds | the same |
| 15 of them in the running game | every tick; the port directly with whole worlds |

The first two rows showed two errors of the port, both mended: the boost buttons stayed set after RACELINE and RACING_BOOST (`modes-special.md` 4), and cones and tokens over a hole of the road stood at height 0 (`modes-special.md` 7). So every track that the original
can load has been driven on, in all 11 modes together, and cars lay on roof and side and were put back in most of these races.

**Sweep over everything that can be raced** (`probes/race-sweep_races.py`; `table` prints each race with track, car, mode, level and gearbox). The running game loads the races and leaves snapshots, `native.py` drives them. Compared on
every tick: all numbers of section 2 of all cars, poses of all props, race state, clock, generator, everything said and played; the whole world every 50 (`car_`), 150 (`wild_`, drawn by lot) or 600 ticks; the results at the end.

| races | what | varied | ticks | whole worlds | race over |
|---|---|---|---|---|---|
| 148 `car_K` | **every car** as the player's, on **every track** that the original can load (122), 1300 ticks (21.6 s) after GO | all 11 modes; levels 1, 2, 3 (50, 49, 49); automatic 75, manual 73; styles in turn: clean, wild, ramming, props, spinning, backwards; thrown and put beside the road | 220,910 | 6,802 | 2 |
| 61 `cupend_C_R` | **every round of the 14 cups**, with the car that the cup proposes, to its end | level of the cup; 14 with manual gears | 1,048,322 | 2,883 | 47 |
| 81 `chend_FILE_L` | **27 challenges at each of the 3 levels**, to the end | level 2 with manual gears | 923,781 | 1,662 | 67 |
| 6 `fileend_QRACE_n` | the line-ups of the quick races | 2 of each level | 87,824 | 155 | 5 |
| 122 `trackend_T` | **a race of one lap on every track**, RACING (92) and RACING_BOOST (30) | levels in turn; 24 manual | 1,366,076 | 2,442 | 89 |
| 270 `wild_NAME` | 2500 ticks from each loaded race of the four rows above, driven badly, cars of all kinds thrown and put elsewhere | 65 manual | 708,952 | 5,016 | 18 |
| 199 `r101` .. `r300` | drawn by lot, 1600 ticks: changing rows of the frame table, races ended early | 41 with two players, 54 manual | 344,169 | 792 | 41 |
| **887** | 2.37 thousand million numbers; 1,813 times a car was put back, 551 props knocked over | | **4,700,034** | **19,752** | 269 |

`trackend_` stops after 16,000 ticks, cups, challenges and line-ups after 26,000 (7 minutes): the slow cars had not finished by then. Not in the table: DTOWN3F, DTOWN3R (crash while loading), WORK_4 (crash), and FR3TPF, which is no race track.

**What that sweep left out**, compared by a second hand with the same probe. In the races above the player hardly ever won (5 of 142 cup and challenge races), never caught a DRAFTING target, never took all tokens, never revved on the grid, nobody touched the
camera keys, the intro was always cut off, and all options were those of a new profile. All of the 887 races were also run again on the code of 26 December, 11:43 UTC (without images): the same bits.

| races | what | ticks | whole worlds |
|---|---|---|---|
| 179 `mix_S` | drawn by lot, 43 with two players: the intro runs to its end or is ended late; controls during 3, 2, 1, so that super, good and bad starts happen; views, look behind and the other player's view through the key handlers, also behind the results; view, controller type, wheel linearity and catch-up of the profile; the **force of a steering wheel** at every substep; the cars drive on for 10 s after the end | 349,500 | 62,780: every tick for 25 ticks after GO, after each event and after the end |
| 119 `win_chend_..`, `win_cupend_..`, `win_solo_T`, `win_trackend_T` | a helper puts the player into slipstreams, before gates and tokens, past his rivals: all 61 cup rounds and 40 challenge races, 12 record races, 6 track races; 113 are **won**, with the changes of runners in RELAY, stages of DUEL, last cars of ELIMINATION, combos, records and ghosts | 432,049 | 1,623 |
| 62 `fin_..` | the 62 races that the sweep had cut off: the player is put on by a fifth of a lap now and then. 52 end that way, the other 10 as `win_..` | 1,452,593 | 2,517 |
| 169 `wild_fin_..`, `wild_win_..` | 2500 ticks from the same loaded races, driven badly | 434,896 | 3,079 |
| 7 `parts_PACAF_K`, `parts_PACAR_K` | into the objects that consist of several parts (none of the 75 races of the sweep that were looked at had hit one) | 15,365 | 2,051 |

No difference was found in these 536 races (2,684,403 ticks, 72,050 whole worlds). Nine were driven again in the **running game** (`mix_15 24 63 100 129`, `win_chend_HATCH_2_2 BASE_2_3 OPEN_2_3 EURO_1_3`, 24,502 ticks): the port is the same as all nine recordings;
`native.py` is the same as seven. In `OPEN_2_3` the clock decides which cone loses its body (see below), and `mix_24` was loaded one tick later, so GO came one tick earlier.

- The compiler's coverage of the port (`-C instrument-coverage`) named what no race had reached. What is left of `fr3-sim` without a whole race behind it: drawing, pause, network, replay, the demo, and guards against data that the game does not have. Other tests are there for them.
- `mix_245` ends with a crash of the original at 0x4e504e: the key to look behind for the second player behind the results. No player can do that; the results have the keys of the menu (0x49c190).
- The forces of a steering wheel are those that go into 0x479210; the mean over 100 ms behind it needs a clock of Windows, which `native.py` leaves out.

- **Same machine code, three ways.** Six races were made in the emulator and with `native.py`: every number of all cars and props on every tick the same. Eleven more were driven again in the running game with the same controls (`both`): cars and props the same as from
  `native.py` on all 17,290 ticks, and the port the same as that recording.
- **One difference in all of this**, one last-bit error of a throttle in one tick before GO (`r134`): 1 + sin x on the grid (0x4e83d6), where the sine is nearly -1. FSIN leaves 64 bits on the stack, the port had cut it to 53 before the
  addition. Mended with `Real::sin_plus_one`, `cos_plus_one` (also the pulse of an opacity, 0x4f749e). Everywhere else in the simulation a sine is stored or multiplied first, where the 11 bits cannot show but by a chance of 2^-29.
- What the menus keep goes on from race to race and must be set by whoever compares: the gearbox (profile +0xe0) and the letter of player 2's car page (gameflow +0xc0c, 10 after the first split-screen race).
- `r129` crashes the original at 0x4f46d8: RELAY with two players and four opponents, more runners than partners. Only a race file of one's own can ask for it (`deviations.md`).

Seen on the way:
- **Clock.** The game time of the program is part of the state: it decides through rounding which prop loses its body when all 20 are in use (`collision.md` 8.2). The race `props_florida` started at 6.4 s and at 75.7 s
  is the same for 4220 ticks, then a prop falls in another way. The port, given the same clock, does the same.
- **Sine and cosine of tiny angles** (section 8) also show in the matrix of a stored camera; `sim-tick_races.py` gives the emulator the processor's results.
- Speed: 0.65 ms a tick with six cars in release, 0.67 ms as WebAssembly in Node 22 (fastest ticks on a machine with four times more work than processors; medians there 1.6 and 2.1 ms). The same tests pass as wasm32
  (`wasm32-wasip1`; Node needs `--no-turbo-fast-api-calls`, its garbage collector crashes otherwise).

## 10. Not determined

- Network races were not run through the rig (UNVERIFIED).
- Whether Unicorn and a real x87 agree on every path: no longer needed, the races of the sweep (section 9) ran on a real x87.
- The gameflow after the end of a race (results, rewards, next round) is not part of `game_tick` and is not emulated: check it live.
- The controls pages for a pad (0x2f, 0x2d) were not opened with the rig.
- A second human (split screen) can be driven with `controls(cars()[1], ..)` only from Python; scripts drive the first human. Races with both driving: section 9 (`split`, `split_boost`, `rammer_split`).
- Which display rate the rebuild should match is a decision, not a fact: the original takes the largest table rate the monitor's refresh rate allows (13 at 60 Hz, 1 at 120 Hz and more).
