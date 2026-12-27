# Working brief: make the Rust rebuild match the original game

**Goal.** `rust/` must behave, look and sound the same as the ORIGINAL game: `game/fr3.exe` as shipped here, with its
`FR3AddOns.asi` plugin loaded. Every screen, asset, race, track, mode, rule, number and animation.

**Authority, highest first**
1. The running original (`scripts/reference/fr3ref.py`) and its machine code (`fr3re.py`, `emu.py`).
2. The data files in `game/` as the original's code interprets them.
3. Nothing else. `engine/` (TypeScript), `docs/game-modes.md` and the current Rust code are *guesses* by earlier
   authors; much of it is wrong. Never cite them as evidence. `docs/analysis.md` and `recovered/*.h` are byte-checked
   for the 2004 DEMO exe: struct layouts usually carry over, addresses do not.

**Tools** (all in `scripts/reference/`; each prints its usage)
- `fr3re.py` browse the decompilation: functions, xrefs, strings, source modules, raw asm, static data. Ghidra's
  pseudocode loses register arguments and x87 details: read `--asm` for anything numeric. Record what you identify with
  `fr3re.py name ADDR name note` (shared by every agent) and look names up first with `fr3re.py names REGEX`.
- `fr3ref.py` run the original with your own instance number: keys, screenshots, live memory reads/writes, watches,
  snapshots. At most 3 run at once on this 4-core machine: start late, batch the work in one script, ALWAYS `stop`.
  Use `--size 640x480` unless resolution matters. The saved game opens past the title into the main menu with an existing
  profile. Movies are stubbed out. Rendering is software, so frame rate is low; the game steps by real time.
  Take a number nobody has (`ls artifacts/reference/inst`): `start` stops what runs under it, and refuses if another live script owns it.
- Pictures of single steps of a race: call `g.every_step_draws()` first and save with `g.presented(PATH)`. Otherwise the plugin leaves the drawing out while the game is behind real
  time, and after any pause `step(1)` + `shot()` gives an OLD frame. A scene that stands still for 9 or more steps is not affected. Never compare a picture without checking that it changed.
  With `every_step_draws` the exe draws the 3D before the tick and the HUD behind it: the HUD is one step ahead. What the player sees, both of the same step, is drawn by the plugin's own function P:8590: `probes/pictures-standard_live.py` calls it after each step.
- `emu.py` (run with `~/.local/share/fr3-tools/venv/bin/python`) call any original function on a snapshot or on the
  static image: the way to get exact numbers and test vectors. A race snapshot: `artifacts/reference/snap_race0`
  (quick race, about 3 s in, 640x480, no-one paused). Snapshots are ~700 MB: delete yours when done.
- `native.py`: the same functions on the same snapshots as machine code of this processor: 50 times faster than `emu.py`, a real x87, no hooks in Python. Whole races in seconds (`probes/race-sweep_races.py`).
- `probes/menu_walk.py` (pictures) and `probes/lockstep.py` (all numbers): the whole port beside the running original, pass by pass, with the same keys and one clock: menus, races, replays. The first thing to run when
  something looks different.
- The current Rust build: `rust/target/release/fr3-play capture --help` renders screens and races offscreen to PNG.

**Rules**
- Evidence for every claim: an address, a memory read, an emulator result or a screenshot. Mark anything unproven
  "UNVERIFIED". Say plainly what you could not determine. Do not invent plausible values.
- Never modify `game/`, `engine/`, or anything in `artifacts/reference` except your own instance. Kill only processes
  you started. Temporary files go in `artifacts/reference/work/<your label>/`; delete large ones.
- No git commits, branch changes, stashes or resets unless your task says so. Other agents share this checkout.
- Commands: finish within a couple of minutes each; run at most 2 parallel jobs (`CARGO_BUILD_JOBS=2`).
- **Rounding of older emulator numbers.** Until 25 December 2026, 11:35 UTC, `Emu(...)` without `fpcw=` ran at 0x7f (24 bits, round to
  nearest) instead of the game's 0x1e7f (53 bits, truncation). Always pass `fpcw=0x1E7F`. Float results in the specs that came from these probes may be off in the
  last digits; make them again before using them as exact test data: `addons-plugin_vectors`, `camera_lib`, `camera_records`, `collision_dump`,
  `collision_obstacles`, `collision_walls`, `effects_defs`, `render-cars_check`, `render-cars_trace`, `render-world_*`, `save-profile_*`, `track-progress_*`,
  `ui-front_tables`. `camera_vectors.json` and `audio-effects_vectors.json` have been remade. The race traces and the collision, physics-core, AI and HUD vectors were made at 0x1e7f.
