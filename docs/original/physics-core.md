# Physics core: rigid body, integrator, step order, arithmetic

Original: `game/fr3.exe`, `physics\physics.c` (0x004f9900..0x005018f0). Read from the machine code and checked bit by bit:

| file in `scripts/reference/probes/` | what |
|---|---|
| `physics-core_port.py` | **the authoritative form of sections 3 to 8**: every function below as plain Python (no emulator needed), same offsets as the game |
| `physics-core_check.py N` | port against the original code on random states of the 6 grid cars (snapshot `snap_race0`): 100 rounds, 807 000 stored f32 values, **0 bits differ**. `SEED=n` gives other states; speed and the counter-steer flag are randomised too |
| `physics-core_step.py order\|water\|prop\|vectors` | call trace of one substep, dead water force, prop step (30 000 values, 0 differ), writes the vectors |
| `physics-core_lists.py` | list walk quirks (4.2, 4.3), once-per-tick model forces, sphere points and energy (6), prop body reuse, parser on 20 000 random texts (0 differ) |
| `physics-core_replay.py` | replays `docs/original/physics-core-vectors.json` with the port alone: the template for a Rust test (516 groups, 0 differ) |
| `physics-core_numbers.py` | text-number parser against the values in the running game (280 numbers, 0 differ) |
| `physics-core_fpu.py N` | live game: x87 control word of every thread, time-step globals |
| `sim-core_cases.py` | makes the test data of `fr3-sim/tests/sim-core_*`: single substeps of cars and props, list upkeep, whole substeps with contacts, settling, masses of all 148 cars, databases, creation, placing, replay bits |
| `sim-core_races.py` | snapshots of races of every mode, the demo and split screen in the live game before their first tick, and ticks of them: data of `fr3-sim/tests/sim-core_race.rs` (race creation and 700 whole ticks of each: 0 bits differ); `sweep`: all 148 cars on 25 tracks, creation and 500 ticks each: 0 bits differ |
| `physics-core_sym.py ADDR`, `_dis.py ADDR` | listings with the x87 stack resolved to one expression per store, constants inlined (useful for any numeric function) |

Other specs own the forces: `car-tyres-suspension.md` (tyres, ground, aero), `collision.md` (walls, bodies, props), `car-drivetrain.md` (model step), `race-flow.md` (frame timing). This file says when they run and what is done with their result.

## 1. Arithmetic (applies to the whole game)

`main` sets 53-bit precision (0x40a140: `_control87(0x200,0x300)`) and **round toward zero** (0x40a120: `_control87(0xc00,0xc00)`), again after creating the Direct3D device. Live control word of the game thread: precision 53, rounding CHOP (gdb reads 0x0e7f, race-flow.md reads 0x1e7f; bit 12 has no effect) in every sample.

1. An expression is evaluated on the x87 stack: each `+ - * / sqrt` is rounded to 53 bits toward zero.
2. Each store to a variable (`S(..)` below) is **truncated** to f32, not rounded.
3. What is stored and what stays on the stack matters. `dot` returns an unstored value; `add_force` stores the x product before adding it but not y and z.
4. Float to int truncates.

For a port: compute in f64 with ordinary operations and truncate at the stores. The check with `--f64` (ordinary nearest f64 operations) also gives 0 different bits on 807 000 and, with another seed, on 2 098 000 values. So per-operation chop costs work for almost nothing in the car step; that no single bit ever differs in a long race is UNVERIFIED. `fpatan` of a real x87 with this control word equals truncated f64 `atan2` on 50 million random pairs. Exception: the text-number parser (section 9), where the chop of every operation is visible.

```rust
fn s(x: f64) -> f32 {                         // FSTP m32 with RC = chop
    let y = x as f32;                         // nearest
    if (y as f64).abs() > x.abs() { f32::from_bits(y.to_bits() - 1) } else { y }
}
// exact chop of an f64 operation: r = a op b; e = exact error (two_sum, or mul_add); if e and r have opposite signs, next f64 toward 0
```
`emu.py` uses the game's control word 0x1e7f by default. (It was 0x7f, 24 bits and nearest, when some of the older probes were written: vectors made with that differ in their last digits.)

## 2. Conventions

- Metres, seconds, kilograms, newtons, radians. World and body axes: **x right, y up, z forward** (left-handed). Yaw = atan2(forward.x, forward.z), positive toward +x.
- Attitude `M`: 4x4 f32, stride 16 per row; **row 0 = right, row 1 = up, row 2 = forward** in world axes; column 3 and row 3 are not used by the rotation (column 3 is written 0). No quaternions anywhere.
- `rot(M,v)` = v*M (body to world), `rotT(M,v)` = M*v (world to body), `cross(a,b)` = the ordinary formula.
- **The angular quantities have the opposite sign of the textbook**: torque = `cross(F, r)`, velocity of a point = `V + cross(r, w)`, `dM/dt = skew(w)*M` with skew(w) = [[0,-wz,wy],[wz,0,-wx],[-wy,wx,0]]. With left-handed axes positive wy turns forward toward +x.
- **Angular momentum L and angular velocity w are kept in BODY axes.** There is no gyroscopic term.
- The body's position is the **model origin**, not the centre of gravity (CG). Linear velocity is that of the CG.
- Gravity `g` 0x5948e0 = 12.753000259399414 (0x414c0c4a = 1.3 * 9.81); 1/g 0x5948c4 = 0.07841292.

