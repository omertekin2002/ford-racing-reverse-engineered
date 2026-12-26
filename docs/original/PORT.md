# Port plan: how the Rust rebuild is put together

The rebuild is a **port of `fr3.exe` + `FR3AddOns.asi`**, function by function, from the specs in this folder and the machine
code itself. The earlier Rust code (a port of the TypeScript guess) is gone; `replaced-tests.md` lists its tests and what replaced them. `BRIEF.md` has the authority order and
the tools; machine code wins over specs.

## 1. Crates

| crate | holds | depends on |
|---|---|---|
| `fr3-vfs`, `fr3-formats` | files and file formats (kept, corrected) | formats may use base |
| `fr3-base` | number model, text numbers, random generators, vectors, memory images of the original | vfs |
| `fr3-api` | plain data that crosses borders: input events, sound events, race draw state, 2D primitives. No logic | base |
| `fr3-sim` | everything that runs in `game_tick`: world state, bodies, cars, tyres, drivetrain, collision, track line, AI, modes, race events, timers, cameras, effect particles, clock of the HUD queue. No IO, no clock, no graphics | api, base, formats |
| `fr3-career` | content lists, profiles, records, unlocks, cups, challenges, rewards, rating, the AUTOSAVE format, race setup (opponents, liveries, grid, targets) | base, formats |
| `fr3-ui` | the .UI engine, text, every menu screen, the HUD | api, base, career, formats, input, sim |
| `fr3-input` | bindings, rebinding, keyboard/pad/wheel events, vibration effects | api, base, career, formats |
| `fr3-video` | ASF, WMV1, WMV3 and WMA 2 decoding: `Movie` and `Player` for the movies, `Sound` for the `.WMA` music | - |
| `fr3-net` | the network game: UDP, session, LAN search, members, reports, lobby. Wire compatible with the original. Native only: in a browser every port fails to open | base, sim |
| `fr3-render` | `pipeline/`: the Direct3D 9 pipeline of the original on wgpu | api, base, formats |
| `fr3-audio` | `original/`: software mixer, car/world/menu sounds, music, announcer | api, base, formats |
| `fr3-play` | `gameflow/`: gameflow object, main loop and pacing, window, browser, glue, `capture` | all |

## 2. Numbers

The original computes on the x87 with 53 bits, **rounding toward zero**, and every store to an f32 truncates (control word 0x1e7f). It is the same in the
simulation, the menus and the HUD. Use `fr3_base`:

- `r(x)` loads an f32, `+ - * /`, `.sqrt()` and comparisons work on the stack value (`Real`), `.s()` stores. `(r(a) * b + c).s()`. `a * b` on two plain `f32` is a bug.
  What is stored and what stays on the stack comes from the listing: `scripts/reference/probes/physics-core_sym.py ADDR` prints one expression per store (`=S`).
- Float to integer: `.to_i32()` truncates (0x40a070 and the FISTP after 0x5336da are the same thing here). `.floor()`, `.ceil()`, `.frac()`.
- `sin cos tan atan2 atan asin acos ln exp powf f2xm1 y_log2` are the x87 instructions or the exe's C library. Do not use `f32::sin` and friends.
- `Vec3`, `Mat`: every method is one function of 0x42a0c0..0x42cfb0 in its operation order; look there before writing your own dot product.
  Rows of a matrix are right, up, forward, position; body to world is `m.rotate(v)`. Angular signs: `physics-core.md` 2.
- Text numbers of all .DAT files: `fr3_base::text::parse_f32` (`1.75` is 1.7499999). The .UI files round differently (`ui-engine.md` 3.2). All text files are read by `fr3_formats::data`.
- Proof: `fr3-base/tests`: basic operations equal a real x87 bit for bit on millions of inputs, the library equals the original's own functions, and the same tests pass on wasm32.
  The emulator's FYL2X is less exact than hardware (last bits of `powf`, `ln` as f64); its FSIN reduces large arguments with the exact pi, hardware with 66 bits. Neither shows in a stored f32 in practice.

Target: **bit-identical**. A tolerance in a test needs a stated reason.

## 3. The world and its images

