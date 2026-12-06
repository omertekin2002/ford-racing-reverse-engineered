// Runs a wasm32-wasip1 program under Node's WASI with the whole filesystem visible, passing the remaining arguments
// (each one naming an existing file or directory is made absolute, so relative paths resolve against the current
// directory):
//
//   node rust/scripts/run-wasi.mjs program.wasm [args...]
//
// node:wasi is still experimental, so Node prints a warning first.

import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { WASI } from "node:wasi";
import path from "node:path";

const [program, ...args] = process.argv.slice(2);
if (!program) throw new Error("usage: node run-wasi.mjs program.wasm [args...]");
const root = path.parse(process.cwd()).root;
const wasi = new WASI({
  version: "preview1",
  args: [path.basename(program), ...args.map(arg => existsSync(arg) ? path.resolve(arg) : arg)],
  env: {},
  preopens: { [root]: root },
  returnOnExit: true,
});
const module = await WebAssembly.compile(await readFile(program));
const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
process.exitCode = wasi.start(instance);
