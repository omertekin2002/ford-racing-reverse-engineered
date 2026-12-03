// Writes what the TypeScript engine's UI script parser (engine/src/formats/uiScript.ts) returns for every .UI file and
// for generated scripts, one JSON line at a time, for the Rust fr3-formats corpus test
// (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-ui.ts [game-dir] > oracle-ui.jsonl
//
// A parse result is written as nested arrays, never objects, so the Rust test can hash the same JSON text:
// [nodes, connections, resources, diagnostics, balancedBlocks], or [message] when parseUiScript throws. nodes lists
// every node in collectUiNodes order, each as [type, objectId, inheritedFrom, child count, animationType, autosize,
// clear, drawable, stretchGraphic, wordWrap, flipGraphic, font, highlightedFont, itemNumber, text, textJustify,
// textureEnum, colour, colourStart, colourEnd, highlightedColour, fontColour, fontColourStart, highlightedFontColour,
// highlightedFontColourStart, positionStart, positionEnd, size, sizeStart, sizeEnd, justifyOffset, timeLength,
// offsetTime]. Numbers that are doubles are written as the hex bits of their little-endian IEEE 754 encoding, so -0,
// infinities and snapping are compared exactly; colours are bytes. A connection is [sourceId, up, down, left, right],
// a resource [kind, path, arg0, arg1].
//
// - The first line is {templates}: the template map UiScreenInstance and collectUiTextureRefs build, from
//   UI/COMOBJ/COMOBJ.UI and UI/STD_OBJS.UI each parsed with readFile and the templates so far, then indexed. Each
//   entry is [key, nodes] with the template's nodes in collectUiNodes order.
// - Then {path, bare, templated} for each .ui file vfs.list("ui/") returns: parseUiScript(source), and
//   parseUiScript(source, {readFile, templates}) as collectUiTextureRefs parses it.
// - Then {fuzz, main, includes, templates, maxDepth, readFile, digest} for each generated case (a fixed seed). main,
//   each [name, bytes] include and each template source are hex bytes, decoded with TextDecoder. The case parses each
//   template source with the options and the templates so far, indexing its roots, then main; readFile (when set)
//   looks includes up by their name with backslashes made slashes, lowercased. digest is the first 16 hex digits of
//   the SHA-256 of the JSON of [template results, template map entries, main result].
//
// Files are read as demoAssets.ts reads them, through readText. The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  collectUiNodes,
  indexUiTemplates,
  parseUiScript,
  type ParsedUiScript,
  type UiNode,
  type UiScriptLoaderOptions,
  type Vec2,
} from "../src/formats/uiScript.js";
import { normalizeGamePath } from "../src/vfs/types.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

const f64Bits = (value: number): string => {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
};
const pair = (value: Vec2): string[] => [f64Bits(value[0]), f64Bits(value[1])];

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

function describeNode(node: UiNode): unknown[] {
  return [
    node.type,
    node.objectId,
    node.inheritedFrom,
    node.children.length,
    f64Bits(node.animationType),
    f64Bits(node.autosize),
    f64Bits(node.clear),
    f64Bits(node.drawable),
    f64Bits(node.stretchGraphic),
    f64Bits(node.wordWrap),
    pair(node.flipGraphic),
    f64Bits(node.font),
    f64Bits(node.highlightedFont),
    f64Bits(node.itemNumber),
    node.text,
    f64Bits(node.textJustify),
    node.textureEnum,
    node.colour,
    node.colourStart,
    node.colourEnd,
    node.highlightedColour,
    node.fontColour,
    node.fontColourStart,
    node.highlightedFontColour,
    node.highlightedFontColourStart,
    pair(node.positionStart),
    pair(node.positionEnd),
    pair(node.size),
    node.sizeStart && pair(node.sizeStart),
    node.sizeEnd && pair(node.sizeEnd),
    pair(node.justifyOffset),
    f64Bits(node.timeLength),
    f64Bits(node.offsetTime),
  ];
}

