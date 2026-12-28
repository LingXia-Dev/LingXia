import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { createWorld, installFakeHost } from "./helpers/fake-host.mjs";
import { test as lxTest, expect } from "../dist/index.js";
import { PageLocator } from "../dist/locator.js";
import { reset } from "../dist/runner.js";

afterEach(() => {
  reset();
  delete globalThis.__LINGXIA_AUTOMATION_HOST__;
  delete globalThis.lx;
});

const hang = () => new Promise(() => {});

async function runOne() {
  const protocol = await globalThis.__LINGXIA_TEST__.run();
  return protocol.cases[0];
}

test("a query that never returns fails the click by name, not the spec", async () => {
  const world = createWorld();
  world.add({ testId: "save" });
  world.app.page.query = hang;
  installFakeHost(world);

  lxTest("hung query", { timeout: 5_000, forensics: false }, (t) => t.app.view.testId("save").click({ timeout: 120 }));

  const started = Date.now();
  const result = await runOne();
  assert.ok(Date.now() - started < 2_000, "the action budget, not the spec budget, bounded the call");
  assert.equal(result.status, "failed");
  assert.match(result.error.message, /page\.query did not return within \d+ms/);
  assert.match(result.error.message, /while trying to click "\[data-testid=\\"save\\"\]"/);
  assert.match(result.error.message, /deadlines\.test\.mjs:\d+:\d+/);
  assert.equal(result.steps[0].name, "page.click");
  assert.equal(result.steps[0].status, "timeout");
});

test("a click that never returns fails the click by name", async () => {
  const world = createWorld();
  world.add({ testId: "save" });
  world.app.page.click = hang;
  installFakeHost(world);

  lxTest("hung dispatch", { timeout: 5_000, forensics: false }, (t) => t.app.view.testId("save").click({ timeout: 500 }));

  const result = await runOne();
  assert.equal(result.status, "failed");
  assert.match(result.error.message, /page\.click did not return/);
});

test("an expect.poll read that never returns names the assertion", async () => {
  installFakeHost(createWorld());

  lxTest("hung read", { timeout: 5_000, forensics: false }, async (t) => {
    await t.step("wait for sync", async () => {
      await expect.poll(hang, { timeout: 120 }).toBe(1);
    });
  });

  const result = await runOne();
  assert.equal(result.status, "failed");
  assert.match(result.error.message, /expect\.poll read did not return within \d+ms/);
  assert.match(result.error.message, /while retrying expect\.poll toBe/);
  assert.match(result.error.message, /in step "wait for sync"/);
});

test("a locator read that never returns fails the locator assertion", async () => {
  const world = createWorld();
  world.app.page.query = hang;
  installFakeHost(world);

  lxTest("hung locator read", { timeout: 5_000, forensics: false }, (t) =>
    expect(t.app.view.testId("banner")).toBeVisible({ timeout: 120 }));

  const result = await runOne();
  assert.equal(result.status, "failed");
  assert.match(result.error.message, /locator read did not return/);
  assert.match(result.error.message, /while retrying toBeVisible/);
});

for (const kind of ["locator", "poll"]) {
  test(`${kind} keeps the last mismatch when the next read exhausts its budget`, async () => {
    const world = createWorld();
    world.add({ testId: "badge", text: "Inbox" });
    const query = world.app.page.query;
    let reads = 0;
    world.app.page.query = (options) => ++reads === 1 ? query(options) : hang();
    installFakeHost(world);

    lxTest("last observation", { timeout: 5_000, forensics: false }, (t) => kind === "locator"
      ? expect(t.app.view.testId("badge")).toHaveText("Outbox", { timeout: 120, interval: 1 })
      : expect.poll(() => ++reads === 1 ? "Inbox" : hang(), { timeout: 120, interval: 1 }).toBe("Outbox"));

    const result = await runOne();
    assert.equal(result.status, "failed");
    assert.equal(result.error.code, "E_TIMEOUT");
    assert.equal(reads, 2, "an expired read is not retried");
    assert.match(result.error.message, /read did not return/);
    assert.match(result.error.message, /Last observation:/);
    assert.match(result.error.message, /Inbox/);
    assert.match(result.error.message, /Outbox/);
  });
}

