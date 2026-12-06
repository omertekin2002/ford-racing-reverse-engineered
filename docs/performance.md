# Measuring the native engine's frame cost

The WebGL2 engine counts what every frame costs. Batching, upload and streaming
work is measured against these counts.

## What is recorded

`engine/src/render/frameStats.ts` keeps the most recent 600 frames in a ring
buffer. Each frame records:

| Field | Meaning |
|---|---|
| `drawCalls` | `drawArrays` + `drawElements` calls (scene batches, sky, contact shadows, UI commands) |
| `triangles` | Triangles those calls submit (`TRIANGLES`: count / 3, strips and fans: count − 2) |
| `bufferUploads`, `bufferUploadBytes` | `bufferData` calls and their bytes (the UI vertex batch each frame, model buffers when a track or car loads) |
| `textureUploads`, `textureUploadBytes` | `texImage2D` / `compressedTexImage2D` calls (one per mip level) and their bytes |
| `programSwitches` | `useProgram` calls that change the bound program |
| `updateMs` | Input, menu and race step in `FordRacing3App.tick` |
| `renderMs` | The `render()` call (CPU time spent issuing GL commands, not GPU time) |
| `frameMs` | Time from one tick to the next |

Uploads made between ticks, such as an asynchronous texture load, count toward
the next frame. Counting is plain JavaScript arithmetic at the existing GL call
sites. It issues no GL queries and allocates nothing per frame.

In a running page, `window.__fr3.getFrameStats()` returns `count`,
`capacity`, `totalFrames` and, for every field, `mean`, `p50`, `p95`, `p99`
and `max` over the window. `window.__fr3.resetFrameStats()` empties the
window. `window.__fr3.launchQuickRace("TMONZA")` starts the next Quick Race
preset on the named installed track. With no id, or an unknown one, it starts
the preset's own track as before.

## Running the benchmark

The benchmark needs a built site and Playwright's Chromium. Playwright is an
engine dev dependency. The browser comes from `npx playwright install` and is
not committed:

```sh
npm --prefix engine ci
npx --prefix engine playwright install chromium   # once per machine
npm --prefix engine run build
python3 scripts/build_web.py --game game --output artifacts/web --symlink-game
npm --prefix engine run bench                        # default tracks: ENGAF, DTOWN1F, TMONZA, ICEAF
npm --prefix engine run bench -- --tracks TMONZA     # one track
npm --prefix engine run bench -- --all               # all 125 installed tracks
```

For each track the benchmark serves the site from `127.0.0.1` and opens
`native.html` in a fresh headless Chromium context. It launches a Quick Race on
that track and waits until the race on it has passed the intro and countdown
and reached the `RACING` phase. It then runs 120 more frames
(`--warmup-frames`), resets the stats and samples 300 frames
(`--sample-frames`, at most 600). The player's car is not driven, and the AI
cars race. `--width` and `--height` set the browser viewport (default
1280×720). Run `npm --prefix engine run bench -- --help` for every option.

It writes `artifacts/bench/frame-stats.json` (git-ignored, `--out` to change;
a relative `--out` or `--site` is resolved from the directory npm was run in).
The file holds the browser version, the WebGL renderer string, whether that
renderer is software GL (`softwareGl`), the engine revision (`-dirty` when
`engine/src` has uncommitted changes) and, for each track, the canvas size, the
car, the race phase at the start and end of sampling, load and sampling wall
times, the frame-stats summary, the JavaScript allocation and GC summary of the
sampled window (`allocation`, `gc`, see below) and any errors. The benchmark
exits non-zero if WebGL2 is unavailable, if any console error, WebGL warning,
failed request or HTTP error occurs, if a track never reaches the race, or if a
track records no draw calls or triangles. It stops with an error if Chromium's
DevTools Protocol cannot sample the heap or trace GC events.

## JavaScript allocation and garbage collection

Over the same sampled window, the benchmark records how much JavaScript heap the
race allocates and how often the garbage collector pauses it. Each track gets
two more objects next to `frameStats`:

