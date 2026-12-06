#!/usr/bin/env bash
# Builds the browser version of the Rust build into OUT (default: rust/target/fr3-play-web): the wasm module and its
# JavaScript glue (wasm-bindgen-cli, the same version as the wasm-bindgen crate in Cargo.lock), this page, and
# race.pak with the files one race reads from the game directory. Serve OUT over HTTP and open index.html.
#
#   crates/fr3-play/web/build.sh [GAME_DIR] [OUT] [--track ENGAF] [--car FORD_GT]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
rust="$(cd "$here/../../.." && pwd)"
game="${1:-$rust/../game}"
out="${2:-$rust/target/fr3-play-web}"
shift $(( $# > 2 ? 2 : $# ))
mkdir -p "$out"
cd "$rust"
cargo build --release --locked -p fr3-play --lib --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir "$out" target/wasm32-unknown-unknown/release/fr3_play.wasm
cargo run --release --locked -p fr3-play -- pack --game "$game" --out "$out/race.pak" "$@"
cp "$here/index.html" "$out/"
echo "Built $out"
