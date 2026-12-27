# Track rendering and full-screen effects

How the original draws a race frame: passes, visibility, materials, light, fog, sky, animated textures, glow.
`render-cars.md` covers cars, lit surfaces, the reflection picture and car shadows. Addresses are `game/fr3.exe`.

**Evidence.** `scripts/reference/probes/render-world_trace.py` runs the original's frame code (`51a750`) on a race
snapshot against a fake Direct3D device and logs every call with the game's call stack. `render-world_shaders.py`
disassembles `game/VSHADERS`, `game/PSHADERS`. `render-world_scene.py` dumps the loaded track, `render-world_census.py`
reads all 127 track folders, `render-world_scan3db.py` reads their scene files (lights, flash points, link types), `render-world_live.py`
photographs races, `render-world_dof.py` depth of field, `render-world_check.py` recomputes queue order, draw-distance factors and flare quads. `render-world_random.py` gives every draw call with its states, samplers and registers for random cameras, one or two players; `render-world_pictures.py --random` screenshots of such cameras;
`render-world_animation.py` the animations over many frames. The port equals the original in all of them: 356 frames on 27 tracks without a difference in the draw calls; screenshots with zoom, roll, split screen, depth of field, cones and tokens at five window sizes; Chrome with WebGL2 and WebGPU (software) gives the same pictures.
Unless marked, values come from these tools with
the shipped settings (all five effects on, pipeline 4 = `[58c89c]`, vertex shaders 1.1 + pixel shaders 2.0).

Notation: D3D9 left-handed view space, z forward, metres; colours 0..1; `x.sat` = clamp to 0..1. The back buffer is
8 bits per channel with **no gamma or sRGB conversion anywhere**: textures, vertex colours and blending are all plain
numbers. Every op below clamps its result to 0..1 when it is a fixed-function texture stage.

## 1. Frame

`51a750` in this order. "Main" is view type 0. View type 2 is the 256x256 reflection picture used by car paint and
glass (`[58fb18]`). View type 1 (a mirror) exists in the code but is always switched off (§9.3).

| # | function | what | target |
|---|---|---|---|
| 1 | `464260` | advance texture and object animation by `passes * tick_dt` (§6) | - |
| 2 | `51a8c0` | clear colour to black, alpha to 0 and Z to 1; sky (§5). Then the same for the reflection view with the small sky | main, then reflection |
| 3 | `515ce0` | each car's shadow picture: 256x256, then a 4-tap copy to 128x128 (§8) | own |
| 4 | `51ac50` | alpha to 0, sun glint sprite into alpha (§4.4); track sectors, glint layer, car shadows, skid marks | main; then sectors + skid marks into reflection |
| 5 | `51af70` | alpha to 0; placed objects, animated objects | main; then a shorter set into reflection (§3) |
| 6 | `51b0b0` | props added by the game modes (cones, gate parts), with a distance fade (§3) | main |
| 7 | `51c3f0` | debug lines (none) | main |
| 8 | `51b160` | cars, opaque parts | main |
| 9 | `51b230` | **all translucent parts of 4..8, far to near, with fog off** | main; then the reflection's own list into reflection (ALASBF trace: the 83 triangles of `WATER`) |
| 10 | `51b300` | specular bloom (§9.1) | main |
| 11 | `51b360` | light flares (§7) | main |
| 12 | `51ba30` | tyre smoke, dirt, snow, sparks, leaves | main |
| 13 | `51bb20`, `51bfd0` | name tags; target markers | main |
| 14 | `51b440` | depth of field (§9.2), frame copy (§9.4) | main |
| 15 | `51b630`, `51b740` | speed streaks, boost blur (`effects.md` §9, §10; `51b8b0` replaces the blur only without render-target textures) | main |

Passes 4 and 5 build a list of objects (`43f990`) and draw it at the end (`43fec0`): inside a pass everything opaque is
drawn by primitive bucket, not in depth order; the Z buffer decides. Z function is LESSEQUAL everywhere, so of two
coplanar surfaces the one drawn **later** wins: base sectors, then glint layer and car shadows and skid marks (which do
not write Z), then objects. The queue is last in, first out (`43fb10`); the lists are then grouped by texture set (base, dark, overlay) in 64 hash
buckets (`448ec0`). The resulting order is fixed and matters for coplanar surfaces. Bucket = (texture record address >> 3) & 63; records are 0xd0.. bytes apart so
that only 8 buckets occur, in the order `(6 + texture index in the set) % 8` for tracks (2 instead of 6 for MISC); parts without a texture come first. Inside a bucket the group made last comes
first; inside a group parts go by ascending first vertex (`4436d0`). Reflective parts have their own buckets, drawn before. The glint layer is a plain chain, last part first (`894784`).
The port reproduces this: all draws of passes 2, 4, 5 and 9 of seven tracks in the original's order (`fr3-render/tests/original_draws.rs`).

The viewport of a view is x = trunc(left), y = trunc(top), width = trunc(right - 0.001 - left + 0.99), height likewise (`515f00`, `441570`; `40a070` cuts): W x H for a whole window, also for the halves of a split screen.
Direct3D 9 pixel centres are at whole numbers: shift by half a pixel on other interfaces.

Camera planes of the main view: near 0.7344412 for the 70 degree camera (`tan(0.4749913559302881) / tan(hfov / 2)`),
far 4000. Projection z: `z_clip = z * f/(f-n) - n*f/(f-n)`, w = z (row in the trace: 1.00018, -0.734576).
Reflection view: same camera position and direction, hfov 100 degrees (1.7453293), vfov 75 degrees (1.3089969),
near 0.25, far 4000, square 256x256.

## 2. The scene

`45e800` (track_load) finds these shapes by name in the track's `bininfo.BIN` (T = track name):

| shape | use |
|---|---|
| `SKYDOME`, `MINI_SKYDOME` | sky of the main view, sky of the reflection view |
| `T_CUT_UP` | the ground: one child per sector |
| `T_REFLECTION` | extra sectors for the reflection view (cell+0x24); **no shipped track has it** |
| `T_OBJECTS` | placed objects (trees, buildings, barriers) and the lights |
| `T_ANIMATIONS` | key-framed objects |
| `T_PARTICLES`, `T_LIGHT_FLARES`, `T_FALLING_LEAVES` | emitters, lamp glows, leaf boxes |

**Grid.** Cell size = the first non-zero `+0x10` of the sector records, else 64 m (64 on every track seen). Origin and size:
`x0 = min_x - cell/2`, `nx = trunc((max_x - min_x)/cell) + 1`, the same in z (min and max of the sector centres). Globals: size `894d38`, origin
`894d3c/40`, nx, nz `894d20/24`, row pointers `894d00`. JAPBF: 32 x 27 cells from (-1760, -288). A cell (0x40 bytes) holds
the sector (+4), its bounding radii (+8 in 3D and +0xc in the ground plane, from the box over the sector and every object of the
cell, distances from the cell centre at y = 0), objects (+0 count, +0x28 list), detail objects (+0x18, +0x2c), "touches an
occluder" (+0x1c), dynamic objects (+0x30).

