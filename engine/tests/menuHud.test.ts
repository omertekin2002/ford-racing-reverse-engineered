import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { parseCompetitions } from "../src/formats/databases";
import { parseTranslationTable } from "../src/formats/tlate";
import { InputManager, type MenuInput } from "../src/input/inputManager";
import { buildHudViewModel, formatRaceTime, formatResultsRowTimes } from "../src/ui/hudModel";
import { CUP_PROGRESS_KEY } from "../src/game/cupProgress";
import { cupDefinitions, isCupPlayable, type CupDefinition } from "../src/game/cupSession";
import {
  MENU_SCREEN_SCRIPTS, MenuController, type MenuAction, type MenuCommand, type MenuControllerOptions, type MenuCup,
  type MenuSceneAction, type MenuState, type RaceSetup, type RaceStanding,
} from "../src/ui/menuController";
import { UiScreenInstance } from "../src/ui/uiRuntime";

const button = (id: string, x: number, y: number) => `
  :TYPE UI_TYPE_BUTTON
  :OBJECT_ID ${id}
  :POSITION_START ${x} ${y}
  :POSITION_END ${x} ${y}
  :SIZE .125 .125
  :TEXT ${id}
`;

test("screen interpolates nested rectangles and delayed color, then reverses on exit", () => {
  const screen = new UiScreenInstance(`
    :TYPE UI_TYPE_SCREEN
    :OBJECT_ID internal
    :POSITION_START -.5 0
    :POSITION_END 0 0
    :SIZE_START .5 .5
    :SIZE_END 1 1
    :OFFSET_TIME .25
    :TIME_LENGTH .5
    :S{*****>>>
      :TYPE UI_TYPE_GRAPHIC
      :OBJECT_ID emblem
      :POSITION_START .5 .25
      :POSITION_END .5 .25
      :SIZE .5 .25
      :OFFSET_TIME .25
      :TIME_LENGTH .5
      :COLOUR_START 0 40 80 0
      :COLOUR_END 200 120 160 200
      :TEXTURE_ENUM Art\\Emblem.psd
      :FLIP_GRAPHIC 1 0
      :STRETCH_GRAPHIC 1
    :E}*****<<<
  `, {}, "screens/alias.ui");
  assert.equal(screen.id, "internal");
  assert.equal(screen.path, "screens/alias.ui");
  assert.equal(screen.isExitComplete(), false);
  screen.update(.125);
  assert.deepEqual(screen.getDrawItems()[0]?.rect, { x: -.25, y: .125, width: .25, height: .125 });
  screen.update(.375);

  const item = screen.getDrawItems()[0]!;
  assert.deepEqual(item.rect, { x: .125, y: .1875, width: .375, height: .1875 });
  assert.deepEqual(item.color, [100, 80, 120, 100]);
  assert.deepEqual(item.flip, [true, false]);
  assert.equal(item.stretch, true);
  assert.equal(item.textureRef?.pcgPath, "art/graphics.pcg");

  screen.startExit();
  screen.update(.25);
  assert.equal(screen.getDrawItems()[0]?.rect.x, -.25);
  assert.equal(screen.isExitComplete(), false);
  screen.update(.25);
  assert.equal(screen.isExitComplete(), true);
});

test("screen loads common templates and includes, resolves translations and accepts text overrides", () => {
  const common = `
    :TYPE UI_TYPE_TEXT
    :OBJECT_ID header
    :FONT 2
    :FONT_COLOUR 10 20 30 255
    :TEXT TITLE_KEY
    :TEXT_JUSTIFY 5
    :WORD_WRAP 1
    :JUSTIFY_OFFSET .125 .25
  `;
  const files = new Map([
    ["shared/header.ui", common],
    ["screens/lobby.ui", ":READ_SCRIPT_FILE screens/fragment.ui"],
    ["screens/fragment.ui", ":INHERIT header :OBJECT_ID heading"],
  ]);
  const translation = parseTranslationTable(Buffer.concat([
    Buffer.from([0xff, 0xfe]), Buffer.from("title_key Track~day|Welcome\r\n", "utf16le"),
  ]));
  const screen = UiScreenInstance.load("screens/lobby.ui", {
    readFile: name => files.get(name), commonPaths: ["shared/header.ui"], translation,
  });
  const item = screen.getDrawItems()[0]!;
  assert.equal(item.text, "Track~day|Welcome");
  assert.equal(item.font, 2);
  assert.equal(item.textJustify, 5);
  assert.equal(item.wordWrap, true);
  assert.deepEqual(item.justifyOffset, [.125, .25]);
  assert.deepEqual(item.textColor, [10, 20, 30, 255]);
  assert.equal(screen.setNodeTextRaw("HEADING", "TITLE_KEY"), true);
  assert.equal(screen.getDrawItems()[0]?.text, "TITLE_KEY");
  assert.equal(screen.setNodeText("heading", "title_key"), true);
  assert.equal(screen.getDrawItems()[0]?.text, "Track~day|Welcome");
  screen.setNodeTexture("heading", "icons/flag.psd");
  assert.equal(screen.getDrawItems()[0]?.textureRef?.entryName, "flag");
  screen.setNodeVisible("heading", false);
  assert.deepEqual(screen.getDrawItems(), []);
  assert.throws(() => UiScreenInstance.load("missing.ui", { readFile: name => files.get(name) }), /Missing UI script/);
});

test("screen follows linked focus past unavailable buttons and uses nearest fallback for missing links", () => {
  const screen = new UiScreenInstance(`
    ${button("a", 0, 0)}
    ${button("b", .25, 0)}
    ${button("c", .5, 0)}
    ${button("d", .5, .5)}
    :CONNECTION a none none none b
    :CONNECTION b none none none c
    :CONNECTION c none none none a
  `);
  assert.equal(screen.getFocusedId(), "a");
  screen.setNodeEnabled("b", false);
  assert.equal(screen.moveFocus("right"), "c");
  assert.equal(screen.moveFocus("down"), "d");
  assert.equal(screen.moveFocus("up"), "c");
  screen.setNodeVisible("c", false);
  assert.equal(screen.getFocusedId(), "a");
  assert.equal(screen.moveFocus("right"), "a");
  assert.equal(screen.setFocus("b"), false);
  assert.equal(screen.setFocus("D"), true);
  assert.equal(screen.getDrawItems().find(item => item.id === "d")?.highlighted, true);
});

test("pointer input hits the topmost available button and ignores outside coordinates", () => {
  const screen = new UiScreenInstance(button("under", .25, .25) + button("over", .25, .25));
  assert.equal(screen.pointerMove(.3, .3), "over");
  assert.equal(screen.getFocusedId(), "over");
  screen.setNodeEnabled("over", false);
  assert.equal(screen.pointerClick(.3, .3), "under");
  assert.equal(screen.pointerClick(.6, .6), null);
  assert.equal(screen.hitTest(NaN, .3), null);
  screen.startExit();
  assert.equal(screen.pointerClick(.3, .3), null);
});

test("absolute child geometry normalizes pixels while preserving the parent origin", () => {
  const screen = new UiScreenInstance(`
    :TYPE UI_TYPE_AREA
    :POSITION_START .25 .5
    :SIZE .5 .25
    :S{*****>>>
      :TYPE UI_TYPE_GRAPHIC
      :OBJECT_ID badge
      :POSITION_START 40 20
      :SIZE 2 1
      :AUTOSIZE 1
      :TEXTURE_ENUM Icons/badge.psd
    :E}*****<<<
  `, {
    viewport: { width: 800, height: 400 },
    isAbsolute: node => node.objectId === "badge",
    intrinsicSize: () => ({ width: 20, height: 10 }),
  });
  assert.deepEqual(screen.getDrawItems()[0]?.rect, { x: .3, y: .55, width: .05, height: .025 });
});

const car = { id: "compact", name: "Compact", liveries: ["blue", "green"] };
const secondCar = { id: "roadster", name: "Roadster", liveries: [] };
const preset: RaceSetup = {
  trackId: "club", carId: car.id, laps: 2, difficulty: "MEDIUM", mode: "RACING", transmission: "AUTO",
};

function menuOptions(patch: Partial<MenuControllerOptions> = {}): MenuControllerOptions {
  return {
    cars: [car, secondCar], trackId: "club", languages: ["en", "es"],
    ...patch,
  };
}

function scene(actions: readonly MenuAction[]) {
  return {
    screen: new UiScreenInstance(actions.map((action, index) => button(action, 0, index / 4)).join("")),
    actions: Object.fromEntries(actions.map(action => [action, action])),
  };
}

