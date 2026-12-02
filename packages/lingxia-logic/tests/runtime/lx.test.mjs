import assert from "node:assert/strict";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

test("the runtime entry exports the host's own lx object", async () => {
  const host = { nav: {} };
  globalThis.lx = host;
  try {
    const runtime = await import(new URL("../../index.js", import.meta.url));
    assert.equal(runtime.lx, host, "the same object, not a copy or a wrapper");
    assert.equal(typeof runtime.definePage, "function");
    assert.equal(typeof runtime.defineApp, "function");
    assert.equal(typeof runtime.isLxError, "function");
  } finally {
    delete globalThis.lx;
  }
});

test("in Node, setLx reaches a module that imported lx before the test ran", async () => {
  const { lx: before } = await import("@lingxia/logic");
  assert.equal(before, undefined, "no host in Node until a test provides one");
  const page = await import(new URL("./fixtures/uses-lx.mjs", import.meta.url).href);
  const { setLx } = await import("@lingxia/logic/testing");
  const mock = { app: { id: "mock" } };
  setLx(mock);
  try {
    assert.equal(page.appId(), "mock");
  } finally {
    setLx(undefined);
  }
});

test("definePlugin returns the plugin API surface and requirePlugin resolves plugin mocks in Node", async () => {
  const { definePlugin, requirePlugin } = await import("@lingxia/logic");
  const { setPluginMock, clearPluginMocks } = await import("@lingxia/logic/testing");
  const api = definePlugin({
    async pay({ orderId }) {
      return { status: "paid", orderId };
    },
  });
  assert.equal(typeof api.pay, "function");

  await assert.rejects(requirePlugin("pay"), (err) => err.code === "E_NOT_SUPPORTED");

  setPluginMock("pay", {
    pay: ({ orderId }) => ({ status: "paid", orderId }),
  });
  try {
    const pay = await requirePlugin("pay");
    assert.deepEqual(await pay.pay({ orderId: "ord_1" }), { status: "paid", orderId: "ord_1" });
    await assert.rejects(pay.missing(), (err) => err.code === "E_NOT_SUPPORTED");
  } finally {
    clearPluginMocks();
  }
  await assert.rejects(requirePlugin("pay"), (err) => err.code === "E_NOT_SUPPORTED");
});

test("isPluginCanceled narrows plugin cancellation results", async () => {
  const { isPluginCanceled } = await import("@lingxia/logic");
  assert.equal(isPluginCanceled({ status: "canceled" }), true);
  assert.equal(isPluginCanceled({ status: "confirmed", token: "abc" }), false);
  assert.equal(isPluginCanceled({ token: "abc" }), false);
  assert.equal(isPluginCanceled(null), false);
  assert.equal(isPluginCanceled(undefined), false);
  assert.equal(isPluginCanceled("canceled"), false);
});
