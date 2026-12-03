// Writes what the TypeScript engine parses from FONTS/fontbase.dat and FONTS/fontdata.dat and from every
// LANGUAGE/*.DAT translation table, one JSON line per font and per table, for the Rust fr3-formats corpus test
// (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-fonts.ts [game-dir] > oracle-fonts.jsonl
//
// A font line is {font, name, rasterMode, glyphCount, cellWidth, cellHeight, requestedHeight, requestedWidth, italic,
// kerningCount, weightBits, kerningOffset, glyphOffset, glyphs, glyphMap, kerning, kerningMap, atlas}: weightBits is
// the f32's bits; each glyph is its metrics, advance and coverageSha256; glyphMap is [codePoint, glyph index] in Map
// order; kerningMap is [key, adjustment] in Map order; atlas is {width, height, rgbaSha256, glyphs, fallback}, each
// atlas glyph {codePoint, glyph, cellX, cellY, u0, v0, u1, v1} in Map order with the UVs as the hex bits of their
// doubles, and fallback the fallback's glyph index or null (or {error} when buildFontAtlas throws). When parseFonts
// throws, the only font line is {error}. A table line is {path, lineCount, commentLines, blankLines, entries,
// lowerIndex}, with entries and lowerIndex as [key, value] pairs in Map order, or {path, error}. Files are read as
// demoAssets.ts reads them, through readUnpacked. The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { buildFontAtlas, parseFonts, type FontAtlas, type ParsedFont } from "../src/formats/fonts.js";
import { parseTranslationTable } from "../src/formats/tlate.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

const sha256 = (bytes: Uint8Array): string => createHash("sha256").update(bytes).digest("hex");
const message = (error: unknown): string => (error instanceof Error ? error.message : String(error));

function f32Bits(value: number): number {
  const view = new DataView(new ArrayBuffer(4));
  view.setFloat32(0, value, true);
  return view.getUint32(0, true);
}

function f64Bits(value: number): string {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
}

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

function describeAtlas(font: ParsedFont, atlas: FontAtlas): object {
  return {
    width: atlas.width,
    height: atlas.height,
    rgbaSha256: sha256(atlas.rgba),
    glyphs: [...atlas.glyphs.values()].map(metrics => ({
      codePoint: metrics.glyph.codePoint,
      glyph: font.glyphs.indexOf(metrics.glyph),
      cellX: metrics.cellX,
      cellY: metrics.cellY,
      u0: f64Bits(metrics.u0),
      v0: f64Bits(metrics.v0),
      u1: f64Bits(metrics.u1),
      v1: f64Bits(metrics.v1),
    })),
    fallback: atlas.fallback === undefined ? null : font.glyphs.indexOf(atlas.fallback.glyph),
  };
}

function describeFont(font: ParsedFont): object {
  const { descriptor } = font;
  let atlas: object;
  try {
    atlas = describeAtlas(font, buildFontAtlas(font));
  } catch (error) {
    atlas = { error: message(error) };
  }
  return {
    font: descriptor.index,
    name: descriptor.name,
    rasterMode: descriptor.rasterMode,
    glyphCount: descriptor.glyphCount,
    cellWidth: descriptor.cellWidth,
    cellHeight: descriptor.cellHeight,
    requestedHeight: descriptor.requestedHeight,
    requestedWidth: descriptor.requestedWidth,
    italic: descriptor.italic,
    kerningCount: descriptor.kerningCount,
    weightBits: f32Bits(descriptor.weight),
    kerningOffset: descriptor.kerningOffset,
    glyphOffset: descriptor.glyphOffset,
    glyphs: font.glyphs.map(glyph => ({
      codePoint: glyph.codePoint,
      width: glyph.width,
      height: glyph.height,
      leftBearing: glyph.leftBearing,
      bodyWidth: glyph.bodyWidth,
      rightBearing: glyph.rightBearing,
      advance: glyph.advance,
      coverageSha256: sha256(glyph.coverage),
    })),
    glyphMap: [...font.glyphMap].map(([codePoint, glyph]) => [codePoint, font.glyphs.indexOf(glyph)]),
    kerning: font.kerning,
    kerningMap: [...font.kerningMap],
    atlas,
  };
}

try {
  const [base, data] = await Promise.all([vfs.readUnpacked("FONTS/fontbase.dat"), vfs.readUnpacked("FONTS/fontdata.dat")]);
  for (const font of parseFonts(base, data)) await write(describeFont(font));
} catch (error) {
  await write({ error: message(error) });
}

for (const file of vfs.list("language/").filter(name => /\.dat$/i.test(name))) {
  let line: object;
  try {
    const table = parseTranslationTable(await vfs.readUnpacked(file));
    line = {
      path: file,
      lineCount: table.lineCount,
      commentLines: table.commentLines,
      blankLines: table.blankLines,
      entries: [...table.entries],
      lowerIndex: [...table.lowerIndex],
    };
  } catch (error) {
    line = { path: file, error: message(error) };
  }
  await write(line);
}
