import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { test as lxTest, expect } from "../dist/index.js";
import { rawAutomation, reset, run } from "../dist/runner.js";
import { createWorld, installFakeHost } from "./helpers/fake-host.mjs";

const realFetch = globalThis.fetch;
afterEach(() => {
  reset();
  delete globalThis.lx;
  delete globalThis.__LINGXIA_AUTOMATION_HOST__;
  globalThis.fetch = realFetch;
});

/** A test-context `fetch` whose requests never answer. */
function hangingFetch() {
  globalThis.fetch = () => new Promise(() => {});
}

test("a spec abandoned with a fetch still in flight stops the run: the app is relaunched for inspection and the rest are not run", async () => {
  const world = createWorld();
  const { events } = installFakeHost(world);
  hangingFetch();
  let ticks = 0;
  let nextRan = false;

  lxTest("leaves work pending", { timeout: 40, forensics: false }, async (t) => {
    t.defer(() => {});
    setInterval(() => { ticks += 1; }, 100);
    void fetch("https://backend.example.test/slow");
    await new Promise(() => {});
  });
  lxTest("runs after it", async (t) => {
    nextRan = true;
    await t.app.info();
  });

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["timeout", "skipped"]);
  assert.equal(nextRan, false);
  assert.equal(report.partial, true);
  const timedOut = report.cases[0];
  assert.match(timedOut.error.message, /test timed out after 40ms/);
  assert.match(timedOut.error.message, /did not settle; still pending: .*interval setInterval 100ms/);
  assert.match(timedOut.error.message, /fetch GET https:\/\/backend\.example\.test\/slow/);
  assert.match(timedOut.error.message, /Cleanup skipped because the timed-out body is still running/);

  const stopped = events.filter((e) => e.type === "diagnostic" && e.phase === "run_stopped");
  assert.equal(stopped.length, 1, JSON.stringify(events.filter((e) => e.type === "diagnostic")));
  assert.match(stopped[0].message,
    /^"leaves work pending" left its timed-out body pending: fetch GET https:\/\/backend\.example\.test\/slow \(started \d+ms into the test\), interval setInterval 100ms .*; cancelled its 1 pending timer\. The run stopped: abandoned code can resume through an untracked promise in this shared JS context; fetch GET https:\/\/backend\.example\.test\/slow \(started \d+ms into the test\) is still running after 2000ms and would resume its code during a later test\. Relaunched the app under test on its home page for inspection\. Make the test settle \(await its work\), or give it a longer timeout\. The remaining tests are not run\.$/);
  assert.match(report.cases[1].reason, /^Not run: "leaves work pending" left its timed-out body pending: .*The run stopped: abandoned code can resume through an untracked promise in this shared JS context; fetch GET/);
  assert.ok(world.navCalls.some(([method, options]) => method === "reset" && options.page === "home"));

  // The abandoned spec's poll was cancelled, so it never fires into later specs.
  const after = ticks;
  await new Promise((resolve) => setTimeout(resolve, 250));
  assert.equal(ticks, after);
});

test("an abandoned body stops the shared context even when no tracked work remains", async () => {
  const world = createWorld();
  const { events } = installFakeHost(world);
  let ticks = 0;
  let nextRan = false;
  lxTest("awaits forever", { timeout: 20, forensics: false }, async (t) => {
    t.defer(() => {});
    setInterval(() => { ticks += 1; }, 30);
    await new Promise(() => {});
  });
  lxTest("runs after it", async (t) => {
    nextRan = true;
    await t.app.info();
  });

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["timeout", "skipped"]);
  assert.equal(nextRan, false);
  assert.equal(report.partial, true);
  assert.equal(events.filter((e) => e.type === "diagnostic" && e.phase === "run_stopped").length, 1);
  const recovered = events.find((e) => e.type === "diagnostic" && e.phase === "run_stopped");
  assert.match(recovered.message, /abandoned code can resume through an untracked promise/);
  assert.ok(world.navCalls.some(([method, options]) => method === "reset" && options.page === "home"));
  const after = ticks;
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(ticks, after, "the abandoned spec's poll never fires into later specs");
});