test("menu routes input through scenes, launches a car, pauses, resumes and shows standings", () => {
  const controller = new MenuController(menuOptions({
    createScene: state => {
      if (state === "MAIN_MENU") return scene(["select-car", "options"]);
      if (state === "CAR_SELECT") return scene(["next-livery", "launch"]);
      return undefined;
    },
  }));
  const input = new InputManager();
  const tick = (menu: Partial<MenuInput> = {}, pause = false) => {
    const frame = input.poll(0);
    controller.update(1 / 60, {
      driving: { ...frame.driving, pausePressed: pause },
      menu: { ...frame.menu, ...menu },
    });
  };
  assert.equal(controller.getView().state, "START");
  tick({ pointerClicked: true });
  assert.equal(controller.getView().state, "MAIN_MENU");
  tick({ confirm: true });
  assert.equal(controller.getView().state, "CAR_SELECT");
  assert.deepEqual(controller.drainCommands().at(-1), {
    type: "TurntableCarRequest", carId: "compact", livery: "blue",
  });

  tick({ confirm: true });
  controller.updateRaceOptions({ laps: 20, difficulty: "HARD", mode: "RACING_BOOST" });
  tick({ pointerClicked: true, pointerX: .05, pointerY: .3 });
  assert.equal(controller.getView().state, "LOADING");
  const launch = controller.drainCommands().find(command => command.type === "LaunchRaceRequest");
  assert.ok(launch && launch.type === "LaunchRaceRequest");
  assert.deepEqual(launch.setup, {
    trackId: "club", carId: "compact", livery: "green", laps: 9,
    difficulty: "HARD", mode: "RACING_BOOST", transmission: "AUTO",
    opponents: 5, fieldType: "MIX", catchUp: false, opponentIds: undefined,
  });
  assert.equal(controller.setLoadProgress(launch.requestId, .4), true);
  assert.equal(controller.setLoadProgress(launch.requestId, .2), true);
  assert.equal(controller.getView().progress, .4);
  assert.equal(controller.completeLoad(launch.requestId), true);
  assert.equal(controller.getView().state, "IN_GAME");
  tick({}, true);
  assert.equal(controller.getView().state, "PAUSE");
  // Pressing P (pausePressed without menu.back) while paused unpauses back to IN_GAME.
  tick({}, true);
  assert.deepEqual(controller.drainCommands().at(-1), { type: "ResumeRace" });
  assert.equal(controller.getView().state, "IN_GAME");
  tick({}, true);
  assert.equal(controller.getView().state, "PAUSE");
  controller.activate("options");
  assert.equal(controller.getView().state, "OPTIONS");
  tick({ back: true });
  assert.equal(controller.getView().state, "PAUSE");
  controller.activate("resume");
  assert.deepEqual(controller.drainCommands().at(-1), { type: "ResumeRace" });
  assert.equal(controller.getView().state, "IN_GAME");

  const results = [{
    carId: "compact", carName: "Compact", totalSeconds: 132, bestLapSeconds: 42, gapSeconds: 0,
  }];
  assert.equal(controller.finishRace(results), true);
  // fr3: UI_MODULE_RACE_RESULTS (RCRES.UI) comes first; its DONE opens UI_MODULE_RACE_END (RCEND.UI).
  assert.equal(controller.getView().state, "RESULTS");
  assert.deepEqual(controller.getView().standings, results);
  tick({ confirm: true });
  assert.equal(controller.getView().state, "RACE_END");
  controller.activate("standings");
  assert.equal(controller.getView().state, "RESULTS");
  controller.activate("continue");
  assert.equal(controller.getView().state, "RACE_END");
  controller.activate("quit");
  assert.equal(controller.getView().state, "MAIN_MENU");
  assert.deepEqual(controller.drainCommands().at(-1), { type: "QuitToMenu" });
});

test("quick races rotate configured presets and restart keeps the same setup", () => {
  const controller = new MenuController(menuOptions({
    quickRaces: [preset, { ...preset, carId: secondCar.id }],
  }));
  controller.continueFromStart();
  controller.activate("quick-race");
  const launch = controller.drainCommands().at(-1);
  assert.ok(launch?.type === "LaunchRaceRequest");
  controller.completeLoad(launch.requestId);
  controller.finishRace([]);
  controller.activate("restart");
  const restart = controller.drainCommands().at(-1);
  assert.ok(restart?.type === "RestartRace");
  assert.deepEqual(restart.setup, launch.setup);
  assert.equal(controller.completeLoad(launch.requestId), false);
  assert.equal(controller.completeLoad(restart.requestId), true);
  controller.finishRace([]);
  controller.activate("quick-race");
  const next = controller.drainCommands().at(-1);
  assert.ok(next?.type === "LaunchRaceRequest");
  assert.equal(next.setup.carId, secondCar.id);
  controller.failLoad(next.requestId, "Track could not be loaded");
  assert.equal(controller.getView().loadingError, "Track could not be loaded");
  assert.equal(controller.completeLoad(next.requestId), false);
  controller.activate("back");
  assert.equal(controller.getView().state, "MAIN_MENU");
  assert.equal(controller.setLoadProgress(next.requestId, 1), false);
});

test("menu persists validated preferences and delegates key bindings", () => {
  const records = new Map<string, string>();
  const input = {
    getBinding: () => ["KeyW"],
    setBinding: (action: string, codes: readonly string[]) => {
      assert.equal(action, "throttle");
      assert.deepEqual(codes, ["ArrowUp"]);
    },
  };
  const options = menuOptions({
    storage: {
      getItem: key => records.get(key) ?? null,
      setItem: (key, value) => { records.set(key, value); },
    },
    input,
    createScene: state => state === "OPTIONS" ? {
      screen: new UiScreenInstance(button("metric", 0, 0)),
      actions: { metric: { settings: { speedUnits: "KPH" } } },
    } : undefined,
  });
  const controller = new MenuController(options);
  controller.continueFromStart();
  controller.activate("options");
  const frame = new InputManager().poll(0);
  controller.update(0, { ...frame, menu: { ...frame.menu, confirm: true } });
  assert.equal(controller.getView().settings.speedUnits, "KPH");
  controller.updateSettings({ language: "es", masterVolume: 2, transmission: "MANUAL" });
  controller.updateSettings({ language: "invalid", fov: NaN });
  assert.equal(controller.drainCommands().at(-1)?.type, "SettingsChanged");
  const restored = new MenuController(options);
  assert.deepEqual(restored.getView().settings, controller.getView().settings);
  assert.equal(restored.getView().settings.language, "es");
  assert.equal(restored.getView().settings.masterVolume, 1);
  assert.equal(restored.getView().settings.speedUnits, "KPH");
  assert.deepEqual(restored.getBinding("throttle"), ["KeyW"]);
  restored.setBinding("throttle", ["ArrowUp"]);
});

test("HUD formats time, gear, rank, lap and countdown and clamps gauges", () => {
  const telemetry = {
    speedMps: 50, rpm: 9000, redlineRpm: 7500, gear: -1,
    boostCharges: 3, boostActive: true, boostRemainingFraction: .5,
  };
  const race = {
    position: 12, participants: 13, lap: 5, laps: 4, currentLapSeconds: 59.999,
    bestLapSeconds: 43.255, totalSeconds: 121, countdown: "go" as const, wrongWay: true,
    banner: "final-lap" as const,
  };
  const model = buildHudViewModel(telemetry, race, {
    speedUnits: "MPH", speedometerMaxMps: 100, speedometerArc: { start: 1, sweep: 4 },
  });
  assert.equal(model.speed, 112);
  assert.equal(model.speedometerFraction, .5);
  assert.equal(model.speedometerAngle, 3);
  assert.equal(model.rpmFraction, 1);
  assert.equal(model.gear, "R");
  assert.equal(model.boostCharges, 2);
  assert.equal(model.boostActive, true);
  assert.equal(model.boostRemainingFraction, .5);
  assert.equal(model.ordinalPosition, "12TH");
  assert.equal(model.participants, "13");
  assert.equal(model.lap, "4");
  assert.equal(model.currentLapTime, "01:00.00");
  assert.equal(model.bestLapTime, "00:43.26");
  assert.equal(model.totalTime, "02:01.00");
  assert.equal(model.countdown, "GO!");
  assert.equal(model.wrongWay, true);
  assert.equal(model.banner, "final-lap");
  assert.equal(formatRaceTime(-1.25), "-00:01.25");
  assert.equal(formatRaceTime(Infinity), null);
  const other = buildHudViewModel({ ...telemetry, gear: 0 }, { ...race, position: 2, countdown: 3 }, {
    speedUnits: "KPH", speedometerMaxMps: 30,
  });
  assert.equal(other.speed, 180);
  assert.equal(other.speedometerFraction, 1);
  assert.equal(other.ordinalPosition, "2ND");
  assert.equal(other.gear, "N");
  assert.equal(other.countdown, "3");
});

test("minimap keeps virtual aspect, closes the outline and draws the local marker last", () => {
  const course = [{ x: 10, z: 4 }, { x: 14, z: 4 }, { x: 14, z: 6 }, { x: 10, z: 6 }];
  const minimap = {
    course,
    cars: [
      { ...course[0]!, id: "local", local: true },
      { ...course[1]!, id: "hidden", active: false },
      { ...course[2]!, id: "rival" },
    ],
    viewport: { width: 800, height: 400 },
    anchor: { x: .5, y: .25 },
    extent: 200,
  };
  const telemetry = { speedMps: 0, rpm: 0, redlineRpm: 0, gear: 1 };
  const race = { position: 1, participants: 2, lap: 1, laps: 2 };
  const model = buildHudViewModel(telemetry, race, { speedUnits: "KPH", speedometerMaxMps: 50, minimap });
  assert.deepEqual(model.minimap, {
    outline: [
      { x: .375, y: .375 }, { x: .625, y: .375 },
      { x: .625, y: .125 }, { x: .375, y: .125 }, { x: .375, y: .375 },
    ],
    markers: [
      { x: .625, y: .125, id: "rival", local: false },
      { x: .375, y: .375, id: "local", local: true },
    ],
  });
  assert.equal(model.ordinalPosition, "1ST");
  assert.equal(model.bestLapTime, null);
  const degenerate = buildHudViewModel(telemetry, race, {
    speedUnits: "KPH", speedometerMaxMps: 50, minimap: { ...minimap, course: [course[0]!, course[0]!] },
  });
  assert.equal(degenerate.minimap, null);
});

test("Esc on RESULTS opens RACE_END and Esc on RACE_END returns to the main menu", () => {
  const controller = new MenuController(menuOptions({ quickRaces: [preset] }));
  controller.continueFromStart();
  controller.activate("quick-race");
  const launch = controller.drainCommands().at(-1);
  assert.ok(launch?.type === "LaunchRaceRequest");
  controller.completeLoad(launch.requestId);
  controller.finishRace([]);
  assert.equal(controller.getView().state, "RESULTS");
  const input = new InputManager();
  const esc = () => {
    const frame = input.poll(0);
    controller.update(1 / 60, { driving: frame.driving, menu: { ...frame.menu, back: true } });
  };
  esc();
  assert.equal(controller.getView().state, "RACE_END");
  controller.drainCommands();
  esc();
  assert.equal(controller.getView().state, "MAIN_MENU");
  assert.deepEqual(controller.drainCommands().filter(c => c.type === "QuitToMenu"), [{ type: "QuitToMenu" }]);
});