## 3. Data

### 3.1 Rigid body (0xbc bytes, list node + 0x20). Names are the ones of the game's own dump strings (0x57bf1c..)
| off | type | name |
|---|---|---|
| 00 | i8 | id = car slot (-1: slot 0 is used) |
| 01 | u8 | type: 1, 2, 3 = 8 corner points; 4 = sphere; **5 = car** |
| 02 | u8 | active_flag (inactive bodies are in the "Dead" list 0x594894 and are not stepped) |
| 03 | u8 | may collide |
| 04 | u8 | inertial_mass_type / material |
| 05 | u8 | number_of_collision_points: 14 car, 8 others |
| 06 | u8 | collided_count |
| 07 | u8 | next_free_force, cleared by the step |
| 0c | ptr | entity |
| 10, 14 | f32 | mass, inverse_mass |
| 18 | f32 | energy (props only; replacement priority of the prop pool) |
| 1c | f32 | heading |
| 20, 24, 28 | | collision_type, collision_dot_product, collision_type_range (contact flags for the AI) |
| 2c | ptr | state block (3.2) |
| 30, 34, 38 | ptr | velocity, position, attitude: point at stage 0 of the state block |
| 3c | vec4 | centre_of_gravity (body axes) |
| 4c | vec4 | delta_velocity_cm: car = displacement of the CG in the last substep; prop = velocity |
| 5c | vec4 | physics_angular_damping |
| 6c | vec4 | world_centre_of_gravity = rot(M, cg) |
| 7c | vec4 | body_data_scaling_vector (x, y, z, mass); 1 for cars |
| 8c | vec4 | world_angular_velocity_zero_depth = rot(M, w), **latched at the start of the substep** |
| 9c | ptr | collision points, 0x10c each |
| a0, ac | vec3 | box min, box max |
| b8 | f32 | physics_linear_damping: 0.02 car, 1.0 types 1..3, 3.0 type 4 |

### 3.2 State block. A car has 5 stages ("depth" 0..4; 0 is the state, 1..4 are scratch), others 1
| car (0x670) | others (0x1b0) | |
|---|---|---|
| 000 + 40s | 000 | attitude |
| 140 + 40s | 040 | delta_attitude |
| 280 | 080 | body_inertia_tensor |
| 2c0 | 0c0 | inverse_body_inertia_tensor |
| 300 + 40s | 100 | inverse_world_inertia_tensor (in fact body axes, 5.4) |
| 440 + 10s | 140 | torque accumulator (world) |
| 490 + 10s | 150 | linear_force accumulator (world) |
| 4e0 + 10s | 160 | angular_momentum (body) |
| 530 + 10s | 170 | angular_velocity (body) |
| 580 + 10s | 180 | position |
| 5d0 + 10s | 190 | velocity |
| 620 + 10s | 1a0 | acceleration |

### 3.3 Collision point (0x10c)
00 position[5] (body, one per stage), 50 world_position = rot(M, position) **without** the body position, 60 collision_type (1 body point, 2 wheel), 64 texture_index, 68 texture_id, 6c friction_coe, 70 coefficient_of_restitution, 74 terrain_normal, 84 terrain_direction,
94 terrain_elevation_point, a4 / b4 look_behind point / normal, c4 / d4 look_ahead point / normal, e4 terrain_gap, e8 terrain_t_value, ec on_surface_timer, f0 terrain_amplitude, f4 one_over_terrain_gap, f8 terrain_cache, **fc u8 terrain_collision (in contact)**,
100 ptr wheel data (points 0..3 of a car: FL, FR, RL, RR), 104 id, 105 do_terrain_check, 106 surface_type, 107 force_type, 108 sliding.

### 3.4 Wheel data (0x158)
00 world_friction_attitude, 40 original_position (anchor), 50 world_original_position, 60 friction_vector, 70 raw_applied_force, 80 dynamic_actual_applied_force, 90 actual_applied_force, a0 x_fmax, a4 z_fmax, a8 friction_max, ac friction_value, b0 magic_grip_number, b4 gameplay_friction_value_addition,
b8 model_camber_angle, bc world_camber_angle, c0 its cosine, c4 rpm, c8 delta_wheel_angle, cc wheel_angle, d0 wheel_heading, d4 slip_angle, d8 slip_ratio, dc raw_slip_angle, e0 raw_slip_ratio, e4 lateral_wheel_slip_angle, e8 longitudinal_wheel_slip_ratio, ec delta_extension,
**f0 spring_tension[5], 104 spring_acceleration[5], 118 spring_damping[5], 12c spring_velocity[5], 140 spring_extension[5]**, 154 powered.

