import assert from "node:assert/strict";
import { test } from "node:test";
import { resolves } from "../../scripts/check-doc-refs.mjs";

test("a doc may name what a plugin's lx adds, and nothing it lacks", () => {
  assert.ok(resolves("lx.plugin.open"));
  assert.ok(resolves("lx.plugin.close"));
  assert.ok(!resolves("lx.plugin.dismiss"));
  assert.ok(!resolves("lx.app.dismiss"));
  assert.ok(!resolves("lx.auth.signIn"));
});
