import {
  loadDraftingTables, loadOvertakeTables, loadVehicleDatabases, parseCameraDatabase, parseEngineSoundDatabase, parseGameData,
  parseCompetitions, parseQuickRace, parseRacingLine, parseRulesDatabase, parseSurfaceDatabase, parseTrackConfig,
  parseTrackDatabase, parseVolumeDatabase, resolveCarConfig, type RacingLine, type ResolvedCarConfig,
  type TrackConfig, type TrackRecord,
} from "./formats/databases.js";
import { decodeTextureMip as decodeTextureMipRgba, parseTexturesDxt, type TextureArchive, type TextureRecord } from "./formats/dxt.js";
import { buildFontAtlas, parseFonts } from "./formats/fonts.js";
import {
  findPcgEntry, parsePcg, resolveUiTextureRef, type PcgCollection, type PcgEntry, type UiTextureTarget,
} from "./formats/pcg.js";
import { parseSpc, type SpcBank } from "./formats/spc.js";
import { parseTranslationTable } from "./formats/tlate.js";
import { collectUiNodes, indexUiTemplates, parseUiScript, type UiNode } from "./formats/uiScript.js";
import { parse3dObjDb, parseBinInfo, parseXbx, type BinInfo, type SceneDatabase } from "./formats/xbx.js";
import { parseFogConfig } from "./render/sceneRenderer.js";
import type { TrackMeshBytes } from "./render/trackGeometry.js";
import {
  HUD_MAP_TEXTURES, HUD_SPRITE_MANIFEST, type HudAtlas, type SpeedUnits,
} from "./ui/hudModel.js";
import { extractPcgEntries, PcgStreamPass } from "./formats/pcgExtract.js";
import { normalizeGamePath, type VirtualFileSystem } from "./vfs/types.js";

const ascii = "DATA/ASCII/";
const presetNumbers = [5, 6, 4, 1, 2, 3] as const;
export const demoTrackDirectory = "3DDATA/TRACKS/ENGAF";

export function trackDirectory(trackId: string): string {
  return `3DDATA/TRACKS/${trackId}`;
}

export interface TrackRuntimeData {
  readonly trackId: string;
  readonly racingLine: RacingLine;
  readonly trackConfig: TrackConfig;
  readonly fog: ReturnType<typeof parseFogConfig>;
}

const DEFAULT_TRACK_CONFIG: TrackConfig = {
  FOG: { density: 0, colour: [0, 0, 0] },
  CAR_HEADLIGHT_STRENGTH: 0,
  TRACK_WETNESS: 0,
  SUN_FLARE_SIZE: 0,
  HEAT_HAZE_STRENGTH: 0,
};

export interface DemoModelBundle {
  xbx: ReturnType<typeof parseXbx>;
  textures: TextureArchive;
  binInfo: BinInfo;
  scene: SceneDatabase;
}

/** A 3D bundle's mesh files, unparsed (the geometry worker parses them), and its parsed textures. */
export interface ModelSource {
  files: TrackMeshBytes;
  textures: TextureArchive;
}

async function readResource<T>(path: string, read: () => Promise<T>): Promise<T> {
  try {
    return await read();
  } catch (cause) {
    throw new Error(`Failed to load ${path}`, { cause });
  }
}

async function loadTrackRuntimeData(vfs: VirtualFileSystem, trackId: string): Promise<TrackRuntimeData> {
  const racingLinePath = `${ascii}TRACKS/${trackId}.DAT`;
  const configPath = `3DDATA/TRACKS/CONFIGS/${trackId}.cfg`;
  const [racingLine, environment] = await Promise.all([
    readResource(racingLinePath, async () => parseRacingLine(await vfs.readText(racingLinePath))),
    vfs.has(configPath)
      ? readResource(configPath, async () => {
        const content = await vfs.readText(configPath);
        return { trackConfig: parseTrackConfig(content), fog: parseFogConfig(content) };
      })
      : Promise.resolve({ trackConfig: DEFAULT_TRACK_CONFIG, fog: null }),
  ]);
  return { trackId, racingLine, ...environment };
}

