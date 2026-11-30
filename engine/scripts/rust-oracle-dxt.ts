// Writes what the TypeScript engine parses and decodes from every *.DXT texture archive, one JSON line per file,
// for the Rust fr3-formats corpus test (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-dxt.ts [game-dir] > oracle-dxt.jsonl
//
// Each line is {path, palettes256, palettes16, supplementaryPalettes256, paletteSha256, records}, or {path, error}
// when unpacking or parsing fails. The palette fields are counts, and paletteSha256 hashes all three groups in
// order. A record is {name, flags, kind: "reference"} or {name, flags, kind: "texture", formatClass, storage,
// scalarBits, paletteSelector, colorMetadata, mips}, where scalarBits is the scalar's f32 bit pattern and each mip
// is {width, height, len, sha256, rgbaSha256}: the raw payload's hash and that of decodeTextureMip's RGBA output.
// The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { decodeTextureMip, parseTexturesDxt } from "../src/formats/dxt.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";
import { unpackFr3Resource } from "../src/vfs/zlib.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

const sha256 = (bytes: Uint8Array): string => createHash("sha256").update(bytes).digest("hex");

// Through a JS double, so a signalling NaN scalar would come back quieted; the game's archives have none.
function f32Bits(value: number): number {
  const view = new DataView(new ArrayBuffer(4));
  view.setFloat32(0, value, true);
  return view.getUint32(0, true);
}

for (const file of vfs.list().filter(name => name.endsWith(".dxt"))) {
  let line: object;
  try {
    const archive = parseTexturesDxt(await unpackFr3Resource(await vfs.readBytes(file)));
    const paletteHash = createHash("sha256");
    for (const palette of [...archive.palettes256, ...archive.palettes16, ...archive.supplementaryPalettes256]) {
      paletteHash.update(palette);
    }
    const records = archive.textures.map(record => {
      if (record.kind === "reference") return { name: record.name, flags: record.flags, kind: record.kind };
      return {
        name: record.name,
        flags: record.flags,
        kind: record.kind,
        formatClass: record.formatClass,
        storage: record.storage,
        scalarBits: f32Bits(record.scalar),
        paletteSelector: record.paletteSelector,
        colorMetadata: record.colorMetadata,
        mips: record.mips.map((mip, level) => ({
          width: mip.width,
          height: mip.height,
          len: mip.data.length,
          sha256: sha256(mip.data),
          rgbaSha256: sha256(decodeTextureMip(record, level)),
        })),
      };
    });
    line = {
      path: file,
      palettes256: archive.palettes256.length,
      palettes16: archive.palettes16.length,
      supplementaryPalettes256: archive.supplementaryPalettes256.length,
      paletteSha256: paletteHash.digest("hex"),
      records,
    };
  } catch (error) {
    line = { path: file, error: error instanceof Error ? error.message : String(error) };
  }
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}