test("a body awaiting nothing the runtime tracks says so", async () => {
  const world = createWorld();
  const { events } = installFakeHost(world);
  lxTest("awaits forever", { timeout: 20, forensics: false }, () => new Promise(() => {}));
  lxTest("runs next", async () => {});

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["timeout", "skipped"]);
  const recovered = events.find((e) => e.type === "diagnostic" && e.phase === "run_stopped");
  assert.match(recovered.message, /"awaits forever" left its timed-out body pending: an awaited promise that no timer, fetch or fixture call of the test backs/);
});

test("a hung raw-driver eval cannot be taken back: it is named and the run stops", async () => {
  const world = createWorld();
  world.setEval("hangs forever", new Promise(() => {}));
  const { events } = installFakeHost(world);
  lxTest("hung eval", { timeout: 30, forensics: false }, async () => {
    await rawAutomation().lxapp().eval({ script: "hangs forever" });
  });
  lxTest("is not run", async () => {});

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["timeout", "skipped"]);
  const stopped = events.find((e) => e.type === "diagnostic" && e.phase === "run_stopped");
  assert.match(stopped.message, /^"hung eval" left its timed-out body pending: eval rawAutomation\(\)\.lxapp\(\)\.eval\(\) \(started \d+ms into the test\)\. The run stopped: .*eval rawAutomation\(\)\.lxapp\(\)\.eval\(\) .* is still running after 2000ms/);
});

// The host times an eval out natively, outside the spec's tracked timers.
const hostSetTimeout = globalThis.setTimeout;

/** A Logic eval the host answers only when its budget runs out, as `E_TIMEOUT` `evalTimedOut`. */
function evalAnsweredAtItsDeadline(world, script) {
  world.setEval(script, ({ timeoutMs }) => new Promise((_, reject) => {
    hostSetTimeout(() => reject(Object.assign(new Error("lxapp eval timed out"), { code: "E_TIMEOUT", reason: "evalTimedOut" })), timeoutMs);
  }));
}

test("a spec that leaves a Logic eval running fails alone: the eval is waited out and the run continues", async () => {
  const world = createWorld();
  evalAnsweredAtItsDeadline(world, "slow eval");
  const { events } = installFakeHost(world);
  let nextRan = false;

  lxTest("leaves a logic eval pending", { timeout: 4_000, forensics: false }, async (t) => {
    void t.app.logic.eval({ timeout: 2_500 }, () => "slow eval");
  });
  lxTest("runs after it", async (t) => {
    nextRan = true;
    await t.app.info();
  });

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["failed", "passed"]);
  assert.equal(nextRan, true);
  assert.equal(report.partial, false);
  assert.match(report.cases[0].error.message, /returned while 1 fixture call was still running .*\n  logic\.eval /);
  assert.equal(events.filter((e) => e.type === "diagnostic" && e.phase === "run_stopped").length, 0,
    JSON.stringify(events.filter((e) => e.type === "diagnostic")));
});

test("when recovery fails, the rest are not run and the reason names the stuck work and the fix", async () => {
  const world = createWorld();
  const { events } = installFakeHost(world);
  hangingFetch();
  let laterRan = false;

  lxTest("stuck on fetch", { timeout: 30, forensics: false }, async () => {
    world.failRelaunch(new Error("home page never became ready"));
    await fetch("https://backend.example.test/hang");
  });
  lxTest("would run on a wedged app", async () => { laterRan = true; });
  lxTest("so would this", async () => { laterRan = true; });

  const report = await run();
  assert.equal(laterRan, false);
  assert.equal(report.partial, true);
  assert.deepEqual(report.cases.map((c) => c.status), ["timeout", "skipped", "skipped"]);
  for (const skipped of report.cases.slice(1)) {
    assert.match(skipped.reason,
      /^Not run: "stuck on fetch" left its timed-out body pending: fetch GET https:\/\/backend\.example\.test\/hang .*The run stopped: .*still running .*\. Recovering the app failed: home page never became ready\. .* Recover: lxdev app restart$/);
  }
  const failed = events.filter((e) => e.type === "diagnostic" && e.phase === "recovery_failed");
  assert.equal(failed.length, 1);
  assert.match(failed[0].message, /The remaining tests are not run\. Recover: lxdev app restart/);
});

test("the runner's own timers are not reported as spec work", async () => {
  const world = createWorld();
  world.add({ testId: "late", visible: false });
  const { events } = installFakeHost(world);
  lxTest("polls, then hangs", { timeout: 300, forensics: false }, async (t) => {
    await expect(t.app.view.testId("late")).toBeVisible({ timeout: 50 }).catch(() => {});
    await new Promise(() => {});
  });
  lxTest("next", async () => {});

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["timeout", "skipped"]);
  const recovered = events.find((e) => e.type === "diagnostic" && e.phase === "run_stopped");
  assert.match(recovered.message, /pending: an awaited promise that no timer/);
});