function describe(parse: () => ParsedUiScript): unknown[] {
  let parsed: ParsedUiScript;
  try {
    parsed = parse();
  } catch (error) {
    return [error instanceof Error ? error.message : String(error)];
  }
  return [
    collectUiNodes(parsed.roots).map(describeNode),
    parsed.connections.map(c => [c.sourceId, c.up, c.down, c.left, c.right]),
    parsed.resources.map(r => [r.kind, r.path, f64Bits(r.arg0), f64Bits(r.arg1)]),
    parsed.diagnostics,
    parsed.balancedBlocks,
  ];
}

const describeTemplates = (templates: Map<string, UiNode>): unknown[] =>
  [...templates].map(([key, node]) => [key, collectUiNodes([node]).map(describeNode)]);

// The corpus, read as demoAssets.ts's loadInterfaceAssets and readUiScript read it.
const scriptPaths = vfs.list("ui/").filter(file => /\.ui$/i.test(file));
const scripts = new Map<string, string>();
for (const file of scriptPaths) scripts.set(normalizeGamePath(file), await vfs.readText(file));
const readFile = (file: string): string | undefined => scripts.get(normalizeGamePath(file));

const templates = new Map<string, UiNode>();
for (const common of ["UI/COMOBJ/COMOBJ.UI", "UI/STD_OBJS.UI"]) {
  const source = readFile(common);
  if (source !== undefined) indexUiTemplates(parseUiScript(source, { readFile, templates }).roots, templates);
}
await write({ templates: describeTemplates(templates) });

for (const file of scriptPaths) {
  const source = scripts.get(normalizeGamePath(file))!;
  await write({
    path: file,
    bare: describe(() => parseUiScript(source)),
    templated: describe(() => parseUiScript(source, { readFile, templates })),
  });
}

// The differential fuzz.

/** mulberry32, so the cases are the same on every run. */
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

const next = random(0x0e1_2026);
const pick = (from: number, to: number): number => from + Math.floor(next() * (to - from + 1));
const choose = <T>(items: readonly T[]): T => items[pick(0, items.length - 1)]!;
const chance = (p: number): boolean => next() < p;

const INT_TAGS = [
  "ANIMATION_TYPE", "AUTOSIZE", "CLEAR", "DRAWABLE", "STRETCH_GRAPHIC", "FONT", "HIGHLIGHTED_FONT", "ITEM_NUMBER",
  "TEXT_JUSTIFY",
];
const COLOUR_TAGS = [
  "COLOUR", "COLOUR_START", "COLOUR_END", "HIGHLIGHTED_COLOUR", "FONT_COLOUR", "FONT_COLOUR_START",
  "HIGHLIGHTED_FONT_COLOUR", "HIGHLIGHTED_FONT_COLOUR_START",
];
const PAIR_TAGS = ["POSITION_START", "POSITION_END", "SIZE", "SIZE_START", "SIZE_END", "JUSTIFY_OFFSET"];
const NO_OP_TAGS = ["HIGHLIGHTED_POSITION", "HIGHLIGHTED_POSITION_START", "HIGHLIGHTED_SIZE", "HIGHLIGHTED_SIZE_START", "UNKNOWN"];
/** Unknown tags, and spellings JavaScript's toUpperCase turns into known ones (ſ -> S, ı -> I, ﬁ -> FI). */
const ODD_TAGS = ["BOGUS", "ſize", "TEXT_JUſTIFY", "ﬁLL", "fıip_graphic", "Bogus_ß", "ΣΑΣ", "İNHERIT", "ǰ", "𐐨x", "TYPE ", ""];
const TYPES = [
  "UI_TYPE_UNKNOWN", "UI_TYPE_AREA", "UI_TYPE_BASIC", "UI_TYPE_BUTTON", "UI_TYPE_GRAPHIC", "UI_TYPE_TEXT", "UI_TYPE_SCREEN",
  "UI_TYPE_LIST_BOX", "ui_type_lıst_box", "UI_TYPE_BOGUS", "UI_TYPE_TEXT2",
];
/** Ids that collide only under JavaScript's case mapping: final sigma, İ, ligatures, the Kelvin sign. */
const IDS = ["a", "A", "box", "BOX", "Box", "ΑΣ", "ας", "ασ", "ΑΣΑ", "İd", "i̇d", "id", "ID", "ﬀ", "FF", "ſ", "s", "K", "k", "none", "NONE", "0"];
const INCLUDE_NAMES = ["a.ui", "sub/b.ui", "c.ui", "d.ui"];
const INCLUDE_REFS = ["a.ui", "A.UI", "sub\\b.ui", "SUB/B.UI", "c.ui", "D.ui", "missing.ui", "\\c.ui"];
const MALFORMED = [
  "12abc", "1.5.5", ".", "-", "+", "e5", "1e", "1e+", "0x10", "Infinity", "NaN", "１２", "TEXT_JUSTIFY_CENTRE",
  "text_justıfy_centre", "TEXT_JUSTIFY_CENTRE2", "--1", "+-1", ".5.", "1,5", "5e-",
];