test("results rows show real finish times only, with lap-down, estimated gap or DNF for unfinished racers", () => {
  const finished = formatResultsRowTimes({
    totalSeconds: 272.49, bestLapSeconds: 66.1, gapSeconds: 0, finished: true, lapsDown: 0,
  });
  assert.deepEqual(finished, { time: "04:32.49", best: "01:06.10" });
  assert.equal(formatResultsRowTimes({
    totalSeconds: null, bestLapSeconds: 70, gapSeconds: 3.456, finished: false, lapsDown: 0,
  }).time, "+3.46s");
  assert.equal(formatResultsRowTimes({
    totalSeconds: null, bestLapSeconds: null, gapSeconds: 75, finished: false, lapsDown: 0,
  }).time, "+01:15.00");
  assert.equal(formatResultsRowTimes({
    totalSeconds: null, bestLapSeconds: null, gapSeconds: null, finished: false, lapsDown: 1,
  }).time, "+1 LAP");
  assert.equal(formatResultsRowTimes({
    totalSeconds: null, bestLapSeconds: null, gapSeconds: null, finished: false, lapsDown: 2,
  }).time, "+2 LAPS");
  const dnf = formatResultsRowTimes({ totalSeconds: null, bestLapSeconds: null, gapSeconds: null, finished: false });
  assert.deepEqual(dnf, { time: "DNF", best: "--:--.--" });
  // Legacy rows without `finished` stay finished when they carry a time.
  assert.equal(formatResultsRowTimes({ totalSeconds: 132, bestLapSeconds: 42, gapSeconds: 0 }).time, "02:12.00");
});

test("setCarLiveries collapses a car's placeholder liveries and keeps the selection in range", () => {
  const many = { id: "gt", name: "GT", liveries: ["DEFAULT", "A", "B", "C"] };
  const controller = new MenuController(menuOptions({ cars: [many, car] }));
  controller.continueFromStart();
  controller.activate("select-car");
  assert.equal(controller.activate("next-livery"), true);
  assert.equal(controller.getView().livery, "A");
  assert.equal(controller.setCarLiveries("gt", ["DEFAULT"]), true);
  assert.equal(controller.getView().livery, "DEFAULT");
  assert.deepEqual(controller.getView().car?.liveries, ["DEFAULT"]);
  assert.equal(controller.activate("next-livery"), false);
  assert.equal(controller.setCarLiveries("gt", ["DEFAULT"]), false);
  assert.equal(controller.setCarLiveries("missing", ["X"]), false);
  controller.activate("next-car");
  assert.deepEqual(controller.getView().car?.liveries, ["blue", "green"]);
});

/** A scene with one button per id, stacked top to bottom, so up/down walks them in order. */
function actionScene(actions: Record<string, MenuSceneAction>, extra: { horizontal?: null } = {}) {
  const ids = Object.keys(actions);
  return {
    screen: new UiScreenInstance(ids.map((id, index) => button(id, 0, index / 8)).join("")),
    actions,
    ...extra,
  };
}

function driver(controller: MenuController) {
  const input = new InputManager();
  return (menu: Partial<MenuInput> = {}, pause = false) => {
    const frame = input.poll(0);
    controller.update(1 / 60, {
      driving: { ...frame.driving, pausePressed: pause },
      menu: { ...frame.menu, ...menu },
    });
  };
}

test("MENU_SCREEN_SCRIPTS maps every front-end state to its original .UI script", () => {
  assert.deepEqual(MENU_SCREEN_SCRIPTS, {
    START: "UI/START.UI", MAIN_MENU: "UI/GAMEF.UI", MODE_SELECT: "UI/CMODE.UI", CAR_SELECT: "UI/CAR.UI",
    TRACK_SELECT: "UI/TRACK.UI", RACE_OPTIONS: "UI/ROPT.UI", OPTIONS: "UI/OPTS.UI", OPTIONS_GAME: "UI/GMOPT.UI",
    OPTIONS_AUDIO: "UI/AUDIO.UI", OPTIONS_DISPLAY: "UI/DISP.UI", OPTIONS_CONTROLS: "UI/CTRLS.UI",
    OPTIONS_CREDITS: "UI/CRED.UI", OPTIONS_LANGUAGE: "UI/LANG.UI", LOADING: null, IN_GAME: null,
    PAUSE: "UI/PAUSE.UI", RESULTS: "UI/RCRES.UI", RACE_END: "UI/RCEND.UI",
    CUP_SELECT: "UI/CMPSL.UI", CUP_DETAILS: "UI/CMPDS.UI", CUP_STANDINGS: "UI/CMPR.UI", CUP_ROUND_END: "UI/ERND.UI",
    CUP_END: "UI/ENDC.UI",
  });
  const controller = new MenuController(menuOptions());
  assert.equal(controller.getView().screenPath, "UI/START.UI");
  controller.continueFromStart();
  assert.equal(controller.getView().screenPath, "UI/GAMEF.UI");
  assert.equal(controller.getView().previousState, "START");
});

test("single player steps CMODE -> CAR (class page, car page) -> TRACK -> ROPT -> LOADING, and back unwinds it", () => {
  const cars = [
    { id: "ka", name: "Ka", liveries: ["red", "blue"], group: "COMPACT" },
    { id: "focus", name: "Focus", liveries: [], group: "COMPACT" },
    { id: "gt", name: "GT", liveries: [], group: "SUPER" },
  ];
  const tracks = [{ id: "club", name: "Club" }, { id: "dunes", name: "Dunes" }, { id: "port", name: "Port" }];
  const visited: MenuState[] = [];
  const controller = new MenuController(menuOptions({
    cars, tracks,
    createScene: state => {
      visited.push(state);
      switch (state) {
        case "MAIN_MENU":
          return actionScene({ BUTTON1: "quick-race", BUTTON2: "single-player", BUTTON4: "options" });
        case "MODE_SELECT":
          return actionScene({
            BUTTON1: { raceOptions: { mode: "RACING" }, then: "continue" },
            BUTTON2: { raceOptions: { mode: "RACING_BOOST" }, then: "continue" },
          });
        case "CAR_SELECT": {
          // GROUPWINDOW buttons exist only on the class page, as CAR.UI toggles DRAWABLE per page.
          const scene = actionScene({ BUTTON1: { carGroup: "COMPACT" }, BUTTON2: { carGroup: "SUPER" } });
          return {
            ...scene,
            update: view => {
              for (const id of ["BUTTON1", "BUTTON2"]) scene.screen.setNodeEnabled(id, view.carSelectPage === "GROUP");
            },
          };
        }
        case "RACE_OPTIONS":
          return actionScene({
            LAPS: { adjust: "laps" }, OPPS: { adjust: "opponents" }, FIELD: { adjust: "fieldType" },
            DIFF: { adjust: "difficulty" }, CATCH_UP_BUTTON: { adjust: "catchUp" }, RACE: "launch",
          });
        default:
          return undefined;
      }
    },
  }));
  const tick = driver(controller);
  tick({ anyKey: true });
  assert.equal(controller.getView().state, "MAIN_MENU");
  tick({ down: true });
  tick({ confirm: true });
  assert.equal(controller.getView().state, "MODE_SELECT");
  tick({ down: true });
  tick({ confirm: true });
  assert.equal(controller.getView().raceOptions.mode, "RACING_BOOST");

  // CAR.UI opens on the class page because the cars have two classes.
  let view = controller.getView();
  assert.equal(view.state, "CAR_SELECT");
  assert.equal(view.carSelectPage, "GROUP");
  assert.deepEqual(view.carGroups, ["COMPACT", "SUPER"]);
  tick({ down: true });
  tick({ confirm: true });
  view = controller.getView();
  assert.equal(view.carSelectPage, "ITEM");
  assert.equal(view.car?.id, "gt");
  assert.equal(view.carGroup, "SUPER");
  tick({ right: true });
  assert.equal(controller.getView().car?.id, "gt", "a one-car class has nothing to cycle");
  tick({ back: true });
  assert.equal(controller.getView().carSelectPage, "GROUP");
  assert.equal(controller.activate("previous-car-group"), true);
  assert.equal(controller.getView().car?.id, "ka");
  tick({ up: true });
  tick({ confirm: true });
  assert.equal(controller.getView().carSelectPage, "ITEM");
  tick({ right: true });
  assert.equal(controller.getView().car?.id, "focus");
  tick({ right: true });
  assert.equal(controller.getView().car?.id, "ka", "left/right cycle inside the selected class");
  assert.equal(controller.activate("next-livery"), true);
  assert.equal(controller.getView().livery, "blue");

  // fr3 DONE table: CAR_SELECT -> TRACK_SELECT -> RACE_OPTIONS.
  tick({ confirm: true });
  assert.equal(controller.getView().state, "TRACK_SELECT");
  assert.equal(controller.getView().trackSelectPage, "ITEM");
  tick({ right: true });
  tick({ right: true });
  assert.equal(controller.getView().track?.id, "port");
  tick({ left: true });
  assert.equal(controller.getView().track?.id, "dunes");
  tick({ confirm: true });
  assert.equal(controller.getView().state, "RACE_OPTIONS");

  tick({ right: true });
  assert.equal(controller.getView().raceOptions.laps, 4);
  tick({ down: true });
  tick({ left: true });
  assert.equal(controller.getView().raceOptions.opponents, 4);
  tick({ down: true });
  tick({ confirm: true });
  assert.equal(controller.getView().raceOptions.fieldType, "MATCH");
  tick({ down: true });
  tick({ left: true });
  assert.equal(controller.getView().raceOptions.difficulty, "EASY");
  tick({ down: true });
  tick({ right: true });
  assert.equal(controller.getView().raceOptions.catchUp, true);

  // Back unwinds the screen stack one original screen at a time.
  tick({ back: true });
  assert.equal(controller.getView().state, "TRACK_SELECT");
  tick({ back: true });
  view = controller.getView();
  assert.equal(view.state, "CAR_SELECT");
  assert.equal(view.carSelectPage, "ITEM");
  assert.equal(view.car?.id, "ka");
  tick({ confirm: true });
  tick({ confirm: true });
  assert.equal(controller.getView().state, "RACE_OPTIONS");
  assert.equal(controller.getView().raceOptions.laps, 4, "race settings survive back and forward");
  controller.drainCommands();
  tick({ down: true });
  tick({ down: true });
  tick({ down: true });
  tick({ down: true });
  tick({ down: true });
  tick({ confirm: true });
  assert.equal(controller.getView().state, "LOADING");
  const launch = controller.drainCommands().find(command => command.type === "LaunchRaceRequest");
  assert.ok(launch?.type === "LaunchRaceRequest");
  assert.deepEqual(launch.setup, {
    trackId: "dunes", carId: "ka", livery: "blue", laps: 4, difficulty: "EASY", mode: "RACING_BOOST",
    opponents: 4, fieldType: "MATCH", catchUp: true, transmission: "AUTO", opponentIds: undefined,
  });
  assert.ok(controller.failLoad(launch.requestId, "boom"));
  tick({ back: true });
  assert.equal(controller.getView().state, "MAIN_MENU");
  tick({ back: true });
  assert.equal(controller.getView().state, "START", "fr3: BACK from GAME_FLOW opens START");
  assert.deepEqual(
    [...new Set(visited)],
    ["START", "MAIN_MENU", "MODE_SELECT", "CAR_SELECT", "TRACK_SELECT", "RACE_OPTIONS", "LOADING"],
  );
});