async function loadTables(vfs: VirtualFileSystem) {
  const readText = <T>(path: string, parse: (text: string) => T) =>
    readResource(path, async () => parse(await vfs.readText(path)));
  const competitionsPath = ascii + "COMP.DAT";
  const [
    vehicles, tracks, surfaces, cameras, game, rules, quickRaces, engineSounds, volumes, competitions, overtake, drafting,
  ] =
    await Promise.all([
      loadVehicleDatabases(vfs),
      readText(ascii + "TRACKS.DAT", parseTrackDatabase),
      readText(ascii + "SURFACE.DAT", parseSurfaceDatabase),
      readText(ascii + "CAMERAS/CAMERAS.DAT", parseCameraDatabase),
      readText(ascii + "GAMEDATA.DAT", parseGameData),
      readText(ascii + "GAMEPLAY/RULES.DAT", parseRulesDatabase),
      Promise.all(presetNumbers.map(async number => ({
        number,
        ...await readText(ascii + `GAMEPLAY/QRACE_${number}.DAT`, parseQuickRace),
      }))),
      readText(ascii + "ENGSND.DAT", parseEngineSoundDatabase),
      readText(ascii + "VOLUMES.DAT", parseVolumeDatabase),
      // Shuffle Competition cups; a catalog without COMP.DAT simply has none.
      vfs.has(competitionsPath)
        ? readText(competitionsPath, parseCompetitions)
        : Promise.resolve(new Map() as ReturnType<typeof parseCompetitions>),
      // OVERTAKE's time limits, targets and spacings (DATA/ASCII/TUNING/OT*.DAT).
      loadOvertakeTables(vfs),
      // DRAFTING's time limits and AI power (DATA/ASCII/TUNING/DRTIME.DAT and DRMOD.DAT).
      loadDraftingTables(vfs),
    ]);
  const installedTracks = [...tracks.values()].filter(
    track => vfs.has(`${trackDirectory(track.id)}/3dobjs.xbx`) && vfs.has(`${ascii}TRACKS/${track.id}.DAT`),
  );
  const defaultTrackId = installedTracks.find(t => t.id.toUpperCase() === "ENGAF")?.id
    ?? installedTracks[0]?.id
    ?? "ENGAF";
  const defaultTrack = await loadTrackRuntimeData(vfs, defaultTrackId);
  return {
    vehicles, tracks, installedTracks, defaultTrackId, surfaces, cameras, game, rules, quickRaces, engineSounds, volumes,
    competitions, overtake, drafting,
    racingLine: defaultTrack.racingLine,
    trackConfig: defaultTrack.trackConfig,
    fog: defaultTrack.fog,
  };
}

async function loadInterfaceAssets(vfs: VirtualFileSystem) {
  const translationPaths = vfs.list("language/").filter(path => /^language\/tlate_[a-z0-9]+\.dat$/i.test(path));
  const scriptPaths = vfs.list("ui/").filter(path => /\.ui$/i.test(path));
  const [fonts, translations, scripts] = await Promise.all([
    readResource("FONTS/fontbase.dat and FONTS/fontdata.dat", async () => {
      const [base, data] = await Promise.all([
        vfs.readUnpacked("FONTS/fontbase.dat"), vfs.readUnpacked("FONTS/fontdata.dat"),
      ]);
      return parseFonts(base, data).map(buildFontAtlas);
    }),
    Promise.all(translationPaths.map(async path => {
      const language = normalizeGamePath(path).slice("language/tlate_".length, -".dat".length).toUpperCase();
      const table = await readResource(path, async () => parseTranslationTable(await vfs.readUnpacked(path)));
      return [language, table] as const;
    })),
    Promise.all(scriptPaths.map(async path =>
      [normalizeGamePath(path), await readResource(path, () => vfs.readText(path))] as const)),
  ]);
  return { fonts, translations: new Map(translations), scripts: new Map(scripts) };
}

/**
 * Wrap the top mip of a DXT1/DXT3 `textures.DXT` record as a PCG-shaped entry so the UI renderer can draw
 * it (e.g. the minimap's `MAP_TRACK` / `MAP_DOT`).
 */
export function textureRecordToPcgEntry(record: TextureRecord): PcgEntry {
  if (record.kind !== "texture") throw new Error(`Texture ${record.name} is a reference, not image data`);
  const mip = record.mips[0];
  if (!mip) throw new Error(`Texture ${record.name} has no mip levels`);
  if (record.storage !== "dxt3") {
    // Re-encode as raw BGR + inverted alpha, which decodePcgEntryRgba understands.
    const rgba = decodeTextureMipRgba(record);
    const payload = new Uint8Array(rgba.length);
    for (let i = 0; i < rgba.length; i += 4) {
      payload[i] = rgba[i + 2]!;
      payload[i + 1] = rgba[i + 1]!;
      payload[i + 2] = rgba[i]!;
      payload[i + 3] = 255 - rgba[i + 3]!;
    }
    return pcgShaped(record.name, "raw-bgr-inva", mip.width, mip.height, payload);
  }
  return pcgShaped(record.name, "dxt3", mip.width, mip.height, mip.data);
}

function pcgShaped(
  name: string, encoding: PcgEntry["encoding"], width: number, height: number, payload: Uint8Array,
): PcgEntry {
  return {
    name, offset: 0, spanSize: payload.length, paletteSelector: 0, encodingSelector: encoding === "dxt3" ? 1 : 0,
    encoding, storedWidth: width, storedHeight: height, logicalWidth: width, logicalHeight: height,
    tileColumns: 1, tileRows: 1, alphaFlag: true, declaredPayloadBytes: payload.length, extraBytes: 0, payload,
  };
}

