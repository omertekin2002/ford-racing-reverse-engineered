# Car rendering

Original: `game/fr3.exe` + `FR3AddOns.asi`. Sources: machine code (addresses given), and a complete trace of every Direct3D 9 call of one race frame, produced by running the
original renderer in the emulator on `snap_race0` (`scripts/reference/probes/render-cars_trace.py`: `dump`, `vectors`, `tree`). Shaders: `render-cars_shaders.py` disassembles the
files the game loads from `game/VSHADERS`, `game/PSHADERS`. Names in cars: `render-cars_names.py`. "Traced" below means seen in that trace.

Conventions: left-handed, x right, y up, z forward; row vectors, matrix rows right/up/forward/translation. Colours are gamma-space 8-bit values used as they are (no sRGB
conversion anywhere: SRGB states never set). Lights hold the direction the light **travels**. `sat` = clamp to 0..1. Vertex colour outputs oD0/oD1 are saturated before interpolation.
`trunc` = cut toward zero: every float to byte conversion of colours and opacity goes through `5336da` or `40a070`, and both cut, since the game runs with the control word 0x1e7f (an earlier version of this text had "nearest" for `40a070`, from an emulation with another control word).

The game picks a pipeline 1..4 (`4145c0`, `[58c89c]`): 4 = shader model 2, used here and specified here. All five effects are on and detail is 2 (`addons-plugin.md`).

## 1. Frame order (`51a750`)

1. `514ac0` light areas per car (6). 2. `51a710` views, including the visible-car list (`5154c0`), and lamp flares (11). 3. `51a8c0` sky dome into the back buffer and into the environment map.
4. `51ab30`/`515ce0` car shadow maps (8). 5. `51ac50` track into the back buffer (car shadows are drawn on it, 8.4) and reflection geometry into the environment map.
6. `51af70` props etc. into both. 7. `51b160` **cars, opaque part**. 8. `51b230` **all translucent surfaces** (glass) back to front. 9. `51b300` specular bloom (10). 10. `51b360` flares, particles.
11. other effects, `51b440` depth of field / haze.

Alpha of the back buffer is data: before the scene a full-screen quad sets it, and car surfaces write specular strength to it (4.3); the bloom reads it. Everything not listed as writing alpha
has COLORWRITE = 7 (RGB).

View: horizontal angle hfov 1.2217305 (70 deg, race camera), vertical 0.96713787 at 4:3; near = tan(0.4749913559302881) / tan(hfov/2) = 0.73444 at 70 deg (single `5167a0`), far 4000.
D3D depth 0..1. Culling: back faces culled (CULL 3 = CCW) except surfaces of an object with flag 0x80 (none for cars); an object flagged 0x02 (mirrored, section 13) reverses it.

## 2. Structures

Render object (`436420`), one per car, `car data +0xc4`:

| off | meaning |
|---|---|
| +0x04 | shape id (index<<16 \| type \| database) |
| +0x08 | livery id |
| +0x0c | distance camera - object position, set when culled in `43f990` |
| +0x10 | 4x4 matrix, position at +0x40 |
| +0x50 | camera-space position (z at +0x58) |
| +0x60 | scale xyz, 1 |
| +0x70 | flags: 1 visible, 2 mirrored, 4 has light record +0x74, 0x10 use opacity, 0x40 fade with distance, 0x80 no culling, 0x200 LOD forced; bits 10..15 forced LOD; bits 16..23 opacity byte |
| +0x74 | light record (6) |
| +0x78 | node instances |
| +0x8c | height of the car above the ground (shadow fade) |