test("each single-player screen backs out to the one that opened it, and launch still works straight from CAR_SELECT", () => {
  const controller = new MenuController(menuOptions({
    tracks: [{ id: "club", name: "Club" }, { id: "dunes", name: "Dunes" }],
  }));
  controller.continueFromStart();
  assert.ok(controller.activate("single-player"));
  assert.ok(controller.activate("continue"));
  assert.equal(controller.getView().state, "CAR_SELECT");
  assert.equal(controller.getView().carSelectPage, "ITEM", "no classes means no class page");
  assert.ok(controller.activate("back"));
  assert.equal(controller.getView().state, "MODE_SELECT");
  assert.ok(controller.activate("back"));
  assert.equal(controller.getView().state, "MAIN_MENU");

  // GAMEF's direct car-select entry skips CMODE, and back returns straight to the main menu.
  assert.ok(controller.activate("select-car"));
  assert.ok(controller.activate("select-track"));
  assert.equal(controller.getView().state, "TRACK_SELECT");
  assert.ok(controller.activate("race-options"));
  assert.ok(controller.activate("back"));
  assert.ok(controller.activate("back"));
  assert.equal(controller.getView().state, "CAR_SELECT");
  assert.ok(controller.activate("back"));
  assert.equal(controller.getView().state, "MAIN_MENU");
  assert.ok(controller.activate("select-car"));
  assert.ok(controller.activate("next-track"));
  assert.ok(controller.activate("launch"));
  const launch = controller.drainCommands().find(command => command.type === "LaunchRaceRequest");
  assert.ok(launch?.type === "LaunchRaceRequest");
  assert.equal(launch.setup.trackId, "dunes");
  assert.equal(controller.getView().state, "LOADING");
});

test("track rosters add a TRACK.UI group page whose roster buttons open the track page", () => {
  const tracks = [
    { id: "a1", name: "A1", group: "FR1" }, { id: "a2", name: "A2", group: "FR1" },
    { id: "b1", name: "B1", group: "FR2" },
  ];
  const controller = new MenuController(menuOptions({
    tracks, trackId: "a1",
    createScene: state => state === "TRACK_SELECT"
      ? actionScene({ BUTTON1: { trackGroup: "FR1" }, BUTTON2: { trackGroup: "FR2" } })
      : undefined,
  }));
  const tick = driver(controller);
  controller.continueFromStart();
  controller.activate("select-car");
  controller.activate("continue");
  let view = controller.getView();
  assert.equal(view.state, "TRACK_SELECT");
  assert.equal(view.trackSelectPage, "GROUP");
  assert.deepEqual(view.trackGroups, ["FR1", "FR2"]);
  tick({ down: true });
  tick({ confirm: true });
  view = controller.getView();
  assert.equal(view.trackSelectPage, "ITEM");
  assert.equal(view.track?.id, "b1");
  assert.equal(controller.activate("next-track"), false, "one track in roster FR2");
  tick({ back: true });
  assert.equal(controller.getView().trackSelectPage, "GROUP");
  assert.ok(controller.activate("next-track-group"));
  assert.equal(controller.getView().track?.id, "a1");
  assert.equal(controller.getView().trackGroup, "FR1");
  tick({ back: true });
  assert.equal(controller.getView().state, "CAR_SELECT");
});

test("OPTS.UI hub opens every sub-screen, each returns to the hub, and the hub returns to its opener", () => {
  let resets = 0;
  const controller = new MenuController(menuOptions({
    input: { getBinding: () => [], setBinding: () => undefined, resetBindings: () => { resets++; } },
    createScene: state => {
      switch (state) {
        case "OPTIONS":
          return actionScene({
            BUTTON1: "options-game", BUTTON2: "options-audio", BUTTON3: "options-display",
            BUTTON4: "options-controls", BUTTON5: "options-credits",
          });
        case "OPTIONS_AUDIO":
          return actionScene({
            ENGINE: { adjust: "engineVolume" }, SPEECH: { adjust: "speechVolume" },
            INGAMEMUSIC: { adjust: "raceMusicVolume" }, MENUMUSIC: { adjust: "menuMusicVolume" },
          });
        case "OPTIONS_GAME":
          return actionScene({ SAVE: { adjust: "autosave" }, GEARS: { adjust: "transmission" } });
        case "OPTIONS_DISPLAY":
          return actionScene({ SPEEDO: { adjust: "speedUnits" }, TRACKMAP: { adjust: "trackMap" } });
        case "OPTIONS_LANGUAGE":
          return actionScene({
            BUTTON1: { settings: { language: "en" }, then: "back" },
            BUTTON2: { settings: { language: "es" }, then: "back" },
          });
        default:
          return undefined;
      }
    },
  }));
  const tick = driver(controller);
  controller.continueFromStart();
  assert.ok(controller.activate("options"));
  assert.equal(controller.getView().inGameOptions, false);

  tick({ down: true });
  tick({ confirm: true });
  assert.equal(controller.getView().state, "OPTIONS_AUDIO");
  tick({ left: true });
  tick({ left: true });
  assert.equal(controller.getView().settings.engineVolume, .8);
  tick({ right: true });
  tick({ right: true });
  assert.equal(controller.getView().settings.engineVolume, 1);
  controller.drainCommands();
  tick({ right: true });
  assert.deepEqual(controller.drainCommands(), [], "a full slider does not move or play a sound");
  tick({ down: true });
  tick({ left: true });
  tick({ down: true });
  tick({ left: true });
  tick({ down: true });
  tick({ left: true });
  const audio = controller.getView().settings;
  assert.deepEqual([audio.speechVolume, audio.raceMusicVolume, audio.menuMusicVolume], [.9, .9, .9]);
  tick({ back: true });
  assert.equal(controller.getView().state, "OPTIONS");

  assert.ok(controller.activate("options-game"));
  tick({ confirm: true });
  assert.equal(controller.getView().settings.autosave, false);
  tick({ down: true });
  tick({ right: true });
  assert.equal(controller.getView().settings.transmission, "MANUAL");
  assert.ok(controller.activate("continue"), "DONE on a sub-screen returns to the hub");
  assert.equal(controller.getView().state, "OPTIONS");

  assert.ok(controller.activate("options-display"));
  tick({ right: true });
  assert.equal(controller.getView().settings.speedUnits, "KPH");
  tick({ down: true });
  tick({ left: true });
  assert.equal(controller.getView().settings.trackMap, false);
  tick({ back: true });

  assert.ok(controller.activate("options-controls"));
  assert.equal(controller.getView().screenPath, "UI/CTRLS.UI");
  assert.ok(controller.activate("reset-controls"));
  assert.equal(resets, 1);
  tick({ back: true });

  assert.ok(controller.activate("options-credits"));
  tick({ back: true });
  assert.ok(controller.activate("options-language"));
  tick({ down: true });
  tick({ confirm: true });
  assert.equal(controller.getView().settings.language, "es");
  assert.equal(controller.getView().state, "OPTIONS", "LANG buttons apply and return");
  assert.equal(controller.activate("reset-controls"), false, "reset-controls belongs to CTRLS only");
  tick({ back: true });
  assert.equal(controller.getView().state, "MAIN_MENU");

  const saved = controller.getView().settings;
  assert.equal(saved.autosave, false);
  assert.equal(saved.transmission, "MANUAL");
});

test("options opened from PAUSE are in-game, and back from any sub-screen returns to PAUSE through the hub", () => {
  const controller = new MenuController(menuOptions({ quickRaces: [preset] }));
  const tick = driver(controller);
  controller.continueFromStart();
  controller.activate("quick-race");
  const launch = controller.drainCommands().at(-1);
  assert.ok(launch?.type === "LaunchRaceRequest");
  controller.completeLoad(launch.requestId);
  tick({}, true);
  assert.equal(controller.getView().state, "PAUSE");
  assert.ok(controller.activate("options"));
  assert.equal(controller.getView().inGameOptions, true);
  assert.ok(controller.activate("options-audio"));
  assert.equal(controller.getView().inGameOptions, true);
  assert.ok(controller.adjust("masterVolume", -1));
  assert.equal(controller.getView().settings.masterVolume, .9);
  tick({ back: true });
  assert.equal(controller.getView().state, "OPTIONS");
  tick({ back: true });
  assert.equal(controller.getView().state, "PAUSE");
  assert.equal(controller.activate("quit"), true);
  assert.equal(controller.getView().state, "MAIN_MENU");
  assert.ok(controller.activate("options"));
  assert.equal(controller.getView().inGameOptions, false);
  tick({ back: true });
  assert.equal(controller.getView().state, "MAIN_MENU");
});

test("RCRES continues to RCEND, whose RETRY restarts and EXIT quits to the main menu", () => {
  const controller = new MenuController(menuOptions({
    quickRaces: [preset],
    createScene: state => {
      if (state === "RACE_END") return actionScene({ REPLAY: "standings", RETRY: "restart", EXIT: "quit" });
      return undefined;
    },
  }));
  const tick = driver(controller);
  controller.continueFromStart();
  controller.activate("quick-race");
  const launch = controller.drainCommands().at(-1);
  assert.ok(launch?.type === "LaunchRaceRequest");
  controller.completeLoad(launch.requestId);
  assert.ok(controller.finishRace([]));
  assert.equal(controller.getView().screenPath, "UI/RCRES.UI");
  tick({ confirm: true });
  assert.equal(controller.getView().state, "RACE_END");
  assert.equal(controller.getView().screenPath, "UI/RCEND.UI");

  tick({ down: true });
  tick({ confirm: true });
  const restart = controller.drainCommands().find(command => command.type === "RestartRace");
  assert.ok(restart?.type === "RestartRace");
  assert.deepEqual(restart.setup, launch.setup);
  assert.equal(controller.getView().state, "LOADING");
  controller.completeLoad(restart.requestId);
  controller.finishRace([]);
  controller.activate("continue");
  assert.equal(controller.getView().state, "RACE_END");
  controller.drainCommands();
  tick({ down: true });
  tick({ down: true });
  tick({ confirm: true });
  assert.equal(controller.getView().state, "MAIN_MENU");
  assert.deepEqual(controller.drainCommands().filter(c => c.type === "QuitToMenu"), [{ type: "QuitToMenu" }]);
  assert.equal(controller.activate("restart"), false);

  // select-car from the post-race screens leaves the race and backs out to the main menu.
  controller.activate("quick-race");
  const again = controller.drainCommands().find(command => command.type === "LaunchRaceRequest");
  assert.ok(again?.type === "LaunchRaceRequest");
  controller.completeLoad(again.requestId);
  controller.finishRace([]);
  assert.ok(controller.activate("select-car"));
  assert.equal(controller.getView().state, "CAR_SELECT");
  assert.ok(controller.drainCommands().some(c => c.type === "QuitToMenu"));
  assert.ok(controller.activate("back"));
  assert.equal(controller.getView().state, "MAIN_MENU");
});