/** Code-set textures fr3.exe assigns without a script reference (UI_PARITY_SPEC table B-T). */
export const CODE_SET_UI_TEXTURES = [
  "GRAPHICS\\GAME\\BKGNDS\\CAR.PSD",
  "GRAPHICS\\GAME\\CARGLOW.PSD",
  "GRAPHICS\\GAME\\DOT.PSD",
  "GRAPHICS\\GAME\\COMMON\\PC\\PCENTER.PSD",
  "GRAPHICS\\GAME\\COMMON\\PC\\PCESCAPE.PSD",
  "GRAPHICS\\GAME\\COMMON\\PC\\PCKEYC.PSD",
  "GRAPHICS\\GAME\\COMMON\\FORDRACE.PSD",
  "GRAPHICS\\GAME\\COMMON\\MODEICON\\RACING.PSD",
  "GRAPHICS\\GAME\\COMMON\\MODEICON\\BOOST.PSD",
  "GRAPHICS\\GAME\\COMMON\\MODEICON\\ELIMINAT.PSD",
  "GRAPHICS\\GAME\\COMMON\\MODEICON\\RACELINE.PSD",
  "GRAPHICS\\GAME\\COMMON\\MODEICON\\OVERT.PSD",
  "GRAPHICS\\GAME\\COMMON\\MODEICON\\CATCH.PSD",
] as const;

/** `graphics\\loading\\graphics` entries drawn by the loading screen (`0x4b7400`). */
export interface LoadingSprites {
  /** 1920×1080 background. */
  load: PcgEntry;
  /** Chaser segment drawn with alpha test GREATER while its alpha is above 179. */
  bar: PcgEntry;
  /** Chaser segment drawn with vertex alpha below that. */
  bar2: PcgEntry;
}

const PACK_CHUNK_BYTES = 1 << 20;
const NO_PIXELS = new Uint8Array(0);

interface ParkedUiTexture {
  entry: PcgEntry;
  blob: Blob;
  payloadBytes: number;
  restoring?: Promise<PcgEntry>;
}

/** Share concurrent requests and allow a failed read to be retried. */
function cached<T>(cache: Map<string, Promise<T>>, path: string, load: (path: string) => Promise<T>): Promise<T> {
  const key = normalizeGamePath(path);
  let pending = cache.get(key);
  if (!pending) {
    pending = readResource(key, () => load(key)).catch(error => {
      cache.delete(key);
      throw error;
    });
    cache.set(key, pending);
  }
  return pending;
}

export class DemoAssets {
  readonly installedCars: readonly ResolvedCarConfig[];
  readonly installedTracks: readonly TrackRecord[];
  readonly defaultTrackId: string;
  private readonly models = new Map<string, Promise<DemoModelBundle>>();
  private readonly modelSources = new Map<string, Promise<ModelSource>>();
  private readonly trackData = new Map<string, Promise<TrackRuntimeData>>();
  private readonly collections = new Map<string, Promise<PcgCollection>>();
  private readonly banks = new Map<string, Promise<SpcBank>>();
  private readonly hudAtlases = new Map<string, Promise<HudAtlas>>();
  private readonly hudMapTextures = new Map<string, Promise<ReadonlyMap<string, PcgEntry>>>();
  private readonly loadedUiTextures = new Map<string, PcgEntry>();
  /** Deflated copies of large front-end textures ({@link packUiTexture}), by registered key. */
  private readonly packedUiTextures = new Map<string, Blob>();
  /** Entries whose pixels {@link parkUiTextures} dropped, restored from their deflated copy on the next read. */
  private readonly parkedUiTextures = new Map<string, ParkedUiTexture>();
  /** Per front-end PCG: the streaming pass reading it, and the next one collecting requests it came too late for. */
  private readonly uiEntryPasses = new Map<string, { running?: PcgStreamPass; queued?: PcgStreamPass }>();
  private languageCode: string;

  private constructor(
    private readonly vfs: VirtualFileSystem,
    readonly tables: Awaited<ReturnType<typeof loadTables>>,
    private readonly interfaceAssets: Awaited<ReturnType<typeof loadInterfaceAssets>>,
  ) {
    this.installedCars = [...tables.vehicles.cars.values()]
      .map(car => resolveCarConfig(tables.vehicles, car.id))
      .filter(car => vfs.has(`${car.shapeFolder}/3dobjs.xbx`));
    this.installedTracks = tables.installedTracks;
    this.defaultTrackId = tables.defaultTrackId;
    this.trackData.set(
      normalizeGamePath(tables.defaultTrackId),
      Promise.resolve({
        trackId: tables.defaultTrackId,
        racingLine: tables.racingLine,
        trackConfig: tables.trackConfig,
        fog: tables.fog,
      }),
    );
    const [firstLanguage] = this.languages;
    if (!firstLanguage) throw new Error("Missing LANGUAGE/TLATE_*.DAT translation tables");
    this.languageCode = interfaceAssets.translations.has("EN") ? "EN" : firstLanguage;
  }

