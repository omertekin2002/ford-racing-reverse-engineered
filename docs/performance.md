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

It writes `artifacts/bench/frame-stats.json` (git-ignored, `--out` to change).
The file holds the browser version, the WebGL renderer string, whether that
renderer is software GL (`softwareGl`), the engine revision (`-dirty` when
`engine/src` has uncommitted changes) and, for each track, the canvas size, the
car, the race phase at the start and end of sampling, load and sampling wall
times, the frame-stats summary and any errors. The benchmark exits non-zero if
WebGL2 is unavailable, if any console error, WebGL warning, failed request or
HTTP error occurs, if a track never reaches the race, or if a track records no
draw calls or triangles.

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