### 3.5 Slot record: 0x8ecf88 + 0x31c * slot (26 slots)
00 wind (0), 10 placed spheres, 1f0 body, 1f4 list index, 220 model id, 224 / 228 lap fractions, 234 speed, 290 car record, 294 setup, 298 control, 29c brakes, 2a0 body record, 2a4 engine, 2a8 gearbox, 2ac material (METAL for cars), 2b0[4] tyre of each wheel, 2c0 mass list, 2c4 sphere list, 2c8 spheres placed,
2cc..2ec nine marks cleared at substep 0, 2f4 bottom-out / impact cooldown, 304 = 3.0, 308 = 1.0, 30d..312 six flag bytes, all set to 1 by 0x4fb3d0 and never cleared; only 30e (angular damping is updated) is ever read. 314..319: a second set of bytes, 1 for cars; 0x512360(entity body, i, value) writes 313 + i, called only by the AI spin turn 0x4e7c10 (i = 1 and 6, value 0). No reader found (none in a substep; static search), so ignore them. 31a = slot in use.

### 3.6 Constants
| address | value | use |
|---|---|---|
| 0x5948ac | 50 (int) | minimum substep rate |
| 0x5948c8, 0x5948d0 | S, 1/S | substep, set by 0x5016c0 (S = dt/[0x5948cc] = dt/1.0; 1/S computed from the stored S; S = 0 gives FLT_MAX) |
| 0x5948d4 | 1.0 | inertia scale |
| 0x5948e8 | 60 | speed at which the angular damping is maximal (m/s) |
| 0x5948f0 | 100 | clamp of the counter-steer damping |
| 0x5948fc | 0.035 | over-travel that plays the bottom-out rumble |
| 0x8ecf78 | (0.85, 1.5, 1.25, 0) | angular damping at rest |
| 0x8ecf68 | (1.75, 3.1, 2.75, 0) | angular damping at 60 m/s |
| 0x57bd10, 0x57bd14 | 0.5, 0x3e2aaaab | h/2, h/6 |
| 0x57bd08 | 0x3eaa7efa (0.333) | wheel sub-iteration |

## 4. Step order

### 4.1 Tick (0x49a6a0; details in race-flow.md 5.1)
Set S and T; for k in 0..passes: `0x4fd070(k)`, `0x4fd5e0(k, passes)` (does not use `passes`), `0x50c910(k)` (car model), entity lists 3 (cars) and 5 (AI drivers). Frozen physics (`[0x5948a8] != 0`, setter 0x501760, used before the race) skips the loop.

### 4.2 One substep (trace of the original with 6 cars)
```
0x4fd070(k)  for list 0..9, body in list order:
    latch: M from stage 0; slot.2c8 = 0; cg_world = rot(M, cg); w_world = rot(M, w); heading = S(atan2(M[2].x, M[2].z))
    every point: world_position = rot(M, position[0]); wheels: world_original_position = rot(M, original_position)
    type 2: 0x501b50 (corner selection and ground queries); type 4 (never occurs): rebuild the 8 points (6.2); type 5: 0x501e30 (ground queries); types 1, 3: nothing
    k == 0: clear the nine marks slot.2cc..2ec
0x4fd5e0(k)
    1. k == 0: body.28 = FLT_MAX, body.20 = 1.   ALL bodies: ground response 0x5018f0 (cars 0x502760 = body points, wheel contact, tyre forces)
    2. ALL lists: per body car_walls 0x504ff0 (cars), then pairs 0x503830 with the rest of its list (after it), then with the whole next list; **the list after 9 is 0**
    3. ALL bodies: car: RK4 step 0x4ff090, then angular damping 0x4fdbf0;  other: 0x4ff7d0, energy 0x5013e0
                   then force[0] = torque[0] = 0
    4. ALL bodies: re-file into list clamp(trunc(|lap fraction|*10), 0, 9) (0x501580); see the walk quirk below
    5. guard 0x4fcb90
0x50c910(k)  the car model
```
So in one car's integration: tyres, walls, ground friction and car contacts of **this** substep; model forces of the **previous** model step; spring and gravity computed inside the integrator.
**Camber, anti-roll, aero and slipstream, and boost are computed for k = 0 only** (once per tick). Camber, anti-roll and aero carry the factor T/S; **the super start and boost forces (0x50d2f3, 0x50d51c) do not**, so with n passes they push only 1/n as much (sic). All of them act in one substep per tick: k = 1, or with one pass the only substep of the next tick. Brakes and wheel spin run for every k. (Emulated: after `0x50c910(1)` the accumulators of a car that is not braking stay 0.)