/** A character from the ranges with case mappings (Latin, Greek, Cyrillic, ligatures, Deseret) or anywhere. */
function randomChar(): string {
  const [from, to] = choose([[0xa0, 0x24f], [0x370, 0x3ff], [0x400, 0x4ff], [0x1e00, 0x1fff], [0xfb00, 0xfb06], [0x10400, 0x1044f], [0xa0, 0x10ffff]]);
  const codePoint = pick(from!, to!);
  return String.fromCodePoint(codePoint >= 0xd800 && codePoint <= 0xdfff ? 0xe9 : codePoint);
}

function mixCase(text: string): string {
  if (chance(0.6)) return text;
  return Array.from(text, ch => (chance(0.5) ? ch.toLowerCase() : ch)).join("");
}

function digits(count: number): string {
  let out = "";
  for (let i = 0; i < count; i++) out += String(pick(0, 9));
  return out;
}

function numberToken(): string {
  const roll = next();
  const sign = choose(["", "", "-", "+"]);
  if (roll < 0.3) return sign + String(pick(0, 300));
  if (roll < 0.38) return choose(["-0", "+0", "0", "-0.0", "-.0", "+.5", "-0e5", "-0.0001"]);
  if (roll < 0.48) return sign + choose(["", "000"]) + digits(choose([19, 20, 25, 40, 308, 309, 310, 330]));
  if (roll < 0.6) return `${sign}${pick(0, 999)}.${digits(pick(0, 6))}`;
  if (roll < 0.7) return `${sign}${choose(["", "1", "2.5", ".7", "123456789"])}${choose(["e", "E"])}${choose(["", "+", "-"])}${pick(0, 400)}`.replace(/^([+-]?)e/i, "$11e");
  if (roll < 0.78) return String((2 * pick(-20000, 20000) + 1) / 8192);
  if (roll < 0.82) return choose(["1e99999999999999999999", "1e-99999999999999999999", "0e9999", "4.9e-324", "2e-324", "1.7976931348623159e308"]);
  if (roll < 0.95) return choose(MALFORMED);
  return choose(IDS);
}

function argument(kind: "int" | "float" | "id" | "type" | "path" | "text"): string {
  if (chance(0.06)) return choose(IDS);
  switch (kind) {
    case "int":
    case "float":
      return numberToken();
    case "id":
      return chance(0.1) ? choose(IDS) + randomChar() : choose(IDS);
    case "type":
      return mixCase(choose(TYPES));
    case "path":
      return choose(INCLUDE_REFS);
    case "text":
      return choose(["Hello", "0", "none", "LOADING…", "x y", "GRAPHICS\\GAME\\STARTUS.PSD", ""]);
  }
}

interface Budget {
  inherits: number;
  includes: number;
}