/** A Rong host object: callable, with its methods on its prototype only. */
function hostObject(name, methods, properties = {}) {
  const proto = Object.create(Function.prototype);
  for (const method of methods) proto[method] = function () { return name; };
  Object.defineProperty(proto, Symbol.toStringTag, { value: name });
  const object = Object.setPrototypeOf(function () {}, proto);
  for (const [key, value] of Object.entries(properties)) {
    Object.defineProperty(proto, key, { get() { return value; } });
  }
  return object;
}

test("a live spec reads every host tier through rawAutomation() with its full surface; an abandoned spec's root refuses", async () => {
  const surfaces = {
    shell: ["pins", "setPin", "reorderPins"],
    terminal: ["input", "newTab", "setMaximized", "snapshot", "split"],
    lxapps: ["applink", "close", "current", "list", "open", "restart", "screenshot", "uninstall", "windows"],
    device: ["get", "list", "set"],
    browser: ["activate", "back", "click", "close", "current", "eval", "open", "tabs"],
    desktop: ["displays", "doctor", "screenshot", "snapshot", "windows"],
  };
  const desktopPointer = hostObject("DesktopPointer", ["click", "move"]);
  const hostTiers = Object.fromEntries(Object.entries(surfaces).map(([name, members]) => [
    name,
    hostObject(name, members, name === "desktop" ? { pointer: desktopPointer } : name === "browser" ? { cookies: hostObject("BrowserCookies", ["get", "set"]) } : {}),
  ]));
  installFakeHost(createWorld(), { hostTiers });
  // The surface test's own reads: property reads and `typeof` per member.
  const readMember = (record, name) => { try { return { unbuilt: false, value: record[name] }; } catch { return { unbuilt: true, value: undefined }; } };
  const inspect = (target, members) => members
    .map((name) => ({ name, ...readMember(target, name) }))
    .filter((member) => member.unbuilt || typeof member.value !== "function")
    .map((member) => member.name);
  const seen = {};
  let kept;
  let lateRead;
  let release;
  const late = new Promise((resolve) => { release = resolve; });

  lxTest("reads the surface", async () => {
    for (const [name, members] of Object.entries(surfaces)) {
      const tier = rawAutomation()[name];
      seen[name] = { same: tier === hostTiers[name], broken: inspect(tier, members) };
    }
    seen.pointer = inspect(rawAutomation().desktop.pointer, ["click", "move"]);
    seen.cookies = inspect(rawAutomation().browser.cookies, ["get", "set"]);
    seen.lxapp = typeof rawAutomation().lxapp().eval;
  });
  lxTest("abandoned", { timeout: 20, forensics: false }, async () => {
    kept = rawAutomation();
    await late;
    try { void kept.shell; lateRead = "read"; } catch (error) { lateRead = error.code; }
  });
  lxTest("after it", async () => { release(); });

  const report = await run();
  for (const [name] of Object.entries(surfaces)) {
    assert.deepEqual(seen[name], { same: true, broken: [] }, name);
  }
  assert.deepEqual(seen.pointer, []);
  assert.deepEqual(seen.cookies, []);
  assert.equal(seen.lxapp, "function");
  assert.deepEqual(report.cases.map((c) => c.status), ["passed", "timeout", "skipped"]);
  release();
  for (let i = 0; i < 5 && lateRead === undefined; i += 1) await new Promise((resolve) => setTimeout(resolve, 5));
  assert.equal(lateRead, "E_AUTOMATION_PRIVILEGE", "the abandoned spec's handle refuses");
});

test("rawAutomation hands the host tiers out as the native objects", () => {
  const lxapps = { async list() { return []; } };
  installFakeHost(createWorld(), { lxapps });
  const root = rawAutomation();
  assert.equal(root.lxapps, lxapps, "a host tier is not wrapped");
  assert.equal(typeof root.lxapp, "function");
  assert.equal(typeof root.lxapp().eval, "function");
});

