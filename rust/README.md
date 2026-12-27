# Rust rebuild (`rust/`)

A port of the PC game Ford Racing 3 (`game/fr3.exe` with its plugin `FR3AddOns.asi`) to Rust, function by function, from the machine code. The
specifications are in [`docs/original/`](../docs/original/); [`PORT.md`](../docs/original/PORT.md) is the plan: crates, number model, borders, rules.
It reads the original files in `game/`; no original code runs. It does not depend on the TypeScript engine in `engine/`.

| crate | what |
|---|---|
| `fr3-vfs`, `fr3-formats` | files and their formats |
| `fr3-base` | the numbers of the original (x87, 53 bits, rounded toward zero), random generators, vectors, memory images |
| `fr3-api` | plain data between the crates |
| `fr3-sim` | a race: cars, tyres, collision, tracks, AI, the 11 modes, cameras, effects |
| `fr3-career` | content, drivers, unlocks, cups, challenges, rewards, the save file |
| `fr3-ui` | the .UI engine, every page, the HUD |
| `fr3-input` | keyboard, pads, wheels, bindings, vibration |
| `fr3-video` | the films and the music files (ASF, WMV, WMA) |
| `fr3-render` | the Direct3D 9 pipeline of the original on wgpu |
| `fr3-audio`, `fr3-audio-worklet` | mixer, sounds, music, announcer; the mixer for the browser |
| `fr3-net` | the network game |
| `fr3-play` | the program: the way through the game, main loop, window, browser, `capture` |

## Build and test

The toolchain is pinned in `rust-toolchain.toml`; rustup installs it on first use. On Linux `libasound2-dev`, `libudev-dev` and `pkg-config` are needed
(sound, pads).

```sh
cd rust
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked
cargo clippy -p fr3-render -p fr3-audio -p fr3-audio-worklet -p fr3-play --lib --target wasm32-unknown-unknown --locked -- -D warnings
```

The tests compare with data taken from the original: memory, calls, pictures, sounds and files, recorded with `scripts/reference/`. They are part of each
crate (`tests/data`). Two test programs also have a second reader to compare with, the TypeScript engine's, for the binary file formats:
`fr3-vfs/tests/corpus.rs` and `fr3-formats/tests/corpus.rs`. They need files that its scripts write, and are skipped without them outside CI:

```sh
npm --prefix engine ci
npx --prefix engine tsx engine/scripts/rust-oracle.ts > /tmp/oracle.jsonl            # FR3_TS_ORACLE, every file unpacked
npx --prefix engine tsx engine/scripts/rust-oracle-dxt.ts > /tmp/oracle-dxt.jsonl    # FR3_TS_DXT_ORACLE; also xbx, scene, pcg, spc, fonts
```

`docs/original/replaced-tests.md` lists the tests of the earlier port of the TypeScript engine and what took their place.

## Play

```sh
cargo run --release -p fr3-play                         # reads ../game; the whole monitor
cargo run --release -p fr3-play -- --window 1280x720 --no-intro
```

`--game DIR`, `--save FILE`, `--language N` (0 English, 2 French, 3 German, 4 Italian, 5 Spanish), and the original's own `nomusic`, `nosound` and
`no_particles`. On Windows language, sound, name of the driver and network interface come from the registry key of an installed Ford Racing 3, as in the original;
elsewhere `--language`, `--name NAME` and `--address ADDRESS` stand for them. Without an address network games go by the last interface that is not loopback, as in the original. LAN SEARCH finds nobody, as in the original (its question to all is refused by the
system); with `--broadcast 255.255.255.255` it works. With the whole monitor Alt+F4 does nothing, as in the original: EXIT TO OS in the main menu ends the game. A second copy says that
the game runs already and ends (`--another` starts it all the same). The keys
are those of the original: arrows and Return in the menus, Escape back; the race keys are on the controls page of the options. Drivers are kept where
the original keeps them, `SAVEDATA/AUTOSAVE/AUTOSAVE` in the directory of the game, in its format.

## Long runs

`crates/fr3-play/tests/soak.rs` plays races and pages one after the other with random input: every track with every mode, any cars, windows from 1x1 to
5120x1440, lost focus, pads that come and go, a lost graphics card, no sound device. As a test it does so for four races or 45 s. For longer:

```sh
FR3_SOAK="seconds=3600 seed=2 playful=30" cargo test --release -p fr3-play --test soak many -- --nocapture
```

`calm=1` only drives, so that the 1375 pairs of track and mode follow each other quickly (`from=N` begins at one of them); `long=1200` makes every race
that many seconds long. After each race it prints the memory of the process and the time of a tick, of the preparation of a picture (the graphics card does nothing, unless
`draw=1`) and of loading. A panic names the race; the same `seed` gives the same way again. On 26 December 2026 (`valgrind --tool=callgrind`, one race
at mixed sizes) a picture took about 8 million instructions of the processor, a tick below 1 million; the process stayed at 200 to 300 MB over 400,000
passes and hundreds of races.

## Play a script

`capture` plays key presses with times through the whole application without a window, and writes pictures, states, the way through the game and the
sound. The clock stands still while the game computes, so a script gives the same on every machine.

```sh
cargo run --release -p fr3-play -- capture --game ../game --out /tmp/menu --sound \
  --steps "wait module=62; sleep 1.5; key Return; wait module=12; sleep 1; shot drivers; dump drivers"
```

The steps are described at the top of `crates/fr3-play/src/capture.rs`. `scripts/reference/probes/gameflow_script.py` plays the same script in the
original and compares: the way, the states, the save file, the pictures. `crates/fr3-play/tests/gameflow.rs` repeats such scripts.

## Packs and the browser

```sh
cargo run --release -p fr3-play -- packs --game ../game --out DIR     # base.pak, and one pack for each track and each car
crates/fr3-play/web/build.sh ../game OUT                              # needs wasm-bindgen-cli 0.2.130; uses wasm-opt if it is there
node crates/fr3-play/web/smoke.mjs http://localhost:8000/index.html OUT_DIR   # needs playwright
node crates/fr3-play/web/compare.mjs http://localhost:8000/index.html OUT_DIR drivers pause cup_start   # scripts of the original
```

With a `base.pak` beside it the program plays from the packs. Serve `OUT` over HTTP and open `index.html` (`?nointro`, `?language=N`, `?nomusic`,
`?nosound`, `?no_particles`); it draws with WebGPU or WebGL2, mixes the sound in an audio worklet, and keeps the drivers in the storage of the page.
