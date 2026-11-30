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
