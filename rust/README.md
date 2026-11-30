# Rust rewrite (`rust/`)

This Cargo workspace is the start of a complete Rust rewrite of the Ford Racing 3 Shuffle engine. It sits next to
the TypeScript + WebGL2 engine in `engine/` and is ported from it bottom-up, one crate at a time:

1. `fr3-vfs`: game file lookup and FR3 resource unpacking (done)
2. `fr3-formats`: file format parsers (started: `textures.DXT` archives, see below)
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
cargo check -p fr3-formats --target wasm32-unknown-unknown --locked
```

## `fr3-formats`

The `dxt` module ports `engine/src/formats/dxt.ts`. `parse_textures_dxt` reads a `textures.DXT` archive's three
palette groups and its texture records (references, and textures with their mip chains), borrowing from the input,
with the TypeScript parser's edge cases: records missing flag `0x10` that store uncompressed pixels (DTOWN3F/R
`SHADOW_HDR`), valid records past the declared count (CAPRI_78/85/87), and a stale name byte count. The decoders
turn DXT1, DXT3, 24-bit RGB and 32-bit RGB + inverted alpha mips into RGBA8, rounding as TypeScript does.
Malformed input is an `Err`, never a panic.

Other formats (XBX, BININFO, 3dobjdb, PCG, SPC, fonts, TLATE, UI scripts, text databases) are later slices.

## Corpus tests

Each crate's corpus test compares what it reads from `game/` with what the TypeScript engine reads: `fr3-vfs`'s
covers every file, `fr3-formats`'s parses and decodes all 462 `*.DXT` archives, comparing every record, raw mip
payload and decoded RGBA mip. They need oracles written by the TypeScript engine, and skip themselves without
them (outside CI):

```sh
npm --prefix engine ci
npx --prefix engine tsx engine/scripts/rust-oracle.ts > /tmp/rust-oracle.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-dxt.ts > /tmp/rust-oracle-dxt.jsonl
cd rust && FR3_TS_ORACLE=/tmp/rust-oracle.jsonl FR3_TS_DXT_ORACLE=/tmp/rust-oracle-dxt.jsonl \
  cargo test --workspace --release --locked -- --nocapture
```

CI runs all of this in the `rust` job of `.github/workflows/tests.yml`.

## Not research evidence

This is a reimplementation, not a recovery of the original code. Nothing here is evidence about how `fr3.exe`
works, and it is not an input to `scripts/build_research.py` or the research edition.