test("value adjustments wrap race options, clamp sliders and reject actions outside their screen", () => {
  const controller = new MenuController(menuOptions());
  controller.continueFromStart();
  assert.equal(controller.activate("launch"), false, "launch belongs to the race-setup screens");
  assert.equal(controller.activate("options-audio"), false, "sub-screens open from the OPTS hub only");
  controller.updateRaceOptions({ laps: 9, opponents: 0 });
  assert.ok(controller.adjust("laps", 1));
  assert.equal(controller.getView().raceOptions.laps, 1);
  assert.ok(controller.adjust("opponents", -1));
  assert.equal(controller.getView().raceOptions.opponents, 5);
  assert.ok(controller.adjust("mode", 1));
  assert.equal(controller.getView().raceOptions.mode, "RACING_BOOST");
  controller.updateRaceOptions({ opponents: 99, fieldType: "BOGUS" as never, catchUp: "yes" as never });
  assert.equal(controller.getView().raceOptions.opponents, 5);
  assert.equal(controller.getView().raceOptions.fieldType, "MIX");
  assert.equal(controller.getView().raceOptions.catchUp, false);
  controller.updateSettings({ sfxVolume: 0 });
  assert.equal(controller.adjust("sfxVolume", -1), false);
  assert.ok(controller.adjust("sfxVolume", 1));
  assert.equal(controller.getView().settings.sfxVolume, .1);
  assert.ok(controller.adjust("language", 1));
  assert.equal(controller.getView().settings.language, "es");
  assert.ok(controller.adjust("language", 1));
  assert.equal(controller.getView().settings.language, "en");
  assert.equal(controller.adjust("carGroup", 1), false, "no classes configured");
});

test("pointerAction gives non-button graphics click actions; buttons with actions still win", () => {
  const calls: [number, number][] = [];
  const controller = new MenuController(menuOptions({
    createScene: state => state === "CAR_SELECT" ? {
      ...scene(["launch"]),
      pointerAction: (x: number, y: number): MenuSceneAction | undefined => {
        calls.push([x, y]);
        if (x > .5 && y < .25) return "next-livery";
        if (x > .5 && y > .5) return "continue";
        return undefined;
      },
    } : state === "MAIN_MENU" ? scene(["select-car"]) : undefined,
  }));
  const input = new InputManager();
  const click = (x: number, y: number) => {
    const frame = input.poll(0);
    controller.update(1 / 60, { driving: frame.driving, menu: { ...frame.menu, pointerClicked: true, pointerX: x, pointerY: y } });
  };
  click(.5, .5); // START
  click(.05, .05); // MAIN_MENU select-car button
  assert.equal(controller.getView().state, "CAR_SELECT");
  assert.equal(controller.getView().livery, "blue");
  click(.75, .1);
  assert.equal(controller.getView().livery, "green", "a click on the COLOUR prompt changes the livery");
  click(.3, .4);
  assert.equal(controller.getView().state, "CAR_SELECT", "an empty spot does nothing");
  // A click on the `launch` button is handled by the button; pointerAction is not consulted.
  const before = calls.length;
  click(.05, .05);
  assert.equal(calls.length, before);
  assert.equal(controller.getView().state, "LOADING");
});

test("pointer-only players walk CAR (bar, turntable halves) and TRACK pages through pointerAction", () => {
  const actionsFor = (state: MenuState): ((x: number) => MenuSceneAction | undefined) | undefined => {
    if (state === "CAR_SELECT") return x => x < .3 ? "previous-car" : x < .6 ? "next-car" : "continue";
    if (state === "TRACK_SELECT") return x => x < .3 ? "previous-track" : x < .6 ? "next-track" : "continue";
    return undefined;
  };
  const controller = new MenuController(menuOptions({
    tracks: [{ id: "club", name: "Club" }, { id: "coast", name: "Coast" }],
    createScene: state => {
      const action = actionsFor(state);
      if (action) return { screen: new UiScreenInstance(button("NOTHING", 0, 2)), actions: {}, pointerAction: action };
      if (state === "MAIN_MENU") return scene(["select-car"]);
      return undefined;
    },
  }));
  const input = new InputManager();
  const click = (x: number, y = .5) => {
    const frame = input.poll(0);
    controller.update(1 / 60, { driving: frame.driving, menu: { ...frame.menu, pointerClicked: true, pointerX: x, pointerY: y } });
  };
  click(.5);
  click(.05, .05);
  assert.equal(controller.getView().car?.id, "compact");
  click(.5);
  assert.equal(controller.getView().car?.id, "roadster");
  click(.1);
  assert.equal(controller.getView().car?.id, "compact");
  click(.9);
  assert.equal(controller.getView().state, "TRACK_SELECT");
  click(.5);
  assert.equal(controller.getView().track?.id, "coast");
  click(.9);
  assert.equal(controller.getView().state, "RACE_OPTIONS");
});

test("activateQuickRace swaps in an installed track and otherwise launches the preset unchanged", () => {
  const options = menuOptions({
    quickRaces: [preset, { ...preset, carId: secondCar.id }],
    tracks: [{ id: "club", name: "Club" }, { id: "Canyon_Pass", name: "Canyon Pass" }],
  });
  const launchSetup = (controller: MenuController) => {
    const launch = controller.drainCommands().at(-1);
    assert.ok(launch?.type === "LaunchRaceRequest");
    assert.equal(controller.completeLoad(launch.requestId), true);
    controller.finishRace([]);
    assert.equal(controller.activate("quit"), true);
    controller.drainCommands();
    return launch.setup;
  };
  const plain = new MenuController(options);
  const picked = new MenuController(options);
  for (const controller of [plain, picked]) controller.continueFromStart();

  // No id, or an unknown one, is exactly activate("quick-race").
  assert.equal(plain.activate("quick-race"), true);
  assert.equal(picked.activateQuickRace(), true);
  assert.deepEqual(launchSetup(picked), launchSetup(plain));
  assert.equal(plain.activate("quick-race"), true);
  assert.equal(picked.activateQuickRace("no-such-track"), true);
  assert.deepEqual(launchSetup(picked), launchSetup(plain));

  // A known id (any case) replaces only the track; the preset rotation carries on.
  assert.equal(plain.activate("quick-race"), true);
  assert.equal(picked.activateQuickRace("canyon_pass"), true);
  const expected = launchSetup(plain);
  const setup = launchSetup(picked);
  assert.equal(setup.trackId, "Canyon_Pass");
  assert.deepEqual({ ...setup, trackId: expected.trackId }, expected);
  // The override does not leak into the next plain quick race.
  assert.equal(picked.activateQuickRace(), true);
  assert.equal(launchSetup(picked).trackId, "club");
});

test("ELIMINATION is a race mode whose options fix 5 opponents over 3 laps", () => {
  const controller = new MenuController(menuOptions());
  controller.updateRaceOptions({ laps: 7, opponents: 2, mode: "RACING" });
  controller.updateRaceOptions({ mode: "ELIMINATION" });
  const fixed = controller.getView().raceOptions;
  assert.deepEqual([fixed.mode, fixed.laps, fixed.opponents], ["ELIMINATION", 3, 5]);
  // LAPS / OPPS cannot move while Elimination is the mode; the other rows still do.
  controller.updateRaceOptions({ laps: 9, opponents: 1, difficulty: "HARD" });
  const after = controller.getView().raceOptions;
  assert.deepEqual([after.laps, after.opponents, after.difficulty], [3, 5, "HARD"]);
  // Another mode frees the rows again.
  controller.updateRaceOptions({ mode: "RACING", laps: 5 });
  assert.equal(controller.getView().raceOptions.laps, 5);
});

test("RACELINE is a race mode whose options fix 5 opponents and leave the laps free", () => {
  const controller = new MenuController(menuOptions());
  controller.updateRaceOptions({ laps: 7, opponents: 2, mode: "RACING" });
  controller.updateRaceOptions({ mode: "RACELINE" });
  const fixed = controller.getView().raceOptions;
  assert.deepEqual([fixed.mode, fixed.laps, fixed.opponents], ["RACELINE", 7, 5]);
  controller.updateRaceOptions({ laps: 9, opponents: 1 });
  assert.deepEqual([controller.getView().raceOptions.laps, controller.getView().raceOptions.opponents], [9, 5]);
  // From Elimination's fixed 3 laps, RACELINE keeps them but lets them move.
  controller.updateRaceOptions({ mode: "ELIMINATION" });
  controller.updateRaceOptions({ mode: "RACELINE", laps: 4 });
  assert.equal(controller.getView().raceOptions.laps, 4);
});

test("OVERTAKE is a race mode whose options fix 5 opponents; its laps are unused", () => {
  const controller = new MenuController(menuOptions());
  controller.updateRaceOptions({ laps: 7, opponents: 2, mode: "RACING" });
  controller.updateRaceOptions({ mode: "OVERTAKE" });
  const fixed = controller.getView().raceOptions;
  assert.deepEqual([fixed.mode, fixed.opponents], ["OVERTAKE", 5]);
  controller.updateRaceOptions({ opponents: 1 });
  assert.equal(controller.getView().raceOptions.opponents, 5);
  // Cycling the mode reaches OVERTAKE after RACELINE, then DRAFTING, then wraps to RACING.
  controller.updateRaceOptions({ mode: "RACELINE" });
  assert.ok(controller.adjust("mode", 1));
  assert.equal(controller.getView().raceOptions.mode, "OVERTAKE");
  assert.ok(controller.adjust("mode", 1));
  assert.equal(controller.getView().raceOptions.mode, "DRAFTING");
  assert.ok(controller.adjust("mode", 1));
  assert.equal(controller.getView().raceOptions.mode, "RACING");
});

