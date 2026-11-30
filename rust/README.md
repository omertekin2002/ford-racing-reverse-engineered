# Rust rewrite (`rust/`)

This Cargo workspace is the start of a complete Rust rewrite of the Ford Racing 3 Shuffle engine. It sits next to
the TypeScript + WebGL2 engine in `engine/` and is ported from it bottom-up, one crate at a time:

1. `fr3-vfs`: game file lookup and FR3 resource unpacking (done)
2. `fr3-formats`: file format parsers, starting with DXT
3. physics and simulation
4. rendering
5. the app and its web build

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
```

`fr3-vfs`'s corpus test compares every file in `game/` with what the TypeScript engine reads. It needs an oracle
written by the TypeScript engine, and skips itself without one (outside CI):

```sh
npm --prefix engine ci
npx --prefix engine tsx engine/scripts/rust-oracle.ts > /tmp/rust-oracle.jsonl
cd rust && FR3_TS_ORACLE=/tmp/rust-oracle.jsonl cargo test --workspace --release --locked -- --nocapture
```

CI runs all of this in the `rust` job of `.github/workflows/tests.yml`.

## Not research evidence

This is a reimplementation, not a recovery of the original code. Nothing here is evidence about how `fr3.exe`
works, and it is not an input to `scripts/build_research.py` or the research edition.
