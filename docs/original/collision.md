# Collision: walls, body points, cars, props, reset

Original: `game/fr3.exe`, `physics\phy_coll.c` (0x5018f0..0x508500) and the body code of `physics.c` it uses. Everything was read from the machine code and
the arithmetic below was reproduced and compared with the original:

- `scripts/reference/probes/collision_port.py`: the contact code as plain Python. **It is the authoritative form of sections 4 to 8.** `collision_check.py`, `_check2`, `_check3`,
  `_check4` run it against the original in the emulator on about 1400 random states (each function, the whole wall pass, the whole pair pass): **0 bits differ**.
- `collision_props.py SNAPSHOT`: port and comparison for section 8 (body record, first contact, corner choice, box points, prop step, awake prop against car, upkeep) on snapshots of FLORB and SPRING:
  0 bits differ in 6850 sphere hits of first contacts, 1080 substeps of tumbling props, 3459 sphere contacts of awake props, 1000 upkeep calls. `collision_ground.py [SNAPSHOT]`: port of the ground mesh (tree build and query, section 3.5): 0 of 191006 nodes and
  0 of 18000 queries differ on JAPBR, FLORB, SPRING. `collision_prop_vectors.py`: test vectors for both. `collision_fragments.py`: multi-part props (PACAF). `collision_live_props.py N`: a prop hit in the live game.
- `docs/original/collision-vectors.json`: 24 wall passes, 24 car pairs, 8 body-point passes with complete inputs and original outputs. `collision_replay.py` replays them
  without the emulator. A port is right when it reproduces this file (section 13).
- `collision_dump.py`, `collision_walls.py`, `collision_obstacles.py` (snapshots), `collision_boundaries.py` (track files), `collision_live_reset.py N` (live game).

**Arithmetic.** The live control word is 0x1e7f (race-flow.md): 53-bit, round toward zero. So: evaluate an expression in f64 **with every operation (+ - * / sqrt)
also rounded toward zero**, and **truncate** to f32 at every store. The port writes a store as `S(..)`; its class `Z` does the f64 part (the correction needs one fma per operation). Ordinary nearest f64 gives the same bits in the car vectors
of section 13, but other last bits in about 1 % of the prop contacts and in every flat ground normal, which is (0, **0.99999994**, 0). (A formula noted here without `S` leaves the exact stores to the port.)

**Conventions.** Left-handed: x right, y up, z forward. `rot(M, v)` = body to world, `rotT` = world to body. Matrix = rows right, up, forward. `cross(a,b)` is the ordinary formula, but velocity of a point is `V + cross(arm, w)`, torque is
`cross(F, arm)`. `S`/`dt` = physics substep `[0x5948c8]`, 1/dt = `[0x5948d0]`. "Human" = control type 5, "AI" = 1 (entity data +0x11c).

## 1. What exists

