#!/usr/bin/env bash
# Builds the browser version of the Rust build into OUT (default: rust/target/fr3-play-web): the wasm module and its
# JavaScript glue (wasm-bindgen-cli, the same version as the wasm-bindgen crate in Cargo.lock), this page, and a pack
# set from the game directory (see `fr3-play packs`): base.pak, which the page loads first, and a pack per track and
# car, which it fetches when a race needs them. Serve OUT over HTTP and open index.html.
#
#   crates/fr3-play/web/build.sh [GAME_DIR] [OUT] [--tracks ENGAF,ICEAF|all] [--cars FORD_GT,RS200|all]
#
# The wasm is built with the `dist` profile (fat LTO, one codegen unit) at opt-level "s", then run through wasm-opt
# (binaryen, `cargo install wasm-opt`) when it is on PATH: 5.8 MB becomes about 3.1 MB (1.27 MB gzipped).
# FR3_WASM_OPT_LEVEL overrides the opt-level; FR3_SKIP_WASM_OPT=1 skips wasm-opt.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
rust="$(cd "$here/../../.." && pwd)"
game="${1:-$rust/../game}"
out="${2:-$rust/target/fr3-play-web}"
shift $(( $# > 2 ? 2 : $# ))
mkdir -p "$out"
cd "$rust"
# Strip nothing here: wasm-bindgen reads the target_features section and drops the debug sections itself.
CARGO_PROFILE_DIST_OPT_LEVEL="${FR3_WASM_OPT_LEVEL:-s}" CARGO_PROFILE_DIST_STRIP=false \
  cargo build --profile dist --locked -p fr3-play --lib --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir "$out" target/wasm32-unknown-unknown/dist/fr3_play.wasm
if [ "${FR3_SKIP_WASM_OPT:-0}" != 1 ] && command -v wasm-opt >/dev/null; then
  # The features Rust's wasm32-unknown-unknown target enables by default, so wasm-opt keeps the code it emits.
  wasm-opt -Os --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
    --enable-reference-types --enable-multivalue "$out/fr3_play_bg.wasm" -o "$out/fr3_play_bg.wasm"
else
  echo "wasm-opt not run (install it with: cargo install wasm-opt --locked)" >&2
fi
cargo run --profile dist --locked -p fr3-play -- packs --game "$game" --out "$out" "$@"
cp "$here/index.html" "$out/"
ls -l "$out"
echo "Built $out"
