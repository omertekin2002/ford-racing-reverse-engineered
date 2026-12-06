// Build the engine bundle (dist/fr3-engine.js). The geometry worker (src/render/geometryWorker.ts) is bundled first, on
// its own as a classic script, and embedded in the engine as __FR3_GEOMETRY_WORKER__, so the engine stays one file.
import { writeFileSync } from "node:fs";
import { build } from "esbuild";

// `npm run build -- --outfile=<path> --metafile=<path>` overrides the output and writes esbuild's metafile.
const arg = name => process.argv.slice(2).find(value => value.startsWith(`--${name}=`))?.slice(name.length + 3);
const outfile = arg("outfile") ?? "dist/fr3-engine.js";
const metafile = arg("metafile");

const worker = await build({
  entryPoints: ["src/render/geometryWorker.ts"],
  bundle: true,
  format: "iife",
  target: "es2022",
  write: false,
  logLevel: "warning",
});
const workerSource = worker.outputFiles[0].text;

const engine = await build({
  entryPoints: ["src/main.ts"],
  bundle: true,
  format: "esm",
  target: "es2022",
  sourcemap: true,
  outfile,
  metafile: metafile !== undefined,
  define: { __FR3_GEOMETRY_WORKER__: JSON.stringify(workerSource) },
  logLevel: "info",
});
if (metafile) writeFileSync(metafile, JSON.stringify(engine.metafile));
console.log(`geometry worker: ${(workerSource.length / 1024).toFixed(1)} KiB embedded`);
