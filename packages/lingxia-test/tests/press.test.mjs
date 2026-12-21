import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { createWorld, installFakeHost } from "./helpers/fake-host.mjs";
import { test as lxTest } from "../dist/index.js";
import { reset } from "../dist/runner.js";

afterEach(() => {
  reset();
  delete globalThis.__LINGXIA_AUTOMATION_HOST__;
  delete globalThis.lx;
});

function report(attachments) {
  const artifact = attachments.get("report.json");
  assert.ok(artifact, "missing report.json");
  return JSON.parse(Buffer.from(artifact.base64, "base64").toString("utf8"));
}

const BOX = { left: 100, top: 200, width: 80, height: 40 };

/** A GPU button on a host that injects touch, and the receiver it answers with. */
function touchWorld(receiver) {
  const world = createWorld();
  world.gestureHost.inputs = ["touch"];
  if (receiver) world.gestureHost.receiver = receiver;
  const save = world.add({ testId: "save", renderer: "gpu", rect: BOX, inViewport: true });
  return { world, save };
}

const onPage = (options) => ({
  windowPoint: [options.x + 10, options.y + 50],
  receiver: { kind: "page", appId: "demo-app", pageInstanceId: "p1", label: "GPU page" },
  node: { identity: "node-save", testId: "save", tag: "button" },
});

test("a click on a host that injects is a real tap at the receiver's window point", async () => {
  const { world, save } = touchWorld(onPage);
  world.add({ testId: "behind", rect: { left: 110, top: 250, width: 80, height: 40 } });
  const { attachments } = installFakeHost(world);
  lxTest("press", (t) => t.app.view.testId("save").click({ timeout: 1_000 }));
  const protocol = await globalThis.__LINGXIA_TEST__.run();
  assert.equal(protocol.failed, 0);
  assert.equal(save.clicked, undefined, "no semantic click");
  const tap = world.gestureCalls.at(-1);
  assert.deepEqual(tap.shape.at, [150, 270], "the box's centre, moved into the window");
  assert.equal(tap.window, true);
  const [record] = report(attachments).cases;
  assert.equal(record.act_pressed, 1);
  assert.equal(record.act_dispatched, undefined);
});

test("a match the frame covers is refused as covered, and a press never lands", async () => {
  const { world, save } = touchWorld(onPage);
  save.coveredBy = "scrim";
  const { attachments } = installFakeHost(world);
  lxTest("covered", (t) => t.app.view.testId("save").click({ timeout: 300 }));
  await globalThis.__LINGXIA_TEST__.run();
  const [record] = report(attachments).cases;
  assert.equal(record.status, "failed");
  assert.match(record.error.message, /covered: \[data-testid="save"\] is covered by \[data-testid="scrim"\]/);
  assert.equal(world.gestureCalls.length, 0);
});

test("a match under the feedback layer or host chrome is covered, whatever the frame says", async () => {
  for (const [kind, label] of [["feedback", "feedback layer"], ["system", "PermissionDialog"]]) {
    const { world } = touchWorld((options) => ({ ...onPage(options), receiver: { kind, appId: "demo-app", label } }));
    const { attachments } = installFakeHost(world);
    lxTest(`under ${kind}`, (t) => t.app.view.testId("save").click({ timeout: 300 }));
    await globalThis.__LINGXIA_TEST__.run();
    const [record] = report(attachments).cases;
    assert.match(record.error.message, new RegExp(`covered: .* is under ${kind} "${label}"`));
    assert.equal(world.gestureCalls.length, 0, kind);
    reset();
  }
});

test("force skips both checks and still presses for real", async () => {
  const { world, save } = touchWorld((options) => ({ ...onPage(options), receiver: { kind: "chrome", label: "navbar" } }));
  save.coveredBy = "scrim";
  const { attachments } = installFakeHost(world);
  lxTest("forced", (t) => t.app.view.testId("save").click({ force: true, timeout: 1_000 }));
  await globalThis.__LINGXIA_TEST__.run();
  const [record] = report(attachments).cases;
  assert.equal(record.status, "passed");
  assert.equal(record.act_pressed, 1);
  assert.equal(save.clicked, undefined);
  assert.deepEqual(world.gestureCalls.at(-1).shape.at, [150, 270]);
});

test("without a receiver answer the press is still real, through the page, and says why", async () => {
  const { world, save } = touchWorld();
  const { attachments, events } = installFakeHost(world);
  lxTest("no receiver", (t) => t.app.view.testId("save").click({ timeout: 1_000 }));
  await globalThis.__LINGXIA_TEST__.run();
  const [record] = report(attachments).cases;
  assert.equal(record.act_pressed, 1);
  const tap = world.gestureCalls.at(-1);
  assert.deepEqual(tap.shape.at, [140, 220]);
  assert.equal(tap.window, undefined, "a page-target tap");
  assert.equal(save.tapped, 1);
  const diagnostic = events.find((event) => event.type === "diagnostic" && event.phase === "input_dispatch");
  assert.match(diagnostic.message, /0 tests dispatched, not pressed; 1 pressed; reasons: pressed:receiver_unsupported/);
});

test("a host that cannot inject dispatches to the element, counted and reported once", async () => {
  const world = createWorld();
  const save = world.add({ testId: "save", renderer: "gpu", rect: BOX, inViewport: true });
  const { attachments, events } = installFakeHost(world);
  lxTest("first", (t) => t.app.view.testId("save").click({ timeout: 1_000 }));
  lxTest("second", (t) => t.app.view.testId("save").performAction("activate"));
  await globalThis.__LINGXIA_TEST__.run();
  const cases = report(attachments).cases;
  assert.equal(save.clicked, 1);
  assert.deepEqual(cases.map((entry) => entry.act_dispatched), [1, 1]);
  const diagnostics = events.filter((event) => event.type === "diagnostic" && event.phase === "input_dispatch");
  assert.equal(diagnostics.length, 1);
  assert.equal(diagnostics[0].message,
    "2 tests dispatched, not pressed; 0 pressed; reasons: dispatched:explicit, dispatched:receiver_unsupported");
});