test("DRAFTING is a race mode whose options fix 5 opponents; its laps are unused", () => {
  const controller = new MenuController(menuOptions());
  controller.updateRaceOptions({ laps: 7, opponents: 2, mode: "RACING" });
  controller.updateRaceOptions({ mode: "DRAFTING" });
  const fixed = controller.getView().raceOptions;
  assert.deepEqual([fixed.mode, fixed.opponents], ["DRAFTING", 5]);
  controller.updateRaceOptions({ opponents: 1 });
  assert.equal(controller.getView().raceOptions.opponents, 5);
});

// ─── Shuffle Competition cups (COMP.DAT): CMPSL -> CMPDS -> rounds -> RCRES -> CMPR -> ERND ... ENDC ───────────

const cupDefinition = (patch: Partial<CupDefinition> = {}): CupDefinition => ({
  id: "COMPETITION2", number: 2, titleKey: "TXT_COMPETITION_TITLE_2", icon: "CMP_OFF", cup: "CMP_OFF",
  difficulty: "MEDIUM", playerCarId: "compact", opponentCarIds: ["a", "b", "c", "d", "e"],
  rounds: [
    { trackId: "japcf", laps: 3, gameplayId: "RACING_BOOST" },
    { trackId: "japaf", laps: 2, gameplayId: "RACING" },
    { trackId: "engcr", laps: 3, gameplayId: "ELIMINATION" },
  ],
  ...patch,
});
const lockedCup: MenuCup = {
  definition: cupDefinition({ id: "COMPETITION7", number: 7, rounds: [{ trackId: "engaf", laps: 4, gameplayId: "RACELINE" }] }),
  playable: false,
};
const cups: MenuCup[] = [{ definition: cupDefinition(), playable: true }, lockedCup];
const row = (carId: string): RaceStanding => ({
  carId, carName: carId, totalSeconds: 100, bestLapSeconds: 30, gapSeconds: 0,
});
/** RCRES rows for car ids in finishing order; `compact` is the player's car. */
const rows = (...ids: string[]) => ids.map(row);
const launched = (controller: MenuController) => {
  const launch = controller.drainCommands().find((c): c is Extract<MenuCommand, { type: "LaunchRaceRequest" }> =>
    c.type === "LaunchRaceRequest");
  assert.ok(launch, "a race launch");
  return launch;
};
function cupMenu(patch: Partial<MenuControllerOptions> = {}) {
  const controller = new MenuController(menuOptions({ cups, quickRaces: [preset], ...patch }));
  controller.continueFromStart();
  return controller;
}
/** Launch the cup's next round from CMPDS, load it and finish it with `order`. */
function raceRound(controller: MenuController, order: readonly string[]) {
  assert.equal(controller.getView().state, "CUP_DETAILS");
  assert.ok(controller.activate("launch"));
  const launch = launched(controller);
  assert.ok(controller.completeLoad(launch.requestId));
  assert.ok(controller.finishRace(rows(...order), order.indexOf("compact")));
  return launch;
}

test("a cup round with :GAMEPLAY_TYPE RACELINE launches the mode with the cup's car, field and laps", () => {
  const raceline: MenuCup = {
    definition: cupDefinition({ id: "COMPETITION13", number: 13, rounds: [
      { trackId: "japcf", laps: 3, gameplayId: "RACING_BOOST" },
      { trackId: "engcr", laps: 4, gameplayId: "RACELINE" },
    ] }),
    playable: true,
  };
  const controller = cupMenu({ cups: [raceline] });
  assert.ok(controller.activate("cup-select"));
  assert.ok(controller.activate("continue"));
  raceRound(controller, ["a", "compact", "b", "c", "d", "e"]);
  controller.activate("continue");
  controller.activate("continue");
  assert.ok(controller.activate("next-round"));
  const second = raceRound(controller, ["compact", "a", "b", "c", "d", "e"]);
  assert.deepEqual(second.setup, {
    trackId: "engcr", carId: "compact", laps: 4, difficulty: "MEDIUM", mode: "RACELINE", transmission: "AUTO",
    opponentIds: ["a", "b", "c", "d", "e"], opponents: 5, fieldType: "MIX", fixedField: true,
  });
});

test("a cup runs CMPSL -> CMPDS -> every round with COMP.DAT's setup -> RCRES -> CMPR -> ERND, then ENDC", () => {
  const controller = cupMenu();
  assert.deepEqual(controller.getView().cups, cups);
  assert.equal(controller.getView().cup, undefined);
  assert.ok(controller.activate("cup-select"));
  assert.equal(controller.getView().state, "CUP_SELECT");
  assert.equal(controller.getView().cupIndex, 0);

  // The locked cup can be looked at but not entered.
  assert.ok(controller.activate("next-cup"));
  assert.equal(controller.getView().cupIndex, 1);
  assert.equal(controller.activate("continue"), false);
  assert.equal(controller.getView().state, "CUP_SELECT");
  assert.ok(controller.activate("next-cup"));
  assert.equal(controller.getView().cupIndex, 0, "the cup list wraps");
  assert.ok(controller.activate("continue"));
  assert.equal(controller.getView().state, "CUP_DETAILS");
  const fresh = controller.getView().cup!;
  assert.equal(fresh.definition.id, "COMPETITION2");
  assert.deepEqual([fresh.roundIndex, fresh.finished, fresh.playerPoints], [0, false, 0]);
  assert.deepEqual(fresh.rounds, [{}, {}, {}]);

  // Round 1: the cup's car, the five :CAR rivals as the whole field, the round's track, laps and mode.
  const first = raceRound(controller, ["a", "compact", "b", "c", "d", "e"]);
  assert.deepEqual(first.setup, {
    trackId: "japcf", carId: "compact", laps: 3, difficulty: "MEDIUM", mode: "RACING_BOOST", transmission: "AUTO",
    opponentIds: ["a", "b", "c", "d", "e"], opponents: 5, fieldType: "MIX", fixedField: true,
  });
  assert.equal(controller.getView().state, "RESULTS");
  // RCRES in a cup only moves on: no retry (it would replay the round for points), quick race or car select.
  for (const action of ["restart", "quick-race", "select-car", "quit"] as const) {
    assert.equal(controller.activate(action), false, action);
  }
  assert.ok(controller.activate("continue"));
  assert.equal(controller.getView().state, "CUP_STANDINGS");
  const afterOne = controller.getView().cup!;
  assert.deepEqual(afterOne.rounds, [{ place: 2, points: 8 }, {}, {}]);
  assert.deepEqual(afterOne.standings.map(s => [s.carId, s.points, s.position, s.isPlayer]), [
    ["a", 10, 1, false], ["compact", 8, 2, true], ["b", 6, 3, false], ["c", 4, 4, false], ["d", 2, 5, false],
    ["e", 1, 6, false],
  ]);
  assert.equal(afterOne.standings[1]!.carName, "Compact");
  assert.equal(afterOne.playerPosition, 2);
  assert.ok(controller.activate("continue"));
  assert.equal(controller.getView().state, "CUP_ROUND_END");

  // NEXT ROUND opens CMPDS with the points so far; ACCEPT launches round 2.
  assert.ok(controller.activate("next-round"));
  assert.equal(controller.getView().state, "CUP_DETAILS");
  assert.equal(controller.getView().cup!.roundIndex, 1);
  const second = raceRound(controller, ["compact", "a", "b", "c", "d", "e"]);
  assert.deepEqual([second.setup.trackId, second.setup.laps, second.setup.mode], ["japaf", 2, "RACING"]);
  controller.activate("continue");
  controller.activate("continue");
  assert.equal(controller.getView().state, "CUP_ROUND_END");
  controller.activate("next-round");

  // Round 3 is Elimination: knocked-out cars score from their locked places (RCRES order).
  const third = raceRound(controller, ["compact", "b", "a", "c", "e", "d"]);
  assert.deepEqual([third.setup.trackId, third.setup.laps, third.setup.mode], ["engcr", 3, "ELIMINATION"]);
  controller.drainCommands();
  controller.activate("continue");
  assert.equal(controller.getView().state, "CUP_STANDINGS");
  const final = controller.getView().cup!;
  assert.equal(final.finished, true);
  assert.deepEqual(final.standings.map(s => [s.carId, s.points]), [
    ["compact", 28], ["a", 24], ["b", 20], ["c", 12], ["d", 5], ["e", 4],
  ]);
  // After the last round CMPR goes to ENDC (the race underneath is released), and ENDC back to the main menu.
  assert.ok(controller.activate("continue"));
  assert.equal(controller.getView().state, "CUP_END");
  assert.deepEqual(controller.drainCommands().filter(c => c.type === "QuitToMenu"), [{ type: "QuitToMenu" }]);
  assert.equal(controller.getView().cup!.playerPosition, 1);
  assert.ok(controller.activate("continue"));
  assert.equal(controller.getView().state, "MAIN_MENU");
  assert.equal(controller.getView().cup, undefined);
});

