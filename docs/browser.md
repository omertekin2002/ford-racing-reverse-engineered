# Browser preview and GitHub Pages (Ford Racing 3 Shuffle)

This static site runs the independent TypeScript + WebGL2 engine (`engine/`)
against the **Ford Racing 3 Shuffle** game files in `game/` (4,446 files,
148 cars, 125 tracks). Boxedwine is not built for Shuffle.
[Race modes](game-modes.md) lists the modes it plays (Racing, Boost,
Elimination, Racing Line, Overtake and Drafting), the Shuffle Competition cups built from them, and
the rules it chose for both.

## How assets are loaded

- **On-demand HTTP VFS (default):** `scripts/build_web.py` stages `game/`
  under `runtime/game/` and writes `runtime/game-manifest.json`. `web/native.html`
  mounts `HttpVfs` against `runtime/game-manifest.json`, fetching only the
  databases, UI assets, and selected cars/tracks on demand. Before the title
  screen it fetches only that screen's art; the other menus' art loads in the
  background once the title is up (see
  [the load numbers](performance.md#before-and-after-lazy-loading-menu-art)).
- **ZIP fallback (optional):** pass `--zip` to `scripts/build_web.py` to also
  package `runtime/fr3.zip`. Open `native.html?zip=runtime/fr3.zip` to load
  through `ZipVfs`.

## Build locally

Requires Node 22+ and Python 3.12+ (no Emscripten, Unshield, or Boxedwine tools):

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

Omit `--symlink-game` when building a self-contained static copy for upload or
deployment. Open `http://localhost:8000/` in a desktop browser with WebGL2 and
keyboard input.

## Research edition on the same site

GitHub Pages carries both the Shuffle WebGL2 build and the research edition
(`research/` and `downloads/fr3-research-latest.zip`), which documents the
**2004 PC demo's** files, not Shuffle's. The landing page links both. A local
Shuffle-only build leaves those links unbuilt and `verify_web.py` says so; to
build the whole Pages site, as `.github/workflows/pages.yml` does, acquire the
demo (needs `unshield` and `scripts/requirements.txt`) and build the research
pages before `build_web.py`, so its `SHA256SUMS` covers them:

```sh
python3 scripts/acquire_demo.py inputs --legacy-demo
python3 scripts/verify_findings.py . --level instructions
python3 scripts/build_research.py --output artifacts/web/research
SOURCE_DATE_EPOCH="$(git log -1 --format=%ct)" python3 scripts/package_research.py \
  --research artifacts/web/research --output artifacts/web/downloads/fr3-research-latest.zip
python3 scripts/build_web.py --game game --output artifacts/web
python3 scripts/verify_web.py --require-research artifacts/web
```

`--require-research` fails unless `research/index.html` and the packet exist
and `index.html` links to both; Pages uses it so a workflow edit cannot drop
the research edition silently.

## Tests

```sh
node --test "tests/js/*.test.mjs"
npm --prefix engine test
python3 -m unittest discover -s tests -v
```

## Rights-holder notice

Both `web/index.html` and `web/native.html` carry `#rights-notice` crediting
`Ford Racing 3 © 2004 Empire Interactive Europe Ltd.` and linking to
[Ford Racing 3 Shuffle](https://github.com/ZippyZolton/Ford-Racing-3-Shuffle)
and the [repository's issues](https://github.com/omertekin2002/ford-racing-reverse-engineered/issues).
`scripts/verify_web.py` fails the build if the notice, credit, or either link is
missing or obscured by the loading overlay.
