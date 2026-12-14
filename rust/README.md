# Rust rewrite (`rust/`)

This Cargo workspace is the start of a complete Rust rewrite of the Ford Racing 3 Shuffle engine. It sits next to
the TypeScript + WebGL2 engine in `engine/` and is ported from it bottom-up, one crate at a time:

1. `fr3-vfs`: game file lookup and FR3 resource unpacking (done)
2. `fr3-formats`: file format parsers (done: `textures.DXT` archives, XBX meshes, the `bininfo.BIN`/`3dobjdb.BIN`
   scene files, `graphics.pcg` UI textures, the SPC sound banks with their MPC/VPC cue indexes, the bitmap fonts with
   their text shaping, the TLATE translation tables, the `.UI` scripts and every text database, see below)
3. physics and simulation (started: `fr3-physics`, the vehicle model's pure functions, the car setup the
   `VehiclePhysics` constructor derives, its per-step driving simulation, the real tracks' collision worlds it
   drives on, the race rules, the car-to-car collisions and the AI driver, so a whole six-car AI race runs headless,
   see below)
4. rendering (started: `fr3-render`, the race scene drawn with wgpu on Vulkan, Metal, DX12, WebGPU or WebGL2, see
   below)
5. the app and its web build (started: `fr3-play`, a menu to pick the mode, track and car, then a race in any of
   the six modes against five AI rivals with sound, as a native window and as a browser page, see below)
6. audio (done: `fr3-audio`, the TypeScript engine's WebAudio mix on a software mixer, with the game's engine, wind,
   skid, impact and boost samples, played through cpal natively and from an audio worklet in the browser, see below)

Core crates do no I/O and must build for `wasm32-unknown-unknown`. Host filesystem access sits behind
features such as `fr3-vfs`'s default `std-fs`.

## Build and test

The toolchain is pinned in `rust-toolchain.toml`; rustup installs it on first use.

```sh
cd rust
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked
cargo check -p fr3-vfs --no-default-features --target wasm32-unknown-unknown --locked
cargo check -p fr3-formats --target wasm32-unknown-unknown --locked
cargo check -p fr3-render -p fr3-play --target wasm32-unknown-unknown --locked
cargo check -p fr3-physics --target wasm32-unknown-unknown --locked
cargo check -p fr3-audio --target wasm32-unknown-unknown --locked
```

`fr3-audio`'s default `output` feature links ALSA through cpal on Linux, so building it there needs `libasound2-dev`
(and `pkg-config`).

## `fr3-formats`

The `dxt` module ports `engine/src/formats/dxt.ts`. `parse_textures_dxt` reads a `textures.DXT` archive's three
palette groups and its texture records (references, and textures with their mip chains), borrowing from the input,
with the TypeScript parser's edge cases: records missing flag `0x10` that store uncompressed pixels (DTOWN3F/R
`SHADOW_HDR`), valid records past the declared count (CAPRI_78/85/87), and a stale name byte count. The decoders
turn DXT1, DXT3, 24-bit RGB and 32-bit RGB + inverted alpha mips into RGBA8, rounding as TypeScript does.
Malformed input is an `Err`, never a panic.

The `xbx` module ports the mesh half of `engine/src/formats/xbx.ts`. `parse_3dobjs_xbx` reads a `3dobjs.XBX`'s
88-byte slot headers, both groups of part descriptors (with as many extension words as the `f`/`g` flags call
for) and the triangle strips, checking every index against its part's vertex count and expanding the strips into
triangles as `expandTriangleStrip` does. `parse_3dobjsp_xbx` reads each part's vertex streams from the matching
`3dobjsp.XBX`: positions (with the slot's X/Z offsets added on slots with flag `0x80`, unless
`XbxVertexOptions::apply_slot_offsets` is off), the optional `g & 0x08` vertex extension, the packed attributes
with the normals and colours unpacked from them, `uv0` for textured parts and the `0x80`/`0x40` UV streams as
`uv1`/`uv2`. `parse_xbx` does both. Positions, normals and UVs match TypeScript's `Float32Array`s bit for bit,
down to V8's `Math.hypot` and JavaScript's `offsetX || offsetZ` test. Malformed input, including trailing bytes in
either file, is an `Err`, never a panic.

The `scene` module ports the scene half of `engine/src/formats/xbx.ts`. `parse_bininfo` reads `bininfo.BIN`'s
length header and its 11 string tables (`shapes`, `subObjects`, ... `textureNames`), following the absolute string
offsets strictly and decoding each string as fatal UTF-8 that keeps a leading byte order mark. UI track previews and
FR2 tracks omit the 11th table, which shows as the offsets ending at the end of the file or at the first string.
`parse_3dobjdb` reads `3dobjdb.BIN` versions 17 and 18 (17- and 18-word headers), checking the root count against
`bininfo.BIN`'s shapes when given one, and places each root at `roots[shape_id]` whatever the file order, rejecting
bad sentinels, out-of-range shape ids and duplicates. Each root's fields are read with TypeScript's count masks and
`mode` bits (1 indirect children, 2 cameras, 4 mode boundaries, 8 mode pairs), with recursive inline children and
108-byte cameras, then the animation groups (packed two-byte band counts), the planar boundary groups and the named
records, with every total checked. Names, raw records and word and float arrays borrow from the input. Malformed
input, including trailing bytes, is an `Err`, never a panic; no count read from a file allocates more than the input
could hold, and children or cameras nested more than `MAX_NESTING` (256) deep are an `Err` where TypeScript would run
out of stack (the game nests them at most 6 deep).

The `pcg` module ports `engine/src/formats/pcg.ts`, the UI texture collections behind menus, loading screens, HUD
sprites and backgrounds. `parse_pcg` reads the 16-byte header and directory (a relative offset and a 12-byte name,
decoded as windows-1252 as `TextDecoder("ascii")` does), rounds the directory end up to the 128-byte payload base, and
gives each entry the span up to the next distinct offset (entries with the same offset share one) with its 0x80-byte
header fields, its `dxt3` or `raw-bgr-inva` encoding, its borrowed payload (checked against the size its dimensions
call for) and the count of extra bytes after it. It rejects paletted entries, unknown encodings, size mismatches and
out-of-bounds or truncated entries with TypeScript's messages, including the payload base TypeScript's 32-bit `&`
wraps for huge counts. `decode_pcg_entry_rgba` decodes DXT3 through `dxt::decode_dxt3` and raw entries as BGR plus
inverted alpha. `find_pcg_entry` matches names case-insensitively, then by their first 8 UTF-16 code units, and
`resolve_ui_texture_ref` maps UI paths such as `GRAPHICS\GAME\STARTUS.PSD` to `graphics/game/graphics.pcg`, entry
`startus`, registered as `graphics/game/startus.psd`.

The `spc` module ports `engine/src/formats/spc.ts`, the sound formats the audio engine reads. `parse_wave_sample`
walks a RIFF/WAVE file's chunks (padded to even sizes, unknown types skipped), reading the `fmt ` fields, the `data`
slice, `smpl` loops and DLS `wsmp` loops (with optional header and loop record bytes). `parse_spc` reads a bank's
count and 76-byte entries (a NUL-terminated printable-ASCII name, 36 metadata bytes, then the WAVE's offset, relative
to the end of the table, and length), parses each entry's WAVE, rejects overlapping WAVE slices and counts the
leftover bytes between and after them. `parse_mpc` reads the `*.mpc` music and `*.vpc` speech cue indexes: 64-byte
records of a NUL-terminated stem and metadata, or the 128-byte cue/file stem pairs of `SND/SPEECH/<LANG>/*.vpc`, with
`ParseMpcOptions` to accept fewer entries than declared or a partial last record, as the demo's files need. Names,
stems, metadata and WAVE slices borrow from the input, offsets are summed in `u64`s so no bounds check wraps, and the
errors carry TypeScript's messages (a bank's WAVE error names the entry and keeps the WAVE's own error as its source).

The `fonts` module ports the parsing and atlas half of `engine/src/formats/fonts.ts`, the bitmap fonts every menu and
HUD draws its text with. `parse_font_base` reads `fontbase.dat`'s 172-byte descriptors (a NUL-terminated name in the
first 128 bytes, decoded as windows-1252, then the raster mode, glyph count, cell size, requested size, italic flag,
kerning count, `f32` weight and the kerning and glyph offsets), rejecting a file that is empty or not a multiple of 172
bytes. `parse_fonts` reads each font's glyphs from `fontdata.dat` (a 24-byte header of code point, size and the three
signed bearings, then `width * height` coverage bytes, none for U+0020, with the advance summed without overflow) and
its 8-byte kerning pairs, with TypeScript's three truncation errors. The glyph and kerning maps keep JavaScript `Map`
semantics (a repeated code point keeps its first position and its last glyph), and the kerning key is TypeScript's
signed 32-bit `(left << 16) | right`. `build_font_atlas` lays the glyphs out in a grid of `ceil(sqrt(n))` columns of
cells padded to powers of two, draws each as white with its coverage as alpha, clipped to its cell, computes the UVs in
`f64`s exactly as TypeScript does, and picks U+25A1 as the fallback glyph, else the first code point. An atlas more
than 2^30 pixels on a side, where TypeScript's `nextPowerOfTwo` never returns, or too big to allocate is an `Err`.
Coverage borrows from the input and offsets are summed in `u64`s.

The `text` module ports the other half of `fonts.ts`, the text shaping every UI label passes through. Like TypeScript,
which walks strings with `charCodeAt`, it works on UTF-16 code units (`&[u16]`, with `_str` wrappers): a character
outside the BMP is two surrogates shaped one at a time. `transliterate_for_font` keeps the units a font has (and `~`,
`|`, LF and CR) and replaces each other one with its `FALLBACK_TRANSLITERATION` entry (punctuation, Ł, Æ, ß, Russian
to ASCII, Ъ/ъ to nothing) or its NFD with U+0300–U+036F removed, in whichever case the font has; `lookup_glyph` maps
`~` to the space glyph, then tries the unit, the first unit of its replacement and U+25A1. `measure_text_line` sums
advances and signed-key kerning in `f64`s, and `layout_text` breaks at `|`, wraps greedily at spaces (never at `~`)
within `box_width / scale`, and places the lines with the 9-case justify dispatch (truncated, clamped to 0..8, NaN
aligning right and bottom), every position computed in TypeScript's order of operations so it matches bit for bit.
JavaScript's Unicode data (`normalize("NFD")`, `toUpperCase` and `toLowerCase` of single units, the rest of their full
mappings and the Cased and Case_Ignorable ranges for Final_Sigma) is in `text/tables.rs`,
generated from Node's ICU by `engine/scripts/gen-rust-text-tables.ts`, so it does not depend on the Unicode version of
Rust's standard library; Hangul syllables decompose arithmetically. CI reruns the generator with `--check` and fails
when the committed tables no longer match Node's.