test("control.app makes that lxapp the run's subject, not the one in front", async () => {
  // lxdev ran from the directory of an lxapp `lingxia dev listen` attached: its tests are its own.
  const front = createWorld();
  const attached = createWorld({ appId: "lumen" });
  installFakeHost(front, { control: { app: "lumen" }, apps: { lumen: attached.app } });
  lxTest("starts on its own page", { start: { page: "home" } }, async () => {});

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["passed"]);
  assert.equal(report.meta.subject.appid, "lumen");
  assert.equal(report.cases[0].app_id, "lumen");
  assert.equal(attached.navCalls.filter(([kind]) => kind === "reset").length, 1, "the start reached the attached lxapp");
  assert.deepEqual(front.navCalls, [], "the app in front was never driven");
});

test("a spec that names an lxapp covered by another brings it forward and says so", async () => {
  const world = createWorld();
  let front = "gallery";
  const opened = [];
  const lxapps = {
    async list() { return [{ appId: "demo-app", status: "opened" }, { appId: "gallery", status: "opened" }]; },
    async current() { return { appId: front, currentPage: null }; },
    async open({ appId }) { opened.push(appId); front = appId; return { appId, path: "home" }; },
  };
  const { events } = installFakeHost(world, { lxapps });
  lxTest("on the covered app", { app: "demo-app", start: { page: "home" } }, async () => {});
  lxTest("again, now in front", { app: "demo-app", start: { page: "home" } }, async () => {});

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["passed", "passed"]);
  assert.deepEqual(opened, ["demo-app"], "only the covered start reorders the stack");
  const notes = events.filter((e) => e.type === "diagnostic" && e.phase === "app").map((e) => e.message);
  assert.deepEqual(notes, ["brought demo-app forward over gallery"]);
});

test("an lxapp a spec opened is closed before a spec that does not name it; one open at the start stays", async () => {
  const world = createWorld();
  let front = "demo-app";
  const running = new Map([["demo-app", "opened"], ["aside", "opened"]]);
  const closed = [];
  const lxapps = {
    async list() { return [...running].map(([appId, status]) => ({ appId, status })); },
    async current() { return { appId: front, currentPage: null }; },
    async open({ appId }) { running.set(appId, "opened"); front = appId; return { appId, path: "home" }; },
    async close({ app }) { closed.push(app); running.set(app, "closed"); if (front === app) front = "aside"; },
  };
  const { events } = installFakeHost(world, { lxapps });
  const fronts = [];
  lxTest("on the fixture app", { app: "fixtures", start: { page: "home" } }, async () => {});
  lxTest("on the aside", { app: "aside", start: { page: "home" } }, async () => {});
  lxTest("on the subject, without a start", async () => { fronts.push((await rawAutomation().lxapps.current()).appId); });

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["passed", "passed", "passed"]);
  assert.deepEqual(closed, ["fixtures"], "the aside was running when the run began");
  assert.deepEqual(report.cases.map(c => c.app_id), ["fixtures", "aside", "demo-app"]);
  assert.deepEqual(fronts, ["demo-app"], "a spec without a start still gets its app in front");
  const notes = events.filter((e) => e.type === "diagnostic" && e.phase === "app").map((e) => e.message);
  assert.deepEqual(notes, ["closed fixtures, left open by a spec before", "brought demo-app forward over aside"]);
});

test("an lxapp the run opened is closed when the run ends, so the next run does not take it for the person's", async () => {
  const world = createWorld();
  let front = "demo-app";
  const running = new Map([["demo-app", "opened"]]);
  const closed = [];
  const lxapps = {
    async list() { return [...running].map(([appId, status]) => ({ appId, status })); },
    async current() { return { appId: front, currentPage: null }; },
    async open({ appId }) { running.set(appId, "opened"); front = appId; return { appId, path: "home" }; },
    async close({ app }) { closed.push(app); running.set(app, "closed"); if (front === app) front = "demo-app"; },
  };
  const { events } = installFakeHost(world, { lxapps });
  lxTest("on the subject", async () => {});
  lxTest("on the fixture app, last", { app: "fixtures", start: { page: "home" } }, async () => {});

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["passed", "passed"]);
  assert.deepEqual(closed, ["fixtures"]);
  assert.equal(front, "demo-app");
  const notes = events.filter((e) => e.type === "diagnostic" && e.phase === "app").map((e) => e.message);
  assert.ok(notes.includes("closed fixtures, opened by this run"), JSON.stringify(notes));
});
