#!/usr/bin/env bash
# Builds the browser version into OUT (default: rust/target/fr3-play-web): the wasm module with its JavaScript glue
# (wasm-bindgen-cli, the version of the wasm-bindgen crate in Cargo.lock), the page, the sound mixer for the audio
# worklet, and the packs of the game's files (`fr3-play packs`). Serve OUT over HTTP and open index.html.
#
#   crates/fr3-play/web/build.sh [GAME_DIR] [OUT] [--level 19] [--only JAPBF,COBRA,...]
#
# The wasm is built with the `dist` profile (fat LTO, one codegen unit) at opt-level 3, then run through wasm-opt
# (binaryen, `cargo install wasm-opt`) when it is on PATH. FR3_WASM_OPT_LEVEL overrides the opt-level;
# FR3_SKIP_WASM_OPT=1 skips wasm-opt.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
rust="$(cd "$here/../../.." && pwd)"
game="${1:-$rust/../game}"
out="${2:-$rust/target/fr3-play-web}"
shift $(( $# > 2 ? 2 : $# ))
mkdir -p "$out"
cd "$rust"
# Strip nothing here: wasm-bindgen reads the target_features section and drops the debug sections itself.
CARGO_PROFILE_DIST_OPT_LEVEL="${FR3_WASM_OPT_LEVEL:-3}" CARGO_PROFILE_DIST_STRIP=false \
  cargo build --profile dist --locked -p fr3-play -p fr3-audio-worklet --lib --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir "$out" target/wasm32-unknown-unknown/dist/fr3_play.wasm
# A bare module without imports or glue: device-worklet.js runs it on the rendering thread of the sound.
cp target/wasm32-unknown-unknown/dist/fr3_audio_worklet.wasm "$out/"
if [ "${FR3_SKIP_WASM_OPT:-0}" != 1 ] && command -v wasm-opt >/dev/null; then
  # The features Rust's wasm32-unknown-unknown target enables by default, so wasm-opt keeps the code it emits.
  for wasm in fr3_play_bg.wasm fr3_audio_worklet.wasm; do
    wasm-opt -O2 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
      --enable-reference-types --enable-multivalue --strip-debug --strip-producers "$out/$wasm" -o "$out/$wasm"
  done
else
  echo "wasm-opt not run (install it with: cargo install wasm-opt --locked)" >&2
fi
cargo run --profile dist --locked -p fr3-play -- packs --game "$game" --out "$out" "$@"
cp "$here/index.html" "$rust/crates/fr3-audio-worklet/web/device_output.js" \
  "$rust/crates/fr3-audio-worklet/web/device-worklet.js" "$out/"
du -sh "$out"
echo "Built $out"