**List order matters** (it is the order in which contacts are resolved, and impulses act at once). A body that changes list is put at the **head** of the new list. The walk then reads the "next" pointer of the *moved* body, i.e. it goes on in the new list: the bodies that stood behind it in the old list are not re-filed until the next substep.
```
for i in 0..10:  n = list[i].head
    while n:  j = index(n);  if j != slot.1f4 { unlink n; push_front(list[j], n); slot.1f4 = j }   n = n.next     // next AFTER the move
```
Test vector: list 0 = [1,0,2,3,4,5], all lap fractions set to 0.15; after substep 1: 0 = [0,2,3,4,5], 1 = [1]; after 2: 0 = [2,3,4,5], 1 = [0,1]; ... after 6: 1 = [5,4,3,2,0,1].
At the start of a quick race all six cars are in list 9 in the order 0,1,2,3,4,5 (live); each car crossing the line goes to the head of list 0. The lap fraction is slot.228, copied from the entity.
Contacts of all cars are resolved before any car moves. Impulses (walls, ground) change V and L at once; `w_world` and `cg_world` used by all of them stay latched.

**The water-current force is dead code for cars**: 0x4fdbf0 adds it to stage 0 after the integration and the accumulators are cleared right after (`physics-core_step.py water`: with a stream or sea-bed surface the two extra add_force calls happen and the state after the substep is bit-identical to the dry run). Do not implement a current. (This corrects car-tyres-suspension.md section 12; the other bodies never call 0x4fdbf0.)

### 4.3 Guard 0x4fcb90 (active bodies)
Position component < -99999, > 99999 (0x47c34f80) or NaN: set to 99999. Velocity and angular velocity component outside +-9999 or NaN: set to 0 (angular momentum is left alone). If any was replaced in a group, the body is taken out of the active list (0x501600(b, 0), head of the Dead list) and the group is written back. The same walk quirk: the walk continues in the Dead list, so the bodies behind a removed one are not checked in this substep.

### 4.4 Settling before the race 0x4f9eb0
System state = 5, T = 1/30 (0x3d088889), S = 1/50 (as truncated f32 0x3ca3d70a); for (n = S(3/S); n > 0; n -= 1): the three calls with k = 0: **150 substeps**, no entity updates. Because k = 0 and T/S = 1.6667 in every one of them, the once-per-tick model forces are applied in all 150, those with a T/S factor 1.6667 times too strong (sic). Race state is 2 (loading), so by 5.3 **x and z of the integrated displacement are dropped: the cars settle straight down** where they were placed (only recentring and travel limits still shift x, z a little), while V keeps its x and z (live: V = (-0.606, -0.0004, 0.351) is left at the end and kept until the countdown starts). Not so in the attract demo, where [0x8d9780] = 1. Then per car 0..5 the slot's four f32 at +0x240 are saved, 0x4fda80(car, 0) clears the slot's race fields, and the four are restored. State = 6 (running).
System state `[0x8f2060]`: 1 uninitialised, 2 deinitialising, 3 initialised, 4 initialising, 5 pre-iterating, 6 running.

## 5. Car step 0x4ff090(body, dt)

`h2 = S(dt*0.5)`, `h6 = S(dt*C6)`, `old = cg_world`.
```
gravity_and_springs()                                  // into stage 0 accumulators, once
spring_stage(0, h2)
force[1..4] = force[0];  torque[1..4] = torque[0]
damping(0); wheels(0 -> 1, h2); body(0 -> 1, h2); world_inertia(1)
spring_stage(1, h2); damping(1); wheels(1 -> 2, h2); body(1 -> 2, h2); world_inertia(2)
spring_stage(2, dt); damping(2); wheels(2 -> 3, dt); body(2 -> 3, dt); world_inertia(3)
spring_stage(3, dt); damping(3); wheels(3 -> 4, dt); body(3 -> 4, dt); world_inertia(4)
combine; travel limits; recentre
```
Tyre, contact and model forces are **constant over the four stages**. What changes per stage is only the linear damping (it uses V of the stage), the rotation of the torque into body axes and dM. This is not an RK4 of the full force model.

### 5.1 Forces
- `add_force(P, d, k)` 0x4fe350: r = S(P - cg_world); F += d*k; T += cross(d, r)*k. (F.x: `S(S(d.x*k) + F.x)`; the others `S(d*k + F)`.) P is relative to the model origin, world axes.
- Gravity: add_force(cg_world, (0,-1,0), S(g*mass)).
- Wheel i: k = S(damping[0] + tension[0]); skipped when the wheel is in the air and k >= 0; P = rot(M, (anchor.x, y, z)); add_force(P, up, S(dot(up, normal)*k)).
- Damping of stage s, 0x4fe520: F[s] += -(0.02*mass)*V[s]; T[s] -= S(ang_damping[i]*mass*w_world[i]) (latched w, same for all stages; per world axis; **multiplied by mass, not by inertia**).
- Springs and wheels of a stage (0x500990, 0x4fed90): car-tyres-suspension.md section 7, or `spring_stage`, `wheel_stage` in the port. x and z of position[1..4] are not written there.

