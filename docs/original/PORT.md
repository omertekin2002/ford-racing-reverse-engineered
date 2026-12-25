# Port plan: how the Rust rebuild is put together

The rebuild is a **port of `fr3.exe` + `FR3AddOns.asi`**, function by function, from the specs in this folder and the machine
code itself. The earlier Rust code (a port of the TypeScript guess) is replaced, not patched. `BRIEF.md` has the authority order and
the tools; `gaps/<area>.json` lists what was wrong; specs win over gap texts, machine code wins over specs.

## Crates

| crate | holds | depends on |
|---|---|---|
| `fr3-vfs`, `fr3-formats` | files and file formats (kept, corrected) | - |
| `fr3-sim` (new) | everything that runs in `game_tick`: number model, RNG, world state, bodies, cars, tyres, drivetrain, collision, track line, AI, modes, race events, timers, cameras, effect particles. No IO, no clock, no graphics | formats |
| `fr3-career` (new) | content lists (cars, tracks, names, limits), profiles, records, unlocks, cups, challenges, rewards, rating, statistics, the AUTOSAVE format, opponent choice | formats |
| `fr3-ui` (new) | the .UI engine, text, every menu screen, the HUD. Input: ui events + read-only state. Output: a list of 2D primitives, 3D turntable requests, sound ids and commands | formats, sim, career |
| `fr3-input` (new) | bindings, keyboard/pad/wheel events, shaping, repeat, rumble | - |
| `fr3-video` (new) | ASF/WMV3/WMA decoding for the intro movies | - |
| `fr3-render` | the Direct3D 9 pipeline of the original on wgpu | formats |
| `fr3-audio` | software mixer, car/world/menu sounds, music, announcer | formats |
| `fr3-play` | gameflow object, main loop and pacing, window, glue, `capture` | all |

`fr3-physics` stays only until `fr3-play` no longer uses it, then goes.

## Rules for ported code

- **Numbers.** The original runs x87 at 53-bit precision rounding toward zero; each f32 store truncates. The simulation
  uses the `fr3-sim` number type that reproduces this, in the original's order of operations. Target: bit-identical. A tolerance in a
  test needs a stated reason.
- **Order and state.** Keep the original's update order and state fields. Name things for what they are and put the original address in
  the doc comment (`/// 0x50c910`), with constants as the exe has them.
- **Quirks are features.** Reproduce the original's bugs as they show to the player. Only a crash or memory corruption of the original
  is not reproduced; list each in `docs/original/deviations.md` with what the port does instead.
- **Plugin on.** FR3AddOns.asi with the shipped ini is part of the original.
- **Targets.** Everything also builds for `wasm32-unknown-unknown`; library crates have no native-only dependency.
- **Tests** compare with data taken from the original (vectors in this folder or `scripts/reference/probes`), never with `engine/`.
