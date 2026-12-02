// Writes what the TypeScript engine parses and decodes from every graphics.pcg collection, one JSON line per file,
// for the Rust fr3-formats corpus test (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-pcg.ts [game-dir] > oracle-pcg.jsonl
//
// Each line is {path, count, year, creationMeta, reserved, payloadBase, entries}, or {path, error} when unpacking
// or parsing fails. An entry is every field of PcgEntry except payload, plus payloadSha256 (the payload),
// extraSha256 (the extra bytes from the end of the payload to the end of the entry's span), rgbaSha256 (what
// decodePcgEntryRgba returns, or "decode error: <message>") and the indexes findPcgEntry returns for the entry's
// name uppercased and for its name with "~" appended (which only its first 8 characters can match), or null.
// Collections are read as demoAssets.ts reads them, through readUnpacked.
//
// The last line is {uiTextureRefs}: every distinct :TEXTURE_ENUM and :CREATE_TEXTURE_GRAPHIC(_COLLECTION) path in
// the UI scripts, plus CODE_SET_UI_TEXTURES, each as {raw, target, entryIndex}, where target is what
// resolveUiTextureRef returns and entryIndex is the index findPcgEntry returns in the collection it names (null
// when there is none). The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { CODE_SET_UI_TEXTURES } from "../src/demoAssets.js";
import { decodePcgEntryRgba, findPcgEntry, parsePcg, resolveUiTextureRef, type PcgCollection } from "../src/formats/pcg.js";
import { collectUiNodes, parseUiScript } from "../src/formats/uiScript.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

const sha256 = (bytes: Uint8Array): string => createHash("sha256").update(bytes).digest("hex");

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

function findIndex(collection: PcgCollection, name: string): number | null {
  const entry = findPcgEntry(collection, name);
  return entry ? collection.entries.indexOf(entry) : null;
}

const collections = new Map<string, PcgCollection>();
for (const file of vfs.list().filter(name => name.endsWith(".pcg"))) {
  let line: object;
  try {
    const bytes = await vfs.readUnpacked(file);
    const collection = parsePcg(bytes);
    collections.set(file, collection);
    const entries = collection.entries.map(entry => {
      let rgbaSha256: string;
      try {
        // Hashed as it's produced: the corpus decodes to about 116 million pixels.
        rgbaSha256 = sha256(decodePcgEntryRgba(entry));
      } catch (error) {
        rgbaSha256 = `decode error: ${error instanceof Error ? error.message : String(error)}`;
      }
      const payloadEnd = entry.offset + 0x80 + entry.declaredPayloadBytes;
      return {
        name: entry.name,
        offset: entry.offset,
        spanSize: entry.spanSize,
        paletteSelector: entry.paletteSelector,
        encodingSelector: entry.encodingSelector,
        encoding: entry.encoding,
        storedWidth: entry.storedWidth,
        storedHeight: entry.storedHeight,
        logicalWidth: entry.logicalWidth,
        logicalHeight: entry.logicalHeight,
        tileColumns: entry.tileColumns,
        tileRows: entry.tileRows,
        alphaFlag: entry.alphaFlag,
        declaredPayloadBytes: entry.declaredPayloadBytes,
        extraBytes: entry.extraBytes,
        payloadSha256: sha256(entry.payload),
        extraSha256: sha256(bytes.subarray(payloadEnd, entry.offset + entry.spanSize)),
        rgbaSha256,
        findUpper: findIndex(collection, entry.name.toUpperCase()),
        findPrefix: findIndex(collection, `${entry.name}~`),
      };
    });
    line = {
      path: file,
      count: collection.count,
      year: collection.year,
      creationMeta: collection.creationMeta,
      reserved: collection.reserved,
      payloadBase: collection.payloadBase,
      entries,
    };
  } catch (error) {
    line = { path: file, error: error instanceof Error ? error.message : String(error) };
  }
  await write(line);
}

const raws = new Set<string>(CODE_SET_UI_TEXTURES);
for (const file of vfs.list("ui/").filter(name => name.endsWith(".ui"))) {
  const parsed = parseUiScript(await vfs.readText(file));
  for (const node of collectUiNodes(parsed.roots)) if (node.textureEnum) raws.add(node.textureEnum);
  for (const resource of parsed.resources) raws.add(resource.path);
}
const uiTextureRefs = [...raws].sort().map(raw => {
  const target = resolveUiTextureRef(raw);
  const collection = target ? collections.get(target.pcgPath) : undefined;
  return { raw, target, entryIndex: collection && target ? findIndex(collection, target.entryName) : null };
});
await write({ uiTextureRefs });