### 5.2 Body stage (eval s, out n, step h) 0x4fe7a0. Base is always stage 0
```
a[s] = S(F[s]*inverse_mass);   V[n] = S(a[s]*h + V[0]);   X[n] = S(V[s]*h + X[0])
dM[n] = skew(w[s]) * M[s]                            // stored at index n
M[n] = S(dM[n]*h + M[0]);  4th column 0             // not orthonormalised
L[n] = S(rotT(M[s], T[s])*h + L[0])
```
### 5.3 Combination, in this order
```
V0  += ((a1+a2)*2 + a0 + a3) * h6
dX   = ((V1+V2)*2 + V0 + V3) * h6                    // V0 is ALREADY the new velocity (sic)
race state 2 (loading: the settling of 4.4) and [0x8d9780] == 0:  dX.x = dX.z = 0
race state 6 (intro, countdown):  no X change, rpm of the 4 wheels = 0;   otherwise X0 += dX       // holds the cars on the grid
M0  += ((dM2+dM3)*2 + dM1 + dM4) * h6                // indices 1..4
Lw   = rot(M0, L0);  Lw += ((T1+T2)*2 + T0 + T3)*h6;  L0 = rotT(M0, Lw)      // M0 new, not yet orthonormal
orthonormalise(M0);  world_inertia(0)
```
Store pattern of the combination (0x4f9be0): x `S((((k1+k2)*2 + k0) + k3)*h6 + d)`; y `S((S((k1+k2)*2 + k0) + k3)*h6 + d)`; z `S(h6*(((k1+k2)*2 + k0) + k3) + d)`. L.w, X.w, dX.w = 0.
Race state = `[[0x5917b4]+0xc10]`: 1 after the race, 2 loading and the whole demo, 3 racing, 4 front end, 6 intro and countdown. `[0x8d9780]` (read by 0x49a450) = 1 while the attract demo runs (set by 0x499f60, cleared by 0x49a2c0), else 0.
In state 6 the travel limits and the recentring still move X, and V, L, M are integrated as usual: in 7 s of countdown a player car crept by (0.022, 0.0003, -0.005) m (live). During the intro before it the physics is frozen.

### 5.4 Angular velocity 0x4ff910(s)
W[s] = M[s] * (Iinv * M[s])^T, each product stored; algebraically this is Iinv again (body axes) up to rounding. `w[s] = rot(W[0], L[s])`: **always W of stage 0**, at every stage (its 4th argument is 0 in all calls). For bit equality compute it this way.

### 5.5 Orthonormalise 0x42a770
f = norm(row2); u = norm(cross(f, row0)); r = norm(cross(u, f)); w column 0. norm: l = S(sqrt(y*y + x*x + z*z)); l <= 0 gives the zero vector; k = 1/l (unstored), S(x*k). dot adds y first: (y*y' + x*x') + z*z'.

### 5.6 Travel limits, then recentre
Per wheel: y and spring velocity get their RK4 sum (position first, with the old velocities), then the limits of car-tyres-suspension.md section 7 (`limits` in the port): over-travel moves the body along its up axis by the largest push of the 4 wheels, factor 0 if up.y < 0.8.
Recentre: `X0 = S(S(X0 + old) - rot(M0, cg))`: the CG, not the origin, follows the integrated path.

### 5.7 Angular damping for the next substep 0x4fdbf0
```
t = clamp(S(speed/60), 0, 1)                         // speed = entity data +0xd4
c[i] = S( S((hi[i]-lo[i])*t + lo[i]) + S(|w_body[i]|*t) )            // lo, hi: 3.6
if counter-steer flag (MODEL+0xfd bit 0, MODEL = [entity data+0xc0]) and w_world.y != 0:  c.y += clamp(c.y, -100, 100)     // doubles it
```
Only when slot flag +0x30e is set (it is, for cars). Before the first call c = lo. The flag is not a driver type: the car model sets it at k = 0 (0x50cef0) when the player steers into a slide (car-tyres-suspension.md section 8), so a counter-steered slide gets twice the yaw damping.

