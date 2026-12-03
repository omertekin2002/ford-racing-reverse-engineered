// Writes what the TypeScript engine parses from every SPC sound bank and every MPC/VPC cue index, one JSON line per
// file, for the Rust fr3-formats corpus test (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-spc.ts [game-dir] > oracle-spc.jsonl
//
// An SPC line is {path, payloadOffset, leftoverBytes, entries}, where each entry is its name, metadataSha256, offset,
// length, the WAVE's format, smplLoops and wsmpLoops, and the SHA-256 of its riff and data slices. An MPC/VPC line is
// {path, mode, strictError, declaredCount, shortfall, entries}, each entry {stem, fileStem, metadataSha256} (fileStem
// is null outside the paired speech layout): mode is "strict" when parseMpc accepts the file with no options, and
// "tolerant" when it only accepts it with allowShortfall and allowPartialTrailingEntry, with strictError the message
// the strict parse threw (null in strict mode). Either line is
// {path, error} when unpacking or parsing fails (for MPC/VPC, the tolerant parse's error). Files are read as
// demoAssets.ts reads them, through readUnpacked. The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { parseMpc, parseSpc, type MpcIndex } from "../src/formats/spc.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

const sha256 = (bytes: Uint8Array): string => createHash("sha256").update(bytes).digest("hex");

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

function describeSpc(bytes: Uint8Array): object {
  const bank = parseSpc(bytes);
  return {
    payloadOffset: bank.payloadOffset,
    leftoverBytes: bank.leftoverBytes,
    entries: bank.entries.map(entry => ({
      name: entry.name,
      metadataSha256: sha256(entry.metadata),
      offset: entry.offset,
      length: entry.length,
      format: entry.wave.format,
      smplLoops: entry.wave.smplLoops,
      wsmpLoops: entry.wave.wsmpLoops,
      riffSha256: sha256(entry.wave.riff),
      dataSha256: sha256(entry.wave.data),
    })),
  };
}

function describeMpc(bytes: Uint8Array): object {
  let strictError: string | undefined;
  let index: MpcIndex;
  try {
    index = parseMpc(bytes);
  } catch (error) {
    strictError = error instanceof Error ? error.message : String(error);
    index = parseMpc(bytes, { allowShortfall: true, allowPartialTrailingEntry: true });
  }
  return {
    mode: strictError === undefined ? "strict" : "tolerant",
    strictError: strictError ?? null,
    declaredCount: index.declaredCount,
    shortfall: index.shortfall,
    entries: index.entries.map(entry => ({
      stem: entry.stem,
      fileStem: entry.fileStem ?? null,
      metadataSha256: sha256(entry.metadata),
    })),
  };
}

for (const file of vfs.list().filter(name => /\.(spc|mpc|vpc)$/.test(name))) {
  let line: object;
  try {
    const bytes = await vfs.readUnpacked(file);
    line = { path: file, ...(file.endsWith(".spc") ? describeSpc(bytes) : describeMpc(bytes)) };
  } catch (error) {
    line = { path: file, error: error instanceof Error ? error.message : String(error) };
  }
  await write(line);
}
