// Writes what the TypeScript engine's text shaping (transliterateForFont, lookupGlyph, measureTextLine and layoutText
// in engine/src/formats/fonts.ts) computes for the game's fonts, one JSON line at a time, for the Rust fr3-formats
// corpus test (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-text.ts [game-dir] > oracle-text.jsonl
//
// Strings are written as arrays of UTF-16 code units, since JSON parsers reject the lone surrogates they may hold, and
// doubles as the hex bits of their little-endian IEEE 754 encoding.
//
// The first line is {grid: {configs, justify, heights}}: the layoutText settings, each config [boxWidth, scale,
// wordWrap] and justify and heights lists of doubles. Then, for each font:
//
// - {units: font, transliterated, lookupRuns}: transliterateForFont and lookupGlyph on each of the 65,536 code units as
//   a one-unit string. transliterated lists [unit, result] for each unit the result differs from; lookupRuns lists
//   [first unit, glyph index or -1] each time lookupGlyph's glyph changes.
// - {strings: source, font, full, texts?, results}: for each string, [transliterated (null when unchanged),
//   measureTextLine bits, layout digest]. source is a LANGUAGE/*.DAT path (its entries' values, in Map order, read by
//   the Rust test itself), "handpicked" or "fuzz" (with the strings in texts). The layout digest is the first 16 hex
//   digits of the SHA-256 of every layoutText result for the string, for each config k in order and either every
//   justify × height (full) or justify[(i + k) % justify.length] and heights[(i + 3k) % heights.length] for the
//   string's index i. Each result is a u32 line count, then per line a u32 unit count, the units as u16s and width, x
//   and y as f64s, all little-endian.
//
// Files are read as demoAssets.ts reads them, through readUnpacked. The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  layoutText,
  lookupGlyph,
  measureTextLine,
  parseFonts,
  transliterateForFont,
  type ParsedFont,
  type TextLineLayout,
} from "../src/formats/fonts.js";
import { parseTranslationTable } from "../src/formats/tlate.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

/** layoutText's [boxWidth, scale, wordWrap] settings: wrapping boxes at several scales (0 and negative ones included),
 * boxes no wider than 0 and no wrapping. */
const CONFIGS: Array<[number, number, boolean]> = [
  [48, 1, true],
  [150.5, 1, true],
  [400, 1, true],
  [48, 0.75, true],
  [150.5, 0.75, true],
  [400, 0.75, true],
  [48, 0, true],
  [150.5, 0, true],
  [400, 2, true],
  [96, -1, true],
  [0, 1, true],
  [-16, 2, true],
  [200, 1, false],
  [0, 1.5, false],
];
/** Every justify case, values outside 0..8, non-integers and NaN. */
const JUSTIFY = [0, 1, 2, 3, 4, 5, 6, 7, 8, -1, 9, 4.6, -0.5, Number.NaN, Number.POSITIVE_INFINITY];
const HEIGHTS = [0, 37.5, 480, -20];

/** Strings worth checking beyond the game's: formatsUi.test.ts's, astral and lone surrogates, `~`, `|`, CR/LF,
 * Cyrillic, Polish, Hangul and typographic punctuation. */
const HANDPICKED = [
  "LOADING…",
  "SZYBKI WYŚCIG",
  "БЫСТРАЯ ГОНКА",
  "A~A A|A",
  "",
  " ",
  "|",
  "||",
  "~~ ~",
  "  two  spaces  ",
  "Line 1\r\nLine 2|Line 3\n",
  "Zażółć gęślą jaźń",
  "ZAŻÓŁĆ GĘŚLĄ JAŹŃ",
  "ОБЪЕКТ объект Ёлка щука Щ",
  "😀 A😀B 🏁 race",
  "\ud800 x \udfff\udc00\ud83d",
  "Ångström Æsir Œuvre straße Đorđe Øl",
  "“Quoted” — ‘single’ – •bullet −5 …",
  "Very long line with many words that will certainly need to wrap several times inside a narrow box",
  "한국어 텍스트",
  "ǅǈǋ ﬁ ẞ ŉ İı",
  " NBSP ~",
  "é combining",
];

const f64Bits = (value: number): string => {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
};

const codeUnits = (text: string): number[] => Array.from({ length: text.length }, (_, i) => text.charCodeAt(i));

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

function hashLayout(hash: ReturnType<typeof createHash>, lines: TextLineLayout[]): void {
  let size = 4;
  for (const line of lines) size += 4 + line.text.length * 2 + 24;
  const bytes = new Uint8Array(size);
  const view = new DataView(bytes.buffer);
  let at = 0;
  view.setUint32(at, lines.length, true);
  at += 4;
  for (const line of lines) {
    view.setUint32(at, line.text.length, true);
    at += 4;
    for (let i = 0; i < line.text.length; i++, at += 2) view.setUint16(at, line.text.charCodeAt(i), true);
    for (const value of [line.width, line.x, line.y]) {
      view.setFloat64(at, value, true);
      at += 8;
    }
  }
  hash.update(bytes);
}