## 6. Other bodies
**In the shipped game they are all type 2**: a pool of 20 bodies (slots 6..25, `[0x8f2490]`), created by 0x50af50, and 0x5060e0 also writes type 2. Nothing creates types 1, 3, 4; their code (cone and sphere values, 6.2) is dead. Do not port it.
Pool choice 0x50afe0: a body released just before (`[0x594a54]`), else the first entry with energy < 2 and age > 0, else the entry with the smallest energy/age^2, the **last** one on a tie. An unused body has energy 1000, so a prop body at rest is taken over although unused ones are left (its prop stays where it lies). First pick of a race: entry 19.
**Re-initialising a type 2 body (0x4fb3d0) does not clear V, L or the accumulators**: a reused body starts with the velocity and angular momentum its previous prop had (emulated). Attitude, position, mass, points and damping are set anew.
### 6.1 Step 0x4ff7d0(body, dt): semi-implicit Euler
add gravity; damping (types 1..3: linear 1.0*mass*V, angular (1,1,1)*mass*w_world; type 4: 3.0 and (0.15,0.15,0.15)); a = S(F*im); v' = a*dt + V (unstored); V = S(v'); X = S(v'*dt + X); dM = skew(w)*M; M += dM*dt; **L += rotT(new M, T)*dt**; delta_velocity = V; orthonormalise; w; recentre.
Energy 0x5013e0: S(0.5*|rot(Iinv, w)|) + S(|V| * S(0.5*mass)) + max(0, S(mass*lowest*9.81)), lowest = min over checked points of S(point.y world - ground.y) (norms, not squares; sic; w and Iinv in body axes, 0.5*mass stored first; 400 random bodies: 0 differ).
There is no sleeping. Prop friction and corner logic: collision.md 8.3.
### 6.2 Type 4 (sphere) points, every substep (dead code)
Rebuilt after world_position was computed, which therefore lags one substep. 9600 values checked, 0 differ.
d = norm(V); points in world axes, each then rotT(M, .): 0 (0, ymin, 0); 1 (d.x*0.42261821*xmax, ymin*0.906307697, d.z*0.42261821*zmax); 2 (d.x*0.939692616*xmax, ymin*0.342020094, d.z*0.939692616*zmax); 3 (0,0,zmin); 4 (0,0,zmax); 5 (xmin,0,0); 6 (xmax,0,0); 7 (0,ymax,0).

## 7. Mass, CG, inertia 0x500b60
Over the body's MASS list. The list is **in reverse file order** (each line is linked at the head), which decides the rounding.
```
p = S(element.xyz * scale.xyz);  m = S(element.mass * scale.w)
m = S(m * material.MASS_SCALING_FACTOR)                       // cars: METAL, 1.75 (0x3fdfffff as parsed)
if kind == BALLAST (1):  p, m = the setup's MASS line         // replaces mass AFTER the material factor, so it is not scaled
m = S(m * body record +0x48)                                  // 1.0
Ixx += (y*y + S(z*z))*S(1.0*m);  Iyy += (x*x + S(z*z))*S(m);  Izz += (x*x + S(y*y))*S(m)
Ixy += S(x*y*S(-m));  Ixz, Iyz likewise;   cg += m*p;   mass += m
inverse_mass = S(1/mass);  cg.x = S((1/mass)*sum.x) with the unstored quotient, cg.y and cg.z with the stored one
Iinv = 3x3 inverse by cofactors (0x42c920)
```
**The inertia is taken about the model origin, not about the CG**, and used as if it were the CG's. The body's own MASS list is used, or the one of the nearest INHERIT_TYPE ancestor that has one.
Kinds: 1 BALLAST, 2 BODYWORK, 3 DRIVER, 4 ENGINE, 5 FUEL, 6 TRANSMISSION, 7 WHEEL.

| car (snapshot) | mass kg | cg x | cg y | cg z | Ixx | Iyy | Izz | Iyz |
|---|---|---|---|---|---|---|---|---|
| CAPRI_RS2600_EV | 2604.99658 | 1.17150165e-08 | 0.422265172 | -0.0461517163 | 5550.10693 | 6174.21631 | 2005.79395 | 73.4859848 |
| VISOS | 2659.99805 | -6.26633456e-09 | 0.371447355 | 0.208421201 | 5294.0293 | 6088.21533 | 1835.71497 | -142.222504 |
| TICKFORD_TS50 | 2784.99658 | 7.53352225e-09 | 0.38696599 | 0.335861713 | 6949.84912 | 7236.01953 | 1561.37451 | -257.214783 |
| SHELBY_GT500 | 2905.99805 | -2.67974953e-09 | 0.444552571 | 0.160770953 | 6529.4375 | 6692.79688 | 1963.52954 | -98.224823 |
| EX | 1964.99878 | -4.76230788e-09 | 0.362213671 | 0.117862679 | 2353.71631 | 2613.68115 | 1107.27417 | -139.134949 |
| COBRA | 3089.49731 | -7.96594168e-09 | 0.338914096 | 0.0829746872 | 6338.18457 | 6829.40625 | 1592.46631 | 35.6723862 |

## 8. Creation
0x4f9fe0(name, entity, type, slot, material, model id, ...) allocates body, state block and points; 0x4fb3d0 fills them (attitude and position of the entity copied to all stages, dM = 0) and calls 0x500b60.
Car points: 0..3 wheels: position and anchor = translation of the car model's four wheel sub-objects (names 0x594af4..); **wheels 1 and 3 are then replaced by the mirror image (x * -1) of 0 and 2**; the setup's WHEEL_SPACING is not used. 4..13 body box: collision.md 3.3.
When a car's model is loaded, 0x523a50 -> 0x51e760 writes the extents of its box over the DIMENSIONS of its body record (+0x4c); the AI and RACELINE read these, not the numbers of the file.
Placing on the track 0x50b1f0(laps, lateral, direction, velocity): resets the model, origin 0.5 m above the ground under it, up axis = ground normal under the **first wheel**, wheels at y 0, all probes on the ground; the caller gives the direction.
In both probe loops (0x50bdc1, 0x50b434) every query uses the cache and the normal of **point 0** (sic): each point gets its own height, but keeps the normals of its own old first probe.
Point +0x106 (surface) starts with the track's DEFAULT_TRACK_SURFACE (track record +0x64 from its list node). Points not over ground keep it.
Restitution / friction: wheels 0.3 / 0; points 4..9 0 / 0; 10..13 0 / 0.005. force_type tags of add_force (debug only): 1 gravity, 2 prop friction, 3..6 tyre FL..RR, 7 water, 8 spring, 0xc body-point friction.

After the body the car model (0x50c800) is made: the driven wheels by DRIVE_TYPE (0x50c420) and the mass again; then 0x50c5e0 **raises the hubs by 0.3 m** (0x57d530; the wheels stand at y 0, unloaded: deflection = anchor.y - NATURAL_LENGTH)
and the body points 4, 5 by the front, 6..9 by the rear GROUND_CLEARANCE of the setup, in all five stages; then the placing below the car's own progress and lateral.

### 8.1 Making a race 0x49f610 (`fr3_sim::create::create_race`, compared with the live game for every mode: `sim-core_races.py`)
Race state 2; the replay's records are reset (0x524300); session (GAMEDATA.DAT, level, tuning); the ten lap segments with the limits left by the race before (0x4ead10); emitters, snow, leaves of the track; directors (0x4eb500, they find no car yet);
triggers, tokens, cars (0x525eb0); frame-table index 6, time scale 1; positions, then the directors find their cars and update once with time 0 (0x4eb5c0); the 20 bodies for props; props of the track; the mode's `init` (0x4efee0); every car waits for the first trigger (0x4ef710).
- The race record's list of triggers has its last addition first: the gates of DRIVING_SKILLS are made from the last of the file to the first, the finish line (added by 0x49f590) at the end. Every trigger makes its cones, so props of the modes come before those of the track.
- A car (0x4de200, in list order: pole position first, the player last), in this order: driver; entity with skill, emitters of the wheels; model parts with boost and exhaust emitters; place on the grid (0x4dea40); control type; slot, body, car model; grip numbers of the AI (0x4de8b0, for every car);
  ghost in TIMEATTACK; the drawn parts posed with time 0. Each goes to the head of the lists. Then the super starts (0x527010).
- 0x4de790 writes (mean top speed of the humans - own top speed) * 100 to car data +0xf4 of the AI cars; no reader of it was found.
- After it stage 0xa settles the cars (4.4) and starts the intro (0x49edd0).
- Slots without a body keep values of the race before (rpm 1500, gear 2 ...); nothing reads them.

## 9. Numbers in the text databases (0x42d430)
All .DAT physics values pass through this parser, and its result differs from a correctly rounded parse in 38 % of the MASS values. Every operation is 53-bit with chop:
```
v = 0;  for each integer digit d:  v = v*10 + d
k = 1;  for each fraction digit d: k *= 10 (i32);  v = v + d/k
result = S(sign * v)
```
Details: characters before the first digit or '-' are skipped, **including '.' and '+'** (".5" reads as 5; "-.5" as -0.5). The integer part ends only at a separator (. , ) : ; [ ] blank, tab, line end; **not `(`**, 0x42d040); a letter counts as digit c - 48 ("1e3" = 633, there is no exponent). The fraction ends at the first non-digit; more than 9 fraction digits overflow the i32. No .DAT file of the game has a leading dot, an exponent or 10 fraction digits.
Here use the exact chop per operation (`number` in the port): `0.7 + 0.05` must end below 0.75.