  loadTrackData(trackId: string): Promise<TrackRuntimeData> {
    return cached(this.trackData, trackId, () => loadTrackRuntimeData(this.vfs, trackId));
  }

  static async load(vfs: VirtualFileSystem): Promise<DemoAssets> {
    const [tables, interfaceAssets] = await Promise.all([loadTables(vfs), loadInterfaceAssets(vfs)]);
    return new DemoAssets(vfs, tables, interfaceAssets);
  }

  get fonts() { return this.interfaceAssets.fonts; }
  get quickRaces() { return this.tables.quickRaces; }
  /** `DATA/ASCII/COMP.DAT` competitions in file order (empty when the catalog has no COMP.DAT). */
  get competitions() { return this.tables.competitions; }
  get languages(): readonly string[] {
    const keys = [...this.interfaceAssets.translations.keys()];
    return keys.sort((a, b) => {
      const rank = (code: string) => (code === "EN" ? 0 : code === "US" ? 1 : 2);
      return rank(a) - rank(b) || a.localeCompare(b);
    });
  }
  get language(): string { return this.languageCode; }
  get translation() { return this.interfaceAssets.translations.get(this.languageCode)!; }
  get uiScripts(): ReadonlyMap<string, string> { return this.interfaceAssets.scripts; }

  setLanguage(language: string): void {
    const code = language.toUpperCase();
    if (!this.interfaceAssets.translations.has(code)) throw new Error(`Translation unavailable: ${language}`);
    this.languageCode = code;
  }

  readonly readUiScript = (path: string): string | undefined =>
    this.interfaceAssets.scripts.get(normalizeGamePath(path));

  loadPcg(path: string): Promise<PcgCollection> {
    return cached(this.collections, path, async key => parsePcg(await this.readUnpackedOnce(key)));
  }

  async getPcgEntry(textureEnumPath: string) {
    const target = resolveUiTextureRef(textureEnumPath);
    if (!target || !this.vfs.has(target.pcgPath)) return undefined;
    // A registered entry outlives its PCG once compactUiTextures has dropped the collection.
    const registered = this.loadedUiTextures.get(target.registeredKey);
    if (registered) return registered;
    const parked = this.parkedUiTextures.get(target.registeredKey);
    if (parked) return this.unparkUiTexture(target.registeredKey, parked);
    const entry = await this.readUiEntry(target);
    if (!entry) return undefined;
    // A concurrent read of the same key may have registered first: keep one entry per key.
    const winner = this.loadedUiTextures.get(target.registeredKey) ?? entry;
    this.loadedUiTextures.set(target.registeredKey, winner);
    return winner;
  }

  /**
   * Read one UI texture entry. A front-end PCG (`GRAPHICS/GAME/...`) is not inflated whole: entries are copied out
   * of the zlib stream as it inflates (`PcgStreamPass`), cropped to the texels that can be sampled, and requests
   * made in the same tick share one pass, as do later ones the running pass has not reached yet. Other PCGs, and
   * any PCG already loaded whole, are read through `loadPcg`.
   */
  private readUiEntry(target: UiTextureTarget): Promise<PcgEntry | undefined> {
    const key = normalizeGamePath(target.pcgPath);
    const whole = this.collections.get(key);
    if (whole || !key.startsWith("graphics/game/")) {
      return (whole ?? this.loadPcg(key)).then(collection => findPcgEntry(collection, target.entryName));
    }
    const passes = this.uiEntryPasses.get(key) ?? {};
    this.uiEntryPasses.set(key, passes);
    const joined = passes.running?.request(target.entryName);
    if (joined) return joined;
    if (!passes.queued) {
      const pass = new PcgStreamPass({ cropToLogical: true });
      passes.queued = pass;
      // Start after this tick's requests have joined it, and after the running pass (one inflate per file).
      const previous = passes.running?.finished ?? Promise.resolve();
      void previous.then(() => this.runUiEntryPass(key, passes, pass));
    }
    return passes.queued.request(target.entryName)!;
  }

  private async runUiEntryPass(
    key: string, passes: { running?: PcgStreamPass; queued?: PcgStreamPass }, pass: PcgStreamPass,
  ): Promise<void> {
    passes.running = pass;
    if (passes.queued === pass) passes.queued = undefined;
    try {
      const file = await readResource(key, () => this.vfs.readBytes(key)).catch(error => {
        pass.abort(error);
        return undefined;
      });
      if (file) await pass.run(file).catch(() => undefined); // Each request rejects on its own.
    } finally {
      if (passes.running === pass) passes.running = undefined;
      if (!passes.running && !passes.queued) this.uiEntryPasses.delete(key);
    }
  }