**Placed objects** are 32-byte records in `T_OBJECTS` (36 at run time): shape, link type (high half of word 1), flags
(word 2), position (+0xc), pitch, yaw, roll (+0x18, stored negated for the first two). The link type decides behaviour
(`45ddd0`):

| high half | kind | behaviour |
|---|---|---|
| 0xffff | normal | plain |
| 0xfffc | two-sided | object flag 0x80: back faces are drawn (cull none) |
| 0xfffd | billboard | object flag 0x20: the rotation is replaced every frame by the camera's own axes without its roll (`4401d0`: a turn by -atan2(-right.y, up.y) about z, times the camera matrix; pitch and yaw stay), position kept |
| 0xfffe | detail | billboard + fading (object flag 0x40); drawn only near the camera |
| any other | dynamic | an object the game can move; put in cell list +0x30 |

Flag bit 0 of word 2: scenery that is left out unless `[894cec]` != 0: drawn with one player, left out with two (the grass of JUNGC has it).
Bit 1: also drawn in the reflection view; **no shipped track sets it**. In the file a record is u32 shape, u16 link type, u16 flags, position, rotation. A sector is used only if its own link type is 0xffff (true
for all shipped sectors).

An object whose far distance is 0 or more than 768 m (0x44400000) is not put in a cell but in the "always tested" list
(JAPBF: 3 mountains, far 900, 1300 and 1600).

## 3. Visibility

**Reflection view, objects** (`466220` with ECX = 1): only the plain cell objects with flag bit 1 (none in the shipped files), but **all** dynamic objects of the visible cells and
**all** always-tested objects, whatever their flags. No detail objects, no `T_ANIMATIONS` objects, no pass 6 props, no cars. (Traces: 1 object draw in ALASBF, 6 in BAYAF.) The draw-distance factor of this view is
k = 3.404, see below, so its far distances are 3.4 times shorter.

**Sectors** (`465d10`). P is the position of the **car that the camera follows** (view+0x298 points to its matrix, `4d6040`; only without one the camera), not that of the camera. Ring number q = 12 (main),
4 (reflection; 3 with two players), from the table at `8f6e70` (highest range setting):

    centre cell = trunc((P - origin) / cell);   R2 = round((q + 0.5)^2)  (156 for 12, 20 for 4)
    for dz in -q..q, for dx in -q..q (clipped to the grid):
        if dx*dx + dz*dz <= R2 and the cell exists
           and sphere(cell centre at y=0, cell+8) touches the frustum
           and sphere(cell centre, cell+0xc) is not hidden by an occluder:
             the cell is visible: draw its sector if sphere(sector, model+0x48) is not hidden and object test below passes
             (a cell with no sector, objects or lamps is skipped)

So the ground is drawn to about 800 m, in cells, not by distance from the eye.

**Objects** of visible cells, dynamic and always-tested objects (`43f990`):

    c = object origin in view space; d = |c|
    draw if d * k <= model+0x4c (the LOD far distance)
        and -c.z <= r and |c.x|*nx - c.z*nz <= r and |c.y|*ny - c.z*nz' <= r     (sphere against near-at-eye, side, top planes)

`r` = model+0x48, from the box over the meshes (`43bcd0`; mesh number 0 means none and counts as an empty box, although slot 0 has a box of 40 km); the side and top planes are those of a view 2 pixels wider and higher than the real one. k (view+0x20, `4359b0`) in the main view is `tan(hfov/2) / tan(35 degrees)` (0.99999976 for the race camera), but 1 when hfov > 70 degrees; with the race camera k = 1 on every
screen shape. Zoomed TV cameras (k < 1) see farther. **This holds for passes 4 and 5 only** (method 3). All other passes of the main view use method 4: k = tan(hfov/2) / tan(35 degrees) * c with no limit at 70 degrees, c = (window width / view width
+ window height / view height) / 2, 0.1 to 2; so 1.5 for the race camera in split screen. It decides for mode props, cars and the opacity of detail objects (below), which therefore can jump at wide angles (JAPAR). In the reflection view (method 4) k = tan(50 degrees) / tan(35 degrees) * c, c = (W/256 + H/256) / 2, at least 0.1 and at most 2, hence k = **3.404** at
640x480 and above (emulated). **There is no fade: objects pop at the far distance.** A cell with
"touches an occluder" also tests each object's sphere against the occluders.

**Movable objects of the track file** are drawn with the cell in which they stood when the track was loaded, wherever they lie now: only `464040` (loading, and `4da670` when a race is
taken down) puts them into the list of a cell (`4641b0`), at the place of the file. The light of an area is looked up there too (`464a00`), and once at creation for the props of modes (`4d9744`); it stays
when they are knocked away. (`render-world_random.py --props`: 18 pictures with all props thrown about, every draw equal bit for bit.)

**Mode props** (pass 6, `516170`): objects that modes put on the track are registered (`515260`) in the grid, in the cell where they stand when the race begins (`515fa0`); they stay there when they are knocked away. For grid cells within trunc(q/4) = 3 of the camera's cell and
distance D (camera to object origin) with D^2 < 22500 (150 m):

    D < 100 m: opaque, normal path;   else opacity byte = 255 - trunc((D - 100) * 0.02 * 255)

An opacity byte other than "off" sends the object through the faded path of `render-cars.md` §4.7. The model's own far distance and frustum test apply as well. Props that belong to the track file (dynamic link types) are drawn in
pass 5 without this fade.

**LOD.** The plugin forces LOD 0. Without it: the first distance in the model's table that is >= d*k (`436320`).

**Detail objects** (0xfffe) are considered only in cells whose centre (y = 0) is nearer than (cell + largest far distance of any detail object) / |k|; the game asserts that it is at most 200 and does not clamp.
From half their far distance they are drawn through the translucent path with alpha multiplied by `2 (1 - t)`,
t = d k / far (.sat), here with the k of pass 9 (method 4), while leaving the solid pass goes by that of pass 5. The factor reaches only lit parts (it is in the material constant, `4419d0`); on additive parts it scales the colour instead (`441020`). All detail objects of the shipped tracks (DESB, JAPAF, JAPAR, JUNGA, JUNGB, JUNGC) are lit.

