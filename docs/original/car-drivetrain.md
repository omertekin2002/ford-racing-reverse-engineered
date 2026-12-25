# Car drivetrain: pedals, clutch, engine, turbo, gearbox, differential, brakes, wheel spin, launch, boost

Original: `game/fr3.exe`. The code lives in `model\model.c` (0x0050b1f0..0x00513000); `car.c`, `cr_creat.c`, `cr_updt.c`
(0x004dc1e0..0x004e1e00) only create the car, run timers and copy results. Everything below was read from the machine code and
is reproduced by `scripts/reference/probes/car-drivetrain_vectors.py` (emulator, exact numbers, section 14) and
`car-drivetrain_trace.py` (live trace, section 15). Two Python models of the formulas are compared with the original on random states of 6 cars:
`car-drivetrain_check.py` (sections 6 to 10, 13.2, 13.3; agreement 5e-6 relative, every shift decision equal) and `car-drivetrain_check2.py` (sections 4, 13.1, the load and drag of 13.3, 13.4, 13.5;
agreement 5e-6, every gear, bit and state equal). `car-drivetrain_launch.py` runs whole launches, a boost burn and manual gears through the exe's own tick offline. Anything not proven says UNVERIFIED.

Conventions: all variables are 32-bit floats. The live x87 control word is 0x1e7f (`race-flow.md`): intermediates are doubles (53-bit) and every store to a 32-bit float and every FISTP **rounds toward zero**. A port
that computes in f64 and truncates to f32 at each store marked `=` reproduces the last digits; plain f32 with round-to-nearest drifts by about 1e-7 per operation. Program order is given. `clamp(x,lo,hi)`; `[x]` = truncate (0x005336da sets
round-to-zero, then FISTP). `K = 6.2831855` (2*pi), `1/60 = 0.016666668`, `60`, `1/(2*pi) = 0.15915494` are the f32 constants.
Wheel order 0 FL, 1 FR, 2 RL, 3 RR; `ax(i)` = 0 front, 1 rear. Sign function: `sgn(x) = x < 0 ? -1 : 1` (0 gives +1).

## 1. Tick, time steps, call order

`game_tick` 0x0049a6a0 runs, per game tick, `n` physics substeps (n = table 0x592c18[mode*16], 1 at >= 50 fps):
`collide/forces 0x4fd070, 0x4fd5e0, model_step 0x0050c910(EAX = substep index), entity updates 0x4d20f0(3), (5)`.
- `T` = tick dt = 0x8e3550. `S` = substep dt = 0x5948c8; `1/S` = 0x5948d0. For n = 1, S = T.
- The model code reads one "current dt", 0x594a7c (getter 0x00512110, setter 0x00512120 clamps to 0..0.1). It is `T` everywhere except
  in the brake function 0x0050fed0 and the wheel integration 0x00510270, which run with `S`.
- T is chosen by the display rate (`addons-plugin.md`, `race-flow.md`): row 1, T = S = 0.0083 at 120 Hz and more; row 13, T = S = 0.0166 at 60 Hz (the harness). Every formula here takes T/S as inputs and
  **is not rate independent** (per-tick fuel cut, per-tick crank phase, 1-tick delays), so the engine must run once per tick at the original's T, not in smaller substeps.

model_step 0x0050c910, for every car model in list order. If the rigid body is off (`phys+2` byte = 0) only the last two lines run.
"0:" = only on substep index 0, i.e. once per tick.