  /**
   * Let the file system drop its copy of a front-end PCG's compressed bytes (`HttpVfs` keeps every file it
   * fetched), once the entries the front end needs from it are registered. A later read fetches it again.
   */
  releaseUiPcgFile(pcgPath: string): void {
    const key = normalizeGamePath(pcgPath);
    if (!this.uiEntryPasses.has(key)) this.vfs.forget?.(key);
  }

  async getLoadingSprite(name: string) {
    return findPcgEntry(await this.loadPcg("GRAPHICS/LOADING/graphics.pcg"), name);
  }

  async getHudSprite(collection: string, name: string) {
    return findPcgEntry(await this.loadPcg(`GRAPHICS/HUD/${collection}/graphics.pcg`), name);
  }

  /** The three loading-screen sprites (`LOAD`, `_LOADBAR`, `_LOADBR2`). Throws if any is missing. */
  async loadLoadingSprites(): Promise<LoadingSprites> {
    const path = "GRAPHICS/LOADING/graphics.pcg";
    const names = ["Load", "_loadbar", "_loadbr2"] as const;
    const whole = this.collections.get(normalizeGamePath(path));
    // Streamed and cropped like the menus' art: LOAD is 1920×1080 stored as 2048×2048 with a second plane, so the
    // inflated file is 33.6 MB and the three sprites keep 8.3 MB.
    let found: ReadonlyMap<string, PcgEntry | undefined>;
    if (whole) {
      const pcg = await whole;
      found = new Map(names.map(name => [name, findPcgEntry(pcg, name)]));
    } else {
      found = await readResource(path, async () => extractPcgEntries(await this.vfs.readBytes(path), names, {
        cropToLogical: true,
      }));
    }
    if (!whole) this.vfs.forget?.(path);
    const get = (name: typeof names[number]) => {
      const entry = found.get(name);
      if (!entry) throw new Error(`Missing GRAPHICS/LOADING/graphics.pcg entry ${name}`);
      return entry;
    };
    return { load: get("Load"), bar: get("_loadbar"), bar2: get("_loadbr2") };
  }

  /**
   * Load (once per units setting) every sprite the fr3.exe RACING / RACING_BOOST HUD draws:
   * GENERIC, PANEL, REV, NUMBERS, the chosen MPH or KPH speedo numerals, and `MAP_TRACK` / `MAP_DOT` from
   * `3DDATA/MISC/textures.DXT`. Throws if any sprite is missing rather than silently falling back.
   */
  loadHudAtlas(units: SpeedUnits = "MPH"): Promise<HudAtlas> {
    return cached(this.hudAtlases, units, async () => {
      const sprites = new Map<string, PcgEntry>();
      const collections = (["GENERIC", "PANEL", "REV", "NUMBERS", units] as const);
      await Promise.all(collections.map(async collection => {
        const pcg = await this.loadPcg(`GRAPHICS/HUD/${collection}/graphics.pcg`);
        for (const name of HUD_SPRITE_MANIFEST[collection]) {
          // Exact (case-insensitive) match only: the 8-character fallback would alias spdn140m/spdn140k etc.
          const entry = pcg.entries.find(candidate => candidate.name.toLowerCase() === name.toLowerCase());
          if (!entry) throw new Error(`Missing HUD sprite GRAPHICS/HUD/${collection}/${name}`);
          sprites.set(`${collection}/${name}`, entry);
        }
      }));
      for (const [name, entry] of await this.loadHudMapTextures()) sprites.set(`MISC/${name}`, entry);
      const glyph = (name: string) => sprites.get(`NUMBERS/${name}`);
      const numerals: Record<string, PcgEntry | undefined> = {
        "/": glyph("slash"), ".": glyph("fullstop"), ":": glyph("colon"), R: glyph("R"), N: glyph("N"),
      };
      for (let digit = 0; digit < 10; digit++) numerals[String(digit)] = glyph(String(digit));
      return { units, sprites, numerals };
    });
  }

  /**
   * The minimap textures from `3DDATA/MISC/textures.DXT`, converted once and shared by the MPH and KPH atlases
   * (the PCG collections are shared through `loadPcg`), so a units swap only changes the speedo dial sprites.
   */
  private loadHudMapTextures(): Promise<ReadonlyMap<string, PcgEntry>> {
    return cached(this.hudMapTextures, "3DDATA/MISC/textures.DXT", async path => {
      const misc = parseTexturesDxt(await this.readUnpackedOnce(path));
      const entries = new Map<string, PcgEntry>();
      for (const name of HUD_MAP_TEXTURES) {
        const record = misc.textures.find(texture => texture.name === name && texture.kind === "texture");
        if (!record) throw new Error(`Missing 3DDATA/MISC/textures.DXT texture ${name}`);
        entries.set(name, textureRecordToPcgEntry(record));
      }
      return entries;
    });
  }

