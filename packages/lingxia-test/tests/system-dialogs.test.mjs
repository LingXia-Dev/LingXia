import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { createWorld, installFakeHost } from "./helpers/fake-host.mjs";
import { test as lxTest } from "../dist/index.js";
import { reset, run } from "../dist/runner.js";

afterEach(() => {
  reset();
  delete globalThis.__LINGXIA_AUTOMATION_HOST__;
  delete globalThis.lx;
});

const NOTHING = { unused: [], incomplete: [], mismatched: [], errors: [], cleanup: [], dismissed: false };

/** The host's operator: `doctor` and `ensure` answer as told; `ends` by attempt token. */
function operator({ state = "stopped", ensure, ends = {} } = {}) {
  const calls = [];
  return {
    calls,
    host: {
      async systemDialogs(verb) {
        calls.push(verb);
        if (verb === "ensure" && ensure) throw ensure;
        return JSON.stringify({ platform: "android", backend: "uiautomation", state: verb === "ensure" ? "ready" : state, holder: null,
          ...(state === "unavailable" ? { detail: "no adb device" } : {}) });
      },
      async systemAnswersEnd(attempt) {
        calls.push(`end:${attempt}`);
        return { ...NOTHING, ...(ends[attempt] ?? {}) };
      },
    },
  };
}

/** `t.app.system` of the app: records what it was asked. */
function systemDriver() {
  const calls = [];
  return {
    calls,
    async answer(kind, answer, options) { calls.push(["answer", kind, answer, options]); },
    async requests() { return []; },
    async clear() { calls.push(["clear"]); },
    documents: {
      async create(name) { calls.push(["create", name]); return { id: "doc-1", name, grant: "content://x" }; },
      async write(doc, text) { calls.push(["write", doc, text]); },
      async remove(doc) { calls.push(["remove", doc]); },
    },
  };
}

const coded = (code, message) => Object.assign(new Error(`${code}: ${message}`), { code });

test("requires.systemDialogs takes a boolean", () => {
  assert.throws(() => lxTest("bad", { requires: { systemDialogs: "yes" } }, async () => {}), /requires\.systemDialogs must be a boolean/);
});

test("the operator is prepared once, before the first test that needs it, and only then", async () => {
  const world = createWorld();
  world.app.system = systemDriver();
  const op = operator();
  const { events } = installFakeHost(world, { attempts: true, host: op.host });
  const order = [];

  lxTest("plain", async () => { order.push(`plain:${op.calls.length}`); });
  lxTest("first shown", { requires: { systemDialogs: true } }, async () => { order.push(`first:${op.calls.length}`); });
  lxTest("second shown", { requires: { systemDialogs: true } }, async () => { order.push("second"); });

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["passed", "passed", "passed"]);
  assert.deepEqual(order, ["plain:0", "first:3", "second"], "doctor and ensure come before the first, never again");
  assert.deepEqual(op.calls.filter((verb) => !verb.startsWith("end:")), ["doctor", "ensure"]);
  assert.deepEqual(op.calls.filter((verb) => verb.startsWith("end:")), ["end:1", "end:2", "end:3"], "every attempt is finalized");
  const started = events.filter((e) => e.type === "case_started");
  assert.equal(started[1].watchdog_timeout_ms - started[0].watchdog_timeout_ms, 12_000, "the cleanup budget is added");
});

test("no operator on the platform skips the tests that need one, with its reason", async () => {
  const world = createWorld();
  const op = operator({ state: "unavailable" });
  installFakeHost(world, { attempts: true, host: op.host });
  let ran = false;

  lxTest("shown", { requires: { systemDialogs: true } }, async () => { ran = true; });
  lxTest("other shown", { requires: { systemDialogs: true } }, async () => { ran = true; });
  lxTest("plain", async () => {});

  const report = await run();
  assert.equal(ran, false);
  assert.deepEqual(report.cases.map((c) => c.status), ["skipped", "skipped", "passed"]);
  assert.equal(report.cases[0].reason, "Not run: no dialog operator on android: no adb device.");
  assert.deepEqual(op.calls.filter((verb) => !verb.startsWith("end:")), ["doctor"], "asked once, nothing started");
});

test("a host without an operator skips them too", async () => {
  const world = createWorld();
  installFakeHost(world, { attempts: true });
  lxTest("shown", { requires: { systemDialogs: true } }, async () => {});
  const report = await run();
  assert.equal(report.cases[0].status, "skipped");
  assert.match(report.cases[0].reason, /cannot show system dialog answers/);
});

test("an operator that will not start, or that another client holds, stops the run", async () => {
  const world = createWorld();
  const op = operator({ ensure: coded("E_INVALID_STATE", "UiAutomation held by another client") });
  const { events } = installFakeHost(world, { attempts: true, host: op.host });
  let ran = false;

  lxTest("shown", { requires: { systemDialogs: true } }, async () => { ran = true; });
  lxTest("plain after it", async () => { ran = true; });

  const report = await run();
  assert.equal(ran, false);
  assert.deepEqual(report.cases.map((c) => c.status), ["skipped", "skipped"]);
  assert.match(report.cases[0].reason, /^Not run: The dialog operator could not be prepared: .*held by another client/);
  assert.ok(events.some((e) => e.type === "diagnostic" && e.phase === "system_dialogs"));
  assert.ok(events.some((e) => e.type === "diagnostic" && e.phase === "run_stopped"));
});

