# Ford Racing 3 Shuffle — Reverse Engineering & Native WebGL2 Engine

This repository contains the **Ford Racing 3 Shuffle** game files under `game/`
(4,446 verified files, 148 cars, 125 tracks, manifested in
[`analysis/game-file-manifest.json`](analysis/game-file-manifest.json)), two
independent rebuilds that read them (a playable TypeScript + WebGL2 engine in
`engine/` and a Rust port of the original program in `rust/`), and the static
reverse-engineering analysis of the 2004 public demo (`analysis/`).
[Where everything lives](#where-everything-lives) maps every folder.

## Where everything lives

### The original game: two builds, kept apart

| Build | Where | In Git | Used by |
|---|---|---|---|
| Ford Racing 3 Shuffle (full game) | `game/`, executable `game/fr3.exe` | Yes: all 4,446 files, each listed with its SHA-256 in [`analysis/game-file-manifest.json`](analysis/game-file-manifest.json) | Both rebuilds, the browser build and the Wine packages |
| 2004 public Windows demo | `inputs/`, downloaded by `python3 scripts/acquire_demo.py inputs --legacy-demo` | No (ignored) | The static analysis (`analysis/`, `recovered/`) and the research edition |

`game/fr3.exe` is a full-game build, not the demo: the source paths compiled
into it start with `\fr3\source\`, where the demo's start with
`\fr3_demo\source\`, and it was linked on 2004-10-06, before the demo
(2004-12-21). Its PE header was edited after linking (relocation directory
removed, `.reloc` section renamed to blanks, imports marked as bound). Whether
its code was changed too is unknown, because the repository has no unmodified
retail copy to compare against. Every byte-checked address in `analysis/` and
`recovered/` refers to the demo's `fr3.exe`, not this one.
`python3 scripts/acquire_demo.py game` re-checks `game/` against its manifest.

### The rebuilds

Nothing here recompiles `fr3.exe`. Both rebuilds are new code that reads the
original game files.

| Rebuild | Source | State | Build output (ignored) |
|---|---|---|---|
| TypeScript + WebGL2 engine | `engine/src/`, tests in `engine/tests/`, tools in `engine/scripts/` | Playable in the browser; plays 5 of the 11 race modes ([game modes](docs/game-modes.md)) | `engine/dist/fr3-engine.js` |
| Rust rebuild | `rust/crates/` ([rust/README.md](rust/README.md), specifications in [docs/original/](docs/original/)) | A port of `game/fr3.exe` and its plugin from the machine code: menus, career, cups, challenges, all 11 modes, split screen, the network game; in a window or a browser page (there without the network game). Downloads for Linux, Windows and macOS and the browser bundle are built by `.github/workflows/rust-downloads.yml` | `rust/target/` |

Inside `engine/src/`, `main.ts` and `app.ts` tie the engine together;
`vfs/` reads game files (over HTTP, from a ZIP or from disk), `formats/` parses
them, `physics/` moves the cars, `game/` holds the race rules, AI, camera and
cups, `render/` draws with WebGL2, `ui/` runs the menus and HUD, and `audio/`,
`input/` and `math/` do what their names say. The Rust crates do not use it, but
for the binary file formats their tests also compare with its readers
(`engine/scripts/rust-oracle*.ts`).

### The browser build and website

- `web/` holds the static pages: `index.html` is the landing page with
  **Play**, and `native.html` mounts the engine.
- `scripts/build_web.py` assembles `web/`, the engine (copied to
  `native/fr3-engine.js`) and `game/` (as `runtime/game/` with
  `runtime/game-manifest.json`) into `artifacts/web/`.
- `.github/workflows/pages.yml` builds that site, with the demo's research
  edition under `research/`, and publishes it at
  <https://omertekin2002.github.io/ford-racing-reverse-engineered/>.

### Everything else

| Path | Contents | In Git |
|---|---|---|
| `analysis/` | Committed static-analysis results for the demo: verification records, annotated decompilations (`annotated/`), instruction evidence (`selected/`), the tag registry, the PCG index and both file manifests | Yes |
| `recovered/` | `fr3_database_layouts.h`: the demo's in-memory database record layouts as C structs | Yes |
| `docs/` | Write-ups: [analysis](docs/analysis.md), [browser build](docs/browser.md), [game modes](docs/game-modes.md), [performance](docs/performance.md), [race sweep](docs/race-sweep.md), [Wine releases](docs/releases.md), and the browser and release validation records | Yes |
| `scripts/` | Python tools: game and demo verification, the Ghidra pipeline (`run_analysis.py` and the `*.java` Ghidra scripts), the text-database parser and research pages, `build_web.py` and `build_releases.py` | Yes |
| `tests/` | Python tests for `scripts/`, and Node tests for the web launcher in `tests/js/` | Yes |
| `release/` | Launch scripts and third-party notes for the Ford Racing 3 Shuffle Wine packages. `scripts/build_releases.py` bundles them with Wine and `game/` into `artifacts/releases/`. The one published Wine release, v0.1.0-preview, predates the switch and holds the 2004 demo ([Wine releases](docs/releases.md)) | Yes |
| `.github/workflows/` | CI: `tests.yml` (lint, Python, Node and engine tests), `rust-tests.yml` (the Rust tests), `pages.yml` (the website), `releases.yml` (draft Wine releases), `rust-downloads.yml` (the Rust build's downloads and browser bundle) | Yes |
| `inputs/` | The downloaded demo: archive, extracted installer and its `fr3.exe` | No |
| `artifacts/` | Every generated output: `web/` (browser build), `releases/`, `research/` and `dossier/` (research pages), `text-databases/`, `ghidra/`, `bench/`, and the analysis and research ZIPs (see [Outputs](#outputs)) | No |

## Play in the browser (Native WebGL2)

The browser build packages the native TypeScript + WebGL2 engine (`engine/`)
with an on-demand HTTP file manifest (`runtime/game-manifest.json` +
`runtime/game/`), so only the databases, UI, and selected cars/tracks are
downloaded when needed. Boxedwine is no longer built for Shuffle.

Build and run locally:

```sh
npm --prefix engine ci
npm --prefix engine run typecheck
npm --prefix engine run build
npm --prefix engine test

python3 scripts/acquire_demo.py game
python3 scripts/build_web.py --game game --output artifacts/web --symlink-game
python3 scripts/verify_web.py artifacts/web
python3 -m http.server 8000 --directory artifacts/web
```

Pass `--zip` to `scripts/build_web.py` if you also want `runtime/fr3.zip`
alongside the on-demand HTTP manifest, or omit `--symlink-game` for a
self-contained static site copy suitable for deployment (see
[browser guide](docs/browser.md)).

The GitHub Pages site carries both this Shuffle build and the research edition
of the 2004 PC demo (`research/` and its ZIP packet, linked from the landing
page); [the browser guide](docs/browser.md#research-edition-on-the-same-site)
shows how to build both locally.

## Native engine (`engine/`)

`engine/` holds the independent TypeScript + WebGL2 engine. It builds one ES
module, `engine/dist/fr3-engine.js`, which `scripts/build_web.py` copies to
`native/fr3-engine.js`. At runtime `web/native.html` mounts it against
`runtime/game-manifest.json` via `HttpVfs` (or `?zip=runtime/fr3.zip` via
`ZipVfs`). Build and test it with Node 22+:

```sh
npm --prefix engine ci
npm --prefix engine run typecheck
npm --prefix engine run build
npm --prefix engine test
```

The engine counts each frame's draw calls, triangles, GL uploads and CPU time
(`window.__fr3.getFrameStats()`). `npm --prefix engine run bench` records a
per-track baseline in headless Chromium; see
[measuring the native engine's frame cost](docs/performance.md).

## Historical static analysis (2004 demo baseline)

The committed static analysis under `analysis/` and `docs/analysis.md` was
generated from the 2004 public Windows demo (`4,922` detected functions, `4,770`
decompiler exports, `25` annotated routines, `363` application tags). See
[the verified findings and limitations](docs/analysis.md).

The research tooling keeps that build's identity apart from Shuffle's:
`acquire_demo.py inputs --legacy-demo` downloads the demo into `inputs/`, and
`verify_findings.py`, `run_analysis.py`, `build_research.py` and the research
pages check its `fr3.exe` (SHA-256 `87cc71d8…`) and its 773 files in
[`analysis/demo-file-manifest.json`](analysis/demo-file-manifest.json). Only
`game/`, the WebGL2 build and the Wine packages read Shuffle's `fr3.exe` and
`analysis/game-file-manifest.json`.

## Reproduce

From the repository checkout:

```sh
python3 scripts/setup_tools.py
"${FR3_TOOLS:-${XDG_DATA_HOME:-$HOME/.local/share}/fr3-tools}"/venv/bin/python scripts/run_analysis.py
git status analysis    # review what run_analysis.py regenerated, then:
git add analysis && git commit
"${FR3_TOOLS:-${XDG_DATA_HOME:-$HOME/.local/share}/fr3-tools}"/venv/bin/python scripts/build_research.py
"${FR3_TOOLS:-${XDG_DATA_HOME:-$HOME/.local/share}/fr3-tools}"/venv/bin/python scripts/package_analysis.py
```

`run_analysis.py` ends with the full verification, which rewrites
`analysis/verification.json` (at least its `verified_utc`). The bundle refuses
uncommitted changes under `analysis/`, and the research pages name the commit
they were built at, so commit the regenerated `analysis/` before
`build_research.py`, not after.

`package_analysis.py` does not need Ghidra. With only the acquired demo and a
built research directory, at a clean commit, it writes the reproduction bundle
`artifacts/fr3-analysis-<short revision>.zip`:

```sh
python3 scripts/acquire_demo.py inputs --legacy-demo
python3 scripts/build_research.py
python3 scripts/package_analysis.py
```

The bundle holds one folder, `fr3-analysis-<short revision>/`, in layers: the
source (`README.md`, `ruff.toml`, `scripts/`, `tests/`, `recovered/`, `docs/`
and `analysis/`, read from Git at the producer revision), the parsed engine,
gearbox, tyre, car, brake, body and setup databases in `text-databases/`, the checked research pages in
`research/` and, only when they match the committed verification record, the
Ghidra outputs in `artifacts/`. Its `MANIFEST.json` names the input build, the
producer revision, the tool versions and each verification level: `read`,
`data` and `instructions` are run while packaging, and `full` is `performed`
only in the sense that the packaged Ghidra outputs match the committed
`analysis/verification.json`; Ghidra is not re-run. Without those outputs
`full` is `unavailable`, naming the missing paths and the commands that recover
them. Uncommitted changes under the source paths, a stale research page, a
failing check or a Ghidra output that differs from the record refuse the build
and leave any previous bundle in place (see
[the analysis notes](docs/analysis.md#analysis-bundle)).

`setup_tools.py` installs pinned, checksum-verified Ghidra 10.3.3, Java 17,
Unshield and Python dependencies in the tool root. It requires Python 3.12+,
`dpkg-deb`, GCC and Linux amd64. It leaves repository source and system
installations unchanged. The full script was tested in a fresh temporary tools
directory as well as the retained directory.

### Tool and cache locations

Every setup and build script resolves the same locations, so the commands above
need no flags. For each location an explicit flag wins, then the environment
variable, then the default:

| Location | Flag | Environment | Default |
|---|---|---|---|
| Analysis tools | `setup_tools.py --root`, `run_analysis.py --tools-root` | `FR3_TOOLS` | `$XDG_DATA_HOME/fr3-tools`, else `~/.local/share/fr3-tools` |
| Download cache | `--cache` | `FR3_CACHE` | `$XDG_CACHE_HOME/fr3/downloads`, else `~/.cache/fr3/downloads` |
| Wine release runtimes | `setup_release_tools.py --root`, `build_releases.py --runtime-root` | — | `<tools>/runtime` |
| Browser build tools | `setup_web_tools.py --root`, `build_web.py --tools` | `FR3_WEB_TOOLS` | `<tools>/web` |

Empty environment values are ignored. Each script's `--help` shows the resolved
defaults. The original cloud workspace keeps its layout with:

```sh
export FR3_TOOLS=/workspace/toolchains/fr3 FR3_CACHE=/workspace/shared/downloads
```

Acquisition downloads the freely distributed demo and extracts its ZIP and
InstallShield CAB without running `setup.exe`. Existing extracted inputs are
preserved and compared against the recorded file manifest. An existing valid
archive is reused. Acquisition needs `www.moddb.com` and the selected mirror,
`fmt1.dl.dbolical.com`; other mirrors may use different hostnames. Tool downloads
use GitHub release assets, Debian and PyPI with normal TLS verification.

The pipeline reuses completed baseline exports for the same executable.
It exports the 25 selected annotations, packs the saved program, imports that
snapshot into a separate project without reanalysis, and runs all verification.
It checks Ghidra completion messages as well as process exit codes because
headless script errors can be reported without a failing process exit code.

## Outputs

| Path | Contents |
|---|---|
| `docs/analysis.md` | Verified report, including new tyre findings |
| `analysis/verification.json` | Actual binary/resource verification results |
| `analysis/annotated/selected.c` | 25 selected, labelled decompilations |
| `analysis/selected/` | Instruction evidence and explicitly bounded disassembly |
| `recovered/fr3_database_layouts.h` | Engine, gearbox, tyre, brake, body and car setup in-memory layouts |
| `artifacts/text-databases/` | Parsed engine, gearbox, tyre, car, brake, body and car setup records from `scripts/text_database.py`, with source hashes |
| `artifacts/research/` | Self-contained research directory from `scripts/build_research.py`: the "Explore findings" entrance page `index.html`, the eleven pages below, and the `analysis/` files they link to under `evidence/`; every page carries the rights-holder notice |
| `artifacts/fr3-research-<revision>.zip` | Citable research packet from `scripts/package_research.py`: the verified research directory in one folder, with a `MANIFEST.json` naming the input build, producer revision, Python version, the checks actually run and each file's SHA-256, plus `SHA256SUMS` |
| `artifacts/dossier/cars.html` | Offline "Cars" page from `scripts/car_page.py`: each of the 55 demo cars' engine, gearbox, front and back tyre, brake, body and setup, linked to that record's section on `engines.html`, `gearboxes.html`, `tyres.html`, `brakes.html`, `bodies.html` or `setups.html` and labelled with the basis `cars.json` gives it (resolved by the loader's lookup, byte-checked, or declared by name), the car loader's byte-checked dispatch, name read, lookup and store sites for each reference linked to `routines.html`, and every car declaration as written, repeated `CAR_PERFORMANCE` lines in file order, with no units or menu meaning claimed |
| `artifacts/dossier/tyres.html` | Offline tyre dossier from `scripts/tyre_dossier.py`: each tyre's declarations beside its five table sources and their byte-checked evidence, each inheriting tyre's effective scalar fields with their source record and line, a "Where each field is stored" table of each scalar tag's offsets and store, scale and copy sites, and each site, accessor, the loader and the scalar copy linked to its section on `routines.html` |
| `artifacts/dossier/engines.html`, `artifacts/dossier/gearboxes.html` | Offline engine and gearbox dossiers from `scripts/record_dossier.py`: each record's declarations as written, each inheriting engine's effective fields with their source record and line and store sites, each engine and gearbox field's offset, width, compare and store sites, `INDIGO`'s colon-less line applied on static instruction evidence and labelled with that basis, other untagged lines (and gearbox inheritance) labelled unresolved, and the database's load and copy routines linked to `routines.html` |
| `artifacts/dossier/brakes.html` | Offline "Brakes" page from `scripts/brake_dossier.py`: each of the 12 demo brakes' declarations as written, where the brake loader stores each of the four brake tags with its compare, float reader call and store sites linked to `routines.html`, the byte-checked `INHERIT_TYPE` path and copy (no demo brake declares `:INHERIT_TYPE`; one that did would be labelled unresolved), and the brake loader, copy and lookup linked to their disassembly sections on `routines.html`; no units or physics are claimed |
| `artifacts/dossier/bodies.html` | Offline "Bodies" page from `scripts/body_dossier.py`: each of the 72 demo bodies' declarations as written (long `MASS` and `COLLISION_SPHERE` runs collapsed), where the body loader stores each of the seven field tags and keeps the `MASS`, `COLLISION_SPHERE` and `AEROFOIL` lists, with their dispatch, read and store sites linked to `routines.html`, the byte-checked `INHERIT_TYPE` path and copy, each of the 50 inheriting bodies' effective fields traced to the line they come from, the 15 `DIMENSIONS` declared as `0 0 0` shown as recomputed by `derive_body_dimensions`, and the cars that name each body; no units or physics are claimed |
| `artifacts/dossier/setups.html` | Offline "Setups" page from `scripts/setup_dossier.py`: each of the 55 demo setups' declarations as written, in line order (each `GEARING_ARRAY` row on its own line, the one untagged line kept verbatim and not applied), where the setup loader stores each of the 16 directly stored tags and what the `GEARING_ARRAY`, `MASS`, `AEROFOIL_ANGLES` and `SUSPENSION_NATURAL_LENGTH` handlers write, with their dispatch, reader and store sites linked to `routines.html`, the byte-checked `INHERIT_TYPE` path and copy, and the cars that name each setup; no units, physics or menu meaning are claimed |
| `artifacts/dossier/compare.html` | Offline "Compare records" page from `scripts/record_compare.py`: the 14 demo gearboxes, the 56 demo engines' and 109 demo tyres' effective values, the 12 demo brakes' six stored values (one column per payload offset, so `BRAKE_RADIUS` and `BRAKE_MAX_FORCE` each show their 1st and 2nd value), and the 72 demo bodies' ten effective stored values (`BUMPER_HEIGHT`'s two and `DIMENSIONS`'s three values each get a column; a `DIMENSIONS` declared as `0 0 0` also shows what `derive_body_dimensions` stores, with its float32 bits) with their `MASS`, `COLLISION_SPHERE` and `AEROFOIL` element counts, and the 55 demo setups' 30 effective stored values (one column per payload offset the setup loader stores directly), field by field, each value as written in `GEARDATA.DAT`, `ENGDATA.DAT`, `TYREDATA.DAT`, `BRAKDATA.DAT`, `BODYDATA.DAT` or `CARSETUP.DAT` linked to its declaration row on `gearboxes.html`, `engines.html`, `tyres.html`, `brakes.html`, `bodies.html` or `setups.html` (inherited values marked with their source record) and each field to its store row there, each tyre's five tables to the record they are read from, and, per field, how many distinct values the records hold and which records hold each; values that come through `INDIGO`'s colon-less line are marked with its basis, static instruction evidence |
| `artifacts/dossier/pcg.html` | Offline PCG catalogue from `scripts/pcg_catalogue.py`: every PCG collection and graphic, its header fields, byte spans and decoding status |
| `artifacts/dossier/routines.html` | Offline routine index from `scripts/routine_index.py`: each of the 25 analyst-labelled routines with its signature, Ghidra pseudocode, bounded disassembly and byte-checked sites |
| `artifacts/dossier/questions.html` | Offline "Open questions" page from `scripts/open_questions.py`: for `INDIGO`'s colon-less line, the tyre sound table's first fifteen words and the PCG extra bytes, what was observed, what depends on it, the untested alternatives and what evidence would decide it; for `INDIGO`'s line also the byte-checked static instruction evidence of how the tag reader reads it, and the reading it supports, which the other pages apply on that basis |
| `artifacts/ghidra/` | Complete baseline C, function disassembly, function list and call edges |
| `artifacts/fr3-demo-annotated.gzf` | Portable annotated Ghidra program |
| `artifacts/fr3-analysis-<revision>.zip` | Deterministic reproduction bundle from `scripts/package_analysis.py`: committed source, parsed databases, checked research pages and, when they match the committed verification record, the Ghidra outputs, with a `MANIFEST.json` naming the input build, producer revision, tool versions and the verification levels performed or unavailable, plus `SHA256SUMS` |
| `inputs/` | Original demo archive, installer extraction and verified executable |

`inputs/` and `artifacts/` are ignored by Git. The analysis bundle includes the
reproduction tools, parsed databases and research pages, plus the portable
program and baseline exports when they match the verification record; it
excludes `inputs/` (the demo ZIP, game assets and `fr3.exe`), decoded resources,
`artifacts/pe/`, `artifacts/logs/` and the working project database. Import the `.gzf` into a new
Ghidra 10.3.3 project to browse the annotations. No experimental compiler
specification is needed for this snapshot.

The engine, gearbox and tyre text databases parse from the extracted demo alone,
with no Ghidra tools. Tyre records keep their nested `:SOUND_INFO` entries in
file order. `tyres.json` also lists, under `resolved_tables`, which record's
longitudinal, lateral, vertical-load, camber-thrust and sound tables each tyre
reads through `:INHERIT_TYPE`, following the game's accessors at
`0x00523e50`–`0x00523f10`. Under `table_provenance` it gives, for each of those
tables, the inheritance path, the `TYREDATA.DAT` line the table comes from and
the accessor and record offset the game reads it through; those accessor
reads and their `+0x14` fallbacks are byte-checked in
[`field-evidence.json`](analysis/selected/field-evidence.json). Under
`effective_scalars` it gives, for each inheriting tyre and each scalar tag with
a byte-checked store, the declaration that ends up in the field after the
`INHERIT_TYPE` copy at `0x00524090`, with its source record, line and
inheritance path; fields nobody declares are labelled zero-filled and tags
without a byte-checked store unmapped, with no value
([details](docs/analysis.md#tyre-scalar-inheritance)). Each engine tag's dispatch
compare, payload stores and the `INHERIT_TYPE` copy are byte-checked and mapped
to the C layout ([details](docs/analysis.md#new-finding-engine-stores-and-copy)).
`engines.json` gives each of the 52 inheriting engines its effective fields the
same way, with the `MAX_RPM` each torque table was parsed with and the derived
`+0x2c` and `+0xa4` named but not computed. `INDIGO`'s colon-less
`INHERIT_TYPE DEFAULT_TRACK` line is among them: it is applied on static
instruction evidence only, through a narrow allow-list, and marked with that
basis ([details](docs/analysis.md#engine-inheritance)). The meaning of the sound
table's first fifteen words is unknown.
`cars.json` lists the 55 cars, keeping each repeated `:CAR_PERFORMANCE` and
`:VALID_LIVERY` line. Under `references` it gives the engine, gearbox, front
tyre, back tyre, brake, body and car setup record each car names. The car
loader resolves all seven through lookups whose dispatch, name compare and
stores are byte-checked
([details](docs/analysis.md#new-finding-car-references)); the pages do not show
the setup links yet.
`brakes.json` lists the 12 brakes with each declaration as written. Each brake
tag's dispatch compare, float reads and stores, and the `INHERIT_TYPE` copy at
`0x005209d0`, are byte-checked and mapped to `Fr3BrakeRecord`; the parser
refuses a tag the loader does not store or a value count it does not read. No
units or meaning are claimed for brake values
([details](docs/analysis.md#new-finding-brake-stores)).
`bodies.json` lists the 72 bodies with each declaration as written: repeated
`:MASS` and `:COLLISION_SPHERE` lines in order and each `:AEROFOIL` block with
its nested `:TYPE` and four `:POSITION` lines. The body loader at `0x0051f8d0`
is byte-checked for its whole tag dispatch, the stores of its seven
once-per-record tags (`Fr3BodyRecord`) and the `INHERIT_TYPE` copy at
`0x00520090`, with its "Possibly overwriting" checks; `effective_fields` gives
the 50 inheriting bodies' once-per-record fields with provenance. The `MASS`
and `COLLISION_SPHERE` elements are mapped too (`Fr3BodyMassElement`,
`Fr3BodyCollisionSphere`): `lists` gives each body's elements with every stored
offset, in file and loader order, each `MASS` word's index in the 8-entry table
at `0x00593138`, and `mass_sum`, the record's `+0x44` float32 total of its own
`MASS` lines, derived two ways
([details](docs/analysis.md#new-finding-body-masses-and-collision-spheres)).
So is the `AEROFOIL` element (`Fr3BodyAerofoil`): `lists` gives each body's
aerofoil list with each block's word index in the 14-entry table at
`0x00593158`, its numbers and the offsets they are stored at, in file and loader
order, the float32 the handler's byte-checked arithmetic stores at each
element's `+0x04` to `+0x14` (per x87 precision where they differ), and, for the
50 inheriting bodies, the elements `INHERIT_TYPE`'s copy links, each with the
path it was copied along
([details](docs/analysis.md#new-finding-body-aerofoils)). The routine
`0x005206f0`, which the loader calls for a `DIMENSIONS` declared as `0, 0, 0`,
is byte-checked instruction by instruction, and each of the 15 such bodies'
`DIMENSIONS` carries the three float32 values it stores, computed from the
body's `COLLISION_SPHERE` lines and checked by running the routine's own
instructions at each x87 precision
([details](docs/analysis.md#new-finding-body-derived-dimensions)). No units or meaning
are claimed ([details](docs/analysis.md#new-finding-body-stores)).
`setups.json` lists the 55 car setups in `CARSETUP.DAT` with each declaration as
written, each `:GEARING_ARRAY` block with its count and rows, and the one
untagged line. The setup loader at `0x00524130` is byte-checked for its whole
tag dispatch, the stores of 16 tags (`Fr3SetupRecord`) and the
`INHERIT_TYPE` copy at `0x00524700`. `GEARING_ARRAY`,
`SUSPENSION_NATURAL_LENGTH`, `MASS` and `AEROFOIL_ANGLES` are mapped
instruction by instruction:
`handler_values` gives, per setup, the count's low byte at `+0x14`, each
gearing row's slot (`+0x1c + 4 * (index + 1)`, all 52 demo blocks inside the
ten copied slots), the four natural-length dwords (both values and the
float32 of 1 / each, from an x87 replay decoded from the instruction bytes)
and the six `MASS` dwords (the word's table index at `+0x114`, the first number
at `+0x128`, the second to fourth at `+0x118`..`+0x120` and 0 at `+0x124`; all
54 demo words are `BALLAST`, index 1) and the two `AEROFOIL_ANGLES` values at
`+0x58` and `+0x5c`, each as float32 or integer bits. Each number is the
float32 the ASCII float reader (`0x0042d430`) builds digit by digit, replayed
at each x87 precision control: 121 of the demo's 788 handler numbers read as
one float32 at 24 bits and another at 53 and 64, so they and what is computed
from them carry `by_precision` instead of one value
([details](docs/analysis.md#the-ascii-float-reader-at-each-precision-control)).
`aerofoil_angles` gives,
per setup, the body its name matches and what the handler and the
`INHERIT_TYPE` copy do with it: for its `FRONT_SPOILER` and `REAR_SPOILER`
elements, the value `get_body_aerofoil_value` (`0x005142d0`) reads, whether
the "more than 1" message runs (12 of the demo's kinds), and what
`set_body_aerofoil_value` (`0x00514140`) writes back to the element.
`effective_fields` gives the three inheriting setups' 16 mapped fields and
every byte those four handlers write, with provenance. No
units, physics, gear, angle or front and rear meaning are claimed
([details](docs/analysis.md#new-finding-setup-stores),
[gearing and natural length](docs/analysis.md#new-finding-setup-gearing-and-natural-length-writes),
[aerofoil angles](docs/analysis.md#new-finding-setup-aerofoil-angles)):

```sh
python3 scripts/acquire_demo.py inputs --legacy-demo
python3 scripts/text_database.py inputs/extracted/Program_Executable_Files --output artifacts/text-databases
```

`scripts/build_research.py` builds every research page in one step, after
`acquire_demo.py`. It parses the text databases into a temporary directory,
writes the car, tyre, engine, gearbox, brake, body, compare records, PCG, routines and open questions pages described below plus an "Explore
findings" entrance page, `index.html`, into `artifacts/research/`, and copies the
committed `analysis/` files the pages link to into `artifacts/research/evidence/`,
so the directory is self-contained. Every page carries the browser preview's
rights-holder notice before its content and a link bar to the other pages. The
script then checks the directory and exits non-zero if a page is missing, lacks
the notice, has a `<script>` or an external resource, or has a local link that
does not resolve inside it (see
[the analysis notes](docs/analysis.md#research-directory)):

```sh
python3 scripts/acquire_demo.py inputs --legacy-demo
python3 scripts/build_research.py
```

`scripts/package_research.py` then packages that directory as a deterministic,
citable ZIP, `artifacts/fr3-research-<short revision>.zip`, with a
`MANIFEST.json` and a `SHA256SUMS` file. It re-checks the directory first and
records only the checks it ran (see
[the analysis notes](docs/analysis.md#research-packet)):

```sh
python3 scripts/package_research.py
```

In the research directory the engine, gearbox, tyre and brake pages also list, in each
record's "Used by cars" block, the cars whose `CARDATA.DAT` reference names that
record directly (front and back tyre apart), each linked to `cars.html` with
the car loader's row for the tag and the reference's basis; a parent that only
other records inherit from says it is not named by any car. The Compare
records page adds a "Used by cars" count column to its three matrices, linked
to those blocks (see
[the analysis notes](docs/analysis.md#research-directory)).

The per-page commands below still work on their own and write to
`artifacts/dossier/`, without the entrance page, a nav link to it, or the
"Used by cars" blocks and column.

`scripts/car_page.py`, run after `text_database.py`, builds
`artifacts/dossier/cars.html`, the "Cars" page. It gives each car a section,
`#car-<name>`, with the engine, gearbox and front and back tyre it references,
each linked to that record's section on the engine, gearbox or tyre page and
labelled with its basis from `cars.json`, and every declaration as written in
`CARDATA.DAT`, the repeated `CAR_PERFORMANCE` lines in file order. A table,
`#car-store-<TAG>` per row, shows how the car loader resolves each reference:
the tag ID, the compares that select its handler, the name read, the lookup and
the payload offset it stores at, each byte-checked site linked to
`routines.html`. No units or menu meaning are claimed for any value. It exits
non-zero when `cars.json` no longer matches `CARDATA.DAT` or what
`text_database.py` resolves, a reference dangles, or, for the demo's file, the
55 cars and their referenced record counts change (see
[the analysis notes](docs/analysis.md#cars-page)):

```sh
python3 scripts/car_page.py
```

`scripts/tyre_dossier.py` turns `tyres.json`, `field-evidence.json` and
`pe-metadata.json` into one static page, `artifacts/dossier/tyres.html`, with no
JavaScript or external resources. Each "Why?" trail links its accessor and
byte-checked sites, and the page links the tyre loader and scalar copy, to
their sections on `routines.html`, with the labels read from
`analysis/annotated/status.json`. A "Where each field is stored" table gives each
mapped scalar tag's offsets and its byte-checked store, scale and copy sites
(`tyre-store-<TAG>` rows, which `compare.html` links). It needs only the standard library and
refuses to write the page when the inputs disagree or a linked routine is
missing or renamed in `status.json`; see
[the analysis notes](docs/analysis.md#tyre-dossier). The page holds game data,
so it stays under the ignored `artifacts/`:

```sh
python3 scripts/tyre_dossier.py
```

`scripts/record_dossier.py` does the same for `engines.json` and
`gearboxes.json`, writing `engines.html` and `gearboxes.html` next to the tyre
page. They show each record's declarations as written, each inheriting engine's
effective fields traced to the record and line they come from with their
byte-checked store sites, where the gearbox loader stores each of the nine
gearbox fields with its compare and store sites, and link the database's load and copy routines to
`routines.html`; the colon-less `INDIGO` line is applied on static instruction
evidence and labelled so, and gearbox inheritance and the units of the values
stay unresolved (see
[the analysis notes](docs/analysis.md#engine-and-gearbox-dossier)):

```sh
python3 scripts/record_dossier.py
```

`scripts/brake_dossier.py` writes `brakes.html` from `brakes.json`, the
"Brakes" page: each of the 12 demo brakes' declarations as written, and a
"Where each field is stored" table, one `brake-store-<TAG>` row per brake tag
in payload offset order with its dispatch compare, float reader calls and
stores, each linked to its byte-checked site on `routines.html`. It gives the
byte-checked `INHERIT_TYPE` path and copy, and says from the data whether any
brake declares `:INHERIT_TYPE` (none in the demo does; one that did would be
labelled unresolved). The brake loader, copy and lookup are exported `.asm`
files but not annotated routines, so it links their disassembly sections
(`routines.html#asm-load_brake_database` and the like) and refuses to write the
page when one of those files is missing. Values are shown as declared, with no
units or physics (see
[the analysis notes](docs/analysis.md#brake-dossier)):

```sh
python3 scripts/brake_dossier.py
```

`scripts/body_dossier.py` writes `bodies.html` from `bodies.json`, the
"Bodies" page: each of the 72 demo bodies' declarations as written, in line
order (runs of `MASS` and `COLLISION_SPHERE` lines collapsed), a "Where each
field is stored" table with one `body-store-<TAG>` row per field tag, and a
"Where each list is stored" table with one `body-list-<TAG>` row each for
`MASS`, `COLLISION_SPHERE` and `AEROFOIL`, every site linked to
`routines.html`. It gives the byte-checked `INHERIT_TYPE` path and copy, an
"Effective fields" table for each of the 50 inheriting bodies (each value
traced to its own line or the parent line it is copied from, with the
declarations the copy overwrote or kept), and labels the 15 `DIMENSIONS`
declared as `0 0 0` with the values `derive_body_dimensions` stores instead.
It recomputes `effective_fields` and `lists` from the records and refuses any
difference, so it adds no new claim; values carry no units or physics (see
[the analysis notes](docs/analysis.md#body-dossier)):

```sh
python3 scripts/body_dossier.py
```

`scripts/setup_dossier.py` writes `setups.html` from `setups.json`, the
"Setups" page: each of the 55 demo setups' declarations exactly as written,
commas included, in line order, each `GEARING_ARRAY` row on its own line, and
a "Where each field is stored" section with one `setup-store-<TAG>` row per
directly stored tag and per mapped handler (`GEARING_ARRAY`, `MASS`,
`AEROFOIL_ANGLES`, `SUSPENSION_NATURAL_LENGTH`), every site linked to
`routines.html`. It gives the byte-checked `INHERIT_TYPE` path and copy and
labels the three inheriting setups unresolved, with only their own
declarations shown. In the research directory each setup lists the cars whose
`CAR_SETUP_TYPE` names it, and each car on `cars.html` links its setup here.
Values carry no units or physics (see
[the analysis notes](docs/analysis.md#setup-dossier)):

```sh
python3 scripts/setup_dossier.py
```

`scripts/record_compare.py` writes `compare.html` beside them, the "Compare
records" page. It lines up the 14 gearboxes field by field: one row per
gearbox, one column per mapped tag in payload offset order, each value exactly
as written in `GEARDATA.DAT` and linked to its declaration row on
`gearboxes.html`, each column header linked to that tag's row in the gearbox
page's "Where each field is stored" table. A second table gives, per tag, the
distinct values and the gearboxes that declare each, floats grouped by number
and enum words by the exact word. It claims no units or meanings, and refuses
to write the page when a gearbox lacks a mapped tag, declares an unmapped tag,
`:INHERIT_TYPE` or an untagged line, or declares anything but one inline value.
Engine and tyre sections follow, with each record's effective values: a tyre
row holds its nine scalar fields, then the record each of its five tables is
read from, linked to its rows on `tyres.html`; for the demo's `TYREDATA.DAT` the
counts must equal `TYRE_SCALAR_COUNTS` and `TYRE_TABLE_SOURCES`. A brake
section closes the page: one row per brake and one column per payload offset
the brake loader stores (`+0x14` to `+0x30`, six in all), each value as written
in `BRAKDATA.DAT` linked to its row on `brakes.html`, with the same "What
differs" table; it refuses a brake that inherits, has an untagged line, or
declares other than the mapped tags with one number per stored offset. A body
section follows: the 72 bodies' effective values, one column per
payload offset a body tag reads a value into (`+0x00` to `+0x5c`, ten in all),
each value as written in `BODYDATA.DAT` linked to its row on `bodies.html`,
inherited values marked with their source record, a `DIMENSIONS` declared as
`0 0 0` shown with the values `derive_body_dimensions` stores, then each body's
`MASS`, `COLLISION_SPHERE` and `AEROFOIL` element counts; for the demo's
`BODYDATA.DAT` the inheriting bodies' counts must equal `BODY_FIELD_COUNTS`. A
setup section ends it: the 55 setups' effective values, one column per payload
offset the setup loader stores directly (`+0x18` to `+0x110`, 30 in all), each
value as written in `CARSETUP.DAT` linked to its row on `setups.html`, inherited
values marked with their source record, and the same "What differs" table (see
[the analysis notes](docs/analysis.md#compare-records)):

```sh
python3 scripts/record_compare.py
```

`scripts/pcg_catalogue.py` builds `artifacts/dossier/pcg.html` from the
committed `analysis/` files alone, so it needs no demo. It lists every PCG
collection and graphic with its header fields, byte spans and decoding status;
no pixel data is decoded, and header words other than width, height and
declared payload stay unlabelled (see
[the analysis notes](docs/analysis.md#pcg-catalogue)):

```sh
python3 scripts/pcg_catalogue.py
```

`scripts/routine_index.py` builds `artifacts/dossier/routines.html` from the
committed `analysis/annotated/` and `analysis/selected/` files alone, so it also
needs no demo. It gives each of the 25 annotated routines a section with its
analyst label, signature, register storage, pseudocode, the disassembly files
whose span holds its entry and the byte-checked sites in them; every label is
analyst-assigned, not an original symbol (see
[the analysis notes](docs/analysis.md#routine-index)):

```sh
python3 scripts/routine_index.py
```

`scripts/open_questions.py`, run after `text_database.py`, builds
`artifacts/dossier/questions.html`, the "Open questions" page. It gives three
findings no run has settled their own section: the colon-less
`INHERIT_TYPE DEFAULT_TRACK` line in `INDIGO` (`#indigo`), the tyre sound
table's leading words (`#sound-words`) and the extra bytes after `_loadbar` and
`_loadbr2` (`#pcg-extra-bytes`). Each section shows what was observed, read
from the parsed databases and committed `analysis/` files at build time, where
the other pages depend on it, the alternatives the observations leave open
(each labelled untested) and what evidence would decide it. For `INDIGO`'s line
it also lists the byte-checked instruction evidence of how the engine loader's
tag reader reads it, each site linked to `routines.html`, and states the
reading it supports, labelled static instruction evidence, which the engine data
and the other pages apply on that basis; nothing has been run. It exits non-zero
when its inputs no longer show the question, or when that evidence no longer
supports the line `engines.json` applies
(see [the analysis notes](docs/analysis.md#open-questions)):

```sh
python3 scripts/open_questions.py
```

## Validate without rebuilding

`scripts/verify_findings.py` runs at one of three levels. Two of them need only
the acquired demo and the pinned `scripts/requirements.txt`, not Ghidra:

```sh
python3 scripts/acquire_demo.py inputs --legacy-demo
python3 scripts/verify_findings.py . --level data
python3 scripts/verify_findings.py . --level instructions
```

| Level | Needs | Proves |
| --- | --- | --- |
| `data` | `inputs/` from `acquire_demo.py` | The archive's SHA-256 and the mirror's MD5, the `fr3.exe` identity, every file in `analysis/demo-file-manifest.json`, the tag registry in `analysis/tags.json`, every compressed resource in `analysis/unpacked-manifest.json`, every PCG index and its two trailing-byte exceptions, the engine, gearbox, tyre, car, brake and body text-database checks and the tyre table dimensions |
| `instructions` | `inputs/fr3.exe` | The PE build metadata and import counts, all 2,671 `field-evidence.json` sites (2,611 instructions, 60 data) byte-checked against `fr3.exe`, and `analysis/selected/` matching, byte for byte, a fresh `extract_selected.py` export written to a temporary directory |
| `full` (default) | both of the above, plus the Ghidra outputs from `scripts/run_analysis.py` and `gcc` | Everything above, plus the Ghidra baseline and C export counts, the 25 annotated exports, the fresh snapshot import and the C layout assertions; only this level rewrites `analysis/verification.json` |

`data` and `instructions` never write to the checkout. A level whose inputs are
missing says which files it needs and how to get them, and exits with code 3; a
failed check names the check and the file or site, and exits with code 1.
`--report PATH` writes a JSON record of the run: the level and result, the
checkout's commit and whether it had uncommitted changes, the archive and
executable SHA-256 the run verified, the Python, pefile and capstone versions,
each check performed with its counts, and the levels not performed.

With the full toolchain:

```sh
"${FR3_TOOLS:-${XDG_DATA_HOME:-$HOME/.local/share}/fr3-tools}"/venv/bin/python -m unittest discover -s tests -v
"${FR3_TOOLS:-${XDG_DATA_HOME:-$HOME/.local/share}/fr3-tools}"/venv/bin/python scripts/verify_findings.py .
```

The synthetic tests also run without the analysis toolchain, using any Python 3.12+
with the pinned `scripts/requirements.txt` installed:

```sh
python3 -m unittest discover -s tests -v
```

CI runs them, after a `compileall` syntax check, on every pull request and push to main
(`.github/workflows/tests.yml`). They use synthetic fixtures and test corruption,
output limits, truncation, trailing data and overlapping PCG payloads, as well as
the PE virtual-address reader, file identity checks and tool-path resolution. They also cover
the strict engine, gearbox and tyre text-database parser: its accepted grammar and each
rejected construct, tyre table inheritance resolution, and tyre scalar inheritance: a declaration before
`INHERIT_TYPE` being overwritten, an override after it, multi-level chains, zero-filled and unmapped fields, the
store table agreeing with `field-evidence.json`, and the independent derivation catching a planted mismatch.
Engine inheritance gets the same synthetic cases plus a depth-3 chain overriding one field, a child's own
`TORQUE_ARRAY` replacing the parent's whole table, torque tables parsed with an inherited or zero-filled
`MAX_RPM`, the derived `+0x2c` and `+0xa4` origins, both readings of a colon-less `INHERIT_TYPE` line, and the
checker refusing a tampered entry. The allow-list tests check that `INDIGO`'s line 1410 is applied with
`colon: false` and its basis while a line that is not allow-listed is not, and that a listed line with another
line number or tokens, a record that also has `:INHERIT_TYPE`, or a missing evidence site refuses the build. The engine and gearbox store maps are checked against the committed evidence,
the C header and an emulation of each loader's compare tree, and the gearbox checks catch a wrong tag ID, a
missing site, a gearbox tag with no mapping, a copied offset nothing stores or a stored offset the copy misses,
and an offset or width that disagrees with the header. They
check the tyre dossier's anchors and links, its address-matched evidence trails, its effective scalar rows, its
escaping and each input disagreement it refuses, and the engine and gearbox
dossiers' anchors, effective-field and derived rows, unresolved labels, escaping and the malformed inputs they
refuse, including effective fields that disagree with the records and linked sites missing from
`field-evidence.json`. The PCG catalogue tests run the script on the committed `analysis/` files and check every input disagreement it refuses. The routine index tests check its sections, escaping and site placement on synthetic routines, run it on the committed files, and check each refusal: `selected.c` and `status.json` disagreeing, a malformed `.asm` span header, and a site that would be dropped or shown twice. The open questions tests check the page's three anchored sections and their four parts, that observed values follow synthetic inputs, that every reading is labelled untested, escaping, the engine, tyre and PCG pages' links to each question, and each refusal: `INDIGO` missing or without exactly one `INHERIT_TYPE DEFAULT_TRACK` line, the sound table's allocation or `+0x54` store missing from `field-evidence.json`, the tyre loader's table stores changed, and extra bytes on any graphics but `_loadbar` and `_loadbr2` at 1,024 bytes each. They also check that the `#indigo` instruction evidence links every site of every gap to `routines.html` and states the static reading on the committed evidence, and that the page is refused, naming the open gap, when any one site is missing, the tag path calls the colon search, the loader no longer reaches the ASCII tag reader, the dispatch ID or registry entry disagrees with the lookup over `tags.json`, or `tags.json` lacks `INHERIT_TYPE`; and that the lookup finds each searched registry entry at its own ID, ignoring case, and never a name with a colon. The compare records tests build the page from a synthetic `GEARDATA.DAT` and check the matrix's row order, its columns in payload offset order with their offset, width and read kind, each cell's written value and declaration link, that every `gearboxes.html` link names an id on a gearbox page built from the same file, the "What differs" grouping (`0.2` and `0.20`, `1` and `1.0` as one number, `TORSON` and `torson` as two words), and each refusal: a missing or unmapped tag, `:INHERIT_TYPE`, an untagged line, rows or several values, a float tag that is not a number, and a `GEARDATA.DAT` that does not match `gearboxes.json`. Its brake tests check the brake matrix's rows, its six columns in payload offset order with each value's position, offset and width, each value as written (`0000.0`, `5` and `5.0` kept apart) and its declaration link, that every `brakes.html` link names an id on a brake page built from the same file, that "What differs" groups by number, that the other sections do not change with the brakes, and each brake refusal: `:INHERIT_TYPE`, an untagged line, a missing or unmapped tag, rows or the wrong value count, a value that is not a number, a token that disagrees with `brakes.json` and a `BRAKDATA.DAT` that does not match it. Its tyre tests check the tyre matrix's rows and its scalar then table columns, written values and their declaration links, multi-step paths, a zero-filled cell, unmapped and overwritten declarations listed without a column, written-form grouping in "What differs", that every `tyres.html` and `routines.html` link names an id on a tyre page built from the same file, the counts check being skipped for a non-demo `TYREDATA.DAT`, and each tyre refusal. Its body tests check the body matrix's rows with each inheriting body's parent and effective-fields link, its ten value columns in payload offset order then three list-count columns, each effective value as written with its source and path (`0.42`, `0.420` and an inherited `0.4200` kept apart in the cells and grouped as one number in "What differs"), zero-filled cells, recomputed `DIMENSIONS` values with their float32 bits as the body page shows them, the overwritten declarations and warnings under the matrix, that every `bodies.html` link names an id on a body page built from the same file, that the other sections do not change with the bodies, the counts check applying only to the demo's `BODYDATA.DAT`, and each body refusal; the tyre dossier tests check its "Where each field is stored" rows against `TYRE_SCALAR_STORES` and the byte-checked sites. The body dossier tests build the page from a synthetic `BODYDATA.DAT` and check its declaration rows and collapsed runs, the written tokens, its store and list rows and every site they link, the inheritance paragraph, a copied, a kept, an overwritten and a recomputed `DIMENSIONS` effective field, the copied `AEROFOIL` list, the "Used by cars" block, and each refusal: duplicate names, an `:INHERIT_TYPE` that names no earlier body, malformed records, `effective_fields` or `lists` that disagree with the records, a missing linked site or routine file, and a `BODYDATA.DAT` that does not match `bodies.json`. The reverse-index tests check `car_usage()` against the forward references (cars in file order, front and back apart, one link per car per tag, no parent counted through its children, each reference's basis) and that `check_car_usage()` refuses a dropped, duplicated, moved or relabelled entry; that the engine, gearbox and tyre pages' "Used by cars" blocks and the Compare records page's count columns follow a synthetic index, with `0` and "Not named by any car" for unnamed records and *declared by name* when the loader evidence does not check; that each generator writes the same page as before without car data; and that an index naming an unknown record is refused. The research-directory tests build it from fixture game files, check its pages, notice, links and copied evidence, that every tyre, engine and gearbox link into `routines.html` names a section or site row there and that a renamed linked routine refuses the build, check each record's "Used by cars" block and the compare page's counts on the fixture cars, *declared by name* on the record pages when the back tyre's loader store is missing from `field-evidence.json`, and check that the verifier rejects a missing page or notice, a broken local link (including a record page's link to a missing `routines.html` or `cars.html` fragment), an external resource, a `<script>` and a file the build does not write. The research-packet tests package a fixture research directory, check its folder, `MANIFEST.json` and `SHA256SUMS` (with `sha256sum -c` where installed) and that two runs give byte-identical ZIPs, and check that a missing directory, a page without the notice, an extra file, changed evidence, evidence copied from an uncommitted `analysis/` edit and a directory or symlink destination are refused with nothing written. The site-verifier packet tests lay a fixture packet beside a published `research/` and check that a missing linked packet, one absent from the site's `SHA256SUMS`, one built at another revision, one whose page differs from `research/`, and one with an extra or missing file are each refused with a specific message, and that a site with neither a packet nor a link to one still passes. The release-tag tests check that a tag must be exactly `v` + `VERSION` (a mismatch, a missing `v` and a branch or pull-request ref are refused, naming both values), that every `builds.json` entry must name the tagged commit from a clean checkout, the draft's title, pre-release flag, notes and exact four assets from a synthetic `builds.json`, that a tag which already has a release is refused before anything is created, that `--dry-run` runs nothing, and that only `releases.yml`'s draft job can write and nothing in it publishes or pushes. The verification-level tests check that `full` runs exactly the `data` and `instructions` checks plus the Ghidra checks, in order, that each level runs only its own checks and that the demo levels write nothing under `analysis/`, that a missing demo, Ghidra output or `gcc` makes the level unavailable with a message naming `acquire_demo.py`, `run_analysis.py` or `gcc` and exit code 3 before any check runs, that a failing check stops the level and is named, the `--report` contents, and the `analysis/selected/` comparison on synthetic directories (a match, a changed line, changed evidence bytes, a truncated, missing or extra file). For demo acquisition they cover, without network access, the
download-link filter, HTTPS-only fetches and redirects, the 12-URL cap, identity-checked
archive writes and ZIP extraction safety (unsafe paths, symlinks, size limit, existing
files). The separate verification command checks the actual demo,
all 773 game-file hashes, tag pointers, decoded resource hashes, PCG indexes,
parsed text-database counts, instruction sites, decompiler counts and C layout
assertions. Synthetic tests alone do not validate game behavior.

The browser launcher (`web/site.js`) and runtime bridge (`web/runtime-bridge.js`)
have their own tests. They load the real files into Node's `vm` with stand-in
browser and Boxedwine globals, need Node 22+ and no `npm install` or network, and
also run in CI:

```sh
node --test "tests/js/*.test.mjs"
```

Lint the scripts and tests with the hash-pinned ruff and the repository's `ruff.toml`;
CI also runs this lint step on every pull request and push to main:

```sh
python3 -m pip install --require-hashes -r scripts/requirements-lint.txt
ruff check scripts tests
```
