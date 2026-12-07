// Opens the browser build (web/build.sh's OUT) on its menus in headless Chromium, over a link throttled to MBPS
// megabytes a second with the cache off, and measures when the title screen's first frame comes and the bytes
// downloaded before it; then walks to the car page (Enter, Down, Enter, Enter, Enter), screenshots it, and lists
// every request with its size and when it finished. Serves OUT itself, on a free port, for the run.
//
//   node crates/fr3-play/web/menu-profile.mjs OUT result.json [RUNS=3] [MBPS=5] [SHOT.png]   (with playwright resolvable)
import { writeFileSync, readFileSync, existsSync } from "node:fs";
import { createServer } from "node:http";
import { join, extname } from "node:path";
const { chromium } = (await import("node:module")).createRequire(import.meta.url)("playwright");
const [dir, out, runs = "3", mbps = "5", shotPath] = process.argv.slice(2);
const types = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".wasm": "application/wasm" };
const server = createServer((req, res) => {
  const path = join(dir, decodeURIComponent(new URL(req.url, "http://x").pathname));
  if (!existsSync(path)) { res.writeHead(404); res.end(); return; }
  res.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" });
  res.end(readFileSync(path));
});
await new Promise(r => server.listen(0, "127.0.0.1", r));
const url = `http://127.0.0.1:${server.address().port}/index.html`;
const browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader", "--autoplay-policy=no-user-gesture-required"] });
const results = [];
for (let run = 0; run < Number(runs); run++) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 } });
  const page = await context.newPage();
  const cdp = await context.newCDPSession(page);
  await cdp.send("Network.enable");
  await cdp.send("Network.setCacheDisabled", { cacheDisabled: true });
  if (Number(mbps) > 0)
    await cdp.send("Network.emulateNetworkConditions", { offline: false, latency: 20, downloadThroughput: Number(mbps) * 1e6, uploadThroughput: 1e6 });
  const requests = new Map();
  let navigated;
  cdp.on("Network.requestWillBeSent", e => { navigated ??= e.timestamp; requests.set(e.requestId, { url: e.request.url.split("/").pop(), start: e.timestamp }); });
  cdp.on("Network.loadingFinished", e => { const r = requests.get(e.requestId); if (r) { r.bytes = e.encodedDataLength; r.end = e.timestamp; } });
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  page.on("console", m => { if (m.type() === "error" && !/favicon/.test(m.location()?.url ?? "")) errors.push(m.text()); });
  await page.addInitScript(() => {
    // The page time of the first frame drawn on the title screen.
    const watch = () => {
      const s = window.fr3Stats?.();
      if (s && s.frames > 0 && /^menu/.test(s.screen)) { window.__titleAt = performance.now(); return; }
      requestAnimationFrame(watch);
    };
    requestAnimationFrame(watch);
  });
  await page.goto(url);
  await page.waitForFunction(() => window.__titleAt !== undefined || window.fr3Stats?.()?.error, undefined, { timeout: 180000, polling: 5 });
  const titleMs = await page.evaluate(() => window.__titleAt);
  const titleWall = Date.now();
  // Bytes in before the title's first frame: requests that finished by then (CDP timestamps are seconds).
  const titleTs = navigated + titleMs / 1000;
  const before = [...requests.values()].filter(r => r.end && r.end <= titleTs + 0.05);
  await page.locator("canvas").focus();
  for (const key of ["Enter", "ArrowDown", "Enter", "Enter", "Enter"]) {
    await page.keyboard.press(key);
    await page.waitForTimeout(1500);
  }
  await page.waitForTimeout(6000);
  const stats = await page.evaluate(() => window.fr3Stats());
  if (shotPath && run === 0) await page.screenshot({ path: shotPath });
  const all = [...requests.values()].map(r => ({ url: r.url, kB: Math.round((r.bytes ?? 0) / 1000), doneMs: r.end ? Math.round((r.end - navigated) * 1000) : null }));
  results.push({
    titleMs: Math.round(titleMs),
    bytesBeforeTitleMB: +(before.reduce((n, r) => n + (r.bytes ?? 0), 0) / 1e6).toFixed(2),
    beforeTitle: before.map(r => r.url),
    totalMB: +(all.reduce((n, r) => n + r.kB, 0) / 1000).toFixed(2),
    screenAfterKeys: stats.screen,
    errors,
    requests: all,
  });
  console.log(JSON.stringify({ run, titleMs: Math.round(titleMs), bytesBeforeTitleMB: results.at(-1).bytesBeforeTitleMB, totalMB: results.at(-1).totalMB, screen: stats.screen, errors }));
  await context.close();
  void titleWall;
}
writeFileSync(out, JSON.stringify(results, null, 1));
await browser.close();
server.close();