**Occluders** (`466a80`, `466ce0`): the 28-byte boundary records of the shape `T_CUT_UP`: words 1 and 2 = start x, z; 3 and 4 = direction x, z; 5 = length; end = start +
direction * length (runtime: 0x38 bytes at `8957cc`). An occluder hides a sphere (centre c, radius r) when all hold, planes measured from c: the sphere is
wholly on the far side of the wall's vertical plane from the camera, and wholly inside the two vertical planes
through the camera and the wall's two ends (each |distance| >= r). Height is ignored. JAPBF has 9.
Because height is ignored, a tall object behind a low wall disappears in the original; port the test to be exact.

## 4. Materials

### 4.1 Part descriptor (3dobjs.XBX, same bytes at run time)

| offset | content |
|---|---|
| +0 | flags f |
| +1 | flags g |
| +2 u16 | base texture, 0xffff none (then the 8x8 **white** texture `[63a030]`) |
| +4.. | vertex count, strip count; after loading +8 first vertex, +0xa vertex count, +0xc first index, +0xe triangles |
| +0x10 | words in this order: g&8: 5 bone words; g&1: texture transform index; no texture or f&6: colour ARGB; f&8: specular ARGB; f&0x10: reflection; f&0x80: dark texture (high half); f&0x40: overlay texture (high half) |

f: 0x01 additive, 0x02/0x04 uses the colour word (0x04: self-lit), 0x08 specular, 0x10 reflective, 0x20 no effect, 0x40 overlay, 0x80 dark
map. g: 0x01 animated UV, 0x08 skinned. The part decoder (`441020`) and the list builders read no other bit of f or g, so 0x20 and the other g bits can be ignored for drawing (g & 6 often marks sectors, g >> 4 has many values;
their purpose in the exporter is UNVERIFIED). Of the colour word prelit parts use only the alpha, as the alpha of all vertices (matters for translucent parts).