`fr3_sim::World` is the complete state of a race. Each struct is declared with `original!`: field, original offset, type. That gives a loader from memory of the original, a bit comparison
with the path of each difference, and a zero value. Cars, models, drivers and slots 0..5 share one index (`CarId`, the grid index).

```
PY=~/.local/share/fr3-tools/venv/bin/python;  D=rust/crates/fr3-sim/tests/data
$PY scripts/reference/world_dump.py SNAPSHOT $D/x.bin --ticks 1,2,60 --script "0:t=1"          # states "start", "1", "2", "60"
$PY scripts/reference/world_dump.py SNAPSHOT $D/x.bin --around 0x4fdbf0 --hit 2 --after-ticks 5   # states "before", "after" of one call, prints its arguments
```
```rust
let mut w = World::load(&Image::state(FILE, "before")?)?;
my_function(&mut w, car);
assert_same(&w.bodies, &World::load(&Image::state(FILE, "after")?)?.bodies);
```
- `world_dump.Dump` does the same inside a probe (any emulator state, extra memory for arguments). So **each area is tested alone**: the state before comes from the original, no other area has to work.
- Clean snapshot of a race at GO: `artifacts/reference/work/numeric-oracle/snapA` (JAPBF, COBRA, RACING). Others: `navigate.py N race TRACK --car .. --mode .. --snapshot DIR`; delete them when done.
- Images already in `fr3-sim/tests/data`: `japbf_racing` (start, 1, 2, 5, 60; full throttle from GO), and every other mode 150 ticks after GO: `florb_boost` (with props), `alas_elimination` (snow), `oval_overtake`, `oval_duel`, `oval_drafting`, `jap_raceline`, `jap_relay`, `jap_skills`, `jap_seconds_out`, `jap_timeattack`. An image is 100 to 250 KB; keep a crate's data below about 5 MB,
  put many calls into one file as states (a state stores only what differs), not many files.
- Not in an image: walls and ground (`track::ground::Geometry`, from the track files), the overlay queue, the replay. Mode blocks other than the running mode's are zero.
- The whole program: `probes/lockstep.py N SCRIPT OUT` plays a script of keys in the port and in the running original, pass by pass with one clock (any refresh rate), and compares gameflow, clocks, generators, messages, save file and every bit of the race; `--golden` makes test data for `fr3-play/tests/lockstep.rs`.
- Race flow end to end: `trace.py` JSON and `numeric-oracle-traces.json` (`numeric-oracle.md` 7).

Frame table row: 13 (0.0166 s) at 60 Hz, which every trace uses; 1 (0.0083 s) at 120 Hz and more, and when the refresh rate is unknown.

## 4. Borders