There are only these contacts: (a) car wheels on the ground (car-tyres-suspension.md); (b) 10 body points of a car on the ground; (c) car spheres against **one-sided vertical
wall segments** of the track file; (d) spheres of two bodies; (e) car spheres against props at rest, which then become bodies. There is **no damage model** (no code, field or
string for it): a hit changes motion, sound, sparks, rumble and mode counters, nothing else. Track scenery meshes do not collide. There is no manual reset (0x512760, the "reset
player n" routine, has no caller and no pointer to it).

## 2. Order in one substep k (0x4fd070(k), then 0x4fd5e0(k))

0x4fd070, per active body: latch `w` (+0x8c) = rot(M, angular velocity) (**the state keeps the angular velocity in BODY axes**, physics-core.md; +0x8c is world), `cg_world` (+0x6c) = rot(M, cg_local), world offsets of the points (+0x50), clear `spheres placed` (slot +0x2c8);
query the ground for the points (section 4). When k = 0 also clear slot +0x2cc..+0x2ef (wall-hit, car-hit, body-on-ground marks). 0x4fd5e0:
1. k = 0: `near distance` (+0x28) = FLT_MAX, contact flags (+0x20) = 1, for every body. Then for every body: cars 0x502760 (body points of section 5, then tyres); props 0x5023d0.
2. For list i = 0..9, for each body A of list i in list order: if A is a car, walls 0x504ff0; then pairs 0x503830 of A with the bodies **after** it in list i; then with all bodies of
   list (i+1) mod 10. Lists: 0x8ecf40[10], i = clamp(trunc(|lap fraction| * 10), 0, 9) (0x501520). Lap fraction = slot +0x228, written once per tick.
   Re-filing after each substep, for i = 0..9: `n = head(i); while n: refile(n) (0x501580: into its list's HEAD if the index changed); n = n.next`. **`next` is read after the move**, so once a body has moved the walk goes on in its NEW list and the rest
   of list i waits for the next substep: one body per list and substep changes over. Traced: list 0 = [1 0 2 3 4 5], bodies 0, 1, 2 now belong to 3 -> after one substep list 3 = [1], after the third [2 0 1] (if nothing else changes). A in a pair is the body nearer the head.
3. Per body: integrate (cars 0x4ff090 + 0x4fdbf0; props 0x4ff7d0), clear force and torque.
4. NaN guard 0x4fcb90: a position component not in [-99999, 99999] or NaN becomes 99999; a velocity or angular velocity component outside +-9999 or NaN becomes 0; the body is then taken out of the active list (0x501600(b, 0)).

Props are never tested against walls: they fly through them. A prop woken by first contact (8.2) enters the list its pool body was last in, at the head, and is re-filed from there.

Impulses of walls and ground act on velocity at once; the car-to-car impulse and all friction go into the force accumulators as impulse/dt and act in step 3 of the same substep.
**`w` in every arm velocity is the value latched at the start of the substep**, while linear velocity is live.

Once per tick, after the substeps (0x49a720..0x49a761, race-flow.md 5.1; skipped while the physics is frozen, 0x501770): prop upkeep 0x4d9de0 (section 8.4; it also copies the pose of an awake prop to its entity), first contact 0x505a00, bonus/sensor test 0x506520, faders 0x4f7520.

## 3. Data

### 3.1 Body `b` (0xbc bytes, list node + 0x20)
+0x00 i8 slot; +0x01 u8 type (1 cone, 2 cube, 3 cylinder, 4 sphere, 5 car); +0x02 active; +0x03 may collide (1; section 7); +0x04 material/surface; +0x05 number of points (car 14, others 8); +0x06 points
touching; +0x0c entity; +0x10 mass; +0x14 1/mass; +0x18 priority; +0x20 contact flags; +0x24 cosine of the last flag; +0x28 nearest distance; +0x2c state; +0x30 -> velocity; +0x34 -> position; +0x38 -> matrix
(3 rows, stride 16); +0x3c cg_local; +0x4c mean velocity of the substep; +0x5c angular drag x, y, z; +0x6c cg_world; +0x7c scale x, y, z, radius scale (car 1); +0x8c latched w; +0x9c points (0x10c bytes each); +0xa0 box min x, y, z;
+0xac box max x, y, z; +0xb8 linear drag (car 0.02, props 1).
State, car: matrix +0, angular momentum in body axes +0x4e0, angular velocity **in body axes** +0x530, `I^-1` +0x300 (called "world" by the exe, but W = M*(Iinv*M)^T = the **body-axes** inverse inertia up to rounding; sections 5 to 7 multiply world vectors by it, sic), position +0x580, velocity +0x5d0, acceleration +0x620, force +0x490, torque +0x440. Others: +0, +0x160, +0x170, +0x100, +0x180, +0x190, +0x1a0, +0x150, +0x140.
Slot = 0x8ecf88 + slot*0x31c: +0x10 [i] placed spheres (x, y, z, r); +0x1f0 body; +0x220 model id; +0x224 lap fraction; +0x228 lap fraction (list); +0x234 forward speed; +0x2a0 body record; +0x2c0 mass list; +0x2c4 sphere list;
+0x2c8 spheres placed; +0x2d0 wall hit; +0x2d4 car hit; +0x2d8 body on ground; +0x2f4 impact-sound cooldown (counts down in 0x4dd3e0, once per tick).
Contact point: see car-tyres-suspension.md section 3.

### 3.2 Collision spheres (`:COLLISION_SPHERE x y z r` in BODYDATA.DAT)
The file lists **only the +x half** of the car. Every sphere is tested twice: at x and at **-x** (`centre + right*(-2*x)`): in the pair test always (also when x = 0: the same sphere counts twice), in the first contact of props only when x != 0. World centre = pos + M*(x, y, z)*scale; the
position is relative to the car origin (not the CG). **In the pair test (section 7) the x of the mirror step is the file's x, not multiplied by the body's scale** (0x503c97, 0x503d2c). Cars have scale 1; an awake prop with scale 0.1 gets its second sphere at
`+0.1*x - 2*x`: a cone of FLORB (file x 1.25, scale 0.1007) has real spheres at x = +0.13 and ghost spheres 2.37 m to its left, which push cars. First contact (8.2) uses the scaled x for both bodies. A body without spheres uses the ones of its INHERIT_TYPE ancestor (0x51e7e0, and 0x51e7c0 for the masses). Example VISOS: (0.33,0.26,1.71,0.7) (0.30,0.36,0.70,0.7) (0.10,0.41,-0.22,1.01)
(0.26,0.50,-0.83,0.78) (0.29,0.36,-1.67,0.71). `R` = bounding radius of the car model (0x43f2b0: model +0x48).

### 3.3 Box and the 10 body points
Box = bounding box of the model (min, max). lo = max(box min y, **0.34**). Points (x, y, z), index in the point array:
4 (minx, lo, maxz), 5 (maxx, lo, maxz), 6 (minx, lo, 0), 7 (maxx, lo, 0), 8 (minx, lo, minz), 9 (maxx, lo, minz), 10 (minx, maxy, maxz), 11 (maxx, maxy, maxz), 12 (minx, maxy, minz), 13 (maxx, maxy, minz).
Restitution 0 for all; friction 0 for 4..9, **0.005** for 10..13. (Wheels 0..3: restitution 0.3, friction 0; neither is used by the tyre code.)
(car-tyres-suspension.md section 1 adds the setup's CAR_GROUND_CLEARANCE to the y of 4..9; it is 0 in the snapshot cars: y = 0.34.)

### 3.4 Walls in the track files
`3dobjdb.BIN`: each root has a list of 28-byte **boundary** records (the Rust parser's `boundaries`): `u32 type, f32 x, f32 z, f32 dx, f32 dz, f32 length, f32 1/length`. (dx, dz) is a unit vector, the wall runs from (x, z) to
(x + dx*length, z + dz*length), infinitely high. **Normal = (-dz, 0, dx)**; only that side blocks. `type` indexes bininfo table 8 (DEFAULT, METAL, STONE, WOOD, HEDGE).

The root `<TRACK>_CUT_UP` lists the sectors in its secondary records (32 bytes: `u32 shape, u32 link, f32 cx, f32 size, f32 cz, ...`); records with link 0xffff are the cells of the track. The loader (0x45e800) builds a grid: cell size = last non-zero `size` (64),
x0 = min cx - size/2, z0 = min cz - size/2, nx, nz = trunc((max - min)/size) + 1. ix = trunc((x - x0)/size), iz likewise; outside -> nothing (truncation: up to one cell below x0 or z0 still counts as cell 0).
**The walls of a cell are the boundary records of that cell's shape.** Neighbouring cells repeat the walls they share, in their own order. A query (0x45e560(x, z)) returns the list of exactly one cell.
The boundary records of the `_CUT_UP` root itself (3 to 9 per track) are **not walls**: they go to a separate table (0x8957cc) read only by the renderer (0x466a80). Example JAPBR: 1592 records in cells + 9 in JAPBF_CUT_UP. Totals per track: run `collision_boundaries.py`.

### 3.5 Ground mesh
Parts of the cell mesh whose flag word has bit 0x200 (byte 1 & 2) are ground. Per cell a quadtree is built at load (0x463300..0x463c10): root box = model box in x, z; triangles = strip triples without equal indices;
a triangle goes to every child quadrant it overlaps (rejection only when all 3 vertices lie strictly outside the same side of the box), stops at depth 5 (root = 0), or when it overlaps all 4 quadrants and at least 5 of the 16 grandchildren;
each node's list is LIFO (last inserted first). Parts, strips and triangles are inserted in file order. Quadrant bit 0 = lower x half, bit 1 = lower z half; middle = S((min+max)*0.5); the query goes to the lower half when x < middle.
Query 0x4676b0(x, y, z) -> height, normal, triangle. **y is ignored**: result = first triangle found whose xz projection contains the point (edge tests >= 0 with the strip's winding, the odd triangles of each strip turned round, so only upward-facing triangles). Coordinates are relative to the cell's position. Search order: the cell of (x, z); then the neighbour across the nearer x or z cell border (x first if |distance from centre in z| < that in x), the diagonal one, the other one; inside a cell first the
triangle of the previous query of the same contact point (cache +0xf8), **if it belongs to that cell**, then from the quadtree root downwards. Height from the plane through the first vertex: `y = y0 + ((x0-x)*nx + (z0-z)*nz)/ny`,
n = norm(cross(v0-v2, v1-v0)), odd triangles norm(cross(v1-v2, v0-v1)) (order of the factors matters for the last bit). No triangle: returns 0 with the last height and normal **of the cache**, and forgets the cached triangle (cache: +4 cell, +8 part, +0xc colours, +0x10 strip, +0x14 vertices, +0x18 index, +0x1c x, +0x20 z, +0x24 height, +0x28 normal).
Vertex colour at the place of the last hit: 0x466f20 (`Geometry::colour` in `track/ground.rs`; bytes 128..255 count as 127..254; white if bit 0 of the mesh flags is clear).
Material word 0x466ed0: texture << 16 | 0x4101; the texture index counts the records of `textures.DXT`, whose names choose the surface.
Checked: at (-896.4, 262.6) on JAPBR the answer is -14.201827 for y = -500, -14 and 500. In 18000 random queries no point lay in the meshes of two cells, so the neighbour order did not matter there.

## 4. Ground under a point (0x5068a0, 0x506d60)
As in car-tyres-suspension.md section 4 (`contact_query`, `resample` in the port, bit-exact), with these corrections and additions:
- The height query ignores y (there is no "highest triangle below y + 11"; the +11 value is passed but never read).
- p1 is pulled to 0.01 m in front of the **nearest** wall that crosses the segment new position -> **old p1**; p2 to 0.05 m in front of every wall that crosses p2 -> p1, in list order, each test using the already moved p2. Walls come from the cell of the new position, respectively of p2.
- A miss at p1 or p2 gives that probe the **cached normal** (that of the last query of the point that found ground) and the point's own height; p1 of a prop keeps its computed height. A prop is put to (0, 9000, 0) at once, so its other corners of the same substep are queried there.
- Bodies other than cars: p1 = position - dir*0.1 (the old direction), no walls; the velocity of the point, which turns the probe, is `V + cross(offset from the body ORIGIN, angular velocity in BODY axes)` (sic, 0x5068bf).
- Points 6 and 7 are off (no contact) while forward speed > 25 m/s. Points 10..13 are off while dot(car up, ground normal of wheel (i - 10)) > 0.92. A point coming back restarts with e4 = 0.5, e8 = 0.25, f4 = 2, p2 = position + 0.25*forward, p1 = p2 - 0.25*forward, both at the ground height under p2 (`probe_restart`).
- No ground (cars; props see 8.3): contact height = the point's own height (a car outside the mesh does not fall through anything; it rides at its height). On a restart without ground the point is switched off with normal (0,1,0).

## 5. Body points of a car on the ground (0x502760, first part; `body_points`)
1. For i = 4..13 in use: d = dot(pos + offset - ground, n). Touching if d < 0. Remember the deepest.
2. If any: pos -= n_deepest * d_deepest, once.
3. For each touching point in order (0x503400): vn = dot(V + cross(offset - cg_world, w), n); if vn < 0: j = -(1 + 0)*vn / (1/m + dot(cross(I^-1*cross(arm, n), arm), n)); V += j*n/m; L += M^T*cross(j*n, arm); w_new = I^-1*L (cars: written to stages 0 to 3 of the state block, 0x503690; so do the walls).
   Then acceleration (+0x620): remove its component into the ground.
4. If friction > 0 (only 10..13): v = V + cross(offset, w) (arm from the origin, sic), tangential part, force = -0.005 * v_t * m/dt at the point (offset); mark the point touching, slot +0x2d8 = 1.
So lying on its roof a car slides nearly without friction; the lower points never brake it.

## 6. Car against walls (0x504ff0, 0x505440, 0x505340, 0x505560; `car_walls`, `wall_test`, `wall_hit`)
For each segment of the cell that contains the car **origin** (one cell, no neighbours):
1. Broad test with a sphere at the car origin, radius 1.5*R. On a hit set contact flag 0x20 (section 10).
2. For each sphere, first at +x, then at -x (positions latched when first needed in the substep; they are not moved by pushes): `wall_test`:
   with a = P0 - c, b = P1 - c: hit when -r < dot(a, n) < 0 and dot(a, d) < r and dot(b, d) > -r. Point = projection of c on the wall line. (Centre behind the wall: no contact. No rounded ends: the wall is extended by r at both ends.)
3. Response, for every hitting sphere, immediately (no "deepest", no iterations):
```
pos.xz += (n*r + point - c) * 1.001                      // point.y := pos.y first; y unchanged
arm = (point.x - pos.x, cg_local.y, point.z - pos.z)     // new pos; y is the body-space CG height
v = V + cross(arm, w);  vn = dot(v, n);  stop unless |v| > 0 and vn < 0
j = clamp(-(1 + 0)*vn / (dot(cross(I^-1*cross(arm, n), arm), n) + 1/m), 0, 50000)        // no restitution
l = (M^T*arm - cg_local) * (0, 0.5, 0.1);  if l.z < 0: l.z *= 0.5       // 0x594934, 38, 3c, 40
V += j*n/m;  L += M^T*cross(j*n, M*l);  w_new = I^-1*L      // the turning moment is strongly reduced
if no wheel touches the ground: V.y = min(V.y, 0)
t = (-n.z, 0, n.x);  s = dot(t, V)
F = 40 + 960*|s*0.01|;  if slot.wall_hit == 0: F *= 2       // 0x594944 = 40, 0x594948 = 1000, not clamped
force += t * (-sign(s) * F/dt)  at  cg_world - 2*forward     // sign(0) = +1; a pull at a point 2 m behind the CG
slot.wall_hit = 1
```
   `wall_hit` is cleared once per tick, so the first wall contact of a tick brakes twice as hard. F is a momentum in kg m/s per contact, independent of j and mass: at 40 m/s 424 (848), i.e. about 0.16 m/s for 2660 kg, for each touching sphere and segment.
4. Effects: 0x508010 (section 9) for each response call. A wall behaves the same for every type; the type only selects sparks.

## 7. Two bodies (0x503830, 0x503ff0, 0x504370, 0x504830; `pair`, `separate`, `collide`)
Skip bodies with +0x03 = 0. All writers (0x5016b0): Overtake clears it on an opponent when it has been passed (0x4f3275) and sets it when the car is put back in front (0x4f3565); Relay clears it on the waiting partner car (0x4f4d68) and sets it at the hand-over
(0x4f4e97). Everything else keeps 1; such a car still hits walls and wakes props. Network games can switch car-car contacts off (0x431e80(net, 3) = 0 -> cars pass through each other). A car of control type 3 (only set by 0x4928c0: a remote car of a network game) uses the pose of its recorded frame (entity +0xc4: matrix +0x10, position +0x40) instead of the physics pose during the test. 0x503830 tests A against a whole list: A borrows that pose once for all of the list, so what one contact
moves of A is still there for the next B, and is thrown away at the end; B borrows and returns it for each test. (Compared on groups of 2 to 4 bodies with remote cars, bodies that may not collide and contacts switched off: 0 bits differ on SPRING, JAPAF, ENGBR, PACCF.)
1. If |posA - posB|^2 >= (RA + RB)^2 (radius 1*R, no factor): nothing. Else contact flag 0x2000 on both, with the distance to the other's sphere.
2. If A is a car: x = dot(posB - posA, A.right). If maxxA + maxxB < x: A's -x spheres are skipped. Else if minxA + minxB > x: A's +x spheres are skipped.
3. For each sphere a of A, for each sphere b of B, in this order: [a+, b+], [a+, b-] (unless + skipped), [a-, b-], [a-, b+] (unless - skipped). Overlap test |cb - ca|^2 <= (ra + rb)^2; n = unit(cb - ca), depth = ra + rb - distance, contact = ca + n*ra. Mirror step: see 3.2.
   Every overlap is resolved at once (0x503ff0), then both bodies' spheres are placed again. Several sphere pairs of one car pair are resolved in the same substep.
4. **Separation** 0x504370. "Light" rule: a car meeting a non-car of mass < 2000 kg is not moved. push = n*(depth*0.5 + 1e-6) for both; or n*(depth + 2e-6) for the only movable one, and also when one side is a fixed object.
   wa = |dot(n, velocity of A at the contact)|, wb likewise; if wa + wb != 0: A gets wa/(wa + wb) of its push, B wb/(wa + wb). posA -= .., posB += ... (So two cars are separated by about **half** the depth per contact.)
5. **Impulse** 0x504830. ra = contact - posA - cgA, rb from B's new position; vn = dot(vA - vB, n) (A approaching when > 0); stop unless vn > 0.
```
M = 1/(1/mA + 1/mB + kA + kB),  k = dot(cross(I^-1*cross(r, n), r), n)
J = -(1 + 0.05)*vn*M;   J = sign(J) * 40000*(1 - exp(-|J|/40000))          // 0x594a2c, 0x594a30 = 0.05; 0x594950 = 40000
for each side that is a car: J.y *= 0.2;  r scaled per WORLD axis: AI car (0.8, 0.2, 1.0), any other car (0.3, 0.2, 0.2)       // 0x59491c.., 0x594928..
force A += n*J/dt at cgA + r;  force B -= the same with B's r        (light rule: the car gets none)
```
   Both sides use the unscaled r for k. A human's car is thus turned much less by a hit than an AI car.
6. Sound, rumble, messages 0x507c40 (section 9). Sparks if a body is a prop whose material is SPARKABLE (never for two cars).
   When A is an awake prop and B a car, the squared distance of the two origins is also kept as the minimum of the tick in the prop (entity data +0xb4, FLT_MAX at every substep start): section 8.4 needs it.

## 8. Props (cones, barrels, signs, fences, boats)
### 8.1 Where they come from
Root `<TRACK>_OBJECTS`: every secondary record whose link word is **not** 0xfffc..0xffff is a movable prop: link = index into bininfo table 6 (sceneLinkTypes): RUBBER, WOOD, PLASTIC, CONES, ... (0xffff plain scenery, 0xfffc scenery proxies, 0xfffd particles, 0xfffe animated).
Counts: BAYAF 8, ENGAF/R 30, ENGBF 34, ENGBR 43, ENGCF/R 10, FLORA 26, FLORB 64, FLORC 32, JAPAF 64, JAPAR 43, PACAF/R 13, PACCF/R 17, SPRING 48, SPRING2 26, THOCKEN 15, THOCKEN2 45, THOCKEN3 31, TMONZA/2 12, TROCK 51, TROCK2 19, TSEBRING/2 97, TSILVER/2 51, TSILVER3 55, TSPRING/2 48, TSPRING3 52, the other 90 tracks 0 (props in play as the running game had them, `sim-collision_tracks.py`). A shape with children linked `FRAGMENT` (BREAKABLE_BOX, FENCE2, HAZARD, POST, ...) becomes one prop per
fragment, a parent and its children (counts above are shapes; PACAF has 24 props in play, 3 objects of 4, 4 and 6 parts; PACCF 17 single tyre stacks). The link names that occur in the shipped tracks are RUBBER (BAYAF, ENG*, FLOR*, PACAF/R, SPRING, SPRING2), PLASTIC (JAPAF/R), WOOD (PACAF/R, PACCF/R), CONES (SPRING), FRAGMENT (PACAF/R, PACCF/R); none is `_RESETTABLE`. Game modes add their own (gates and cones, modes specs): 0x4da7a0, 0x525f60.
Material (MATDATA.DAT) by the link name, or name + `_RESETTABLE` (entity flag +0xa8 bit 1; also set for the props of 0x4da7a0); unknown names (PLASTIC, CONES) -> WOOD; mode cones RUBBER. MASS_SCALING_FACTOR: WOOD 0.5, STONE 5, RUBBER 0.25, METAL 1.75, IMMOVEABLE 10000; SPARKABLE (+0x14): STONE, METAL, IMMOVEABLE; MOVEABLE (+0x15): all but IMMOVEABLE.
Body record (masses and spheres): among BODYDATA types with `GENERIC_BODY_FLAG 1` (BIG_BOAT, SMALL_BOAT, BONUS, FENCE_PANEL, HORIZONTAL_FENCE, VERTICAL_FENCE, TYRE_STACK, TYRE_SINGLE, TEST_TOWER_LEG, TEST_TOWER_TOP, SPHERE, CYLINDER, RECTANGLE_Y, RECTANGLE_X, CUBE, CONE, in memory order) the one whose DIMENSIONS have the most
similar **proportions** (0x51e8a0; `body_record`, 2000 random boxes equal): with ex, ey, ez the extents of the model box and dx, dy, dz of the record, q(a, b) = min(a, b)/max(a, b): minimise 1 - q(ex/ez, dx/dz) * q(ex/ey, dx/dy) * q(ez/ey, dz/dy); first minimum wins.
Scale = (ex/dx, ey/dy, ez/dz), radius scale = their mean. "Memory order" is the reverse of the file order. The result is often surprising: the road cones of FLORB (0.503 x 0.775 x 0.507 m) get TEST_TOWER_TOP, scale (0.10068, 0.11481, 0.10133, 0.10561), so 16000 kg * 0.10561 * 0.25 = **422 kg**;
the barrels of SPRING (0.932 x 1.118 x 0.939) get CYLINDER, scale (0.46624, 0.44732, 0.46926, 0.46094), 73.7 kg; its 1.5 x 1 x 0.605 boxes TEST_TOWER_TOP, scale (0.3, 0.14815, 0.12105, 0.18973), 759 kg.
Mass = sum of MASS values * material factor * record +0x48 (1); positions scaled. (For cars the MASS line of kind 1 is replaced by the setup's MASS.) Props start at their file pose; a race restart destroys and creates them again (0x4da670 restores the scene nodes, 0x4da3a0 creates). Entity data: +0x14 matrix, +0x44 position, +0x54 velocity, +0x68 lap fraction, +0x78 body or 0, +0xa8 flags (1 in play, 2 resettable, 4 touched),
+0xac upkeep timer, +0xb4 least squared distance to a car, +0xbc scale, +0x11c model, +0x120 scene node (+0x70 bit 0 = drawn), +0x124 body record, +0x128 material, +0x12c link to the track file (0 for mode props).
The 10 **lap segments** (0x8db7a0) are not tenths of a lap: the props are sorted by lap fraction and cut into 10 groups of equal number (0x4eaec0, C library sort 0x534858, so the order of equal ones is that of its quicksort); a segment ends at the last prop before the cut. With at most 10 props the segments stay as they are and the props go by 0x4eae10.
The ends 0x592250 are tenths only when the game starts: 0x4eaec0 writes them and 0x4ead10 makes the segments of **the next race** from them, so a track with few props has the segments of the last track with more than 10.
A prop of a track gets the lap fraction of the prop created before it in +0x64 (total progress), sic. The pose of a fragment is the 4x4 product (0x42c880) of its pose in the object and that of the object.
### 8.2 First contact (0x505a00 -> 0x5060e0, once per tick after the substeps)
`first_contact` in `collision_props.py`. For every active body (cars **and awake props**: a rolling cone wakes others), every prop in the lap segments -1, 0, +1 (wrapping) around it that has no body yet and is in play: if (R_car + R_prop)^2 >= distance^2 (R of the prop's model, unscaled), test all sphere pairs, prop sphere first: [p+, c+]; [p-, c+] if x_prop != 0; [p+, c-] if both x != 0; [p+, c-] again if x_car != 0. (So [p-, c-] is never tested and [p+, c-] counts twice, sic; spheres are not re-placed in between, c- is `c+ - 2*x*scale*right`.) On every overlap, in this order: prop flag |= 4 ("touched", read by the modes); then
- |dot(n, car velocity at the contact)| > 0.25 m/s, or depth > 0.03 (0.25, 0.03: 0x57be5c, 0x57be60; no lower bound otherwise): if MOVEABLE, take a dynamic body for the prop, type 2, and wake **some, not all**, of the other parts of its object (below).
- Then `separate` and `collide` with A = the prop's body (NULL = immovable when IMMOVEABLE or not activated), B = car, dt = substep. Contact arm and separation use the prop's resting position, also for the second and later hits. Once a light prop has its body the car is not affected at all; **before that (a slow touch) even a cone is an immovable object and pushes the car back**.
- The new body has V = 0, angular momentum 0, forces 0, but its latched w (+0x8c), priority and probe value +0xf4 are what the pool body last had (0 the first time), sic. The impulse stays in the force accumulator until substep 0 of the next tick.
- **No sound, rumble, spark or message comes from here** (0x507c40 is not called). They come from the pair test of the following substeps, where the prop is usually A because it was put at the list head.
Multi-part objects (0x506385..0x506513; `woken` in `collision_fragments.py`, 56 pairs of hits equal). Children are in list order, the last created first. After waking the hit part h: `n = first child of h, else parent of h; while n: touched; if n sleeps: wake it (no impulse) and take n out of its parent's children;
n = next sibling of n if n still has a parent and a next sibling, else first child of n`. So a hit on the parent wakes it and its first child; a hit on the first child also its parent and the second child; a hit on any other child also the parent and the first child. The rest stands (even floating) until it is hit itself.
Pool of 20 dynamic prop bodies (0x8f2490; 0x50afe0). There is no test whether one is unused: in order of the pool (without the body that hits) the first one handed out more than 0 s ago (times 0x8f24e0) with priority (+0x18) < 2 is taken, else the last one with the smallest priority/age^2 (FLT_MAX at age 0). So an awake prop can lose its body while others are unused; its prop stays where it is as a prop at rest (0x50b0f0). A body freed by 0x50b0f0 is the next one handed out (`[0x594a54]`). The ages are differences of the program's game time, whose rounding grows with it: the same race can choose another body later in a session (seen live). Priority = 0.5*|I_body^-1 * w| + 0.5*m*|V| + max(0, m*lowest corner height*9.81) (0x5013e0; first power of the speeds, sic).
### 8.3 Motion (8 box corners: (minx|maxx, miny, maxz), (.., miny, minz), (.., maxy, maxz), (.., maxy, minz), left first)
- **Every prop is type 2 (cube)**: only 0x5060e0 and the pool creation 0x50af50 make non-car bodies, both with type 2. Corner restitution 0.01, friction 0.6, also for cones. (Code for types 1, 3, 4 exists but is dead: type 1 0.2 and 0.02, type 4 0.5 and 0.3.) The box is the model box, unscaled. Linear drag force -1*m*V, angular -1*m*w (latched w). Gravity 12.753.
- 0x501b50: all corners on; if at least one touched in the last substep, count per box face the corners that touch, or whose height above the ground (both of the previous substep's query, new pose) is < 0.5 * e, e = the **smallest** extent of the box (only if e > 0.1); the first face with >= 3 switches off the 4 corners of the opposite face. Faces (corner ids): 0: 0 1 4 5, 1: 0 1 2 3, 2: 2 3 6 7, 3: 4 5 6 7, 4: 0 2 4 6, 5: 1 3 5 7; opposite 0-2, 1-3, 4-5.
- 0x5023d0 (`box_points`): like section 5 (deepest push once, then per touching corner the impulse, j = -(1 + 0.01)*vn/(1/m + k), and the friction force -0.6 * v_t * **0.25** * m/dt at the corner; v_t from the new V and the latched w, arm from the CG). Every touching corner counts, also when it separates.
- Integration 0x4ff7d0 (`step`; physics-core.md 6.1).
- In both ground responses the test is vn <= 0, and in the distance `pos + offset - ground` only the sum for x is not stored.
- No ground under a point: position (0, 9000, 0), not drawn (0x4da330 with EDX = 0: the flag "in play" stays), upkeep timer 0, so the next tick puts the body to rest there.
### 8.4 Upkeep: rest, reset, removal (0x4d9de0, every prop in play, once per tick after the physics; `upkeep`)
An awake prop first follows the track line (0x4d2770, with the pose of the **previous** tick and its stored node), then takes pose and velocity of its body and writes +0x224, +0x228 (its list) and +0x208 of the slot.
timer = clamp(timer - tick, 0, 10000); nothing more while it is > 0. All timers start at 0 when the race is loaded, so **all props are looked at in the same tick, every 5 s**: timer = 5, then
1. Awake and priority*10 / (least squared distance to a car it was paired with in this tick's last substep; FLT_MAX if none) < 2.75: the body is freed, the prop stays at rest exactly where it is, **even in mid-air**. It can be hit again.
2. If touched or still awake, and linked to the track file, and **no car of the race (AI included) is within 100 m** (min(distance^2, ((u of the car - u of the prop **at the start**, +0xb8) * track length)^2) < 10000 counts as near; no wrap at the line):
   resettable: flag 4 cleared, back to its start pose, body freed. Not resettable (all props of the shipped tracks): **taken out of play for the rest of the race** (flag 1 cleared, no contact any more), body freed; no longer drawn if any of |rot(M, (dx, dy, dz)).y|, |rot(M, (-dx, dy, dz)).y|, |rot(M, (dx, dy, -dz)).y| > 0.3
   (d = the unscaled DIMENSIONS of its body record), else it stays drawn as scenery where it was.
Mode props have no link: only step 1 applies, the mode itself resets them.
Live (`collision_live_props.py`, FLORB cone at (-245.035, 12.136, -687.278), car 20 m/s): awake at the first overlap, V (48.1, -8.8, 6.9) one tick later, rolls out near (-228.43, 13.19, -690.47) with a residual priority of about 35 to 50 (it never comes fully to rest by itself), freed at the 5 s tick
(504/17.8^2 = 1.6), removed and hidden at the next 5 s tick after the car was put 433 m away.

## 9. Effects of hits
v = |dot(n, VA) - dot(n, VB)| (linear velocities, after the response) or |dot(n, V)| for a wall. Random picks use the game generator (race-flow.md).

| hit | condition | sound id (0x493f80 at the contact) | volume | cooldown |
|---|---|---|---|---|
| car-car, both kind 4, cooldown of A = 0 | v < 3 | 14 + rnd%2 | clamp(v/3, 0, 1) | A: 0.5 s |
| | 3 <= v < 10 | 16 + rnd%2 | clamp(v/10, 0.8, 1) | 0.5 s |
| | v >= 10 | 12 + rnd%2 | 1 | 0.5 s |
| wall, **human car only**, cooldown 0 | v < 1 | 14 + rnd%2 | v | 0.5 s |
| | 1 <= v < 3 | 16 + rnd%2 | clamp(v/3, 0.8, 1) | 0.5 s |
| | v >= 3 | 12 + rnd%2 | 1 | 0.5 s |
| prop body = A, human car = B, cooldown of the car 0 | | 9 + rnd%3 | clamp(v/10, 0, 1) | car: 0.2 s |

The cooldown is that of A in a car pair, and only A's is set; A's slot also gets the car-hit mark +0x2d4 (whenever A is a car, whatever B is). A prop pair makes a noise only when the prop is A: with the car as A (prop in the next lap list, or behind it in the same one) the contact is silent and sends no message.
Car and wall rows, cooldown, rumble, messages and the spark condition confirmed by calling 0x507c40 and 0x508010 (`collision_effects.py`).

(The volume of the hard class is v/17 (cars) or v/5 (wall), but the branch is inverted and always gives 1.) Rumble for the human when its speed > 2 m/s and the replay mode is not 3, only together with a sound (inside the same cooldown): car-car and prop 1 (v < 3), 2 (v < 10), 3; wall 1 (v < 1), 2 (v < 3), 3. A wheel pushed more than 0.035 m beyond its travel limit: rumble 10, cooldown 0.5 s (0x5082e0, only when the race record's +0x6c is 1 or 6).
Sparks 0x46bd50(contact, car up, velocity, ground point of point 0, dt) at a wall for the **human car only** and only for METAL (2) and STONE (5) segments, at every response, without cooldown; 0x465300 maps the name: DEFAULT 1, METAL 2, WOOD 3, HEDGE 4, STONE 5, unknown 1. Speed 15 m/s is the threshold, count min(30, speed - 15).
For bodies: 0.8*velocity of B.
Messages to the gameplay entity: 9 (car, car) for each car-car contact in which one is the human, without cooldown; 0xb (car, prop, v) human (B) + prop body (A), every contact, without cooldown; 0xa (car, bonus) from 0x506520.

## 10. Contact flags for the AI (0x5079b0, body +0x20, +0x24, +0x28)
0x5079b0(body, from, to, r, cosine, base): dir = unit(to - from); c = dot(dir, forward), q = dot(dir, right); d = |to - from| - r - e:
c > 0.707: bit = base, e = (1 - c)*maxx + c*maxz; c < -0.707: base*2, e = (1 + c)*maxx + c*minz; else q > 0: base*8, e = (1 - q)*maxz + q*maxx; else base*4, e = (1 + q)*maxz + q*minx (min values are negative, so e > 0). flags |= bit; +0x28 = max(0, min(+0x28, d)); +0x24 = cosine.
base 0x2: a sphere hit a wall (r 0, cosine = dot(forward, n)); 0x20: wall within 1.5*R; 0x200: hit another body; 0x2000: other body within R + R (r = its R). The flags live for one tick.

## 11. Automatic reset of an overturned car (0x50cd90, every car, once per tick, substep 0)
Condition: at most 2 of the 4 wheels touch, |forward speed| < 5 m/s and |roll| > 20 degrees, roll = atan2(-right.y, up.y).
- True and no fader running: start fader type 1 (0x4f7310) on the car's opacity (entity data +0x74): 5 s / 5 = value moves 1.0 per second between 1.0 and 0.2, starting at 1.0; 5 turning points; opacity = 0.5*(1 + cos((value - 1)*pi)). The car blinks 1 -> 0.095 -> 1 -> 0.095 -> 1 in **3.2 s**.
- False while it runs: fader cancelled, opacity 1, the time starts from the beginning next time.
- After 3.2 s: 0x5127b0 places the car (0x512810 -> 0x50b1f0 model_place) at its current lap fraction (slot +0x224), lateral offset 0 of the racing line, facing along the line, speed 0, model reset (gear 1, engine state 0); then opacity 0 -> 1 linearly in 0.75 s (fader type 2). Controls are never locked.

Live run (`collision_live_reset.py`, human car put on its roof at speed 0): blink minima 0.10 at 0.83 s and 2.43 s, placed between 3.20 and 3.34 s, from (-950.33, 431.09) to (-956.10, 427.51), about 0.5 m above the road, opacity 1 at 4.0 s.
There is no other rescue: no reset for a car stuck on a wall, driving backwards or off the road, and none by key.

## 12. Out of the world
Outside the cell grid or the mesh there is no wall and no ground triangle; contact height is then the point's own height (section 4), so the car keeps its height. Beyond +-99999 m or with NaN the guard of section 2 deactivates it.

## 13. Test vectors
`docs/original/collision-vectors.json`: `dt`; `wall[]`: {body, segments (x, z, dx, dz, length) of the cell, out}; `pair[]`: {a, b, out_a, out_b}; `points[]`: {body, points 4..13 (offset, ground, normal, mu), out}; `ground[]` heights and normals on the JAPB mesh.
A body has: type, ctrl, mass, inv_mass, radius (R), pos, rows, vel, w_latched, ang_mom, inv_inertia_world (rows), cg_world, cg_local, box_min, box_max, spheres (x, y, z, r; +x half), force, torque, wheel_touch, wall_hit. Out: pos, vel, ang_mom, ang_vel, force, torque (`ang_vel` is left over from an earlier case where the call did not write it). Compare bit for bit.
(The random states of this file set `w_latched` to the body-axes value; the live game has rot(M, w) there. As inputs they are consistent.)
Two by eye (JAPBR, dt = 1/60, car 0 = VISOS, 2660 kg):
wall pass, car 0 at (-352.5808, 930.6431), V (10.86771, 2.328673, 4.442564) -> pos (-352.4926, 928.3437), V (11.2189, 2.328673, -0.0996), force x -62033.6, z -2676.1 (friction only);
pair of cars 0 and 2, 10 sphere contacts: B moves from (-922.5306, 364.4660) to (-922.5468, 365.4060), A from (-921.9521, 361.3096) to (-921.8788, 360.8969).

**Port:** `rust/crates/fr3-sim/src/collision/`, `track/ground.rs`. Compared bit for bit, the whole world state each time, with
- `sim-collision_data.py` (emulator): single wall, pair and group calls; runs of 120 iterations of the physics alone with cars thrown into each other, into walls, into props and over the border of the mesh, with the sparks of the human's car; hits and upkeep of props with all 20
  bodies in use; 0x4eaec0. FLORB, PACAF, ALASBF, JAPBF, SPRING, JAPAF (RELAY), ENGBR (DRIVING_SKILLS, 151 props with the cones of the gates), PACCF (two players); cars from MODEL_T to CHAMP_CAR and SUPERCHIEF. Fresh data are compared with
  `COLLISION_DATA=PREFIX cargo test --release -p fr3-sim --test sim-collision -- --ignored`;
- `sim-collision_live.py` (the running game on the real processor, wheels turned as they were): the same scenes and cars on their roofs, then 420 whole ticks with AI, car model, faders and reset, on SPRING, JAPAF and PACCF; `COLLISION_LIVE=FILE` in the same way with `--test sim-collision_live`;
- `sim-collision_tracks.py` (the running game): grid, walls, mesh, quadtrees, surfaces, wall kinds, props, lap segments of **all 123 tracks** that the original can load, 25 to a session, so that the segments pass from track to track;
- `sim-collision_ground.py` (queries, surfaces and colours of eight tracks), `sim-collision_shapes.py` (box and radius of every shape of FLORB, PACAF and MISC).

The lower half of a wall's kind and the lowest byte of the texture word are handles that count the files loaded before; nothing depends on them.

Props and ground mesh: `scripts/reference/probes/collision_prop_vectors.py` (FLORB and SPRING: 6 first contacts, 2 tumbling props over 90 substeps, 16 ground queries each; `collision_prop_vectors.py OUT.json` writes JSON).

Fixed-point checks without data: saturation J(40000) = 25284.82, J(1e9) = 40000; wall friction F(s = 0) = 80 first, 40 after; F(50) = 1040, 520.

## 14. Not determined
- Which sample belongs to each sound id: `audio-effects.md`. The motion of sparks: `effects.md`.
- `_RESETTABLE` materials: no track uses the ending (all props of the 123 tracks have flag 2 clear); the name rule was read, the reset itself run with the flag set by hand.
- A prop or body with a lap fraction of 0.999999 or more has no segment. When the body of such a prop is freed the original writes behind a null pointer (0x4edcb0); the port leaves the prop in its segment (`deviations.md`).