function layoutDigest(font: ParsedFont, text: string, index: number, full: boolean): string {
  const hash = createHash("sha256");
  CONFIGS.forEach(([boxWidth, scale, wrap], k) => {
    if (full) {
      for (const justify of JUSTIFY) {
        for (const height of HEIGHTS) hashLayout(hash, layoutText(font, text, boxWidth, height, justify, wrap, scale));
      }
    } else {
      const justify = JUSTIFY[(index + k) % JUSTIFY.length]!;
      const height = HEIGHTS[(index + 3 * k) % HEIGHTS.length]!;
      hashLayout(hash, layoutText(font, text, boxWidth, height, justify, wrap, scale));
    }
  });
  return hash.digest("hex").slice(0, 16);
}

function shape(font: ParsedFont, texts: string[], full: boolean): Array<[number[] | null, string, string]> {
  return texts.map((text, index) => {
    const transliterated = transliterateForFont(font, text);
    return [
      transliterated === text ? null : codeUnits(transliterated),
      f64Bits(measureTextLine(font, text)),
      layoutDigest(font, text, index, full),
    ];
  });
}

/** mulberry32, so the fuzz strings are the same on every run. */
function random(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Random UTF-16 strings weighted toward what shaping treats specially. */
function fuzzStrings(count: number): string[] {
  const next = random(0x0f3d_2026);
  const pick = (from: number, to: number): number => from + Math.floor(next() * (to - from + 1));
  const texts: string[] = [];
  for (let s = 0; s < count; s++) {
    const units: number[] = [];
    const length = pick(0, 40);
    while (units.length < length) {
      const roll = next();
      if (roll < 0.25) units.push(pick(0x20, 0x7e));
      else if (roll < 0.4) units.push([0x20, 0x20, 0x7e, 0x7c, 0x0a, 0x0d][pick(0, 5)]!);
      else if (roll < 0.55) units.push(pick(0xa0, 0x17f));
      else if (roll < 0.65) units.push(pick(0x400, 0x45f));
      else if (roll < 0.7) units.push(pick(0x2010, 0x2030));
      else if (roll < 0.75) units.push(pick(0xac00, 0xd7a3));
      else if (roll < 0.8) units.push(pick(0x300, 0x36f));
      else if (roll < 0.85) units.push(pick(0xd800, 0xdfff));
      else if (roll < 0.9) units.push(pick(0xd800, 0xdbff), pick(0xdc00, 0xdfff));
      else units.push(pick(0, 0xffff));
    }
    texts.push(String.fromCharCode(...units));
  }
  return texts;
}

const FUZZ = fuzzStrings(2000);

const [base, data] = await Promise.all([vfs.readUnpacked("FONTS/fontbase.dat"), vfs.readUnpacked("FONTS/fontdata.dat")]);
const fonts = parseFonts(base, data);
const tables: Array<[string, string[]]> = [];
for (const file of vfs.list("language/").filter(name => /\.dat$/i.test(name))) {
  tables.push([file, [...parseTranslationTable(await vfs.readUnpacked(file)).entries.values()]]);
}

await write({
  grid: {
    configs: CONFIGS.map(([boxWidth, scale, wrap]) => [f64Bits(boxWidth), f64Bits(scale), wrap]),
    justify: JUSTIFY.map(f64Bits),
    heights: HEIGHTS.map(f64Bits),
  },
});

for (const font of fonts) {
  const index = font.descriptor.index;
  const transliterated: Array<[number, number[]]> = [];
  const lookupRuns: Array<[number, number]> = [];
  for (let unit = 0; unit < 0x10000; unit++) {
    const text = String.fromCharCode(unit);
    const result = transliterateForFont(font, text);
    if (result !== text) transliterated.push([unit, codeUnits(result)]);
    const glyph = lookupGlyph(font, unit);
    const glyphIndex = glyph === undefined ? -1 : font.glyphs.indexOf(glyph);
    if (lookupRuns.length === 0 || lookupRuns[lookupRuns.length - 1]![1] !== glyphIndex) lookupRuns.push([unit, glyphIndex]);
  }
  await write({ units: index, transliterated, lookupRuns });

  for (const [file, values] of tables) await write({ strings: file, font: index, full: false, results: shape(font, values, false) });
  await write({ strings: "handpicked", font: index, full: true, texts: HANDPICKED.map(codeUnits), results: shape(font, HANDPICKED, true) });
  await write({ strings: "fuzz", font: index, full: false, texts: FUZZ.map(codeUnits), results: shape(font, FUZZ, false) });
}