test("back and Esc on each cup screen", () => {
  const controller = cupMenu();
  const input = new InputManager();
  const esc = () => {
    const frame = input.poll(0);
    controller.update(1 / 60, { driving: frame.driving, menu: { ...frame.menu, back: true } });
  };
  controller.activate("cup-select");
  esc();
  assert.equal(controller.getView().state, "MAIN_MENU", "CMPSL backs out to GAMEF");
  controller.activate("cup-select");
  controller.activate("continue");
  assert.ok(controller.getView().cup);
  esc();
  assert.equal(controller.getView().state, "CUP_SELECT", "CMPDS before round 1 backs out to CMPSL");
  assert.equal(controller.getView().cup, undefined, "and drops the cup it had not started");
  controller.activate("continue");
  raceRound(controller, ["compact", "a", "b", "c", "d", "e"]);
  esc();
  assert.equal(controller.getView().state, "CUP_STANDINGS", "Esc on a cup's RCRES opens CMPR");
  esc();
  assert.equal(controller.getView().state, "CUP_ROUND_END", "Esc on CMPR moves on like confirm");
  esc();
  assert.equal(controller.getView().state, "CUP_STANDINGS", "Esc on ERND goes back to the standings");
  assert.ok(controller.getView().cup, "and never drops the cup");
  controller.activate("continue");
  controller.activate("next-round");
  assert.equal(controller.getView().state, "CUP_DETAILS");
  esc();
  assert.equal(controller.getView().state, "CUP_ROUND_END", "CMPDS mid-cup backs out to ERND");
  assert.equal(controller.getView().cup!.roundIndex, 1);
  controller.activate("next-round");
  raceRound(controller, ["compact", "a", "b", "c", "d", "e"]);
  controller.activate("continue");
  controller.activate("continue");
  controller.activate("next-round");
  raceRound(controller, ["compact", "a", "b", "c", "d", "e"]);
  controller.activate("continue");
  controller.activate("continue");
  assert.equal(controller.getView().state, "CUP_END");
  esc();
  assert.equal(controller.getView().state, "MAIN_MENU", "Esc on ENDC returns to the main menu");
  assert.equal(controller.getView().cup, undefined);
});

test("retiring, MAIN MENU, quitting a round or Esc while it loads all drop the cup; other races are unchanged", () => {
  const quickAfter = (controller: MenuController) => {
    controller.drainCommands();
    assert.ok(controller.activate("quick-race"));
    const launch = launched(controller);
    assert.deepEqual(launch.setup, { ...preset, opponentIds: undefined }, "Quick Race launches its preset unchanged");
    assert.ok(controller.completeLoad(launch.requestId));
    controller.finishRace(rows("compact"), 0);
    assert.equal(controller.getView().cup, undefined);
    controller.activate("continue");
    assert.equal(controller.getView().state, "RACE_END", "RCRES continues to RCEND again");
    controller.activate("quit");
  };
  const toRoundEnd = (controller: MenuController) => {
    controller.activate("cup-select");
    controller.activate("continue");
    raceRound(controller, ["compact", "a", "b", "c", "d", "e"]);
    controller.activate("continue");
    controller.activate("continue");
    assert.equal(controller.getView().state, "CUP_ROUND_END");
    controller.drainCommands();
  };

  // RETIRE FROM COMPETITION: back to CMPSL with nothing kept; BACK from there is GAMEF.
  const retire = cupMenu();
  toRoundEnd(retire);
  assert.ok(retire.activate("retire-cup"));
  assert.equal(retire.getView().state, "CUP_SELECT");
  assert.equal(retire.getView().cup, undefined);
  assert.deepEqual(retire.drainCommands().filter(c => c.type === "QuitToMenu"), [{ type: "QuitToMenu" }]);
  assert.ok(retire.activate("continue"));
  assert.equal(retire.getView().cup!.roundIndex, 0, "re-entering starts the cup over");
  retire.activate("back");
  retire.activate("back");
  assert.equal(retire.getView().state, "MAIN_MENU");
  quickAfter(retire);

  // MAIN MENU: without storage nothing keeps the cup, so it ends too (with storage it is saved: see below).
  const mainMenu = cupMenu();
  toRoundEnd(mainMenu);
  assert.ok(mainMenu.activate("cup-main-menu"));
  assert.equal(mainMenu.getView().state, "MAIN_MENU");
  assert.equal(mainMenu.getView().cup, undefined);
  quickAfter(mainMenu);

  // PAUSE -> RETIRE in a cup round.
  const quit = cupMenu();
  quit.activate("cup-select");
  quit.activate("continue");
  quit.activate("launch");
  quit.completeLoad(launched(quit).requestId);
  quit.update(1 / 60, { driving: { ...new InputManager().poll(0).driving, pausePressed: true }, menu: new InputManager().poll(0).menu });
  assert.equal(quit.getView().state, "PAUSE");
  assert.ok(quit.activate("quit"));
  assert.equal(quit.getView().cup, undefined);
  quickAfter(quit);

  // Esc on LOADING.
  const loading = cupMenu();
  loading.activate("cup-select");
  loading.activate("continue");
  loading.activate("launch");
  assert.equal(loading.getView().state, "LOADING");
  assert.ok(loading.activate("back"));
  assert.equal(loading.getView().cup, undefined);
  quickAfter(loading);

  // Single player after a cup launches the menu's own setup (no cup field).
  const single = cupMenu();
  toRoundEnd(single);
  single.activate("cup-main-menu");
  single.activate("single-player");
  single.activate("continue");
  single.activate("continue");
  single.activate("continue");
  assert.equal(single.getView().state, "RACE_OPTIONS");
  single.drainCommands();
  assert.ok(single.activate("launch"));
  const launch = launched(single);
  assert.equal(launch.setup.fixedField, undefined);
  assert.equal(launch.setup.opponentIds, undefined);
});

test("a pending cup round is recorded once, and a restart from PAUSE re-races the same round", () => {
  const controller = cupMenu();
  controller.activate("cup-select");
  controller.activate("continue");
  controller.activate("launch");
  const launch = launched(controller);
  controller.completeLoad(launch.requestId);
  controller.update(1 / 60, { driving: { ...new InputManager().poll(0).driving, pausePressed: true }, menu: new InputManager().poll(0).menu });
  assert.ok(controller.activate("restart"));
  const restart = controller.drainCommands().find(c => c.type === "RestartRace");
  assert.ok(restart && restart.type === "RestartRace");
  assert.deepEqual(restart.setup, launch.setup);
  controller.completeLoad(restart.requestId);
  assert.ok(controller.finishRace(rows("b", "compact", "a", "c", "d", "e"), 1));
  assert.equal(controller.getView().cup!.roundIndex, 1);
  assert.deepEqual(controller.getView().cup!.rounds[0], { place: 2, points: 8 });
  // Clicking a CMPSL icon selects it, and clicking the selected one enters it.
  const pick = cupMenu({
    createScene: state => state === "CUP_SELECT"
      ? { screen: new UiScreenInstance(button("MAIN_COM_BUTTON", 0, 0)), actions: { MAIN_COM_BUTTON: "continue" },
        pointerAction: (x: number) => ({ cup: x < 0.5 ? 0 : 1 }) }
      : undefined,
  });
  pick.activate("cup-select");
  const click = (x: number) => {
    const frame = new InputManager().poll(0);
    pick.update(1 / 60, { driving: frame.driving, menu: { ...frame.menu, pointerClicked: true, pointerX: x, pointerY: 0.9 } });
  };
  click(0.9);
  assert.equal(pick.getView().cupIndex, 1);
  click(0.9);
  assert.equal(pick.getView().state, "CUP_SELECT", "the locked cup does not open");
  click(0.1);
  assert.equal(pick.getView().cupIndex, 0);
  click(0.1);
  assert.equal(pick.getView().state, "CUP_DETAILS");
});

test("without COMP.DAT cups GAMEF has no cup entry and the first playable cup is preselected", () => {
  const none = new MenuController(menuOptions());
  none.continueFromStart();
  assert.equal(none.activate("cup-select"), false);
  assert.deepEqual(none.getView().cups, []);
  const lockedFirst = new MenuController(menuOptions({ cups: [lockedCup, cups[0]!] }));
  assert.equal(lockedFirst.getView().cupIndex, 1);
});

// ─── Cup progress saved in the browser (cupProgress.ts) ────────────────────────────────────────────────────────

function cupStorage(initial: Record<string, string> = {}) {
  const records = new Map(Object.entries(initial));
  return {
    records,
    storage: {
      getItem: (key: string) => records.get(key) ?? null,
      setItem: (key: string, value: string) => { records.set(key, value); },
      removeItem: (key: string) => { records.delete(key); },
    },
  };
}
const savedRounds = (records: Map<string, string>) => {
  const text = records.get(CUP_PROGRESS_KEY);
  return text === undefined ? undefined : JSON.parse(text) as { version: number; cupId: string; rounds: unknown[][] };
};
/** From GAMEF: enter the selected cup, race its next round with `order`, and stop on ERND. */
function raceToRoundEnd(controller: MenuController, order: readonly string[]) {
  if (controller.getView().state === "MAIN_MENU") controller.activate("cup-select");
  if (controller.getView().state === "CUP_SELECT") controller.activate("continue");
  if (controller.getView().state === "CUP_ROUND_END") controller.activate("next-round");
  raceRound(controller, order);
  controller.activate("continue");
  if (controller.getView().cup!.finished) return;
  controller.activate("continue");
  assert.equal(controller.getView().state, "CUP_ROUND_END");
}
const pause = (controller: MenuController) => {
  const input = new InputManager();
  controller.update(1 / 60, { driving: { ...input.poll(0).driving, pausePressed: true }, menu: input.poll(0).menu });
  assert.equal(controller.getView().state, "PAUSE");
};

const compPath = fileURLToPath(new URL("../../game/DATA/ASCII/COMP.DAT", import.meta.url));