| Field | Meaning |
|---|---|
| `allocation.allocatedBytes` | JavaScript heap bytes allocated during the window, including objects the garbage collector has already freed |
| `allocation.allocatedBytesPerFrame` | `allocatedBytes` ÷ `allocation.frames` |
| `allocation.frames` | Frames the window covered (the frame-stats `totalFrames` since the reset) |
| `allocation.samplingIntervalBytes`, `allocation.samples` | Mean bytes between heap samples (8,192) and how many samples were taken |
| `allocation.topSites` | The 10 allocation sites with the most bytes: `functionName`, `script`, bundle `line`/`column`, `source` (`engine/src/...:line`), `bytes`, `bytesPerFrame` and `share` of the total. An allocation made inside a built-in such as `Array.prototype.map`, `push` or `Math.hypot` is charged to the script function that called it, with the built-in named in `via` |
| `gc.count`, `gc.minor`, `gc.major` | Garbage collections on the page's main thread during the window: young-generation (`MinorGC`) and full (`MajorGC`) |
| `gc.totalMs`, `gc.msPerFrame` | Their total wall time, and that time ÷ frames |

How it is measured, through Chromium's DevTools Protocol
(`page.context().newCDPSession(page)`):

- **Allocation.** `HeapProfiler.startSampling` with
  `includeObjectsCollectedByMinorGC` and `includeObjectsCollectedByMajorGC`
  samples an allocation about every 8 KiB and keeps samples of objects that
  were freed again. V8 scales each sample so the profile's sizes are an unbiased
  estimate of all bytes allocated. The benchmark sums them over the profile
  from `HeapProfiler.stopSampling`. The profile covers the JavaScript heap only:
  `ArrayBuffer` storage (typed arrays above 64 bytes) and GPU memory
  are not in it. The benchmark holds `requestAnimationFrame` at both
  boundaries, so frame stats, heap sampling and the GC trace cover the exact
  same `sampleFrames` frames while CDP starts and flushes.
- **Garbage collection.** A `Tracing` session with the `devtools.timeline` and
  `v8` categories reports a `MinorGC` or `MajorGC` event for each collection.
  The benchmark counts those on the renderer's main thread
  (`CrRendererMain`) and adds up their durations.
- **Sites.** Each profile node is a function and its bundle position. The
  built site does not publish the bundle's source map, so the benchmark reads
  `engine/dist/fr3-engine.js.map` when that bundle is byte-identical to the one
  the site serves, and maps positions to `engine/src`. Otherwise `source` is
  `null` and the bundle positions remain.

The sampling profiler and the trace run during the timed window, so they add a
little to that window's `updateMs` and `renderMs` on both sides of any
comparison. The allocation estimate moves by about 1% from run to run, and the
AI cars move, so compare it between runs of the same tracks.

## AI traffic stability

The frame cost is one measure of the race. How stably the AI drives in traffic is
another. `npm --prefix engine run race-sweep` races six AI cars on every installed
track without a browser and counts spin-outs, wrong-way time, reversing, flip
resets and distance. [The race sweep](race-sweep.md) describes the report and
records the AI traffic fix's before and after numbers.

## Reading the numbers

Headless Chromium on a machine without a GPU renders with SwiftShader, and Mesa
setups may use llvmpipe. The report's `gl.renderer` and `softwareGl` fields
say which one ran. **Timings under software GL are not real-GPU numbers.**
Rasterisation runs on the CPU, so `frameMs` and `renderMs` there say little
about what players see. They also vary from run to run on a shared machine.

The stable baseline is the counts: `drawCalls`, `triangles`, upload calls and
bytes, and `programSwitches` per frame. They depend on the track, the camera
and the cars in view, not on the renderer. Batching or upload changes should
show up as lower counts on the same tracks. Compare timings only between runs
on the same machine and renderer, and only as a rough guide. CI does not gate
on any of these numbers.

## How the scene renderer batches the track

`compileModelGeometry` builds one batch per node and material. With
`mergeStatic: true`, which the app passes for tracks but not for cars, it also
builds merged static batches (`CompiledGeometry.static`). They are drawn when
the model is at its own static pose: passed as a bare `CompiledModel`, with no
instance transform, `nodeTransforms` or `hiddenNodes`.

- The opaque and cutout batches of every non-shadow node are grouped by
  material and by a 512-unit XZ grid cell (`STATIC_CELL_SIZE`), taken at each
  batch's world-space centre. Each group is one contiguous index range with a
  world-space culling box, so frustum culling still works per cell.
- Static track nodes have many distinct world transforms (about 1,000 on
  TMONZA), so merging only equal transforms would save little. Batches of
  identity-transform nodes (`_CUT_UP` sectors) reuse their vertices. Other
  nodes get world-space vertex copies with transformed normals, appended to the
  model's vertex buffer. A mirroring transform also swaps each triangle's
  winding, so back-face culling with an identity model matrix removes the same
  faces as before.