test("an assertion timeout longer than the spec's remaining budget is clamped, visibly", async () => {
  installFakeHost(createWorld());

  lxTest("clamped assertion", { timeout: 400, forensics: false }, (t) =>
    expect(t.app.view.testId("absent")).toBeVisible({ timeout: 5_000 }));

  const result = await runOne();
  assert.equal(result.status, "failed", "the assertion, not the spec timer, ends the spec");
  assert.match(result.error.message, /toBeVisible/);
  assert.match(result.error.message, /timeout 5000ms was clamped to \d+ms, the time left in the test's budget/);
});

test("an action timeout longer than the spec's remaining budget is clamped, visibly", async () => {
  installFakeHost(createWorld());

  lxTest("clamped click", { timeout: 400, forensics: false }, (t) =>
    t.app.view.testId("absent").click({ timeout: 5_000 }));

  const result = await runOne();
  assert.equal(result.status, "failed");
  assert.match(result.error.message, /waiting to click/);
  assert.match(result.error.message, /timeout 5000ms was clamped/);
});

test("a timeout within the spec's budget is not clamped", async () => {
  installFakeHost(createWorld());

  lxTest("unclamped", { timeout: 5_000, forensics: false }, (t) =>
    expect.poll(() => 0, { timeout: 80 }).toBe(1));

  const result = await runOne();
  assert.equal(result.status, "failed");
  assert.doesNotMatch(result.error.message, /clamped/);
});

for (const [code, transient] of [
  ["E_PAGE_NOT_ACTIVE", "page is not active: detail"],
  ["E_PAGE_NOT_READY", "page WebView is not ready"],
  ["E_PAGE_NOT_READY", "WebView error: No current page"],
]) {
  test(`a click retries while a navigation reports ${code} "${transient}"`, async () => {
    const world = createWorld();
    const element = world.add({ testId: "save" });
    const query = world.app.page.query;
    let calls = 0;
    world.app.page.query = async (options) => {
      calls += 1;
      if (calls <= 3) throw Object.assign(new Error(transient), { code });
      return query(options);
    };
    installFakeHost(world);

    lxTest("mid-transition click", (t) => t.app.view.testId("save").click({ timeout: 1_000, interval: 5 }));

    const result = await runOne();
    assert.equal(result.status, "passed", JSON.stringify(result.error));
    assert.equal(element.clicked, 1);
    assert.ok(calls > 3);
  });
}

test("a page error is transient by its code, not its message", async () => {
  const world = createWorld();
  world.add({ testId: "save" });
  let calls = 0;
  world.app.page.query = async () => {
    calls += 1;
    throw Object.assign(new Error("page is not active: detail"), { code: "E_INTERNAL" });
  };
  installFakeHost(world);

  lxTest("uncoded", { forensics: false }, (t) => t.app.view.testId("save").click({ timeout: 1_000, interval: 5 }));

  const result = await runOne();
  assert.equal(result.status, "failed");
  assert.equal(calls, 1);
});

test("a transient error that outlasts the budget is reported as the reason", async () => {
  const world = createWorld();
  world.app.page.query = async () => {
    throw Object.assign(new Error("page is not active: detail"), { code: "E_PAGE_NOT_ACTIVE" });
  };
  installFakeHost(world);

  lxTest("never lands", { forensics: false }, (t) => t.app.view.testId("save").click({ timeout: 100, interval: 5 }));

  const result = await runOne();
  assert.equal(result.status, "failed");
  assert.match(result.error.message, /Timed out after \d+ms waiting to click/);
  assert.match(result.error.message, /page not ready: page is not active: detail/);
});

test("a non-transient query error still fails the action at once", async () => {
  const world = createWorld();
  let calls = 0;
  world.app.page.query = async () => {
    calls += 1;
    throw new Error("SyntaxError: invalid selector");
  };
  installFakeHost(world);

  lxTest("bad selector", { forensics: false }, (t) => t.app.view.css("[").click({ timeout: 1_000, interval: 5 }));

  const started = Date.now();
  const result = await runOne();
  assert.equal(result.status, "failed");
  assert.match(result.error.message, /invalid selector/);
  assert.equal(calls, 1);
  assert.ok(Date.now() - started < 500);
});

test("a pre-dispatch page error is retried, a WebView2 dispatch error is not", async () => {
  const world = createWorld();
  const element = world.add({ testId: "save" });
  const click = world.app.page.click;
  let calls = 0;
  world.app.page.click = async (options) => {
    calls += 1;
    if (calls === 1) throw Object.assign(new Error("page is not active: detail"), { code: "E_PAGE_NOT_ACTIVE" });
    return click(options);
  };
  installFakeHost(world);
  lxTest("retried", (t) => t.app.view.testId("save").click({ timeout: 1_000, interval: 5 }));
  assert.equal((await runOne()).status, "passed");
  assert.equal(element.clicked, 1);

  reset();
  let dispatched = 0;
  world.app.page.click = async () => {
    dispatched += 1;
    throw new Error("ExecuteScript failed: 0x8007139F");
  };
  installFakeHost(world);
  lxTest("ambiguous", { forensics: false }, (t) => t.app.view.testId("save").click({ timeout: 1_000, interval: 5 }));
  assert.equal((await runOne()).status, "failed");
  assert.equal(dispatched, 1, "an ambiguous dispatch failure must not resubmit the input");
});

test("waitFor retries a page that is not ready yet", async () => {
  const world = createWorld();
  world.add({ testId: "sheet" });
  const query = world.app.page.query;
  let calls = 0;
  world.app.page.query = async (options) => {
    calls += 1;
    if (calls <= 2) throw Object.assign(new Error("page WebView is not ready"), { code: "E_PAGE_NOT_READY" });
    return query(options);
  };
  installFakeHost(world);

  lxTest("waits across the transition", (t) => t.app.view.testId("sheet").waitFor({ timeout: 1_000, interval: 5 }));

  assert.equal((await runOne()).status, "passed");
});

function rowLocator(page) {
  return new PageLocator(page, op => op(), (_, __, op) => op(), '[data-testid="row"]',
    { source: "rows.ts", line: 1, column: 1 });
}

const nothing = { renderer: "gpu", total: 0, items: [] };
const unbuilt = { renderer: "gpu", total: 1, items: [{ renderer: "gpu", visible: true, inViewport: false, enabled: false, virtual: true }] };
const missingRow = () => Object.assign(new Error('Element not found: [data-testid="row"] (index 0)'),
  { code: "E_NOT_FOUND", reason: "elementNotFound" });

test("click looks again for a List row that a new frame moved before it was revealed", async () => {
  const frames = [nothing, unbuilt, nothing, unbuilt];
  const shown = { total: 1, items: [{ renderer: "gpu", visible: true, inViewport: true }] };
  let reveals = 0, clicks = 0;
  const row = rowLocator({
    async query() { return frames.shift() ?? shown; },
    async scrollTo() { if (++reveals === 1) throw missingRow(); },
    async click() { clicks++; },
  });
  await row.click({ timeout: 1_000 });
  assert.equal(reveals, 2);
  assert.equal(clicks, 1);
});

test("a missing page is no missing row", async () => {
  let reads = 0;
  const row = rowLocator({
    async query() { reads++; return unbuilt; },
    async scrollTo() { throw Object.assign(new Error("unknown page"), { code: "E_NOT_FOUND", reason: "pageNotFound" }); },
  });
  await assert.rejects(row.click({ timeout: 200 }), { reason: "pageNotFound" });
  assert.equal(reads, 1);
});

for (const action of ["click", "waitFor"]) {
  test(`${action} reports E_TIMEOUT when the element never appears`, async () => {
    installFakeHost(createWorld());
    lxTest("absent", { forensics: false }, (t) =>
      t.app.view.testId("absent")[action]({ timeout: 80, interval: 5 }));
    const result = await runOne();
    assert.equal(result.error.name, "TimeoutError");
    assert.equal(result.error.code, "E_TIMEOUT");
  });
}

for (const ErrorType of [TypeError, ReferenceError, SyntaxError]) {
  test(`expect.poll does not retry ${ErrorType.name}`, async () => {
    installFakeHost(createWorld());
    let calls = 0;
    lxTest("invalid read", { forensics: false }, () =>
      expect.poll(() => { calls++; throw new ErrorType("invalid read"); }, { timeout: 1_000 }).toBe(1));
    const result = await runOne();
    assert.equal(result.error.name, ErrorType.name);
    assert.equal(calls, 1);
  });
}

test("an expired action budget never dispatches new work", async () => {
  const { ActionDeadline } = await import("../dist/deadline.js");
  const deadline = new ActionDeadline(1);
  await new Promise((resolve) => setTimeout(resolve, 10));
  let calls = 0;
  await assert.rejects(deadline.call("input", () => { calls++; }, () => "test"), { code: "E_TIMEOUT" });
  assert.equal(calls, 0);
});

test("desktop timeouts normalize while preserving the native cause", async () => {
  const { asFixtureTimeout } = await import("../dist/deadline.js");
  const native = Object.assign(new Error("window wait expired"), { code: "E_TIMEOUT", reason: "automationWaitTimedOut", data: { window: "main" } });
  const normalized = asFixtureTimeout(native);
  assert.equal(normalized.code, "E_TIMEOUT");
  assert.equal(normalized.cause, native);
  assert.deepEqual(normalized.data, { window: "main", driverCode: "E_TIMEOUT", driverReason: "automationWaitTimedOut" });
});