  /**
   * Every distinct `:TEXTURE_ENUM` / `:CREATE_TEXTURE_GRAPHIC` target referenced by the given UI scripts
   * (templates from `UI/COMOBJ/COMOBJ.UI` and `UI/STD_OBJS.UI` are applied, as `UiScreenInstance` does), plus
   * the PCG paths of `:CREATE_TEXTURE_GRAPHIC_COLLECTION` declarations.
   */
  collectUiTextureRefs(scriptPaths: Iterable<string>, extra: Iterable<string> = []): UiTextureTarget[] {
    return this.collectUiTextureRefsAndCollections(scriptPaths, extra).targets;
  }

  private collectUiTextureRefsAndCollections(scriptPaths: Iterable<string>, extra: Iterable<string>) {
    const targets = new Map<string, UiTextureTarget>();
    const collections = new Set<string>();
    const add = (raw: string | null | undefined) => {
      const target = raw ? resolveUiTextureRef(raw) : null;
      if (target && this.vfs.has(target.pcgPath)) targets.set(target.registeredKey, target);
    };
    const templates = new Map<string, UiNode>();
    for (const common of ["UI/COMOBJ/COMOBJ.UI", "UI/STD_OBJS.UI"]) {
      const source = this.readUiScript(common);
      if (source !== undefined) {
        indexUiTemplates(parseUiScript(source, { readFile: this.readUiScript, templates }).roots, templates);
      }
    }
    for (const path of scriptPaths) {
      const source = this.readUiScript(path);
      if (source === undefined) continue;
      const parsed = parseUiScript(source, { readFile: this.readUiScript, templates });
      for (const node of collectUiNodes(parsed.roots)) add(node.textureEnum);
      for (const resource of parsed.resources) {
        if (resource.kind === "graphic") add(resource.path);
        else {
          const target = resolveUiTextureRef(resource.path);
          if (target && this.vfs.has(target.pcgPath)) collections.add(target.pcgPath);
        }
      }
    }
    for (const raw of extra) add(raw);
    return { targets: [...targets.values()], collections: [...collections] };
  }

  /**
   * Resolve and cache every texture referenced by the given UI scripts (plus `extra` code-set textures, e.g.
   * {@link CODE_SET_UI_TEXTURES}) so screens open with zero lazy pop-in. Whole `:CREATE_TEXTURE_GRAPHIC_COLLECTION`
   * PCGs are registered too. Returns the entries keyed by registered key (lowercase, forward slashes, `.psd`),
   * which is also what {@link getLoadedUiTexture} reads.
   */
  async preloadUiTextures(
    scriptPaths: Iterable<string>, extra: Iterable<string> = [],
  ): Promise<ReadonlyMap<string, PcgEntry>> {
    const loaded = new Map<string, PcgEntry>();
    const { targets, collections } = this.collectUiTextureRefsAndCollections(scriptPaths, extra);
    // Each PCG loads independently: one unreadable collection must not keep every other texture unsized.
    const results = await Promise.allSettled([
      ...targets.map(async target => {
        // A registered entry needs no read (its PCG may have been dropped by compactUiTextures).
        const read = this.loadedUiTextures.get(target.registeredKey) ?? await this.readUiEntry(target);
        const entry = read && (this.loadedUiTextures.get(target.registeredKey) ?? read);
        if (entry) {
          loaded.set(target.registeredKey, entry);
          this.loadedUiTextures.set(target.registeredKey, entry);
        }
      }),
      ...collections.map(async pcgPath => {
        const dir = pcgPath.slice(0, pcgPath.lastIndexOf("/"));
        for (const entry of (await this.loadPcg(pcgPath)).entries) {
          const key = `${dir}/${entry.name.toLowerCase()}.psd`;
          loaded.set(key, entry);
          this.loadedUiTextures.set(key, entry);
        }
      }),
    ]);
    const failures = results.flatMap(result => result.status === "rejected" ? [result.reason as unknown] : []);
    if (failures.length) {
      // Everything that did load is registered above; report the failures to the caller.
      throw new AggregateError(failures, `Failed to preload ${failures.length} UI texture collection(s)`);
    }
    return loaded;
  }

  /** The targets whose PCG is installed but which are not registered yet (what a screen still has to load). */
  unloadedUiTextures(targets: Iterable<UiTextureTarget>): UiTextureTarget[] {
    return [...targets].filter(target => !this.loadedUiTextures.has(target.registeredKey) && this.vfs.has(target.pcgPath));
  }

