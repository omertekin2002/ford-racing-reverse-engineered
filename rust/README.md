# Rust rewrite (`rust/`)

This Cargo workspace is the start of a complete Rust rewrite of the Ford Racing 3 Shuffle engine. It sits next to
the TypeScript + WebGL2 engine in `engine/` and is ported from it bottom-up, one crate at a time:

1. `fr3-vfs`: game file lookup and FR3 resource unpacking (done)
2. `fr3-formats`: file format parsers (started: `textures.DXT` archives and XBX meshes, see below)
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

Other formats (BININFO, 3dobjdb, PCG, SPC, fonts, TLATE, UI scripts, text databases) are later slices.

## Corpus tests

Each crate's corpus test compares what it reads from `game/` with what the TypeScript engine reads: `fr3-vfs`'s
covers every file, `fr3-formats`'s parses and decodes all 462 `*.DXT` archives, comparing every record, raw mip
payload and decoded RGBA mip, and parses all 462 `3dobjs.XBX`/`3dobjsp.XBX` pairs (plus the lone
`3ddata/cars/mach1a/3dobjs1.xbx`), comparing every slot's header fields and every part's descriptor and hashed
strips, triangles and vertex streams. They need oracles written by the TypeScript engine, and skip themselves without
them (outside CI):

```sh
npm --prefix engine ci
npx --prefix engine tsx engine/scripts/rust-oracle.ts > /tmp/rust-oracle.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-dxt.ts > /tmp/rust-oracle-dxt.jsonl
npx --prefix engine tsx engine/scripts/rust-oracle-xbx.ts > /tmp/rust-oracle-xbx.jsonl
cd rust && FR3_TS_ORACLE=/tmp/rust-oracle.jsonl FR3_TS_DXT_ORACLE=/tmp/rust-oracle-dxt.jsonl \
  FR3_TS_XBX_ORACLE=/tmp/rust-oracle-xbx.jsonl cargo test --workspace --release --locked -- --nocapture
```

CI runs all of this in the `rust` job of `.github/workflows/tests.yml`.

## Not research evidence

This is a reimplementation, not a recovery of the original code. Nothing here is evidence about how `fr3.exe`
works, and it is not an input to `scripts/build_research.py` or the research edition.