| order | fn | what |
|---|---|---|
| 1 | - | cache pointers: 0x8f2540 setup, 0x8f2544 control, 0x8f2548 brakes, 0x8f2550 engine, 0x8f2554 gearbox, 0x8f2560/64 front/rear tyre, 0x8f256c = state+0x234 (speed), 0x8f2580 velocity, 0x8f2590 body matrix (row0 right, row1 up, row2 forward) |
| 2 | 0: 0x50cd90 | automatic reset of an overturned car (`collision.md` section 11); no drivetrain formula |
| 3 | 0: 0x5143b0 | copies model+0x04 (input word) to the per-car input record `*(0x595260)+0x10+car*0xb8`, which section 4 reads (the record has a 0.0001 s timer, so in practice every tick; while a replay plays, `*(0x595260)+0xc` = 3, the word and the quantised pedals of a human's car come from the recording instead) |
| 4 | 0: 0x50d530 | pedals, manual gear steps, clutch (section 4) |
| 5 | 0: 0x514260 | recording of the replay, same quantisation as section 4 (`race-flow.md` 9) |
| 6 | 0: 0x50cef0 | super start and boost force (sections 11, 12) |
| 7 | human only: 0x511d30 | tyre grip factors (tyre spec) |
| 8 | - | running mean of +0xe4: +0x158 = (+0x158 * n + ve4)/(n+1), n = +0x15c++ |
| 9 | 0: 0x50db60 | stall/restart (section 5) |
| 10 | 0: 0x50dbb0 | air flow and forced induction (6) |
| 11 | 0: 0x50dd60 | fuel, roughness, effective throttle (7) |
| 12 | 0: 0x50e010 | engine torque (8) |
| 13 | 0: 0x50e1e0 | clutch, engine speed (9) |
| 14 | 0: callback 0x4f0470 | mode hook (gameplay data +0x34c): its setter 0x4f0450 is only ever called with 0, so nothing runs |
| 15 | 0: 0x50e510 | gearbox, automatic shift decision (10) |
| 16 | 0: 0x50e940, 0x50f100, 0x50f320, 0x50f870 | camber thrust, anti-roll, steering, Ackermann (other specs) |
| 17 | 0: 0x50fb40 | differential / drive split (13.1) |
| 18 | 0x50fed0 with dt = S | brakes (13.2) |
| 19 | 0: 0x5101d0 | wheel lateral offsets |
| 20 | 0x510270 with dt = S | wheel spin, axle speed (13.3) |
| 21 | 0: 0x510b50, 0x510c70 | skid state for effects; traction control / ABS (13.4) |
| 22 | 0: 0x511290 | slipstream factor +0xe8 (aero spec) |
| 23 | 0x512ad0 | publish to car and state (section 16) |
| 24 | human, session state [0x8f2060] = 6 (not the race state): 0x498280, 0x512d80, 0x5133e0 | rumble / force feedback |

## 2. The MODEL struct (0x160 bytes; created by 0x0050c800, reset by 0x0050b8d0)

Pointer: car+0xc0. `+0` -> phys (rigid body: +0 s8 car index, +0x10 mass, +0x14 1/mass, +0x2c state, +0x6c centre of mass, +0x9c wheels, stride 0x10c).

| off | name | reset | meaning |
|---|---|---|---|
| 04 | in | 1 | input word: 0x08 accelerate, 0x10 brake, 0x20 handbrake, 0x40 clutch open, 0x80 gear up, 0x100 gear down, 0x400/0x800 mode buttons (boost = 0x400), 0x01 always |
| 0c | swapped | 0 | 1 when pedals were exchanged for reverse this tick |
| 0d,0e,13 | u8,u8,s8 | 0 | quantised throttle, brake, steer |
| 11 | gear | 0 | s8: -1 reverse, 0 neutral, 1.. |
| 12 | hold | 0 | 1 while held on the grid (clutch forced open, free revving) |
| 14, 18 | accT, brkT | 0 | targets of the accelerate / brake control (key = 1.0; analogue value after dead zone) |
| 1c | axis | 0 | combined-axis pedal, + accelerate / - brake |
| 20, 24 | acc, brk | 0 | ramped pedals |
| 28, 2c | accA, brkA | 0 | AI / network pedals (written by 0x4e03c0, 0x514480) |
| 30, 34, 38 | thr, b, hb | 0 | throttle, brake, handbrake in effect |
| 3c | eng | 0 | clutch engagement 0..1 |
| 44 | steer | 0 | steering **input** -1..1 (+ = right), quantised for humans. The front angle in rad is +0xcc (tyre spec) |
| 54 | - | 5.0 | set to 5.0 by the reset; no use found in this subsystem |
| 50 | ss | 0 | super start: 0 none, 1 good, 2 over revs, 3 short revs, 4 super, 5 armed |
| 58, 5c, 60 | tspin, dpres, pres | 0 | turbo speed, last pressure step, pressure |
| 64 | - | 0 | unused fuel output |
| 68, 6c, 70 | fuel, air, eff | 0 | fuel flow, air flow, effective throttle |
| 74 | boost | 0 | 2.0 while boost burns, else 0 (RELAY: -0.5 on a waiting partner) |
| 78 | catchup | 0 | two-player power adjustment (0x511fc0) |
| 7c, 80 | ssPow, ssT | 0 | super start acceleration (m/s^2) and seconds left |
| 84 | rpm1 | 0 | rpm used by the last torque calculation |
| 88 | Te | 0 | engine torque |
| 8c | rpm | 0 | engine rpm |
| 90 | crank | 0 | crank phase |
| 94 | ld | 0 | smoothed engine load -1..1 (sound, exhaust flames) |
| 98 | load | 0 | torque reflected on the engine |
| 9c | Tc | 0 | clutch torque |
| a0 | cs | 0 | gearbox input rpm |
| a4 | tcl | 0 | gearbox side load for the next tick |
| a8 | Td | 0 | torque to the driven axle(s) |
| ac | axrpm | 0 | driven axle rpm |
| b0 | ratio | 0 | current total ratio |
| b4 | tg | CLUTCH_SPEED | seconds since the last gear change |
| b8 | - | 0 | never written: 0 |
| bc..c8 | Tb[4] | 0 | brake force per wheel |
| d0 | roll | 0 | summed rolling resistance of driven wheels |
| d4..e0 | Dr[4] | 0 | drive torque per wheel |
| e4 | ve4 | 0 | speed from the driven axle, m/s, signed |
| fc | run | 1 | engine running |
| fd | bits | 0x0f | 1 countersteer, 2 sliding > 10 deg, 4 traction control acted, 8 ABS acted |
| 150, 154 | - | 1.0 | 154 = `pow`, engine torque multiplier (AI cars, written by 0x4e0cd0 via 0x5122c0(idx 2); 1.0 for humans) |

Wheel record (phys+0x9c + i*0x10c): +0xfc u8 grounded, +0x106 surface id, +0x108 u8 spin state, +0x100 -> spin struct W:
W+0x98 longitudinal tyre reaction force (tyre spec), W+0xc4 wheel rpm, W+0xc8 angle step (rad), W+0xcc angle, W+0xd4 slip angle,
W+0xd8 slip percentage, W+0x154 u8 driven. Driven flags are set by 0x50c420: DRIVE_TYPE 1 -> 0,1; 2 -> 2,3; 3 -> all.

## 3. Database fields used (record offsets after the 20-byte name)

Loader inheritance: `:INHERIT_TYPE` copies every field of an earlier record. Checked against memory for 6 cars.

ENGDATA (0x00520ba0, 0xb0 bytes): +0x1c FUEL_CUTOFF, +0x20 ENGINE_BRAKING, +0x24 TORQUE_MODIFIER, +0x28 ROUGHNESS, +0x2c PEAK (derived),
+0x30 MAX_RPM, +0x34 CAPACITY, +0x38 TICKOVER_RPM, +0x3c TQ[18], +0x84 MAX_TURBO_PRESSURE, +0x88 FLYWHEEL_MASS, +0x8c FLYWHEEL_RADIUS,
+0x90 ACCELERATOR_SPEED, +0x94 u8 NUMBER_OF_TURBOS, +0x95 u8 NUMBER_OF_CYLINDERS (sound), +0x98 ASPIRATION_TYPE (0 NORMAL, 1 TURBO, 2 SUPER_CHARGER),
+0xa0 TURBO_MASS, +0xa4 1/TURBO_MASS (1.0 when the mass is 0), +0xac MAX_DELTA_FUELFLOW. Unused by the drivetrain: LOCATION_TYPE, MAX_AIRFLOW, MAX_FUELFLOW.
- TORQUE_ARRAY: count = [(MAX_RPM + 250) * 0.001] + 1 rows are read; the rpm column is ignored, row k is k*1000 rpm.
- PEAK: best = 0; for r = 0; r < MAX_RPM; r += 500: p = r * TQ[[(r + 5) * 0.001]] * 0.00019040366; if p > best {best = p; PEAK = r}. No interpolation, no TORQUE_MODIFIER.
  Then if |PEAK - MAX_RPM| < 1500: PEAK = MAX_RPM - 1500.

GEARDATA (0x005215d0, 0x34): +0x14 CLUTCH_SPEED, +0x18 CLUTCH_MAX_POWER, +0x1c TORQUE_SHIFT, +0x20 DRIVE_SPLIT, +0x24 TRANSMISSION_TYPE (never read by the model),
+0x28 DIFF_TYPE (0 NONE, 1 LOCKED, 2 TORSON, 3 QUAIFE), +0x2c DRIVE_TYPE (1 FRONT, 2 REAR, 3 ALL), +0x30 ANTI_WHEELSPIN, +0x31 ANTI_WHEELSKID.
Automatic/manual is a **profile** setting (0x8d9a40 + profile*0x1dc, default 1 = automatic), not car data. AI cars (control type 1, 2) are always automatic (0x005126d0 = `isAuto`).

CARSETUP: +0x14 u8 count of GEARING_ARRAY rows, ratios by index: +0x1c reverse (-1), +0x20 final drive (index 0), +0x24.. gear 1... `maxGear = count - 2`.
`G(g) = f32[+0x20 + g*4]` for g != 0, `F = f32[+0x20]`. Total ratio `G(g)*F`. +0x50 BRAKE_DISTRIBUTION (front share). BRAKE_PAD_FRICTION (+0x48/4c) is **not read** by any drivetrain code.

BRAKDATA (0x0051ebd0, 0x34): +0x14 BRAKE_SPEED, +0x1c/20 BRAKE_RADIUS f/r, +0x28/2c BRAKE_MAX_FORCE f/r, +0x30 ADDITIONAL_BRAKING.
Tyre: +0x28 RADIUS `R`, +0x34 MASS `m`, +0x3c 1/R, +0x40 ROLLING_RESISTANCE. Surface table 0x8f9574 + id*0x24: +0x0c rolling drag, +0x14 body drag.

CARDATA is used only for the record links (car+0x208: +0x194 body, +0x198 brakes, +0x19c setup, +0x1a0 sound, +0x1a4 control, +0x1a8 engine, +0x1ac gearbox, +0x1b4/1b8 tyres) and +0x154 class. GAMEDATA/tuning values reach the drivetrain only through `pow` (AI spec)
and `catchup`: 0x511fc0, split screen only (0x49c610 = 3), once per tick from 0x49a820 after the car updates in every race state except 4: gap = |lap fraction difference| * track length, clamped to 0..MAX_RANGE; x = clamp((gap - MIN)/(MAX - MIN), 0, 1);
leader catchup = LEADER_POWER_ADJUSTMENT * x (-0.15), other = LOSER_POWER_ADJUSTMENT * x (0.25), ranges 40 and 100 m (called in the emulator: gap 70 m gives -0.075 and +0.125).

## 4. Pedals 0x0050d530 (once per tick, dt = T)

Controls module (dead zones [lo, hi] at 0x59168c/88 accelerate 0.05/0.8 -> `clamp((v - lo)/((1 - hi) - lo), 0, 1)`, brake 0x591694/90 the same form): press/hold sets bit 0x08 / 0x10 and accT / brkT;
release clears the bit and sets acc / brk = 0 at once. The value for keys is 1.0. Gear up/down (manual only, 0x496b90/0x496c00): sets 0x80/0x100, sets 0x40, `tg = 0`; release clears 0x80/0x100
and 0x40, but only if the gear bit is still set and hold = 0. The gear bit lives for one tick (section 10 clears it), so normally 0x40 stays until section 10 step 1 clears it and holding the key changes one gear only.
Handbrake (0x497100): sets 0x20 **and 0x40**, so eng = 0 while the handbrake is held (but section 9 step 4 still re-engages it in gears 1 and -1 at low speed, and section 10 step 1 clears 0x40
in the tick when tg >= CLUTCH_SPEED; the *held* handler sets it again on the next pass, so it stays open for the pedal step); release (0x497110) clears both. 0x40 is never touched while hold = 1.

1. Gear: if in & 0x80: gear += 1 (isAuto and result 0 -> 1). else if in & 0x100: gear -= 1 (isAuto and result 0 -> -1). gear = clamp(gear, -1, maxGear).
   (With the automatic, neutral exists only before the start; with manual gears 1 -> neutral -> -1 are single steps.)
2. Clutch: if (in & 0x40) or hold: eng = 0. else if thr > 0 or b > 0 or |ve4| > 2.5 (last tick's thr, b): eng = clamp(eng + T / CLUTCH_SPEED, 0, 1). else eng = 0.
3. If in & 0x08: acc = clamp(acc + T * ACCELERATOR_SPEED, 0, accT). thr = clamp(max(axis, accA, acc), 0, 1) (tie order irrelevant).
4. If in & 0x10: brk = clamp(brk + T * BRAKE_SPEED, 0, brkT). b = clamp(max(-axis, brkA, brk), 0, 1).
5. If in & 0x20: hb = clamp(hb + T * BRAKE_SPEED, 0, 1), else hb = 0.
6. Brake lights: car+0x210 = (b > 0 or hb > 0) (before the swap below; the light code 0x4dc890 also requires gear != -1 and not hb-only).
7. Human: 0x400 -> pressed callback (0x497210, boost), 0x800 -> 0x497250, neither -> 0x497230.
8. swapped = 0. If isAuto and (gear == -1 or dot(forward, velocity) < -2.0): exchange thr and b, swapped = 1.
9. Cars that are not AI (control 1, 2): quantise: q = [thr*255 + 0.5], [b*255 + 0.5], [steer*127 + 0.5*sgn(steer)], then thr = q*0.003921569, b likewise, steer = q/127. So a human's
   throttle, brake and steering input move in steps of 1/255, 1/255 and 1/127 of full travel. (While a replay plays, *(0x595260)+0xc = 3, the quantised bytes of the recording are used instead: 0x50db41.)
Steps 3 and 4 skip the final writes of thr and b for control type 3 (network). The AI writes only one of accA / brkA, the other is 0 (0x4e03c0).

## 5. Stall 0x0050db60
If rpm <= 100: rpm = 0, run = 0. If rpm <= 0: rpm = 1000, run = 1. (So the engine can never die: at <= 100 rpm it is set to 1000 on the same tick.)

## 6. Air and induction 0x0050dbb0
air = (CAPACITY * 0.001) * (rpm * 0.016666668).
- NORMAL: pressure stays 0.
- TURBO: if thr > 0.2 and eng > 0.5: d = T * ((thr*thr*MAXP - pres) * 3) else d = -pres (vents at once). dpres = d; pres = clamp(pres + d, 0, MAXP);
  tspin = clamp(tspin + T * (pres * 100000 * 8) * invTurboMass, 0, 100000).
  Dump-valve sound: human, TURBO, state+0x2f0 == 0 and dpres < -(MAXP * 0.7): misc sound 7 or 8 at random (one step of the game generator 0x592620, `(rng >> 16 & 0x7fff) % 2 + 7`; the 5 flame bangs use `% 5 + 1`), timer state+0x2f0 = 1.0 s (0x4dd3e0).
- SUPER_CHARGER: pres = MAXP * (rpm / MAX_RPM).

## 7. Fuel and effective throttle 0x0050dd60
1. a = thr. If rpm <= TICKOVER: a = max(thr, (TICKOVER - rpm) * (1/TICKOVER)) (this is the only idle control).
2. d = clamp((air * 2.2675737e-05 * a - fuel) * 10, -MAX_DELTA_FUELFLOW, +MAX_DELTA_FUELFLOW); fuel += T * d.
3. Rev limiter: if rpm > MAX_RPM * 0.97 and sin(crank) < 0.85: fuel *= FUEL_CUTOFF (per tick).
4. t = air > 0 ? fuel / air * 44100 : 0; eff += T * ((t - eff) * 50).
5. If ROUGHNESS > 0 and gear != -1: crank += rpm * K * (1/60) (per tick, **not** times dt, never wrapped);
   eff -= sin(crank * 0.001) * ROUGHNESS * clamp(1 - rpm/MAX_RPM, 0, 1) * (1 - thr).
6. state+0x2e0 = (rpm > MAX_RPM * 0.75 and ld < 0.25) ? 1 : 0 (exhaust flames, see 16).
7. eff = clamp(eff, 0, 1).

## 8. Engine torque 0x0050e010, curve 0x005118a0
curve(r): x = r*0.001; n = [MAX_RPM*0.001]; i = clamp([x], 0, n-1); y = TQ[i] + (TQ[i+1] - TQ[i]) * clamp(x - i, 0, 1); result y * TORQUE_MODIFIER.
If r > MAX_RPM: result = TQ[n] + (r - MAX_RPM)*0.001 * (-300 - TQ[n]) (**without** the modifier: the torque collapses past MAX_RPM).
1. rpm = clamp(rpm, -20000, 20000). Te = curve(rpm).
2. Profile assist byte (0x8d9965, default 1) set: Te *= 1 + catchup. Te *= pow.
3. TURBO/SUPER_CHARGER: Te *= NUMBER_OF_TURBOS * (pres * 0.1) + 1.
4. If Te > 0: Te *= eff.
5. Engine braking: e = (1 - thr) * ((maxGear - |gear|) * 0.1 + 1.4) * ((rpm - TICKOVER)/TICKOVER) * 60 * ENGINE_BRAKING; e = max(e, 0).
6. Te = Te - load*0.1 - e (load = +0x98 of the previous tick).
7. If |ve4| < 2.5 and Te < 0: Te = 0. rpm1 = rpm.

## 9. Clutch and engine speed 0x0050e1e0
1. slipLoad = cs * 0.01. tgt = eff * MAX_RPM; if gear == 0 or hold: tgt *= 2. tgt = max(tgt, 0).
2. tq = min(Te, CLUTCH_MAX_POWER); tl = min(tcl, CLUTCH_MAX_POWER).
3. w = (gear != 0 and !hold) ? axrpm * ratio : tgt.
4. Launch slip (it **overwrites** eng, also an open clutch: eng 0 from section 4 becomes 0.25 or more on the same tick): if !hold and run and gear is 1 or -1 and w < PEAK and tgt > PEAK: eng = max((PEAK - tgt)/(w - tgt), 0.25). (While the axle is too slow in first or reverse the clutch slips to hold the engine at PEAK.)
5. eng = clamp(eng, 0, 1).
6. hold: d = (tgt - rpm) * 2. Else d = clamp((eng + 1) * ((w - tgt)*eng + tgt - rpm) * 10, -6000, 6000).
7. rpm = clamp(rpm + T * d / (FLYWHEEL_MASS * FLYWHEEL_RADIUS), 0, 20000). (Note mass times radius, not inertia. Te does not enter: rpm chases a target. In practice d sits at the +-6000 limit: COBRA revs move 77.81 rpm per 0.0166 s tick.)
8. Tc = min(eng*4, 1) * tq. load = max((tl - slipLoad)*eng + slipLoad, 0).

## 10. Gearbox 0x0050e510 and automatic 0x00511650
s = sgn(axrpm) * 0.01. tg += T. fm = FLYWHEEL_MASS*FLYWHEEL_RADIUS. `ratio` below is last tick's.
- gear == 0: r = F*F; T1 = 0; c1 = cs + T * (Tc/fm*60); L = |s|.
- else: r = G(gear)*F; T1 = (Tc - s) * ratio; c1 = axrpm * ratio; L = | |roll| + s + 0 |.
c0 = cs + T * (Tc/fm*60); l0 = |cs * s|. e = eng; tcl = |(L - l0)*e + l0|; cs = (c1 - c0)*e + c0. If eng > 0: e = 1.
Td = (T1 + s)*e - s. ratio = (r - F)*e + F, then ratio = ratio / (boost*0.2 + 1). cs = max(cs, 0).
In neutral with the clutch closed (manual gears, after GO) cs has no upper limit: COBRA at full throttle reached 59918 in 89 ticks, and its slipLoad (599) then loads the engine at the first gear change.
So while the clutch is open the ratio reads F; boost (2.0) divides the ratio by 1.4; -0.5 (RELAY partner) multiplies it by 1/0.9.

Shift logic, in order (a human's car in a playing replay, *(0x595260)+0xc = 3, stops here: the recording holds the gear bits):
1. If (eng == 0 or in & 0x40) and tg >= CLUTCH_SPEED: clear 0x40 (not while hold).
2. If in & 0x380: clear 0x180 (the request was consumed by section 4 this tick) and return. If hold: return.
3. d = control type 3 ? 1 : decide(|axrpm| * ratio, gear). Contact c (0x5121a0) on wheels 0,1 for FRONT, 2,3 for REAR and ALL: 2 = both airborne, 1 = a wheel has spin state 2 (wheelspin), 3 = gripping.
4. If d has 0x80: if eng < 1: d = 1; if gear != 0 and c != 3: d = 1. Else if c == 2: d = 1.
5. If !isAuto: return. If tg <= 2*CLUTCH_SPEED and gear != -1: return.
6. If |state speed| (+0x234) < 2.0: gear == -1: if b > 0.1 then d |= 0x80; otherwise if b > 0.1 then d = (d & ~0x180) | 0x100. Then if eng < 1: d = 1.
   (In reverse the pedals are swapped, so `b` is the accelerator: throttle selects first, brake at a standstill selects reverse. From gear 3 it steps 3,2,1,-1.)
7. in |= d. If d != 1: state+0x2e4 = 1 (gear change sound), in |= 0x40, tg = 0.
Timeline of a shift: decision tick; next tick gear changes and eng = 0; eng stays 0 until tg >= CLUTCH_SPEED; then rises over another CLUTCH_SPEED s.

decide(r, gear) 0x00511650: gear 0 -> 0x80. P(q) = curve(q) * q * 0.00019040366. now = P(r). lower = higher = -10000, rl = 3.4e38.
If eng > 0.99 or hb > 0: gear >= 2: rl = r / G(gear) * G(gear-1), lower = P(rl); gear >= 1 and gear < maxGear: higher = P(r / G(gear) * G(gear+1)).
If forward.y > 0: k = asin(clamp(forward.y, -1, 1)); lower *= 1 + 0.2*k; higher *= 1 - 0.2*k. (forward.y is the original's y; > 0 delays upshifts.)
- lower > now: if rl < PEAK and gear >= 2 -> 0x100, else 1.
- else if (higher > now or r > MAX_RPM * 0.95) and 1 <= gear < maxGear -> 0x80. else 1.

## 11. Grid, countdown, super start
- Countdown start 0x4ecab0 (race state 6): every car: hold = 1, in |= 0x20, hb = 1.0. Gear is 0. The engine revs freely towards 2 * MAX_RPM * eff; the ceiling is the rev limiter of section 7 step 3, so it depends on FUEL_CUTOFF:
  COBRA settles between about 6650 and 6900 rpm at full throttle, the EV (FUEL_CUTOFF 0.99) climbs to about 19000. During the intro cameras before the countdown the physics is frozen, the cars idle near 1000 rpm.
- Go 0x4ecb60: hold = 0, handbrake and clutch bits cleared, if isAuto and gear == 0: in |= 0x80 (first gear on the next tick); race state = 3. A manual driver must select first himself; the clutch closes in neutral meanwhile, and the launch is judged only when he does (ss stays 5).
- 0x50cef0: in state 6 a human car (control 5, or 3 network) gets ss = 5. In state 3 with ss == 5 and gear > 0 (first such tick: with the automatic the tick after GO), e = (rpm - PEAK)/PEAK with the rpm of the end of the previous tick:
  |e| <= 0.075 -> 4; |e| <= 0.15 -> 1; e >= -0.15 (i.e. > 0.15) -> 2; else 3. Message by 0x52d970(player, id):
  4 = 0x32f TXT_INRACE_SUPER_START "SUPER START!!!", 1 = 0x330 TXT_INRACE_GOOD_START "GOOD START!", 2 = 0x331 TXT_INRACE_OVER_REVS "OVER REVS...", 3 = 0x332 TXT_INRACE_SHORT_REVS "SHORT REVS...".
- 0x512ce0 sets (ssPow, ssT): type 4 = (8.0, 5.0 s), 1 = (4.0, 4.0 s), 2 and 3 = (0, 0).
- Every tick in state 3 with ss 1..4: ssT -= T. If ssT < 0: ss = 0, ssPow = 0, all W+0xb4 = 0. Else car+0x220 = ssT / 5 (exhaust flame size; 0x4e05c0 then subtracts S in the same tick) and a force
  `ssPow * mass * thr` along the body forward axis at the centre of mass. The judging tick already counts: type 4 pushes 301 ticks at T = 0.0166 (602 at 0.0083), type 1 240 (481); types 2 and 3 end on the judging tick (ssT = 0 - T < 0).
  thr is the value after the pedal exchange, so braking into reverse during the 4 or 5 s still pushes the car **forwards**. The force does not depend on gear, clutch or wheel contact.
- AI: 0x527010 at race creation, walking session list 0x13 **from its end** (0x8de154; cars are added at the head, so at creation this is pole position backwards), skipping humans: the first `a` get type 4, the next `g` type 1, the rest 0 (hard race with 5 AI in memory: places 1, 2, 3 = 4, places 4, 5 = 1; easy boost race: places 1, 2 = 1).
  The AI timers start at GO like the human's, without a judgement or message.
  Modes 1, 2, 3, 7, 8: easy (a 0, g 2), medium (1, 2), hard (3, 2). Mode 5: easy (0, 5), medium and hard (5, 0). Other modes none.
- Camera distance pulse: car camera +0x10c (field) = 70 + 30*p for ss 1 and 70 + 50*p for ss 4; t = seconds since start; p = clamp(4t, 0, 1) for t < 0.25, then 1 - clamp((t - 0.25)*q, 0, 1) with q = 0.26666668 (ss 1), 0.21052632 (ss 4); otherwise 70.

## 12. Boost
While boost (+0x74) is non-zero, each tick: force `2.5 * boost * mass * thr` along body forward at the centre of mass (5 m/s^2 at full throttle for boost = 2, negative for -0.5), and the ratio change of section 10, and the
rear differential limit of 13.1. Nothing else in the drivetrain (no torque change; the lower ratio even cuts the wheel torque by 1.4, and the ratio returns to normal at the end, which usually triggers a down-shift). Mode RACING_BOOST (0x4f4050): needs charges (car+0x1d9) > 0, timer car+0x1e4 == 0, state 3: charge -1, timer 7.0 s;
the timer falls by S per car update (0x4f40f0) and boost = 2.0 until it is 0. Timing (offline run, both tick lengths): the press on tick n takes the charge in section 4 step 7; the car update of tick n sets boost = 2 and the timer to 7 - S; force and
  ratio act on ticks n+1 .. n+422 (T = 0.0166) or n+844 (0.0083) = ceil(7/S) ticks; COBRA (3089.5 kg) gets 15447.49 N. AI cars: 0x4dd650 / 0x4dd6b0, the same numbers. Charges, refill and RACELINE energy: modes specs. RELAY sets -0.5 on the waiting partner (0x4f4773 -> 0x4f4a20); OVERTAKE writes -0.5 too (0x4f2e35), but the placement clears it.
Boost flame: car+0x220 += 4*S towards 1 while speed >= 15 m/s and the timer runs, else falls by S (0x4e05c0).

## 13. Axles and wheels
### 13.1 Split 0x0050fb40
h = ALL ? 0.25 : 0.5; f = {0,0,0,0}; sT = sgn(Td).
Front driven (1, 3): LOCKED 1,1; TORSON: x = clamp((W0.rpm - W1.rpm)*0.005, -1, 1), k = 0.1*sT*x, f0 = 1 - k, f1 = 1 + k; QUAIFE: k = TORQUE_SHIFT*steer (the input -1..1, not an angle; no clamp), f0 = 1 + k, f1 = 1 - k.
Rear driven (2, 3): the same with W2, W3; the clamp is -0.1..0.1 while boost > 0; QUAIFE on a rear axle is an error (torque 0). No car has it: of the 148 cars 82 are TORSON REAR, 48 TORSON ALL, 8 TORSON FRONT and 10 QUAIFE FRONT, all without ANTI_WHEELSPIN and ANTI_WHEELSKID.
Dr[i] = h * Td * f[i]. ALL only: fronts *= 2*DRIVE_SPLIT; rears *= 1 - (2*DRIVE_SPLIT - 1). Front share = DRIVE_SPLIT.

### 13.2 Brakes 0x0050fed0 (dt = S), for i = 0..3, a = ax(i)
bal = a ? 1 - BRAKE_DISTRIBUTION : BRAKE_DISTRIBUTION. v = BRAKE_RADIUS[a] * K * (rpm_i * (1/60)).
Lim = | v*m*(1/S) + Dr[i]/R + W+0x98 |  (force that would stop the wheel this step). B = clamp(BRAKE_MAX_FORCE[a] * bal * 2 * sgn(v), -Lim, Lim).
Tb = (i < 2 or hb <= 0) ? B*b : hb * sgn(v) * 0.5 * Lim. If hb == 0: Tb *= i==0: 1 - 0.85*steer; i==1: 1 + 0.85*steer; rears 1 (steer = input -1..1, + = right: full right leaves FL 0.15 and gives FR 1.85 of its brake force).
If the wheel is grounded: body force -ADDITIONAL_BRAKING*b along the velocity direction at the centre of mass (up to four times).
Thus the foot brake is a force at the tread; BRAKE_RADIUS only sets the sign and the stopping limit. The handbrake replaces the rear foot brake.

### 13.3 Wheel spin 0x00510270 (dt = S), for i = 0..3
Body drag first: if any wheel's surface +0x14 > 0 (grounded or not): force -0.5*(c0+c1+c2+c3) * |v_k|*v_k for each world component k separately (not |v|*v), at the centre of mass; c = surface +0x0c.
(The code blends c between the two wheels of an axle with factor 0x594a9c, which is 0.0: no blending.)
F = Dr[i]/R. Grounded: F += W+0x98; w = rpm/60; q = |w^3|; rr = max(surface.c*0.1*q + ROLLING*q, 5) * sgn(rpm), limited to +-100000;
stop = |-(R*K*w)*(1/S)*m - F|; rr = clamp(rr, -stop, stop) (**not** applied to the wheel, only summed into roll).
Airborne: driven: rpm = axrpm (last value); not driven: rpm -= S*rpm.
acc = (F - Tb[i]) / (|ratio*FLYWHEEL_MASS*FLYWHEEL_RADIUS| + m). W+0xc8 = S*rpm/60*K, W+0xcc += it. rpm += S*acc*60/(R*K).
Driven: roll += rr; rpm = clamp(rpm, -+|MAX_RPM/ratio|). Others: +-5000. (The flywheel term is added for every wheel, driven or not. `rr` keeps the previous wheel's value when airborne.)
After the loop: axrpm = 0 if gear == 0 or DIFF_TYPE is 0; FRONT: mean of 0,1; REAR: mean of 2,3; ALL: max(front mean, rear mean). ve4 = R_driven*K*axrpm/60 (front tyre for FRONT, else rear).
Engine load for sound, per grounded wheel, inside the loop (so up to four times per call, before rpm changes): ld += (A + B + C - ld)*0.9994, clamped -1..1; A = 0.7*max(thr, b) (times eng^3 unless neutral), B = eng^3 * forward.y (0 in neutral), C = max(0, rpm/MAX_RPM * (rpm - rpm1)/(S*6000)).

### 13.4 Traction control and ABS 0x00510c70 (once per tick, after 13.3)
thr% : t = clamp((1 - |ve4|*0.01)*45, 4, 45); ABS slip 45. tc = ANTI_WHEELSPIN (off for control type 1), abs = ANTI_WHEELSKID. vw = dot(W forward (+0x20), velocity + cross(r, omega)) with r = contact record +0x50 and omega = body+0x530 (this order: the original's angular velocity has the left-handed sign), w = R*K*rpm/60. Slip s = W+0xd8 (percent). State byte +0x108 = 0, then
- w > 0, vw > 0, w > vw: if s > t and driven: state 2; tc: rpm = min(rpm, (1 + t/100)*vw*60/(2 pi)/R), bit 4.
- w > 0, vw > 1, vw > w: if s > 45: state 3; abs and (front or hb <= 0): rpm = max(rpm, (1 - 0.45)*vw*...), bit 8.
- w > 0, vw < 0: if s > t: state 2; tc and driven: rpm = min(rpm, (vw - t/100*vw)*...), bit 4.
- w < 0, vw < -5, w > vw: if s > 45: state 3; abs as above: rpm = min(rpm, (vw - 0.45*vw)*...), bit 8.
- w < 0, vw < 0, w < vw: if s > t: state 3; tc: rpm = max(rpm, (t/100*vw + vw)*...), bit 4.
No shipped car uses a gearbox with either flag set (only the types ROAD_RWD_SAFE and ROAD_FWD_SAFE have them, no car names them). There is no other driver aid in this subsystem.

### 13.5 Placing a car at speed 0x0050c270 (respawn, handover)
v = dot(velocity, forward). Every wheel rpm = (1/R)*0.15915494*v*60; ax = that value for the driven tyre.
- ax < 0: rpm = |ax|*F*F, gear = -1.
- else rpm = 0; i = count - 1; while i > 2: rpm = F*G(i-1)*ax; if rpm > PEAK stop; i -= 1. gear = i - 1.
  (It takes the highest gear whose rpm is above PEAK; when none is, first gear with the rpm that second gear would give.)
- ratio = G(gear)*F, cs = rpm, axrpm = ax. eng stays 0 after the reset, tg = CLUTCH_SPEED.
Without a speed (grid) 0x0050b8d0 leaves gear 0, rpm 0 (which section 5 turns into 1000 on the first tick).

## 14. Test vectors (emulator, fpcw 0x1e7f = the live setting; grid cars of snapshot snap_race0; `car-drivetrain_vectors.py` prints more)

Records: A = VISOS (engine VISOS TURBO, ROAD_AWD, brakes SPORT), B = TICKFORD_TS50 (SUPER_CHARGER, SPORT_RWD), C = SHELBY_GT500 (NORMAL, ROAD_RWD), E = CAPRI_RS2600_EV (EV, TRACK_AWD).

PEAK: EV 7500, VISOS 5500, TICKFORD_TS50 5500, SHELBY_GT500 5500, EX_2 4500, COBRA 5500.

curve(rpm):
| engine | 0 | 499 | 1500 | 3333 | 5501 | 6750 | 7000 | 7100 | 8000 | 10400 |
|---|---|---|---|---|---|---|---|---|---|---|
| EV | 1596.0297 | 1651.4427 | 1753.6531 | 2054.6714 | 1801.0245 | 1689.2478 | 1666.1296 | 1635.2288 | 1357.1201 | 180.05997 |
| VISOS | 545.07196 | 589.80731 | 690.30493 | 896.49274 | 864.17572 | 548.65796 | 451.83597 | 94.739983 | -300 | -1352.64 |
| TICKFORD_TS50 | 579.7934 | 664.88666 | 784.42639 | 1034.4879 | 1176.3326 | 872.53235 | 822.32147 | 184.82999 | -300 | -1592.88 |
| SHELBY_GT500 | 1003.2 | 1085.5349 | 1270.4999 | 1729.9066 | 1860.0875 | 1074.2999 | 897.59991 | 104.63998 | -300 | -1379.04 |
| EX_2 | 753.91992 | 911.8584 | 1078.6449 | 1142.3483 | 1025.4712 | -155.12502 | -300 | -357.95001 | -879.5 | -2270.3 |
| COBRA | 832.36987 | 907.185 | 1026.2449 | 1325.1949 | 1542.9502 | 1155.4949 | 1075.3599 | 175.91998 | -300 | -1569.12 |

Engine step, T = 0.0083, ve4 = 20, catchup 0, pow 1 (inputs -> outputs):
| car | thr eng gear | rpm | eff | load | fuel | tspin | pres | crank | -> air | fuel | eff | tspin | pres | crank | Te |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| A | 1 1 2 | 4000 | 0.5 | 200 | 1e-05 | 20000 | 1 | 0 | 0.13333334 | 9.4209445e-06 | 1 | 21377.6 | 1.0373499 | 0 | 1079.8165 |
| A | 0 1 3 | 5000 | 0 | 50 | 0 | 0 | 0 | 0 | 0.16666667 | 0 | 0 | 0 | 0 | 0 | -1228.9999 |
| A | 0.6 1 1 | 6900 | 0.9 | 200 | 2e-05 | 90000 | 2 | 1.2 | 0.23000002 | 1.8599727e-05 | 1 | 92619.625 | 1.97261 | 1.2 | -143.01654 |
| A | 0 0 0 | 700 | 0.2 | 0 | 1e-06 | 0 | 0.3 | 0 | 0.023333335 | 9.3017456e-07 | 0.84658223 | 0 | 0 | 0 | 514.5755 |
| B | 1 1 2 | 4000 | 0.5 | 200 | 1e-05 | 20000 | 1 | 0 | 0.40000004 | 9.9228337e-06 | 0.74650675 | 20000 | 1.6571426 | 418.87903 | 959.409 |
| B | 0 1 3 | 5000 | 0 | 50 | 0 | 0 | 0 | 0 | 0.5 | 0 | 0 | 0 | 2.0714283 | 523.59882 | -916.99988 |
| B | 0.6 1 1 | 6900 | 0.9 | 200 | 2e-05 | 90000 | 2 | 1.2 | 0.69000006 | 1.9119183e-05 | 1 | 90000 | 2.8585711 | 723.76636 | 447.61349 |
| B | 0 0 0 | 700 | 0.2 | 0 | 1e-06 | 0 | 0.3 | 0 | 0.07 | 9.7189411e-07 | 0.36912423 | 0 | 0.28999996 | 73.303833 | 265.5621 |
| C | 1 1 2 | 4000 | 0.5 | 200 | 1e-05 | 20000 | 1 | 0 | 0.53333336 | 1.0173779e-05 | 0.64161634 | 20000 | 1 | 418.87903 | 1209.5933 |
| C | 0 1 3 | 5000 | 0 | 50 | 0 | 0 | 0 | 0 | 0.66666669 | 0 | 0 | 0 | 0 | 523.59882 | -409.99994 |
| C | 0.6 1 1 | 6900 | 0.9 | 200 | 2e-05 | 90000 | 2 | 1.2 | 0.92000008 | 1.9378911e-05 | 0.91192764 | 90000 | 2 | 723.76636 | 563.12115 |
| C | 0 0 0 | 700 | 0.2 | 0 | 1e-06 | 0 | 0.3 | 0 | 0.093333341 | 1.0311799e-06 | 0.31788313 | 0 | 0.30000001 | 73.303833 | 355.61584 |

Clutch step 0x50e1e0, T = 0.0083:
| car | eng gear | eff | Te | rpm | cs | tcl | axrpm | ratio | -> eng | rpm | Tc | load |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| A | 1 1 | 1 | 500 | 4000 | 3000 | 400 | 600 | 9 | 0.9375 | 4038.906 | 500 | 376.87497 |
| A | 0.05 1 | 1 | 500 | 5200 | 3000 | 400 | 100 | 9 | 0.25 | 5222.2896 | 500 | 122.49999 |
| A | 0.5 3 | 0.3 | 300 | 6000 | 3000 | 900 | 900 | 5 | 0.5 | 5961.0938 | 300 | 464.99997 |
| A | 1 0 | 0.4 | 100 | 1500 | 3000 | 50 | 900 | 2 | 1 | 1538.9061 | 100 | 50 |
| C | 1 1 | 1 | 500 | 4000 | 3000 | 400 | 600 | 9 | 0.9375 | 4060.4001 | 500 | 376.87497 |
| C | 0.05 1 | 1 | 500 | 5200 | 3000 | 400 | 100 | 9 | 0.25 | 5234.604 | 500 | 122.49999 |
| C | 0.5 3 | 0.3 | 300 | 6000 | 3000 | 900 | 900 | 5 | 0.5 | 5939.5996 | 300 | 464.99997 |
| C | 1 0 | 0.4 | 100 | 1500 | 3000 | 50 | 900 | 2 | 1 | 1560.4001 | 100 | 50 |

Gearbox 0x50e510, T = 0.0083, roll = 300, in = 1, flat road, "ratio in" = last tick's ratio (E 4.5, A 9.154749, B 4.797, C 4.45995):
| car | eng gear | Tc | cs | axrpm | tg | -> Td | cs | tcl | ratio | tg | in |
|---|---|---|---|---|---|---|---|---|---|---|---|
| E | 1 1 | 500 | 3000 | 600 | 1 | 2249.9548 | 2700 | 300.00998 | 4.5 | 1.0082999 | 0x1 |
| E | 0.5 2 | 250 | 3000 | 600 | 0.1 | 1124.955 | 2907.6387 | 165.00497 | 2.03 | 0.1083 | 0x1 |
| E | 1 2 | 400 | 3000 | 820 | 1 | 1799.955 | 3690 | 300.00998 | 2.03 | 0 | 0x141 |
| E | 1 3 | 400 | 2500 | 350 | 1 | 1799.955 | 1575 | 300.00998 | 1.39 | 0 | 0x141 |
| E | 0 0 | 0 | 1500 | 0 | 0.5 | -0.0099999998 | 1500 | 14.999999 | 1 | 0.50829995 | 0x1 |
| A | 1 1 | 500 | 3000 | 600 | 1 | 4577.2827 | 5492.8491 | 300.00998 | 9.1547489 | 1.0082999 | 0x1 |
| A | 0.5 2 | 250 | 3000 | 600 | 0.1 | 2288.5955 | 4295.0571 | 165.00497 | 7.0097485 | 0.1083 | 0x1 |
| A | 1 2 | 400 | 3000 | 820 | 1 | 3661.8079 | 7506.894 | 300.00998 | 7.0097485 | 1.0082999 | 0x1 |
| A | 1 3 | 400 | 2500 | 350 | 1 | 3661.8079 | 3204.1621 | 300.00998 | 5.0984993 | 0 | 0x141 |
| A | 0 0 | 0 | 1500 | 0 | 0.5 | -0.0099999998 | 1500 | 14.999999 | 2.7499998 | 0.50829995 | 0x1 |
| B | 1 1 | 500 | 3000 | 600 | 1 | 2398.4519 | 2878.2 | 300.00998 | 9.9869995 | 1.0082999 | 0x1 |
| B | 0.5 2 | 250 | 3000 | 600 | 0.1 | 1199.2019 | 2987.7327 | 165.00497 | 6.3569999 | 0.1083 | 0x1 |
| B | 1 2 | 400 | 3000 | 820 | 1 | 1918.752 | 3933.5398 | 300.00998 | 6.3569999 | 1.0082999 | 0x1 |
| B | 1 3 | 400 | 2500 | 350 | 1 | 1918.752 | 1678.95 | 300.00998 | 4.7969999 | 0 | 0x141 |
| B | 0 0 | 0 | 1500 | 0 | 0.5 | -0.0099999998 | 1500 | 14.999999 | 3 | 0.50829995 | 0x1 |
| C | 1 1 | 500 | 3000 | 600 | 1 | 2229.9299 | 2675.9695 | 300.00998 | 10.144198 | 1.0082999 | 0x1 |
| C | 0.5 2 | 250 | 3000 | 600 | 0.1 | 1114.9427 | 2913.4849 | 165.00497 | 6.2672491 | 0.1083 | 0x1 |
| C | 1 2 | 400 | 3000 | 820 | 1 | 1783.9352 | 3657.1584 | 300.00998 | 6.2672491 | 1.0082999 | 0x1 |
| C | 1 3 | 400 | 2500 | 350 | 1 | 1783.9352 | 1560.9823 | 300.00998 | 4.4599495 | 0 | 0x141 |
| C | 0 0 | 0 | 1500 | 0 | 0.5 | -0.0099999998 | 1500 | 14.999999 | 2.915 | 0.50829995 | 0x1 |

Automatic shift points on the flat, eng = 1 (first rpm that shifts up / last rpm that shifts down, 10 rpm grid):
| car | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| A | up 6410 | 4210 / 6490 | 4000 / 6400 | 4230 / 6430 | 4150 / 6270 | 4610 / - |
| B | up 6650 | 3500 / 6300 | 4150 / 6070 | 4330 / 5850 | 4540 / - | |
| C | up 6590 | 3390 / 6260 | 3910 / 6350 | 3770 / - | | |
| EX_PERFORMANCE | up 5700 | 2930 / 5650 | 3330 / 5700 | 3060 / 5690 | 3260 / - | |
| COBRA | up 6650 | 3490 / 6310 | 4280 / 6250 | 4330 / 5660 | 4940 / 5840 | 4700 / - |

Pedals, T = 0.0083 (eng 0.5, gear 2, ve4 20 before): A in 0x08 acc 0.2 -> acc 0.283, thr 0.282353 (72/255), eng 0.5415. A in 0x10 brk 0.1 -> 0.36975, b 0.368627 (94/255).
B in 0x20 -> hb 0.350675. B in 0x40 -> eng 0. B in 0x80 -> gear 3; 0x100 -> gear 1. B thr 0 -> eng 0.544865. E in 0x18 accT 0.5 brkT 0.7 axis -0.4 -> thr 0.082353, b 0.4.

Split, Td = 1000: wheel rpm (500,520,480,510): E, A (ALL 0.4) 202, 198, 304.5, 295.5; EX_AWD (0.3) 151.5, 148.5, 355.25, 344.75; B, C (REAR) 0, 0, 507.5, 492.5.
rpm (500,900,100,510) with boost 2: A 220, 180, 303, 297; B 0, 0, 505, 495.

Brakes and wheel step, S = 0.0083, steer 0.2, Dr = (50,50,200,200), W+0x98 = -100, ratio 9, gear 2, all grounded:
| car | b hb | wheel rpm | Tb | -> wheel rpm | axrpm | roll | ve4 |
|---|---|---|---|---|---|---|---|
| E | 1 0 | 600.0, 600.0, 600.0, 600.0 | 14939.999, 21060.0, 15000.0, 15000.0 | 496.2844, 453.5846, 499.525, 499.525 | 499.525 | 1012.0001 | 14.9607 |
| E | 0.5 0 | 600.0, 600.0, 1.0, -1.0 | 7470.0, 10530.0, 346.963, -252.337 | 548.4032, 527.0533, 2.7606, 4.942 | 537.7282 | 506.0001 | 16.10488 |
| E | 0 1 | 600.0, 600.0, 600.0, 600.0 | 0.0, 0.0, 28687.535, 28687.535 | 600.522, 600.522, 404.0259, 404.0259 | 600.522 | 1012.0001 | 17.98554 |
| A | 1 0 | 600.0, 600.0, 600.0, 600.0 | 17595.998, 24804.0, 19400.0, 19400.0 | 500.8929, 460.1839, 493.2108, 493.2108 | 493.2108 | 20.0 | 17.45733 |
| A | 0.5 0 | 600.0, 600.0, 1.0, -1.0 | 8797.999, 12402.0, 300.741, -190.975 | 550.5818, 530.2273, 2.0786, 2.8557 | 540.4045 | 10.0 | 19.12777 |
| A | 0 1 | 600.0, 600.0, 600.0, 600.0 | 0.0, 0.0, 33175.805, 33175.805 | 600.2706, 600.2706, 415.4084, 415.4084 | 600.2706 | 20.0 | 21.24675 |
| C | 1 0 | 600.0, 600.0, 600.0, 600.0 | 20716.797, 29203.197, 15840.0, 15840.0 | 474.8891, 423.5326, 506.9952, 506.9952 | 506.9952 | 10.0 | 18.58234 |
| C | 0.5 0 | 600.0, 600.0, 1.0, -1.0 | 10358.398, 14601.599, 265.995, -205.434 | 537.5742, 511.896, 2.2432, 3.0961 | 2.6697 | 0.0 | 0.09785 |
| C | 0 1 | 600.0, 600.0, 600.0, 600.0 | 0.0, 0.0, 18403.961, 18403.961 | 600.2593, 600.2593, 491.4791, 491.4791 | 491.4791 | 10.0 | 18.01365 |

Placing at speed (13.5): A 0 m/s: gear 1, rpm 0, ratio 9.1547489, axrpm 0; A 5 m/s: gear 1, rpm 990.20935, ratio 9.1547489, axrpm 141.26175; A 15 m/s: gear 1, rpm 2970.6282, ratio 9.1547489, axrpm 423.78528; A 30 m/s: gear 2, rpm 5941.2563, ratio 7.0097485, axrpm 847.57056; A 50 m/s: gear 4, rpm 5547.3477, ratio 3.9269996, axrpm 1412.6174; A 70 m/s: gear 5, rpm 5868.2241, ratio 2.9672496, axrpm 1977.6646; A -5 m/s: gear -1, rpm 1068.2917, ratio -13.749998, axrpm -141.26175; C 0 m/s: gear 1, rpm 0, ratio 10.144198, axrpm 0; C 5 m/s: gear 1, rpm 854.96869, ratio 10.144198, axrpm 136.41849; C 15 m/s: gear 1, rpm 2564.9062, ratio 10.144198, axrpm 409.25549; C 30 m/s: gear 1, rpm 5129.8125, ratio 10.144198, axrpm 818.51099; C 50 m/s: gear 3, rpm 6084.1963, ratio 4.4599495, axrpm 1364.1849; C 70 m/s: gear 4, rpm 5845.6001, ratio 3.0607498, axrpm 1909.8589; C -5 m/s: gear -1, rpm 1159.1783, ratio -14.575, axrpm -136.41849.

## 15. Live traces (`car-drivetrain_trace.py`, quick race, T = 0.0166, throttle key held)

EV Capri (one forward gear, PEAK 7500), key down 0.5 s after the grid appears: the revs climb 345 rpm at 0.4 s, 7969 at 0.9 s, 13885 at 1.4 s, 16573 at 1.9 s, 17878 at 2.4 s, 18901 at 3.4 s in the countdown; at Go "OVER REVS"; the engine then falls about 5550 rpm
per second (d clamp -6000 / 1.08) while eng sits at 0.25, and holds 7500 with the clutch slipping (eng 0.26 .. 0.74) until the end of the straight.
The same car with VISOS engine, gearbox and gearing (`--swap 1 --rev`), key modulated around 5335 rpm: at Go rpm 4727 = -14.0 % -> type 1 (4 m/s^2, 4 s).
| race clock | gear | eng | eff | rpm | ratio | axrpm | tg | ssT | ve4 | speed |
|---|---|---|---|---|---|---|---|---|---|---|
| 27.4727 | 1 | 0.250 | 0.809 | 3949 | 9.1547 | 111.8 | - | 3.751 | 3.35 | 2.17 |
| 27.8047 | 1 | 0.393 | 0.940 | 5330 | 9.1547 | 332.6 | - | 3.419 | 9.96 | 7.20 |
| 28.2528 | 1 | 0.666 | 0.998 | 5499 | 9.1547 | 485.0 | - | 2.971 | 14.52 | 13.37 |
| 28.5848 | 1 | 1.000 | 0.965 | 5954 | 9.1547 | 697.0 | - | 2.639 | 20.87 | 18.67 |
| 28.6678 | 2 | 0.000 | 0.953 | 6299 | 2.7500 | 787.2 | 0.0332 | 2.556 | 23.58 | 19.52 |
| 28.9168 | 2 | 0.332 | 0.994 | 6563 | 7.0098 | 689.0 | 0.2822 | 2.307 | 20.64 | 20.70 |
| 29.1990 | 2 | 1.000 | 1.000 | 5799 | 7.0098 | 885.9 | 0.5644 | 2.025 | 26.53 | 23.66 |
Up-shifts happened at 1->2 28.63, 2->3 29.35, 3->4 30.63 s; a 4->3 kick-down at 31.04 s.

### 15.1 Offline launches of a multi-gear car (`car-drivetrain_launch.py`: COBRA, JAPBF, 6 cars, exe's own tick, fpcw 0x1e7f)
Tick 0 = GO (race state becomes 3), 194 ticks after the intro is skipped at T = 0.0166 (370 at 0.0083). Throttle rule before GO: key held while rpm < X (bang-bang), then flat out. PEAK 5500.
| X | rpm at GO | e | result | message |
|---|---|---|---|---|
| 5445 | 5290.76 | -3.8 % | 4 | 0x32f SUPER START |
| 5126 | 5142.34 | -6.5 % | 4 | 0x32f |
| 6105 | 6119.70 | +11.3 % | 1 | 0x330 GOOD START |
| 6600 | 6721.03 | +22.2 % | 2 -> 0 on the same tick | 0x331 OVER REVS |
| 3300 | 3202.28 | -41.8 % | 3 -> 0 on the same tick | 0x332 SHORT REVS |

Key held from the start (over revs, no thrust), T = 0.0166:
| tick | gear | eng | eff | rpm | Te | load | cs | Td | axrpm | ratio | ve4 | speed |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0 | 0 | 0.0000 | 0.5039 | 6765.76 | 743.55 | 0.00 | 0.00 | -0.01 | 0.000 | 2.9500 | 0.000 | 0.0103 |
| 1 | 1 | 0.0897 | 0.5850 | 6687.94 | 861.69 | 0.00 | 219.06 | 912.34 | 15.072 | 9.8500 | 0.527 | 0.0103 |
| 2 | 1 | 0.1795 | 0.6586 | 6610.13 | 988.52 | 1.94 | 659.46 | 6989.49 | 119.417 | 9.8500 | 4.177 | 0.1486 |
| 3 | 1 | 0.2692 | 0.7215 | 6532.32 | 1103.02 | 5.79 | 1425.83 | 10864.74 | 182.777 | 9.8500 | 6.393 | 0.3004 |
| 5 | 1 | 0.2500 | 0.8200 | 6376.69 | 1298.13 | 19.40 | 2895.54 | 12786.55 | 233.467 | 9.8500 | 8.166 | 0.5061 |
| 10 | 1 | 0.3671 | 0.9611 | 5987.63 | 1649.18 | 44.94 | 5243.67 | 16244.41 | 385.969 | 9.8500 | 13.500 | 1.1954 |
| 20 | 1 | 1.0000 | 0.9720 | 6159.32 | 1665.94 | 10.01 | 7000.00 | 16409.50 | 710.656 | 9.8500 | 24.856 | 2.9837 |
| 40 | 1 | 0.7174 | 0.9039 | 6371.25 | 1479.21 | 39.96 | 7196.39 | 14570.24 | 710.656 | 9.8500 | 24.856 | 5.1494 |
| 60 | 1 | 0.4013 | 0.8806 | 6025.88 | 1499.84 | 40.68 | 5314.81 | 14773.37 | 536.667 | 9.8500 | 18.771 | 7.3169 |
| 80 | 1 | 1.0000 | 0.6150 | 6479.37 | 951.01 | 10.01 | 3909.64 | 9367.43 | 386.627 | 9.8500 | 13.523 | 9.5883 |
| 120 | 1 | 1.0000 | 0.6357 | 6885.82 | 904.36 | 10.01 | 6846.87 | 8907.92 | 679.367 | 9.8500 | 23.762 | 14.9548 |
| 160 | 2 | 0.0897 | 0.9689 | 6553.98 | 1482.39 | 67.90 | 6730.39 | 1569.54 | 485.135 | 6.2510 | 16.968 | 18.8075 |
| 200 | 2 | 1.0000 | 0.9860 | 6530.77 | 1538.86 | 32.12 | 6583.56 | 9619.43 | 1053.942 | 6.2510 | 36.863 | 24.2745 |
| 240 | 2 | 1.0000 | 0.9963 | 6124.62 | 1697.78 | 26.36 | 6179.71 | 10612.85 | 991.058 | 6.2510 | 34.664 | 30.1213 |
| 300 | 3 | 1.0000 | 1.0000 | 5411.04 | 1673.76 | 2500.00 | 5434.87 | 8142.02 | 1114.267 | 4.8645 | 38.973 | 25.3899 |
| 400 | 3 | 1.0000 | 1.0000 | 5960.03 | 1513.08 | 2500.00 | 6032.37 | 7360.39 | 1230.123 | 4.8645 | 43.025 | 31.9703 |

The same with T = 0.0083 (table row 1):
| tick | gear | eng | eff | rpm | Te | load | cs | Td | axrpm | ratio | ve4 | speed |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0 | 0 | 0.0000 | 0.6244 | 6653.08 | 951.30 | 0.00 | 0.00 | -0.01 | 0.000 | 2.9500 | 0.000 | 0.0032 |
| 1 | 1 | 0.0449 | 0.6537 | 6614.17 | 989.46 | 0.00 | 65.99 | 523.79 | 4.302 | 9.8500 | 0.150 | 0.0032 |
| 2 | 1 | 0.0897 | 0.6829 | 6575.26 | 1043.18 | 0.63 | 196.47 | 3687.93 | 33.276 | 9.8500 | 1.164 | 0.0435 |
| 3 | 1 | 0.1346 | 0.7111 | 6536.36 | 1096.12 | 1.90 | 412.84 | 5812.70 | 60.912 | 9.8500 | 2.130 | 0.1330 |
| 5 | 1 | 0.2243 | 0.7631 | 6458.55 | 1197.05 | 6.67 | 1073.87 | 10579.95 | 121.457 | 9.8500 | 4.248 | 0.2382 |
| 10 | 1 | 0.2500 | 0.8648 | 6264.01 | 1414.48 | 23.14 | 2711.00 | 13932.61 | 193.037 | 9.8500 | 6.752 | 0.5174 |
| 20 | 1 | 0.3457 | 0.9812 | 5877.82 | 1732.54 | 36.50 | 4063.75 | 17065.46 | 314.310 | 9.8500 | 10.993 | 1.3735 |
| 40 | 1 | 1.0000 | 0.9849 | 5936.48 | 1746.68 | 10.01 | 7000.00 | 17204.83 | 710.656 | 9.8500 | 24.856 | 3.0466 |
| 60 | 1 | 1.0000 | 0.9444 | 6714.59 | 1420.75 | 10.01 | 7000.00 | 13994.39 | 710.656 | 9.8500 | 24.856 | 4.4517 |
| 80 | 1 | 1.0000 | 0.7052 | 6309.42 | 1142.82 | 10.01 | 2655.05 | 11256.70 | 277.134 | 9.8500 | 9.693 | 5.8218 |
| 120 | 1 | 1.0000 | 0.3451 | 6808.70 | 497.07 | 10.01 | 6495.56 | 4896.05 | 611.397 | 9.8500 | 21.384 | 8.5448 |
| 160 | 1 | 1.0000 | 0.9415 | 6387.97 | 1525.87 | 10.01 | 7000.00 | 15029.76 | 710.656 | 9.8500 | 24.856 | 11.2847 |
| 200 | 1 | 0.9170 | 0.9157 | 6020.86 | 1598.81 | 19.80 | 6497.74 | 15748.29 | 701.536 | 9.8500 | 24.537 | 14.2352 |
| 240 | 1 | 1.0000 | 0.7344 | 6237.21 | 1208.82 | 10.01 | 5375.39 | 11906.83 | 558.062 | 9.8500 | 19.519 | 17.0021 |
| 300 | 2 | 0.6730 | 1.0000 | 6278.32 | 1629.78 | 28.98 | 4186.29 | 10187.79 | 617.800 | 6.2510 | 21.608 | 19.6160 |
| 400 | 2 | 1.0000 | 1.0000 | 5810.06 | 1791.76 | 20.23 | 5644.20 | 11200.34 | 905.523 | 6.2510 | 31.672 | 27.5270 |

These rows include the tyres, body and contacts, so they check a whole port, not this subsystem alone. There is no steering, so the car leaves its line: the load of 2500 (= CLUTCH_MAX_POWER) from about tick 300 is a very large `roll`, probably off the tarmac (UNVERIFIED). Manual gears in the same run (gear-up at tick 10 and 90, CLUTCH_SPEED 0.185): the gear changes on the tick of the press; in first gear eng is 0.25 at once (section 9
step 4, although 0x40 is set); in second eng stays 0 for ticks 90..101 and reaches 1 on tick 113.

## 16. Published values
0x00512ad0: car+0xdc = rpm; car+0xd4 = state+0x234 = speed = |velocity - up*dot(velocity, up)| in m/s (the component along the car's up axis is removed); state+0x20c = gear (s8 as int); state+0x22c = rpm;
state+0x240[4], 0x250[4], 0x260[4], 0x270[4] = wheel travel, steer angle, camber, wheel rpm.
HUD speed: KPH 0x52def0 = v*3600*0.001; MPH 0x52df10 = v*3600*0.00062150403; the digits are the FISTP of that in the current mode (0x40a070), which is truncation in the live game: 99.9 shows 099 (`hud.md`). Gear text 0x52e750: the UTF-16 strings "DR" for -1, "DN" for 0, "D%d" for > 0 (0x580da0, 0x580d98, 0x580d90); the D stands for the blue digit font, see `hud.md`.
The rev counter (HUD spec) takes state rpm; its scale is the first of 5000... picked from MAX_RPM by 0x52da00/0x52dac0: <=4000 -> 4000, <=6000 -> 6000, <=7000 -> 7000, <=8000 -> 8000, <=9000 -> 9000, above -> 10000.
Exhaust flame: when state+0x2e0 becomes 1 and the car model has flame parts and state+0x2f8 == 0: state+0x2f8 = 0.16666667 s and, for a human, one of 5 bang sounds (0x4dd3e0); 0x4dcd10 shows flame part 1..4 by the elapsed time.
Exhaust smoke 0x4dca60 only below 10 m/s.
Rumble 0x498280: strength clamp((rpm - 0.99*MAX_RPM)/(0.01*MAX_RPM), 0, 1), wheel-spin rumble only below third gear.

## 17. Open points
- UNVERIFIED: the traction control / ABS branch was only tested with the flags forced on (random states), because no car has it.
- The port (`fr3_sim::drivetrain`) gives the bits of every function here on random states with records drawn from the 143 engines, 54 gearboxes, 137 setups and 52 brakes, and of the whole model step 0x50c910 in races of
  COBRA (rear drive) and FOCUS_FR200 (front drive, QUAIFE, turbo) with super start, boost, manual gears, handbrake and reverse, at 0.0166 s, 0.0083 s and 2 x 0.01665 s: `scripts/reference/probes/sim-drivetrain_vectors.py`.
- Settled in the RUNNING game (`sim-drivetrain_live.py`; the port's whole tick gives its bits in every tick, model words, vibration and field of view, `fr3-sim/tests/sim-drivetrain_race.rs`): six races, five of them from the
  first tick of the countdown, 5800 ticks, with all four judgements (SUPER START, GOOD START, SHORT REVS, OVER REVS), manual gears down to reverse, the automatic's reverse, boost, handbrake, rev limiter, ticks of 0.0083 s, 0.0166 s
  and two substeps; split screen with the catch-up power; the change of cars in RELAY.
- The handles of the looped vibrations (rev limiter 0x8d8c60, skid 0x8d8c28, surface 0x8d8c48) belong to the **player**, not to the car: after the change of cars in RELAY the first model step of the new car stops what the old one left
  (seen live: skid effect on in tick 425, change in tick 426, off).
- Random states with values on every branch limit (0, 0.2, 0.25, 0.99, 1, 2.5 m/s, 100 rpm, 20000 rpm ..), any slope, all 34 rows of the frame table and either player: 0 different values.
