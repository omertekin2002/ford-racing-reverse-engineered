# Cameras, mountings and the director

Evidence: machine code of `game/fr3.exe` (addresses below), emulation of it on `snap_race0` (`scripts/reference/probes/camera_port.py`: a Python port that matches the original to
1e-4 over 120 ticks), live runs (`camera_live.py`), emulated key handlers (`camera_cycle.py`), model files (`camera_records.py`). Vectors: `scripts/reference/probes/camera_vectors.json`.
**Port:** `rust/crates/fr3-sim/src/camera/`, equal bit for bit to the original's directors in some 22,000 ticks (`sim-camera_data.py`, section 11); its code is the exact form of the formulas below.
Live tick-by-tick checks: `camera_check_live.py N OUTDIR drive,walls,sphere,bonnet,elim,replay` (real drives, F2, elimination); `camera_transition.py SNAPSHOT` (RELAY transition, TV candidate lists).
The car-select / showroom turntable is in `ui-race-setup.md` ("View") and `ui-career.md`; the free camera and FOV at other screen shapes in `addons-plugin.md`; the HUD per camera group in `hud.md` §3.

## 1. Conventions

- Left-handed, +y up, metres, seconds. A matrix is three rows of 4 floats: row 0 = right (X), row 1 = up (Y), row 2 = forward (Z), row 3 = position; `rot(o) = o.x*X + o.y*Y + o.z*Z` (0x42c510). All stored values are f32.
- `tick` = one update of the director (list 4 of the entity update, `race-flow.md` §3), once per simulation tick, **after** the cars. `dt` = tick_dt 0x8e3550. All damping below is explicit Euler per tick, so the result depends on the tick length: run it at the simulation tick, not per drawn frame. The plugin interpolates the camera matrix between ticks (`addons-plugin.md`).
- `ratio.x = (maxx-minx of the car model's box) / (maxx-minx of GENERIC_CAR's box)`, same for y and z. Boxes: 0x43e360(model) = {minx, maxx, miny, maxy, minz, maxz}. GENERIC_CAR is a shape of `3DDATA/MISC`: x -1.0656921..1.0656921, y 0.0244130..1.9454744, z -2.4152067..2.7914290.
- **C, car centre** (0x4e5040) = car position + rot((minx+maxx)/2, 0, (minz+maxz)/2) with the car's own box. Used by every camera below, never the bare position except where stated.

## 2. Objects

Director data (one per human player): +0 subject car, +8 first active camera (list 8: the primary first, then secondaries), +0x10 the camera before it (list 9: the way back from looking behind and from the hand-over), +0x18 first camera (list 7), +0x20 the subject before (list 10), +0x54 ELIMINATION only: {seconds out, 3.0}, +0x44/+0x48 TV mode on (post effects, §9), +0x58/+0x5c group of the running sequence / group after it, +0x60 subject after it, +0x64 plays done, +0x68 plays wanted (1),
+0x6c sequence running, +0x70 repeat for ever, +0x88 time since the last subject change, +0x94 = 5.0 lead distance, +0xa4 = 100.0 spring, +0xa8 = 3.6 damping (f32 3.5999999), +0xac.. subject score by position, +0xec TV camera chosen, +0xf0 TV mode, +0xf4 automatic subject, +0x104 player, +0x108 active, +0x110 always 0 (a hold flag nobody sets), +0x114 function to run at the next tick (all key handlers go through it; it holds one, so a second key before the tick replaces the first).
The game's list of directors begins with the one made last: with two players, player 2's director is updated first and draws its random numbers first.