| from | to | how |
|---|---|---|
| devices | `fr3-input` | the device list once (`set_devices`), `attach_profile` when the main menu opens, `set_context` for the bindings, `Devices` once per main-loop pass; `Input::poll` gives `api::input::InputEvent`s in the original's order |
| input | sim | `fr3_sim::controls::apply(world, event)` for each event **before** the tick |
| input | ui | `Ui::input(events, raw, cx)` |
| gameflow | sim | `create::create_race(Setup)` (`fr3-sim/tests/race/mod.rs` builds one from the files; `create::segment_limits(&old_world)`, `world.rng` and `clock.game_time` go on into the next `Setup`; RESTART and VIEW REPLAY make the race again, the latter with `replay: Some(world.recording)` after `replay::stop_recording`), then `create::carry_on(&mut world, &old_world)` when there was a race before, `world.window` when the window changes, `tick::game_tick(world)`, `world.speaking` before each tick, `session::{enter_pre_race, skip_intro, pause, resume, request_end, write_results}`; `flow.stage` says when the race (or the demo) is over; `output.records` are times for the track records |
| gameflow | sim, HUD | `Hud::new(files, career.content, world)` for each race that is loaded; after RESTART keep the object; `Hud::draw(&mut world, settings, step, list)` once per picture, after the scenes of all views (step = the sum of `clock.tick_dt` of the ticks since the last picture, 0 for a picture between two ticks). It draws, and does what the original's HUD changes and plays while it draws (`modes::view_drawn`, `overlay::drawn`, the drift and jump counters); do not call it while the race is paused or F9 has switched it off. Then `take_bests` for the profile (`best_drift` ..). Without the HUD (tests of the simulation) `modes::hud_drawn(world, dt)` and then `overlay::drawn(world)` do the same to the race |
| sim | audio | `world.output.sounds` (events, in order; the caller empties it) and `sound::race_sound(world)` once per pass; whoever has the renderer fills in `RaceSound::animated` |
| gameflow | audio | `Sound::with_device(files, Output::open()?.device())`, or `Sound::remote` with `fr3-audio-worklet/web/device_output.js` in the browser; `load_race` with the kinds of the animated objects. In each main-loop pass, in the order of 0x49a530: the pictures of FR3AddOns until the next tick is due with `events` (those of the HUD), input, `events` (those of the input), `mix`, menus and tick, `events` (theirs), `race(race_sound)` while a race is loaded, also when it is paused. Music and announcer: `switch_off` for the arguments `nomusic` and `nosound` before all else; `set_language` at the start and when the language changes; `load_music(List::Menu, engine generator)` at the start, after `unload_race` and after the demo, `List::Race` with each `load_race`; `set_volumes` when a profile is chosen, then `apply_volumes`; `SoundEvent::Music(..)` where the table in `music-speech-movies.md` 2.3 says so, `MusicPause` and `MusicResume` with the pause menu; `set_focus` in each pass (without the window's focus the effects are silent); `fade_out(dt, elapsed)` until it is true before a race or the demo is loaded, then `release` (also when a race is taken down); `first_listeners` with `world.output.first_listeners` after `load_race`; `is_speaking` for `World::speaking`; for a movie `play_movie`, `movie_pass` per picture, `stop_movie`. The `dt` of `mix` must be real time |
| sim | input | once per pass `tyres::surface_rumble(world)`, then `world.output.rumble` into `Input::feedback` and each of `world.output.wheel_forces` into `Input::wheel_force` (the caller empties both); `Input::outputs` drives the motors; `Input::race_destroyed` when a race is taken down |
| sim | render | `draw::race_draw(world)` after each tick: a plain copy. With FR3AddOns ticks draw nothing (`World::draws` false, `create::create_undrawn`): for each picture gameflow interpolates the matrices of cars and cameras (`fr3_sim::camera::between`), lets `camera::free::FreeCamera` replace player 1's (`addons-plugin.md` 3, 11), and `draw::picture(world, seen, dt)` does what the original changes while it draws (wheels, lamps, smoke, light, visible cars) and gives the `RaceDraw`. The emulator and the tests of the simulation use the exe's own loop (`create_race`), where the tick does it |
| sim | HUD | the HUD reads the world directly; the queue of banners and digits is `world.overlay`, its clock is `overlay::update` in the tick |
| gameflow | render | `OriginalRenderer::load_race(track, humans, cars)` with CAR_TYPE and livery of each grid index before the first picture of a race, `unload_race` after it (menu models are then loaded when a page shows them); `draw(.., Some(&race_draw), new_step, &list)` |
| files | render | `OriginalRenderer::movie(Some((size, rgba)))` for each new picture of a film that `Picture::Movie` shows, `movie(None)` at its end |
| sim | render | `RaceDraw::paused` switches the boost blur off; `CarDraw::name` is the driver's name over a network car (`multiplayer.md` 8.4): `multiplayer` puts it into `network_name` of the car; `None` for all others |
| ui | render | `api::ui2d::DrawList`: pictures, fills, text, lines, clips, `Model` views, and `Scene(n)` where race view n belongs. Coordinates before the wide-screen rule; the renderer applies it by `Layer` |
| ui | audio | sound events appended in order |
| ui | gameflow | `Outcome::Done(values)`, `Back` or `Quit`. Screens never choose the next screen; gameflow routes (`race-flow.md` 3, 4), first gives the values of settings pages to `screens::front::store::store`, and opens the next page one pass later (`ui-front.md` 12) |
| career | ui, gameflow | `Career` (profiles, content, unlocks, records, cups). The game random generator lives in `Career::rng` in the menus and in `World::rng.game` during a race: gameflow moves it there and back |
| gameflow | career | after a race the calls in the table of `fr3-career/src/lib.rs`; a `rewards::Chain` gets one `step` per main-loop pass until it says `Status` or `End` |
| career | sim | `race_setup::Race` (entrants, grid, tuning, targets) -> gameflow builds `create::Setup` with the records of `fr3_sim::data` |
| files | movies, music | `fr3_video::{Movie, Player, Sound}` from the bytes of a file: pictures and samples (16-bit steps as f32) with times. `Player` gives the picture that the original shows at a time (one early). It has no clock, volume or resampling |
| files | everyone | a function from upper-case path with `/` to unpacked bytes; no crate but `fr3-play` does IO |

Texts travel as ids (`overlay::Word::Id`) or are resolved in `fr3-ui`; the simulation does not know the language.
`todo!("task: 0xADDR")` marks each function that a task still has to write, with a signature the callers may already use. No `todo!` may be left in a task's files when it is finished.

## 5. Tasks and their files

S = `rust/crates/fr3-sim/src`. "World file" = the state structs the task keeps (section 6). Tests and test data named after the task (`tests/<task>*.rs`, `tests/data/<task>*`) belong to it, in every crate.

| task | owns | world file | specs |
|---|---|---|---|
| formats-content | `fr3-vfs`, `fr3-formats` | - | content-inventory, save-profile 4 (time tables), render-cars 4, 12 (file side), effects 2, camera 7.1 |
| sim-core | S/`tick.rs core/ create.rs data.rs replay.rs draw.rs sound.rs lib.rs` | `mod.rs ids.rs body.rs` (not Wheel), `car.rs` (not Driver), `records.rs` | physics-core, numeric-oracle, race-flow 5, 6, 9 |
| sim-tyres | S/`tyres/` | Wheel in `body.rs` | car-tyres-suspension |
| sim-drivetrain | S/`drivetrain/` | `model.rs` | car-drivetrain |
| sim-collision | S/`collision/`, S/`track/ground.rs` | `props.rs` | collision |
| sim-track | S/`track/` (not `ground.rs`), `data::track_line` | `track.rs`, `camera::ghost` | track-progress |
| sim-ai | S/`ai/` | Driver in `car.rs` | ai-driver |
| sim-modes | S/`modes/{mod,racing,elimination,duel,time_attack}.rs`, S/`session.rs`, S/`faders.rs` | `race.rs`, their blocks in `modes.rs` | modes-standard, race-flow 6, 8, 12 |
| sim-modes-special | S/`modes/{overtake,drafting,raceline,relay,skills,seconds_out,tokens}.rs` | their blocks in `modes.rs`, Bonus in `props.rs` | modes-special |
| sim-camera | S/`camera/` | `camera.rs` | camera |
| sim-effects | S/`effects/` | `effects.rs` | effects |
| career-profile | `fr3-career/src/{profile,save,records,content,text,dat,race_setup}.rs` | - | save-profile, content-inventory, addons-plugin 4 to 7, modes-standard 2, 3, 10 (targets), modes-special 1.2 |
| career-progression | `fr3-career/src/` (the rest: `cup challenge rewards rating unlock cheat details lib`) | - | progression |
| ui-engine | `fr3-ui/src/{lib,module}.rs`, `engine/`, `screens/mod.rs` | - | ui-engine, ui-front 8, 9 |
| ui-front | `fr3-ui/src/screens/front*` | - | ui-front 1 to 7 |
| ui-race-setup | `fr3-ui/src/screens/setup*` | - | ui-race-setup |
| ui-career | `fr3-ui/src/screens/career*` | - | ui-career |
| hud | `fr3-ui/src/hud/`, S/`overlay.rs` | `overlay.rs` | hud |
| render-world | `fr3-render/src/pipeline/{mod,gpu}.rs`, `pipeline/world/`, `fr3-render/src/lib.rs` | - | render-world |
| render-cars | `fr3-render/src/pipeline/cars/` | - | render-cars |
| render-effects-2d | `fr3-render/src/pipeline/{effects,ui2d}/` | - | effects (drawing), hud 1, ui-engine 6, 9, 10, addons-plugin 2 |
| audio-effects | `fr3-audio/src/original/` (not music, speech), `fr3-audio/src/lib.rs`, `fr3-audio-worklet` | - | audio-effects |
| audio-music | `fr3-audio/src/original/{music,speech,stream}.rs` | - | music-speech-movies 1 to 3, audio-effects 10 |
| input | `fr3-input`, S/`controls.rs` | - | input-controls, addons-plugin 9 |
| video | `fr3-video` | - | music-speech-movies 4 |
| multiplayer | S/`multiplayer/`, `fr3-net`, `fr3-ui/src/screens/network*`, `fr3-ui/src/network.rs`, `fr3-play/src/gameflow/network.rs`, two-player parts in other areas by request | - | multiplayer |
| gameflow | `fr3-play` | - | race-flow, addons-plugin 3, 11, music-speech-movies 4.3 |
| foundation (later: whoever a task names here) | `fr3-base`, `fr3-api`, `PORT.md`, all `Cargo.toml` of new crates | - | - |

A task may split its files into more files and folders below them. A single file `x.rs` may become `x/mod.rs`. It adds `mod` lines for them only in its own files.
Each spec belongs to the task that lists it first: that task corrects it. Others who find an error correct the wrong sentence in place, with the evidence, and nothing else.

## 6. Shared types

Shared are: `fr3-base`, `fr3-api`, S/`world/`, the public signatures in the skeletons, `Career`.

1. **Adding** is allowed to everyone, at once: a field that a spec or the machine code names (with its offset and a doc line), an enum variant, a new function, a new struct. Make the edit small, check
   `cargo check --workspace` and `cargo test --release -p fr3-sim --test world_image`, commit it alone with `checkpoint.sh`, then go on. After a new field delete `SNAPSHOT/world_ranges.txt`: `world_dump.py` asks the loader which memory it needs.
   An image holds the full extent of every struct and the program's variables around them, so a new field inside a struct works with the old images. A field behind a **new pointer** does not:
   then make the images again (the ten mode images need a live game, `navigate.py`: JAPBF COBRA, OVAL1F FORD_GT, FLORB COBRA, ALASBF F150, EASY, throttle held), or load it as an `Option` that is `None` when the memory is missing.
2. **Changing** (type, name, meaning, removal, a signature that others call) is the keeper's: the owner in section 5. If you are not the keeper, write `docs/original/requests/<keeper>--<you>-<topic>.md`: what, why (address or spec), the exact new form, and what you do
   until then. Keepers look into that folder when they start, before every commit and at the end; they make the change, fix the callers or tell them the same way, and delete the file.
3. If the keeper's task has already ended (its commits say so) or does not react and you cannot work around it, make the change yourself: all callers, whole workspace compiles, tests pass, one commit that names the request.
4. Never copy a shared type to avoid a change, never keep a second state for something that is in the world.
5. State that the original does not have (a handle, a cache) goes behind the `;` in an `original!` struct: it is not loaded and not compared.

## 7. Rules for ported code

- **Order and state.** Keep the original's update order, state fields and constants. Name things for what they are and put the original address in the doc comment (`/// 0x50c910: ...`).
- **Random numbers.** Which generator is drawn from, how often and in which order is behaviour: the game generator (0x592620) also chooses opponents and TV cameras.
- **Quirks are features.** Reproduce the original's bugs as they show to the player. Only a crash or memory corruption of the original is not reproduced; list each in `deviations.md` with what the port does instead.
- **Plugin on.** FR3AddOns.asi with the shipped ini is part of the original. It patches 248 places of the code: compare with a snapshot before trusting a listing.
- **Targets.** Library crates also build for `wasm32-unknown-unknown`, have no native-only dependency and no `unsafe`.
- **Tests** compare with data taken from the original, never with `engine/`. A crate's suite stays under a minute in release.
- **Style.** `cargo fmt`, `cargo clippy --all-targets -- -D warnings` clean. Build with `CARGO_BUILD_JOBS=2`, `CARGO_TARGET_DIR=rust/target`, `-p` your crate.
- **Commits** only with `artifacts/reference/checkpoint.sh "message" path...`, only your own paths. If another task's half-finished file breaks the build, wait and retry.