- Alpha, additive and shadow batches, cars, and models drawn with an instance
  transform, `nodeTransforms` or `hiddenNodes` keep the per-node batches.

At draw time the opaque section is sorted by program, model and textures, and
each draw skips uniform, vertex-array, front-face and texture binds whose
values did not change since the previous draw. Each mesh program gets its
per-frame uniforms on its first draw of the frame, so a program that draws
nothing is never bound.

The merged copies cost extra GPU buffer bytes, uploaded once when the track
loads:

| Track | Per-node vertex + index bytes | Extra vertex bytes | Extra index bytes | Extra total |
|---|---|---|---|---|
| ENGAF | 7,982,656 | 5,554,136 | 1,019,352 | 6,573,488 (0.82×) |
| DTOWN1F | 8,444,276 | 4,559,744 | 842,892 | 5,402,636 (0.64×) |
| TMONZA | 14,129,564 | 9,964,864 | 1,603,068 | 11,567,932 (0.82×) |
| ICEAF | 5,982,220 | 3,543,344 | 747,024 | 4,290,368 (0.72×) |

## Before and after batching

Both runs on 2026-11-30 on the same machine: headless Chromium 159.0.8154.6,
renderer `ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero)
(0x0000C0DE)), SwiftShader driver)` (software GL), a 1280×720 viewport and a
1280×681 canvas, 120 warm-up frames, then 301–302 sampled frames, all in the
`RACING` phase, with no errors. **The timings are SwiftShader CPU
rasterisation, not GPU numbers.**

Before batching (the per-node renderer of slice 1):

| Track | Draw calls p50 (max) | Triangles p50 (max) | Buffer uploads p50 / bytes p50 | Texture uploads max | Program switches p50 | frameMs p50 / p95 | updateMs p50 | renderMs p50 |
|---|---|---|---|---|---|---|---|---|
| ENGAF | 200 (216) | 20,125 (23,507) | 1 / 30,336 | 0 | 8 | 76.8 / 83.1 | 4.9 | 70.6 |
| DTOWN1F | 1228 (1244) | 51,648 (52,141) | 1 / 29,760 | 0 | 19 | 97.6 / 108.8 | 6.2 | 89.8 |
| TMONZA | 1493 (1493) | 101,609 (102,489) | 1 / 29,952 | 0 | 10 | 134.7 / 142.8 | 8.3 | 124.9 |
| ICEAF | 888 (1048) | 56,085 (63,494) | 1 / 32,064 | 0 | 14 | 73.5 / 81.3 | 6.2 | 65.9 |

After batching:

| Track | Draw calls p50 (max) | Triangles p50 (max) | Buffer uploads p50 / bytes p50 | Texture uploads max | Program switches p50 | frameMs p50 / p95 | updateMs p50 | renderMs p50 |
|---|---|---|---|---|---|---|---|---|
| ENGAF | 123 (138) | 31,147 (32,864) | 1 / 30,336 | 0 | 6 | 78.9 / 85.6 | 5.1 | 72.2 |
| DTOWN1F | 557 (594) | 61,983 (67,201) | 1 / 29,760 | 0 | 15 | 95.9 / 108.3 | 6.2 | 88.5 |
| TMONZA | 369 (369) | 123,341 (124,221) | 1 / 29,952 | 0 | 8 | 127.0 / 134.9 | 8.7 | 117.4 |
| ICEAF | 317 (344) | 80,399 (81,847) | 1 / 32,064 | 0 | 12 | 74.1 / 79.3 | 5.8 | 67.2 |

Draw calls fall by 38% on ENGAF, 55% on DTOWN1F, 75% on TMONZA and 64% on
ICEAF. Triangles rise by 20–55%, because a 512-unit cell is culled as a whole
where its batches used to be culled one by one. DTOWN1F's 657 alpha batches
stay per node, as do the cars' draws. The AI cars move, so a track's counts
vary by a few percent from run to run.

## Before and after cutting the race loop's allocations

The first profile showed the race allocating 3.6–4.0 MB of JavaScript heap per
frame and pausing for a minor GC every 8–9 frames. Much of it came from the
vehicle physics, which runs substeps of at most 1/120 s for each of the six cars,
each with a 4-stage Runge–Kutta step: on TMONZA, `tyreForce`, `wheelContact`,
`forces`, `cross`, `meshGround`, `transformDirection` and `pose` were 7 of the
top 10 sites and 47% of all bytes. The HUD's UI batch builder came next
(`writeQuad`, 16%), then the scene renderer's `collect` and `outsideFrustum`.
The changes:

