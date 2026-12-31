import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { createWorld as fakeWorld, installFakeHost } from "./helpers/fake-host.mjs";
import { expect, test as lxTest } from "../dist/index.js";
import { reset, run } from "../dist/runner.js";

/** A host that injects touch, as these specs need; the fake's default injects nothing. */
function createWorld(options) {
  const world = fakeWorld(options);
  world.gestureHost.inputs = ["touch"];
  return world;
}

afterEach(() => {
  reset();
  delete globalThis.__LINGXIA_AUTOMATION_HOST__;
  delete globalThis.lx;
});

test("swipe, drag and fling send real paths at page points and record their delivery", async () => {
  const world = createWorld();
  world.add({ testId: "card", rect: { left: 100, top: 200, width: 50, height: 40 }, inViewport: true });
  lxTest("gestures", async (t) => {
    await t.app.view.swipe({ from: [10, 500], to: [10, 100], durationMs: 400 });
    await t.app.view.drag(t.app.view.testId("card"), { dx: 0, dy: 120 });
    await t.app.view.fling("up", 4000);
    await t.app.view.scrub(t.app.view.testId("card"), { from: [5, 20], to: [45, 20], durationMs: 300 });
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  const [swipe, drag, fling, scrub] = world.gestureCalls;
  assert.deepEqual(scrub.shape, { kind: "line", from: [105, 220], to: [145, 220], durationMs: 300, holdMs: 100 });
  assert.deepEqual(swipe.shape, { kind: "line", from: [10, 500], to: [10, 100], durationMs: 400, holdMs: 100 });
  assert.equal(swipe.window, undefined);
  assert.deepEqual(drag.shape.from, [125, 220]);
  assert.deepEqual(drag.shape.to, [125, 340]);
  assert.equal(drag.input, "touch");
  assert.deepEqual(fling.shape, { kind: "fling", from: [200, 600], direction: "up", velocity: 4000 });
  assert.deepEqual(report.cases[0].gestures.map((g) => [g.api, g.delivered]),
    [["swipe", "window"], ["drag", "window"], ["fling", "window"], ["scrub", "window"]]);
});

test("holdKey releases even a removed field after a failed middle drag", async () => {
  const world = createWorld();
  const field = world.add({ testId: "field", rect: { left: 10, top: 20, width: 50, height: 40 }, inViewport: true });
  const edges = [];
  world.app.page.press = async ({ key, css, held }) => { edges.push([key, !!css, held]); };
  lxTest("hold", async (t) => {
    const editor = t.app.view.testId("field");
    await assert.rejects(editor.holdKey("Space", async () => {
      assert.equal(edges.length, 1);
      await t.app.view.drag(editor, { dx: 5, dy: 10, button: "middle" });
      field.attached = false;
      throw new Error("interrupted");
    }), /interrupted/);
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.deepEqual(edges, [["Space", true, true], ["Space", false, false]]);
  assert.equal(world.gestureCalls[0].button, "middle");
  assert.equal(world.gestureCalls[0].input, "mouse");
});

test("holdKey releases a press whose reply failed, and says why it failed", async () => {
  const world = createWorld();
  world.add({ testId: "field", rect: { left: 10, top: 20, width: 50, height: 40 }, inViewport: true });
  const edges = [];
  world.app.page.press = async ({ held }) => {
    edges.push(held);
    throw new Error(held ? "reply lost" : "up failed");
  };
  lxTest("hold", async (t) => {
    await assert.rejects(t.app.view.testId("field").holdKey("Space", () => assert.fail("not held")), /reply lost/);
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.deepEqual(edges, [true, false]);
});

test("a middle drag refuses an input that has no middle button", async () => {
  const world = createWorld();
  world.add({ testId: "pad", rect: { left: 10, top: 20, width: 50, height: 40 }, inViewport: true });
  lxTest("drag", async (t) => {
    const pad = t.app.view.testId("pad");
    await t.reject(() => t.app.view.drag(pad, { dx: 5, dy: 0, button: "middle", input: "touch" }), { message: /middle button/ });
    await t.app.view.drag(pad, { dx: 5, dy: 0, button: "middle", input: "mouse" });
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.deepEqual(world.gestureCalls.map(call => call.input), ["mouse"]);
});

test("pinch and wheel aim at the locator and send the shapes the host injects", async () => {
  const world = createWorld();
  world.add({ testId: "chart", rect: { left: 100, top: 200, width: 300, height: 150 }, inViewport: true });
  world.add({ testId: "small", rect: { left: 0, top: 0, width: 60, height: 60 }, inViewport: true });
  lxTest("zoom", async (t) => {
    await t.app.view.pinch(t.app.view.testId("chart"), { scale: 2 });
    await t.app.view.pinch(t.app.view.testId("small"), { scale: 0.5, at: [10, 20], panX: 5, durationMs: 200, input: "mouse" });
    await t.app.view.wheel(t.app.view.testId("chart"), { deltaY: 96, ctrlKey: true });
    await t.app.view.wheel(t.app.view.testId("chart"), { deltaX: -30, at: [0, 0], input: "trackpad" });
    await t.reject(() => t.app.view.pinch(t.app.view.testId("chart"), { scale: 0 }), { message: /positive number/ });
    await t.reject(() => t.app.view.wheel(t.app.view.testId("chart"), {}), { message: /non-zero/ });
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  const [chart, small, zoom, scroll] = world.gestureCalls;
  // 40% of the smaller side, never under 80 points.
  assert.deepEqual(chart.shape, { kind: "pinch", centre: [250, 275], fromSpan: 80, toSpan: 160, pan: [0, 0], durationMs: 300 });
  assert.equal(chart.input, "touch");
  assert.deepEqual(small.shape, { kind: "pinch", centre: [10, 20], fromSpan: 80, toSpan: 40, pan: [5, 0], durationMs: 200 });
  assert.equal(small.input, "mouse");
  assert.deepEqual(zoom.shape, { kind: "wheel", at: [250, 275], delta: [0, 96], ctrl: true, phased: false });
  assert.equal(zoom.input, "mouse");
  assert.deepEqual(scroll.shape, { kind: "wheel", at: [100, 200], delta: [-30, 0], ctrl: false, phased: true });
  assert.deepEqual(report.cases[0].gestures.map((g) => g.api), ["pinch", "pinch", "wheel", "wheel"]);
});

test("a desktop pinches with its trackpad by default", async () => {
  const world = createWorld();
  world.gestureHost.inputs = ["mouse", "trackpad"];
  world.add({ testId: "map", rect: { left: 0, top: 0, width: 400, height: 400 }, inViewport: true });
  lxTest("desktop", async (t) => { await t.app.view.pinch(t.app.view.testId("map"), { scale: 1.5 }); });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.equal(world.gestureCalls[0].input, "trackpad");
  assert.deepEqual(world.gestureCalls[0].shape.fromSpan, 160);
});

test("several fingers are held at once, each continued by its own id", async () => {
  const world = createWorld();
  lxTest("fingers", async (t) => {
    const a = await t.app.view.touch([50, 50], { input: "touch" });
    const b = await t.app.view.touch([150, 50], { input: "touch" });
    await a.moveTo([40, 50], { durationMs: 50 });
    await b.moveTo([160, 50], { durationMs: 50 });
    await b.up();
    await a.up();
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  const fingers = world.gestureCalls.slice(2).map((call) => call.finger);
  assert.deepEqual(fingers, [1, 2, 2, 1]);
});

test("a gesture at a GPU match outside the viewport scrolls it on screen first", async () => {
  const world = createWorld();
  const under = world.add({ testId: "under", renderer: "gpu", rect: { left: 0, top: 380, width: 40, height: 20 }, inViewport: false });
  lxTest("reveal", async (t) => { await (await t.app.view.touch(t.app.view.testId("under"))).up(); });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.equal(under.scrolledTo, 1);
  assert.deepEqual(world.gestureCalls[0].shape.at, [20, 390]);
});

test("a gesture aims at the visible part of a GPU match and scrolls a sliver into view first", async () => {
  const world = createWorld();
  world.add({ testId: "half", renderer: "gpu", rect: { left: 0, top: 380, width: 40, height: 40 }, inViewport: true,
    visibleRect: { left: 0, top: 380, width: 40, height: 20 } });
  const sliver = world.add({ testId: "sliver", renderer: "gpu", rect: { left: 0, top: 395, width: 40, height: 40 }, inViewport: true,
    visibleRect: { left: 0, top: 395, width: 40, height: 5 }, revealedRect: { left: 0, top: 300, width: 40, height: 40 } });
  lxTest("aim", async (t) => {
    await (await t.app.view.touch(t.app.view.testId("half"))).up();
    await (await t.app.view.touch(t.app.view.testId("sliver"))).up();
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  // Each touch holds at its point on down and again on up.
  const holds = world.gestureCalls.filter((call) => call.shape.kind === "hold");
  assert.deepEqual(holds.map((call) => call.shape.at), [[20, 390], [20, 390], [20, 320], [20, 320]]);
  assert.equal(sliver.scrolledTo, 1);
});

test("a gesture waits for a GPU box to stop moving, however far apart its frames are", async () => {
  // Each presented frame moves the sheet 20 points; frames come 60 ms apart, slower than a quiet read.
  let frames = 0;
  const world = createWorld({ frames: () => frames });
  const sheet = world.add({ testId: "sheet", renderer: "gpu", rect: { left: 0, top: 100, width: 40, height: 40 }, inViewport: true });
  const ticker = setInterval(() => {
    if (frames === 10) return clearInterval(ticker);
    frames += 1;
    sheet.rect = { ...sheet.rect, top: 100 + frames * 20 };
  }, 60);
  lxTest("moving", async (t) => { await t.app.view.drag(t.app.view.testId("sheet"), { dx: 0, dy: 50 }); });
  installFakeHost(world);
  const report = await run();
  clearInterval(ticker);
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.deepEqual(world.gestureCalls[0].shape.from, [20, 320]);
});

test("a box that holds through new frames is settled while the page keeps animating", async () => {
  let frames = 0;
  const ticker = setInterval(() => { frames += 1; }, 16);
  const world = createWorld({ frames: () => frames });
  world.add({ testId: "row", renderer: "gpu", rect: { left: 0, top: 100, width: 40, height: 40 }, inViewport: true });
  const started = Date.now();
  lxTest("spinner", async (t) => { await (await t.app.view.touch(t.app.view.testId("row"))).up(); });
  installFakeHost(world);
  const report = await run();
  clearInterval(ticker);
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.deepEqual(world.gestureCalls[0].shape.at, [20, 120]);
  assert.ok(Date.now() - started < 2_000);
});

test("a fallback past the input dispatcher is visible in the result", async () => {
  const world = createWorld();
  world.gestureHost.delivered = "view";
  let delivered;
  lxTest("fallback", async (t) => {
    delivered = (await t.app.view.swipe({ from: [0, 0], to: [0, 10] })).delivered;
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(delivered, "view");
  assert.equal(report.cases[0].gestures[0].delivered, "view");
});

test("pullToRefresh holds one finger, samples the indicator, and reports a refresh", async () => {
  const world = createWorld();
  let pulled = 0;
  let released = false;
  world.gestureHost.onPerform = (options) => {
    if (options.shape.kind === "line") pulled = options.shape.to[1] - 120;
    if (options.end === "up") released = true;
  };
  world.gestureHost.indicator = () => released ? { phase: "refreshing", offset: 64 }
    : pulled >= 120 ? { phase: "armed", offset: 90 } : pulled > 0 ? { phase: "pulling", offset: pulled * 0.6 } : { phase: "idle", offset: 0 };
  let result;
  lxTest("pull", async (t) => { result = await t.app.view.pullToRefresh(); });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.equal(result.refreshed, true);
  assert.deepEqual(result.phases, ["idle", "pulling", "armed", "refreshing"]);
  assert.equal(result.maxOffset, 90);
  const fingers = new Set(world.gestureCalls.map((call) => call.finger).filter(Boolean));
  assert.equal(fingers.size, 1, "one finger from down to up");
  assert.equal(world.gestureCalls[0].shape.kind, "hold");
  assert.deepEqual(world.gestureCalls[0].shape.at, [200, 120]);
  assert.equal(world.gestureCalls.at(-1).end, "up");
});

test("pullToRefresh on a page without an indicator rejects before any input", async () => {
  const world = createWorld();
  lxTest("no indicator", async (t) => {
    await t.reject(() => t.app.view.pullToRefresh(), { code: "E_NOT_SUPPORTED" });
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.equal(world.gestureCalls.length, 0);
});

test("a finger continues, then cannot move once lifted", async () => {
  const world = createWorld();
  lxTest("finger", async (t) => {
    const finger = await t.app.view.touch([50, 50]);
    await finger.moveTo([50, 150], { durationMs: 100 });
    await finger.up();
    expect(finger.at).toEqual([50, 150]);
    await t.reject(() => finger.moveTo([0, 0]), { message: /already lifted/ });
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.deepEqual(world.gestureCalls.map((call) => call.end), ["hold", "hold", "up"]);
});

test("requires.input skips with the reason where the host cannot imitate the device", async () => {
  const world = createWorld();
  world.gestureHost.inputs = ["mouse", "trackpad"];
  let ran = false;
  lxTest("touch only", { requires: { input: ["touch"] } }, async () => { ran = true; });
  installFakeHost(world);
  const report = await run();
  assert.equal(ran, false);
  assert.equal(report.cases[0].status, "skipped");
  assert.equal(report.cases[0].reason, "Not run: requires touch input (this host has mouse, trackpad).");
});

test("requires.input runs where the host has any of the devices", async () => {
  const world = createWorld();
  world.gestureHost.inputs = ["mouse", "trackpad"];
  let ran = false;
  lxTest("touch or trackpad", { requires: { input: ["touch", "trackpad"] } }, async () => { ran = true; });
  installFakeHost(world);
  await run();
  assert.equal(ran, true);
});

test("requires.input rejects an unknown device", () => {
  assert.throws(() => lxTest("bad", { requires: { input: ["pen"] } }, async () => {}), /requires.input/);
});

test("requires capabilities skip with the reason where the host lacks one", async () => {
  const world = createWorld();
  world.gestureHost.capabilities = ["refreshIndicator"];
  const ran = [];
  lxTest("reads the indicator", { requires: { refreshIndicator: true } }, async () => { ran.push("indicator"); });
  lxTest("taps chrome", { requires: { chrome: true, hostInput: true } }, async () => { ran.push("chrome"); });
  installFakeHost(world);
  const report = await run();
  assert.deepEqual(ran, ["indicator"]);
  assert.equal(report.cases[1].status, "skipped");
  assert.equal(report.cases[1].reason,
    "Not run: requires readable host chrome and input that reaches the host's own views (this host has refreshIndicator).");
});

test("requires capabilities must be booleans", () => {
  assert.throws(() => lxTest("bad", { requires: { chrome: "yes" } }, async () => {}), /requires\.chrome must be a boolean/);
});

test("requires.pointer runs on the pointer the page reports and skips on the other", async () => {
  const world = createWorld();
  world.gestureHost.pointer = "fine";
  const ran = [];
  lxTest("popover", { requires: { pointer: "fine" } }, async () => { ran.push("fine"); });
  lxTest("sheet", { requires: { pointer: "coarse" } }, async () => { ran.push("coarse"); });
  installFakeHost(world);
  const report = await run();
  assert.deepEqual(ran, ["fine"]);
  assert.equal(report.cases[1].status, "skipped");
  assert.equal(report.cases[1].reason, "Not run: requires a coarse pointer (this host's is fine).");
});

test("requires.pointer skips where the host does not report its pointer", async () => {
  const world = createWorld();
  world.gestureHost.pointer = undefined;
  let ran = false;
  lxTest("sheet", { requires: { pointer: "coarse" } }, async () => { ran = true; });
  installFakeHost(world);
  const report = await run();
  assert.equal(ran, false);
  assert.equal(report.cases[0].reason, "Not run: this host does not report its pointer.");
});

test("requires.pointer rejects anything but fine or coarse", () => {
  assert.throws(() => lxTest("bad", { requires: { pointer: "touch" } }, async () => {}), /requires\.pointer must be fine \| coarse/);
});

test("chrome.tap waits for a sliding control to stand still and taps where it rests", async () => {
  const world = createWorld();
  // A sheet rising: its close button reads lower twice, then rests at y 330.
  const ys = [420, 357, 330];
  let reads = 0;
  world.gestureHost.chrome = () => [
    { label: "Close", role: "button", scope: "capsule", selected: false, bounds: [334, ys[Math.min(reads++, ys.length - 1)], 44, 36] },
  ];
  lxTest("sliding", async (t) => {
    await t.app.chrome.tap({ label: "Close", scope: "capsule" });
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.deepEqual(world.gestureCalls.map((c) => c.shape.from), [[356, 348]]);
});

test("edge back reports E_NOT_SUPPORTED with the host's reason", async () => {
  const world = createWorld();
  lxTest("edge", async (t) => {
    await t.reject(() => t.app.gesture.edgeBack(), { code: "E_NOT_SUPPORTED", message: /system gesture/ });
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
});

test("chrome.tap finds one labelled host control and taps its center in window points", async () => {
  const world = createWorld();
  world.gestureHost.chrome = [
    { label: "API", role: "tab", scope: "tabBar", selected: false, bounds: [100, 700, 80, 56] },
    { label: "API", role: "button", scope: "navigationBar", selected: false, bounds: [0, 0, 10, 10] },
    { label: "Back", role: "button", scope: "navigationBar", selected: false, bounds: [0, 24, 48, 48] },
  ];
  lxTest("chrome", async (t) => {
    await t.app.tabBar.tap("API");
    await t.app.chrome.tap("Back");
    await t.reject(() => t.app.chrome.tap("API", { timeout: 200 }), { message: /2 chrome elements are labelled "API"/ });
    await t.reject(() => t.app.tabBar.tap("Missing", { timeout: 200 }), { message: /present: tabBar:"API"/ });
  });
  installFakeHost(world);
  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0].error));
  assert.deepEqual(world.gestureCalls.map((c) => [c.window, c.shape.from]), [[true, [140, 728]], [true, [24, 48]]]);
  assert.deepEqual(report.cases[0].gestures.map((g) => g.api), ["chrome.tap", "chrome.tap"]);
});
