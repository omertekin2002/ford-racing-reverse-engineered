import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import test from "node:test";
import { DemoAssets, trackDirectory } from "../src/demoAssets.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const demoRoot = new URL("../../game", import.meta.url).pathname;
const demoOptions = { skip: !existsSync(`${demoRoot}/3DDATA/TRACKS/ENGAF`) };

async function spiedAssets() {
  const vfs = await NodeVfs.open(demoRoot);
  const forgotten: string[] = [];
  const spied = Object.assign(Object.create(Object.getPrototypeOf(vfs)), vfs, {
    forget: (path: string) => forgotten.push(path.toLowerCase()),
  });
  return { assets: await DemoAssets.load(spied), forgotten };
}

test("parsed race files drop their compressed copies, and a released track bundle is read again", demoOptions, async () => {
  const { assets, forgotten } = await spiedAssets();
  const dir = trackDirectory("ENGAF");
  const bundle = await assets.load3dBundle(dir);
  assert.deepEqual(forgotten.filter(path => path.startsWith("3ddata/tracks/engaf/")).sort(), [
    "3ddata/tracks/engaf/3dobjdb.bin", "3ddata/tracks/engaf/3dobjs.xbx", "3ddata/tracks/engaf/3dobjsp.xbx",
    "3ddata/tracks/engaf/bininfo.bin", "3ddata/tracks/engaf/textures.dxt",
  ]);
  assert.equal(await assets.load3dBundle(dir), bundle, "cached until released");
  assets.release3dBundle(`${dir}/`);
  const again = await assets.load3dBundle(dir);
  assert.notEqual(again, bundle);
  assert.equal(again.xbx.length, bundle.xbx.length);
});

test("parked menu art drops its pixels and inflates them back from its deflated copy", demoOptions, async () => {
  const { assets } = await spiedAssets();
  const bg = "GRAPHICS\\GAME\\BKGNDS\\GAMEF.PSD";
  const other = "GRAPHICS\\GAME\\BKGNDS\\CMODE.PSD";
  const icon = "GRAPHICS\\GAME\\DOT.PSD";
  const [first, second, dot] = await Promise.all([assets.getPcgEntry(bg), assets.getPcgEntry(other), assets.getPcgEntry(icon)]);
  assert.ok(first && second && dot);
  const pixels = first.payload.slice();
  assert.equal(await assets.packUiTexture(bg), true);
  const large = (entry: { storedWidth: number; storedHeight: number }) => entry.storedWidth * entry.storedHeight >= 1024 * 1024;
  const parked = assets.parkUiTextures(large);
  // Only the deflated one is parked: CMODE has no copy yet and keeps its pixels, the icon is small.
  assert.deepEqual(parked.map(({ key }) => key), ["graphics/game/bkgnds/gamef.psd"]);
  assert.equal(first.payload.byteLength, 0, "the parked entry's pixels are dropped");
  assert.equal(assets.getLoadedUiTexture(bg), undefined);
  assert.equal(assets.getLoadedUiTexture(other), second);
  assert.ok(second.payload.byteLength > 0);
  assert.equal(assets.getLoadedUiTexture(icon), dot);
  // It comes back as the same entry with the same pixels; concurrent reads share one inflate.
  const [back, backAgain] = await Promise.all([assets.getPcgEntry(bg), assets.getPcgEntry(bg)]);
  assert.equal(back, first);
  assert.equal(backAgain, first);
  assert.ok(Buffer.from(first.payload).equals(Buffer.from(pixels)));
  assert.equal(assets.getLoadedUiTexture(bg), first);
  // Parking again reuses the copy: no second pack.
  assert.equal(assets.parkUiTextures(entry => entry === first).length, 1);
  assert.ok(Buffer.from((await assets.getPcgEntry(bg))!.payload).equals(Buffer.from(pixels)));
});
