# Tests of the earlier Rust code that were removed, and what replaces them

The earlier Rust crates were a port of the TypeScript engine in `engine/`, and their tests demanded the same bits as that engine, which is itself a guess
at the original. Code and tests went together. The new tests compare with data from the original (`fr3.exe` with `FR3AddOns.asi`).
"Nothing" means that the tested thing no longer exists. Paths are below `rust/crates/`.

## fr3-physics (the whole crate; replaced by `fr3-sim`)

| removed | tested | replaced by (`fr3-sim/tests/`) |
|---|---|---|
| `tests/oracle.rs`, `tests/setup_oracle.rs` | functions of the vehicle, setup of all cars | `sim-core_data.rs`, `sim-core_vectors.rs`, `sim-core_bodies.rs`, `sim-tyres.rs`, `sim-drivetrain.rs`; `fr3-formats/tests/data_tables.rs` |
| `tests/drive_oracle.rs` | driving | `sim-core_substeps.rs`, `sim-core_race.rs`, `sim-tyres_race.rs`, `sim-tyres_runs.rs`, `sim-drivetrain_race.rs`, `sim-tick.rs` |
| `tests/track_oracle.rs` | ground, walls, progress | `sim-track*.rs`, `sim-collision_ground.rs`, `sim-collision_tracks.rs` |
| `tests/race_oracle.rs` | rules of 6 modes | `sim-modes*.rs`, `sim-modes-special*.rs` (all 11 modes) |
| `tests/ai_oracle.rs` | AI, contacts, whole races | `sim-ai.rs`, `sim-ai_races.rs`, `sim-collision*.rs` |
| `tests/common/`, `examples/` (`*_parity.rs` in WebAssembly, `drive`, `race`, `ai_race`, `car_setup`, `track_lap`) | help for these | `fr3-sim/tests/race/`, `tests/track/`. The number model is tested in `fr3-base/tests`. In WebAssembly `fr3-play/web/compare.mjs` plays scripts of the original: way, grid, generator and save file; the ticks of a race are only compared natively |
| unit tests in `src/` | JavaScript's arithmetic, sweeps | nothing |

## fr3-play

| removed | tested | replaced by |
|---|---|---|
| `tests/cup_menu.rs`, `tests/cup_oracle.rs` | cup pages and rules | `fr3-career/tests/career-progression.rs`, `fr3-play/tests/gameflow.rs` (`cup`), `fr3-render/tests/ui-career_pictures.rs` |
| `tests/drafting_menu.rs`, `tests/menu_pointer.rs` | menu pages | `fr3-render/tests/ui-race-setup_pictures.rs`, `fr3-ui/tests/ui-engine_scripts.rs`. The turntable that the mouse turned was not in the original |
| `tests/field_oracle.rs` | opponents | `fr3-career/tests/setup.rs`, the grids in `fr3-play/tests/gameflow.rs` |
| `tests/race.rs` | a race without graphics card | `fr3-play/tests/gameflow.rs` |
| `tests/sound_packs.rs` | sound banks cut down for packs | unit tests of `fr3-play/src/files/packs.rs`; packs now hold the files unchanged |
| `tests/warm_up.rs` | warming up the old renderer | nothing |
| `web/play.mjs`, `cup.mjs`, `cup-save.mjs`, `audio-jank.mjs`, `audio-tap.mjs` | the browser build | `web/smoke.mjs` (one way through menus, race, pause, reload with the saved driver, and the sound while the page is blocked) and `web/compare.mjs` (scripts of the original: drivers, pause menu, split screen, options, a cup with its films). **The modes other than RACING are not played in a browser by a script** |
| `web/bench.mjs`, `load-profile.mjs`, `menu-profile.mjs`; `tests/js/rust-bench.test.mjs` (in the root of the repository) | speed; options and sums of that bench | nothing; no bench of the new browser build exists yet |

## fr3-render

| removed | tested | replaced by |
|---|---|---|
| `tests/compile.rs`, `examples/render_scene.rs` | the old renderer's batches | `original_draws.rs`, `original_world.rs`, `original_pictures.rs`, `render-cars_draws.rs`, `render-cars_pictures.rs` |

## fr3-audio

| removed | tested | replaced by |
|---|---|---|
| `tests/game_data.rs` | choice of the samples | `audio-effects_race.rs`, `audio-effects_passes.rs` |
| `tests/render_no_alloc.rs` | no memory is allocated while mixing | nothing: **the new mixer has no such test** |
| `compare/`, `examples/render_wav.rs`, `examples/resample_jobs.rs`, unit tests of the old engine | the WebAudio graph of the TypeScript engine | `audio-effects_*.rs`, `audio-music.rs`, `fr3-audio-worklet/web/device-check.mjs` (run by hand) |

## fr3-formats

| removed | tested | replaced by |
|---|---|---|
| `src/databases/tests.rs`, and the tests `reads_every_text_database_*`, `reads_every_track_and_camera_database_*`, `reads_every_race_and_career_database_*`, `reads_every_sound_and_track_extras_database_*` of `tests/corpus.rs` | text files | `tests/data_tables.rs`, `tests/changed_files.rs` (tables of the original's loaders, bit by bit) |
| `src/tlate/tests.rs`, `src/text/tests.rs`, `src/ui_script/tests.rs`, and the tests `shapes_text_*`, `parses_every_ui_script_*` and the translation tables of `tests/corpus.rs` | texts, lines of text, .UI files | `fr3-ui/tests/ui-engine_scripts.rs`, `fr3-render/tests/render-effects-2d_*.rs` |

Kept although they compare with the TypeScript engine: `fr3-vfs/tests/corpus.rs` and the rest of `fr3-formats/tests/corpus.rs` (DXT, XBX, scenes, PCG, SPC, fonts).
They are a second, independent reader of formats that are data, not behaviour; what the port makes of these files is compared with the original in the
tests of the renderer and the sound.