| text | bits | value | correctly rounded parse |
|---|---|---|---|
| 0.3 | 0x3e999999 | 0.29999998211860657 | 0x3e99999a |
| 1.75 | 0x3fdfffff | 1.7499998807907104 | 0x3fe00000 |
| 0.02 | 0x3ca3d70a | 0.019999999552965164 | 0x3ca3d70a |
| 9.81 | 0x411cf5c2 | 9.809999465942383 | 0x411cf5c3 |
| 0.1 | 0x3dcccccc | 0.09999999403953552 | 0x3dcccccd |
| 1.05 | 0x3f866666 | 1.0499999523162842 | 0x3f866666 |
| 12.5, 34500 | exact | | |

UI files use other paths (ui-engine.md). Constants compiled into the exe are correctly rounded.

## 10. Test vectors
Bit patterns of f32, from the original code with control word 0x1e7f (matrix rows separated by /).

| function | input | output |
|---|---|---|
| orthonormalise 0x42a770 | rows (0.8,0.1,-0.6) (-0.02,0.99,0.13) (0.61,-0.09,0.79) | 3f4b0334 3dccb300 bf19d76b / bccb5971 3f7dadaa 3e073a33 / 3f1bd349 bdb7eccc 3f49ce7c |
| rot 0x42c510 | that matrix, v = (1.5,-2.25,7.1) | 40b225a6 c02de83b 408cbff8 |
| rotT 0x42c6d0 | same | c05354f3 bfaa23cf 40d6c965 |
| cross 0x42b950 | (1.5,-2.25,7.1) x (0.3,4,-1.1) | c1cf6666 4071eb85 40d59999 |
| norm 0x42b6d0 | (1.5,-2.25,7.1) | 3e4a2bc0 be97a0d0 3f6f3c4e |
| skew 0x42cbb0 | w = (1.5,-2.25,7.1) | 00000000 c0e33333 c0100000 / 40e33333 00000000 bfc00000 / 40100000 3fc00000 00000000 |
| inverse 0x42c920 | rows (5550.107,-3,12) (-3,6174.2,73.5) (12,73.5,2005.8) | 393cee75 33d7a899 b5912c78 / 33d7a899 3929e7f2 b6c7407c / b5912c78 b6c7407c 3a02c071 |
| combine 0x4f9be0 | d=(10,20,30) k1=(1,2,3) k2=(1.1,2.2,3.3) k3=(1.3,1.9,3.1) k4=(0.9,2.4,2.7) h6=3b3550f5 | 41204bed 41a04764 41f068d2 |
| set substep 0x5016c0 | 0.0166 (3c87fcb9) | S 3c87fcb9, 1/S 4270f6bf = 60.240963 |
| set substep 0x5016c0 | 0.0083 (3c07fcb9) | S 3c07fcb9, 1/S 42f0f6bf = 120.481926 |

