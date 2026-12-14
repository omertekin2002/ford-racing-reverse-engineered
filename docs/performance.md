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

The Rust browser build has its own bench, `rust/crates/fr3-play/web/bench.mjs`, with the same default tracks and
warm-up; see "Benching the browser build" in `rust/README.md`.

For each track the benchmark serves the site from `127.0.0.1` and opens
`native.html` in a fresh headless Chromium context. It launches a Quick Race on
that track and waits until the race on it has passed the intro and countdown
and reached the `RACING` phase. It then runs 60 more seconds of race time
(`--warmup-seconds`; see [The bench's warm-up](#the-benchs-warm-up)), resets
the stats and samples 300 frames (`--sample-frames`, at most 600). The player's
car is not driven, and the AI cars race. `--warmup-frames` runs a fixed number
of frames instead, as the bench did before 2026-12-07 (120). `--width` and
`--height` set the browser viewport (default 1280×720). Each track has 600 s
(`--timeout`); under SwiftShader one takes 2 to 3.5 minutes. Run
`npm --prefix engine run bench -- --help` for every option.

It writes `artifacts/bench/frame-stats.json` (git-ignored, `--out` to change;
a relative `--out` or `--site` is resolved from the directory npm was run in).
The file holds the browser version, the WebGL renderer string, whether that
renderer is software GL (`softwareGl`), the engine revision (`-dirty` when
`engine/src` has uncommitted changes) and, for each track, the canvas size, the
car, the frames and race time the warm-up ran (`warmup`), the race phase at
the start and end of sampling, load and sampling wall times, the frame-stats summary, the JavaScript allocation and GC summary of the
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

The bench launches Chromium with `--use-angle=vulkan` (SwiftShader through
ANGLE's Vulkan backend, composited on the GPU). Reports from before
2026-12-06 used `--use-angle=swiftshader`, which composites in software and
failed the first track with `ReadPixels` warnings; see
[The bench's `ReadPixels` failure](#the-benchs-readpixels-failure).

Reports from before 2026-12-07 warmed up for 120 frames, not 60 s of race
time. Their allocation and GC figures include code V8 had not optimized yet.
Compare them only with runs made with `--warmup-frames 120`; see
[The bench's warm-up](#the-benchs-warm-up).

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

## Before and after lazy-loading menu art

`prepare()` used to load every menu screen's textures and the loading-screen
sprites before it showed "Press any key". That meant 30.5 MB of `.pcg` files,
including `GRAPHICS/GAME/BKGNDS/graphics.pcg` (22.9 MB, which inflates to
307 MB), and about 440 MB of inflated UI art held in memory. Each `.pcg` is
one size-prefixed zlib stream, so one entry cannot be read without inflating
the whole file. The fix loads less of them, and later:

- **First screen only.** `prepare()` waits only for the textures the START
  screen references (`GRAPHICS/GAME/graphics.pcg`, 2.1 MB).
- **Background prefetch.** Once the title is up, `prefetchFrontEnd` loads the
  loading sprites, then each front-end PCG in menu order, one at a time, each at
  an idle moment (`requestIdleCallback`). It pauses while a race loads, runs or
  shows a screen over the race.
- **A screen waits for its art.** A screen opened before its art has arrived
  (`holdForScreenArt`) keeps the last fully drawn screen up and ignores menu
  input. When the art settles, the engine rebuilds the screen with its texture
  sizes known, as `prepare` does for the first screen, and shows it. Failed keys
  are not waited on again. After 30 s (`SCREEN_ART_WAIT_SECONDS`) the screen is
  shown anyway and its textures fill in lazily. Loading starts after the current
  call stack, so a screen passed through on the way to another (START → GAMEF →
  LOADING in `launchQuickRace`) fetches nothing.
- **Compaction.** When every entry the front end needs from a
  `GRAPHICS/GAME/...` PCG is registered, `DemoAssets.compactUiTextures` copies
  those entries' payloads out and drops the inflated PCG from memory. Each
  `PcgEntry` keeps its identity, so uploaded GPU textures stay valid. BKGNDS
  keeps 9 of its 18 backgrounds (about 107 of 307 MB). If something later asks
  for an entry that was never registered, the engine reads that PCG again.
- **Inflate.** `inflate` copies each chunk straight into an output buffer of the
  declared size. Before, it kept every chunk and then joined them into a second
  full-size copy.

Every screen still draws the same pixels. A unit test opens every
`MENU_SCREEN_SCRIPTS` screen from a fresh `DemoAssets` and loads only that
screen's art. Its draw items equal those of the fully preloaded front end.
Screenshots of 13 screens from both builds, from START through the options
pages, mode select and car select to a race, are identical. The exceptions are
the car turntable, whose rotation depends on timing, and the race's first
"GO!" frame.

Both builds were measured on 2026-12-06 on the same machine. Headless Chromium
158.0.8127.88 rendered through SwiftShader (software GL), in a 1280×720
viewport. The site was served from `127.0.0.1` by `python3 -m http.server`
with no network throttling unless noted. "Before" is the base commit 8aaaf9b
built into a second site. The before build ran three times on each track and the
after build four times, back to back. One run of each waited for the prefetch
to settle before it launched the race. Memory was read from Chromium's DevTools Protocol
(`Runtime.getHeapUsage`: the V8 heap and its `ArrayBuffer` backing stores) and
from the renderer process's `VmRSS` and `VmHWM` (peak RSS) in `/proc`. GPU
process memory is not included. MB here is 10⁶ bytes. **Timings and memory are
for a SwiftShader headless run on a shared machine, not real-GPU numbers.**

| Measure | Before | After |
|---|---|---|
| Requests before "Press any key" | 148 | 141 |
| Bytes before "Press any key" | 35.74 MB | 7.35 MB (**−79%**) |
| Time to "Press any key", localhost | 1.53–1.87 s | 0.57–0.75 s |
| Time to "Press any key", 5 MB/s and 20 ms latency (CDP throttle) | 8.6 s | 2.1 s |
| `ArrayBuffer` storage at the title | 519–861 MB | 98 MB |
| V8 heap used at the title | 7.0–8.0 MB | 7.3–7.6 MB |
| Renderer RSS at the title (peak so far) | 713–1041 MB (1007–1083) | 295–297 MB (295–299) |
| After the prefetch settles (no request for 3 s, then a forced GC): requests and bytes | 148, 35.74 MB | 148, 35.75 MB |
| After the prefetch settles: `ArrayBuffer` storage and RSS | 485 MB, 663–666 MB | 213 MB, 402 MB |
| Peak renderer RSS over the whole menu phase, prefetch included | 1017–1083 MB | 1004–1170 MB |

The background prefetch still inflates BKGNDS, so peak RSS over a full menu
session did not fall. That peak is one 307 MB inflate, its chunk garbage and
the compacted copies. Memory once the prefetch has settled fell by about 40%.

Race loads, timed from `launchQuickRace` on the title screen to the race's
`INTRO` and `RACING` phases:

| Track | When launched | INTRO before → after | RACING before → after | Peak RSS by RACING before → after | `ArrayBuffer` storage in the race before → after |
|---|---|---|---|---|---|
| ENGAF | as soon as the title is up | 2.29, 2.32 → 2.10, 2.35, 2.44 s | 11.4, 12.7 → 10.7, 11.3, 12.1 s | 1254–1258 → 595–616 MB | 527 → 125 MB |
| TMONZA | as soon as the title is up | 2.55, 2.97 → 2.21, 2.53, 2.71 s | 12.7, 12.7 → 11.1, 12.1, 12.5 s | 1309–1318 → 640–708 MB | 540 → 138 MB |
| ENGAF | after the prefetch settled | 2.61 → 2.07 s | 11.9 → 10.2 s | 1083 → 1170 MB | 527 → 255 MB |
| TMONZA | after the prefetch settled | 2.58 → 2.37 s | 11.5 → 10.9 s | 1074 → 1004 MB | 540 → 268 MB |

Race load times are within run-to-run noise. Pressing a key on the title the
moment it appears, at 5 MB/s, holds START for about 7 s while the main menu's
BKGNDS and COMMON PCGs download. The main menu then opens with its usual intro
animation and its background in place. No frame shows a screen without its
art. Before, the same main menu appeared at once, but only after an 8.6 s wait
for the title.

`npm --prefix engine run bench -- --tracks ENGAF,TMONZA` gives the same frame
counts before and after: ENGAF 112 (121) draw calls p50 (max), 25,949
triangles and 6 program switches; TMONZA 369 (369) draw calls, 123,341
triangles and 8 program switches. `updateMs` p50 was 2.6 → 2.4 on ENGAF and
4.9 → 4.9 on TMONZA. `renderMs` p50 was 1.3 → 1.4 and 1.9 → 1.8. Allocation
per frame was 822 → 813 KB and 859 → 870 KB.

In both builds the bench reports ENGAF as failed. Its first page logs four
SwiftShader `GPU stall due to ReadPixels` performance messages, which the bench
counts as WebGL warnings. The engine and the site's native page make no
`readPixels` call. (Later traced to the bench's browser flags and fixed: see
[Ground queries through 4 m sub-cells](#ground-queries-through-4-m-sub-cells).)

## Streaming the menus' art out of its PCGs

Lazy loading (above) still inflated each front-end `.pcg` whole, once, in
the background prefetch. For `GRAPHICS/GAME/BKGNDS/graphics.pcg` that is
307 MB, plus the browser inflater's 64 KiB output chunks, which the garbage
collector left alive for a while. Peak memory over a menu session did not
fall. Now no front-end PCG is inflated whole:

- **One streaming pass per file.** `PcgStreamPass`
  (`engine/src/formats/pcgExtract.ts`) inflates a PCG and reads its
  directory from the first bytes. It copies only the entries asked for
  into buffers of their own, and stops once it has them all. Requests made
  in the same tick share a pass. A request the running pass has not reached
  yet joins it. Any other request waits for the next pass over that file,
  so only one pass runs per file at a time. `DemoAssets.getPcgEntry` and
  `preloadUiTextures` read `GRAPHICS/GAME/...` entries this way, and so does
  `loadLoadingSprites` for `GRAPHICS/LOADING`. HUD PCGs and
  `:CREATE_TEXTURE_GRAPHIC_COLLECTION` collections are still loaded whole.
- **A garbage-free inflater.** `inflateZlibStream`
  (`engine/src/vfs/inflateStream.ts`) decodes into one reused 256 KiB window
  and hands each filled stretch to the pass. It checks the Adler-32 trailer
  and the declared size. `DecompressionStream` returned a new
  `ArrayBuffer` per chunk instead. Just streaming BKGNDS through it and
  discarding the output raised the renderer's peak RSS by about 210 MB in
  Chromium (182 → 404 MB). The new inflater raised it by 46 MB, and that
  includes the 23 MB file. It is slower: about 1.0–1.2 s for BKGNDS in
  Chromium against 0.4 s. The pass yields to the event loop every 8 MiB of
  output, so menus keep drawing while it runs. If the inflater rejects a
  file, the pass falls back to `unpackFr3Resource` (whole-file inflate).
- **Crop to the texels that can be sampled.** UI textures clamp to their
  edge and are sampled only up to `logical / stored`. Shuffle stores its
  1920×1080 backgrounds and the loading screen as 2048×2048. A raw entry
  now keeps its logical size plus 2 texels in each direction (1922×1082),
  rows packed at that width (`PcgEntry.payloadWidth` / `payloadHeight`).
  `GlContext.uploadPcg` allocates the texture at its stored size, which the
  driver zero-fills, and writes the kept region into its top-left corner.
  Each background keeps 8.3 MB instead of 16.8 MB, and so does LOAD (the
  whole LOADING PCG inflated to 33.6 MB).
- **Compressed bytes released.** `HttpVfs` kept every file it fetched. Once
  the prefetch has every front-end entry it needs from a PCG,
  `releaseUiPcgFile` drops that PCG's compressed bytes (22.9 MB for
  BKGNDS). The loading sprites' file is dropped after they are read.
- **Snapshot.** `getSnapshot().screenArtPending` is true while the open
  screen waits for its art. The measurement scripts use it to time menu
  transitions.

Measured on 2026-12-06 on the same machine and setup as above. That is
headless Chromium with SwiftShader at 1280×720, served from `127.0.0.1`.
"Before" is PR 208's head (e7ab1cd) with only the `screenArtPending`
snapshot field added. A session loads the page and waits for the title.
It opens MAIN_MENU, OPTIONS and its six pages (GAME, AUDIO, DISPLAY,
CONTROLS, CREDITS), MODE_SELECT and CAR_SELECT, going back each time. After
each key it waits for the network to go quiet. Then it runs an ENGAF quick
race to RACING plus 3 s. Memory was sampled every 100 ms: renderer and GPU
process RSS and VmHWM from `/proc`, and the V8 heap and `ArrayBuffer`
storage from `Runtime.getHeapUsage`. Steady values are taken after a
forced GC. Three local runs of each build, plus one run of each at 5 MB/s
(CDP throttle, 20 ms latency). The scripts are `session.mjs`,
`transitions.mjs`, `raceload.mjs` and `shots.mjs` in the project's
`iter5/` files.

| Measure | Before | After |
|---|---|---|
| Peak renderer RSS over the menu session | 1,242–1,252 MB (1,057 at 5 MB/s) | 455–462 MB (457 at 5 MB/s), **−63%** |
| Peak `ArrayBuffer` storage over the menu session | 967–972 MB (805) | 142–153 MB (145), **−85%** |
| Peak V8 heap over the menu session | 15–19 MB | 15–17 MB |
| Peak renderer RSS over the whole run, race load included | 1,248–1,252 MB (1,085) | 687–699 MB (660) |
| Title, prefetch settled: `ArrayBuffer` / renderer RSS / GPU RSS | 213 / 503–508 / 218–221 MB | 118 / 397–399 / 195–198 MB |
| End of the menus: `ArrayBuffer` / renderer RSS / GPU RSS | 218 / 537–539 / 240–242 MB | 123 / 427–430 / 221–222 MB |
| In the race: `ArrayBuffer` / renderer RSS / GPU RSS | 256 / 613–616 / 261–264 MB | 161 / 504–505 / 244–246 MB |

The whole-run peak is now set by the race load itself, about 690 MB, which
this change does not touch.

Menu transitions, from the key press to the first frame that shows the new
screen with its art. Each walk visits 17 screens and pauses 0.4 s on each.

| Walk | Before | After |
|---|---|---|
| 5 MB/s, starting the moment the title appears: MAIN_MENU (it waits for BKGNDS to download) | 7.78–7.89 s | 7.48–7.78 s |
| The same walk, all 17 transitions | 8.62–8.74 s | 8.11–8.43 s |
| 5 MB/s, after the prefetch settled: MAIN_MENU | 152–157 ms | 118–121 ms |
| The same walk, all 17 transitions | 984–1,008 ms | 745–757 ms |

Later screens open faster because each background uploads half the bytes.
Race loads are unchanged within noise. From the settled title, ENGAF reached
INTRO at 1.75, 1.83 and 1.76 s before and 1.69, 1.67 and 1.86 s after. It
reached RACING at 10.1–10.8 s before and 10.2–10.6 s after.

Screenshots of 18 screens from both builds match pixel for pixel. The
screens are START, MAIN_MENU three times, OPTIONS and its six pages,
MODE_SELECT, both CAR_SELECT pages, TRACK_SELECT, LOADING, an ENGAF race,
PAUSE and the race after it. A second "before" run sets the noise floor,
and it differs in the same places. Those places are the credits scroll, the
car turntable, the race and pause frames, and the loading chaser's phase
(25 pixels inside the chaser).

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
limits are measured during the downloads too, one car per task, and are
now read from a precomputed table (see below).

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

### Measuring the AI limits during the download

`measureAiCarLimits` drives each AI car through a braking and a skidpad run in
`VehiclePhysics` (cached per car id). `loadRace` now runs it while the track
and cars download, one car per task (`measureLineupLimits`) so the car
compiles of the same load keep running in between, and waits for it before the
race is built. An earlier attempt kept the measurement last because the
frame benchmark's GC count rose when it moved; the next section explains why
that count is V8's heap-sizing policy rather than a cost of the move.

Measured on 2026-12-06 as above (headless Chromium 158, 5 MB/s with 40 ms
latency, title prefetch finished, timer from `launchQuickRace` to `INTRO`),
alternating the two builds, two runs each:

| Track | Before | After |
|---|---|---|
| ENGAF | 3,186 / 2,884 ms | 2,001 / 1,945 ms (**−1.06 s** median) |
| TMONZA | 3,170 / 2,747 ms | 2,588 / 2,082 ms (**−0.62 s**) |
| DTOWN1F | 2,865 / 2,856 ms | 2,278 / 2,111 ms (**−0.67 s**) |

The same 42–45 requests and bytes are made. The cars' downloads end at the
same time (about 1 s); the gain is the measurement leaving the critical path,
and the measurement itself allocating less (next section).

### Precomputing the AI limits

The measurement was still the biggest CPU cost of a race load: about 40 ms per
car in V8 and about 0.6 s of a 1.9 s ENGAF load in a CPU profile, run as one
long task per AI car while the loading screen tried to draw. It reads nothing
but the car's resolved data and a flat road, so its result is fixed by the
game data. `npm --prefix engine run ai-car-limits` now drives every car in the
database (148) through the runs in Node and writes the results to
`engine/src/game/aiCarLimitsTable.ts` (12 KB). Each entry carries a 53-bit
digest of the car's resolved data (`aiCarConfigDigest`, `JSON.stringify` of
the `ResolvedCarConfig`); `measureAiCarLimits` uses an entry only when the
digest matches and otherwise drives the runs as before, so edited or
different car data is still measured. `-- --check` fails when the table is
stale, and an engine test re-measures every car against it.

The values are exactly what Node 22 (V8 12.4) measures, so the race sweep is
byte-identical. Chromium 158 rounds some `Math` functions differently: its own
measurement matches the table's braking for every car and its cornering in the
last one or two digits (at most 2×10⁻¹⁵ relative, 108 of 148 cars). The AI now
plans with the same numbers in every browser, where before each JavaScript
engine planned with its own last digits.

Measured on 2026-12-06 with headless Chromium 158 and SwiftShader at 1280×720,
from the settled title, `launchQuickRace` to `INTRO` (the loading screen),
alternating the two builds, two runs each. "Before" is the race-load memory
work above. Frames are the loading screen's `requestAnimationFrame` callbacks;
long tasks are the `longtask` entries over the same window. The scripts are
`loadjank.mjs` and `racemem.mjs` in the project's `raceload-smooth/` and
`raceload-mem/` files.

| Track, 5 MB/s | Launch → INTRO | Loading-screen frames | Frames over 100 ms | Long tasks | Longest task |
|---|---|---|---|---|---|
| ENGAF | 1.86, 1.68 → 1.69, 1.55 s | 12, 13 → 26, 25 | 8, 6 → 2, 1 | 691, 573 → 122, 131 ms | 193 → 122, 76 ms |
| TMONZA | 1.80, 1.88 → 1.85, 1.78 | 12, 12 → 23, 26 | 7, 7 → 3, 2 | 632, 683 → 284, 147 | 205, 197 → 228, 147 |
| DTOWN1F | 2.22, 2.22 → 2.31, 2.22 | 20, 24 → 35, 37 | 8, 7 → 3, 1 | 602, 508 → 238, 52 | 213 → 64, 52 |

| Track, CPU ×4 slower, no throttle | Launch → INTRO | Long tasks |
|---|---|---|
| ENGAF | 5.96, 5.80 → 4.43, 4.38 s | 2.85, 3.37 → 1.56, 1.90 s |
| TMONZA | 9.06, 7.46 → 4.94, 4.80 | 4.95, 3.10 → 1.59, 1.35 |
| DTOWN1F | 6.24, 5.90 → 4.92, 4.28 | 3.47, 2.98 → 2.00, 1.47 |

At 5 MB/s the load still waits on the network, so its length is unchanged,
but the loading screen draws about twice the frames. On a slow CPU the load
is 1.4–3.2 s shorter. The profiler's time in `measureAiCarLimits` falls from
450–590 ms (1.7–2.8 s at ×4) to under 10 ms. Memory is unchanged (peak
renderer RSS 479–548 MB before, 484–545 after; the race holds 391–404 MB
after a GC, 396–411 before): the runs' garbage was collected before the
track compile set the peak. The same 46–48 requests and bytes are made. Of
21 screenshots (menus, loading, race, pause and the menus after a race), the
race, pause and post-race frames are pixel-identical to a second run of the
old build; the credits title and turntable car differ as much between two
old-build runs, and the "loading" capture already shows the race intro.

### Compiling the track in a worker

With the AI limits precomputed, the track itself was the longest stall: parsing its meshes (`parseXbx`) and compiling
and merging them (`compileModelGeometry`) ran as one 0.25–0.4 s task on the main thread, about 150 ms and 200 ms of
it on TMONZA. A race load now reads the track's files unparsed (`DemoAssets.read3dBundleFiles`) and hands its mesh,
vertex, name and scene files to a geometry worker (`TrackCompiler`, since grown into `GeometryCompiler`: see the next
section), which parses and
compiles them while the cars compile on the main thread. The worker sends back the compiled geometry, its vertex and
index arrays transferred without a copy, and what the collision grid reads of the meshes (`spatialSourceModel`: the
sector slots' ground parts, positions and indices only). The main thread then uploads the geometry, parses the small
scene database and builds the collision grid as before. The worker's script (37 KiB) is bundled on its own and
embedded in `fr3-engine.js` by `engine/scripts/build.mjs`, so the web player is still one file. It starts when a
race load begins and stops once the track is compiled: an idle worker kept 60–80 MB of renderer memory through the
race. Where no worker can run (Node, or a worker that fails to start) the track compiles on the main thread.

The worker's result is the main thread's: in Chromium, the geometry of ENGAF, TMONZA and DTOWN1F compiled in the
worker matches the main thread's byte for byte, and the collision grids built from either are deep-equal
(`wcheck/` in the project's `raceload-worker/` files); `tests/trackGeometry.test.ts` checks the same in Node after a
structured clone.

Texture uploads also stopped saving and restoring GL state with six `getParameter` calls each, every one a round trip
to the GPU process (40–75 ms of a 5 MB/s load, 115–250 ms at CPU ×4): only `GlContext` touches the unpack state, so
it is set once, and uploads bind on texture unit 15, which no shader samples. Shaders read their compile status only
when the link fails. The four golden frames issue the same 2,638 GL calls as before; only `recordingGl`'s numbering
of constants and objects shifted.

The car select screen kept every car looked at compiled on the GPU and parsed in memory. At most eight now stay (a
full grid and the turntable's car, `MODEL_CACHE_LIMIT`), the least recently used dropped with its parsed bundle;
the turntable's and racing cars are never dropped, and nothing is dropped while a race loads.

Measured on 2026-12-06 as above, alternating PR 223's build and this one, two runs each. CPU throttling slows only
the main thread, not the worker, so the ×4 rows flatter the worker on a uniformly slow machine.

| Track, 5 MB/s | Launch → INTRO | Loading-screen frames | Long tasks | Main-thread `loadRace` CPU |
|---|---|---|---|---|
| ENGAF | 1.61, 1.59 → 1.54, 1.80 s | 26, 25 → 32, 33 | 107, 88 → 146, 0 ms | 264, 236 → 76, 106 ms |
| TMONZA | 1.72, 1.89, 1.88 → 1.71, 1.93, 1.82 | 27, 20, 23 → 35, 28, 28 | 131, 373, 251 → 0, 60, 112 | 326, 398, 424 → 133, 166, 155 |
| DTOWN1F | 2.13, 2.24 → 2.41, 2.14 | 39, 35 → 50, 65 | 0, 0 → 0, 0 | 294, 290 → 120, 103 |

| Track, CPU ×4 slower, no throttle | Launch → INTRO | Longest task | Main-thread `loadRace` CPU |
|---|---|---|---|
| ENGAF | 3.40, 3.44 → 2.96, 3.43 s | 568, 530 → 115, 255 ms | 724, 903 → 482, 396 ms |
| TMONZA | 4.03, 4.74 → 3.22, 3.04 | 522, 673 → 158, 139 | 1,341, 1,584 → 579, 685 |
| DTOWN1F | 4.01, 3.77 → 3.07, 2.88 | 482, 513 → 189, 176 | 1,163, 995 → 235, 329 |

At 5 MB/s the load still waits on the network, so its length is unchanged; the loading screen draws 20–60 % more
frames. With nothing else running, the race holds the same memory after a GC (372–381 MB before, 377–399 after)
and the peak JavaScript heap during the load is lower (37–50 MB before, 24–47 after). Browsing 30 cars across the
classes on the car select screen ends with 14 MB of JavaScript heap and 103 MB of `ArrayBuffer` storage instead of
29 and 134. The same 46–48 requests and bytes are made. All 21 screenshots of the menu walk match the old build
except those that also differ between two old-build runs (credits title, turntable car) and the loading, race and
pause frames, which land at a different moment of the race since the load is shorter. With Playwright's clock
driving every frame at 16 ms, the countdown frame 90 frames into the race is pixel-identical across builds in 9 of
12 pairs, as often as between two runs of one build (6 of 9). Three races in one session (ENGAF, TMONZA, ENGAF
again from the cache) load and start with the worker stopped during each race.

### Cars and the collision grid in the worker, and a faster mesh parser

With the track compiled in the worker, the main thread still parsed and compiled every car (`parseXbx` and
`compileModelGeometry`, 30–100 ms a car) and built the track's collision grid, which allocated a JavaScript object and
four arrays per ground triangle. All three moved or shrank:

- **Mesh parser.** `parseXbx` built every float, word and strip index through `Float32Array.from` with a per-value
  callback. It now copies each little-endian block in one piece (`ArrayBuffer.slice`, viewed as words; a `DataView`
  loop on a big-endian machine), copies a part's triangle strips in one block and views each strip in it, and writes
  the triangle list into a preallocated `Uint16Array`. All 287 car and track bundles of the demo parse to deep-equal
  results; in Node the parse is about three times faster (9.1 s → 3.2 s for all of them).
- **Cars in the worker.** `getOrCompileModel` reads a car's files unparsed (`DemoAssets.loadModelSource`, cached until
  the car is dropped, with its textures parsed for the upload) and has the geometry worker compile each livery
  (`GeometryCompiler.compileModel`, `src/render/geometryCompiler.ts`); only the upload runs on the main thread. Up to
  two workers run, so a race's track and its cars compile side by side, and both stop 1.5 s after their last job.
- **Collision grid in the worker.** The ground triangles are now typed arrays (`GroundGridData`: corners and normal as
  twelve float64s per triangle, a surface index, and each cell's triangle list), built by `buildGroundGrid` in the
  worker with the track and transferred without a copy. `TrackSpatial` takes the built grid (or meshes, built on the
  spot) and scans the arrays in the same order with the same arithmetic. On all 125 installed tracks, 2.96 million
  ground queries (`queryGroundInto` and `queryGroundBelowInto` around every racing-line point) return the same height,
  normal, surface name and record, bit for bit, as the object grid; building it on the main thread also takes half as
  long (2.7 s → 1.4 s for all tracks in Node), and the in-race physics step is no slower.

The engine tests check that a car compiled from its files and a track compiled with its grid equal the main thread's
compile after a structured clone (`tests/trackGeometry.test.ts`).

Measured on 2026-12-06 as above, alternating PR 225's build and this one, two runs each (the scripts and every run are
in the project's `car-worker/` files). Main-thread CPU in the load window, per run:

| Track | `parseXbx` | `compileModel` (cars) | `TrackSpatial` | GC |
|---|---|---|---|---|
| ENGAF, 5 MB/s | 52 → 0 ms | 31 → 2 | 20 → 11 | 15 → 6 |
| TMONZA, 5 MB/s | 51 → 0 | 29 → 3 | 58 → 16 | 27 → 8 |
| DTOWN1F, 5 MB/s | 47 → 0 | 31 → 3 | 30 → 16 | 21 → 10 |
| ENGAF, CPU ×4 | 244 → 0 | 152 → 0 | 92 → 45 | 44 → 20 |
| TMONZA, CPU ×4 | 282 → 0 | 186 → 0 | 280 → 110 | 82 → 35 |
| DTOWN1F, CPU ×4 | 211 → 0 | 158 → 0 | 97 → 46 | 46 → 25 |

| Track | Launch → INTRO, 5 MB/s | Launch → INTRO, CPU ×4 | Peak JS heap | Race RSS after GC | Peak renderer RSS |
|---|---|---|---|---|---|
| ENGAF | 1.60, 1.56 → 1.85, 1.46 s | 2.71, 2.68 → 2.53, 2.54 s | 25, 25 → 16, 16 MB | 378, 376 → 369, 367 MB | 450, 462 → 481, 501 MB |
| TMONZA | 1.83, 1.89 → 1.71, 1.61 | 3.01, 4.05 → 2.64, 2.99 | 45, 43 → 18, 17 | 386, 393 → 375, 381 | 487, 523 → 531, 519 |
| DTOWN1F | 2.20, 2.27 → 2.30, 2.23 | 2.85, 2.74 → 2.56, 3.00 | 31, 27 → 17, 19 | 381, 383 → 377, 375 | 474, 505 → 492, 499 |

The 0.4–0.75 s of main-thread work removed at CPU ×4 (0.1–0.2 s unthrottled) shortens the slowed loads in five of six
runs, but the loading screen's long tasks barely change: what is left of them is the loading screen's own art, the
race scene's setup and audio, which the next steps should take on. Two workers running at once raise the load's peak
renderer RSS by about 20 MB on average; the race itself holds slightly less, as no worker survives into it. On the car
select screen, stepping through twelve cars cost the main thread 49–53 ms of parsing and compiling (227–320 ms at
CPU ×4); it now costs 6–7 ms (26–32 ms) to post the files to the worker. Browsing 30 cars ends with 9.4 MB of
JavaScript heap instead of 13.2 and 100 MB of `ArrayBuffer` storage instead of 103.

Nothing else changed on screen: the 21 menu-walk screenshots match except those that also differ between two runs of
the old build (credits title, turntable angle, the loading, race and pause frames) and one race-start frame caught at
a different countdown number; under Playwright's clock the countdown frame is pixel-identical in 8 of 9 pairs (the
ninth shows "1" instead of "2", the same scene a moment later). Three races in one session (ENGAF, TMONZA, ENGAF
again) start with no worker alive. The in-race benchmark's physics step (p50 `updateMs`) is 2.1–4.7 ms before and
2.1–4.0 ms after on the same tracks; its ENGAF run reports SwiftShader's `ReadPixels` stall warnings as errors on
both builds.

## Cutting the race's remaining allocations

After the first allocation pass the race still allocated 0.79–0.91 MB per
frame. The top sites were `collect`, `tyreForce`, `normalizeInto`,
`transformDirection` and `wheelContact`. Most of what remained was not new
objects in the code but V8 internals:

- **`Math.hypot` allocates.** It is a variadic builtin and allocates an array
  for its arguments on every call that TurboFan does not lower. `math/hypot.ts`
  adds `hypot2`, `hypot3` and `hypot4`, which run V8's own algorithm (largest
  magnitude, Kahan-compensated sum of scaled squares; the Rust port's
  `js_hypot` already does the same) on locals. `tests/hypot.test.ts` checks
  600,000 argument sets, including NaN, infinities, ±0, subnormals and random
  bit patterns, for the exact bits `Math.hypot` returns. Every call in the
  engine uses them.
- **Boxed numbers.** V8 passes and returns numbers as heap objects across any
  call it does not inline, and it stops inlining once a function's budget is
  spent (`tyreForce` spends it). In `tyreForce` and `wheelContact`, `clamp`,
  `lerp` and `dot` are written out (the same operations in the same order), and
  `combinedSlip` takes its arguments and returns its result through a
  `Float64Array` (`combinedSlipIo`); the exported `combinedSlip` wraps it. A
  closure that wrote `best`, `t` and `segmentIndex` in `queryProgress` boxed
  them on every write and is now a loop.
- **Arrays regrown or rebuilt.** `collect` truncated its three per-node arrays
  for every model instance, which drops their backing stores; it now
  overwrites them. Destructuring in the `mat4` helpers is plain indexing.
  `queryProgress` can write into a caller's progress object, which the ground
  and barrier queries reuse; its spline sampling writes into scratch vectors.
  The minimap's `texturedLineStrip` and unclipped UI rectangles write vertices
  straight from coordinates. Car-to-car contact reuses each car's sphere
  buffers and builds vectors only for an actual contact. The race step reads
  `race.standings` (which sorts and copies every row) once per step instead of
  once per car, and the scene renderer's per-pipeline uniform state starts with
  every field, so its numbers are stored unboxed.

Results are unchanged, not just close. The physics, AI and HUD golden tests
pass on Node 22 and Node 24, a 30-second six-car race sweep on TMONZA, ICEAF
and DTOWN1F writes a byte-identical report, and the Rust oracles
(`rust-oracle*.ts`) write byte-identical output, except that 45 NaN results
in the physics oracle's fuzz cases now carry the other sign bit, which the Rust
check treats as equal (JavaScript cannot observe it). Menu screenshots and the
first race screenshot are pixel-identical to the old build's.

Two alternating rounds per build on 2026-12-06, same setup as the batching
runs (Chromium 158, SwiftShader, 1280×720, 120 warm-up frames, 300 sampled):

| Track | Allocated per frame | GCs | GC time | frameMs p50 | updateMs p50 |
|---|---|---|---|---|---|
| ENGAF | 801 → 373 KiB (**−53%**) | 9, 8 → 78, 77 | 29, 25 → 80, 84 ms | 103 → 106 | 2.9 → 2.6 |
| DTOWN1F | 897 → 446 KiB (**−50%**) | 9, 9 → 55, 81 | 30, 24 → 69, 73 ms | 110 → 116 | 3.6 → 3.5 |
| TMONZA | 834 → 377 KiB (**−55%**) | 9, 9 → 56, 75 | 44, 41 → 78, 83 ms | 121 → 131 | 5.0 → 5.1 |
| ICEAF | 788 → 367 KiB (**−53%**) | 9, 9 → 38, 74 | 26, 27 → 54, 98 ms | 82 → 93 | 3.2 → 3.5 |

Frame times moved by up to 30 ms between two runs of the same build in this
session, so the frame and update columns show no change either way.

### Why the GC count went up

Fewer bytes per frame gave more collections, not fewer. A `--trace-gc` run of
each build on ICEAF shows why. The old build raced in a heap of about 100 MB:
a young generation of about 30 MB, scavenged every few seconds for 0.5–4 ms.
In the new build, 30 s into the page (during the race) V8's memory reducer
runs an `Incremental Mark-Compact (reduce)`, and the heap drops from 90 MB to
25 MB. From then on it scavenges every few frames for 0.4–1 ms each. The trace
shows V8 counting under 0.1% of the time as spent in GC ("mu = 0.999") before
it shrank the heap: V8 treats such a page as allocating slowly, and with half
the allocation the race now counts as one. So the extra GC time is V8 trading
it for a quarter of the memory, at about 0.2–0.3% of the frame time here.

Two things did not change this. A warm-up that allocated 40 MB, with 4 MB of it
live, just before the race (to grow the young generation the way the old
measurement did) still gave 49–70 GCs: the reducer shrinks the heap later
anyway. Keeping the AI measurement last also left it to chance: 2 of 4 tracks
ran with 5 GCs and 2 with 53–58, because the cheaper measurement no longer
grows the young generation reliably. The old build stayed at 9–10 GCs even on a
second race after 20 s in the menus.

On a real GPU at 60 frames a second, the same garbage comes six times as fast,
so collection takes a larger share of the time and V8 is less likely to
shrink the heap. That has not been measured here, since there is no GPU.
Cutting allocation further (most of the remaining 360–450 KiB per frame is
still boxed numbers in the vehicle physics, then the scene renderer, AI and
HUD) lowers the GC count in either heap size.

## Taking the race loop to under 100 KiB a frame

The next pass went after what the last section left: boxed numbers in the
vehicle physics, then the scene renderer, AI and HUD. The rules that worked:

- **Pass objects, not numbers, across calls V8 may not inline.** The tyre and
  ground code passes its numbers through scratch objects and `Float64Array`s
  (`tyreCapacityOf` and its query object, `TrackSpatial`'s query array,
  `scalarArg` and `depthArg` in the scene renderer), and spells out the small
  vector helpers. `hypot2/3/4` are shorter, so they inline, and `hypot3Of`
  reads a vector. `Pose.speed` is computed once per pose.
- **No `x ?? constant` on a number that is used afterwards.** That merge keeps
  the number boxed. The AI's crest lookup, the obstacle speed and the wheel
  friction are written as branches or as plain numbers.
- **Keep backing stores.** Sections, texture bindings, line strips and step
  records are overwritten with counts kept alongside, not truncated, and
  `Array.prototype.fill` and `sort` (both allocate on each call) are replaced
  by a plain loop and a stable merge sort into a reused buffer (`stableSort`),
  which gives the order `sort` gave.
- **Pool what is rebuilt every frame.** Line samples and obstacle records in
  `AiDriver` (the leader and pass-lane choices became loops that pick what the
  stable sorts picked), the race manager's step records, the scene renderer's
  per-pipeline uniform state, the UI builder's draw commands, and the minimap
  layout (cached per course and centre). `race.standings` is computed once
  until the race next changes. `queryTransientProgress` is `queryProgress` into
  a reused result, for callers that read it at once.

Nothing a test or the Rust port can see changed. All 310 engine tests pass, the
six-car race sweeps (TMONZA, ICEAF, DTOWN1F and ENGAF for 30 s; TMONZA solo for
every car) write byte-identical reports, the normalized WebGL call stream for
two tracks, the ribbon and the turntable is identical, and 13 of the 14 Rust
oracles write byte-identical output. The physics oracle differs only in the
sign bit of 5 NaN results in 3 fuzz records. Run with `--jitless`, the old and
new builds write byte-identical physics oracles, and the old build's own
output has 485 negative NaNs without the JIT and 417 with it: the NaN sign
depends on which code V8 optimized, not on the code. The Rust check treats any
NaN as equal. Menu screenshots are pixel-identical; race screenshots differ
only because the cars are elsewhere at the same wall time.

Two alternating rounds per build on 2026-12-06 (Chromium, SwiftShader,
1280×720, 120 warm-up frames, 300 sampled):

| Track | KiB/frame | GCs | GC time (ms) | frameMs p50 | updateMs p50 | renderMs p50 |
|---|---|---|---|---|---|---|
| ENGAF | 375, 386 → 102, 92 | 63, 59 → 11, 20 | 72, 68 → 43, 62 | 88, 88 → 81, 88 | 2.3, 2.1 → 1.7, 1.8 | 1.4, 1.5 → 0.7, 0.8 |
| DTOWN1F | 457, 431 → 95, 94 | 65, 66 → 19, 22 | 79, 81 → 49, 52 | 93, 95 → 88, 91 | 3.0, 2.9 → 2.4, 2.7 | 2.2, 2.2 → 1.3, 1.4 |
| TMONZA | 374, 384 → 67, 66 | 65, 49 → 14, 19 | 92, 73 → 47, 53 | 100, 103 → 96, 104 | 4.1, 4.3 → 3.7, 4.0 | 1.7, 2.0 → 1.1, 1.1 |
| ICEAF | 367, 369 → 71, 72 | 25, 27 → 7, 9 | 44, 56 → 36, 42 | 66, 71 → 64, 72 | 2.4, 2.9 → 2.1, 2.5 | 1.6, 1.8 → 0.8, 1.0 |

Allocation is down 75–82%, the GC count 64–80%, and the JavaScript side of a
frame by about 15% (update) and 40–50% (render). The whole frame is dominated by
SwiftShader drawing, so its p50 is within run-to-run noise. The GC count is
still above the 9 of the build before the first allocation pass on three of
four tracks. What remains is spread thin: the HUD's per-frame draw list and
text layout, the vehicle physics' remaining calls with number arguments (hill
start, controls, powertrain), and the per-car AI frame and control objects.

## Cutting a race load's memory peak

After the menus' art was streamed, a race load set the session's memory peak:
about 630–740 MB of renderer RSS, against 430 MB for the menus. Sampling the
allocations of one ENGAF load (DevTools heap sampling, garbage included) found
414 MB allocated, about 280 MB of it by the track's geometry compile, which
grew plain `number[]` arrays with `push(...)` and copied them into typed
arrays at the end. Three changes:

- **Geometry built in typed arrays.** `compileModelGeometry` and
  `mergeStaticBatches` (`engine/src/render/sceneRenderer.ts`) append into
  doubling `Float32Array` / `Uint32Array` builders and keep one exact-length
  copy. The output is byte-identical: the vertices, indices, dark UVs and
  merged static geometry of all 125 tracks (merged) and 40 cars hash the same
  before and after. A load now allocates 181 MB.
- **CPU copies dropped once uploaded.** `uploadModel` writes the per-node and
  merged vertices into one buffer with `bufferData(size)` and two
  `bufferSubData` calls instead of building a joined copy, and the
  `CompiledModel` keeps only the drawing layout (nodes, batches, bounds) with
  empty vertex and index arrays (≈15 MB for a track). A lost context reloads
  the page, so nothing re-uploads from them. The track's parsed bundle
  (meshes and DXT data, ≈8 MB) is released once its model and collision grid
  are cached (`DemoAssets.release3dBundle`), and every file whose parsed
  result `DemoAssets` caches (3D bundles, PCGs, sound banks, the HUD's minimap
  textures) drops its compressed copy from `HttpVfs` once parsed.
- **Menu backgrounds parked during races.** The eight screen-sized menu
  backgrounds keep 66 MB of pixels. Once the front end's prefetch has
  finished and the menus are idle, each gets a deflated copy
  (`CompressionStream`, `DemoAssets.packUiTexture`: 66 MB → 9 MB, held as
  `Blob`s), fed 1 MiB per task as views of the pixels so the menus keep
  drawing. Deflating last matters: done between the prefetch's PCGs, it
  delayed MAIN_MENU's art by 1.6 s at 5 MB/s. When a race starts loading, the backgrounds that have a copy are
  unregistered, their GPU textures released and their pixels dropped
  (`parkUiTextures`). Once the front end is idle again they are inflated back
  into the same entries (about 50 ms each), and a menu opened before that
  inflates its own through `getPcgEntry`. A background without a copy yet
  stays in memory, so leaving a race never downloads or re-inflates a PCG. No
  race, pause or results screen draws them.

Measured on 2026-12-06 with headless Chromium and SwiftShader at 1280×720,
served from `127.0.0.1`. "Before" is PR 219's stack (208) merged with PR
216's (214, 209), the base of this change. From the title with the network
quiet for 3 s (or 15 s more, "settled", by when every background is packed),
`launchQuickRace` at 5 MB/s (CDP throttle, 40 ms latency), memory sampled
every 100 ms to RACING plus 3 s, then a forced GC ("in the race"). Two
alternating runs per build, track and wait. The scripts are `racemem.mjs`,
`session.mjs`, `return.mjs`, `framestats.mjs`, `transitions.mjs` and
`shots.mjs` in the project's `raceload-mem/` files.

| Track (settled) | Peak renderer RSS | Peak V8 heap | Peak `ArrayBuffer` | RSS in the race | `ArrayBuffer` in the race | Launch → INTRO |
|---|---|---|---|---|---|---|
| ENGAF | 633, 617 → 448, 446 MB | 88, 78 → 38, 38 | 150 → 90 | 471 → 375, 372 | 132 → 36 | 1.59, 1.63 → 1.46, 1.68 s |
| TMONZA | 723, 740 → 496, 483 | 162, 172 → 52 | 174 → 113, 99 | 499, 498 → 382, 380 | 145 → 36 | 1.88, 2.08 → 1.80, 1.74 |
| DTOWN1F | 633, 635 → 456, 463 | 96, 113 → 41, 44 | 151 → 99 | 478, 480 → 376, 374 | 133 → 36 | 2.32, 2.34 → 2.21, 2.21 |

Launched 3 s after the network went quiet, before every background is packed,
the peaks are 494–528 MB (from 631–742) and the race holds 387–400 MB (from
469–498). Over a whole session (title, every menu screen, an ENGAF race, no throttle),
the renderer's peak went from 637 and 653 MB to 480 and 467 MB, and the race
holds 376 MB after a GC instead of 477–479. The menus' own peak is unchanged
(427 and 430 MB before, 428 and 423 after). Menu transitions at 5 MB/s match
the old build: from the settled title, MAIN_MENU in 108–115 ms before and
126–155 after, and the 17-screen walk in 733–956 ms before and 788–793 after;
from the moment the title appears, MAIN_MENU waits for BKGNDS in 7.4–7.8 s
with both builds. The deflated copies are 9 MB of `Blob` storage, which
Chromium keeps in the browser process.

The race itself is unchanged: the same 46–48 requests and bytes, the same draw
calls, triangles and buffer uploads per frame, and the same 86 frames from
INTRO to RACING. Frame times in the race are within run-to-run noise (p50 118
and 110 ms after, 123 and 126 before). Leaving a race for the main menu takes
as long as before (END RACE to the first frame with its art: 172–234 ms
after, 132–230 ms before), and the main menu and OPTIONS opened after a race
are pixel-identical to the old build's. All 21 screenshots match the old
build except the credits title, the turntable car, the loading chaser and the
race and pause frames, which also differ between two runs of the old build.
All 324 engine tests and 52 Node tests pass, and the scene, PCG, SPC, fonts,
text, UI, race and tracks oracles the Rust port checks against are
byte-identical.

## Where a race frame's time goes

Profiled on 2026-12-06 in headless Chromium with SwiftShader, a 1280×720
viewport, six cars racing, at normal speed and with the main thread slowed 4×
(`Emulation.setCPUThrottlingRate`). **Timings are SwiftShader, not GPU
numbers.**

- **SwiftShader frames (57–86 ms) are fill work.** JavaScript takes 2–4 ms of
  them. Skipping the opaque world pass drops TMONZA from 84 to 17 ms (the 60 Hz
  cap) and DTOWN1F from 75 to 37 ms. Within that pass, the cost is per pixel,
  not per triangle: 4× MSAA adds about 25 ms (`antialias: false`: 85 → 60 ms on
  TMONZA, 79 → 53 on DTOWN1F), and the mesh fragment shader about 26 ms (a
  texture-only shader: 85 → 58 ms). None of these can change without changing
  pixels.
- **Tried and dropped, because frame time did not move.** Culling the merged
  static batches in 128-triangle chunks cut the submitted triangles by 13–22%
  (TMONZA 123,341 → 106,958, ICEAF 78,383 → 60,997) with no change in frame
  time. Front-to-back opaque order, a discard-free opaque shader, drawing the
  sky after the world, and compile-time shader flags in place of the boolean
  uniforms each moved frame time by less than the run-to-run noise (the flags by
  at most 9%, measured with every flag forced off).
- **On a real GPU the frame is main-thread JavaScript.** At 4× slowdown the
  scene renderer took 4–6 ms a frame. Its largest part was `collect`: on
  DTOWN1F, 3.3 of drawFrame's 6.7 ms, mostly walking every node of the
  track each frame. Physics costs about 0.4 ms per 1/120 s substep for six cars
  at 4×, so about 0.8 ms a frame at 60 Hz; SwiftShader's long frames run 10–13
  substeps each, which is why `updateMs` looks large in these runs.

## Caching the static track's draw list

For a model drawn at its own static pose, such as the track, `collect` used to
walk every node and transform every per-node batch centre on every frame,
although the result depends only on the model. `staticPoseDraws` builds that
list once per compiled geometry: the per-node batches that pass the same tests
(the node is reached, not a shadow, not already in a merged static batch), each
with its node's world transform and its world-space centre. Each frame
then runs only the frustum test and records the draw. Cars, models with an
instance transform, `nodeTransforms` or `hiddenNodes` keep the general walk.

The renderer issues the same GL calls as before: the ENGAF golden of the
scene's full GL call log is unchanged. Rendering every frame of a race twice in
the same page, once with the old walk and once with the cache, and comparing
`readPixels` gave 0 differing bytes in all 957 frames from intro to race on
ENGAF, DTOWN1F, TMONZA and ICEAF. Dropping every seventh per-node draw in
the same harness, as a check that it finds differences, changed 213 of 240
frames.

Both runs on 2026-12-06 on the same machine, as above. `renderMs` is the CPU
time of `render()`; draw calls and triangles are identical before and after.

| Track | `renderMs` p50 / p95, 1× | `renderMs` p50 / p95, 4× (two runs) |
|---|---|---|
| ENGAF | 0.8 / 1.2 → 0.6 / 0.8 | 3.4 / 5.8, 3.3 / 5.1 → 2.4 / 4.1, 2.6 / 4.4 |
| DTOWN1F | 1.3 / 2.0 → 0.9 / 1.5 | 5.4 / 9.2, 5.5 / 11.1 → 4.1 / 8.2, 4.3 / 8.3 |
| TMONZA | 0.9 / 1.4 → 0.6 / 1.0 | 4.5 / 7.1, 4.3 / 7.4 → 3.2 / 5.9, 3.0 / 5.5 |

In a 4× CPU profile of DTOWN1F, `collect` fell from 3.3 to 1.3 ms a frame
(0.7 ms of it the track, the rest the six cars) and drawFrame from 6.7 to
4.6 ms.

The same change decodes DXT1 and DXT3 blocks and swaps BGRA texels a 32-bit
word at a time on little-endian platforms (all browsers in practice; others
keep the per-byte loops). The output is byte-identical: all 1,222 PCG entries
and 99,172 `textures.DXT` mip levels in `game/` decode to the same bytes as
before, and a test checks random blocks of every size from 1×1 to 13×13 and
unaligned payloads against the old decoder. The race's HUD and loading art
decodes went from 35 to 25 ms at 4× slowdown on TMONZA. The two 2048×2048
title and loading backgrounds decode in about the same time as before (91 → 84 ms
together at 4×): the work there is mostly allocating and copying 16 MB each.

## Ground queries through 4 m sub-cells

Every physics substep asks the track for the ground under each wheel and the
body of all six cars (`queryGroundBelowInto` and `queryGroundInto`). Each
query scanned every ground triangle listed in its 64 m grid cell: on average
111 along ENGAF's racing line, 250 on DTOWN1F and 401 on TMONZA (up to 841),
almost all of them rejected by the point-in-triangle test. In a 4× CPU profile
the scan was 40–65% of the physics step.

`buildGroundGrid` now also splits each cell into 16 × 16 squares of 4 m
(`subdivisions`, `subStart`, `subTriangles` in `GroundGridData`), and a query
scans only its square's list. A square lists, in the cell's order, every
triangle of the cell whose test can pass anywhere in it, so the scan sees the
same candidates in the same order and returns the same triangle, height, normal
and surface, bit for bit:

- The test keeps a triangle when each of its three edge functions is at most
  1e-7. The three always sum to minus twice the triangle's area `d`, so the
  test passes exactly inside the triangle scaled about its centroid by
  `1 + 3e-7 / d` (barycentric weights of at least `-1e-7 / d`). Each
  triangle's squares come from the bounds of that scaled triangle, with a
  hundred times the scan's worst rounding error added to the 1e-7 and another
  millimetre around the bounds. A triangle too thin for this arithmetic is
  listed in every square of its cells.
- Cells stay as they were, so a triangle is still found only through the cells
  its own bounds touch; `oversized` triangles are still scanned by every query.
- The cell lookup reads a dense table over the cells' bounding rectangle
  instead of two `Map` lookups (it falls back to the maps for a sparse grid).

The grid is built in the geometry worker with the track, 2–10 ms more than
before (ENGAF 7 → 6 ms, DTOWN1F 8 → 9, TMONZA 19 → 30, ICEAF 6 → 10 in Node),
and takes 0.3–1.5 MB more (ENGAF 0.6 → 0.9 MB, TMONZA 4.1 → 5.6 MB).

How it was checked, on 2026-12-06:

- **Ground queries.** On all 125 installed tracks, 117.7 million queries
  (both kinds, at 40 random points around every racing-line point and at the
  corners, midpoints and random points of every third ground triangle's edges,
  on the edge and 1e-12 to 1e-4 m either side of it) return the same hit,
  height, normal, surface name and record as the previous build, bit for bit.
  The same queries run 5.3 times faster (23.9 → 4.5 s).
- **Races.** The race sweep (`npm --prefix engine run race-sweep`, six AI
  cars for 45 s on all 125 tracks) writes a byte-identical report. The Rust
  track and AI oracles' TypeScript side (`rust-oracle-track.ts --drives` and
  `rust-oracle-ai.ts` from the Rust branch, run with Node 24 against this
  engine) writes byte-identical files: 125 tracks' query sets, 125 one-lap
  drives and the AI sequences.
- **Tests.** A new test builds random ground with slivers, millimetre
  triangles and corners on square borders, and checks at points on and a hair
  either side of every edge that each triangle passing the test is in the
  point's square, that each square keeps its cell's order, and that 40,000
  queries match a grid scanned a whole cell at a time. With the tolerance
  bounds removed it fails.

Measured on the same machine, alternating builds. The race step of six AI
cars (the race sweep's step) in Node, ms per simulated second, two runs:

| Track | Before | After |
|---|---|---|
| ENGAF | 72.8, 51.3 | 28.1, 32.4 |
| DTOWN1F | 70.0, 66.0 | 25.5, 27.9 |
| TMONZA | 112.7, 100.4 | 24.0, 25.0 |
| ICEAF | 53.2, 54.5 | 27.0, 21.3 |

In headless Chromium (SwiftShader, 1280×720), CPU profiles of 200 race frames
with six cars, ms a frame inclusive, two runs each. SwiftShader frames are
long, so each runs 10–20 substeps; the frame totals are similar in both builds.

| Track, CPU | Ground queries | Physics `step` | `stepRace` |
|---|---|---|---|
| ENGAF, 4× | 5.9, 5.9 → 0.9, 1.1 | 14.3, 14.0 → 9.0, 9.2 | 17.1, 16.7 → 11.7, 11.9 |
| DTOWN1F, 4× | 10.5, 10.8 → 1.2, 1.2 | 18.3, 18.9 → 7.9, 7.5 | 21.3, 22.3 → 10.5, 10.1 |
| TMONZA, 4× | 18.6, 17.9 → 1.4, 1.4 | 27.2, 25.9 → 7.5, 7.5 | 30.1, 28.5 → 9.9, 9.8 |
| ENGAF, 1× | 1.3, 1.3 → 0.2, 0.2 | 3.0, 3.0 → 1.8, 1.9 | 3.5, 3.5 → 2.3, 2.5 |
| DTOWN1F, 1× | 2.1, 2.1 → 0.2, 0.2 | 3.5, 3.7 → 1.6, 1.6 | 4.0, 4.2 → 2.2, 2.1 |
| TMONZA, 1× | 3.6, 3.7 → 0.3, 0.3 | 5.0, 5.1 → 1.7, 1.6 | 5.5, 5.5 → 2.2, 2.0 |

The physics step no longer depends much on the track: it was 2–3.5 times
slower on TMONZA than on ENGAF, and is now about the same.

### The bench's `ReadPixels` failure

The bench failed ENGAF on every build because the page logged
`GPU stall due to ReadPixels` four times. Nothing in the game reads pixels:
with `--use-angle=swiftshader`, Chromium marks the GPU as software-only and
composites the page in software (`chrome://gpu`: "Compositing: Software only"),
so it reads every WebGL frame back to the CPU. A blank page that clears a
WebGL2 canvas logs the same four messages, with any context attributes
(antialiasing on or off, `alpha`, `preserveDrawingBuffer`, `desynchronized`).
Chromium logs the message at most four times per browser, and the bench uses
one browser for all tracks, so only the first track measured failed.

The bench now launches Chromium with `--use-angle=vulkan`. ANGLE's Vulkan
backend runs on the same SwiftShader device (the renderer string is unchanged:
`ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero) (0x0000C0DE)),
SwiftShader driver)`), but Chromium then composites on the GPU and never
reads the canvas back. The blank page logs nothing, and the bench passes on
every track. Antialiasing and the context attributes are unchanged.

Two alternating rounds on 2026-12-06, default tracks, 1280×720, p50 (draw
calls and triangles are the same in every run):

| Track | `frameMs`, old flag → new flag (previous build) | `updateMs`, old flag (previous build) → new flag (previous build) → new flag (this build) |
|---|---|---|
| ENGAF | 102.0, 111.9 → 102.3, 112.8 (old flag: failed) | 2.2, 2.8 → 2.2, 2.5 → 1.5, 1.5 |
| DTOWN1F | 104.6, 135.3 → 106.4, 107.1 | 3.1, 3.9 → 2.9, 3.0 → 1.5, 1.5 |
| TMONZA | 115.7, 149.0 → 123.4, 126.4 | 4.1, 5.1 → 4.4, 4.4 → 1.4, 1.4 |
| ICEAF | 77.2, 78.7 → 77.7, 82.5 | 2.6, 2.6 → 2.6, 2.5 → 1.5, 1.5 |

`updateMs` p95 fell from 4.4–7.8 ms to 2.0–2.7 ms. Frame times under the new
flag are within the run-to-run noise of the old one (both are SwiftShader
rasterisation); compare timings only between runs made with the same flag.


## The bench's warm-up

The bench used to sample after 120 frames. Since the AI limits are
precomputed ([Precomputing the AI limits](#precomputing-the-ai-limits)), a race
load no longer drives the car physics, so the physics first run in the race
itself. Until V8 has optimized them, the number arguments and results of
functions such as `tyreForce`, `updateWheels` and `resolveTrackContacts` are
allocated on the heap, and 120 frames sampled that. On ENGAF after 120
frames, PR 222's head (the last change before the table) allocated 91 KiB a
frame and PR 223's head 159 KiB. After 1,800 frames, PR 222's head allocated
51 KiB and main, which includes PR 223, 57 KiB.

How much race 120 frames cover also depends on the renderer. The engine
advances the race by each frame's wall time, at most 50 ms (`App.tick`), so
SwiftShader, at 65–130 ms a frame, runs 50 ms of race a frame, and a GPU at
60 fps runs 17 ms. The bench now warms up for race time counted the same way
(`--warmup-seconds`, default 60). That is about 1,230 frames under
SwiftShader and 3,600 on a GPU. The report records each track's `warmup`
(frames and race seconds). The cars should still be on their first lap when
sampling ends: in an 85 s race sweep of the four default tracks (six AI cars
at a fixed 60 Hz step), the leading car covered 1.7–3.1 km, and their laps
are 3.2–5.8 km.

ENGAF under SwiftShader, 2026-12-07, one run per warm-up (two at 60 s). "Physics" is the
part of the 10 largest allocation sites that is in the car physics
(`tyreForce`, `updateWheels`, `resolveTrackContacts`, `updatePowertrain`,
`updateControls`, `hypot2`):

| Warm-up | KiB/frame | Physics in the top sites (KiB/frame) | GCs |
|---|---|---|---|
| 120 frames (5.9 s of race) | 151 | 40 | 13 |
| 30 s of race | 74 | 8 | 17 |
| 60 s | 58, 61 | 2.5, 5 | 23, 24 |
| 90 s | 57 | 2 | 22 |
| 180 s | 51 | 2 | 20 |

The default tracks, 120 frames → 60 s of race:

| Track | SwiftShader KiB/frame | GPU KiB/frame (AMD Radeon, RADV) |
|---|---|---|
| ENGAF | 151 → 61 | 146 → 48 |
| DTOWN1F | 141 → 58 | |
| TMONZA | 82 → 56 | 137 → 45 |
| ICEAF | 127 → 59 | |

Past 60 s the allocation still falls a little. What remains is the HUD's
draw list and text, the scene renderer's `collect` and the AI, as in
[Taking the race loop to under 100 KiB a frame](#taking-the-race-loop-to-under-100-kib-a-frame).
The GC count goes up while allocation goes down, as described in
[Why the GC count went up](#why-the-gc-count-went-up). `updateMs` p50 is
1.6–1.7 ms after 60 s and 1.7–2.1 ms after 120 frames.

A track now takes 2 to 3.5 minutes under SwiftShader (TMONZA is the slowest),
so the four default tracks take about 10 minutes and `--all` roughly 5 hours.
`--warmup-seconds 6` warms up about as long as the old 120 frames did under
SwiftShader.