The `tlate` module ports `engine/src/formats/tlate.ts`, the `LANGUAGE/TLATE_*.DAT` tables every label is looked up
in. `parse_translation_table` requires the `FF FE` byte order mark, decodes the rest as UTF-16LE exactly as
`TextDecoder` does (a second byte order mark dropped, unpaired surrogates and an odd final byte replaced with U+FFFD),
splits lines on CRLF or LF, drops one trailing empty line, trims leading spaces, counts blank and `//` comment lines
and splits each other line into a key (up to the first space) and value. Entries and the lowercased key index keep
JavaScript `Map` order: a repeated key keeps its first position and takes its last value. `lookup_translation`
matches a key exactly, then by its lowercase, and finds nothing for an empty key or `"0"`.

The borrowed little-endian arrays (`U16s`, `U32s`, `F32s`, `WordPairs`) live in the `le` module, and `JsMap`, the
insertion-ordered map with JavaScript `Map` semantics, in the `js_map` module.

The `ui_script` module ports `engine/src/formats/uiScript.ts`, the `.UI` scripts every menu, HUD and loading screen
is described by. `tokenize_ui` splits a script on whitespace and commas, drops `//` comments outside quotes and reads
quoted tokens (an unterminated one runs to the end), on the text `decode_ui_source` decodes as `TextDecoder` does.
`parse_ui_script` handles every tag TypeScript does, with the same defaults, no-op tags, diagnostics (in the same order
and words), `balanced_blocks` and doubled-colon recovery. Its `UiScriptLoaderOptions` take the `:READ_SCRIPT_FILE`
resolver as a callback (nothing touches the filesystem), the `index_ui_templates` map `:INHERIT` looks in before the
script's own nodes, and `max_depth` (20); a block opened too deep and a cyclic or too deep include are `Err`s with
TypeScript's messages. TypeScript's nodes are shared objects, so `:INHERIT` of a node of the same script copies it as it
is at that moment; the parser keeps its nodes in an arena to do the same and returns an owned tree, which
`collect_ui_nodes` walks depth-first. Numbers are what JavaScript computes: `Number.parseInt` and `Number.parseFloat`
of the matched prefix, correctly rounded at any length with `-0` kept, `& 0xff` with `ToInt32` semantics, `Math.round`
ties toward +∞ for the 1/4096 snapping and `Math.trunc` for `:WORD_WRAP`. Tags, types and `TEXT_JUSTIFY_CENTRE` are
matched with JavaScript's `toUpperCase` and ids, paths and `none` with its `toLowerCase`, which `text::to_upper_case`
and `text::to_lower_case` reproduce from Node's tables (multi-unit and astral mappings and the Final_Sigma context
included), so `:ſize` is `:SIZE` and `ΑΣ` matches `ας` as in TypeScript.