**Whole car step**: `docs/original/physics-core-vectors.json`, 12 cases, all values as f32 bit patterns. Input: `mass_list` [kind, xyz, mass] in list order, `setup_mass`, `material_factor`, `body_mass_scale`, matrix, position, velocity, `ang_momentum` (body), accumulated force and torque of stage 0,
`linear_damping`, `angular_damping`, dt, and per wheel local position, anchor, ground normal, grounded, v, x (= spring_extension[0]), spring, damper (tension[0], damping[0]), setup and tyre values. Expected: `out_mass` (section 7), `out_prologue` and `w_latched` (4.2), `out` (section 5; race state 4).
Case 3 in decimal:

| | in | out |
|---|---|---|
| dt | 0.00829999987 | |
| position | (-906.515869, -12.6672907, 249.388199) | (-906.532654, -12.5159874, 249.070663) |
| velocity | (-1.5635097, 18.2469883, -37.9783669) | (-1.5308224, 18.1722374, -37.9940414) |
| ang_momentum | (2122.81372, 4697.45117, -2004.63574) | (2189.30615, 4682.34375, -1949.96655) |
| matrix | (-0.957722008, 0.175839245, -0.227704123) (0.192080647, 0.980049491, -0.0510693304) (0.214181304, -0.092647776, -0.972390234) | (-0.954905152, 0.183222786, -0.233635515) (0.199205413, 0.978851795, -0.0465439558) (0.220166624, -0.0909865201, -0.971209586) |
| w (body) | (0.32511422, 0.687387705, -0.986548305) | (0.335297704, 0.685537636, -0.958798409) |
| force, torque | (8552.40918, -2349.8374, -6951.70947) (-3635.94897, 4793.55127, 605.083862) | 0 |
| mass, cg | 2905.99805 (-2.67974953e-09, 0.444552571, 0.160770953) | |
| wheel 0: grounded, y, v, spring, damper | 1 -0.0973767191 -1.22350633 6531.39551 -2462.11694 | -0.0999999642 0.891432583 -3419.79175 25549.5 |
| wheel 1: grounded, y, v, spring, damper | 1 -0.0427924283 -1.95329821 8590.52539 -2765.5603 | -0.0564910844 -0.139696673 1614.18213 13710.8184 |
| wheel 2: grounded, y, v, spring, damper | 1 -0.0268310625 -2.33026171 6526.87988 -1327.91858 | -0.0416889638 -0.928265989 4758.73633 -3732.44189 |
| wheel 3: grounded, y, v, spring, damper | 0 -0.032052353 -1.56516874 8437.37109 -2811.61597 | -0.0444922671 -0.59732759 3928.82373 7515.75244 |

Whole-car trajectories (all subsystems together): car-tyres-suspension.md section 16.

## 11. Not determined
- (Settled: the slot bytes 0x313..0x319 are copies of 0x30c..0x312 from the substep before, made by the car update at 0x4dfee9; their reader 0x512390 has no caller.)
- Settled: whole races with props (FLORB, JAPAR, PACAF, JAPBF with gates) ran tick by tick with the bits of the original (`fr3-sim/tests/sim-core_race.rs`, `sim-collision*.rs`).
- Nearest f64 operations instead of chop changed no bit in 2.9 million values; the Rust port chops every operation (`fr3_base::Real`), so the question does not arise there.
- Settled: 0x4fd860, 0x4f9fe0 and 0x4fb3d0 re-run for the six cars of a race and for eight props on reused bodies; the Rust port gives the same bits (`fr3-sim/tests/sim-core_data.rs`).
- Settled: the running averages 0x594904..0x594910 (counted by the ground queries 0x501e30, 0x506d60) are read only by 0x4fd070 itself and affect nothing. The same holds for the counter 0x5948a4 (+2 per substep).