test("what the answers did fails the test in its body; what could not be removed stops the run", async () => {
  const world = createWorld();
  world.app.system = systemDriver();
  const op = operator({
    ends: {
      1: { unused: ["the shown `pick.saveFile` answer was never used"] },
      2: { mismatched: ["the shown `pick.saveFile` answer: the save chose \"a (1).md\", the answer named \"a.md\""] },
      3: { incomplete: ["a system dialog was still up at the test's end; the operator dismissed it"], dismissed: true },
      4: { cleanup: ["removing document \"f.md\": device gone"] },
    },
  });
  installFakeHost(world, { attempts: true, host: op.host });
  let fifth = false;

  lxTest("unused", { requires: { systemDialogs: true } }, async (t) => {
    await t.app.system.answer("pick.saveFile", {}, { shown: true });
  });
  lxTest("mismatch", { requires: { systemDialogs: true } }, async () => {});
  lxTest("left up", { requires: { systemDialogs: true } }, async () => {});
  lxTest("cleanup", { requires: { systemDialogs: true } }, async () => {});
  lxTest("after", async () => { fifth = true; });

  const report = await run();
  const [unused, mismatch, leftUp, cleanup, after] = report.cases;
  for (const item of [unused, mismatch, leftUp]) {
    assert.equal(item.status, "failed", JSON.stringify(item));
    assert.equal(item.error.phase, "body");
  }
  assert.match(unused.error.message, /was never used/);
  assert.match(mismatch.error.message, /a \(1\)\.md/);
  assert.match(leftUp.error.message, /still up/);
  assert.equal(cleanup.status, "failed");
  assert.match(cleanup.error.message, /system dialog cleanup: removing document "f\.md": device gone/);
  assert.equal(after.status, "skipped");
  assert.equal(fifth, false);
  assert.ok(!world.app.system.calls.some(([verb]) => verb === "clear"), "nothing clears the answers before the finalizer reads them");
  assert.deepEqual(world.app.system.calls[0], ["answer", "pick.saveFile", {}, { shown: true }]);
});

test("the finalizer runs for a body that never settles", async () => {
  const world = createWorld();
  const op = operator();
  installFakeHost(world, { attempts: true, host: op.host });

  lxTest("hangs", { requires: { systemDialogs: true }, timeout: 50, forensics: false }, async () => {
    await new Promise(() => {});
  });

  const report = await run();
  assert.equal(report.cases[0].status, "timeout");
  assert.ok(op.calls.includes("end:1"), JSON.stringify(op.calls));
});

test("documents are frozen { id, name } data", async () => {
  const world = createWorld();
  world.app.system = systemDriver();
  installFakeHost(world, { attempts: true, host: operator().host });
  let doc;

  lxTest("creates", { requires: { systemDialogs: true } }, async (t) => {
    doc = await t.app.system.documents.create("夹具.md", "hello");
    await t.app.system.documents.write(doc, "again");
    await t.app.system.answer("pick.file.readwrite", { files: [doc] }, { shown: true });
  });

  const report = await run();
  assert.equal(report.cases[0].status, "passed", JSON.stringify(report.cases[0]));
  assert.deepEqual(doc, { id: "doc-1", name: "夹具.md" });
  assert.ok(Object.isFrozen(doc));
  assert.deepEqual(world.app.system.calls.slice(1), [
    ["write", doc, "again"],
    ["answer", "pick.file.readwrite", { files: [doc] }, { shown: true }],
  ]);
});

test("preparing the operator happens before the case starts, off its timeout and the run's budget", async () => {
  const world = createWorld();
  const op = operator();
  const slow = { ...op.host, async systemDialogs(verb) {
    if (verb === "ensure") await new Promise((resolve) => setTimeout(resolve, 150));
    return op.host.systemDialogs(verb);
  } };
  const { events } = installFakeHost(world, { attempts: true, host: slow, control: { budgetMs: "100" } });

  lxTest("shown", { requires: { systemDialogs: true }, timeout: 80 }, async () => {});
  lxTest("after", async () => {});

  const report = await run();
  assert.deepEqual(report.cases.map((c) => c.status), ["passed", "passed"], JSON.stringify(report.cases));
  const phases = events.map((e) => e.type === "diagnostic" ? e.phase : e.type).filter((p) => p !== "console");
  const at = (name) => phases.indexOf(name);
  assert.ok(at("preparing") < at("prepared") && at("prepared") < at("case_started"), phases.join(","));
  assert.ok(!phases.includes("budget"), "the preparation did not use up the run's budget");
});

test("a failed system dialog answer is never absorbed by a test.fail that does not name it", async () => {
  const world = createWorld();
  world.app.system = systemDriver();
  const mismatched = { mismatched: ["the shown `pick.saveFile` answer: the save chose \"a (1).md\", the answer named \"a.md\""] };
  const op = operator({ ends: { 1: mismatched, 2: mismatched, 3: mismatched } });
  installFakeHost(world, { attempts: true, host: op.host });

  lxTest.fail("broad", { requires: { systemDialogs: true } }, async () => { throw new Error("expected bug"); });
  lxTest.fail("names another", { requires: { systemDialogs: true }, expected: { message: "expected bug" } }, async () => {
    throw new Error("expected bug");
  });
  lxTest.fail("names it", { requires: { systemDialogs: true }, expected: { code: "E_SYSTEM_DIALOG" } }, async () => {});

  const report = await run();
  const [broad, other, named] = report.cases;
  for (const item of [broad, other]) {
    assert.equal(item.status, "failed", JSON.stringify(item));
    assert.match(item.error.message, /a \(1\)\.md/);
  }
  assert.equal(named.status, "xfail", JSON.stringify(named));
});