The `databases` module ports all of `engine/src/formats/databases.ts`, the
`DATA/ASCII/**/*.DAT` text databases. `read_database_text` reads the grammar they share: lines split on `\r?\n` and
trimmed, blank and `//` lines skipped, `:TAG`, `TAG:` and `BEGIN:EFFECT`/`END:EFFECT` lines starting directives with
their inline tokens (quoted values kept whole, `//` ending a line), other lines becoming rows of the last directive, and
the raw `TRACK_TOOL_SCENE_NAME`/`TRACK_TOOL_CREATION_DATE` descriptions. It follows JavaScript's string rules: `trim`
and `\s` are JavaScript's whitespace (U+FEFF and U+00A0 in, U+0085 out), while tags, identifiers and numbers are
ASCII-only, as TypeScript's regular expressions have no `u` flag. The `grammar` submodule has the readers the parsers
are built from (the `Directives` cursor, `real` and `integer` with `Number()`'s rounding and the safe-integer check,
`suffixed_real` for C-style `1.0f` values, `fields` with its duplicate and missing-field errors, `records` with
lowercased keys in `Map` order and `parent`), public for supplemental readers. The ten vehicle parsers (`parse_engine_database` ... `parse_overlay_database`) read
`CARDATA.DAT`, `BODYDATA.DAT`, `ENGDATA.DAT`, `GEARDATA.DAT`, `TYREDATA.DAT`, `BRAKDATA.DAT`, `CARSETUP.DAT`,
`CTRLDATA.DAT`, `MATDATA.DAT` and `OVERDATA.DAT` into typed records with TypeScript's inheritance rules, including the
colon-less engine tags, the 18-slot torque table with `peak_power_rpm` and `inverse_turbo_mass` (every `Math.fround`
kept), the tyre tables that fall back to the parent's and the setup file's two fix-ups. Numbers are `f64`s, integers
included, so `-0` survives as it does in TypeScript. `load_vehicle_databases` takes a closure that reads each
`DATA/ASCII/CARS/<file>` (nothing touches the filesystem; `decode_database_text` decodes bytes as `TextDecoder` does)
and wraps errors as `Failed to load <path>` with the cause as their source, and `resolve_car_config` looks a car up by
JavaScript's `toLowerCase`, resolves its records and walks the body's parents for masses and collision spheres. The
track parsers read the racing lines (`parse_racing_line`: every `DATA/ASCII/TRACKS/*.DAT` and `AI_DFLT.DAT`, with the
12-value points, the optional pit lane and garage line and the `TRACK_TOOL_*` metadata, which must hold
`FLYING_LAP_START_INTERPOLANT`), `TRACKS.DAT` (`parse_track_database`, records named by quoted labels and keyed by their
`toLowerCase`, with the `EASY`, `MEDIUM` and `HARD` difficulty rows in that order), the `GATE/MAIN/*.DAT` gates
(`parse_track_gates`, `GATE_MAIN` only, ending at `:END` or `:END_SUB_SCRIPT`), the `3DDATA/TRACKS/CONFIGS/*.cfg`
configs (`parse_track_config`, where only `SNOW_DENSITY` may repeat) and `SURFACE.DAT` (`parse_surface_database`). The
camera parsers read `CAMERAS.DAT` (`parse_camera_database`, with each mounting's `MountingSpecific` parameters or
subject binding, shake and subject scales), the `CA_VPORT.DAT` viewports (`parse_camera_viewports`) and the
`CA_ALL.DAT`/`CA_DEBUG.DAT` overrides (`parse_camera_override`, whose field of view may end in a C-style `f`). The race
and career parsers read `GAMEDATA.DAT` (`parse_game_data`: the two-player catch-up values, then the AI settings for
`EASY`, `MEDIUM` and `HARD` in that order), the `DIFFMULT/` tables (`parse_difficulty_multipliers`, three untagged rows
with the `DifficultyMultiplierKind`'s column count), `GAMEPLAY/RULES.DAT` (`parse_rules_database`), the `GAMEPLAY/*.DAT`
races (`parse_race_definition`, with optional `NUMBER_OF_LAPS`, `PLAYER_INDEX` and `TEAM`, and `parse_quick_race`, which
requires the lap count), `WORLD.DAT` (`parse_world_ratings`, in `Map` order), `COMP.DAT` (`parse_competitions`, each
cup's cars and rounds), the `REWARD/` objectives (`parse_reward_objectives`, with integer-or-identifier values and
TypeScript's fix-up for the demo's one colon-less `TYPE CHALLENGE MACH1_SIXTY` row) and `UNLOCK/UNLOCK.DAT`
(`parse_collection_unlocks`). Malformed input is an `Err` carrying TypeScript's exact message (`Line N: ...`,
`Missing :TAG`, ...), never a panic. The sound parsers read `ENGSND.DAT` (`parse_engine_sound_database`: each
profile's bank and pitch, its `SOUND_INFO` samples with optional edit points and its `CROSSFADE_INFO` values),
`VOLUMES.DAT` (`parse_volume_database`, each mode's levels in `Map` order), `SOUND/SND_TRKS.DAT` (`parse_sound_tracks`,
a counted list), each track's `STATIC.DAT` (`parse_static_sounds`, 11 or 12 values, the twelfth as `extra`),
`ANIMATED.DAT` or `ANIM.DAT` (`parse_animated_sounds`) and `REVERB.DAT` (`parse_reverb_sounds`), and `SPEECH.DAT`
(`parse_speech_database`). The track extras read `TRK_PART.TPE` (`parse_track_particles`, `BEGIN:EFFECT` blocks), the
`BONUS/` files (`parse_track_bonuses`, ending at `:END_SUB_SCRIPT` with no `:END`), the `CONES/` files
(`parse_track_cones`, `TrackCone::Cone` and `TrackCone::Trigger` with `f`-suffixed positions), `TIME/TIME.DAT` and the
`TUNING/` tables (`parse_track_group_values`, three `f`-suffixed values per car group, `:END` optional;
`load_drafting_tables` reads `DRTIME.DAT` and `DRMOD.DAT` with `identical_duplicate_tracks`, which skips a repeated
track only when its rows match, and loads a missing file as an empty table) and the
`VIBRATE/` patterns (`parse_vibration_patterns`, where the next `BEGIN_VIBRATION` closes an unclosed one, as in the
demo's PS2 `SKID`). With these, every parser `databases.ts` exports has a Rust port.

## `fr3-physics`

`fr3-physics` ports `engine/src/physics/` bottom-up, starting with the vehicle model's pure, stateless functions in
`vehiclePhysics.ts`, which take `fr3-formats` records and scalars: `compute_mass_properties` (the setup's ballast
replacing or joining the `BALLAST` point masses, the 1,000 kg box fallback, the centre of mass and the origin inertia
tensor), `engine_torque_at_rpm` (and `torque_at_rpm`, which takes the samples as a slice, as TypeScript reads
`torque.length` and `torque[i] ?? 0`), `steering_target`, `combined_slip`, `tyre_capacity` and
`wheel_rolling_resistance`, with the uniform-table `lookup_pairs` and the `GRAVITY`, `TYRE_GRIP_SCALE`,
`DEFAULT_OFFROAD_GRIP_RATIO` and `MAX_PHYSICS_STEP` constants. The `js` module has the JavaScript number semantics they
rely on: `Math.min`/`Math.max` (NaN and signed zeros), `clamp` and `lerp` as in `engine/src/math/mat4.ts`, `Math.sign`
(-0 stays -0, unlike `f64::signum`), array reads at a number index (`undefined` behaving as NaN in arithmetic) and
`**`. Every function returns the same `f64` as TypeScript, bit for bit, except where TypeScript throws (a table lookup
at a NaN position, from a NaN speed, steering input or load): there it returns NaN.

The `jsmath` module computes the `Math` functions the physics calls exactly as Node 24 (V8 13.6) does on x86-64 Linux,
in portable Rust, so native and WebAssembly builds give the same bits. V8's `**` takes `x * x` for an exponent of 2 and
`sqrt` for 0.5, and otherwise calls the C library's `pow`; on Linux with an FMA-capable CPU that is glibc's FMA build of
Arm's optimized-routines `pow`, whose GCC-contracted multiply-adds `jsmath::c_pow` reproduces one `mul_add` per
`vfmadd` of its machine code (`f64::mul_add` rounds once on every target, in software where the CPU has no FMA, as on
wasm32). `Math.sin` and `Math.cos` are V8's fdlibm ports (Node 24 does not use the glibc copy V8 bundles), `Math.tan`
and `Math.atan2` the `libm` crate's (which agree with V8's), and `Math.hypot` V8's scaled Kahan sum. Against Node 24,
over 400,000 physics-range samples per function, these differ on no sample, where glibc's own `sin`, `cos`, `tan` and
`atan2` (which `f64` calls natively) differ on 3.6% to 18%, the `libm` crate's `sin` and `cos` on about 1% and its
`pow` on 10%. Other C libraries, CPUs without FMA and other JavaScript engines may round `**` differently, so the
TypeScript engine is only reproducible to the bit on the platform it was measured on; the Rust build is the same
everywhere.

The `setup` module ports the rest of `VehiclePhysics`'s constructor, up to placing the car on the track:
`VehicleSetup::new` takes a `ResolvedCarConfig` and the `VehicleOptions` (automatic gearbox, boost and power
multipliers, traction and stability aids) and derives the inertia matrix and its inverse (as `Float32Array`s, through a
port of `mat4.ts`'s `invert`, with the degenerate-tensor fallback), the gear map (with JavaScript `Map` semantics), gear
count and final drive, the rpm limits, flywheel and shift delay, the drive weights and driven axles, the collision
spheres, the four wheel setups (mounts, suspension lengths, spring, damper, tyre mass and peak longitudinal slip), the
ten ground probes, the driven wheel radius, every gear's automatic upshift rpm and the drag coefficient calibrated to
the authored top speed. Its `ratio`, `raw_ratio`, `steady_torque`, `steady_transfer`, `steady_wheel_force`,
`rolling_resistance` and `road_resistance` are the steady-state helpers the calibration runs on. The setup owns copies of
the few records it reads at run time, so a simulation can own it. Every value has the same bits as TypeScript's, except
where TypeScript's constructor throws (fuzzed records only): a NaN tyre load in the drag calibration falls back to the
`MODEL_CD_FACTOR` drag, and a singular raised tensor leaves `inverse_inertia` as `None`.

`cargo run --release -p fr3-physics --example car_setup -- ../game [car-id ...]` prints the setup of every car (or
the named ones, with their gears and upshift points), with the speed at which the best gear's force meets the road
resistance next to the authored top speed.

The `sim` module is the per-step simulation: `Vehicle::new` builds a car's `VehicleSetup` and sets it down on a `Track`
(`setPose`), and `Vehicle::step(track, dt, input)` is `VehiclePhysics.step`: the input edges (reset, boost, manual
shifts), then equal substeps of at most 1/120 s, each running the controls (pedal ramps, the automatic box's reverse
and drive selection, speed-dependent steering rate and return, Ackermann and toe), the powertrain (auto-shift with its
dwell, hysteresis and drag check, the clutch, turbo and supercharger pressure, fuel flow, cut-off and roughness, engine
braking, clutch slip and the torque it passes on), the hill-start aid, one RK4 step of the rigid body (each stage
computing the wheel contacts and suspension loads with the anti-roll and anti-dive bars, each tyre's slip, combined
slip, relaxation, friction circle, camber thrust and brake limits, aerodynamic drag and downforce, and the stability
aid's yaw moment), barrier and ground-probe contacts with `collision.ts`'s impulses, rollover recovery, and the wheel
spin (unsprung wheel prediction, differential bias, traction aid, rolling resistance, pedal, handbrake and pad braking,
hill hold, anti-wheelspin and anti-skid). `place_rolling`, `reset_to_track`, `apply_impulse` and `replenish_boost`
are ported too; car-to-car collisions are not yet. The rotation matrix rounds through `f32` as TypeScript's
`Float32Array` does, and every expression keeps TypeScript's order of operations.

The `track` module has the `Track` trait (the ground below a point, the ground nearest a height, barrier contacts and
the reset point, as `TrackSpatial` answers them) and `PlaneTrack`, a flat or sloped plane of one surface with an
optional wall, for tests.

The `track_spatial` module ports `engine/src/physics/trackSpatial.ts`, a real track's collision world, and implements
`Track` with it. `TrackSpatial::new(model, scene, racing_line, options)` indexes the upward triangles of the track's
sector meshes (only the `g & 2` ground parts where a track tags them, with the slot offsets put back when the model was
parsed without them) in a grid whose cell is the authored sector spacing, snaps each racing-line point to the ground
under it, indexes the line's chords, and reads the scene's boundary segments as barriers: telegraph links and typed
records on object placement lists left out, duplicates (to the centimetre) dropped, and walls that cross the racing
line rejected. `query_ground_below` (a wheel's ray: the highest triangle at or below the mount), `query_ground` (the
closest triangle to a height, ties to the higher, else the racing line's corridor and its sloped normal),
`query_progress` (the closest chord, from an optional hint, the grid's nearby chords or every chord, refined on the
three adjacent Catmull-Rom cubics: the interpolant, distance along the track, lateral offset, half width, point,
forward, right and curvature radius) and `query_barrier_contacts` (each sphere against the nearby segments' faces and
end caps, or the corridor's edges on tracks with no scene barriers) return TypeScript's bits, in TypeScript's order: the
grid lists each value at its first occurrence, worked out from its cell range rather than per-query stamps, so the
queries take `&self` and the ground path allocates nothing. `start_progress` is where `new VehiclePhysics` puts a car
given no position, for `Vehicle::reset_to`, and `track_progress_delta` and `wrap_track_progress` are `aiDriver.ts`'s
lap-progress arithmetic. The `surfaceNameForPart` option is not ported (no caller passes it).

The `race` module ports `engine/src/game/raceManager.ts`'s `RaceManager`, the race rules, with the racing-line
sampling it reads (`sampleRacingLine` and `validateCircuit` from `aiDriver.ts`). `RaceManager::new(options)` rejects
the setups TypeScript rejects, with the same messages (lap counts, one player, unique ids, RULES.DAT limits, each mode's
field and laps, OVERTAKE's rules, checkpoints, intro and countdown lengths, too short a line), and builds the grid
(staggered slots on the racing line, or OVERTAKE's single file with the player at the back). `update(dt, observations)`
runs the phases (intro, the 3-2-1 countdown with "GO!", racing, finished, with a step split where the countdown ends),
credits laps through ordered checkpoints from each car's observed track progress, times laps and the finish to the
fraction of the step at which the line was crossed (and cuts the player's finishing step there), tracks wrong-way
driving, and plays all six modes: RACING, RACING_BOOST (charges refilled each lap, `try_boost`), ELIMINATION (the last
two cars cut on each lap but the last, places locked), RACELINE (the player's boost energy charged on the racing line,
the lap's share on it) and OVERTAKE (the clock stopped at the limit part way through a step, passes counted, passed
rivals recycled ahead of the field for the caller to place) and DRAFTING (the player at the back of the grid, a clock
extended at every catch but the last, the followed rival's slipstream bar drained from 5-20 m behind and refilled by
a contact reported through `report_contact`, caught rivals leaving like an ELIMINATION knock-out, WON or LOST).
`drafting_rules` reads the clock and the rivals' power from the DRTIME/DRMOD tables. `standings()`, `final_standings()`,
`eliminations()`, `overtake()`, `drafting()`, `raceline(id)`, `countdown_label()` and `finish_control()` (the player's controls easing into the AI's
after the finish) return TypeScript's bits. `QuickRaceSelector` and `overtakeRules` (the OT_TIME/OTLIMIT/OTSPC table
lookup, whose tables fr3-formats does not parse yet) are not ported; the caller passes an `OvertakeRules`.

The `collision` module ports `resolveCarCollision` from `engine/src/physics/collision.ts` (the wall contacts were
already on `Vehicle`): the deepest of every pair of the two cars' collision spheres, first one on a tie, with the normal
falling back to the relative velocity (or [1, 0, 0]) when two centres coincide, a saturating impulse
(`-40000 · expm1(-|raw| / 40000)`) of 0.3 of the closing speed at the contact point, and the penetration pushed out in
inverse proportion to the masses.

The `ai` module ports `engine/src/game/aiDriver.ts`'s `AiDriver` and `catchupPower`, and `measureAiCarLimits` from
`aiCarLimits.ts` (the braking and skidpad runs on a featureless 2 km-wide road, `limits_road()`). Each
`AiDriver::update(dt, frame)` plans corner speeds from the racing line's curvature and crests and braking points for the
corners ahead, picks a passing lane around the nearest car worth passing (with V8's sort order on ties), brakes for the
traffic in the lane it holds or crosses, eases its lane deviation at a capped sideways rate, steers by pure pursuit with
a derivative term, slide counter-steer, the edge guard and RACELINE's slip-rate damping, lifts as the tail steps out,
holds the uphill pedal, decides RACING_BOOST boosts, and runs the blocked and stall timers that back a stuck car out,
alternating the steering. `jsmath` gained `expm1` and `acos`, the `libm` crate's fdlibm ports, which match Node 24 on
1,000,000 samples each where `f64::exp_m1` and `f64::acos` differ on 0.16% and 2.2% of them.

The `race_step` module ports `engine/src/game/raceStep.ts`, the per-frame pieces `FordRacing3App.stepRace` runs for every
car: `ai_control_to_driving_input`, the flip and low-speed recovery timers (`update_ai_recovery`), `sample_racers` and
`ai_obstacles_for` (what the AI sees of the others), `drive_ai_racer`, `resolve_racer_collisions` (every pair once, in
order), `grid_hold_input`/`hold_on_grid`, `apply_overtake_recycle` and `overtake_top_speed`.

The `sweep` module ports `raceSweep.ts`'s `runSweepTrack`, the headless race the TypeScript race sweep and its tests run
through the same functions as the browser build: the lineup on `RaceManager`'s grid, held through the intro and
countdown, then every car driven by its own `AiDriver` (the first one standing in for the player), with collisions,
recovery, catch-up and OVERTAKE's recycles, measuring distance, spin-outs and the contact before each, wrong-way and
reversing time, flip resets and NaN. `SweepOptions::laps` races to the finish (TypeScript's sweep runs 99 laps, so its
race never ends; `raceSweep.ts` now takes the same `laps` option). ELIMINATION is not part of the sweep, as in TypeScript.

`cargo run --release -p fr3-physics --example ai_race -- ../game [TRACK] [MODE] [--laps N] [--difficulty LEVEL]` runs a
whole six-car AI race in Rust from the grid through 3-2-1-GO to the finish, printing each lap, OVERTAKE pass and the
final standings with every car's spin-outs, flip resets and distance, then the stepping cost.

`cargo run --release -p fr3-physics --example race -- ../game [TRACK] [MODE] [--laps N]` runs a whole race in Rust:
the race sweep's six cars on a real track, held on the grid through the countdown, then driven by the parity oracle's
pure-pursuit driver under `RaceManager`'s rules to the finish, printing each lap, cut, pass and the final standings.

`cargo run --release -p fr3-physics --example track_lap -- ../game [TRACK] [CAR] [--laps N] [--svg lap.svg]` loads a
track (default `ICEAF`) as the race loader does and drives a car (default `FORD_GT`) around it from the start line with
a pure-pursuit driver aiming at the racing line, printing the lap time, speeds, impacts and the stepping cost (about
40 µs per 1/60 s frame), and plotting the barriers, the racing line and the path coloured by speed when asked.

`cargo run --release -p fr3-physics --example drive -- ../game [car-id] [--svg path.svg]` drives a car (default
`FORD_GT`) through a standing start, a part-throttle circle and a stop on a tarmac plane, printing its trajectory, 0-60
and 0-100 times, and how long the steps took, and plotting the path when asked. Its final position after 2,400 frames
has the same bits in TypeScript, natively and in WebAssembly.

## `fr3-render`

`fr3-render` draws a race: a port of `engine/src/render/sceneRenderer.ts` onto wgpu, so one renderer runs natively
(Vulkan, Metal, DX12, or GL) and in the browser (WebGPU, or WebGL2 where WebGPU is missing).

The `geometry` module ports `compileModelGeometry` and `mergeStaticBatches` without any GPU dependency. A model's scene
roots (a track's `*_CUT_UP` sectors and `*_OBJECTS`, or every root of a car) become nodes with local and world
transforms (attachment poses from yaw, pitch and roll, secondary records, LOD roots keeping their first child), and each
node's mesh parts are grouped by material into batches. The material is read from the part's descriptor words as
TypeScript reads them: colour, shine, the subtractive "dark" layer, the detail layer, prelighting, additive blending and
the opaque, cutout, alpha or shadow pass, with the texture chosen for the livery as `textureSelectors` chooses it. A
track's opaque and cutout batches are also merged by material and 512-unit XZ cell into world space (mirroring nodes get
their winding swapped): ENGAF's 1,330 nodes compile to 1,857 batches, whose opaque and cutout ones merge into 279. `tests/compile.rs` compiles ENGAF and the Ford GT from
`game/` and checks every index, texture reference and merged triangle.

The `renderer` module draws a frame as `SceneRenderer.drawFrame` does: the sky gradient, the opaque and cutout batches
sorted by model and texture, the cars' projected shadow meshes (or a soft contact shadow), then the alpha batches back
to front, with additive ones blended ONE/ONE, each frustum-culled. Cars draw per node: wheels spin and the front ones
steer, the static or moving wheel, the brake, reverse and head lights and the boost exhaust show as TypeScript shows
them. The WGSL shaders port the GLSL ones (hemisphere and sun lighting, the vehicle variant's Fresnel sky reflection
and specular, linear or exponential fog). Textures upload as BC1/BC2 blocks when the device has
`TEXTURE_COMPRESSION_BC` (the WebGL build's `WEBGL_compressed_texture_s3tc`), else decoded to RGBA8. Anisotropic
filtering is a constructor argument: 1 draws as the WebGL build does; 8 sharpens the road at grazing angles at almost
no cost on a real GPU, but multiplied a frame's time by 2.7 on SwiftShader. A HUD overlay of textured quads draws last.

## `fr3-audio`

`fr3-audio` ports `engine/src/audio/audioEngine.ts` and the bank selection of `engine/src/app.ts`. The TypeScript
engine builds a fixed WebAudio graph and moves its parameters with `setTargetAtTime(value, now, 0.035)`; the `engine`
module keeps the same nodes as plain structs and renders them sample by sample with the same constants and formulas:
the engine layers crossfaded by `layerWeight` and pitched by RPM over each layer's reference RPM, the 0.56 engine
gain, the wind loop (or lowpassed noise), the skid loop through the surface's bandpass (`SURFACES`), the collision
and boost samples, and the procedural fallbacks (`playTone`, `playNoise` and `playEnvelope`'s linear attack and
exponential decay, the sawtooth and triangle motor through its lowpass). `param` is `AudioParam` automation (the
`setTargetAtTime` curve, and the spec's set, linear and exponential ramps), `biquad` the spec's lowpass, highpass and
bandpass coefficients (lowpass and highpass `Q` in dB), `sample` the decoding: 8- and 16-bit PCM WAVs, `makeLoop`'s
`smpl` loop points, and the conversion to the output rate that `decodeAudioData` does (a 32-tap Blackman-windowed
sinc at 0.9 of the lower Nyquist, the length truncated as Chromium truncates it, so whole-buffer loops keep their
period). Playback interpolates linearly like `AudioBufferSourceNode`, with `playbackRate` k-rate (held for each
128-frame render quantum). Two Chromium timing details are kept so the waveforms line up: an event at `currentTime`
whose time converts back to just below the current frame restarts its curve from the last computed value, and an
oscillator started inside a render quantum plays that quantum's earlier frequencies until the next one. Time
advances by rendered frames, so a call acts at the start of the next render, as a WebAudio call acts at the next
render quantum. Rendering never allocates (`tests/render_no_alloc.rs` counts allocations); finished voices are dropped
on the next control call, on the game thread.

`bank` ports the pickers (`resolveEngineLayerRole`, `defaultReferenceRpmForRole`, `resolveCarEngineSound`,
`resolveGenEngineRole`, `pickGenEngineAuxEntries`, `pickWindEntry`, `pickSkidEntry`, `pickCollisionEntry`,
`pickBoostEntry`, `surfaceToTyreSurface`, `countdownStepSound`) and the loaders over a caller's file reader:
`load_engine_bank` is `loadEngineBankForCar` (the `CAR_SOUND_TYPE`'s `ENGSND.DAT` profile and bank, `SND/ENGINE1.SPC`
as the fallback, the GEN_ENG.SPC turbo, supercharger and gearbox whine the profile asks for), `load_shared_audio` is
`loadSharedAudioOnce` (wind, skid, collision, boost), and `audio_file_paths` lists every file they can read, for
packing the browser build. `tests/game_data.rs` checks the picks against the game files: the Ford GT gets AI_Z06.SPC's
five layers plus GEN_ENG.SPC's gearbox whine and supercharger with the same reference RPMs, gains and loops as the
TypeScript loader, and every one of `ENGSND.DAT`'s 62 profiles loads and plays.

`AudioOutput` (the default `output` feature) plays an engine through cpal 0.18: the default device natively, or a
WebAudio `AudioContext` through cpal's `wasm-bindgen` backend (which the browser build no longer uses, see below). The engine sits behind an `Arc<Mutex<_>>`
that the device callback locks once per buffer; the game holds it only for control calls (decoding happens before,
outside the lock). Opening is never fatal: without a device `open()` returns an error and the game runs silent. A
browser only lets an `AudioContext` start in a user gesture, so call `resume()` from a key or pointer handler (the
browser stream starts there; natively it starts at once).

In the browser the mixer runs on WebAudio's own rendering thread. Crate `fr3-audio-worklet` is the engine as a bare
67 kB wasm module (no imports, no glue) that `fr3-play/web/audio-worklet.js`, an `AudioWorkletProcessor`, instantiates
and asks for every 128-frame quantum. The game drives it through `fr3_audio::remote`: the `AudioControl` calls
(`set_engine_bank`, `update`, `play_boost`, ...), which `AudioEngine` implements directly and `CommandWriter` encodes
into bytes that cross to the audio thread by `postMessage`, where `apply_commands` replays them in order. Samples cross
decoded and resampled, once per car, so the audio thread never decodes. The resampling (a 32-tap windowed sinc over
every frame, 10 to 70 ms a bank in Chromium) does not run on the page's main thread either: the game loads the samples
at their files' own rates (`fr3_audio::job::SOURCE_RATE`, which only reads the banks and widens their PCM), wraps the
calls in a resample job (`fr3_audio::job`), and `fr3-play/web/audio-decoder.js`, a Web Worker running the same wasm
module's `fr3_decode_*` exports, converts every sample to the context's rate with the same code and writes the calls
again. `web/audio_output.js` keeps everything in the order the game asked for it: a job holds its place, and the
commands sent after it wait until the worker answers. The module grows from 60 to 67 kB for it. `tests/game_data.rs`
checks that a job writes the very bytes loading at the output rate writes, for every `ENGSND.DAT` profile, the
fallback and the shared samples, and `compare/decoder_check.mjs` runs jobs for the real banks
(`examples/resample_jobs.rs`) through the real worker in Chromium: byte-identical to native. Before, cpal's browser backend refilled two
1024-frame buffers from the page's main thread, so any frame slower than about 40 ms let the sound run dry. A test
renders a session through the remote path and directly and finds the same samples, and `compare/worklet_render.mjs`
plays `render_wav --commands`' batches through the real worklet module in Chromium: bit-identical to `render_wav`, and
0.00 dB per window from the TypeScript engine.

The impact and boost samples (misc.spc, 0.30 MB packed) are only heard on an impact or a boost, so a pack set keeps
them out of `base.pak`, in `effects.pak`, a `late` pack in `PACKS.TXT` that the browser fetches once the first race has
started (natively it is read with the race's packs). `load_shared_audio` is `load_shared_loops` (wind, skid) and
`load_effect_samples` (impact, boost), and the game loads the second when misc.spc arrives. The countdown leaves
seconds for 0.30 MB to arrive before anything can be heard from it; until then an impact or a boost would play the
engine's procedural stand-in.

```rust
let output = AudioOutput::open()?; // Err: no device, keep running silent
let rate = output.sample_rate();
let mut read = |path: &str| vfs.read_unpacked(path);
let sounds = fr3_audio::load_engine_sounds(&mut read)?;
let bank = fr3_audio::load_engine_bank(&mut read, &sounds, config.car.fields.car_sound_type.as_deref(), rate);
let shared = fr3_audio::load_shared_audio(&mut read, rate);
{
    let mut engine = output.engine();
    engine.set_shared_audio(shared);
    engine.set_engine_bank(bank);
}
// every frame
output.engine().update(DrivingAudioState { rpm, idle_rpm, redline_rpm, throttle, speed_mps, tyre_slip, surface });
// keydown in the browser
output.resume();
```

`compare/` checks the mix against the TypeScript engine itself. `drive_script.json` is a 12 s drive at 60 updates a
second (idle with the countdown, a throttle ramp, RPM sweeps with three shifts, speed up to 70 m/s, slip on asphalt
then gravel, boost at 6 s, a 3000 N·s impact at 8 s). `examples/render_wav.rs` renders it with the Ford GT's samples
offline (12 s in about 55 ms); `compare/ts_render.mjs` renders it with the real `AudioEngine` in headless Chromium,
in an `OfflineAudioContext` suspended at each update, loading the samples as `App` does; `compare/compare.py`
compares the two by level and spectrum (the noise sources are random on both sides, so not sample by sample):

```sh
cd rust
cargo run --release -p fr3-audio --example render_wav -- /tmp/rust.wav [--procedural]
node crates/fr3-audio/compare/ts_render.mjs /tmp/ts.wav [--procedural]   # needs engine/node_modules
python3 crates/fr3-audio/compare/compare.py /tmp/ts.wav /tmp/rust.wav
# the same drive through the browser build's audio worklet (fr3_audio_worklet.wasm from web/build.sh's OUT)
cargo run --release -p fr3-audio --example render_wav -- --commands /tmp/drive.cmd /tmp/rust.wav
node crates/fr3-audio/compare/worklet_render.mjs OUT/fr3_audio_worklet.wasm /tmp/drive.cmd /tmp/worklet.wav
python3 crates/fr3-audio/compare/compare.py /tmp/ts.wav /tmp/worklet.wav
```

| render | overall RMS | worst 0.5 s window RMS | worst 1/3-octave band | worst octave band per 2 s | worst centroid | waveform residual |
| --- | --- | --- | --- | --- | --- | --- |
| game samples | −12.32 dBFS both | 0.00 dB | 0.00 dB | 0.01 dB | 0.1 % | −42 dB |
| `--procedural` (no samples) | −16.85 / −16.88 dBFS | 0.21 dB | 0.49 dB | 1.5 dB (the impact's random noise burst) | 4.2 % | random noise |

(Tolerances: 1.5 dB per window, 3 dB per band within 30 dB of the loudest, 10 % centroid.) With the game's samples
everything but the gear shift's noise burst is deterministic, and the waveforms agree to −42 dB overall (−55 to −84 dB
in the first two seconds; what remains is the resampling kernel and float rounding, growing with frequency). The
procedural render's motor oscillators agree to −50 dB (a PolyBLEP sawtooth against Chromium's wavetables, scaled to
its 0.488 RMS). In the browser, a wasm build playing the Ford GT's bank through `AudioOutput` in headless Chromium
rendered −23 dBFS at idle and −13 dBFS at 5500 RPM into the page's `AudioContext`, keeping pace with its clock.

## `fr3-play`

`fr3-play` is the playable build, in a native window or a browser canvas (winit). It opens on the game's own front
end, ported from the web player: the `ui` module runs the `.UI` scripts as `UiScreenInstance` does (`ui::runtime`:
templates, connections, focus, animations, list rows, text layout in the game's bitmap fonts), draws them as
`uiRenderer.ts` does (`ui::draw`, the 640×480 layout stretched over the window, through `fr3-render`'s overlay pass with
its own images) and wires them as `menuController.ts` and `app.ts` do (`ui::menu`): the title screen, the main menu,
quick race, mode, car (group, then car with its ratings) and track (roster, then track) select, race options (laps,
opponents, opponent vehicles, difficulty, catch up), options (sound, display, controls, credits), pause, results and
race end (retry, exit), and the Shuffle Competition cups (cup select, cup details, standings, end of round, end of
cup). Multiplayer is shown but disabled. The car page
spins the selected car on its turntable (`turntable`, `renderCarTurntable`'s camera and viewport:
`Renderer::render_inset` draws the menu, then the car over it in the viewport with no sky), loading the car's model
(and, from a pack set, its pack) the first time it is shown and keeping it for its races; captured at the same angle
(`capture --turntable-angle`), the car page differs from the web player's in 0.22% of pixels by more than 16 levels
(1.77% without the car). The mouse works as in the web player: a click leaves the title, picks buttons and rows, and a
click on the turntable's left or right half steps the car back or on (`tests/menu_pointer.rs`). Without the front end's
files (a pack set without `ui.pak`) the older bitmap-font picker (`menu`) runs instead. A race the menus launch races
the AI field the TypeScript build picks (`field::pick_race_field`, a port of `pickRaceField` in `engine/src/app.ts`):
OPPONENTS cars (five in ELIMINATION, RACELINE and OVERTAKE), a QUICK RACE preset's other participants first, then a
spread over every installed car in the car database's order (FIELD MIXED) or over the player's `CAR_GROUP_TYPE`,
topped up from the other classes (SAME). `tests/field_oracle.rs` replays every installed car with both fields, every
mode and count and the quick races from `engine/scripts/rust-oracle-field.ts`, with no differences allowed. From a pack
set the field is picked from the pack set's cars plus the sweep lineup's (which `base.pak` holds), so it matches the
TypeScript build's only for a pack set of every car (`--cars all`), and the loading screen also fetches the AI cars'
packs (each with its engine bank, though only the player's car is heard: about 0.5 MB a car). A race started from the
command line or the URL races the sweep lineup unless it names a field (`--field`, `?field=`), and RETRY races the
same cars again. `--cup COMPETITIONn --round k` (`?cup=COMPETITIONn&round=k`, round 1 by default) races round k of a
`COMP.DAT` cup as the TypeScript menus launch it: the cup's car, its five rivals as a fixed field, the round's track,
laps and mode and the cup's difficulty (all 14 cups play, `COMPETITION10`'s DRAFTING rounds included); a locked cup
(one whose cars or tracks are not installed, or with a round in a mode the build does not play),
an unknown one or a round it does not have fails with why, not with another race. The cups' rules (`cup`, a port of
`engine/src/game/cupSession.ts`: points, row matching, saved rounds and standings) are checked by
`tests/cup_oracle.rs` against `engine/scripts/rust-oracle-cup.ts`. The menus' SHUFFLE COMPETITION runs a whole cup:
CMPSL picks it (locked cups faded), CMPDS launches each round with the same setup `--cup --round` races, and CMPR, ERND
and ENDC follow each round as in the TypeScript build (`tests/cup_menu.rs`). The cup in progress is saved after each
round in the TypeScript build's format (`cup_progress`, a port of `engine/src/game/cupProgress.ts`): in `localStorage`
(`fr3.cupProgress.v1`) in the browser, natively in `cup-progress.json` in the per-user data directory
(`$XDG_DATA_HOME/fr3-play` or `~/.local/share/fr3-play`, and the macOS and Windows equivalents) or `--save-dir DIR`,
and CMPSL resumes it at the next start; `tests/cup_oracle.rs` checks its reader and writer against `parseCupProgress`
and `saveCupProgress`. Rewards are still to come (docs/game-modes.md, "Cups"). The `front` module runs the
front end, the loading and the race, and keeps each track and car model it has loaded for later races.
The `session` module ports `FordRacing3App.loadRace` and `stepRace`: the player and five `AiDriver` cars on
`RaceManager`'s grid, held through the intro and the countdown, then stepped with the same fr3-physics functions as
the race sweep (the AI's recovery and catch-up, car-to-car collisions, RACING_BOOST's boost refills and RACELINE's
line energy), at a fixed 60 Hz however fast frames come (at most six steps a frame). All six modes play: ELIMINATION
races three laps and the cars its cuts knock out leave the race (no stepping, collisions, AI traffic or drawing, as
`racersStillRacing` does), and OVERTAKE races one timed lap with the time limit, target and spacings
`DATA/ASCII/TUNING/OT_*.DAT` give for the track, the player car's group and the difficulty (`overtakeRules`), each
rival's top speed (`overtakeTopSpeed`), no catch-up, and passed rivals moved ahead of the field, and DRAFTING races five
rivals with the player at the back, on the clock and rivals' power `DRTIME.DAT`/`DRMOD.DAT` give (`draftingRules`),
every car-to-car impulse reported to the race (`report_contact`, so a hit refills the followed rival's bar) and caught
rivals leaving the race. The `camera` module
ports `CameraController` (chase far and near with their damped yaw and height, hood, bumper, look-back, the intro and
finish orbits) with `CAMERAS.DAT`'s presets, and `hud` draws place, lap, race time, best lap, speed, gear, revs,
boost, ELIMINATION's cars still racing and cut notices, OVERTAKE's clock and count, DRAFTING's clock, vehicles left,
followed rival's bar and CAUGHT / TIME EXTENSION! callouts, the countdown, the finish banner and then the results
(finishing order and times, or knock-out laps, or OVERTAKE's count against the target, or DRAFTING's rivals drafted).

The `audio` module feeds `fr3-audio` as `stepRace` feeds the TypeScript `AudioEngine`: every frame the player's revs,
throttle, speed, tyre slip (`(max slip - 0.18) * 1.4`) and surface, and the countdown steps, gear changes, boost
starts and impacts over 150 N·s (the player's own and car-to-car) as one-shots, with the shared samples and the
player car's `ENGSND.DAT` engine bank loaded as the race loads. It plays through the default output device natively
(the game runs silent when there is none) and from an audio worklet in the browser (see `fr3-audio`), where it
starts at the first key press. `capture` renders it offline into `race.wav`, and `--audio-script` writes the race's audio state as a
`fr3-audio/compare` script, so the TypeScript engine can play the very same race: on a 30 s RACING_BOOST race on
ENGAF with the throttle held (32 one-shots: the countdown, shifts and wall and car impacts),
`compare/ts_render.mjs` (TypeScript in Chromium) and `render_wav` (Rust) agree to 0.00 dB per 0.5 s window and
0.02 dB per octave band, and the game's own `race.wav` (rendered a frame at a time and clipped) is within 1.2 dB of
TypeScript's in every window.

Keys are `inputManager.ts`'s: arrows or WASD to drive, Space handbrake, Shift or X boost, E/Q gear up and down (with
the manual gearbox), R reset, C camera, B look back, M mutes, H hides the key help, F shows the frame rate, Escape
back to the menu (and quits from the menu natively).

```sh
cd rust
# The menu, from the game directory (every track whose racing line is a circuit, and every car with a model)
cargo run --release -p fr3-play -- --game ../game
# Straight into a race: any race option (or --race) skips the menu
cargo run --release -p fr3-play -- --game ../game [--track ENGAF] [--car FORD_GT] [--laps 3] [--mode RACING]
    [--difficulty 0|1|2] [--manual] [--autopilot] [--anisotropy 1..16] [--quit-after SECONDS]
    [--opponents 0..5] [--field same|mixed]   # the AI the menus' OPPONENTS and FIELD pick (no --field: the sweep lineup)
cargo run --release -p fr3-play -- --game ../game --cup COMPETITION2 [--round 3] [--autopilot]   # a COMP.DAT cup round
cargo run --release -p fr3-play -- --game ../game --save-dir /tmp/fr3-saves   # keep the cup in progress there
# Offscreen, no window: a race at 60 Hz of race time per frame, screenshots, frame times, the mode's status and the
# sound's level in DIR/report.json, the sound in DIR/race.wav; --menu-keys drives the menu first (a screenshot per key)
cargo run --release -p fr3-play -- capture --game ../game --out DIR [--seconds 40] [--shots 1,4,10] [--width 1280]
    [--height 720] [--hold-throttle] [--camera-switches 50,55] [--autopilot] [--laps 1] [--mode OVERTAKE]
    [--menu-keys Up,Up,Right,Enter] [--menu-frames 10] [--after-keys Enter,Enter] [--audio-script DIR/script.json]
# A pack set: base.pak (databases, fonts, the wind and skid sounds, the AI lineup's cars and the PACKS.TXT manifest,
# 1.6 MB), a pack per track (1.5 to 5.2 MB) and per car (its model unless the base has it, and its engine bank), and
# effects.pak (the impact and boost sounds, 0.3 MB, fetched once a race has started), ui.pak (the front end's scripts,
# English text and graphics, each graphics.pcg cut down to what the screens show, 0.24 MB), ui-title.pak (the title
# screen's 1920×1080 background, 0.83 MB) and a ui-bg-<name>.pak for each of the other seven (0.42 to 1.46 MB, 6.4 MB
# together); by default 10 tracks and 12 cars, 43.4 MB in all (--tracks all --cars all for everything)
cargo run --release -p fr3-play -- packs --game ../game --out DIR [--tracks ENGAF,ICEAF] [--cars FORD_GT,GT90]
# Play from a pack set (or from the single-race race.pak that `pack` writes); a base.pak or race.pak beside the
# executable is used on its own (the downloads)
cargo run --release -p fr3-play -- --pack DIR/base.pak
# The browser build: wasm (wasm-bindgen-cli 0.2.130, then wasm-opt if it is installed), its glue, index.html and a
# pack set in OUT; serve OUT over HTTP and open index.html (?track=, ?car=, ?mode=, ?laps=, ?difficulty=,
# ?opponents=, ?field=same|mixed, ?cup=COMPETITIONn&round=k, ?autopilot or ?race skip the menu, ?menu keeps it,
# ?aniso=8)
crates/fr3-play/web/build.sh ../game OUT
```

Opened on the menus, the page fetches `ui.pak` and `ui-title.pak` beside `base.pak`, so the title needs 6.4 MB
(wasm included) where it needed 20.0 MB, and fetches the other backgrounds once the title is up (`Request::FetchMenu`;
a screen that shows one sooner asks for it first, and draws without it until it is in). Natively they are read when a
screen first shows one. Each background is a 2048² BGR + inverted alpha `graphics.pcg` entry followed by a second
plane as big that nothing reads (`PcgEntry::extra_bytes`, which TypeScript ignores too); the packs leave that plane out,
which halves them (14.5 to 7.25 MB) with every menu screenshot byte-identical. Over a link throttled to 5 MB/s in
headless Chromium (`web/menu-profile.mjs`, four runs each), the title's first frame came 2.09 to 2.23 s after
navigation instead of 6.16 to 6.53 s, and natively, opening on the title from the pack set takes 0.9 s instead of 1.9 s
with a peak of 294 MB instead of 942 MB.

The browser page asks for WebGPU and falls back to WebGL2, fetches `base.pak` and then, when a race starts, the
packs of its track and the player's car that it has not fetched yet (`Files::missing_packs`; natively the same packs
are read from beside `base.pak`), then, once the race is on, the late packs (`Files::late_packs`: `effects.pak`), and
exposes the latest frame's statistics (the screen, and in a race the mode,
phase, place, cars still racing, OVERTAKE's count and more) as `fr3_stats()`. The page's first script fetches the wasm
and `base.pak` at once and, for a page opened straight into a race, that race's track and car packs (named in
`packs.json`, which `packs` writes beside them) the moment the wasm's last byte is in, so they download while the wasm
compiles and starts instead of after the game has started and read the manifest, and without slowing the wasm's own
download; the game takes them from `window.fr3Prefetched` when it asks for them, and fetches a race's packs side by
side. The race then loads a step at a time (`game::RaceLoad`: the track's collision world, its model, the session,
each car model), as many steps a frame as fit in 20 ms. The loading screen is drawn once (`Front::needs_draw`; again
if the window's size changes): a frame that draws waits for the GPU's earlier work, and the GPU has work then. Once
the loading screen is up, `Renderer::warm_up` draws a few pixels into a throwaway 8×8 target with each pipeline,
texture format and sampler a race's first frame uses (measured over the first second of a race on all ten tracks with
four cars), so drivers that compile on first use, SwiftShader in headless Chromium and Mesa's llvmpipe natively,
compile while the race's packs download and its steps run instead of in its first frame. That first frame had been a
~270 ms stall in SwiftShader (median; about 100 ms is an ordinary frame there), and is now an ordinary frame; at 5 MB/s
the first race frame came at 1.96 s instead of 2.06 s (eight runs each, interleaved). Natively on llvmpipe the
difference is within run-to-run noise. `tests/warm_up.rs` checks the warm-up draws without a
validation error and leaves the next frame's pixels alone. Measuring the AI
limits of a race's six cars (`measureAiCarLimits`, a drive on a test road per car) was most of the load, about 210 ms
natively: `packs` now measures every car once and stores the results in `base.pak`'s `AILIMITS.TXT` as the f64s' bits
(`session::AiLimits`; a car missing from it is measured and kept), and `tests/race.rs` reads them back bit for bit.
The first race (ENGAF in the Ford GT) reads 3.89 MB of packs before its first frame (base 1.62, ENGAF 1.81, Ford GT
0.46), and `effects.pak`'s 0.30 MB after. Over a link throttled to 5 MB/s in headless Chromium
(`web/load-profile.mjs`, seven runs each), the prefetch, the stored limits and the stepped load brought the first race
frame from 2.81 s to 2.01 s after navigation (median; 1.27 s to 0.92 s unthrottled) and the race load's longest
blocked stretch of main thread from 569 ms to 128 ms; a race started from the menu loads in 0.33 to 0.46 s instead of
0.72 to 0.76 s, and natively in 0.13 s instead of 0.34 s, with byte-identical sound and screenshots. Before that,
moving the impact and boost sounds out of `base.pak` and their resampling into the worker took the first race frame
from 2.66 s to 2.56 s on another machine. The sound banks are PCM, which compresses little, so packs
keep only the SPC entries the audio plays (`fr3_audio::bank::used_spc_entries`: TYRES.SPC is 1.15 MB and the game
plays one 49 kB loop of it) and store their 16-bit PCM delta coded with the bytes split into planes, which Zstandard
compresses about 15% better and the reader restores exactly (`FR3PAKS` packs). That took the first race down from
5.65 MB; `tests/sound_packs.rs` decodes every engine profile's bank and the shared samples from packed banks and from
`game/` and finds them equal, and a 30 s race's `race.wav` is byte-identical either way. `web/play.mjs` plays the page
in headless Chromium through the menu in each of the six modes with the autopilot, and checks that the race runs in
that mode and that sound reaches WebAudio's speakers (`web/audio-tap.mjs` records, on the audio thread, everything the
page connects to them): about -17 dBFS in every mode. `web/audio-jank.mjs` races ENGAF and blocks the page's main
thread for 120 ms of every 400 ms: the sound plays without a dropout (`--expect-smooth` fails otherwise; with cpal's
backend the same race had sound only 37% of the time, and 54% with no blocking at SwiftShader's 25 fps).

Packs are compressed: `pack` stores each file unpacked (FR3's zlib undone) and compresses the whole pack as one
Zstandard frame (level 19, `--level` to change, `--plain` for the old uncompressed format, which is still read), and
the pure-Rust `ruzstd` decodes it in the browser and natively. ENGAF's race goes from 5.30 MB to 3.20 MB, and a race
read from it renders the same pixels as one read from `game/`. The downloads and the browser build use the `dist`
profile (fat LTO, one codegen unit, `panic = "abort"`, stripped); `web/build.sh` builds the wasm at opt-level `s` and
runs `wasm-opt -Os`, taking it from 5.82 MB to 3.16 MB (1.70 to 1.27 MB gzipped) with no change in frame pacing.
Measured with `web/smoke.mjs`'s setup in headless Chromium (SwiftShader WebGL2) over a link throttled to 5 MB/s, the
first frame comes 2.5 s after navigation instead of 4.1 s from a server that does not compress (2.1 s instead of 2.6 s
from one that gzips the wasm, as GitHub Pages does).

`.github/workflows/rust-downloads.yml` builds the downloads: `fr3-play` for Linux x86_64, Windows x86_64 and macOS
(a universal binary), each archived with the default pack set and `dist/README.txt`, and the browser bundle. Before
uploading them it races the Linux archive offscreen, extracted, on Mesa's software Vulkan (and checks that the race's
sound is not silent), races the browser bundle in headless Chromium (`web/smoke.mjs`) and plays its six modes
through the menu (`web/play.mjs`), and tries the same offscreen race on macOS and Windows. Linux builds need ALSA's
headers (`libasound2-dev`) for the sound. A pushed `rust-v*` tag drafts a
release holding all four; the owner publishes it. `tests/race.rs` drives the
player's car with the keyboard's controls (5 s of throttle, then full lock) and runs a one-lap race on the autopilot
from the grid to the finish, without a GPU.

### Benching the browser build

`web/bench.mjs` races the browser bundle track by track in headless Chromium, the Rust counterpart of the TypeScript
player's `npm --prefix engine run bench` (`docs/performance.md`). The council's gate for shipping the Rust/Wasm
build on Pages instead of `engine/` is this bench racing every track with no errors, so its report is the list of
what is left. It is not run in CI. Build a bundle with every track the Rust menu offers, then bench it (from the
repository root, with Playwright from the engine's dev dependencies):

```sh
npm --prefix engine ci && npx --prefix engine playwright install chromium     # once
(cd rust && crates/fr3-play/web/build.sh ../game target/fr3-play-web --tracks all)
export NODE_PATH=engine/node_modules
node rust/crates/fr3-play/web/bench.mjs                     # ENGAF, DTOWN1F, TMONZA, ICEAF, as the TypeScript bench
node rust/crates/fr3-play/web/bench.mjs --tracks TMONZA     # one track
node rust/crates/fr3-play/web/bench.mjs --all --warmup-seconds 5 --sample-frames 60   # every track, quickly
node rust/crates/fr3-play/web/bench.mjs --car BOSS_302 --field same   # the menus' AI field (bundle built with --cars all)
node rust/crates/fr3-play/web/bench.mjs --cup COMPETITION1 --round 1 --tracks JAPBF   # a cup round (--tracks: its track)
node rust/crates/fr3-play/web/bench.mjs --mode DRAFTING --tracks ENGAF   # another mode (?mode=)
node rust/crates/fr3-play/web/bench.mjs --help              # every option (--site, --url, --car, --laps, ...)
```

It serves `rust/target/fr3-play-web` (`--site`) from 127.0.0.1, or benches a bundle already served (`--url`), and
for each track opens `index.html?track=<ID>&mode=RACING&laps=9&autopilot` (`--mode` for another mode; OVERTAKE and
DRAFTING end on their clock, so a race in them, a cup round included, defaults to a 3 s warm-up and 120 sampled
frames; the modes that fix the field or the laps refuse
`--opponents` or `--laps` and report what they race) in a fresh context, Chromium on
SwiftShader as `web/smoke.mjs` launches it. It waits for the first frame, the race screen and the `Racing` phase,
runs 60 s of race time on the autopilot (`--warmup-seconds`), then reads `fr3Stats()` at every animation frame until
300 game frames have passed (`--sample-frames`, at most 600). Nine laps (`--laps`) keep a short track's race from
finishing while it is measured. Each track has 600 s (`--timeout`).

It writes `artifacts/bench/rust-frame-stats.json` (git-ignored, `--out` to change): the browser, the adapter
`fr3Stats()` names and whether it is software GL (`softwareGl`), the bundle benched (`bundle`: where, and the
SHA-256 of its `fr3_play_bg.wasm`, since the bundle may come from another commit), the bench's own checkout
(`benchRevision`, `-dirty` with uncommitted changes under `rust/crates`), the options, `totals`, `skipped` and, per
track:

- `started` (the race screen, then the `Racing` phase), `moving` and `maxMph` (the car got past 20 mph on the
  autopilot, as `smoke.mjs` asks);
- `timings`: milliseconds from navigation to the first frame, the race screen and the `Racing` phase;
- `warmup`: the race time and frames it ran;
- `sample`: the game frames sampled, the race time they covered (from the first sampled frame), and the count, mean, p50, p95 and max of their
  frame times (`frameMs`, time between game frames), draws and triangles;
- `gameFrameMs`: the game's own frame-time summary at the end, over its last 300 to 600 frames (warm-up included);
- `atEnd`: phase, race time, lap, place and speed when sampling ended;
- `errors`: each page error (`page`), `console.error` (`console`), failed request (`network`), response of 400 or
  more (`http`), `fr3Stats().error` (`stats`), `fr3Stats().message` on the menu (`menu`: a race that failed to load,
  from an undecodable pack or an unknown `--car`, goes back to the menu and says why), and the bench's own findings (`race`: never reached the race, raced
  another track, left the `Racing` phase while measured).

It exits non-zero when any measured track has an error or never reached the race, or when no track was measured.
`--all` takes every track in the game's file manifest (`analysis/game-file-manifest.json`, 125 tracks, `--manifest`
to change) and the bundle's `packs.json`. A track `packs.json` has no pack for is not raced but listed in `skipped`
with the reason and counted in `totals.skipped`; it does not fail the run. Built with `--tracks all`, the pack set
holds every track the Rust menu offers (a track database record, a model, and a racing line that is a closed
circuit, `menu::available_tracks`), so `skipped` is then the tracks the Rust build cannot race yet. A pack that
`packs.json` lists but the server does not have is an error (`http` and `console`). The game then stays on
its loading screen, so the bench stops waiting for a track's race at the track's first error.

Timings under SwiftShader are not real-GPU numbers: compare them only between runs on the same machine, and read the
draw and triangle counts as the stable baseline. `docs/performance.md` explains the TypeScript bench's numbers.

## Corpus tests

Each crate's corpus test compares what it reads from `game/` with what the TypeScript engine reads: `fr3-vfs`'s
covers every file, `fr3-formats`'s parses and decodes all 462 `*.DXT` archives, comparing every record, raw mip
payload and decoded RGBA mip, and parses all 462 `3dobjs.XBX`/`3dobjsp.XBX` pairs (plus the lone
`3ddata/cars/mach1a/3dobjs1.xbx`), comparing every slot's header fields and every part's descriptor and hashed
strips, triangles and vertex streams, parses all 462 `bininfo.BIN`/`3dobjdb.BIN` pairs, comparing every
name table and, for every root, its scalar fields and hashed arrays, inline children and cameras, plus the hashed
animation, planar boundary and named record sections, and parses and decodes all 58 `graphics.pcg` collections,
comparing every header field and, for all 1,222 entries, every parsed field, the hashed payload, extra bytes and
decoded RGBA, and two lookups, plus what every UI texture path in the UI scripts resolves to, and parses all 119
`*.spc` sound banks and the 6 `*.mpc`/`*.vpc` cue indexes, comparing every entry's name, hashed metadata, range, WAVE
format, loops and hashed RIFF and data slices, and every cue's stems and hashed metadata, and parses the 6 fonts and
builds their atlases, comparing every descriptor field, all 804 glyphs' metrics and hashed coverage, the glyph and
kerning maps in `Map` order, each atlas's hashed RGBA and every glyph's cell and UV bits, and parses all 13
`LANGUAGE/*.DAT` tables, comparing the line counts and every entry and lowercased key in `Map` order, error messages
included, and shapes text with each font, comparing the transliteration and glyph of all 65,536 code units, the
transliteration and width of all 21,038 translations and of hand-picked and 2,000 fuzzed UTF-16 strings (lone
surrogates and astral pairs included), and the bits of every line's text, width and position over a grid of
`layoutText` box sizes, justify values, scales and wrap settings, and parses all 92 `UI/*.UI` scripts, alone and with
the `COMOBJ.UI`/`STD_OBJS.UI` templates and includes `collectUiTextureRefs` uses, comparing every node field (doubles bit
for bit), connection, resource, diagnostic and block count, plus 3,000 generated scripts (malformed and huge numbers,
`-0`, unknown and Unicode-cased tags, unbalanced blocks, invalid UTF-8, include cycles and depth overflows) by digest,
and reads the ten vehicle databases, comparing `read_database_text`'s rows and tokens and every record, field, table
and derived value (doubles bit for bit), resolves all 148 cars and a few unknown or differently cased ids, reads the
676 other `DATA/**/*.DAT` and `*.TXT` files through the grammar by digest, and parses 3,000 vehicle files with lines
dropped, duplicated, swapped, retagged, renumbered or cut and quotes, comments, `\r`, Unicode whitespace and byte
order marks inserted, by digest, and parses every racing line, `TRACKS.DAT`, the 125 gate files, the 125 track
configs, `SURFACE.DAT` and each of the 4 camera files with the three camera parsers, comparing every value (doubles bit
for bit) and error message, plus 3,200 generated track, gate, config, surface and camera files by digest, and parses
`GAMEDATA.DAT`, each of the 3 `DIFFMULT/` files with all three multiplier kinds, `RULES.DAT`, each of the 41 race
definitions as a race and as a quick race, `COMP.DAT`, `WORLD.DAT`, the 2 reward files and `UNLOCK.DAT`, comparing
every value and error message, plus 3,300 generated race and career files by digest, and parses `ENGSND.DAT`,
`VOLUMES.DAT`, `SND_TRKS.DAT`, the 46 `STATIC.DAT` and `REVERB.DAT` files, the 47 `ANIMATED.DAT`/`ANIM.DAT` files,
`SPEECH.DAT`, `TRK_PART.TPE`, the 125 bonus files, the 82 cone files, the 12 `TIME/` and `TUNING/` tables (TypeScript
rejects `TUNING/DRTIME.DAT`'s repeated `ENGAR`, and so must Rust) and the 3 vibration files, comparing every value and
error message, plus 3,600 generated sound and track-extras files by digest. `fr3-physics`'s oracle test computes,
for all 148 cars (read from `game/` through `fr3-formats`), the mass properties, the engine torque over a grid of rpms
and boundary values, and the steering target, combined slip (both tyres, both tables), tyre capacity and rolling
resistance over fixed input grids, plus 2,000 fuzzed records (empty, one-row, short and ragged tables, missing fields)
with edge-case inputs (`-0`, NaN, infinities, huge and tiny values), and compares all 1.2 million values with
TypeScript's bit for bit (any NaN matching any NaN). Its setup oracle test builds `VehicleSetup` for all 148 cars with
four option sets and for 1,500 fuzzed variants of them (gear tables with duplicate, zero, negative and missing indices,
suspension, engine, gearbox, body, tyre and slip-table fields set to edge values or removed, no point masses), and
compares 1.6 million values, the steady-state helpers over fixed grids included, with TypeScript's bit for bit. Its drive
oracle test steps `sim::Vehicle` side by side with TypeScript's `VehiclePhysics` for all 148 cars through six scripted
scenarios each (a tarmac launch, stop, analog slalom and handbrake turn; gravel with digital steering, boosts, manual
shifts on the automatic box, a stop into reverse and a reset; the manual box up a 12% grade into a wall; a dropped
rolling start with no aids and full-lock swerves; kicks into roll-overs and the auto-righting; a 42° side slope), at
step lengths of 1 to 6 substeps, and after each of the 518,000 frames compares the whole car state, the four wheels and
the internals the step carries over (106 values) with TypeScript's bit for bit. `examples/drive_parity.rs` runs the same
comparison as a program, which CI also builds for `wasm32-wasip1` and runs under Node's WASI with
`node scripts/run-wasi.mjs`, so the WebAssembly build is held to the same bits. Its track oracle test builds all 125
installed tracks' `TrackSpatial` from the game files and compares each one's line heights, length, cell size and
triangle and barrier counts, then 400 queries per track at points on the road, past its edges, above and below it, far
off and at NaN and huge coordinates (the ground below and nearest each point, its progress with and without a hint, and
three spheres' barrier contacts), then a lap of every track by one car (cycling through the race sweep's lineup) from
where the engine puts a car with no position, steered at the racing line by a pure-pursuit driver that runs wide into
the barriers for two seconds in every fifteen and presses reset when stuck: about 900,000 frames, each comparing the car
state, its track progress and the summed lap progress (113 values) with TypeScript's bit for bit;
`examples/track_parity.rs` runs it in WebAssembly too. Its race rules oracle test checks that `RaceManager::new`
rejects the same setups with the same messages, then runs three scenarios on every installed track, cycling through the
six modes with random field sizes, player slots, laps, checkpoints, intro and countdown lengths, start progress, boost
charges and durations, OVERTAKE and DRAFTING rules and RULES.DAT limits, whose synthetic cars a seeded generator (the same one in
both languages) drives forwards, backwards and in jumps, sometimes exactly onto the finish line, a checkpoint or the
RACELINE tolerance, with skewed headings, threshold speeds, dropped, duplicated and NaN observations, boost requests,
and zero, negative and NaN steps (in DRAFTING, a player that chases a rival in and out of its slipstream window and
car-to-car contacts with impulses on and around the threshold); then (with the script's `--races`) real races on every tenth track, one per mode in
turn: six `sim::Vehicle` cars on `TrackSpatial` held on their grid slots through the countdown, driven and observed as
the app observes them, recycled where OVERTAKE says, to two seconds after the finish. After every frame it compares the
phase, the countdown label, the standings, the eliminations, OVERTAKE's, RACELINE's and DRAFTING's status, boost answers,
recycles, `finish_control` and (in the races) every car's position and speed with TypeScript's bit for bit;
`examples/race_parity.rs` runs it in WebAssembly too. Its AI oracle test measures every installed car's AI limits,
then runs 20,000 cases of the race-step helpers with random and exact-threshold inputs (`ai_control_to_driving_input`,
`is_ai_car_blocked`, the flip timer, the track difficulty scales and `update_ai_recovery` on a real body that resets
onto the road when flipped), 4,000 car-to-car contacts between random installed cars in random poses (a fifth of them
touching, some twins in the same pose whose sphere centres coincide and whose deepest contacts tie), two 240-frame AI
driver sequences on every installed track (random options and synthetic cars that stop, slide, reverse, climb and park
dead on the line, up to seven cars around them, some parked or level with each other, zero, negative, NaN and odd
steps, resets), comparing the controls and all of the driver's state after every frame; then (with the script's
`--races`) the engine's own `runSweepTrack` on every installed track, cycling through RACING, RACING_BOOST, RACELINE,
OVERTAKE and DRAFTING and the three difficulty levels, 45 s from GO, and on every tenth track a 2-lap race to the finish, comparing
the race status and every car's body, recovery timers, AI state and car-to-car impulse after every frame, and the
sweep's results; `examples/ai_parity.rs` runs it in WebAssembly too. They need oracles written by the
TypeScript engine, the physics ones with Node 24, and skip themselves without them (outside CI):

```sh
npm --prefix engine ci
npx --prefix engine tsx engine/scripts/rust-oracle.ts > /tmp/rust-oracle.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-dxt.ts > /tmp/rust-oracle-dxt.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-xbx.ts > /tmp/rust-oracle-xbx.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-scene.ts > /tmp/rust-oracle-scene.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-pcg.ts > /tmp/rust-oracle-pcg.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-spc.ts > /tmp/rust-oracle-spc.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-fonts.ts > /tmp/rust-oracle-fonts.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-text.ts > /tmp/rust-oracle-text.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-ui.ts > /tmp/rust-oracle-ui.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-db.ts > /tmp/rust-oracle-db.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-tracks.ts > /tmp/rust-oracle-tracks.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-race.ts > /tmp/rust-oracle-race.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-sound.ts > /tmp/rust-oracle-sound.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-field.ts > /tmp/rust-oracle-field.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-cup.ts > /tmp/rust-oracle-cup.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-physics.ts > /tmp/rust-oracle-physics.jsonl  # Node 24 or later
npx --prefix engine tsx engine/scripts/rust-oracle-vehicle-setup.ts > /tmp/rust-oracle-vehicle-setup.jsonl  # Node 24+
npx --prefix engine tsx engine/scripts/rust-oracle-drive.ts > /tmp/rust-oracle-drive.jsonl  # Node 24 or later
npx --prefix engine tsx engine/scripts/rust-oracle-track.ts --drives > /tmp/rust-oracle-track.jsonl  # Node 24 or later
npx --prefix engine tsx engine/scripts/rust-oracle-race-rules.ts --races > /tmp/rust-oracle-race-rules.jsonl  # Node 24+
npx --prefix engine tsx engine/scripts/rust-oracle-ai.ts --races > /tmp/rust-oracle-ai.jsonl  # Node 24 or later
cd rust && FR3_TS_ORACLE=/tmp/rust-oracle.jsonl FR3_TS_DXT_ORACLE=/tmp/rust-oracle-dxt.jsonl \
  FR3_TS_XBX_ORACLE=/tmp/rust-oracle-xbx.jsonl FR3_TS_SCENE_ORACLE=/tmp/rust-oracle-scene.jsonl \
  FR3_TS_PCG_ORACLE=/tmp/rust-oracle-pcg.jsonl FR3_TS_SPC_ORACLE=/tmp/rust-oracle-spc.jsonl \
  FR3_TS_FONTS_ORACLE=/tmp/rust-oracle-fonts.jsonl FR3_TS_TEXT_ORACLE=/tmp/rust-oracle-text.jsonl \
  FR3_TS_UI_ORACLE=/tmp/rust-oracle-ui.jsonl FR3_TS_DB_ORACLE=/tmp/rust-oracle-db.jsonl \
  FR3_TS_TRACKS_ORACLE=/tmp/rust-oracle-tracks.jsonl FR3_TS_RACE_ORACLE=/tmp/rust-oracle-race.jsonl \
  FR3_TS_SOUND_ORACLE=/tmp/rust-oracle-sound.jsonl FR3_TS_PHYSICS_ORACLE=/tmp/rust-oracle-physics.jsonl \
  FR3_TS_VEHICLE_SETUP_ORACLE=/tmp/rust-oracle-vehicle-setup.jsonl FR3_TS_DRIVE_ORACLE=/tmp/rust-oracle-drive.jsonl \
  FR3_TS_TRACK_ORACLE=/tmp/rust-oracle-track.jsonl FR3_TS_RACE_RULES_ORACLE=/tmp/rust-oracle-race-rules.jsonl \
  FR3_TS_AI_ORACLE=/tmp/rust-oracle-ai.jsonl FR3_TS_FIELD_ORACLE=/tmp/rust-oracle-field.jsonl \
  FR3_TS_CUP_ORACLE=/tmp/rust-oracle-cup.jsonl cargo test --workspace --release --locked -- --nocapture
cargo build --release --locked -p fr3-physics --example drive_parity --target wasm32-wasip1
node scripts/run-wasi.mjs target/wasm32-wasip1/release/examples/drive_parity.wasm ../game /tmp/rust-oracle-drive.jsonl
cargo build --release --locked -p fr3-physics --example track_parity --target wasm32-wasip1
node scripts/run-wasi.mjs target/wasm32-wasip1/release/examples/track_parity.wasm ../game /tmp/rust-oracle-track.jsonl
cargo build --release --locked -p fr3-physics --example race_parity --target wasm32-wasip1
node scripts/run-wasi.mjs target/wasm32-wasip1/release/examples/race_parity.wasm ../game /tmp/rust-oracle-race-rules.jsonl
cargo build --release --locked -p fr3-physics --example ai_parity --target wasm32-wasip1
node scripts/run-wasi.mjs target/wasm32-wasip1/release/examples/ai_parity.wasm ../game /tmp/rust-oracle-ai.jsonl
```

CI runs all of this in the `rust` job of `.github/workflows/rust-tests.yml`, writing the oracles side by side and
replaying the four WebAssembly comparisons side by side. On pull requests it samples the whole races: the AI
oracle's 45 s race on every fifth track and its race to the finish on every twentieth (`--sweep-every 5
--finish-every 20`), and the track oracle's lap on every fifth track (`--drive-every 5`); pushes to main run every
track.

## Not research evidence

This is a reimplementation, not a recovery of the original code. Nothing here is evidence about how `fr3.exe`
works, and it is not an input to `scripts/build_research.py` or the research edition.