/** One statement: a tag and the arguments it takes, sometimes short, padded or broken. */
function statement(budget: Budget): string[] {
  const roll = next();
  let tag: string;
  let args: string[] = [];
  if (roll < 0.12) {
    tag = "TYPE";
    args = [argument("type")];
  } else if (roll < 0.2) {
    tag = choose(["S{*****>>>", "S{*****>>>", "E}*****<<<"]);
  } else if (roll < 0.25 && budget.inherits > 0) {
    budget.inherits--;
    tag = "INHERIT";
    args = [argument("id")];
  } else if (roll < 0.3 && budget.includes > 0) {
    budget.includes--;
    tag = "READ_SCRIPT_FILE";
    args = [argument("path")];
  } else if (roll < 0.37) {
    tag = "OBJECT_ID";
    args = [argument("id")];
  } else if (roll < 0.47) {
    tag = choose(INT_TAGS);
    args = [argument("int")];
  } else if (roll < 0.55) {
    tag = choose(COLOUR_TAGS);
    args = [0, 1, 2, 3].map(() => argument("int"));
  } else if (roll < 0.65) {
    tag = choose(PAIR_TAGS);
    args = [argument("float"), argument("float")];
  } else if (roll < 0.7) {
    tag = choose(["TIME_LENGTH", "OFFSET_TIME", "WORD_WRAP"]);
    args = [argument("float")];
  } else if (roll < 0.74) {
    tag = "FLIP_GRAPHIC";
    args = [argument("int"), argument("int")];
  } else if (roll < 0.79) {
    tag = choose(["TEXT", "TEXTURE_ENUM"]);
    args = [argument("text")];
  } else if (roll < 0.83) {
    tag = "CONNECTION";
    args = [argument("id"), ...[0, 1, 2, 3].map(() => choose([...IDS, "None", "nOnE"]))];
  } else if (roll < 0.87) {
    tag = choose(["CREATE_TEXTURE_GRAPHIC", "CREATE_TEXTURE_GRAPHIC_COLLECTION"]);
    args = [argument("text"), argument("int"), argument("int")];
  } else if (roll < 0.91) {
    tag = choose(NO_OP_TAGS);
  } else {
    tag = choose(ODD_TAGS);
  }
  if (chance(0.08)) args = args.slice(0, pick(0, args.length));
  if (chance(0.05)) args.push(argument("int"));
  if (chance(0.04)) tag += randomChar();
  const colons = chance(0.9) ? ":" : choose(["::", ":::", ""]);
  return [colons + mixCase(tag), ...args];
}

const encoder = new TextEncoder();