- **Physics** (`vehiclePhysics.ts`, `collision.ts`, `trackSpatial.ts`). The
  substep writes its pose, rigid states, RK4 derivatives, wheel contacts, loads,
  tyre forces and probes into buffers each vehicle owns (`SubstepScratch`),
  with in-place vector helpers (`addInto`, `crossInto` and so on) and plain loops
  instead of `.map`, `.filter`, spreads and sampling closures. Ground queries can
  fill the caller's hit record (`queryGroundInto`), and the spatial grid uses
  numeric cell keys and reusable near-lists. `CarPhysicsState` vectors and
  wheel positions are still fresh arrays every substep, because callers keep
  them.
- **UI** (`uiRenderer.ts`). `UiBatchBuilder` writes vertices straight into
  float32 storage, with no per-quad arrays or spread pushes, and the renderer
  reuses one HUD builder every frame.
- **Scene renderer** (`sceneRenderer.ts`). Draw records, pass lists, car node
  matrices, frustum planes and the normal and contact-shadow matrices are
  reused from frame to frame, and car light names are parsed once.

Every rewritten expression evaluates the same floating-point operations in the
same order, so results are bit-identical. Golden tests recorded before the
changes guard this. They hash every `CarPhysicsState` field after each step of
two synthetic cars (a hill start, a car-to-car collision, both walls, boost,
handbrake and reverse) and of an installed car on ENGAF, every `AiDriver`
output and race standing in a four-car boost race, the HUD batch bytes, and
the scene renderer's full GL call log on ENGAF. V8 versions round some `Math`
functions differently, so each golden is recorded for Node 22 (CI) and
Node 24.

Both runs on 2026-12-02, back to back on the same machine: headless Chromium
159.0.8154.6, renderer `ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device
(Subzero) (0x0000C0DE)), SwiftShader driver)` (software GL), a 1280×720
viewport and a 1280×681 canvas, 120 warm-up frames, then 306–313 sampled
frames, all in the `RACING` phase, with no errors. "Before" is the engine at
the base commit with only the benchmark change, built into a second site.
MB here is 10⁶ bytes. **Timings are SwiftShader CPU rasterisation, not GPU
numbers.**

| Track | Allocated per frame | GCs (minor + major) | GC time | updateMs p50 / p95 | renderMs p50 / p95 |
|---|---|---|---|---|---|
| ENGAF | 3.62 → 0.83 MB (**−77%**) | 36 (35 + 1) → 10 (9 + 1) | 87.2 → 32.2 ms | 6.4 / 10.3 → 4.2 / 7.3 | 63.5 / 73.2 → 73.1 / 83.3 |
| DTOWN1F | 3.99 → 0.91 MB (**−77%**) | 39 (38 + 1) → 11 (10 + 1) | 87.5 → 31.2 ms | 8.5 / 12.2 → 4.9 / 6.4 | 83.5 / 93.4 → 88.7 / 105.3 |
| TMONZA | 3.70 → 0.86 MB (**−77%**) | 36 (35 + 1) → 11 (10 + 1) | 104.3 → 39.9 ms | 11.1 / 16.9 → 7.1 / 10.2 | 117.6 / 132.5 → 118.9 / 127.0 |
| ICEAF | 3.65 → 0.84 MB (**−77%**) | 36 (35 + 1) → 9 (8 + 1) | 78.9 → 35.3 ms | 7.8 / 11.9 → 4.9 / 8.7 | 65.9 / 73.0 → 68.2 / 75.6 |
| Mean | 3.74 → 0.86 MB (**−77%**) | 36.75 → 10.25 | 89.5 → 34.7 ms | | |

An earlier pair of runs in the same session, about 25 minutes apart, gave the
same −77% on every track.

`updateMs` falls by 27–42% at p50 across both pairs. `renderMs` rose by 1–18%
at p50 in both pairs. Under SwiftShader the render call also waits for the
software rasteriser, so time saved in the update likely moves into that wait.
`frameMs` p50 moved by up to 10 ms between two runs of the same build, and by no
more than that between builds. The renderer's
own JavaScript did not get slower: on a stand-in GL that does nothing, one
`renderScene` of ENGAF with six FORDGTs took a median 418–459 µs before and
364–372 µs after, in three of four alternating runs of each build. In the
fourth, each build ran about twice as slow.