Slot header flags (u16 at +0x2a for group 1, +0x3a for group 2): bit 0 **prelit** (vertex word is a colour; else a normal), bit 7 positions are world positions (draw
with the identity matrix, add the slot's X/Z offset), 0x100 skinned. Group 1 is opaque, group 2 (count +0x38) translucent. This header bit, not a
heuristic, decides prelit.

Vertex colour: file bytes are R, G, B, A. The loader stores `c - (c >> 7)` for R, G and B (127 -> 127, 128 -> 127, 255 -> 254). **The alpha of the file is not used**: every vertex gets the alpha of the part's colour word (`444630`, `7ba49b`), 255 for parts without one (e.g. 0x7f on SHADOW_SKIDS6_DARK of TMONZA). UV = i16 / 2048.

### 4.2 Samplers

Texture flags word of `textures.DXT` (`44280a`..`4428d9`; the runtime byte is at texture+0xb):

| file bit | runtime | meaning |
|---|---|---|
| 0x20 | 8 | clamp U (else wrap) |
| 0x40 | 0x10 | clamp V (else wrap) |
| 0x80 | 0x20 | linear min and mag (else point) |
| 0x100 | 0x40 | mip maps, linear between levels (else only the top level is used) |

Formats (`4252d0`, table `63a038`): DXT textures stay as they are. Uncompressed ones (flag 0x10) become X8R8G8B8 (class 1, 5), A8R8G8B8 (class 3) or, for class 2, **A1R5G5B5**: each channel cut to 5 bits, alpha on from 128 (`424bd0`; e.g. ROCK_BANNERS_LAYERED of TROCK).

Bits 0x200, 0x800, 0x1000 have nothing to do with addressing. **No anisotropy**: the plugin turns linear min filters into anisotropic ones and sets MAXANISOTROPY to 16 when it has made the device, but the game's own set-up sets it back to 1 afterwards (`415a08`); pictures agree. The bias given for every world
texture is stage state 8 = -1.0 (0xbf800000): **LOD bias -1** on stage 0 of main and reflection views (`51ac50`, `51af70` set it; pass 2 inherits it);
other stages 0. Overlay textures are drawn from the top level only (mip filter forced to none); the dark map is forced to wrap.

### 4.3 Prelit opaque parts (`45aef0`): almost everything on a track

Cull back faces (cull none for two-sided objects), Z test and write, no blending, alpha test on. Vertex shaders `prelit/t1, t2, t3, t3nodark`.
v = vertex colour, T0 = base(uv0), D = dark(uv1), O = overlay: uv2 when the vertex has three UV sets (40 bytes), with or without a dark map (shader `t3nodark` skips uv1), else uv1:

    c = (T0.rgb * v.rgb).sat ;  a = T0.a              (vertex alpha is NOT used)
    if f & 0x80:  c = (c - D.rgb).sat                 (SUBTRACT)
    if f & 0x40:  c = O.rgb * O.a + c * (1 - O.a)     (BLENDTEXTUREALPHA)
    discard unless a >= 127/255                       (for every part, whatever its texture format)
    out = lerp(fogColour, c, F)                       (§4.6)

The overlay textures are painted ground shadows and lines (`SHADOWS`); no lighting is applied at all: the baked
vertex colours are the light. The base texture's alpha test uses the 8 bit value: `a8 >= 127`.

**Animated UV** (g & 1): `uv = (u, v, 1) * M` with M of §6 (shader `t1_tt`).

### 4.4 Sun glint on the ground (f & 8 without f & 0x10)

Two steps. (The track light's colour with alpha is used when SKYDOME has no `SPECULAR_REFLECTION` light.)

1. Before the sectors, one quad with texture `SPECULAR_SPRITE` is drawn into the **alpha channel only**, no blending, no Z (`446ea0`).
   P = camera position - 4000 * D, D = sun flare direction (§4.7); q = normalise(P.x, 0, P.z) * 4000, taken as a world position (sic);
   its screen position is the centre; half width = half height = half the view's width in pixels (no aspect
   correction, not rotated). Nothing is drawn if q is behind the camera or |P| <= 0.01.
2. After all opaque sector parts, each part with f & 8 and not f & 0x10 is drawn again (shader `spec1`): texture `TRACK_SPECULAR` on uv0, wrap, colour
   S = specular light colour (`894de4`, §4.7). Z test, no Z write, blend src DESTALPHA, dst ONE, alpha test `a8 >= 1` with
   a = tex.a * S.a, fog as usual:

       screen += lerp(fogColour, tex.rgb * S.rgb, F) * alphaBuffer

The alpha buffer is cleared again before pass 5, so the glint does not feed the bloom. Only pass 4 of main views has the glint: its switch (`4419b0`) is off for reflections and stays off after pass 4, so objects with f & 8 (boats and
houses of FLORC) have none.

### 4.5 Reflective parts (f & 0x10): windows on the FR2 tracks

Drawn before all other parts of their pass, only when the texture `TRACK_REFLECTION` exists (`459e60`; without it they are not drawn at all). 123 track folders have the texture; most FR2 city, beach and oval tracks have reflective parts (`render-world_census.py`): mostly windows and shop fronts.

1. Shader `refl`: texture `TRACK_REFLECTION` on uv0 (wrap, linear, no mips), Z write on, no alpha test, blend src ZERO, dst SRCALPHA with
   a = tex.a * 128/255: `screen = screen * a`. What was there is the sky and, in pass 5, the ground sectors: the window shows a darkened view of what lies behind it.
2. All reflective parts again as in 4.3 but blended ONE, ONE and **without the alpha test**: `screen += out`, fog included.

A part with f & 8 and f & 0x10 gets no glint.

### 4.6 Fog

`462600` reads `3DDATA\TRACKS\CONFIGS\<track>.CFG`. Lines are matched case-insensitively at the start; lines starting with `//` are skipped.

| line | default | use |
|---|---|---|
| `FOG: d r g b` | 0, 0 0 0 | colour, and alpha = trunc(d * 255) |
| `CAR_HEADLIGHT_STRENGTH` | 1.0 | head light pools |
| `TRACK_WETNESS` | 0 | **read, never used** |
| `SUN_FLARE_SIZE` | 0.25, at least 0.0001 | §7 |
| `HEAT_HAZE_STRENGTH` | 0 | §9.3, never visible |
| `SNOW_DENSITY` | 0 | snow |

Start is always 45 m, end 550 m (`894e1c`, `894e20`; the variant without the fixed end is only used by the old
pipelines). With A = alpha8 / 255 and z' the **projected z** (`z * f/(f-n) - n f/(f-n)`, about 0.73 m less than the depth):

    F = max( z' * (-A / 505) + 45 A / 505 + 1 , 1 - A )      per vertex, linear across the triangle, .sat per pixel
    out = fogColour + (c - fogColour) * F

(The clamp to 1 comes after the interpolation in the reference, which is Wine; with a clamp per vertex large triangles come out up to 3 levels foggier. Whether Windows drivers clamp per vertex: UNVERIFIED.)

So the fog never exceeds A: at 550 m and beyond every pixel keeps 1 - A of its colour. The sky gets the same formula, hence F = 1 - A
everywhere on the dome. Additive parts use black as the fog colour. Example constants (JAPBF, `FOG: 0.25 128 180 209`, A = 63/255): slope
-0.000489225, offset 1.02202, floor 0.752941, colour (128, 180, 209)/255.

With an alpha byte of 0 (`FOG: 0.00 ...`, e.g. WATAF) fog is off in all passes (`515bf3`).

Fog is **off** for all translucent parts, flares and particles (fog mode 2 set by `51b230`), except the cloud layer of the sky.

### 4.7 Lights

`462170` takes two records out of the scene file, both by light type name (`bininfo` table 6), as 0x5c-byte light records of a shape: +0 position, +0x10
direction (xyzw), +0x30 colour RGBA, +0x40 ambient RGBA, +0x54 light type index. Colours become bytes with trunc(255 x).

* Track light: `SUNLIGHT` in `T_OBJECTS`: direction L (pointing **away** from the sun), colour, ambient. Without it: L = (0, -1, 0), colour RGBA (128, 0, 128, 0), ambient (128, 0, 128, 128) (sic); every shipped track has one.
* Flare: `SUNLIGHT` in the **SKYDOME** shape: D = normalise(-position); colour from +0x30, alpha 255. No such light: no flare. The glint sprite is then still drawn from the stored position, which is (0, 0, 0) at program start (nothing drawn)
  but **keeps the value of the last frame of the previous track that had one** (`465440` is its only writer; live: TMONZA after SANTA1F has a glint on the road, TMONZA alone has none). 30 folders have none: ALASBF/R, ALASCF/R, BAYC, ICECF/R, JAPAF/R, JUNGB, SPRING, SPRING2, SUN1F/R and most of the `T...` circuits.
  There is one stored position for both players: in split screen both glints use the camera of player 2 (written last in pass 2).
* The alpha of the ambient colour scales all reflections (`441a50`): full on JAPBF, 0x60/255 on DESA.
* Glint colour: `SPECULAR_REFLECTION` in SKYDOME, its +0x30 colour with alpha; else the track light's colour.

* **Light areas**: every light of `T_OBJECTS` whose word 10 names a group of triangles (`461c30`, in x, z; cells without ground know none, and a cell gets a triangle only if all its corners lie in the cell or one of its sides crosses a side of the cell (`461f20`): **a triangle around a whole cell is forgotten**, there the track's light holds). The first light, in file order, with a triangle around the position holds (`465550`, only one winding counts). Movable objects
  (list `894d0c`) and props of the modes take its raw numbers at once wherever they stand (`464a00`; e.g. the markers of TMONZA, TSPRING, TSEBRING); placed scenery always has the global light; cars blend (`render-cars.md` 6).

They light only parts with normals (cars, cones, a few props) and give the bloom its colour. They do not touch prelit parts.

### 4.8 Lit parts (slot flag bit 0 clear)

A few props, cones, all cars, and some skydomes. Shaders `unlit/*` with pixel shaders 2.0. The formulas (diffuse, reflection, highlight, Fresnel) are in `render-cars.md` §4. For the world this matters:

* The picture that glossy parts reflect (`[58fb18]`, one for each player: `[7ba4f0 + 4 player]`) is switched off for passes 2, 4 and 5 (`442e90(0)`): ground and scenery reflect **black**, highlights work. Cars and translucent parts
  use the picture of their player. Mode props use the one that was set last, that of the last player, in the frame before.
* f & 0x80: not drawn (`459e20`).
* f & 4 or f & 1 ("self-lit"): colour = texture * colour word (or white), no light. Skydomes are this.
* else colour = texture * (sun.rgb * max(0, dot(n, -L)) + ambient.rgb) * colour word, clamped per vertex, then fog. No hemisphere term.
* opaque parts without f & 8 and f & 0x10 use the alpha test `a8 >= 127`; with them there is none and alpha is written (0 + highlight).

### 4.9 Translucent parts (group 2)

Queued per object, sorted by the distance of the object's origin from the eye, far to near (`43fb40`), inside an object in file order (for models whose nodes the game moves, such as cars: nodes in reverse order). Objects at equal distance: the insertion starts at the object queued last (the cursor). New distance >= cursor's:
walk to farther ones until new <= node, insert **after** it in draw order. New < cursor's: walk to nearer ones until new >= node, insert **before** it. So a run of equal objects is drawn in queue order. Vectors (distances in queue order -> indices in draw
order): 5 5 5 -> 0 1 2; 5 9 5 -> 1 2 0; 5 1 5 -> 0 2 1; 5 5 9 5 1 5 -> 2 3 0 1 5 4; 5 1 5 9 5 -> 3 4 0 2 1. (Queue order is the opaque draw order, itself last in first out.)
 Z test on, Z write off, **no alpha test**, no fog. Prelit (`t1` or `t1_tt`, one texture only: dark and overlay maps are ignored):

    src = (T0.rgb * v.rgb, T0.a * v.a)
    f & 1 = 0:  screen = src.rgb * src.a + screen * (1 - src.a)
    f & 1 = 1:  screen = src.rgb + screen                         (alpha ignored)

### 4.10 Numbers

What reaches the shaders decides about single steps of the colours on the ground near the camera, where a texel covers many pixels: matrices that are off by the last bit changed 3 to 7 % of the pixels by 1.
The port has them bit for bit (`fr3-render/tests/original_draws.rs`, files `_exact-`, made with `render-world_random.py --exact`):

* `42c5b0`, `42c880` store every partial sum. c3..c6 = transpose(P) * transpose(M V), in this order; V is the rotation of the camera alone, M has the place relative to the eye, `sub` first.
* The place in the axes of the camera (`43ed20`) is made of dot products (`42b8f0`, y first). Nodes of an object add up in these axes (`4407b0`, `4413f0`) and are turned back into those of the world. Translucent
  pieces (`440bf0`) keep only that place and turn it back too.
* The horizontal angle is `degrees * 0.017453292` cut to single precision (`4d616c`). The plugin's angles (P:bea0) are rounded to the nearest, and sine and arc tangent are those of its C library in double precision.
* Direct3D shifts by half a pixel after the shader: `x += w / width`, `y -= w / height`. As a part of the matrix it is rounded in another way. (A shift of 63/128, which Wine is said to have, gives 68 to 92 % equal pixels.)
* Bloom and the blur of the car shadows read four places between texels (`44d740`, `448c90`): the coordinates are made at the corners of a strip of two triangles.

* Each view has its viewport (not only a part of the target that its matrix leads to): in split screen the rounding shows otherwise.
* Vertices in pixels go through the matrix of the reference's Direct3D: `x * (2 / w) + (1 - 2 left - w) / w`, then `/ rhw`. Skid marks and the racing line are given in world places with SetTransform (WORLD minus the eye,
  VIEW, PROJECTION): first to the eye, then the projection.

With that the pictures of the track differ from the original's in 0 to 20 of 307200 pixels (nine scenes of `original_pictures.rs`), those with
cars and effects in 1 to some hundred, nearly all by 1 of 255 (Mesa's rasteriser on both sides, through OpenGL there and Vulkan here). All constants of cars, their shadows on the ground, track, props and objects on paths are equal bit
for bit on JAPBF, NTOWN1R, FLORB, SANTA1F and DESB (`render-cars_draws.py`, `render-world_random.py` with `--exact`; what is in view and the walls and cells too: `render-world_borders.py`, `render-world_grid.py`). The emulator's
sine and cosine of angles below 1e-8 are not those of a processor; the probes correct that.

## 5. Sky

`SKYDOME` is an ordinary model drawn with the camera's rotation but no translation (`437300`), first in the frame, its opaque part with Z off, the clouds with Z test but without Z write, so everything
else covers it. Its opaque parts are self-lit (`luminous`: texture * colour word; DESA, JUNGC) or prelit (`t1`: texture * vertex colour; JAPBF, WATAF); then its translucent parts
(clouds) alpha blended in file order. Fog is on for both: F = 1 - A for vertices beyond 550 m, the near formula otherwise. LOD 0, no distance
or frustum test. Every track has one: **there is no gradient sky**. The dome of JAPBF: 192 opaque triangles + 3 cloud parts; DESA: 8 textures
`DESA_SEG1..8`, 352 triangles. The reflection view draws `MINI_SKYDOME` (one texture `MINISKY`, 12 triangles) the same way.

## 6. Animation

Per frame dt = passes * tick_dt (stops with the race's time).

**Texture transforms** (`464260`): the names are `bininfo` table 4; a part with g & 1 names one by index. Phase p starts at 0. The matrix of a
frame uses p before the step:

| name | (u, v) becomes | then |
|---|---|---|
| WATERFALL | (u, v + p) | p -= 0.6 dt; while p < -1: p += 1 |
| WATER | (u, v + p) | p -= 0.3 dt, same wrap |
| ARROWSLEFT | (u + trunc(4 p) / 4, v) | p += 1.0 dt; while p > 1: p -= 1 |
| ROTOR | turn by a = 2 pi p about (0.5, 0.5): u' = cos a (u-.5) + sin a (v-.5) + .5, v' = -sin a (u-.5) + cos a (v-.5) + .5 | p += 5 dt; while p > 1: p -= 1 |
| SURF | (u, v - 0.075 (1 + sin 2 pi p)) | p += 0.1666667 dt, no wrap |
| WAVES | (u, v + p) | p -= 0.325 dt, wrap as WATERFALL |
| WAVES2 | (u, v + p) | p -= 0.055 dt, wrap as WATERFALL |

Any other name: identity. The function runs in every drawn frame, also in one that shows no new step (dt = 0: high frame rates, pause). Such a frame shows the matrix of the present phase,
that is the one that the next step shows too. 600 frames with mixed steps on PACBR: `fr3-render/tests/original_animation.rs`, equal bit for bit.

**Frame textures** (`462cc0`): texture `ANIMATED<n>` (n 1..16) is replaced everywhere by `ANIMATED<n>_<k>`, k = 1.. up to 32. Every period the index
advances (first change shows k = 2, after the last comes k = 1; before the first change `ANIMATED<n>` itself shows). Periods in
seconds: n = 1: 0.25, 2: 0.125, 3: 0.375, 4: 0.1, 5, 6, 7: 0.06, 8: 3.0, 9: 0.1875, more: 0.25.

**Animated objects** (`T_ANIMATIONS`): the shape's path (runtime record, 0x28 bytes at `894d10`) is a key-framed transform from the camera data of the
target shape (0x68-byte records, `4380e0`, `438280`). An animation whose record has no trigger loops from the start of the race. One
with a trigger box (index at +0x54) is hidden, starts when the main camera enters the box (`464910`), plays once and hides again; it can
start again only after the camera has left the box. The box test ignores height. A looping animation shorter than 0.01 s stays at time 0. Skeleton animation inside the object advances by the same dt and loops; so do the skeletons of ordinary
placed objects (list `894d14`), all from time 0 at the start.

**A race made again** (RESTART, RETRY, VIEW REPLAY): `49f610` calls `461920` in place of the track load. Paths, phases, skeletons and the leaves in the boxes go on from where they were; only the frame
textures get index and timer 0 (`462cc0`), while the texture that is shown stays the one of the old race. (Live: `render-world_again.py`, ENGBF.)

## 7. Flares

All flares (`446520`) are screen quads, additive (ONE, ONE), Z test **off** (the occlusion query replaces it), no fog, texture x colour, clamp state of the texture, no mips. Types (table `58299c`, flags in its second word: 1 directional, 2 fade, 4 screen-sized, 8 occlusion query,
0x20 lens ring; the two last words, 180..250, 100..120 and 40..200, are read by nothing):

| type | texture | behaviour | occlusion quad half size |
|---|---|---|---|
| 0 | SUN_FLARE | screen-sized, query | 8 |
| 1 | none loaded | query | 4 |
| 2 | HEADLIGHT_FLARE | directional, fade, query | 4 |
| 3 | REARLIGHT_FLARE | directional, fade, query | 4 |
| 4 | CAMERA_FLARE | fade, **no query** | 0 |

**Off screen** (`446200`): with m = table half size, nothing is drawn when the flare's *centre* is outside x -m/640 .. 1 + m/640 or y -m/480 .. 1 + m/480 of the view, or its view depth is < 0.0001. So the sun glare vanishes at once when the sun's centre is
more than 8/640 of the width outside the picture, however large the quad is.
The place is divided by the size of the view **without taking off where the view begins** (`4462f2`..`446311`: x / width, y / height with x, y in the window). In split screen the lower half (y from 240 to 480 at 640x480) therefore has y / height from 1 to 2: **player 2 sees no sun and no lamps**, except those whose
centre lies in the picture of player 1 (y -m .. 240 + m), which are cut off at the edge of his view (emulator, every lamp of a split-screen race; pictures of 15 split screens).

**Visibility**: a small quad (table size, in 640x480 units) is drawn against the Z buffer with an occlusion query; its depth is that of a point **1.5 m nearer** to the camera than the flare (`z_ndc` below is this depth too);
visible = drawn pixels / quad pixels, .sat. The result of the **previous finished** query is used, so it lags a frame or more.
The quad's depth lies below 0 for a lamp less than 2.2 m away (1.5 m behind the near plane): it is clipped away and counts nothing, so such a lamp has no flare (the attract demo of `race_pictures.rs`: six lamps right before the camera, no haze).
Original bug: while a query is unfinished `41e6e0` stores an unset word of the stack as its pixel count (seen: 1034918667), which counts as fully visible: a hidden sun can shine through a building for a frame. Pictures taken in such a frame differ (`deviations.md`). In split screen both suns use the same query (slot 0, last argument of `46edd0`), and so do the lamps of a car.
When a test is over before the next flare asks (always so in the running reference after a few pictures; counts recorded at `44767c`), **each view shows the answer of the test before, that of the other view**: with the sun in the picture of player 1 and over that of player 2, whose test has no pixels because the quad lies
outside his view, the sun of player 1 is gone and its lens reflections shine in the view of player 2.

**Size and colour** (`445c10`), h = half size in pixels, focal = H / (2 tan(vfov/2)); every byte product is truncated:

    start:        a = trunc(alpha * visible)
    plain:        h = size * focal / z ;  colour = rgb, unscaled
    screen-sized: h = size * viewHeight ;  rgb *= a / 255
    directional:  d = min(0, dot(dir, camera forward)); p = d^4 ;  h *= p ; a = trunc(a * p * visible) ; rgb *= a / 255
                  (**visible counts twice**, squared) ; the quad is turned by the angle 3 p (corner offsets h (cos 3p +- sin 3p))
    fade:         rgb and a *= min(1, (0.997 - z_ndc) * 50), at least 0      (race camera: full to about 33 m, 0 from about 232 m)

The size of the view in all of this is that of `73a470`: right and bottom are 0.001 smaller (639.999 x 479.999), also in the middle of the picture to which every flare is projected; only the
rings take the whole width of the window. A flare or a lamp is two triangles `0 1 2, 2 3 0`; a ring begins at its upper right corner, goes `0 1 2, 0 2 3` round to the left and has rhw 0.1. (With the port's flares
so, the pictures with lamps and sun are the original's but for one pixel.)

Sun: position = camera - 4000 D, colour = flare light colour, alpha 255, size `SUN_FLARE_SIZE`.

**Reflections in the lens** (`4472c0`, table `582908`), main views only: textures `LENSE_REFLECTION` (0) and `LENSE_REFLECTION2` (1), which only some tracks have (BAYAF). For each sun flare with visible > 0, nine squares on the line through
the sun (sx, sy) and the middle of the view (mx, my) = (width / 2, height / 2), which is counted from the corner of the window also for the lower half of a split screen: centre = m + (s - m) * a, half side = b * view width * SUN_FLARE_SIZE, colour = trunc(c * visible), additive, no Z, picture 0 first, filter as the texture says (mips, bias -1; the flares themselves have no mips):

| texture | a | b | c (RGB) |
|---|---|---|---|
| 1 | 1.2 | 0.21 | 7c 5a 28 |
| 0 | 0.5 | 0.32 | 28 28 5c |
| 0 | 0.4 | 0.17 | 50 50 5a |
| 0 | 0.185 | 0.1 | 70 40 40 |
| 0 | 0.05 | 0.01 | c8 c8 c8 |
| 0 | -0.18 | 0.025 | 64 64 64 |
| 0 | -0.48 | 0.28 | 28 19 0a |
| 0 | -0.55 | 0.185 | 50 3c 19 |
| 1 | -0.96 | 0.6 | 1c 28 18 |

**Crowd camera flashes** (type 4): the points are the point list (shape record +0x28) of `T_CUT_UP`, attached to their cells (`462940`). **No shipped track has any point, so none is ever drawn.** For completeness: timer t starts at rand15/32767 * 8.1 s, t -= dt each frame, below 0 it becomes
3.1 + 5 * rand15/32767; in a visible cell with t <= 0.1 a white-grey flare of size 2.0 m, all four bytes trunc((0.1 - t) * 10 * 255), is added (`465d10`; rand15 from the generator `58f3d4`).


Street lamps: every child of `T_LIGHT_FLARES` (only ALASCF and ALASCR) is a point with a radius in metres in its first rotation field (+0x18). For each
visible cell (`469750`, `447b70`) a white additive quad of texture `TRACK_LIGHT_FLARE`, half size = radius * focal / z, is drawn at the point's depth
with the normal Z test, no occlusion query, no fog, no fade.

## 8. Car shadows on the ground

See `render-cars.md` §8. For the world: a shadow is drawn by drawing the **sector's own triangles** again (`45a8e0`, shader `shad_1t`) with projective
UVs, right after the opaque sector parts and the glint layer: colour black, alpha = shadow picture alpha, SRCALPHA/INVSRCALPHA, no Z write, alpha test `a8 >= 1`,
fogged. So shadows fall only on sector geometry, never on placed objects or cars. Cars that get no own picture use the texture `SHADOW` the same
way. Skid marks (`46f400`) come next: alpha blended, Z tested, no Z write.

## 9. Full-screen effects

### 9.1 Specular bloom: on in every race

Only while the view of player 1 is on (0x51b303 asks for `[8f3600]` and `[8f389c]`): when a race for two is over and its pages stand over the view of player 2 alone, or in a replay
that shows his view (F1), there is none (`menu_walk.py` split_race). The start of animated objects goes by the camera of player 1 in any case (0x51a798).

Source: the alpha channel of the frame after pass 9. Alpha was cleared before pass 5; only lit parts with f & 8 or f & 0x10 (car paint,
glass) write it: `2 pow(...) * highlight.g` (`render-cars.md` §4). Four
pictures 256, 128, 64, 32 square; linear, clamp.

    B0 = sum over 4 taps ( frame.alpha at uv +- (1/W, 1/H) ) * 64/255        rgb = the same value
    Bi = sum over 4 taps ( B(i-1) at uv +- 1/size(i-1) ) * 64/255            i = 1, 2, 3
    for i = 2, 1, 0:  Bi = sum over 4 taps ( B(i+1) at uv +- 0.5/size(i+1) ) * 56/255  +  Bi * 48/255
    frame.rgb += B0.rgb * sunColour.rgb                                        (`894ddc`, §4.7), alpha not written

The tap offsets are (-,-), (+,-), (-,+), (+,+). Each sum saturates at 1 after every tap. Offsets read from the vertex data at 640x480: down 1/640 x 1/480,
then 1/256, 1/128, 1/64; up 1/64, 1/128, 1/256; final 0. Picture sizes do not depend on the screen size.

### 9.2 Depth of field: only with the TV cameras

On when there is one player and the director is in TV mode (director +0x44 = 1, set with the mode by `4e5280`); off in driving views. Photographed live by setting the flag on the start line of DESA (`render-world_dof.py`): everything behind about 30 m is soft, the near car and road stay sharp. The frame is copied, linear, to a picture of half
width and half height, and that picture is drawn back over the whole screen, opaque, linear, clamp, at the depth of 30 m with the Z test on: every pixel **farther than 30
m** is replaced by the half-resolution picture; nearer pixels stay sharp. There is no gradual blur (the blur and distance arguments the caller computes
are ignored: `44bfa0` stores 1.0 and `44bfc0` stores 30.0). It is drawn twice, which changes nothing. It writes Z (0.9757).
The first picture of a replay has it too, though its camera still is the one from before the TV mode (`menu_walk.py`).

### 9.3 Heat haze: never visible

`44b340` is a complete effect (a wobbling 49-row mesh), but `51b440` enables it only for views of type 1, and nothing ever switches such a view on (all callers of `516b50` pass 0 for
type 1; `4d5eef`, `4d6113`, `4e5c34`). For the main view it is switched off explicitly. Live, DESA (strength 0.95) with the director's haze flag +0x48 = 1 looks the same as without. A rebuild must not draw heat haze.

### 9.4 Frame copy

`44c6d0` copies the frame through a picture with alpha `[58c7c4]` = 1.0, opaque: no motion trail in races. (0 only during loading.)

Gamma: `SetGammaRamp` is never called while drawing; no gamma option exists. Fade colours and the loading picture belong to the UI.

## 10. Test vectors

**Fog** (JAPBF: A = 63/255, near 0.7344412): z' = 1.0001835823 z - 0.7345759869.

| depth z m | 10 | 45 | 45.726 | 100 | 200 | 300 | 550 | 551 | 1000 |
|---|---|---|---|---|---|---|---|---|---|
| F | 1.000000 | 1.000000 | 1.000000 | 0.973443 | 0.924511 | 0.875580 | 0.753251 | 0.752941 | 0.752941 |

**Texture transforms** from the original code (`render-world_vectors.py`), dt = 0.0166 s, phase 0 at start; matrix after 31 steps:

| name | phase after | u' | v' |
|---|---|---|---|
| WATERFALL | -0.3087599 | u | v - 0.2987999 |
| WATER | -0.1543799 | u | v - 0.1493999 |
| ARROWSLEFT | 0.5145997 | u + 0.25 | v |
| ROTOR | 0.5729988 | -0.9980263 u + 0.06279759 v + 0.9676143 | -0.06279759 u - 0.9980263 v + 1.030412 |
| SURF | 0.08576659 | u | v - 0.1123639 |
| WAVES | -0.1672449 | u | v - 0.1618499 |
| WAVES2 | -0.02830299 | u | v - 0.02738999 |

Frame texture with 3 frames, period 0.25, dt = 0.1, picture after each step: own, own, _2, _2, _2, _3, _3, _1, _1 (53 bits, chopped).

**Detail fade** (JUNGC grass, far 100 m): object at view position (-15.9759, 2.24875, 88.6715) gets alpha 0.197455; (-14.8618, 1.87565, 83.1064)
0.311087; (2.58221, 1.0697, 71.4521) 0.569865.

**Draw-distance factor** k: main view 1.0; reflection 3.404.

**Flare quads** (`445c10`; centre 320, 240; focal 457.0074; first corner, second corner, colour ARGB):

| type | size | visible | colour | dot(dir, fwd) | z_ndc | z | result |
|---|---|---|---|---|---|---|---|
| plain | 2 | 1 | ff806040 | - | 0.99 | 10 | (228.5985, 148.5985) (411.4015, 148.5985) ff806040 |
| fade | 2 | 1 | ff806040 | - | 0.99 | 100 | (310.8599, 230.8598) (329.1401, 230.8598) 592c2116 |
| screen-sized | 0.25 | 0.5 | ffc0ffee | - | - | - | (200, 120) (440, 120) 7f5f7f76 |
| directional + fade | 1.2 | 1 | white | -0.9 | 0.99 | 10 | (367.1046, 220.7533) (339.2467, 287.1046) 3a3a3a3a |
| directional + fade | 1.2 | 0.5 | white | -0.9 | 0.99 | 10 | same corners, 0e0e0e0e |
| directional + fade | 1.2 | 0.5 | white | -1 | 0.99 | 10 | (382.0312, 286.5530) (273.4470, 302.0312) 16161616 |

Flare at z = 100 m: z_ndc 0.992726 (without the 1.5 m it would be 0.992838). Screen x 644.475 of 640: drawn with table size 8, not with 4.

**Glint quad** (JAPBF snapshot, 640x480): camera (-897.33405, -13.12217, 269.6727), D = (0.5118123, -0.3506812, 0.7842644), view rows right
(-0.98905, 1.46635e-10, -0.14758), up (-0.00456125, 0.999522, 0.0305684), forward (0.147509, 0.0309069, -0.988578): quad (400.72, -68.062)..(1040.7, 571.94).

**Loaded values** (live): fog word ARGB: DESA `0.05 225 230 255` -> 0ce1e6ff; BEACH1F `0.20 255 255 179` -> 33ffffb3; DTOWN1F 2dffffb9; JUNGC 2d0080c0.
Grids: DESA 37x26 from (-1248, -736), WATAF 17x14 (-544, -480), BEACH1F 32x17 (-928, -480), DTOWN1F 18x25 (-544, -800), JUNGC 36x22 (-1568, -992).
Track light L, colour, ambient: DESA (-0.81954, -0.41672, 0.39332) 65b2b2b2 604c4c4c; WATAF (0.81427, -0.51734, -0.26329) a5f8f2d7 b2719fd4; BEACH1F (0.13795,
-0.43273, -0.89091) 7f4c4c4c 7fb2b2b2; JAPBF (0.34892, -0.5, 0.79263) cbb2b2b2 ff494949.

**Frame size** (draw calls in one frame of the race view): JAPBF about 330 mesh draws; the full call logs can be made again with the trace script.

## 11. Whole races compared

`scripts/reference/probes/pictures-standard_live.py` lets the plugin's own function (P:8590) draw every step of a race of the running original and keeps some of the pictures with the state that they
show; `fr3-play/tests/race_pictures.rs` makes the same race from the files, drives it with the same controls and draws every step with HUD, shadows, reflections, effects and lens flares, nothing left out.

| 640x480, 36 scenes on 30 tracks, 512 pictures | 1280x720, 8 scenes on 7 more tracks, 89 pictures |
|---|---|
| intro, countdown, GO, driving, ramming, cars thrown about, the finish; every camera and both looks behind; RACING, ELIMINATION, DUEL, TIMEATTACK, a race of the COLLECTION; three replays, one with F2, the attract demo; snow, dust, spray, sun and lamp flares, water, skid marks, props | the same with snow, bonnet view, ELIMINATION, DUEL, dust, looks behind and a replay |
| 99.993 % of the pixels within 2 of 255 on average, 99.85 % in the worst picture | 99.985 %, 99.81 % |

The numbers of the world are equal bit for bit in every picture.

`pictures-sweep.py` then went once over **all 122 tracks that the original can load and all 148 cars** (640x480, six cars to a race, 752 pictures: the cameras of the intro everywhere, countdown, start and a second and a half of
driving on the first 44): every number equal, 99.994 % of the pixels within 2 on average, 90 pictures of a hundred above 99.99 %. The worst are towns with many trees (SANTA1F 99.69 %, DTOWN2F 99.72 %, NTOWN3F/R 99.83 %): leaves in one plane.

What still differs are single pixels where two surfaces lie in one plane (crossed leaves of trees, lamp glasses, the pin stripes of SUPERCHIEF, at most 0.15 % of a picture; which of them wins changes from step to step in the original too) and 1 or 2 of 255 on near
ground: roundings of the two rasterisers. A track without a sun of its own shows the glint of the race before (4.7), so the probe hands its place over.
**The special modes and split screen** (`probes/pictures-special_live.py`, the same test): OVERTAKE, DRAFTING, RACELINE, RELAY, DRIVING_SKILLS and SECONDS_OUT with one and two humans, RACING and RACING_BOOST with two; 680 pictures at 640x480, 136 at 1280x720, on 24 tracks.
All numbers of the world are equal in every picture, particles included (but for a leftover of a light in two pictures that were recorded before the probe held the way per step, below); 99.99 % of the pixels are within 2 of 255 on average, 99.71 % in the worst picture (leaves on SANTA1F), 99.92 % in the worst one elsewhere.
RACING_BOOST in split screen has 98.4 to 99.3 % while the blur runs (99.96 % within 8): it feeds on more pictures than the probe draws before one that it keeps. RACELINE, drawn whole, has 99.98 % there.

A third of these scenes, and `halfway`, show **cars and cameras halfway between two steps**. There, too, everything is equal, the smoke of the exhausts included, which begins where the car was drawn last. For that the probe has to hold what the plugin takes from the pace of the machine: the part of the way, and how far a
thing can move in a step (P:b9a0, 2.5 m at 60 Hz, but 150 m on a machine that needs a second for one: then a car that is put somewhere is drawn on its way).
After menus the first pass of a race is the exe's own: the picture of the first place, the first tick, and the next tick without a picture before it, whose time no picture gets.
Not among these scenes: the ghost of TIMEATTACK, the view of a player who is out in ELIMINATION, and the race behind the pages of the results.

**The program itself** (`probes/menu_walk.py`, ways `race_whole`, `ghost`, `out`): port and original go through the menus to a race of the collection and through it with the same keys and one clock that stands still while they compute; every picture that both hand to the
display is compared, whatever part of the way between two ticks it shows. Eight races at 640x480 and one at 1280x720, at 60, 75 and 144 Hz: RACING on snow, in towns and in the country, RACING_BOOST, GAUNTLET, TIMEATTACK with its ghost, ELIMINATION with the player out, all views and looks
behind, boost, the free camera and the other keys of FR3AddOns, three finishes in a row, the pages over the race that goes on, four replays: some 13 000 pictures one after the other.
A picture has 0 to some 50 pixels that differ by more than 2 of 255, a few hundred where smoke of many layers lies over the road (none of them by more than 16). What this found: the HUD goes by the places of the cars that the picture shows (dots of the map, turn-round sign);
the first picture of a replay has the depth of field of its cameras; the key B in a race; the reflections of cars while the free camera films.
The first picture after a part that the original did not draw (`dark`) has no flares there: its occlusion queries counted nothing.

**The leaves.** 700 pixels of a tree in DTOWN2F and 400 in SANTA1F that differ were followed. Drawn upside down and turned again, as OpenGL's targets lie in memory, the port chooses another leaf at 460 and 250 places of the same trees, and 290 and 200 of those that differed are then as in the original;
with the depth reckoned as Wine does it for OpenGL (`2 z - w`) another 315 of the picture change. So these surfaces lie within the last bits of the depth, and the way in which a rasteriser adds up its planes decides. Direct3D on a graphics card decides in a third way.

## 12. Not determined

* What the unused part bits (f & 0x20, g bits 0x02, 0x04, 0x10..0x80) meant to the exporter: UNVERIFIED. No drawing code reads them.
* Particles, smoke, skid marks, snow, sparks, leaves, speed streaks and boost blur are in `effects.md`; two-player views in `multiplayer.md` (§3).