/** Separators, comments and quotes around the tokens, plus stray bytes that are not valid UTF-8. */
function script(statements: number, budget: Budget): Uint8Array {
  const bytes: number[] = [];
  const push = (text: string) => bytes.push(...encoder.encode(text));
  if (chance(0.05)) bytes.push(0xef, 0xbb, 0xbf);
  for (let s = 0; s < statements; s++) {
    for (const token of statement(budget)) {
      const quote = token === "" || /[\s,"]|\/\//.test(token) || chance(0.05);
      push(quote ? `"${token.replace(/"/g, "")}"` : token);
      push(choose([" ", " ", "\t", ",", ", ", "\r\n", "\n", "\r", "  "]));
    }
    const roll = next();
    if (roll < 0.04) push(`// comment ${choose(IDS)} "quoted\r\n`);
    else if (roll < 0.07) bytes.push(...Array.from({ length: pick(1, 3) }, () => pick(0x80, 0xff)), 0x20);
    else if (roll < 0.09) push(`${String.fromCodePoint(pick(0xa0, 0x10ffff) & ~0x800 | 0)} `.replace(/[\ud800-\udfff]/g, "é"));
    else if (roll < 0.1) push(`${choose(IDS)}//glued `);
  }
  if (chance(0.05)) push(`"unterminated ${choose(IDS)}`);
  return Uint8Array.from(bytes);
}

const hex = (bytes: Uint8Array): string => Buffer.from(bytes).toString("hex");

interface FuzzCase {
  main: Uint8Array;
  includes: Array<[string, Uint8Array]>;
  templates: Uint8Array[];
  maxDepth: number | null;
  readFile: boolean;
}

const text = (source: string): Uint8Array => encoder.encode(source);

/** Cases that make sure the fuzz covers each thrown error, huge and negative-zero numbers and non-UTF-8 bytes. */
const HANDPICKED: FuzzCase[] = [
  { main: text(":TYPE UI_TYPE_AREA " + ":S{*****>>> ".repeat(21)), includes: [], templates: [], maxDepth: null, readFile: false },
  {
    main: text(":TYPE UI_TYPE_SCREEN :READ_SCRIPT_FILE A.UI"),
    includes: [["a.ui", text(":READ_SCRIPT_FILE sub\\b.ui")], ["sub/b.ui", text(":S{*****>>> :READ_SCRIPT_FILE a.ui")]],
    templates: [],
    maxDepth: null,
    readFile: true,
  },
  {
    main: text(":READ_SCRIPT_FILE a.ui"),
    includes: [["a.ui", text(":READ_SCRIPT_FILE c.ui")], ["c.ui", text(":READ_SCRIPT_FILE d.ui")], ["d.ui", text(":TYPE UI_TYPE_TEXT")]],
    templates: [],
    maxDepth: 2,
    readFile: true,
  },
  {
    main: Uint8Array.from([
      ...text(":TYPE UI_TYPE_TEXT :FONT 123456789012345678901234567890 :ITEM_NUMBER -0 :SIZE -0 -0.00001 :TEXT \""),
      0xc3, 0xa9, 0xff, 0xed, 0xa0, 0x80, 0xe2, 0x82,
      ...text("\" :OBJECT_ID ΑΣ :INHERIT ας :INHERIT ασ"),
    ]),
    includes: [],
    templates: [text(":TYPE UI_TYPE_BUTTON :OBJECT_ID İd :S{*****>>> :TYPE UI_TYPE_TEXT :OBJECT_ID i̇D :E}*****<<<")],
    maxDepth: null,
    readFile: false,
  },
];

function fuzzCase(): FuzzCase {
  const includes: Array<[string, Uint8Array]> = INCLUDE_NAMES.filter(() => chance(0.7)).map(name => [
    name,
    script(pick(0, 12), { inherits: 0, includes: 2 }),
  ]);
  return {
    main: script(pick(0, 40), { inherits: 3, includes: 3 }),
    includes,
    templates: Array.from({ length: choose([0, 0, 1, 2]) }, () => script(pick(1, 15), { inherits: 2, includes: 1 })),
    maxDepth: chance(0.6) ? null : pick(0, 5),
    readFile: chance(0.8),
  };
}

const FUZZ_CASES = 3000;
const cases = [...HANDPICKED, ...Array.from({ length: FUZZ_CASES - HANDPICKED.length }, fuzzCase)];
const decode = (bytes: Uint8Array): string => new TextDecoder().decode(bytes);
const fuzzPath = (file: string): string => file.replace(/\\/g, "/").toLowerCase();

for (const [index, fuzz] of cases.entries()) {
  const includes = new Map(fuzz.includes.map(([name, bytes]) => [name, decode(bytes)]));
  const options: UiScriptLoaderOptions = {
    templates: new Map<string, UiNode>(),
    ...(fuzz.readFile ? { readFile: (file: string) => includes.get(fuzzPath(file)) } : {}),
    ...(fuzz.maxDepth === null ? {} : { maxDepth: fuzz.maxDepth }),
  };
  const templateResults = fuzz.templates.map(source =>
    describe(() => {
      const parsed = parseUiScript(decode(source), options);
      indexUiTemplates(parsed.roots, options.templates!);
      return parsed;
    }));
  const main = describe(() => parseUiScript(decode(fuzz.main), options));
  const digest = createHash("sha256")
    .update(JSON.stringify([templateResults, describeTemplates(options.templates!), main]))
    .digest("hex")
    .slice(0, 16);
  await write({
    fuzz: index,
    main: hex(fuzz.main),
    includes: fuzz.includes.map(([name, bytes]) => [name, hex(bytes)]),
    templates: fuzz.templates.map(hex),
    maxDepth: fuzz.maxDepth,
    readFile: fuzz.readFile,
    digest,
  });
}