  /**
   * Copy every registered UI texture out of its inflated `GRAPHICS/GAME/...` PCG and drop those PCGs from the
   * cache, so the entries nothing registered can be garbage collected (BKGNDS inflates to ~307 MB, of which the
   * front end uses ~107 MB). Each entry keeps its identity, so textures the UI renderer has uploaded stay keyed by
   * it; only `payload` becomes a tight copy. Collections still loading are awaited first. A later lookup of an
   * entry that was never registered reads its PCG again. HUD and loading-screen PCGs are left as they are.
   * `pcgPaths` limits it to those PCGs (call it once every entry the front end needs from them is registered).
   * Returns the inflated bytes the dropped collections held and the bytes the copies keep.
   */
  async compactUiTextures(pcgPaths?: Iterable<string>): Promise<{ collectionBytes: number; retainedBytes: number }> {
    const only = pcgPaths && new Set([...pcgPaths].map(normalizeGamePath));
    const paths = new Set<string>();
    for (const key of this.loadedUiTextures.keys()) {
      const target = resolveUiTextureRef(key);
      const path = target && normalizeGamePath(target.pcgPath);
      if (path?.startsWith("graphics/game/") && this.collections.has(path) && (!only || only.has(path))) paths.add(path);
    }
    const settled = await Promise.allSettled([...paths].map(path => this.collections.get(path)!));
    const buffers = new Set<ArrayBufferLike>();
    for (const result of settled) {
      const first = result.status === "fulfilled" ? result.value.entries[0] : undefined;
      if (first) buffers.add(first.payload.buffer);
    }
    let retainedBytes = 0;
    for (const entry of new Set(this.loadedUiTextures.values())) {
      if (!buffers.has(entry.payload.buffer)) continue;
      entry.payload = entry.payload.slice();
      retainedBytes += entry.payload.byteLength;
    }
    for (const path of paths) this.collections.delete(path);
    let collectionBytes = 0;
    for (const buffer of buffers) collectionBytes += buffer.byteLength;
    return { collectionBytes, retainedBytes };
  }

  /**
   * Keep a deflated copy of a registered front-end texture (a Shuffle background: 8.3 MB of pixels, 0.6–1.8 MB
   * deflated), so {@link parkUiTextures} can drop its pixels and {@link getPcgEntry} restore them without reading
   * the PCG again. The input is fed 1 MiB at a time, each step in its own task, so menus keep drawing. Resolves
   * false where `CompressionStream` is missing or the entry is gone.
   */
  async packUiTexture(registeredKey: string): Promise<boolean> {
    const key = normalizeGamePath(registeredKey);
    if (this.packedUiTextures.has(key)) return true;
    const entry = this.loadedUiTextures.get(key);
    if (!entry || typeof CompressionStream !== "function") return false;
    const bytes = entry.payload;
    let offset = 0;
    const source = new ReadableStream<BufferSource>({
      async pull(controller) {
        if (offset > 0) await new Promise(resolve => setTimeout(resolve, 0));
        if (offset >= bytes.length) {
          controller.close();
          return;
        }
        // A view, not a copy: the compressor reads it before the next step.
        controller.enqueue(bytes.subarray(offset, offset + PACK_CHUNK_BYTES) as Uint8Array<ArrayBuffer>);
        offset += PACK_CHUNK_BYTES;
      },
    });
    const packed = await new Response(source.pipeThrough(new CompressionStream("deflate-raw"))).blob();
    // Parked or replaced meanwhile: the copy is of pixels nothing registers any more.
    if (this.loadedUiTextures.get(key) !== entry || entry.payload !== bytes) return false;
    this.packedUiTextures.set(key, packed);
    return true;
  }

  /**
   * Drop the pixels of the registered front-end textures `drop` selects that have a deflated copy
   * ({@link packUiTexture}), and unregister them: each entry's `payload` is emptied, and the next
   * {@link getPcgEntry} inflates it back into the same entry. Entries without a copy stay as they are, so nothing
   * parked ever has to be downloaded again. Returns the parked keys and entries (to release their GPU textures).
   */
  parkUiTextures(drop: (entry: PcgEntry) => boolean): { key: string; entry: PcgEntry }[] {
    const parked: { key: string; entry: PcgEntry }[] = [];
    for (const [key, entry] of this.loadedUiTextures) {
      const blob = this.packedUiTextures.get(key);
      if (!blob || !drop(entry)) continue;
      this.parkedUiTextures.set(key, { entry, blob, payloadBytes: entry.payload.byteLength });
      entry.payload = NO_PIXELS;
      parked.push({ key, entry });
    }
    for (const { key } of parked) this.loadedUiTextures.delete(key);
    return parked;
  }