test("COMP.DAT: after each round a new menu on the same storage resumes the cup exactly where it was", { skip: !existsSync(compPath) }, () => {
  const definitions = cupDefinitions(parseCompetitions(readFileSync(compPath, "latin1")));
  const realCups: MenuCup[] = definitions.map(definition => ({ definition, playable: isCupPlayable(definition) }));
  // COMPETITION4: four rounds, an Elimination round second, and one rival in the player's own Mustang.
  const index = definitions.findIndex(definition => definition.id === "COMPETITION4");
  const definition = definitions[index]!;
  assert.equal(definition.rounds[1]!.gameplayId, "ELIMINATION");
  const cars = [definition.playerCarId, ...definition.opponentCarIds].map(id => ({ id, name: id, liveries: [] }));
  const { storage, records } = cupStorage();
  const options = { cars, trackId: definition.rounds[0]!.trackId, languages: ["en"], cups: realCups, storage };
  const live = new MenuController(options);
  live.continueFromStart();
  live.activate("cup-select");
  for (let i = 0; i < index; i++) live.activate("next-cup");
  live.activate("continue");
  const field = [definition.playerCarId, ...definition.opponentCarIds];
  for (let round = 0; round < definition.rounds.length; round++) {
    // A different order each round; the player's row is flagged by index (a rival drives the same car).
    const order = field.map((_, i) => field[(i + round * 3 + 1) % field.length]!);
    const playerIndex = order.indexOf(definition.playerCarId);
    if (round > 0) live.activate("next-round");
    live.activate("launch");
    const launch = launched(live);
    live.completeLoad(launch.requestId);
    live.finishRace(order.map(row), playerIndex);
    live.activate("continue");
    const cup = live.getView().cup!;
    if (cup.finished) {
      assert.equal(records.has(CUP_PROGRESS_KEY), false, "a finished cup leaves no save");
      break;
    }
    live.activate("continue");
    assert.equal(live.getView().state, "CUP_ROUND_END");
    assert.equal(savedRounds(records)!.rounds.length, round + 1);

    const resumed = new MenuController(options);
    resumed.continueFromStart();
    assert.deepEqual(resumed.getView().savedCup, { cupId: "COMPETITION4", roundIndex: round + 1 });
    assert.ok(resumed.activate("cup-select"));
    assert.equal(resumed.getView().cupIndex, index, "CMPSL opens on the saved cup");
    assert.ok(resumed.activate("continue"));
    assert.equal(resumed.getView().state, "CUP_DETAILS");
    const view = resumed.getView().cup!;
    assert.equal(view.roundIndex, round + 1);
    assert.deepEqual(view.rounds, cup.rounds, `places and points after round ${round + 1}`);
    assert.deepEqual(view.standings, cup.standings, `standings after round ${round + 1}`);
    assert.deepEqual([view.playerPoints, view.playerPosition], [cup.playerPoints, cup.playerPosition]);
    // ACCEPT starts the same next round the uninterrupted cup does.
    resumed.drainCommands();
    assert.ok(resumed.activate("launch"));
    assert.deepEqual(launched(resumed).setup.trackId, definition.rounds[round + 1]!.trackId);
  }
});

test("the save is kept by MAIN MENU and by leaving mid-round, and removed by RETIRE FROM COMPETITION and ENDC", () => {
  // MAIN MENU on ERND pauses the cup: CMPSL marks it and entering it opens CMPDS at round 2.
  const kept = cupStorage();
  const mainMenu = cupMenu({ storage: kept.storage });
  raceToRoundEnd(mainMenu, ["a", "compact", "b", "c", "d", "e"]);
  assert.deepEqual(savedRounds(kept.records), {
    version: 1, cupId: "COMPETITION2", rounds: [["a", "player", "b", "c", "d", "e"]],
  });
  assert.ok(mainMenu.activate("cup-main-menu"));
  assert.equal(mainMenu.getView().cup, undefined);
  assert.deepEqual(mainMenu.getView().savedCup, { cupId: "COMPETITION2", roundIndex: 1 });
  assert.ok(kept.records.has(CUP_PROGRESS_KEY));
  mainMenu.activate("cup-select");
  mainMenu.activate("continue");
  assert.equal(mainMenu.getView().state, "CUP_DETAILS");
  assert.deepEqual(mainMenu.getView().cup!.rounds, [{ place: 2, points: 8 }, {}, {}]);
  // BACK from a resumed CMPDS returns to CMPSL and keeps the save.
  assert.ok(mainMenu.activate("back"));
  assert.equal(mainMenu.getView().state, "CUP_SELECT");
  assert.ok(kept.records.has(CUP_PROGRESS_KEY));

  // PAUSE -> RETIRE in round 2 keeps round 1's save: the unfinished round is raced again.
  mainMenu.activate("continue");
  mainMenu.activate("launch");
  mainMenu.completeLoad(launched(mainMenu).requestId);
  pause(mainMenu);
  assert.ok(mainMenu.activate("quit"));
  assert.equal(mainMenu.getView().state, "MAIN_MENU");
  assert.equal(savedRounds(kept.records)!.rounds.length, 1);
  const reopened = cupMenu({ storage: kept.storage });
  reopened.activate("cup-select");
  reopened.activate("continue");
  assert.equal(reopened.getView().cup!.roundIndex, 1, "round 2 is next again");

  // Esc while round 2 loads keeps the save as well.
  reopened.activate("launch");
  assert.equal(reopened.getView().state, "LOADING");
  assert.ok(reopened.activate("back"));
  assert.equal(reopened.getView().state, "MAIN_MENU");
  assert.equal(savedRounds(kept.records)!.rounds.length, 1);

  // A tab closed mid-round (a new menu, nothing more written) resumes at the unfinished round too.
  const crashed = cupMenu({ storage: kept.storage });
  crashed.activate("cup-select");
  crashed.activate("continue");
  crashed.activate("launch");
  assert.deepEqual(new MenuController(menuOptions({ cups, storage: kept.storage })).getView().savedCup,
    { cupId: "COMPETITION2", roundIndex: 1 });

  // RETIRE FROM COMPETITION removes the save; re-entering starts the cup over.
  const retired = cupStorage();
  const retire = cupMenu({ storage: retired.storage });
  raceToRoundEnd(retire, ["compact", "a", "b", "c", "d", "e"]);
  assert.ok(retired.records.has(CUP_PROGRESS_KEY));
  assert.ok(retire.activate("retire-cup"));
  assert.equal(retired.records.has(CUP_PROGRESS_KEY), false);
  assert.equal(retire.getView().savedCup, undefined);
  retire.activate("continue");
  assert.equal(retire.getView().cup!.roundIndex, 0);

  // The last round leaves nothing to resume; confirming ENDC leaves no save behind.
  const done = cupStorage();
  const finish = cupMenu({ storage: done.storage });
  raceToRoundEnd(finish, ["compact", "a", "b", "c", "d", "e"]);
  raceToRoundEnd(finish, ["compact", "a", "b", "c", "d", "e"]);
  assert.equal(savedRounds(done.records)!.rounds.length, 2);
  raceToRoundEnd(finish, ["compact", "b", "a", "c", "e", "d"]);
  assert.equal(finish.getView().state, "CUP_STANDINGS");
  assert.equal(done.records.has(CUP_PROGRESS_KEY), false);
  finish.activate("continue");
  assert.equal(finish.getView().state, "CUP_END");
  done.records.set(CUP_PROGRESS_KEY, "stale");
  assert.ok(finish.activate("continue"));
  assert.equal(finish.getView().state, "MAIN_MENU");
  assert.equal(done.records.has(CUP_PROGRESS_KEY), false, "confirming ENDC removes the save");
  assert.equal(finish.getView().savedCup, undefined);
});

test("starting round 1 of a different cup replaces the saved cup", () => {
  const other: MenuCup = { definition: cupDefinition({ id: "COMPETITION3", number: 3, titleKey: "TXT_COMPETITION_TITLE_3" }), playable: true };
  const twoCups = [...cups, other];
  const { storage, records } = cupStorage();
  const controller = cupMenu({ cups: twoCups, storage });
  raceToRoundEnd(controller, ["compact", "a", "b", "c", "d", "e"]);
  controller.activate("cup-main-menu");
  controller.activate("cup-select");
  assert.equal(controller.getView().cupIndex, 0);
  controller.activate("previous-cup");
  assert.equal(controller.getView().cupIndex, 2);
  controller.activate("continue");
  assert.equal(controller.getView().cup!.definition.id, "COMPETITION3");
  assert.equal(controller.getView().cup!.roundIndex, 0);
  // Only looking at the other cup's CMPDS keeps the save.
  assert.equal(savedRounds(records)!.cupId, "COMPETITION2");
  controller.activate("back");
  controller.activate("continue");
  controller.activate("launch");
  assert.equal(records.has(CUP_PROGRESS_KEY), false, "launching round 1 drops the other cup's save");
  assert.equal(controller.getView().savedCup, undefined);
  const launch = launched(controller);
  controller.completeLoad(launch.requestId);
  controller.finishRace(rows("a", "compact", "b", "c", "d", "e"), 1);
  assert.equal(savedRounds(records)!.cupId, "COMPETITION3");
  assert.deepEqual(controller.getView().savedCup, { cupId: "COMPETITION3", roundIndex: 1 });
  // A new menu opens CMPSL on the cup now in progress.
  assert.equal(cupMenu({ cups: twoCups, storage }).getView().cupIndex, 2);
});

test("an invalid save is removed on start, and storage that throws leaves the cup flow as without saves", () => {
  const bad = cupStorage({ [CUP_PROGRESS_KEY]: JSON.stringify({ version: 1, cupId: "COMPETITION2", rounds: [["player", "zz"]] }) });
  const discarded = cupMenu({ storage: bad.storage });
  assert.equal(discarded.getView().savedCup, undefined);
  assert.equal(bad.records.has(CUP_PROGRESS_KEY), false);
  const locked = cupStorage({ [CUP_PROGRESS_KEY]: JSON.stringify({ version: 1, cupId: "COMPETITION7", rounds: [["player"]] }) });
  assert.equal(cupMenu({ storage: locked.storage }).getView().savedCup, undefined);
  assert.equal(locked.records.has(CUP_PROGRESS_KEY), false);

  const throwing = {
    getItem: () => { throw new Error("SecurityError"); },
    setItem: () => { throw new Error("QuotaExceededError"); },
    removeItem: () => { throw new Error("SecurityError"); },
  };
  const script = (controller: MenuController) => {
    const views: unknown[] = [];
    const step = () => {
      const view = controller.getView();
      views.push([view.state, view.cupIndex, view.savedCup, view.cup && { ...view.cup, standings: view.cup.standings }]);
    };
    raceToRoundEnd(controller, ["a", "compact", "b", "c", "d", "e"]); step();
    controller.activate("cup-main-menu"); step();
    controller.activate("cup-select"); step();
    controller.activate("continue"); step();
    raceToRoundEnd(controller, ["compact", "a", "b", "c", "d", "e"]); step();
    controller.activate("next-round"); step();
    controller.activate("launch"); step();
    controller.completeLoad(launched(controller).requestId);
    pause(controller);
    controller.activate("quit"); step();
    return views;
  };
  const withoutStorage = script(cupMenu());
  const failing = script(cupMenu({ storage: throwing }));
  assert.deepEqual(failing, withoutStorage);
  // The read works but every write fails: still nothing saved, nothing thrown.
  const readOnly = cupStorage();
  const writeFails = { ...readOnly.storage, setItem: throwing.setItem };
  assert.deepEqual(script(cupMenu({ storage: writeFails })), withoutStorage);
  assert.equal(readOnly.records.size, 0);
});