The draw counts did not change beyond the AI cars' run-to-run variance:

| Track | Draw calls p50 (max) | Triangles p50 | Program switches p50 | Buffer uploads p50 / bytes p50 |
|---|---|---|---|---|
| ENGAF | 126 (136) → 123 (137) | 29,747 → 30,717 | 6 → 6 | 1 / 30,336 → 1 / 30,336 |
| DTOWN1F | 581 (590) → 557 (573) | 63,618 → 60,098 | 16 → 13 | 1 / 29,760 → 1 / 29,760 |
| TMONZA | 369 (369) → 369 (369) | 123,341 → 123,341 | 8 → 8 | 1 / 29,952 → 1 / 29,952 |
| ICEAF | 318 (344) → 317 (344) | 80,661 → 80,661 | 14 → 14 | 1 / 32,064 → 1 / 32,064 |

The remaining top sites are `collect`, `tyreForce`, `normalizeInto`,
`transformDirection` and `wheelContact`, at about 40–110 KB per frame each.
What they still allocate was not traced further. A likely source is heap
numbers: V8 boxes a double when it passes one to a call it did not inline.

## Race loading

`FordRacing3App.loadRace` used to fetch the track, compile it, and only then
fetch and compile the six cars one after another, each waiting for the last.
The field does not depend on the track, so it now picks the lineup first and
requests every car's model together with the track, the track data and the
HUD atlas. Each car compiles as soon as its bundle lands, while the track is
still downloading. The loading bar moves once per car and once for the track
(which counts as three cars), and never moves backwards. Once the last car is
in, the player's engine sound bank is requested, so it arrives during the
intro instead of after the race starts. The AI cars' braking and cornering
limits are still measured last (see below).

Measured on 2026-12-06 with a headless Chromium 158 at 1280×720, with the
title's background prefetch finished and a key pressed on the title (so the
menu's shared sound banks are already loaded, as for a player). The network
was throttled through the DevTools Protocol to 5 MB/s with 40 ms latency, and
the timer runs from `launchQuickRace` to the race's `INTRO` phase (the race
attached and drawn). Medians of 3 runs after and 6 runs before, alternating:

| Track | Race bytes | Before | After | Last race byte (before → after) |
|---|---|---|---|---|
| ENGAF | 5.10 MB, 42 requests | 3,051 ms | 2,427 ms (**−624 ms**) | 1,957 → 968 ms |
| TMONZA | 5.06 MB, 44 requests | 3,138 ms | 2,607 ms (**−531 ms**) | 2,170 → 953 ms |
| DTOWN1F | 5.72 MB, 44 requests | 3,259 ms | 2,602 ms (**−657 ms**) | 2,103 → 1,094 ms |

The downloads now finish in half the time. What is left after the last byte
is CPU: compiling the track (about 0.4 s here), measuring the AI cars' limits
(about 0.6 s) and building the race. These are SwiftShader numbers on a
shared cloud CPU, so a desktop will spend less on the CPU part. The same
requests and bytes are made before and after. Screenshots of the menus and of
a race match the old build's, except the animated credits title, the spinning
turntable car and the moving AI cars, which differ just as much between two
runs of the old build.

### Why the AI limits are still measured last

`measureAiCarLimits` drives each AI car through a braking and a skidpad run in
`VehiclePhysics` (about 100 ms per car here, cached per car id). Measuring it
during the download, before the track compile, took the load to about 1.9 s.
But the frame benchmark then showed 90–130 minor GCs in the 300-frame window
instead of 8–10 (about 90 ms instead of 30 ms of GC), in 7 of 12 track runs, and in every
run when all the AI cars were measured in one block up front. Frame times and
allocation per frame did not change. Launching Chromium with
`--js-flags=--min-semi-space-size=16` removed the extra GCs, so the cause is
V8's young-generation sizing: the measurement allocates heavily, and when it
is the last thing before the race, V8 enters the race with a grown young
generation. When it runs earlier, the young generation has shrunk again by the
time the race starts, and at about 0.85 MB per frame the race then scavenges
every few frames. With the measurement left last, the final build shows 8–10
GCs on every track, as before. Cutting the race's per-frame allocation further
would remove this dependence and free the 0.6 s.