  /** Inflate a parked entry's pixels back into it and register it again (concurrent callers share one inflate). */
  private unparkUiTexture(key: string, parked: ParkedUiTexture): Promise<PcgEntry> {
    parked.restoring ??= (async () => {
      try {
        const inflated = new Response(parked.blob.stream().pipeThrough(new DecompressionStream("deflate-raw")));
        const payload = new Uint8Array(await inflated.arrayBuffer());
        if (payload.byteLength !== parked.payloadBytes) {
          throw new Error(`Parked texture ${key} inflated to ${payload.byteLength} bytes, expected ${parked.payloadBytes}`);
        }
        parked.entry.payload = payload;
      } catch {
        // Should the copy fail to inflate, read the entry out of its PCG as if it had never been packed.
        this.packedUiTextures.delete(key);
        this.parkedUiTextures.delete(key);
        const target = resolveUiTextureRef(key);
        const entry = target && await this.readUiEntry(target);
        if (!entry) throw new Error(`Missing UI texture ${key}`);
        parked.entry.payload = entry.payload;
        if (entry.payloadWidth !== undefined) parked.entry.payloadWidth = entry.payloadWidth;
        if (entry.payloadHeight !== undefined) parked.entry.payloadHeight = entry.payloadHeight;
      }
      if (this.parkedUiTextures.get(key) === parked) this.parkedUiTextures.delete(key);
      this.loadedUiTextures.set(key, parked.entry);
      return parked.entry;
    })();
    return parked.restoring;
  }

  /** Synchronous lookup of a texture already resolved by {@link preloadUiTextures} / {@link getPcgEntry}. */
  getLoadedUiTexture(textureRef: string): PcgEntry | undefined {
    const target = resolveUiTextureRef(textureRef);
    return target ? this.loadedUiTextures.get(target.registeredKey) : undefined;
  }

  /** Pixel size of a loaded UI texture, for `UiScreenInstance` `getTextureSize` (AUTOSIZE / STRETCH_GRAPHIC 0). */
  readonly getUiTextureSize = (textureRef: string): { width: number; height: number } | undefined => {
    const entry = this.getLoadedUiTexture(textureRef);
    return entry && { width: entry.logicalWidth, height: entry.logicalHeight };
  };

  load3dBundle(dir: string): Promise<DemoModelBundle> {
    return cached(this.models, dir.replace(/[\\/]+$/, ""), async key => {
      const read = (file: string) => this.readUnpackedOnce(`${key}/${file}`);
      const [objects, vertices, textures, info, scene] = await Promise.all([
        read("3dobjs.xbx"), read("3dobjsp.xbx"), read("textures.dxt"), read("bininfo.bin"), read("3dobjdb.bin"),
      ]);
      const binInfo = parseBinInfo(info);
      return {
        xbx: parseXbx(objects, vertices),
        textures: parseTexturesDxt(textures),
        binInfo,
        scene: parse3dObjDb(scene, binInfo),
      };
    });
  }

  /**
   * A car's mesh files, unpacked but unparsed, and its parsed textures, cached until {@link release3dBundle}: what the
   * geometry worker compiles each of its liveries from (see `GeometryCompiler`) and the main thread uploads.
   */
  loadModelSource(dir: string): Promise<ModelSource> {
    return cached(this.modelSources, dir.replace(/[\\/]+$/, ""), async key => {
      const { textures, ...files } = await this.read3dBundleFiles(key);
      return { files, textures: parseTexturesDxt(textures) };
    });
  }

  /**
   * A 3D bundle's files, unpacked but neither parsed nor cached: for the track, whose meshes the geometry worker parses
   * and compiles (see `TrackCompiler`). `textures` is the bundle's `textures.dxt`.
   */
  async read3dBundleFiles(dir: string): Promise<TrackMeshBytes & { textures: Uint8Array }> {
    const key = dir.replace(/[\\/]+$/, "");
    const read = (file: string) => this.readUnpackedOnce(`${key}/${file}`);
    const [objects, vertices, textures, info, scene] = await Promise.all([
      read("3dobjs.xbx"), read("3dobjsp.xbx"), read("textures.dxt"), read("bininfo.bin"), read("3dobjdb.bin"),
    ]);
    return { objects, vertices, textures, info, scene };
  }

  loadSpc(path: string): Promise<SpcBank> {
    return cached(this.banks, path, async key => parseSpc(await this.readUnpackedOnce(key)));
  }

  /**
   * Drop a parsed 3D bundle and its {@link loadModelSource} files (a car's, once its compiled models are dropped), so
   * its meshes and texture data can be collected. A later {@link load3dBundle} or {@link loadModelSource} reads it again.
   */
  release3dBundle(dir: string): void {
    const key = normalizeGamePath(dir.replace(/[\\/]+$/, ""));
    this.models.delete(key);
    this.modelSources.delete(key);
  }

  /**
   * Inflate a file for a parser whose result is cached here, and let the file system drop its compressed copy
   * (`HttpVfs` keeps every file it fetched): the parsed result is what stays. A later read fetches it again.
   */
  private async readUnpackedOnce(path: string): Promise<Uint8Array> {
    const bytes = await this.vfs.readUnpacked(path);
    this.vfs.forget?.(path);
    return bytes;
  }
}
