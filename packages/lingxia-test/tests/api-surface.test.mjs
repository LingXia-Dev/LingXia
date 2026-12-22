import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { createWorld, installFakeHost, startWaits } from "./helpers/fake-host.mjs";
import { test as lxTest, expect, AssertionError, TEST_ERROR_CODES, TimeoutError } from "../dist/index.js";
import { reset, run } from "../dist/runner.js";

afterEach(() => {
  reset();
  delete globalThis.__LINGXIA_AUTOMATION_HOST__;
  delete globalThis.lx;
});

test("expect(value) checks once; expect.poll(fn) retries until the matcher passes", async () => {
  installFakeHost(createWorld());
  let reads = 0;
  let once;
  const started = Date.now();

  lxTest("ladder", { forensics: false }, async (t) => {
    await expect.poll(() => ++reads, { timeout: 1_000, interval: 5 }).toBeGreaterThanOrEqual(3);
    expect(reads).toBe(3);
    try {
      expect(reads).toBe(4);
    } catch (error) {
      once = error;
    }
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(reads, 3, "the read ran until the matcher passed, then stopped");
  assert.ok(once instanceof AssertionError, "a once-check fails at once, without awaiting");
  assert.match(once.message, /Expected: 4\nReceived: 3/);
  assert.ok(Date.now() - started < 1_000);
});

test("expect(locator) retries; the fixture has no expect of its own", async () => {
  const world = createWorld();
  const save = world.add({ testId: "save", visible: false });
  setTimeout(() => { save.visible = true; }, 30);
  installFakeHost(world);
  let own;

  lxTest("locator", { forensics: false }, async (t) => {
    await expect(t.app.view.testId("save")).toBeVisible({ timeout: 1_000 });
    own = "expect" in t;
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(own, false);
});

test("expect(promise) refuses: await it, or poll a read", async () => {
  installFakeHost(createWorld());

  lxTest("promise", { forensics: false }, async (t) => {
    expect(t.app.info()).toBeTruthy();
  });

  const report = await run();
  assert.equal(report.failed, 1);
  assert.equal(report.cases[0].error.name, "TypeError");
  assert.match(report.cases[0].error.message, /expect\(promise\): await the value first, or retry a read with expect\.poll/);
});

test("expect(locator) and expect.poll need a running spec; a value check does not", () => {
  const locator = { [Symbol.for("lingxia.test.locator")]: true, selector: "#x" };
  assert.throws(() => expect(locator), /expect\(locator\) retries inside a test's budget/);
  assert.throws(() => expect.poll(() => 1), /expect\.poll\(read\) retries inside a test's budget/);
  assert.throws(() => expect.poll(1), /expect\.poll\(read\) takes a function/);
  expect([1, 2]).toHaveLength(2);
  expect("abc").not.toHaveLength(2);
  assert.throws(() => expect(3).toHaveLength(1), /received value must have a numeric length/);
  assert.throws(() => expect(() => 1).toBe(1),
    /expect\(fn\)\.toBe: a function is only called by toThrow; to retry a read until it passes, use expect\.poll\(read\)/);
  assert.throws(() => expect(() => 1).not.toBeTruthy(), /expect\(fn\)\.toBeTruthy/);
  expect(() => 1).not.toThrow();
  assert.throws(() => expect(() => 1).toThrow(), AssertionError);
});

test("awaiting expect(...) without a matcher rejects, naming the line", async () => {
  await assert.rejects(async () => { await expect(3); },
    /expect\(value\) checks nothing until a matcher is called: expect\(value\)\.toBe\(expected\)\nat .*api-surface\.test\.mjs:\d+:\d+/);
  await assert.rejects(async () => { await expect(3).not; }, /expect\(value\) checks nothing/);
  await assert.rejects(async () => { await expect(() => 1); }, /expect\(fn\) checks nothing until a matcher is called: expect\(fn\)\.toThrow\(\)/);
  // A matcher's own result is unaffected: a once-check returns nothing to await.
  assert.equal(expect(3).toBe(3), undefined);
});

test("expect.poll(fn).toHaveLength retries until the length matches", async () => {
  installFakeHost(createWorld());
  const items = [];
  const timer = setInterval(() => items.push(items.length), 5);

  lxTest("length", { forensics: false }, async () => {
    await expect.poll(() => [...items], { timeout: 1_000, interval: 5 }).toHaveLength(3);
  });

  const report = await run();
  clearInterval(timer);
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
});

test("t.app.view has locators, not raw element methods; t.app.page binds a contract and there is no t.app.eval", async () => {
  const world = createWorld();
  const save = world.add({ testId: "save" });
  installFakeHost(world);
  const seen = {};

  lxTest("view", { forensics: false }, async (t) => {
    seen.pageInput = [typeof t.app.view.pointer, typeof t.app.view.key, typeof (await t.app.page()).view.key];
    seen.viewClick = typeof t.app.view.click;
    seen.viewWaitFor = typeof t.app.view.waitFor;
    seen.viewQuery = typeof t.app.view.query;
    seen.page = typeof t.app.page;
    seen.eval = typeof t.app.eval;
    await t.app.view.testId("save").click();
    await t.app.view.css('[data-testid="save"]').click();
    seen.shot = (await t.app.view.screenshot()).format;
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.deepEqual([seen.viewClick, seen.viewWaitFor, seen.viewQuery], ["undefined", "undefined", "undefined"]);
  assert.deepEqual([seen.page, seen.eval], ["function", "undefined"]);
  assert.deepEqual(seen.pageInput, ["undefined", "undefined", "undefined"]);
  assert.equal(save.clicked, 2);
  assert.equal(seen.shot, "png");
});

test("view.screenshot({ save }) keeps the PNG among the spec's attachments and names its path", async () => {
  const world = createWorld();
  const host = installFakeHost(world);
  const seen = {};

  lxTest("saved shot", { forensics: false }, async (t) => {
    const shot = await t.app.view.screenshot({ save: "signed-in" });
    seen.path = shot.path;
    seen.width = shot.width;
    seen.unsaved = "path" in (await t.app.view.screenshot());
    await t.reject(() => t.app.view.screenshot({ save: "../up" }), { message: /save\?: name of/ });
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.match(seen.path, /^attachments\/.+\/screenshots\/signed-in\.png$/);
  assert.equal(seen.width, 1);
  assert.equal(seen.unsaved, false);
  assert.equal(host.attachments.get(seen.path)?.mimeType, "image/png");
  assert.ok(report.cases[0].attachments.some((attachment) => attachment.path === seen.path));
});

test("host tiers read lazily: the read never throws, the call rejects", async () => {
  const world = createWorld();
  const unavailable = () => { throw new Error("desktop automation is not built into this host"); };
  const lxapps = { async list() { return []; } };
  installFakeHost(world, { lxapps });
  const root = globalThis.lx.automation;
  globalThis.lx.automation = () => {
    const automation = root();
    Object.defineProperty(automation, "desktop", { get: unavailable });
    Object.defineProperty(automation, "terminal", { get: unavailable });
    automation.browser = { async tabs() { return [{ id: "t1" }]; } };
    return automation;
  };
  const seen = {};

  lxTest("tiers", { forensics: false }, async (t) => {
    seen.read = typeof t.automation.desktop;
    seen.nested = typeof t.automation.desktop.window.status;
    await t.reject(() => t.automation.desktop.window.status({ title: "x" }), { message: /not built into this host/ });
    await t.reject(() => t.automation.terminal.snapshot({}), { message: /not built into this host/ });
    seen.tabs = await t.automation.browser.tabs();
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(seen.read, "function");
  assert.equal(seen.nested, "function");
  assert.deepEqual(seen.tabs, [{ id: "t1" }]);
  const steps = report.cases[0].steps.map((step) => step.name);
  assert.ok(steps.includes("desktop.window.status"), steps.join(", "));
  assert.ok(steps.includes("browser.tabs"), steps.join(", "));
});

test("test.configure sets file defaults; a spec's own options override them", async () => {
  const world = createWorld();
  installFakeHost(world);

  lxTest.configure({ timeout: 1_234, start: { page: "dashboard" }, tags: ["routed"], covers: ["DEV-1"], forensics: false });
  lxTest.configure({ tags: ["smoke"] });
  lxTest("defaults", async () => {});
  lxTest("overrides", { timeout: 5_000, start: { page: "detail", params: { id: "d1" } }, tags: ["own"], covers: ["DEV-2"] }, async () => {});

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  const [defaults, overrides] = report.cases;
  assert.equal(defaults.timeout_ms, 1_234);
  assert.deepEqual(defaults.tags, ["routed", "smoke"]);
  assert.deepEqual(defaults.covers, ["DEV-1"]);
  assert.equal(overrides.timeout_ms, 5_000);
  assert.deepEqual(overrides.tags, ["routed", "smoke", "own"]);
  assert.deepEqual(overrides.covers, ["DEV-1", "DEV-2"]);
  // `start`: the file's page for the first spec, the spec's own (with its query) for the second.
  const [first, second] = world.navCalls.filter(([name]) => name === "reset").map(([, options]) => options);
  assert.deepEqual(startWaits([["reset", first]], 1_234), [["reset", { page: "dashboard", waitUntil: "ready", timeoutMs: "left" }]]);
  assert.deepEqual(startWaits([["reset", second]], 5_000), [["reset", { page: "detail", params: { id: "d1" }, waitUntil: "ready", timeoutMs: "left" }]]);
});

lxTest("test.configure rejects an id and malformed options at registration", () => {
  assert.throws(() => lxTest.configure({ id: "shared" }), /cannot set `id`/);
  assert.throws(() => lxTest.configure({ timeout: -1 }), /timeout must be a positive finite number/);
  assert.throws(() => lxTest.configure({ requires: { args: "PASSWORD" } }), /requires\.args must be an array/);
  assert.throws(() => lxTest("bad", { requires: { openapi: "yes" } }, async () => {}), /requires\.openapi must be a boolean/);
  assert.throws(() => lxTest("bad start", { start: "home" }, async () => {}), /start must be \{ page, params\? \}/);
  assert.throws(() => lxTest.configure({ start: { page: "" } }), /start must be \{ page, params\? \}/);
  assert.throws(() => lxTest("bad params", { start: { page: "home", params: [1] } }, async () => {}), /start\.params must be an object/);
});

test("requires skips a spec whose run inputs are missing, naming what to pass", async () => {
  installFakeHost(createWorld(), { args: { ACCOUNT: "qa" }, control: {} });
  let ran = 0;

  lxTest.configure({ requires: { args: ["ACCOUNT"] } });
  lxTest("has its args", async () => { ran += 1; });
  lxTest("needs a password", { requires: { args: ["PASSWORD", "OTP"] } }, async () => { ran += 1; });
  lxTest("needs a contract", { requires: { openapi: true } }, async () => { ran += 1; });

  const report = await run();
  assert.equal(ran, 1);
  assert.deepEqual(report.cases.map((item) => item.status), ["passed", "skipped", "skipped"]);
  assert.equal(report.cases[1].reason,
    "Not run: requires --arg PASSWORD=<value>, --arg OTP=<value> (or --secret-arg).");
  assert.equal(report.cases[2].reason, "Not run: requires --openapi <document>.");
});

test("error codes: TimeoutError is E_TIMEOUT and test.fail can pin it", async () => {
  installFakeHost(createWorld());

  lxTest.fail("waits in vain", { expected: { code: "E_TIMEOUT" }, forensics: false }, async (t) => {
    await t.waitFor(() => false, { timeout: 30, interval: 5 });
  });

  const report = await run();
  assert.equal(report.cases[0].status, "xfail", JSON.stringify(report.cases[0].error));
  assert.equal(new TimeoutError("x").code, "E_TIMEOUT");
  for (const code of ["E_TIMEOUT", "E_SKIPPED", "E_OPENAPI_CONTRACT", "E_PAGE_NOT_ACTIVE", "E_CLOCK_INSTALLED"]) {
    assert.ok(TEST_ERROR_CODES.includes(code), code);
  }
});

test("a dropped trace event never fails the action it describes", async () => {
  const world = createWorld();
  const { events } = installFakeHost(world);
  const host = globalThis.__LINGXIA_AUTOMATION_HOST__;
  const emit = host.emit;
  let dropped = 0;
  host.emit = (event) => {
    if (event.type === "step_started" && dropped < 3) {
      dropped += 1;
      throw new Error("Resource temporarily unavailable (os error 35)");
    }
    return emit(event);
  };

  lxTest("traced", { forensics: false }, async (t) => {
    await t.app.info();
    await t.app.pages();
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(dropped, 3);
  assert.deepEqual(report.cases[0].steps.map((step) => step.name), ["app.info", "app.pages"]);
  assert.ok(events.some((event) => event.type === "step_finished" && event.name === "app.info"));
});

test("an idempotent read the transport dropped is retried; input is not", async () => {
  const world = createWorld();
  const save = world.add({ testId: "save" });
  installFakeHost(world);
  const current = world.app.nav.current;
  let currentFailures = 1;
  world.app.nav.current = async () => {
    if (currentFailures-- > 0) throw new Error("channel closed");
    return current();
  };
  const click = world.app.page.click;
  let clickFailures = 1;
  world.app.page.click = async (options) => {
    if (clickFailures-- > 0) throw new Error("connection reset by peer (os error 54)");
    return click(options);
  };

  lxTest("reads", { forensics: false }, async (t) => {
    const page = await t.app.nav.current();
    assert.equal(page.name, "home");
    await t.reject(() => t.app.view.testId("save").click(), { message: /connection reset/ });
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(save.clicked, undefined, "a click the transport lost is never resent");
});

test("each entry exports only its own job", async () => {
  const main = await import("@lingxia/test");
  assert.deepEqual(Object.keys(main).sort(),
    ["AssertionError", "TEST_ERROR_CODES", "TimeoutError", "expect", "pages", "test"]);
  // `lxdev test` fills `pages` in; anywhere else a read says so instead of reading as no pages.
  assert.throws(() => main.pages.length, /filled in by `lxdev test`/);
  assert.throws(() => [...main.pages], /filled in by `lxdev test`/);
  const runner = await import("@lingxia/test/runner");
  assert.deepEqual(Object.keys(runner).sort(), [
    "DEFAULT_ACTION_TIMEOUT_MS", "DEFAULT_TEST_TIMEOUT_MS", "LX_REQUIRED_RUNTIME_SHAPE_NAMES",
    "LX_RETURNED_OBJECT_SURFACES", "LX_RUNTIME_SURFACES", "PACKAGE_NAME", "PUBLIC_CAPABILITIES", "VERSION",
    "list", "rawAutomation", "renderJUnit", "reset", "run", "skipTestFiles", "trackPublicSurface",
  ]);
  assert.deepEqual(Object.keys(await import("@lingxia/test/report")), []);
});

test("native input belongs to the app window and keeps its receiver", async () => {
  const world = createWorld();
  const input = [];
  world.app.page.key = {
    async type(options) { assert.equal(this, world.app.page.key); input.push(options); },
    async press(options) { assert.equal(this, world.app.page.key); input.push(options); },
  };
  installFakeHost(world);
  lxTest("window input", { forensics: false }, async (t) => {
    const key = t.app.window.key;
    assert.equal(t.app.view.page, undefined);
    await t.app.page();
    await key.type({ text: "hello" });
    await key.press("ArrowDown");
    await key.press({ key: "Tab", modifiers: ["shift"] });
  });
  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.deepEqual(input, [{ text: "hello" }, { key: "ArrowDown" }, { key: "Tab", modifiers: ["shift"] }]);
  assert.ok(report.cases[0].steps.some((step) => step.name === "window.key.type"));
});

test("t.app.plugin.mock installs inline plugin mocks and removes them on .remove() or spec end", async () => {
  const world = createWorld();
  const mocks = new Map();
  world.useLogic({
    __LX_SET_PLUGIN_MOCK__(alias, handlers) {
      if (handlers === null || handlers === undefined) {
        mocks.delete(alias);
      } else {
        mocks.set(alias, handlers);
      }
    },
  });
  installFakeHost(world);
  const seen = {};

  lxTest("plugin mock lifecycle", { forensics: false }, async (t) => {
    const authMock = await t.app.plugin.mock("auth", {
      token: () => ({ accessToken: "tok_1" }),
    });
    seen.authRes = await mocks.get("auth").token();
    await authMock.remove();
    seen.authAfterRemove = mocks.has("auth");

    await t.app.plugin.mock("pay", {
      pay: async ({ orderId }) => ({ status: "paid", orderId }),
      refund({ orderId }) {
        return { refunded: orderId };
      },
    });
    seen.payRes = await mocks.get("pay").pay({ orderId: "ord_42" });
    seen.refundRes = await mocks.get("pay").refund({ orderId: "ord_42" });
    seen.payDuringSpec = mocks.has("pay");
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.deepEqual(seen.authRes, { accessToken: "tok_1" });
  assert.equal(seen.authAfterRemove, false, "handle.remove() clears the plugin mock immediately");
  assert.deepEqual(seen.payRes, { status: "paid", orderId: "ord_42" });
  assert.deepEqual(seen.refundRes, { refunded: "ord_42" });
  assert.equal(seen.payDuringSpec, true);
  assert.equal(mocks.has("pay"), false, "spec teardown reclaims active plugin mocks");
  const steps = report.cases[0].steps.map((step) => step.name);
  assert.ok(steps.includes("plugin.mock"));
  assert.ok(steps.includes("plugin.unmock"));
});

/**
 * The host's plugin driver: each open page settles when the test says, or canceled on close. As on
 * the host, a plugin has one page at a time, and `close()` resolves only once its page is gone.
 */
function fakePluginDriver() {
  const pages = [];
  /** pluginId -> its open page */
  const open = new Map();
  return {
    pages,
    closeAllNative() {
      const count = open.size;
      // As on the host, the flows end at once; each page goes away after.
      for (const page of open.values()) page.settle({ status: "canceled" });
      open.clear();
      return count;
    },
    async openNative(pluginId, options) {
      if (pluginId === "com.example.missing") {
        throw Object.assign(new Error(`home lxapp 'home' declares no plugin '${pluginId}' (declared: none)`), { code: "E_NOT_FOUND" });
      }
      if (open.has(pluginId)) {
        throw Object.assign(new Error(`a native page of plugin '${pluginId}' is already open`), { code: "E_INVALID_STATE" });
      }
      let settle;
      const settled = new Promise((resolve) => { settle = resolve; });
      const page = { pluginId, options, closed: 0, settle };
      open.set(pluginId, page);
      // The page goes away a turn after it settles, as the host drops it.
      const gone = settled.then(() => new Promise((resolve) => setTimeout(resolve, 5))).then(() => {
        if (open.get(pluginId) === page) open.delete(pluginId);
      });
      pages.push(page);
      return {
        appId: "home",
        instanceId: `page-${pages.length}`,
        result: settled,
        async close() {
          page.closed += 1;
          settle({ status: "canceled" });
          await gone;
        },
      };
    },
  };
}

test("t.app.plugin.openNative resolves the flow's result and closes what the spec left open", async () => {
  const world = createWorld();
  const plugin = fakePluginDriver();
  installFakeHost(world, { plugin });
  const seen = {};

  lxTest("native plugin pages", { forensics: false }, async (t) => {
    const signIn = t.app.plugin.openNative(" com.example.account ", {
      page: "signin",
      params: { mode: "add" },
      placement: "cover",
    });
    await signIn.opened;
    plugin.pages[0].settle({ status: "ok", value: { token: "tok_1" } });
    seen.signIn = await signIn.result;

    const pay = t.app.plugin.openNative("com.example.pay");
    await pay.opened;
    await pay.close();
    seen.pay = await pay.result;

    const missing = t.app.plugin.openNative("com.example.missing");
    seen.missing = await missing.result.catch((error) => error.code);
    await missing.close();

    // Closed before it finished opening: closed once it opens.
    const early = t.app.plugin.openNative("com.example.early");
    await early.close();
    seen.early = await early.result;

    await t.app.plugin.openNative("com.example.drawer", { placement: { drawer: { width: 360 } } }).opened;
    seen.leftOpenDuringSpec = plugin.pages[3].closed;
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.deepEqual(plugin.pages[0].options, { page: "signin", params: { mode: "add" }, placement: "cover" });
  assert.equal(plugin.pages[0].pluginId, "com.example.account");
  assert.deepEqual(seen.signIn, { status: "ok", value: { token: "tok_1" } });
  assert.equal(plugin.pages[0].closed, 0, "a page that ended itself is not closed again");
  assert.deepEqual(seen.pay, { status: "canceled" });
  assert.equal(plugin.pages[1].closed, 1);
  assert.equal(seen.missing, "E_NOT_FOUND");
  assert.deepEqual(seen.early, { status: "canceled" });
  assert.equal(plugin.pages[2].closed, 1);
  assert.equal(seen.leftOpenDuringSpec, 0);
  assert.equal(plugin.pages[3].closed, 1, "spec teardown closes a page the spec left open");
  const steps = report.cases[0].steps.map((step) => step.name);
  assert.ok(steps.includes("plugin.openNative"));
  assert.ok(steps.includes("plugin.closeNative"));
});

test("t.app.plugin.openNative reopens a plugin as soon as close() resolves", async () => {
  const world = createWorld();
  const plugin = fakePluginDriver();
  installFakeHost(world, { plugin });
  const seen = {};

  lxTest("reopen", { forensics: false }, async (t) => {
    const first = t.app.plugin.openNative("com.example.pay");
    assert.throws(() => first.view, /await page\.opened before reading page\.view/);
    await first.opened;
    await first.close();
    const second = t.app.plugin.openNative("com.example.pay", { page: "receipt" });
    await second.opened;
    seen.first = await first.result;
    seen.reopened = plugin.pages[1].options;
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.deepEqual(seen.first, { status: "canceled" });
  assert.deepEqual(seen.reopened, { page: "receipt" });
  assert.equal(plugin.pages[1].closed, 1, "teardown closes the reopened page");
});

test("a native plugin page left open before a spec is closed before it starts", async () => {
  const world = createWorld();
  const plugin = fakePluginDriver();
  installFakeHost(world, { plugin });
  // Opened outside the run, as a playground or the app itself would.
  const stray = await plugin.openNative("com.example.pay");
  const seen = {};

  lxTest("opens the same plugin", { forensics: false }, async (t) => {
    const page = t.app.plugin.openNative("com.example.pay");
    await page.opened;
    seen.opened = true;
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.equal(seen.opened, true);
  assert.deepEqual(await stray.result, { status: "canceled" });
});

test("t.app.plugin.openNative refuses an empty plugin id at the call", async () => {
  const world = createWorld();
  installFakeHost(world, { plugin: fakePluginDriver() });
  let thrown;

  lxTest("empty id", { forensics: false }, async (t) => {
    try {
      t.app.plugin.openNative("  ");
    } catch (error) {
      thrown = error;
    }
  });

  const report = await run();
  assert.equal(report.failed, 0, JSON.stringify(report.cases));
  assert.ok(thrown instanceof TypeError);
  assert.match(thrown.message, /non-empty plugin id/);
});