Camera data: +0x0c subtype, +0x14 matrix (rows at +0x14, +0x24, +0x34, position +0x44), +0xa8 level (1 primary, 2 secondary), +0xac group, +0xb0 secondary's group, +0xb8 -> shake, +0xc0/+0xc4 re-initialise position / type data when the subject changes (1), +0xcc subject visible (1), +0xd0 duration, +0xd4 time since activation,
+0xd8/+0xdc zone on the track (lap fractions), +0xe4 .. +0xf0 type data, +0x10c FOV in degrees, +0x110 -> model camera record, +0x114 look-at point, +0x124 look-at offset, +0x134 name.
Mounting data (each camera has one): +0x44 position, +0x54 velocity (the car's), +0xa0 scale (1.0), +0xa4/+0xc8 table of per-car scales, +0xa8 .. +0xc4 type data, +0xbc -> shake, +0xcc offset.

Subtypes: 1 ARTIST_CAR, 2 ARTIST_TRACK, 3 BONNET, 4 CAR, 5 CHASE, 6 HILL_CLIMB, 7 INTRO_PROGRAMMED, 8 LOOK_AHEAD, 9 MIRROR, 0xa PLAN, 0xb SUBJECT_TRANSITION, 0xc REVERSE_BONNET, 0xd REVERSE_CHASE, 0xe TRACK.
Groups: 1 BONNET, 2 CHASE_HIGH, 3 CHASE_LOW, 4 DEBUG, 5 FINISH_LINE_REPLAY, 6 HILL_CLIMB, 7 INTRO, 8 LOOK_AHEAD, 9 MIRROR, 0xa OUTRO, 0xb REVERSE_BONNET, 0xc REVERSE_CHASE, 0xd SUBJECT_TRANSITION, 0xe the TV cameras fixed to the car, 0xf the TV cameras along the track (the exe's name table 0x5921dc says TUG_OF_WAR and TV_CAR for 0xe and 0xf: stale).

### 2.1 Camera list (0x4e3e60)

`cameras\cameras.dat` is read first, then the track model's cameras (subtype 2, group 0xf), then GENERIC_CAR's (subtype 1, group 0xe). Every camera is put at the **front** of the list. List order is therefore: car TV cameras (last record first), track TV cameras (last record first), then CAMERAS.DAT backwards:
GAMEBONNET, GAMECHASEA, GAMECHASEB, GAMECHASEC, GAMECHASED, Reverse Bonnet, Reverse Chase, Mirror, Look Ahead, Hill Climb, Subject Transition, Programmed Intro. `find(start, groups)` (0x4e2e30) = the first camera after `start` (or from the head), wrapping round, whose group is in the set.

### 2.2 CAMERAS.DAT values as used

`CAMERA_OFFSET` is the look-at point relative to C in car axes, **not** scaled. `MOUNTING_OFFSET` is the eye, scaled to the car (3.1). FOV is the horizontal angle at 4:3 in degrees: `vfov = 2 atan(0.75 tan(fov/2))` = 55.41 degrees for 70. Near plane `tan(0.4749913559302881) / tan(hfov/2)` = 0.7344 m at 70 degrees (0x5167a0, view +0x250), so it moves out with zoom (e.g. 4.19 m at FOV 14); far plane 4000 m (0x515f0a).

| camera | group | look-at offset | eye offset | type values |
|---|---|---|---|---|
| GAMECHASEA | 3 | 0, 1.4, 0 | 0, 3.0, -5.1 | speed 0.3, height speed 2.0, expansion max 4.5, multiplier 10, shrink 5 |
| GAMECHASEB | 2 | 0, 2.3, 0 | 0, 6.3, -8 | 0.7, 2.0, 1.25, 5, 5 |
| GAMECHASEC | 3 | 0, 1.5, 0 | 0, 3.8, -9.1 | 0.6, 2.0, 3.0, 4, 1 |
| GAMECHASED | 3 | 0, 1.4, 0 | 0, 3.0, -5.1 | 0.9, 1.0, 0.1, 0.1, 1 |
| GAMEBONNET | 1 | (not used) | 0, 1.5, -1.05 | binding MAX, z only; own car not drawn |
| Reverse Bonnet | 0xb | (not used) | 0, 1.4, 0.9 | binding MIN 0, 2, 6: no effect (3.3); own car not drawn |
| Reverse Chase | 0xc | 0, 1.6, 0.7 | 0, 3.1, 5.85 | rate 4.0, limit 1.7 |
| Programmed Intro | 7 | 0, 7, -5 | 0, 10, -20 | 3.0 s, 0.099 (look-at), 0.099 (eye) |

All have FOV 70. Mirror, Look Ahead, Hill Climb and Subject Transition are loaded and never shown in the shipped game: §8. The 34 per-car scales of GAMECHASEA are all 1.0 (0x4d95d0: exact name match, else 1.0). `CA_ALL.DAT` and `CA_DEBUG.DAT` are never opened (no reference to the names).
CA_VPORT.DAT: one player always gets 0,0,1,1. In split screen the STANDARD 4:3 rectangles are the upper half 0,0,1,0.5 (player 1) and the lower half 0,0.5,1,1.

## 3. Eye position (mounting update 0x4d7410)

Per tick, only for the first active camera: subtype function -> P; car walls (3.6); P stored; ground (3.7); shake (3.8). The stored P (after walls, ground and shake) is the input of the next tick. Then, except for subtypes 3 and 0xc, near cars fade (3.9).

### 3.1 Offset scaling (0x4d8460), k = mounting scale (1.0)

- Not chase: `off' = (off.x*ratio.x*k, off.y*ratio.y*k, off.z*ratio.z*k)`.
- Subtype 5 (chase): `L = |off|; d = (L + (gen.maxz - car.maxz) + width_car*L/width_gen) * 0.5 * k; off' = (off.x/L*d, off.y*ratio.y*k, off.z/L*d)`.

### 3.2 Chase (0x4d88f0; init 0x4d6990, 0x4d6b20)

    init (camera activated, or subject changed):  P = C + rot(off');  h = P.y - (C.y + off'.y);  e = 0
    tick:
      T = C + rot(off')
      d = clamp(dt, 0, 0.1)
      P += (T - P) * (speed * 2.332 * d)                       2.332 = f32 0x40153f7d
      r = car speed (+0xd4) / car top speed (+0xd8)
      e = (max*r - e) * dt * r * multiplier + e;  e -= dt*e*shrink;  e = max(e, 0)          (0x4d8c10, dt not clamped)
      P = C + normalise(P - C) * (|T - C| + e)
      H = C.y + off'.y                                         (unrotated height)
      h += (T.y - (H + h)) * d * height_speed
      P.y = H + h
      look-at = C + rot(CAMERA_OFFSET)

### 3.3 Bonnet and reverse bonnet (0x4d8620, 0x4d8750)

`P = C + rot(off')`, then for each axis whose binding flag is **exactly 1**: P += axis * (MAX: max of the car's box on that axis; MIN: min). GAMEBONNET has flags 0,0,1 and MAX: `P += Z * car.maxz`. Reverse Bonnet's flags are 0, 2, 6, so nothing is added.
View matrix: bonnet = the car's matrix unchanged (pitch and roll included). Reverse bonnet = X -> -X, Z -> -Z, Y kept. No spring, no lag, **no shake**: GAMEBONNET has `SHAKE 1, 0.0, 0.02, 0.8, 1.0` = enabled, multiplier 0.0, interval, amplitude, rate, and the multiplier is only ever set to 1 for the camera that is active when the director is created, which is never this one.

### 3.4 Reverse chase (0x4d8ca0; init 0x4d6cc0). Values rate = 4.0, limit = 1.7

    init: S = C + rot(off')
    tick: T = C + rot(off');  S += (T - S) * dt * rate
          a = clamp(dot(T - S, X), -limit, limit)
          P = C + normalise(T + X*a - C) * 5.85                 (5.85 = the unscaled z of the mounting offset)

### 3.5 Programmed intro (0x4d8f80 eye, 0x4d5330 look-at)

The eye starts at C + rot(off') and the look-at at C + rot(0, 7, -5). Every tick, with t = camera time, the *driving* camera is placed from scratch (init of 3.2, then one tick) and:

    eye     += (driving eye     - eye)     * (t / 3.0 * 0.099)      if t <= 3.0;   t before this tick's dt is added
    look-at += (driving look-at - look-at) * (t / 3.0 * 0.099)      if t <= 3.0;   t after it is added

The driving camera here is the first of group 2 if the player's setting is 2, else the first of group 3 (setting 1, bonnet, uses GAMECHASEA). The factor is per tick, not per second: at 60 Hz the camera has reached the car after about 2 s, at 30 Hz later.

### 3.6 Walls (0x4d7e40), subtypes 3 to 0xd

Walls = the wall list of the track cell that contains (P.x, P.z) (0x45e560; records of 0x1c bytes: +4 x0, +8 z0, +0xc dir x, +0x10 dir z, +0x14 length; see `collision.md`). In list order, take the **first** wall whose 2D segment meets the segment from the car *position* (not C) to P, both parameters in 0..1 inclusive (parallel: skipped).
Then P.x, P.z = the meeting point + 0.01 * n, n = normalise(z0 - z1, 0, -(x0 - x1)) with (x1, z1) the wall's end. Height unchanged, one wall only.
Live (JAPBF, looking back with the nose at a wall): the eye was cut to 0.61 .. 0.68 of its distance, 0.008 m off the line from the car position to P, height unchanged.

### 3.7 Ground (0x4d9560), subtypes 3 to 0xd

`P.y = max(P.y, ground height at P + 0.4)` (ground query 0x4676b0 from P). There is no other terrain, tree or building avoidance. It never acted in 1320 live ticks of JAPBF; in the emulator, with the car put below the road, it acted in 88 ticks (section 11). Off the ground mesh the height is that of the last query of the shared cache 0x897140.

### 3.8 Shake (0x4d7950 for mountings, 0x4d4a50 for the look-at point)

    if t > interval: s = rand() % 2; v = normalise(rand()*k, rand()*k, 0) * amplitude, k = 3.0518509e-5; to = v.x*X + v.y*Y of the camera; if s == 0: to = -to; t = 0
    t += dt;  cur += (to - cur) * dt * rate * multiplier;  add cur

rand = the game generator 0x592620. Order of the draws: sign, x, y. The camera's matrix is the one of the previous tick. The **look-at** shake is cleared when the camera is activated and its multiplier is set to 1 (0x4d2e00); the mounting shake is never cleared. In the shipped data the only shake that moves anything is the look-at shake of the TV cameras (interval 0.1, amplitude 0.8, rate 1, multiplier 1; 0x4d2a70), and it matters only for records with look-at = 1.
**GAMEBONNET's shake draws random numbers although it moves nothing**: 3 draws each time t > 0.02, i.e. on every second tick at 1/60 s (87 draws in 60 ticks, emulated), from the generator that the rest of the race uses. A rebuild that reproduces the random sequence (replays, AI) must draw them; the other driving cameras and Reverse Bonnet draw none.

### 3.9 Cars close to the camera fade (0x4d80a0 .. 0x4d81c0)

For every car (your own too), not with subtypes 3 and 0xc: D = distance from the eye to the car position, R = `CAR_CAMERA_COLLISION_SPHERE_RADIUS` of its CARDATA record (1.8 .. 3.0). If D <= R + 0.75: `alpha = clamp(D - R + 0.25, 0.2, 1)`, at most the car's own alpha (+0x74); stored per view at car +0x23c + 4*player. Drawn alpha = min(1, +0x74, +0x23c, +0x24c) (0x4de030). Reset to 1 by the car update each tick. The sphere is centred on the collision body's position, which equals the car position (+0x44) when the director runs (live, distance 0.0000 at 11 to 34 m/s).
(In `snap_race0` the bodies are 0.015 s ahead of the cars because the snapshot was taken inside a tick; do not take vectors for this from it.)

| D (R = 2.0) | <= 1.95 | 2.0 | 2.2 | 2.4 | 2.6 | >= 2.75 |
|---|---|---|---|---|---|---|
| alpha | 0.2 | 0.25 | 0.45 | 0.65 | 0.85 | 1 |

## 4. View direction (0x4d5000)

All other subtypes look from the eye to the look-at point: `z = normalise(target - eye); yaw = atan2(z.x, z.z); X = (cos yaw, 0, -sin yaw); Y = z cross X`, orthonormalised. **No roll**: only the bonnet cameras roll with the car.
Chase look-at has no smoothing at all: it is rigidly C + rot(0, 1.4, 0) and swings with the car's roll and pitch.

## 5. FOV in the race

70 for all driving cameras. Car physics (0x50cef0) writes the FOV of the active camera in every physics pass, as long as the car is under human control (control type 5; not frozen, not after END_RACE): 70, except after a good start (`car-drivetrain.md` §11): t = time since the start was judged (sum of the physics substeps, this pass included), p = clamp(4t, 0, 1) while t < 0.25, then 1 - clamp((t - 0.25) * q, 0, 1);
GOOD START: 70 + 30 p, q = 0.26666668 (back to 70 after 4.0 s); SUPER START: 70 + 50 p, q = 0.21052632 (after 5.0 s). It applies to the bonnet and look-back cameras too. Nothing depends on speed or boost.

## 6. Director: which camera

`activate(cam, store)` (0x4e5e90): nothing if cam is already the active one. Else cam becomes active, its time = 0, its mounting and look-at are initialised (no blend from the old camera: **every change is a hard cut**), and if `store` and group is 1..3 the group is saved as the profile's camera setting (0x4a1f70, not marking the profile changed).
A transition effect number (2) is set for groups 1, 2, 3 and 7, but the drawing routine 0x4292a0 ignores it.

Setting -> driving camera (0x4e5cc0): 1 -> GAMEBONNET, 2 -> GAMECHASEB, 3 -> GAMECHASEA (default 3). In flow type 3 (multiplayer) 2 gives group 3. As only the group is saved, a player who left the last race on GAMECHASEC or GAMECHASED starts the next one on GAMECHASEA.

### 6.1 Keys (while driving; the action runs at the start of the next director tick)

| action | player 1 key | player 2 key | pad | effect |
|---|---|---|---|---|
| CHANGE_VIEW (press) | Enter | 1 | button 3 (Y) | next camera |
| LOOK_BEHIND (hold) | Backspace | Tab | button 4 / 2 (per CTRLLERS record), X with the plugin | reverse camera while held |

- Next camera (0x4e3140): ignored while looking back. One player: next in list order of groups 1, 2, 3: **GAMECHASEA -> GAMECHASEB -> GAMECHASEC -> GAMECHASED -> GAMEBONNET -> GAMECHASEA** (live). Split screen: groups 1 and 3 only (A, C, D, bonnet). Also usable during the countdown. Ignored unless the player's car has control type 5 (0x4eba00), so not after END_RACE.
- Look behind (0x4eb970 -> 0x4e3080): press while not in group 0xb/0xc: from bonnet -> Reverse Bonnet, from any chase -> Reverse Chase, from others nothing. Release: back to the previous camera, which starts from its initial position (init of 3.2, no lag left). The HUD is hidden while held (`hud.md` §3).

### 6.2 Race start

Race state 6 (0x4eb700): sequence `Programmed Intro` once, then the driving camera of the setting. At the start of the first director tick on which camera time > 3.0 the driving camera is activated: 3.0 s of game time plus one tick; then the countdown starts (`race-flow.md` §6). Enter or pad button 0 ends the sequence at once (0x4e4a70). No flyby and no grid tour exists.
During the intro there is no HUD, the cars stand still and the engine idles. Live, JAPBF grid, camera time 0.033: eye (-1043.187, -24.823, 495.639), car (-1028.613, -29.827, 487.199); after the cut: eye (-1033.166, -28.333, 489.836).

### 6.3 Race end

Message END_RACE -> 0x4eb7a0: group 0xa OUTRO has no camera, so the first camera of group 0xf (first track camera) is activated for the same car, then **TV mode** is switched on for every director (0x4ebc00(1, 0)). The next tick picks the right camera for the car's place, so the cut from the driving view to the TV view is immediate and there is no finish pose, orbit or slow motion.
The race goes on behind the result screens with the AI driving the player's car, seen by the TV cameras, until the race is unloaded.

## 7. TV cameras (after the race, replay, demo)

### 7.1 Records in the models

`3dobjdb.BIN` ends with the camera records: u32 count, u32 name bytes, then per record u32 volume (index of a boundary group; ffffffff none), u32, u32 n, n name bytes, 22 u32 `w`: w[0] animation group (ffffffff none), w[1..14] -> record +0x1c.. +0x50, w[15..21] -> record +0 .. +0x18. (`NamedRecord` of `scene.rs`: identifier = volume, fields = w.)

| field | w | meaning |
|---|---|---|
| +0x00 .. +0x08 | 15..17 | position x, y, z (x is negated on use) |
| +0x0c .. +0x14 | 18..20 | rotation rx, ry, rz in degrees |
| +0x18 | 21 | focal length in mm, 36 mm film: `fov = 2 atan(18 / focal)`; 0 -> fov 0 |
| +0x20 | 2 | look-at: 1 = turn to the car, 0 = use the rotation |
| +0x24 | 3 | zoom: 1 = automatic FOV, 0 = the focal length |
| +0x3c, +0x40 | 9, 10 | min and max FOV in radians for zoom |

`M = Y180 * Rx(rx) * Ry(-ry) * Rz(-rz)`, position (-x, y, z), with (rows) Rx(a) = (1,0,0)(0,c,s)(0,-s,c), Ry(a) = (c,0,-s)(0,1,0)(s,0,c), Rz(a) = (c,s,0)(-s,c,0)(0,0,1), Y180 = diag(-1, 1, -1) (0x4380e0; the port matches 76 records at 5 times to 3e-5).

Animation: group = a set of curves; curve {u16 keys, u8 weighted, u8 channel}, channel 0..2 position, 3..5 rotation, 6 focal length; key = {time s, value, in x, in y, out x, out y}. Value at t (0x438030): before the first key the curve to the second key is continued backwards (0x437fa0 answers segment 0; it moves 38 cameras of FLORA, FLORC, JUNGC and SPRING, whose curves begin after time 0), after the last key its value; a key whose out x and out y are both 0 holds its value;
otherwise the cubic Hermite with slopes m0 = out y / out x of this key and m1 = in y / in x of the next. No camera in the game uses the weighted form. Duration = the last key's time. Animations do not loop.

A model root lists its cameras in `references`: pairs (index into bininfo's `cameras` names, record index). That name is the **role**: tracks have `CAMERA` or `CAR_<role>`; GENERIC_CAR (3DDATA/MISC, 51 records) has FRONT, BACK, BACK_BOUNCE, BACK_UP, LEFT, RIGHT, ROOF, ROOF_FORWARD, ROOF_REVERSE, COCKPIT, BUMPER, SCREENSHOT_FRONTRIGHT, ...
63 track models hold 1394 records in the shape `<TRACK>_OBJECTS` (0x45e5d0); the 19 ARENA tracks (TMONZA ...) and FR3TPF have some too (an earlier count of 43 and 945 left out 20 models). `fr3_formats::scene::SceneDatabase::stored_cameras` reads them, compared with the memory of a race for JAPBF and GENERIC_CAR. Records with role FINISH_LINE would get group 5; none exist.

### 7.2 Zones (0x4e3fa0, at load)

For p = 0, 0.0025, ... 1.0: the centre-line point at p (0x5284d0, 0x5293a0). A camera's volume is a list of triangles in x, z (x0,z0,x1,z1,x2,z2); the point is inside if for one of them all three hold (0x436bd0):
`(x1-x)(z0-z1) >= (z1-z)(x0-x1)`, `(x0-x)(z2-z0) >= (z0-z)(x2-x0)`, `(x2-x)(z1-z2) >= (z2-z)(x1-x2)`.
First p inside -> start; first p outside after that -> end; first p inside again after that -> start is replaced (zones across the line). In zone at lap fraction q: end > start: start <= q <= end; end < start: q >= start or q <= end; end = start: never. Car cameras have 0, 0: never chosen by zone.

### 7.3 Choice (0x4e5410, TV mode on), each tick

If a TV camera has been chosen and the active camera's time is <= 2.0 s: nothing. Else (0x4e54e0, 0x4e55b0): candidates = cameras of groups 0xe and 0xf in list order whose zone holds the car's lap fraction (car +0x68), at most 10 entries. For a track camera whose role starts with `CAR_`, the first camera of the list named by the rest replaces it: groups 1..3 by their name (`CAR_GAMEBONNET` -> GAMEBONNET, so the driving bonnet view appears), group 0xe by role (`CAR_FRONT` -> FRONT); case-sensitive; no match (CAR_I .. CAR_VII): the track camera itself.
**After a replacement the walk goes on from the replacement, not from the track camera** (0x4e561b overwrites the loop pointer; emulated over the whole lap of JAPBF). Port the loop literally:

    n = 0;  c = head of the list
    while c:
      if group(c) is 0xe or 0xf and n < 10 and zone(c) holds the car:
        c = replacement(c) or c;  list[n] = c;  n += 1
      c = next(c)

Consequences, as car cameras stand before the track cameras in the list and GAMEBONNET after them:
- `CAR_<group 0xe role>`: the track cameras are walked again and again until the list has 10 entries. Track cameras in zone **before** it in the list alternate with it (so each has its share of the 10 entries), those **after** it never get in. JAPBF: at 0.1025 the list is 10 times FRONT; at 0.7925 .. 0.795 BACK_BOUNCE fills it although uphill_to_village_end is in zone too.
- `CAR_GAMEBONNET`: the walk ends there; track cameras after it in the list are not candidates. JAPBF at 0.190: bridge, GAMEBONNET.
If the active camera is a candidate it stays; else one is drawn: `rand() % count` with the game generator (a draw is made even for one candidate); no candidate: the active one stays. Hard cut.

### 7.4 Track camera (subtype 2)

Eye: the record's position at camera time t (t before this tick's dt; walls, ground and fading as in §3 do not apply, except the fading). Order in a tick: eye, t += dt, FOV, direction.

- look-at 1: target T = C + normalise(Z) * (speed / top speed) * 5.0, + 0.5 in y (0x4d59b0); + shake (3.8); then a spring per component from the previous look-at L with velocity V (0x4d4890):
  `D = T - L; if |D| > 5: L = T (V kept); else V += (D * 100 - V * 3.6) * dt; L += V * dt`. Start: L = T, V = the car's velocity (+0x54). Direction as in §4.
- look-at 0: the record's rotation at t (after dt), stored as it is (0x4d42e0 orthonormalises a copy that nobody uses).
- zoom 0: FOV = the focal length at t (after dt), no limits. zoom 1 (0x4d5c00, 0x4d4170): w = X * 2.2 (X of the camera's matrix of the previous tick); f = the angle at the eye between C - w and C + w, in degrees; f = max(f, 5), then limited to min..max of the record.

### 7.5 Car camera (subtype 1)

`o = rot(record position)` (car axes to world), then each **world** component is scaled: o.x * ratio.x, o.y * ratio.y, o.z * ratio.z (0x4d75e0; a quirk: the ratios are the car's axes), eye = car **position** + o (not C). Matrix = record matrix * car matrix (rolls with the car); with look-at 1 the target is C and §4 applies.
FOV from the focal length; with zoom 1 the FOV is the camera's stored FOV (the record's maximum; in race state 3 the 70 written by §5) limited to min..max. Channel times as 7.4. No walls, no ground. Near cars fade (3.9).

### 7.6 Replay and demo

- Replay: TV mode from the start; no intro, no HUD. In race state 6 already the first track camera's successor is chosen (live: "Start", FOV 14.0, spring from the grid). Keys: **F2** = next camera: TV -> GAMEBONNET -> GAMECHASEA -> B -> C -> D -> TV (0x4e32b0, 0x4e3210); F1 = the other player's view (0x4ebb00: with two directors and one view on; the next of the list, and from its end the first); Escape = pause menu. The view cycle does not save the setting. These three keys are the whole key set 0x5255c0 (live: F2 pressed seven times gave exactly this cycle, from race state 6 on, each view starting with time 0 and FOV 70; Return and Backspace do nothing).
- When exactly one of two views is on, F2 and CHANGE_VIEW act on that one, whichever player pressed (0x4eba4f).
- Demo: TV mode plus automatic subject: when the subject has been kept for more than 7.0 s and the active camera's time passes 2.0 s (0x4e5660, 0x4e5700): the car with the highest score is taken, score by its AI behaviour id (car +0x1f8, `ai-driver.md`; first car wins ties, 0 never): 6 -> 1, 9 -> 2, 13 -> 3, 11 -> 4, 3 -> 5, 10 -> 6, 7 -> 7, 14 -> 8, 8 -> 9, 12 -> 10, 4 -> 11, 2 -> 12, 1 -> 13, 5 -> 14.
  No car with a score above 0 (all behaviour 0): the original reads address 4 and crashes; it does not happen while the AI drives.
  Not taken if it is the current one, or if the current TV camera would still be right for the new car. The subject change re-initialises the look-at and zoom only.
- ELIMINATION (mode 3): when the player's car is out (+0x1f4 = -2) the camera stays on it for 3.0 s as before (each tick 0x4d3360 re-initialises only the look-at point and its shake, not the eye, so a chase camera keeps its lag). From then on **on every tick** (0x4e5940, 0x4e5100, 0x4e51d0) a car is chosen, made the subject, and TV mode with automatic subject is switched on. The rule, over the session's car list 0x13, which is sorted by **lap fraction** (+0x68, descending), not by race place (`track-progress.md`):
  X = the last car in that list (smallest lap fraction) that is not out and that no other director follows. If no car stands before X in the list: no change. Y = the car directly before X, out or not. If Y is not out, not followed by another director and at most one human is out: Y; else X. So one player sees the car with the second-smallest lap fraction (X when Y is out, or when both players of a split screen are out); around the finish line that can be the leader.
  It is evaluated each tick, so the view jumps to another car the moment the order changes, sometimes several times within a few ticks (live: 14 changes in 7 s). A subject change does not reset the TV camera or its time, only look-at and velocity, and the TV camera is chosen anew without waiting for the 2.0 s. Live: change of car 181 ticks after being taken out, still with the chase camera for one tick, then the TV camera.

## 8. Cameras that never show

Mirror: activated as secondary of GAMEBONNET, but its view is switched off on every tick (0x516b50(view, 1, 0) in 0x4d5e40 and 0x4d5f00) and the profile's mirror setting only selects HUD data: **the shipped game has no rear-view mirror**. Look Ahead: only through 0x4e2fc0, whose key is not bound. Hill Climb: only groups 6, never asked for.
Subject Transition is used by RELAY hand-over (0x4e3390, 0x4d5640, 0x4d9270): the car changes from the old to the new driver's car while `f` falls from 1 to 0 at 1 per second:
if the distance between the two C is > 1000 m: direct cut; else `eye = C_new + rot_new(off' of the driving camera) + E * f`, `look-at = C_new + rot_new(look-at offset) + G * f`, with E and G = (old car's eye, look-at) - (new car's) at the start. All four are the *ideal* points (init of 3.2), not the lagged eye that was on screen, so the picture jumps a little at the start. The first tick uses f = 1, then f -= dt; FOV = the driving camera's; ends when f <= 0 (61 ticks at 1/60 s): driving camera, re-initialised. Emulated from GAMECHASEA, GAMECHASEB, GAMEBONNET and Reverse Chase: 5e-5. Not used in a replay, nor when the change-over time had run out (`modes-special.md`): then the subject just changes. If looking back, that is ended first.
The debug group (4) is empty.

## 9. Effects tied to the camera

In TV mode with one player: depth of field on, with a fixed strength 1.0 and distance 30.0 m. 0x4e3a00 does compute `1 - x` and `(d + 5)(1 + x)` (d = eye to C, x = clamp(FOV, 0, 45) / 45), but the setters 0x44bfa0 / 0x44bfc0 ignore them. Off with driving cameras. Drawing and look: `render-world.md` §9.2.
Heat haze: 0x4e3ae0 computes a strength (x * the track's haze value) but 0x51b440 enables it only for secondary (mirror) views, which are never on, and clears it for the main view: **heat haze is never drawn** (`render-world.md` §9.3).
Listener for 3D sound = the active camera's matrix with the car's velocity (0x4e4ba0).

## 10. Test vectors

All from the machine code (`camera_port.py SNAPSHOT --json FILE`; the file also has dt = 1/30, all 51 car cameras at tick 60 where listed, and the full matrices). Car box: x -0.8584992..0.8584992, y 0.2264065..1.2955298, z -2.3660326..1.9134488 (CAPRI_RS2600), top speed 100. Walls, ground and fading off.
Motion of the driving vectors at tick i, dt = 1/60, t = i dt: yaw = 0.4 + 0.35 t, pitch = 0.05 sin 3t, roll = 0.08 sin 2t, speed v = 10 + 12 t, car = (100 + v t sin yaw, 5 + 0.8 t, -50 + v t cos yaw); Z = (sin yaw cos pitch, sin pitch, cos yaw cos pitch), X0 = (cos yaw, 0, -sin yaw), Y0 = Z cross X0, X = X0 cos roll + Y0 sin roll, Y = Y0 cos roll - X0 sin roll.
The camera is activated with the car at tick 0, then updated once per tick from tick 1. Bonnet rows: car at tick 40.

| camera | tick | eye | look-at |
|---|---|---|---|
| GAMECHASEA | 1 | 98.0270 6.6819 -54.6655 | 99.9730 6.4128 -50.0535 |
| GAMECHASEA | 30 | 101.4430 6.9421 -47.8565 | 104.1109 6.7838 -43.4834 |
| GAMECHASEA | 120 | 154.8594 8.3999 -20.1103 | 160.4563 8.0005 -19.3247 |
| GAMECHASEB | 1 | 97.0166 8.5183 -57.0526 | 99.9699 7.3128 -50.0546 |
| GAMECHASEB | 30 | 100.1826 8.7173 -50.0678 | 104.0357 7.6807 -43.4880 |
| GAMECHASEB | 120 | 152.7979 10.3009 -20.8738 | 160.4921 8.8987 -19.3676 |
| GAMECHASEC | 1 | 96.6144 7.1269 -58.0043 | 99.9726 6.5128 -50.0536 |
| GAMECHASEC | 30 | 99.7482 7.3035 -51.0076 | 104.1025 6.8835 -43.4839 |
| GAMECHASEC | 120 | 151.5168 8.9393 -21.2119 | 160.4603 8.1003 -19.3295 |
| GAMECHASED | 1 | 98.0291 6.6821 -54.6586 | 99.9730 6.4128 -50.0535 |
| GAMECHASED | 30 | 101.4740 6.9903 -47.6991 | 104.1109 6.7838 -43.4834 |
| GAMECHASED | 120 | 155.4296 8.3393 -20.1697 | 160.4563 8.0005 -19.3247 |
| Reverse Chase | 1 | 102.1666 7.0022 -45.0046 | 100.2486 6.6145 -49.4106 |
| Reverse Chase | 30 | 107.4616 7.6574 -39.1613 | 104.4744 7.0180 -42.8977 |
| Reverse Chase | 120 | 165.9659 8.2894 -18.6216 | 161.0880 8.1903 -19.0168 |
| GAMEBONNET | 40 | 107.5146 6.4022 -39.6558 | 112.7463 7.4715 -32.4431 |
| Reverse Bonnet | 40 | 107.3359 6.3327 -39.9065 | 100.9308 6.4629 -48.5485 |

Programmed Intro, car standing at (10, 2, 20), yaw 0.7, pitch 0.03, roll 0.01 (same formulas), setting 3:

| dt | tick | eye | look-at |
|---|---|---|---|
| 1/60 | 1 | -0.8811 7.0626 7.1679 | 6.4477 8.8367 15.8912 |
| 1/60 | 30 | 0.7186 6.3036 9.0542 | 7.2103 7.6044 16.7768 |
| 1/60 | 60 | 3.8048 4.8392 12.6933 | 8.5985 5.3610 18.3892 |
| 1/60 | 90 | 5.8042 3.8905 15.0509 | 9.4754 3.9438 19.4077 |
| 1/60 | 120 | 6.4660 3.5765 15.8312 | 9.7598 3.4842 19.7380 |
| 1/60 | 180 | 6.6000 3.5129 15.9893 | 9.8162 3.3930 19.8035 |
| 1/60 | 181 | 6.6001 3.5128 15.9894 | 9.8162 3.3930 19.8035 |
| 1/30 | 1 | -0.8811 7.0626 7.1679 | 6.4496 8.8337 15.8933 |
| 1/30 | 30 | 1.9885 5.7010 10.5516 | 7.8072 6.6397 17.4702 |
| 1/30 | 60 | 5.5790 3.9973 14.7854 | 9.3866 4.0873 19.3045 |
| 1/30 | 90 | 6.5224 3.5497 15.8977 | 9.7847 3.4440 19.7669 |
| 1/30 | 91 | 6.5301 3.5460 15.9069 | 9.7847 3.4440 19.7669 |

Track camera "bridge" of JAPBF (eye -473.8593 7.8522 -46.3582, focal 102.083), dt 1/60, car level at yaw 1.3, speed 20.9, position (-448.8593 + 20 t, 1.8522, -16.3582 - 6 t), first velocity V = (4.14715 4.33906 -46.48159); shake uses a generator state of 1:

| zoom | shake | tick | look-at | FOV |
|---|---|---|---|---|
| 0 | 0 | 1 | -447.9962 2.4201 -16.8702 | 20.000 |
| 0 | 0 | 30 | -437.8429 2.1918 -17.5357 | 20.000 |
| 0 | 0 | 90 | -418.5361 2.3693 -25.1777 | 20.000 |
| 1 | 0 | 1 | -447.9962 2.4201 -16.8702 | 5.000 |
| 1 | 0 | 30 | -437.8429 2.1918 -17.5357 | 5.672 |
| 1 | 0 | 90 | -418.5361 2.3693 -25.1777 | 5.000 |
| 1 | 1 | 1 | -447.9962 2.4201 -16.8702 | 5.000 |
| 1 | 1 | 30 | -437.8344 2.0692 -17.5716 | 5.672 |
| 1 | 1 | 90 | -418.5156 2.3225 -25.2325 | 5.000 |

Walls (0x4d7e40): car at (10, 1, 20), walls in list order (x0, z0, dir x, dir z, length) = (100, 100, 1, 0, 5), (8, 17, 0.6, 0.8, 10), (5, 15, 1, 0, 20): P (8, 4, 14) -> (9.792000, 4, 19.406000); (12, 4, 14) -> (10.068923, 4, 19.775230); (6, 4, 19) and (10, 4, 25) unchanged.

Live, real drive on JAPBF (`snap_race0`): eye (-897.241, -13.055, 268.969), look-at (-896.3729, -12.8680, 262.9545), car (-896.456, -14.307, 263.300), speed 46.87 of 100, e = 1.0251, h = -0.4644, GAMECHASEA.

TV choice on JAPBF, emulated with the car's lap fraction moved along the lap: 0.0000 .. Start / start_straight at 0.0175, start_bend at 0.0525, 0.1025 bridge_approach replaced by FRONT ("static", FOV 54.4), bridge at 0.1475; the live outro showed the same: start_bend, then FRONT.

Live drive (`camera_check_live.py drive`, COBRA on JAPBF, 330 consecutive ticks of 0.0166 s with each of GAMECHASEA .. GAMECHASED, from the start on, steering into walls): the port fed with the live car matrices follows the original eye within 2e-3 m, look-at 1.2e-4, matrix 3e-7. Bonnet and Reverse Bonnet live: eye 1.2e-4, matrix exact.

## 11. What the port was compared with, and what is open

`scripts/reference/probes/sim-camera_data.py` runs the original's directors (0x4e5780, then 0x4ddfd0) in the emulator; `fr3-sim/tests/sim-camera.rs` puts the same cars into the port and compares after every tick, bit by bit: subject, cameras, mode words, matrix, eye,
look-at point, velocities, FOV, time, shake, spring data, generator, camera setting, opacities, and the views as the renderer gets them (0x516b50, 0x516d30, 0x516c90, 0x4d4f00, 0x4e3a00); after each scene the whole data of all cameras.

| scene (JAPBF, six cars) | ticks | |
|---|---|---|
| all driving views and both rear ones, dt 0 .. 0.2 s | 330 | 55 cuts at walls, 50 at the ground, 140 fades |
| intro to its end; intro of the high view, skipped | 128 | |
| TV over a whole lap; each of the 76 stored cameras alone | 420 + 456 | |
| demo with changing behaviours; replay with F2; end of a race | 401 + 150 + 60 | |
| ELIMINATION after the player is out; RELAY hand-overs from chase, rear and bonnet views, beyond 1000 m, in a replay | 200 + 260 | |
| whole race ticks of the original with throttle, steering, views | 240 | |
| split screen (JAPCF): whole race ticks; then intro, end, F1, F2 | 200 + 73 | |
| storms: random keys, sequences, TV modes, changes of car, hand-overs, replay, demo, cars that jump, fade, go out, change their order; ELIMINATION with six cars (ENGCF), split screen (PACAF), JAPBF, RELAY | 19,500, of which 2000 are kept | |

Also bit for bit: 154 stored cameras at nine times (0x4380e0) and their zones and all other start values (0x4e3cb0) on both tracks, start values and zones on ENGCF and PACAF; the poses of all 1445 stored cameras of the game (`sim-camera_tracks.py`: the
loader's own loop at 0x43a104 prepares the curves, 0x4380e0 reads them).

Two cases of the original that no race reaches: a director that takes a car which another director already shows keeps its old car behind the new one in list 6 (0x4e4e40), and the TV look-at point and zoom are then made for both (0x4d59b0, 0x4d5d00: the
middle of the first and the last car of the list); a later change can close the list to a ring and hang the game. ELIMINATION leaves out cars that the other player watches, and ends when both players are out, so it does not happen. And looking behind with the
view off (0x4eb970 after 0x4e5c10) reads address 4: the view that is switched off films with a TV camera by then, or the key is not bound.

- The emulator's cosine of an angle below about 1e-8 is 1; a real x87 in the game's rounding mode gives 0.99999994 (tried with FCOS). The probe puts the processor's value in the place of 0x42cf90, the port has it anyway.
- Look Ahead, Hill Climb, Plan and the debug camera have no eye of their own in the port, because nothing can choose them (section 8); the mirror's camera is moved like the original's although it never shows.
- **The running game** with its own keys and pictures (`sim-camera_live.py`, `fr3-sim/tests/sim-camera_live.rs`), 161 single ticks, every bit of directors, cameras and mountings: a race on a split screen on ENGAF (intro and its end, Enter, 1, Backspace, Tab, end of the race),
  a replay of such a race with F2 and F1, and the attract demo for 1500 ticks, in which it went on to another car.
- Not taken from the running game: the ground clamp and the hand-over of RELAY (whole races with it: `modes-special.md`). The machine code that ran for them is the game's, with the plugin's patches.
