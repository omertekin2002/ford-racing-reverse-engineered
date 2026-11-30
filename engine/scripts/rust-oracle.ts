// Writes what the TypeScript engine reads from every game file, one JSON line per file, for the Rust fr3-vfs
// corpus test (rust/crates/fr3-vfs/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle.ts [game-dir] > oracle.jsonl
//
// Each line is {path, wrapped, len, sha256} of the unpacked bytes, or {path, error} when unpacking fails. The
// game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { NodeVfs } from "../src/vfs/nodeVfs.js";
import { hasFr3Wrapper, unpackFr3Resource } from "../src/vfs/zlib.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

for (const file of vfs.list()) {
  const raw = await vfs.readBytes(file);
  let line: object;
  try {
    const bytes = await unpackFr3Resource(raw);
    const sha256 = createHash("sha256").update(bytes).digest("hex");
    line = { path: file, wrapped: hasFr3Wrapper(raw), len: bytes.length, sha256 };
  } catch (error) {
    line = { path: file, error: error instanceof Error ? error.message : String(error) };
  }
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}