Node instance (0x30 bytes, named sub-objects): +0x08 flags (1 visible, 0x10 turned to the camera's own axes without its roll, like billboards of the track, whatever the parents do; the position stays), +0x10 position, +0x20 yaw, +0x24 spin (pitch), +0x28 roll, +0x2c brightness.
Unnamed static nodes have no pose. Node matrix = R(yaw, -spin, -roll) * T(position) * parent (`4407b0`), with R from `42a0c0(a,b,c)`:

    c1,s1 = cos,sin a;  c2,s2 = b;  c3,s3 = c
    row0 = ( c3 c1 + s3 s1 s2,  -s3 c2,  s3 c1 s2 - c3 s1 )
    row1 = ( s3 c1 - c3 s1 s2,   c3 c2, -s3 s1 - c3 c1 s2 )
    row2 = ( c2 s1,              s2,      c2 c1 )

(emulated: a=.3,b=.5,c=.7 -> .82195 -.56535 .06903 / .50708 .67121 -.54069 / .25934 .47943 .83839).
A node is visible initially when it has a mesh or children. A hidden node hides its children.

Scene record: +0x11 number of root children (LODs), +0x12 number of LOD distances (0 = the root children are all drawn), +0x48 bounding radius, +0x4c draw distance (2000 without LODs,
380 or 400 with), +0x50 distances. Of the 160 car folders 70 have no LODs, 1 has one distance 2000, the others 4 (e.g. 0, 15, 45, 70, draw distance 380).

View car slot `8f4680 + 0x13c*i`: +0 object, +8 entity, +0x68/+0xc4 light records (6), +0x120 current area light, +0x124 view's own car, +0x128 shadow map index or -1, +0x12c light blend, +0x134[view] opacity.

## 3. Car parts (`4de410`, `4dd9f0`; per frame `4df0d0` -> `4dc1e0`)

Every frame, for each car, the car matrix is copied to the object and the parts are posed from the published state record `st = 8ecf88 + 0x31c * carIndex`. Lookups are by name and take **every** node of
that name (all LODs). Wheel order: 0 front left, 1 front right, 2 back left, 3 back right (`WHEEL_*`, `HUB_*`, `SUSPENSION_*`).

### 3.1 Hubs (`4dc6e0`)

    hub.x    = WHEEL_SPACING(axle) (setup +0x100 front, +0x104 rear), negated for wheels 0 and 2; left as authored when the value is 0
    hub.y    = st[0x240 + 4w] (wheel travel) + axle[+0x28] (wheel radius)
    hub.yaw  = st[0x250 + 4w]  (steer angle, rad)
    hub.roll = st[0x260 + 4w]  (camber, rad)         z stays authored

### 3.2 Wheels (`4dc760`)

    wheel.spin += st[0x270 + 4w] (rpm) * dt * 0.10471975803375244;  wrap: while > 3.1415927 subtract 2pi, while < -pi add 2pi
    wheel.x = 0;  wheel.roll = 0;  wheel.brightness = sat(st[0x280 + 4w])
    child WHEEL_MOVING visible when |wheel rpm (W+0xc4)| > 200.0 (0x55d1d4), else child WHEEL_STATIC visible   (per wheel)

(200 and the 25 m/s of 3.6 are read from the exe and from the running game.) There is no other blur. `[5921d8]` != 0 forces the **static** mesh on every wheel of every car but the ghost's (0x4dc84d..0x4dc866, `probes/sim-modes_pause.py`; live, `sim-modes_pause_live.py`: ENGAF, 24 wheels of 426 to 1298 rpm all show WHEEL_STATIC behind the menu and WHEEL_MOVING again after CONTINUE): it is 1 while a race stands behind the pause menu (0x49ef30, not the pause of a network race, 0x49f1c0). Brightness scales only surfaces with flag 0x01 (glowing brake discs, additive). `st+0x280` is only ever
written as 0 (record reset `4fda80`); live, it stayed exactly 0 through 40 ticks of full braking from 126 km/h. So those surfaces always add black: **the glow never shows; skip them**.

### 3.3 Suspension arms (`4dc570`; only 3 car folders have them)

    k = -0.5, +0.5, -1, +1 for wheels 0..3;   arm.roll = atan((hub.y - radius(axle)) / k)
    front wheels also pose SUSPENSION_SUPPORT_LEFT/RIGHT, a child of the hub, so that it does not turn with it:
    T = transpose(R(hub.yaw, 0, -hub.roll));  yaw = atan2(T20, T22);  pitch = -asin(T21);  roll = -atan2(-T01, T11)

Vector (emulated): hub.yaw .3, hub.roll .1, hub.y .40, radius .35, wheel 0 -> arm.roll -.09966867; support (-.29858896, -.02950708, -.09556142).

### 3.4 Lamps

Three pairs of nodes, exactly one of each shown:

- `HEADLIGHTS_ON/OFF`: fixed at creation from the race's CAR_HEADLIGHTS_REQUIRED flag (`49c790()+0x60`), not switched later.
- `BRAKE_LIGHTS_ON/OFF` (`4dc890`): on = brake flag (car+0x210: brake > 0 or handbrake > 0) and gear != -1 and not (handbrake > 0 and brake == 0). (The flag is written by the input step, `50d763`/`50dae8`.)
  Flare fade car+0x224: 1 while on; otherwise -= 6.5*dt, floor 0 (live: 0.1079 per tick of 0.0166 s). In reverse gear (or handbrake only) it fades too.
- `REVERSE_LIGHTS_ON/OFF`: on = gear == -1.

Lit lamps are only different meshes/materials (usually luminous, flag 0x04); there is no emissive term.

### 3.5 Exhaust flame meshes (`4dcd10`)

`LEFT_EXHAUST_1..4`, `RIGHT_EXHAUST_1..4`, all hidden at creation. t = 1/6 - st[0x2f8] while st[0x2f8] > 0; frame = 0 if t < 1/30, 1 if < 2/30, 2 if < 0.1, 3 if < 0.13333333, else none.
Only number frame+1 of both sides is visible. st[0x2f8] is set to 0.16666667 when st[0x2e0] is 1 (over-run at high rpm, `car-drivetrain.md` 16) and counts down. They are not the boost effect. Flame nodes get flag 0x10: they face the camera.

### 3.6 Spoiler (`4dc480`; one car)

target = 0.5 rad if car+0xd4 (speed, m/s) > 25 (0x55d1d8) and gear > 0, else 0; node pitch (+0x24) moves toward it by at most dt per frame (1 rad/s).

### 3.7 Everything else

`HELMET` is the driver: a mesh node at the seat, always shown (also in the opponent and menu models). There is no animated driver figure in cars. `REAR_PLATE`, `FRONT_PLATE`, `PLATE`, bumpers, bonnet, boot and all `*_DAM` nodes are
never looked up by the program (no such strings in the exe): ordinary static meshes with ordinary textures; there is no damage, deformation, dirt or plate text.
`_DAM` nodes are visible but **have no triangles**: in 42 of the 46 folders that name them they all point at one empty mesh (seen in the ESCAPE race and by parsing `3dobjs.XBX` of all 46). The exceptions, which do draw on top of the plain part: XFORDGT `BOOT_DAM`
(521 triangles), CHIEF250 lamps (509), DISCO3 (20) and FREEL2 (12) brake/head lamps. Drawing every node that has a mesh gives the right result.

## 4. Surfaces and materials

### 4.1 Surface record (`441020`), as stored in the car files

byte0 S, byte1 G, u16 texture (0xffff none), u16 firstVertex, vertexCount, firstIndex, triangleCount, then words present in this order:

| condition | word |
|---|---|
| G & 8 | bone count + 4 palette words (skinned; not cars) |
| G & 1 | texture transform |
| S & 6, or no texture | diffuse ARGB |
| S & 8 | specular: byte3 power p, rgb specular colour |
| S & 0x10 | environment: byte3 index i (0 painted/glass, 1 mirror; the files also have 2, 0x19, 0x33, 0x40, 0x66, 0x7f, 0x8b, 0x99 .. 0xff, more than a thousand surfaces: the table `58f6b8` has two entries, behind it lie zeros, so those reflect at grazing angles only), byte2 reflectivity r |
| S & 0x80 | extra texture (track only), S & 0x40 likewise |

Defaults: diffuse white; without S & 8 specular 0 and p = 1; without S & 0x10 r = 0. G & 2 = receives car shadows (track).
S values used in cars: 00 02 04 05 08 0a 18 1a 1c 20 28 38. Bit 0x20 is never tested by the surface decoder or by any of the car drawing functions below: ignore it.

`o` = object opacity (byte/255 when flag 0x10, else 1), `g` = node brightness, `f` = distance fade (flag 0x40; 1 for cars).

    if S & 1: diffuse.rgb = trunc(rgb * g * f * o)          (no diffuse word: trunc(255 * g * o))
    c14 = (diffuse.rgb/255, diffuse.a/255 * o * f)
    R0  = {0: 0.04258, 1: 1.0}[i], and 0 for every other i
    k   = r/255 * o * f * lightAmbient.w                    (lightAmbient.w = alpha of the ambient light: 1 on JAPBF, 0x60/255 on DESA, 94/255 on FLORC)
    c15 = (1.5 * p, 0, k * R0, k * (1 - R0))
    s   = trunc(spec.rgb * o)                               (bytes; 200 at .994 -> 198)
    q   = light.dir.w * 1.4285714626312256 * o * f / 255
    c17 = s.rgb * clamp(light.diffuse.rgb * q, 0, 1/255);  c17.a = c17.g;   pixel shader c2 = c17

### 4.2 Constants

Vertex: c0 = (0,0,0,1); c1 = (1, 0.5, 2, 1); c2 = fog (4.5); c3..6 = transpose(world*view*proj); c7..9 = transpose(world*view); c11 = (light diffuse rgb, 0); c12 = light direction in object space
(normalised world direction times transpose(R)); c13 = **minus** the camera position in object space (object origin relative to the eye, in object axes; the shader negates it); c14, c15, c17 above; c16 = (light ambient rgb, 1).
Pixel: c0 = (2, 1, 0, -0.75); c1 = (4, 4, 4, 2); c2 = c17.

Object matrix = node matrix; lighting is done in **object space** with the vertex normal as stored.

### 4.3 Shaders

`aspecenv.vso` (v = position, n = normal; vectors in object space):

    oPos = v * c3..6;  oFog = max(oPos.z * c2.x + c2.y, c2.w)
    oD0.rgb = (max(c11 * dot(n, -c12), 0) + c16) * c14;  oD0.a = c14.a
    e = normalize(-c13 - v)
    x = 1 - max(dot(n, e), 0);   F = x^5 * c15.w + c15.z
    oD1 = F * min(n.y + 1, 1)                                   (all four components)
    h = normalize(e - c12)
    m = 2 * dot(n, e) * n - e                                    (reflection)
    V = (dot(c7, m), dot(c8, m), |dot(c9, m)|)                   (camera space, front and back folded together)
    oT1 = (0.5 + 0.5 * V.x/(1 + V.z),  0.5 - 0.5 * V.y/(1 + V.z))
    oT0 = uv; oT2 = h; oT3 = n; oT4.x = c15.x

`base.vso`: oD0 = (max(dot(n,-c12),0) * c11 + c16) * c14 (all four components), same fog, oT0. `luminous.vso`: oD0 = c14 (no light). (n is not normalised in the vertex shaders.)

Pixel (tex0 = surface texture or white, env = environment map, D0/D1 the interpolated colours):

    base:     rgba = tex0 * D0
    baseenv:  rgb = tex0*D0 + env*D1;  a = tex0.a * D0.a
    sp = 2 * pow(sat(dot(normalize(T3), normalize(T2))), 2 * T4.x)
    bspecenv: rgb = tex0*D0 + env*D1 + sp*c2.rgb;  a = sp*c2.a
    env:      rgb = env*D1
    specenv:  rgb = env*D1 + sp*c2.rgb;            a = sp*c2.a

So the specular exponent is 3*p. `bspecenv` never uses the texture's alpha. Output saturates.

### 4.4 Opaque list (`45b790`)

Meshes have an opaque and a translucent surface list. Common state: ZENABLE, ZWRITE, ZFUNC LESSEQUAL, no blend, fog on. Per surface, in this order of test:

| S | vertex | pixel | alpha test | writes |
|---|---|---|---|---|
| & 5 (0x04 luminous, 0x01) | luminous | base | on: a >= 127/255 | RGB |
| & 8 specular | aspecenv | bspecenv | off | RGBA (alpha = highlight strength) |
| & 0x10 only | aspecenv | baseenv | off | RGBA |
| none | aspecenv | base | on: a >= 127/255 | RGB |

Drawn grouped by texture as the track (`render-world.md` 1), which decides between surfaces that lie in one plane (decals): bucket of a texture = (place of the set's first texture in the pool + its number) % 8. The pool holds MISC (first place 2), then the track (6), then the models of the race
**in alphabetical order of their folders**, each loaded once. A set takes as many places as its `textures.DXT` declares: the files of `78CAP`, `85CAP` and `87CAP` hold two more records than that, which the game never reads. Surfaces without a texture form one group over all cars, ordered by first vertex.

Textures: address wrap unless the texture says clamp (flag byte+0xb bits 3, 4), min/mag linear if bit 5 else point, mip linear if bit 6 else none. No anisotropy, no LOD bias other than what `4169d0(0,8,..)` sets for the track.

### 4.5 Fog

    w = fogColour.a/255;  c2 = (-w/(end-start), 1 + start*w/(end-start), ?, 1 - w);  out = lerp(fogColour, colour, oFog)

z is clip z (view z * far/(far-near) - near*far/(far-near)). Snapshot (EUROPEAN-type track): start 45, end 550, colour 0x3f80b4d1 -> c2 = (-0.000489225, 1.02202, -, 0.752941). Fog is applied to opaque car surfaces.
**The translucent pass has fog off** (view fog mode 2, `51b230`).

### 4.6 Translucent list: glass (`440bf0` queue, `440da0`, `45c3e0`)

Queue entries are drawn sorted far to near by object distance; within a car in reverse order of node traversal. ZWRITE off, ZENABLE on, no alpha test, fog off.
An object with opacity byte < 12 is not queued here either. For each mesh:

1. every surface: `base.vso` (or `luminous.vso` if S & 5) + `base.pso`; blend SRCALPHA/INVSRCALPHA; if S & 1: ONE/ONE. RGB only.
2. if any surface has S & 8 or 0x10: those surfaces again with `aspecenv` and `specenv` (S & 8, writes RGBA) or `env` (RGB), blend **ONE/ONE**.

So the reflection and highlight on glass are not weakened by its alpha. Typical glass: diffuse (0.137, 0.145, 0.231, 0.898), p = 30, r = 255, i = 0.

### 4.7 Cars with opacity < 0.99 (`459e20`, `45a3b0`, `45bbb0`, `45bca0`, `45c040`)

**An object whose opacity byte is below 12 (flag 0x10, byte < 0x0c, `43f990`) is not drawn at all** (it keeps its LOD budget and its shadow, which fades with the same byte).
Drawn one object at a time after the opaque objects. The opaque list goes three times over the whole object: (a) depth only (blend ZERO/ONE); (b) diffuse: `luminous`/`aspecenv` + `base`,
SRCALPHA/INVSRCALPHA, RGB; (c) S & 0x18 surfaces: `specenv`/`env`, ONE/ONE, texture 1 black, writes RGBA for both. Opacity scales diffuse alpha, k, and specular (about o^2), see vectors. Fog on. The translucent list then follows in the glass pass.

## 5. Environment map

Race: a 256x256 A8R8G8B8 target redrawn **every frame** (`5b7e70`). Same position and orientation as the view camera, hfov 100 deg, vfov 75 deg (1.7453293, 1.3089969), near 0.25, far 4000. Cleared to 0xffffffff (depth 1), then
the track's reflection sky object, reflection sector geometry within range 4 sectors, props flagged for reflections, sun sprite, with the same fog. No cars, no shadows in it. Because of the lookup in 4.3 the picture ahead of the camera
appears in every reflection, whichever way the surface faces. Its content belongs to the track renderer.
Menus: the fixed texture `ENVIRO_3` of `3DDATA/MISC` instead (`51a830`, `517380`), with the lookup unchanged.

## 6. Light on cars (`514ac0`, `465550`)

Light record (0x5c bytes): +0x10 direction (w = specular strength), +0x30 diffuse (w = shadow strength), +0x40 ambient (w = strength of reflections; 1 on many tracks).

Global light: direction `[894dfc]` (snapshot (0.34891853, -0.49999991, 0.79262584), w 0.5), diffuse `[894de4..]` ARGB 0xcbb2b2b2, ambient 0xff494949; values /255; from the track's config.
Track sectors can hold **light areas**: triangles in xz (inclusive edge tests, `465550`), each pointing to a light record (`3dobjdb` planar boundaries / `_LIGHT` data). The place where the car was **in the picture before** (object +0x40: `514ac0` runs before `4df0d0` moves the object; only a car that is put somewhere, `50b1f0`, takes its object along at once, `50b688`)
picks the first triangle containing it, among those that the cell of the grid knows: a cell gets a triangle only if all its corners lie in the cell or one of its sides crosses a side of the cell (`461f20`): **a triangle around a whole cell is forgotten**, there the track's light holds (ALASBR, race with pictures in the emulator).
The cars come among the drawn ones (`5150e0`) when they stand on the grid, before they settle, and have the light of an area there at once; the ghost of TIMEATTACK has a light of its own place.
When the area changes: blend from the present light to the new one (or to the global light when leaving): remaining t = 1, t -= 10*dt; diffuse, ambient, direction = lerp(from, to, 1 - t), direction renormalised. If it changes during a
blend, the blend restarts from the current mix. With no area and t = 0 the car uses the global light. In the snapshot the area light in the tunnel has direction w 0 (no highlight), diffuse 0.4, ambient 0.2, shadow strength 0.

## 7. LOD (`51b160` -> `515390`)

`436320` always answers 0 with the plugin (ModelLod=0). But the car budget still applies: visible cars (in the frustum) are listed with the view's own car first, then by increasing camera-space z. Budgets for LOD 0,1,2,3
are 2,2,2,6 (main view); mirror view 0,2,2,6. Each car wants LOD 0: while budget 0 remains it is used; otherwise the car takes the first LOD 1..3 with budget left (forced through flags 0x200 and bits 10..15); if all are used up it keeps LOD 0.
Result in the race view: cars 1-2 LOD 0, 3-4 LOD 1, 5-6 LOD 2. Cars without LOD distances always draw their whole tree, but use up budget like the others. Live check, grid of 6 on two tracks: LOD 0 0 1 1 2 2. Objects whose distance times the camera's zoom factor (camera +0x20, 1.0 at 70 deg) exceeds the draw distance are not drawn. Menus: LOD 0.

## 8. Shadows

### 8.1 Who

`51ab30`: the first 4 cars of the view's list (7) in a one-player race, 2 per view in split screen, get a shadow map. The view's other cars (index -1) get the static blob of 8.5.
Cars outside the view's list (not in the frustum) have no shadow at all. Live, on the starting grid the 5th and 6th car (z 85 and 105 m) have index -1. Shadows are drawn in the main view only, not in the mirror or the environment map.

### 8.2 Map (`515ce0`, `447f00`, `448590`)

Caster mesh = the word that follows the mesh number in the car's own shape record of `3dobjdb.BIN` (runtime +4, `43e150`), the same geometry as shape `<name>_SHADOW`: solid surfaces drawn as one index range, then textured surfaces (their texture with its own sampler flags and LOD bias -1). Bounding box from the shadow shape. L = car light direction (6) in object space.
The box and the picture's edges use L; **the mesh itself (register c12) is sheared with the direction of the track's light** (`515d03`: read once before the loop over the cars). In an area with another direction the shadow lies askew in its picture and may be cut off at the edges. The strength is that of the car's light.
Extents (`4667d0`): the 8 box corners sheared by p.xz += L.xz * p.y; hx = (max-min)x * 0.5 * 1.0078125, hz likewise; centre offsets cx, cz = mid of the sheared box - mid of the original box.
Projection straight down: camera distance d = hx / tan(0.39269908169875), hfov 45 deg, vfov 2 atan(hz/d); view = R(pitch +90 deg), translation (-cx, -cz, d); near 0.01, far 100.

`shadow.vso`: p = v + c12 * v.y; p.y = 0; oD0 = c14.w; oT0 = uv.

1. 256x256 target, clear to 0, no depth, no cull. Solid part: colour/alpha = A1 = light.diffuse.w * F.
2. Textured part (windows, open parts): blend ONE/ONE, alpha = 0.5 * F * tex.a.
   F (`466730`) = sat((3 - height) * 0.5) * opacity; height = object +0x8c.
3. Blur to the car's 128x128 map: rgb 0, alpha = sum over the four diagonal samples (+-1/256, +-1/256) of a * 64/255 (`448c90`); the quad leaves the outermost pixels clear.

### 8.3 Placement (`466420`)

Texture matrix from the car's position and **yaw only** (heading of the matrix forward row): with (x, z) the world offset from the car position rotated into that heading, minus (cx, cz):
u = 0.5 + 0.5*x/hx, v = 0.5 - 0.5*z/hz. The projection is that of a camera 1000 m above the car's origin, so u and v are divided by w = (y + 1000 - y of the ground) / 1000: a parallax of 0.1 % per metre of height. Everything below and above in the footprint receives it. (Checked against the traced texture matrix of the snapshot: agrees to 6e-5 in u, v at four points, e.g. car centre -> (.62433, .40594).) "Rotated into that heading": x along the car's right (fz, -fx), z along its forward (fx, fz), normalised in xz.

### 8.4 Drawing (`4492d0`, `45a8e0`)

For each track sector whose box overlaps the footprint (4 corners), after the sector's opaque geometry: every surface with G & 2 is drawn again per shadow: `shad_1t.vso`, colour = black, alpha = map alpha, SRCALPHA/INVSRCALPHA,
ZWRITE off, alpha test a >= 1/255, clamp addressing, bilinear, no mips, sector fog on. Shadows of several cars multiply. Cars do not receive shadows from cars or from the track (only the light areas of 6).

### 8.5 Static blob for the 5th and later cars (`466420`, index -1)

Emulated by forcing index -1 on all cars. Same receivers, pass, states and yaw-only projection as 8.3/8.4, except:

- texture `SHADOW` of `3DDATA/MISC` (256x256, class 3 DXT3, no mips; its colour is not used, only alpha: a soft rounded body shape. Alpha along the middle row, every 8 texels: 0 0 34 85 136 187 221 238 255 (x16) .. 238 221 187 153 85 34 0; non-zero from (8,3) to (250,251)).
- hx = max(|min x|, |max x|), hz = max(|min z|, |max z|) of the box of the **shadow mesh** (`43f2c0`, as in 8.2; the box in the vectors of 14 gives exactly the values below), no margin factor; cx = cz = 0: it stays under the car whatever the light.
- alpha = tex.a * trunc(255 * F * light.diffuse.w) / 255 (the baked maps already hold this factor and are drawn with 1). Snapshot: hx .9512854, hz 2.3699365 for car 0; alpha constant .7960785 in sun light, 0 in the tunnel.

The shadow strength is the alpha byte of the track's sun colour, so night tracks with alpha 0 (JAPAF) have no car shadows at all.

## 9. Opacity of cars (`4de030`, `515290`, `5152f0`)

The byte is written into the objects before each step that needs it for a view: lists and lamps (`515c50`), cars (`51b160`), glass (`51b230`). **Shadow pictures and shadows on the ground come after the loop of `515c50` and so use the opacity of player 2's view, in one-player races too**: a car that fades only because
the camera of player 1 is near keeps its full shadow.

Per car and view v: o = clamp(min(car+0x74, car+0x23c[v], car+0x24c[v]), 0, 1); car+0x24c is reset to 1 after use. If o < 1: byte = trunc(255*o), flag 0x10 (0.5 -> 127, 0.1 -> 25, 0.99 -> 252). Byte < 12: nothing is drawn (4.7).

- car+0x74: 1 normally; race modes set it to remove or bring back cars (-0.5 / 0; `mode` documents).
- car+0x23c[v]: cars close to the camera (`4d80a0`, **every** car including your own, camera subtypes other than 3 and 0xc): D = eye to car position, R = CAR_CAMERA_COLLISION_SPHERE_RADIUS; if D <= R + 0.75: clamp(D - R + 0.25, 0.2, 1), at most car+0x74; else 1 (`camera.md` 3.9).
- car+0x24c[v]: only for cars of control type 3 (network): clamp(d^2 / 16, 0.2, 1), d = distance to the local car in metres (`4de110`; the helper `42bac0` returns the **squared** distance), so opaque from 4 m on; only when session attribute 3 (collisions) is 0.
- Ghost (`4e2c30`): o = min(200 * clamp((d^2 - 16) * 0.0025, 0, 1), 200 * clamp(tf, 0, 1)) / 255, d = distance from the player's car to the ghost (gone within 4 m, full from 20.4 m); tf = 1, except between the first two recorded samples (time fraction between them)
and from the last-but-one recorded sample T on (1 - 2*(t - T)). Hidden while the replay index is < 1. The ghost is a full car object with its own parts; its livery is the letter that the car pages remember, not that of the player's car, and its hubs stay as in the model file (`track-progress.md` 8).

## 10. Specular bloom (`51b300`, `44cdb0`)

Four targets 256, 128, 64, 32 square (A8R8G8B8). Every pass is one full-screen quad sampling its source 4 times at (-tx,-ty), (+tx,-ty), (-tx,+ty), (+tx,+ty), clamp + bilinear, z off.

1. Level 0 (256): source = back buffer, **alpha replicated to rgb**, tx,ty = 1/width, 1/height of the source. rgb = sum(sample * 64/255).
2. Levels 1..3: same from the previous level's rgb, tx,ty = 1/size of the source.
3. Up: for i = 3,2,1: draw level i into level i-1: rgb = sum(sample * 56/255), tx,ty = 0.5/size(i), blend src ONE, dst SRCALPHA with alpha 48/255 (dst = dst*0.188235 + new).
4. Level 0 onto the back buffer, one sample, multiplied by the global light's diffuse rgb (0xb2b2b2 -> 0.698), blend ONE/ONE.

Input: the alpha written by the highlights of 4.3 (and by the sun/sky mask of the track renderer). Quads start at -0.5 pixel (exact texel mapping).

## 11. Lamp flares (`515710`, `46edd0`, `446520`, `445c10`)

Lights come from the car's light lists: position, direction (+0x10), colour (+0x30). Every car in the view's list, each frame. H = `CAR_HEADLIGHT_STRENGTH` of the track config `[894e24]`: 0 on 75 of the 125 tracks of TRACKS.DAT, above 0 on 49 (FUKUOKA has no config file of its own):
1.0 JAPAF JAPAR PACCF PACCR ALASBF ALASBR ALASCF ALASCR TFUKUOKA TROCK2 TSEBRING TSPRING; 0.6 TMONZA2 TSILVER2; 0.5 DESC; 0.4 OVAL2 HWOOD1F THOCKEN2 TSCHILT2; 0.31 OVAL3; 0.3 BAYAF TFUKUOKA2 THOCKEN THOCKEN3 TMONZA;
0.25 BAYB BAYC FLORB; 0.2 FLORA JUNGA-C TROCK TSCHILT TSEBRING2 TSILVER TSILVER3 TSPRING2 TSPRING3; 0.19 FLORC; 0.1 DESB SPRING SPRING2; 0.09 DESA; 0.01 JAPCF TOPAN1F/R TOPAN2F/R. Read the config, do not hard-code. (JAPAF live: H = 1, the rear lights of the car ahead glow.)
The car's opacity byte / 255 **for that view** multiplies all three (`515c50` sets the byte for player 1's view, collects its cars and lamps, then the same for player 2). The entries are made in the order of the cars, not of the view's list; each list of lights begins with the last one of the file (`4dde20`).

| list | type | texture | half-size | colour |
|---|---|---|---|---|
| HEADLIGHTS | 2 | HEADLIGHT_FLARE | 1.2 m | trunc(rgb*255*H*opacity) |
| REARLIGHTS | 3 | REARLIGHT_FLARE | 0.3 m | trunc(rgb*255*H*opacity) |
| BRAKELIGHTS | 3 | REARLIGHT_FLARE | 0.3 m | trunc(rgb*255*(H > 0.2 ? H : 0.2)*brakeFade*opacity) |

The brake flares show on every track (at least 0.2). REVERSELIGHTS lists are not used. Position = car matrix * light position, direction rotated likewise. Both types are directional, depth-faded and occlusion-tested:

    centre = projected position (depth from a point 1.5 m nearer);  S = size * cam[1] / w          (cam[1] = 0.5*width/tan(hfov/2))
    c = min(dot(dir, camera forward), 0);  a = c^4;  S' = S*a;  t = 3*a  (radians)
    square corners: centre + (-A,-B), (B,-A), (A,B), (-B,A) with  A = S'(cos t - sin t), B = S'(cos t + sin t) (rotated square)
    alpha = 255 * visible * a;  rgb *= alpha/255;  then rgba *= min((0.997 - z) * 50, 1)       (every product truncated to a byte)

`visible` = clamp(samples / (4*qx*qy), 0, 1), samples = D3D9 occlusion query over a quad of half-size qx = 4*ceil(width)/640, qy = 4*ceil(height)/480 pixels at the flare's centre and depth, z test on, colour writes off (`447790`, `447630`). At 640x480 the total is 64
(live: totals 64, full visibility 64). A lamp nearer than the near plane + 1.5 m has a quad with a depth below 0, which is clipped: 0 pixels, no flare (live, race camera: 0 of 64 at 2.2 m, 64 of 64 at 2.25 m). While a query is not finished its count is a random word (e.g. 1129480822), so that the lamp shines through everything for a picture (`deviations.md`). One query per lamp, the same for both players of a split screen (`render-world.md` 7): when its result is ready a new one is issued and the last finished result is used, so visibility lags by a frame or more; a query that never finished reads its uninitialised value. Not drawn when 0, when the lamp is behind the eye, or
when its centre is more than 0.00625 of the width (0.00833 of the height) outside the viewport (`446200`). **In split screen player 2 has practically no lamp flares**: the test forgets where his view begins (`render-world.md` 7). Blend ONE/ONE, z off, bilinear, texture * colour.

Vectors (centre 320,240, z 0.99, w 10, size 1.2, cam[1] 300, white, visible 1): cos 1 -> first corner (360.72, 270.5595), second (289.4405, 280.72), colour 0x59595959; cos .9 -> (350.9216, 227.3656), (332.6344, 270.9216), 0x3a3a3a3a;
cos .7 -> (319.2048, 227.802), (332.198, 239.2048), 0x15151515. Non-directional (flag 1 off): corners (284,204), (356,204).

## 12. Liveries and paint (`4de390`, `43da80`, `43e290`)

Livery names by number: 0 INVALID, 1 A, 2 A1, 3 A2, 4 B, 5 B1, 6 B2, 7 C, 8 C1, 9 C2, 10 DEFAULT, 11 D1, 12 D2. The number is looked up by name in the car's livery table; if one of the car's textures has a variant for it, the object
uses it, else a message is logged and the object stays on DEFAULT. A livery replaces whole textures: records `flag 0x10, count n` are followed by n variants; the one whose livery byte equals the livery index replaces the texture; textures without that variant keep the base.
There is no paint colour, tint or pattern: "paint" is the diffuse texture/colour of the material plus 4.3.
Car thumbnails in the menus are pre-drawn pictures (`ui-race-setup.md`), not rendered.

## 13. Menu models (`4a6830`, `4ab480`)

Same renderer, one object per draw with its own depth clear (`51a830`), environment `ENVIRO_3`, no fog areas, no shadow maps, no bloom, no flares. Parts: all lamps OFF, flames hidden, `WHEEL_STATIC` shown, brightness 0.
Order: (1) floor reflection: up row of the matrix negated, flag 0x02 (reversed culling), only for elements with the reflection flag (`+0x170`); opacity byte 0x20 through 4.7: 12.5 % diffuse, reflectivity and highlight as in the vectors; (2) shape `<name>_SHADOW` as an ordinary object, lit with ambient 0 and light 0
(black; its textured parts blend), drawn only together with the reflection; (3) the car, with the element's own opacity when it sets one (`+0x168`, `+0x16c`). There is no blur or fade of the reflection with depth and no floor geometry. Cameras, lights, poses: `ui-race-setup.md` 4 and `ui-career.md`.

## 14. Test vectors

Surface constants (`render-cars_trace.py vectors`; light diffuse 0.6980392, dir.w 0.5, ambient.w 1; S, diffuse, specular, environment, opacity, brightness):

| S | diffuse | spec | env | o | g | c14 | c15 | c17 / ps c2 |
|---|---|---|---|---|---|---|---|---|
| 18 | - | 64ffffff | 00ff0000 | 1 | 1 | 1 1 1 1 | 150 0 .04258 .95742 | .4985994 x4 |
| 08 | - | 64ffffff | - | 1 | 1 | 1 1 1 1 | 150 0 0 0 | .4985994 x4 |
| 1a | ff80898d | 28ffffff | 01ff0000 | 1 | 1 | .5019608 .5372549 .5529412 1 | 60 0 1 0 | .4985994 x4 |
| 1a | e5232535 | 1effffff | 00ff0000 | 1 | 1 | .1372549 .145098 .2078432 .8980393 | 45 0 .04258 .95742 | .4985994 x4 |
| 1a | e5232535 | 1effffff | 00ff0000 | .125 | 1 | .1372549 .145098 .2078432 .1122549 | 45 0 .0053225 .1196775 | .007576756 x4 |
| 01 | ffffffff | - | - | 1 | .4 | .4 .4 .4 1 | 1.5 0 0 0 | 0 |
| 04 | ffcccccc | - | - | 1 | 1 | .8 .8 .8 1 | 1.5 0 0 0 | 0 |

Shadow fade F by height: 0 -> 1, 1 -> 1, 1.5 -> .75, 2 -> .5, 3 -> 0; height 0 with opacity byte 0x80 -> .5019608.
Shadow extents, snapshot car 0 (shadow box x -.9482115...9512854, y 0..1.3037845, z -2.3699365..1.9349737, L_obj (-.4869837, -.4087242, -.7718770)): hx 1.2771094, hz 2.6763830, cx -.3174609, cz -.5031806; d 3.0832148.
Fog c2: 4.5. Traced car draw calls with all constants: `render-cars_trace.py dump`.

## 15. Checked live, and not determined

Checked by a second pass (`scripts/reference/probes/render-cars_check.py`; JAPBF and JAPAF races): opacity and colour truncation, LOD and shadow budgets on the grid, blob shadow, brake lamp fade, zero disc glow, occlusion totals, empty `_DAM` meshes.

- Content of the environment map: `render-world.md`.

Checked with the Rust renderer (`fr3-render`, tests `render-cars_draws.rs` and `render-cars_pictures.rs`; data from `render-cars_draws.py`, `render-cars_menus.py` and `render-cars_live.py`):

- Draw calls and lamps of random poses, liveries, opacities, lamps, lights and views, from the game's own code in the emulator: 25 races with 148 different cars in four scenes each (100 scenes), more scenes on JAPBF, JAPAF and FLORC, split screen and with a ghost: same draws in the same order, same textures, states and numbers.
- Menu models: turntable (GT90, COBRA, EX at 1280x720), trophy (640x480 and 1280x720), the three areas of INSTR; also in areas of other shapes, with the arguments of `516c90` and `516d80` replaced.
- Screenshots of the running game: at least 99.95 % of the pixels within 2 of 255, except where a lamp query had not finished (`deviations.md`): races at 640x480 and 1280x720, one and two players, with the sun of a split screen; every model of the trophy page and the page of the rewards with a car, cup, shield, trophy and
  the spray can, there with the whole reflection in the floor.
- Races in the course of time (`render-cars_race.py`): from the state of the original the port's own simulation (`fr3_sim::draw::race_draw`) gives the same draws.
